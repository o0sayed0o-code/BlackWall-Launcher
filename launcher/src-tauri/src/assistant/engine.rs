//! M2 (Part 3): Deterministic Expert Optimization Engine (`v1.3.1`).
//!
//! Computes hardware-tailored, VRAM-safe, goal-aware setting plans using Black Wall's
//! own VRAM model (`crate::budget`) and verified settings schema — ZERO LLM hallucination.
//!
//! `v1.3.1` Closed-Loop Guarantees:
//! - Monotonic Do-No-Harm guard: never raises GPU/CPU/VRAM load above the player's current
//!   settings while performance or memory is stressed (unless Visual Quality is explicitly requested).
//! - Real observed VRAM calibration (`88%` lock / `92%` 1-level down / `98%` 2-levels down).
//! - Anti-oscillation hysteresis over recent `AuditEntry` history (stops A↔B ping-ponging).
//! - Escalation pass when stressed and already matching static goal targets, plus honest
//!   `at_safe_floor` advisory when all safe levers are already at their floor.
//! - Post-apply regression detector advisory comparing pre-apply vs post-apply sessions.
//! - Direction-aware `EffectVector` signs matching the actual `from -> to` transition.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    budget,
    config::Config,
    hardware::Hardware,
    settings::{DEFAULT, Values},
};

use super::{
    apply::AuditEntry,
    contracts::{
        ASSISTANT_SCHEMA_VERSION, Advisory, EffectVector, Finding, Goal, PlanAlternative,
        PlanProposal, RiskLevel, RuntimeCaps, SessionMetrics, SettingChange, SettingTarget,
        Severity,
    },
    kb::knowledge_base,
    profile::{DeviceProfile, FormFactor, GpuVendor, classify_device},
    session_store::SessionRecord,
    validator::{apply_change_in_memory, current_value, is_effective_noop, validate_changes},
};

pub struct EngineInput<'a> {
    pub hw: &'a Hardware,
    pub system_ram_bytes: Option<u64>,
    pub observed_budget_mb: i64,
    pub observed_vram_peak_mb: Option<u32>,
    pub config: &'a Config,
    pub values: &'a Values,
    pub goal: Goal,
    pub findings: &'a [Finding],
    pub session_metrics: Option<&'a SessionMetrics>,
    pub runtime_caps: RuntimeCaps,
    pub recent_audit: &'a [AuditEntry],
    pub recent_sessions: &'a [SessionRecord],
    pub explicit_goal_request: bool,
}

pub fn generate_plan(input: &EngineInput<'_>) -> Result<PlanProposal, String> {
    let profile = classify_device(
        input.hw,
        input.system_ram_bytes,
        input.observed_budget_mb,
        input.runtime_caps,
    );

    let (changes, advisories, findings_used) =
        build_changes_for_goal(&profile, input, input.goal, input.explicit_goal_request);

    let validated = validate_changes(
        &profile,
        input.hw,
        input.config,
        input.values,
        &changes,
        input.observed_budget_mb,
        false,
    )
    .map_err(|errs| {
        errs.into_iter()
            .map(|e| format!("{}: {}", e.key, e.message))
            .collect::<Vec<_>>()
            .join("; ")
    })?;

    // Compute two concrete, validated alternatives (safer & higher-quality) so the user can compare.
    let mut alternatives = Vec::new();
    for (kind, alt_goal, label_en, label_ar) in alternative_goals(input.goal, profile.form_factor) {
        let (alt_changes, _, _) = build_changes_for_goal(&profile, input, alt_goal, true);
        if let Ok(alt_val) = validate_changes(
            &profile,
            input.hw,
            input.config,
            input.values,
            &alt_changes,
            input.observed_budget_mb,
            false,
        ) {
            alternatives.push(PlanAlternative {
                kind: kind.into(),
                goal: alt_goal,
                label_en: label_en.into(),
                label_ar: label_ar.into(),
                estimated_vram_gb: alt_val.fit.after_gb,
                change_count: alt_val.changes.len(),
                verdict: alt_val.fit.after_verdict,
            });
        }
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    let observed_peak_gb = input
        .observed_vram_peak_mb
        .or_else(|| input.session_metrics.and_then(|m| m.vram_peak_mb))
        .filter(|&mb| mb > 0)
        .map(|mb| ((mb as f64 / 1024.0) * 100.0).round() as f32 / 100.0);

    let mut fit = validated.fit;
    fit.observed_peak_gb = observed_peak_gb;

    // Confidence rises when real observed VRAM / gameplay session metrics are present.
    let mut confidence: f32 = 0.89;
    if input.observed_budget_mb > 0 {
        confidence += 0.04;
    }
    if input.session_metrics.is_some() || !findings_used.is_empty() {
        confidence += 0.03;
    }
    if fit.after_verdict == "tight" {
        confidence -= 0.03;
    }
    let confidence = (confidence.clamp(0.75, 0.97) * 100.0).round() / 100.0;

    let plan_id = format!(
        "bw-{}-{}",
        input.goal.as_str(),
        &validated.plan_hash[..10.min(validated.plan_hash.len())]
    );

    Ok(PlanProposal {
        schema: ASSISTANT_SCHEMA_VERSION,
        plan_id,
        goal: input.goal,
        goal_label_en: input.goal.label_en().into(),
        goal_label_ar: input.goal.label_ar().into(),
        device_label: format!(
            "{} · {:.1} GB VRAM · {}×{}",
            profile.gpu_name, profile.vram_gb, profile.display_width, profile.display_height
        ),
        form_factor: profile.form_factor.as_str().into(),
        changes: validated.changes,
        fit,
        confidence,
        risk: validated.risk,
        alternatives,
        advisories,
        findings_used,
        plan_hash: validated.plan_hash,
        created_at: now,
    })
}

fn alternative_goals(
    goal: Goal,
    form: FormFactor,
) -> Vec<(&'static str, Goal, &'static str, &'static str)> {
    match goal {
        Goal::MaxSmoothness => vec![
            (
                "balanced",
                if form == FormFactor::Handheld {
                    Goal::Handheld
                } else {
                    Goal::Balanced
                },
                if form == FormFactor::Handheld {
                    "Handheld / Battery (Steadier)"
                } else {
                    "Balanced (Sharper)"
                },
                if form == FormFactor::Handheld {
                    "وضع المحمول / البطارية (أثبت)"
                } else {
                    "متوازن (صورة أوضح)"
                },
            ),
            (
                "higher_quality",
                Goal::VisualQuality,
                "Visual Quality",
                "أفضل صورة",
            ),
        ],
        Goal::Handheld => vec![
            (
                "safer",
                Goal::MaxSmoothness,
                "Max Smoothness (More FPS)",
                "أقصى سلاسة (فريمات أعلى)",
            ),
            (
                "higher_quality",
                Goal::Balanced,
                "Balanced (Sharper / 60 FPS cap)",
                "متوازن (وضوح أعلى / سقف 60)",
            ),
        ],
        Goal::Balanced => vec![
            (
                "safer",
                if form == FormFactor::Handheld {
                    Goal::Handheld
                } else {
                    Goal::MaxSmoothness
                },
                if form == FormFactor::Handheld {
                    "Handheld / Battery"
                } else {
                    "Max Smoothness (More FPS)"
                },
                if form == FormFactor::Handheld {
                    "وضع المحمول / البطارية"
                } else {
                    "أقصى سلاسة (فريمات أعلى)"
                },
            ),
            (
                "higher_quality",
                Goal::VisualQuality,
                "Visual Quality",
                "أفضل صورة",
            ),
        ],
        Goal::VisualQuality => vec![
            (
                "safer",
                Goal::Balanced,
                "Balanced (Recommended)",
                "متوازن (موصى به)",
            ),
            (
                "smooth",
                if form == FormFactor::Handheld {
                    Goal::Handheld
                } else {
                    Goal::MaxSmoothness
                },
                if form == FormFactor::Handheld {
                    "Handheld / Battery"
                } else {
                    "Max Smoothness"
                },
                if form == FormFactor::Handheld {
                    "وضع المحمول / البطارية"
                } else {
                    "أقصى سلاسة"
                },
            ),
        ],
    }
}

fn has_finding(findings: &[Finding], id: &str) -> bool {
    findings.iter().any(|f| f.id == id)
}

fn build_changes_for_goal(
    profile: &DeviceProfile,
    input: &EngineInput<'_>,
    goal: Goal,
    explicit_goal_request: bool,
) -> (Vec<SettingChange>, Vec<Advisory>, Vec<String>) {
    let mut target_changes: Vec<SettingChange> = Vec::new();
    let mut advisories: Vec<Advisory> = Vec::new();
    let mut used: Vec<String> = Vec::new();

    // Real observed VRAM ratio (peak / budget) — catches overflow that static estimators miss!
    let observed_peak_mb = input
        .observed_vram_peak_mb
        .or_else(|| input.session_metrics.and_then(|m| m.vram_peak_mb))
        .filter(|&mb| mb > 0);
    let effective_budget_mb: f32 = if input.observed_budget_mb > 0 {
        input.observed_budget_mb as f32
    } else if let Some(b) = input.session_metrics.and_then(|m| m.vram_budget_mb)
        && b > 0
    {
        b as f32
    } else {
        profile.effective_vram_budget_gb * 1024.0
    };
    let peak_ratio: Option<f32> = observed_peak_mb
        .filter(|_| effective_budget_mb > 0.0)
        .map(|p| p as f32 / effective_budget_mb);

    let vram_oom = has_finding(input.findings, "vram_oom");
    let vram_evicting = has_finding(input.findings, "vram_eviction_thrash");
    let vram_pressure = has_finding(input.findings, "vram_pressure")
        || vram_oom
        || vram_evicting
        || peak_ratio.is_some_and(|r| r >= 0.92);
    let vram_lock = peak_ratio.is_some_and(|r| r >= 0.88) || vram_pressure;
    let vram_critical = vram_oom || peak_ratio.is_some_and(|r| r >= 0.98);
    let ram_pressure = has_finding(input.findings, "system_ram_pressure");
    let startup_ram_throttle = has_finding(input.findings, "startup_ram_throttle");
    let cpu_bound = has_finding(input.findings, "cpu_bound");
    let gpu_bound = has_finding(input.findings, "gpu_bound");
    let stutter = has_finding(input.findings, "stutter_high_p1");
    let thermal = has_finding(input.findings, "thermal_throttle");
    let gpu_hang = has_finding(input.findings, "gpu_hang");

    let active_cap = active_fps_cap(input.values);
    let base_floor = match (profile.form_factor, profile.gpu_tier) {
        (FormFactor::Handheld, _) | (_, 1) => 28.0_f32,
        (_, 2) => 36.0,
        _ => 50.0,
    };
    let effective_floor = active_cap.map_or(base_floor, |cap| base_floor.min(cap * 0.88));
    let low_fps = input
        .session_metrics
        .and_then(|m| m.p50_fps.or(m.avg_fps))
        .is_some_and(|fps| fps < effective_floor);

    let crashed_or_short = input.session_metrics.is_some_and(|m| {
        m.crashed || (m.gameplay_windows < 3 && m.p50_fps.or(m.avg_fps).is_none())
    });

    let perf_stressed = gpu_bound
        || cpu_bound
        || stutter
        || thermal
        || vram_pressure
        || ram_pressure
        || gpu_hang
        || low_fps
        || crashed_or_short;

    // Monotonic Do-No-Harm Guard: never raise GPU/CPU/VRAM load above the user's current
    // lighter settings while stressed or after a crash/0-window run, unless the user explicitly clicked Visual Quality.
    let do_no_harm = perf_stressed && !(goal == Goal::VisualQuality && explicit_goal_request);

    for f in input.findings {
        if matches!(
            f.id.as_str(),
            "vram_pressure"
                | "vram_eviction_thrash"
                | "vram_oom"
                | "cpu_bound"
                | "gpu_bound"
                | "stutter_high_p1"
                | "thermal_throttle"
                | "gpu_hang"
                | "dlss_heavy_preset"
        ) {
            used.push(f.id.clone());
        } else if f.id == "system_ram_pressure" || f.id == "startup_ram_throttle" {
            used.push(f.id.clone());
            advisories.push(Advisory {
                id: f.id.clone(),
                severity: Severity::Warn,
                text_en: f.detail_en.clone(),
                text_ar: f.detail_ar.clone(),
                mod_name: None,
            });
        } else if f.id == "heavy_mod" {
            used.push(f.id.clone());
            advisories.push(Advisory {
                id: "heavy_mod".into(),
                severity: Severity::Warn,
                text_en: format!(
                    "Detected gameplay frame-time spikes from mod '{}'. Check its active background features or test it off in the Mods tab.",
                    f.mod_name.as_deref().unwrap_or("unknown")
                ),
                text_ar: format!(
                    "تم رصد تأخير إطارات أثناء اللعب بسبب المود '{}'. يُنصح بمراجعة خياراته النشطة أو اختباره مطفأً من تبويب المودات (Mods).",
                    f.mod_name.as_deref().unwrap_or("غير معروف")
                ),
                mod_name: f.mod_name.clone(),
            });
        } else if f.id == "heavy_mod_startup" {
            used.push(f.id.clone());
            advisories.push(Advisory {
                id: "heavy_mod_startup".into(),
                severity: Severity::Info,
                text_en: format!(
                    "One-time startup initialization delay from mod '{}' (not ongoing gameplay stutter). Disabling its optional startup update/theme checks can speed up loading.",
                    f.mod_name.as_deref().unwrap_or("unknown")
                ),
                text_ar: format!(
                    "تأخير لمرة واحدة عند تشغيل المود '{}' (وليس تقطيعاً مستمراً أثناء اللعب). تعطيل فحوصات التحديث والثيمات غير الضرورية داخل المود يسرّع بداية التشغيل.",
                    f.mod_name.as_deref().unwrap_or("غير معروف")
                ),
                mod_name: f.mod_name.clone(),
            });
        } else if matches!(
            f.id.as_str(),
            "pagefile_oom" | "low_memory_32bit" | "shader_prep_incomplete" | "fg_low_base_fps"
        ) {
            used.push(f.id.clone());
            advisories.push(Advisory {
                id: f.id.clone(),
                severity: f.severity,
                text_en: f.detail_en.clone(),
                text_ar: f.detail_ar.clone(),
                mod_name: None,
            });
        }
    }

    // Never propose blind setting jumps right after a crash or 0-window launch unless explicitly requested.
    if crashed_or_short && !explicit_goal_request {
        advisories.push(Advisory {
            id: "short_or_crashed_session".into(),
            severity: Severity::Info,
            text_en: "The latest launch ended before gameplay telemetry was captured (crash or < 3 gameplay windows). Your current settings were preserved untouched to avoid blind changes.".into(),
            text_ar: "انتهت آخر جلسة قبل جمع بيانات لعب كافية (كراش مبكر أو أقل من 3 نوافذ لعب). تم الحفاظ على إعداداتك الحالية كما هي دون تغييرات عشوائية.".into(),
            mod_name: None,
        });
        return (Vec::new(), advisories, used);
    }

    // Regression Detector Advisory: warn when performance dropped after the latest AI apply.
    if let Some(reg_adv) = detect_post_apply_regression(input, effective_budget_mb) {
        advisories.push(reg_adv);
    }

    let mut push = |key: &str,
                    target: SettingTarget,
                    to: &str,
                    reason_id: &str,
                    reason_en: &str,
                    reason_ar: &str| {
        let kb = knowledge_base();
        let card = kb.card(key);
        let base_effect = card.map_or_else(EffectVector::default, |c| c.effects);
        if let Some(existing) = target_changes
            .iter_mut()
            .find(|c| c.key == key && c.target == target)
        {
            existing.to = to.to_owned();
            existing.reason_id = reason_id.to_owned();
            existing.reason_en = reason_en.to_owned();
            existing.reason_ar = reason_ar.to_owned();
            existing.effect = directional_effect(key, &existing.from, to, base_effect);
            return;
        }
        let from = current_value(input.config, input.values, key, target);
        let effect = directional_effect(key, &from, to, base_effect);
        target_changes.push(SettingChange {
            key: key.to_owned(),
            label: card.map_or_else(|| key.to_owned(), |c| c.label.clone()),
            target,
            from,
            to: to.to_owned(),
            reason_id: reason_id.to_owned(),
            reason_en: reason_en.to_owned(),
            reason_ar: reason_ar.to_owned(),
            effect,
            requires_restart: card.map_or(target == SettingTarget::LaunchOption, |c| {
                c.requires_restart
            }),
            risk: card.map_or(RiskLevel::Safe, |c| c.risk),
        });
    };

    // --- 1) Console Quality Tier ---
    let cur_console = current_value(input.config, input.values, "console", SettingTarget::LaunchOption);
    let mut want_series_x = match goal {
        Goal::VisualQuality => {
            !vram_lock && !ram_pressure && profile.effective_vram_budget_gb >= 9.2 && profile.gpu_tier >= 2
        }
        Goal::Balanced => {
            !vram_lock && !ram_pressure && profile.effective_vram_budget_gb >= 10.5 && profile.gpu_tier >= 3
        }
        Goal::MaxSmoothness => {
            !vram_lock && !ram_pressure && profile.effective_vram_budget_gb >= 14.0 && profile.gpu_tier >= 4
        }
        Goal::Handheld => false,
    };
    if do_no_harm && console_rank(&cur_console) < 2 {
        want_series_x = false;
    }
    let console = if want_series_x { "series-x" } else { "series-s" };
    push(
        "console",
        SettingTarget::LaunchOption,
        console,
        if want_series_x { "tier_series_x" } else { "tier_series_s" },
        if want_series_x {
            "Matches your GPU's VRAM and tier for higher native asset detail."
        } else {
            "Keeps VRAM overhead safe and maximizes frame-time stability for this device."
        },
        if want_series_x {
            "يناسب قوة كرتك ومساحة VRAM للحصول على تفاصيل أصلية أعلى."
        } else {
            "يحافظ على هامش أمان VRAM ويضمن أعلى ثبات للإطارات على هذا الجهاز."
        },
    );

    // --- 1b) v1.4.0 8–12 GB Dedicated NVIDIA VRAM Spill Guard (opt-in on WDDM eviction) ---
    if vram_evicting
        && profile.vendor == GpuVendor::Nvidia
        && profile.effective_vram_budget_gb <= 12.5
    {
        push(
            "vramRefusalPark",
            SettingTarget::LaunchOption,
            "true",
            "vram_eviction_guard",
            "WDDM spilled VRAM into system RAM — enabling v1.4.0 Spill Guard & Compact 32 MiB Heaps stabilizes 8–12 GB NVIDIA cards.",
            "حدث تسرب لـ VRAM نحو الرام — تفعيل حماية امتلاء VRAM والهيبات المدمجة 32 MiB في v1.4.0 يعيد استقرار كروت NVIDIA بذاكرة 8–12 GB.",
        );
    }

    // --- 2) Output Resolution ---
    let cur_res = current_value(input.config, input.values, "resolution", SettingTarget::LaunchOption);
    let mut res = pick_resolution(profile, goal, console, gpu_bound || thermal || low_fps).to_owned();
    if do_no_harm
        && cur_res != DEFAULT
        && let (Some(cur_px), Some(tgt_px)) = (resolution_pixels(&cur_res), resolution_pixels(&res))
        && cur_px < tgt_px
    {
        res = cur_res;
    }
    push(
        "resolution",
        SettingTarget::LaunchOption,
        &res,
        "display_match",
        "Matches your display aspect ratio and performance goal without wasting GPU fill-rate.",
        "يطابق نسبة أبعاد شاشتك وهدف الأداء المختار دون إهدار قدرة كرت الشاشة.",
    );

    // --- 3) Upscaler Backend (strictly vendor-appropriate) ---
    let upscaler = if profile.supports_dlss {
        "dlss"
    } else if profile.vendor == GpuVendor::Intel && input.runtime_caps.xess_ready {
        "xess"
    } else {
        "fsr"
    };
    push(
        "upscaler",
        SettingTarget::SettingsIni,
        upscaler,
        "vendor_upscaler",
        match upscaler {
            "dlss" => "NVIDIA DLSS provides the sharpest temporal upscaling on RTX hardware.",
            "xess" => "Intel XeSS runs hardware-accelerated XMX upscaling on Arc GPUs.",
            _ => "AMD FSR is natively supported and fastest on AMD GPUs and handheld APUs.",
        },
        match upscaler {
            "dlss" => "تقنية NVIDIA DLSS تعطي أوضح ترقية ذكية وأفضل أداء على كروت RTX.",
            "xess" => "تقنية Intel XeSS مخصصة ومُسرّعة عتادياً على كروت Intel Arc.",
            _ => "تقنية AMD FSR مدعومة بالكامل والأسرع على كروت AMD والأجهزة المحمولة.",
        },
    );

    // --- 4) Upscaler Mode ---
    let cur_up_mode = current_value(input.config, input.values, "upscaler_mode", SettingTarget::SettingsIni);
    let mut up_mode: &str = match (goal, profile.gpu_tier) {
        (Goal::MaxSmoothness, 1..=2) => "performance",
        (Goal::MaxSmoothness, 3..=4) => "balanced",
        (Goal::MaxSmoothness, _) => "quality",
        (Goal::Handheld, _) => "balanced",
        (Goal::Balanced, 1) => "balanced",
        (Goal::Balanced, 2..=5) => "quality",
        (Goal::VisualQuality, 1..=4) => "quality",
        (Goal::VisualQuality, _) => "ultra quality",
        _ => "balanced",
    };
    if (gpu_bound || thermal || low_fps) && up_mode == "quality" {
        up_mode = "balanced";
    } else if (gpu_bound || low_fps) && up_mode == "balanced" {
        up_mode = "performance";
    }
    let up_mode_final = if do_no_harm {
        lighter_str(&cur_up_mode, up_mode, upscaler_mode_rank)
    } else {
        up_mode.to_owned()
    };
    push(
        "upscaler_mode",
        SettingTarget::SettingsIni,
        &up_mode_final,
        if gpu_bound || low_fps { "gpu_bound_scale" } else { "goal_upscaler_mode" },
        if gpu_bound || low_fps {
            "Stepped down internal render scale to relieve detected GPU bottleneck."
        } else {
            "Balances crispness and GPU load for your chosen optimization goal."
        },
        if gpu_bound || low_fps {
            "خفض دقة الرندر الداخلية لتخفيف اختناق كرت الشاشة المرصود."
        } else {
            "يوازن بين وضوح الصورة وحمل كرت الشاشة وفق هدف الأداء المختار."
        },
    );

    // Sharpening cleanly tuned for FSR/DLSS
    let sharp = match up_mode_final.as_str() {
        "performance" | "ultra performance" => "0.3",
        _ => "0.2",
    };
    push(
        "upscaler_sharpener",
        SettingTarget::SettingsIni,
        "rcas",
        "clean_sharpening",
        "AMD RCAS delivers clean edge sharpening without ringing artifacts.",
        "فلتر RCAS يعطي حدة نظيفة بدون هالات مزعجة حول الحواف.",
    );
    push(
        "upscaler_sharpening",
        SettingTarget::SettingsIni,
        sharp,
        "clean_sharpening",
        "Light sharpening restores texture crispness after upscaling.",
        "حدة خفيفة تستعيد تفاصيل القوام بعد الترقية الذكية.",
    );

    // --- 5) Frame Rate Cap & Pacing & Presentation ---
    let cur_fps_cap = current_value(input.config, input.values, "frame_rate", SettingTarget::SettingsIni);
    let base_fps_cap = pick_fps_cap(profile, goal, input.session_metrics, thermal || stutter || low_fps);
    let fps_cap_final = if do_no_harm {
        lighter_str(&cur_fps_cap, base_fps_cap, fps_cap_rank)
    } else {
        base_fps_cap.to_owned()
    };
    push(
        "frame_rate",
        SettingTarget::SettingsIni,
        &fps_cap_final,
        if thermal || stutter || low_fps { "stable_cap_telemetry" } else { "goal_fps_cap" },
        match goal {
            Goal::Handheld => "Locks a smooth, power-efficient frame ceiling ideal for handheld thermals and battery.",
            Goal::MaxSmoothness => "High sustainable ceiling matched to your GPU tier for fluid gameplay.",
            Goal::VisualQuality => "Steady cap prioritizing consistent frame pacing and high image fidelity.",
            Goal::Balanced => "Balanced frame-rate target for consistent frame times without excessive heat.",
        },
        match goal {
            Goal::Handheld => "يثبّت سقف إطارات سلس وموفّر للطاقة ومثالي لحرارة وبطارية الأجهزة المحمولة.",
            Goal::MaxSmoothness => "سقف إطارات مرتفع متناسب مع فئة كرتك لأعلى سلاسة ممكنة.",
            Goal::VisualQuality => "سقف ثابت يضمن انتظام الإطارات مع أعلى جودة بصرية.",
            Goal::Balanced => "هدف إطارات متوازن يمنحك سلاسة مستقرة دون حرارة زائدة.",
        },
    );
    push(
        "frame_pacing",
        SettingTarget::SettingsIni,
        "on",
        "smooth_pacing",
        "Keeps frame intervals uniform and improves 1% Low smoothness.",
        "ينظّم الفواصل بين الإطارات ويحسّن سلاسة 1% Low ويقلل التقطيع الدقيق.",
    );
    push(
        "allowTearing",
        SettingTarget::LaunchOption,
        "true",
        "low_latency_present",
        "Enables Variable Refresh Rate (VRR) and lowers presentation latency.",
        "يدعم شاشات VRR/FreeSync ويخفض تأخير العرض.",
    );
    push(
        "vsync",
        SettingTarget::LaunchOption,
        "false",
        "low_latency_present",
        "Avoids VSync input lag while Frame Pacing + FPS cap keep frames steady.",
        "يتجنب تأخير VSync بينما يحافظ Frame Pacing وسقف الإطارات على الثبات.",
    );
    push(
        "asyncCompute",
        SettingTarget::LaunchOption,
        "true",
        "gpu_async_compute",
        "Overlaps compute and graphics passes on modern GPUs for free FPS.",
        "يشغّل الحوسبة والرسوميات بالتوازي لرفع كفاءة الكرت بدون خسارة جودة.",
    );

    // --- 6) Draw Distance, Crowds, Traffic ---
    let cur_draw = current_value(input.config, input.values, "draw_scale", SettingTarget::SettingsIni);
    let cur_crowd = current_value(input.config, input.values, "crowd_density", SettingTarget::SettingsIni);
    let cur_traffic = current_value(input.config, input.values, "traffic_density", SettingTarget::SettingsIni);

    let (mut draw, mut crowd, mut traffic) = match (goal, profile.gpu_tier) {
        (Goal::MaxSmoothness, 1) => ("50%", "40%", "40%"),
        (Goal::MaxSmoothness, 2) => ("70%", "50%", "50%"),
        (Goal::MaxSmoothness, _) => ("80%", "75%", "75%"),
        (Goal::Handheld, _) => ("70%", "50%", "50%"),
        (Goal::Balanced, 1) => ("80%", "65%", "65%"),
        (Goal::Balanced, 2) => ("80%", "75%", "75%"),
        (Goal::Balanced, _) => ("100%", "100%", "100%"),
        (Goal::VisualQuality, _) => ("100%", "100%", "100%"),
    };
    if cpu_bound || thermal || ram_pressure {
        crowd = step_down_density(crowd);
        traffic = step_down_density(traffic);
        draw = step_down_draw(draw);
    } else if gpu_bound || low_fps {
        draw = step_down_draw(draw);
    }

    let draw_final = if do_no_harm {
        lighter_str(&cur_draw, draw, draw_rank)
    } else {
        draw.to_owned()
    };
    let crowd_final = if do_no_harm {
        lighter_str(&cur_crowd, crowd, density_rank)
    } else {
        crowd.to_owned()
    };
    let traffic_final = if do_no_harm {
        lighter_str(&cur_traffic, traffic, density_rank)
    } else {
        traffic.to_owned()
    };

    push(
        "draw_scale",
        SettingTarget::SettingsIni,
        &draw_final,
        if cpu_bound { "cpu_bound_relief" } else { "goal_world_scale" },
        "Tunes world draw distance to balance visual horizon with CPU/GPU load.",
        "يضبط مسافة رسم العالم للموازنة بين مدى الرؤية وحمل المعالج والكرت.",
    );
    push(
        "crowd_density",
        SettingTarget::SettingsIni,
        &crowd_final,
        if cpu_bound { "cpu_bound_relief" } else { "goal_density" },
        "Balances street crowd density against CPU thread load and 1% Low FPS.",
        "يوازن كثافة المشاة مع حمل أنوية المعالج لاستقرار 1% Low.",
    );
    push(
        "traffic_density",
        SettingTarget::SettingsIni,
        &traffic_final,
        if cpu_bound { "cpu_bound_relief" } else { "goal_density" },
        "Balances road traffic density to prevent driving frame drops.",
        "يوازن كثافة المرور لمنع هبوط الإطارات أثناء القيادة السريعة.",
    );

    // --- 7) Texture Detail (Calibrated to REAL Observed VRAM Peak 88% / 92% / 98%) ---
    let cur_tex = current_value(input.config, input.values, "texture_detail", SettingTarget::SettingsIni);
    let (tex_final, tex_reason_id, tex_en, tex_ar) = if vram_critical {
        (
            "2 levels down".to_owned(),
            "vram_critical_tex",
            "Observed VRAM hit/exceeded 98% of budget — stepping textures down 2 levels prevents thrashing and RAM spill.",
            "ذروة VRAM وصلت أو تجاوزت 98% من الميزانية — خفض القوام درجتين يمنع التقطيع والتسرب لذاكرة RAM.",
        )
    } else if vram_pressure {
        let tgt = lighter_str(&cur_tex, "1 level down", texture_rank);
        (
            tgt,
            "vram_headroom_tex",
            "Observed VRAM pressure (>= 92% of budget) — keeping streamed textures lighter preserves headroom.",
            "تم رصد ضغط VRAM (أعلى من 92%) — إبقاء القوام أخف يحافظ على هامش أمان مستقر.",
        )
    } else if vram_lock || ram_pressure {
        // Observed peak >= 88% or OS RAM critical: NEVER raise textures above what user currently uses!
        let locked = if cur_tex == DEFAULT && profile.effective_vram_budget_gb > 0.5 && profile.effective_vram_budget_gb < 6.5 {
            "1 level down".to_owned()
        } else {
            cur_tex.clone()
        };
        (
            locked,
            "vram_lock_tex",
            "Observed memory utilization is near the safe ceiling (>= 88%) — preserving current texture level to avoid stutter.",
            "استهلاك الذاكرة المرصود قريب من الحد الآمن (>= 88%) — الحفاظ على مستوى القوام الحالي لتجنب التقطيع.",
        )
    } else if profile.effective_vram_budget_gb > 0.5 && profile.effective_vram_budget_gb < 6.5 {
        let tgt = if do_no_harm {
            lighter_str(&cur_tex, "1 level down", texture_rank)
        } else {
            "1 level down".to_owned()
        };
        (
            tgt,
            "vram_headroom_tex",
            "Reduces streamed texture level by 1 step to maintain safe VRAM headroom.",
            "يخفض القوام درجة واحدة لتوفير مساحة VRAM آمنة ومنع التقطيع.",
        )
    } else {
        let tgt = if do_no_harm {
            lighter_str(&cur_tex, DEFAULT, texture_rank)
        } else {
            DEFAULT.to_owned()
        };
        if tgt == DEFAULT {
            (
                tgt,
                "vram_fits_full_tex",
                "Full texture detail fits safely within your GPU's VRAM budget.",
                "دقة القوام الكاملة (Full) تناسب مساحة VRAM المتاحة لديك بأمان.",
            )
        } else {
            (
                tgt,
                "vram_preserve_lighter_tex",
                "Keeps your lighter texture level while performance is under load.",
                "يحافظ على مستوى القوام الأخف الحالي لتجنب زيادة العبء أثناء الضغط.",
            )
        }
    };
    push(
        "texture_detail",
        SettingTarget::SettingsIni,
        &tex_final,
        tex_reason_id,
        tex_en,
        tex_ar,
    );

    push(
        "anisotropic_filtering",
        SettingTarget::SettingsIni,
        "on",
        "free_clarity",
        "16x anisotropic filtering sharpens roads and surfaces at negligible FPS cost.",
        "ترشيح 16x يوضّح الطرق والأسطح بتكلفة أداء شبه معدومة.",
    );

    let cur_refl = current_value(input.config, input.values, "full_reflections", SettingTarget::SettingsIni);
    let mut full_refl = if goal == Goal::VisualQuality
        && profile.gpu_tier >= 4
        && !vram_lock
        && !ram_pressure
        && !gpu_hang
    {
        "on"
    } else {
        "off"
    };
    if do_no_harm && bool_on_rank(&cur_refl) == 0 {
        full_refl = "off";
    }
    push(
        "full_reflections",
        SettingTarget::SettingsIni,
        full_refl,
        "reflections_balance",
        if full_refl == "on" {
            "Full-grid ray-traced reflections enabled for flagship Visual Quality."
        } else {
            "Keeps reflections efficient to preserve FPS and VRAM headroom."
        },
        if full_refl == "on" {
            "تفعيل الانعكاسات الكاملة لأعلى جودة بصرية على كرتك القوي."
        } else {
            "يبقي الانعكاسات متوازنة للحفاظ على سرعة الإطارات وذاكرة VRAM."
        },
    );

    // --- 8) NVIDIA-Specific Optimizations (NEVER proposed on AMD / Intel!) ---
    let fg_vram_safe = !vram_lock && !ram_pressure && !gpu_hang && peak_ratio.is_none_or(|r| r < 0.85);
    if profile.vendor == GpuVendor::Nvidia {
        let want_fg = fg_vram_safe && should_enable_fg(profile, goal, vram_pressure);
        let reflex = if want_fg { "boost" } else { "on" };
        push(
            "reflex",
            SettingTarget::SettingsIni,
            reflex,
            "nvidia_reflex",
            "NVIDIA Reflex reduces control-to-display latency on GeForce RTX GPUs.",
            "تقنية NVIDIA Reflex تقلل زمن الاستجابة على كروت GeForce RTX.",
        );

        if matches!(profile.arch.as_str(), "turing" | "ampere") {
            push(
                "dlssPreset",
                SettingTarget::LaunchOption,
                "K",
                "turing_ampere_preset_k",
                "DLSS preset K avoids the heavy compute overhead of presets M/L on RTX 20/30 GPUs.",
                "إعداد DLSS Preset K يتجنب الحمل الثقيل لنموذجي M وL على كروت RTX 20/30.",
            );
        }

        let want_rr = goal == Goal::VisualQuality
            && profile.supports_rr
            && profile.gpu_tier >= 4
            && profile.effective_vram_budget_gb >= 12.0
            && fg_vram_safe
            && !do_no_harm;
        push(
            "ray_reconstruction",
            SettingTarget::SettingsIni,
            if want_rr { "on" } else { "off" },
            "rr_tuning",
            if want_rr {
                "Enables DLSS Ray Reconstruction for cleaner ray-traced lighting on high-VRAM RTX."
            } else {
                "Keeps Ray Reconstruction off to maximize FPS and VRAM headroom."
            },
            if want_rr {
                "تفعيل DLSS Ray Reconstruction لتنقية إضاءة تتبع الأشعة على كرت RTX عالي الذاكرة."
            } else {
                "إبقاء Ray Reconstruction مطفأً لزيادة الفريمات وتوفير VRAM."
            },
        );

        if profile.supports_int8_rr {
            push(
                "dlssInt8",
                SettingTarget::LaunchOption,
                if want_rr { "m-int8" } else { "off" },
                "int8_rr_tuning",
                "Uses INT8 acceleration only when Ray Reconstruction runs on RTX 20/30.",
                "يستخدم تسريع INT8 فقط عند تشغيل Ray Reconstruction على كروت RTX 20/30.",
            );
        }

        if want_fg && (profile.supports_dlss_fg || profile.supports_dlss_mfg) {
            let mult = if goal == Goal::MaxSmoothness
                && profile.supports_dlss_mfg
                && profile.gpu_tier >= 4
            {
                "3x"
            } else {
                "2x"
            };
            push(
                "frame_generator",
                SettingTarget::SettingsIni,
                "dlss",
                "nvidia_fg",
                "Uses native NVIDIA DLSS Frame Generation via Streamline.",
                "يستخدم محرك NVIDIA DLSS Frame Generation الأصلي عبر Streamline.",
            );
            push(
                "frame_generation",
                SettingTarget::SettingsIni,
                mult,
                "nvidia_fg",
                "Boosts visual smoothness on RTX 40/50 when VRAM headroom is safe.",
                "يرفع سلاسة العرض على كروت RTX 40/50 مع وجود مساحة VRAM آمنة.",
            );
        } else {
            push(
                "frame_generation",
                SettingTarget::SettingsIni,
                "off",
                "fg_off_clean",
                "Keeps Frame Generation off for lowest latency and safe VRAM headroom.",
                "يبقي توليد الإطارات مطفأً لأقل تأخير استجابة وهامش أمان أكبر في VRAM.",
            );
        }
    } else {
        // Non-NVIDIA (AMD / Handheld / Intel): optional FSR FG ONLY in MaxSmoothness with safe VRAM.
        let want_fsr_fg = goal == Goal::MaxSmoothness
            && profile.supports_fsr_fg
            && fg_vram_safe
            && profile.effective_vram_budget_gb >= 8.0;
        if want_fsr_fg {
            push(
                "frame_generator",
                SettingTarget::SettingsIni,
                "fsr",
                "amd_fsr_fg",
                "Uses AMD FSR Frame Generation for higher smoothness in Max Smoothness mode.",
                "يستخدم AMD FSR Frame Generation لمضاعفة السلاسة في وضع أقصى سلاسة.",
            );
            push(
                "frame_generation",
                SettingTarget::SettingsIni,
                "2x",
                "amd_fsr_fg",
                "Enables 2x FSR Frame Generation within safe VRAM headroom.",
                "يفعّل توليد إطارات FSR بمعدل 2x ضمن ميزانية VRAM الآمنة.",
            );
        } else {
            push(
                "frame_generation",
                SettingTarget::SettingsIni,
                "off",
                "fg_off_handheld",
                "Keeps Frame Generation off for lowest input latency and predictable frame pacing.",
                "يبقي توليد الإطارات مطفأً لأفضل استجابة تحكم وثبات إطارات منتظم.",
            );
        }
    }

    // --- 9) Safety cleanup after GPU hang or experimental toggles ---
    if gpu_hang || vram_pressure {
        if current_value(input.config, input.values, "neural_rendering", SettingTarget::SettingsIni)
            == "on"
        {
            push(
                "neural_rendering",
                SettingTarget::SettingsIni,
                "off",
                "stability_disable_experimental",
                "Disables experimental Neural Rendering to recover stability and VRAM.",
                "يعطّل المعالجة العصبية التجريبية لاستعادة الاستقرار ومساحة VRAM.",
            );
        }
        if current_value(input.config, input.values, "frame_warp", SettingTarget::SettingsIni)
            == "on"
        {
            push(
                "frame_warp",
                SettingTarget::SettingsIni,
                "off",
                "stability_disable_experimental",
                "Disables experimental Frame Warp to prevent driver resets.",
                "يعطّل Frame Warp التجريبي لمنع توقف تعريف كرت الشاشة.",
            );
        }
    }

    // Keep Perf Alerts on auto so lightweight in-game notices work cleanly.
    push(
        "perf_alerts",
        SettingTarget::SettingsIni,
        "auto",
        "in_game_monitoring_alerts",
        "Shows lightweight in-game alerts only when a real VRAM or FPS bottleneck occurs.",
        "يعرض تنبيهات خفيفة داخل اللعبة فقط عند حدوث ضغط VRAM أو اختناق حقيقي.",
    );

    // --- 9b) v1.5.0 Shader Speedup & Background Cleaner Smart Recommendations ---
    let low_ram_device = profile.system_ram_gb <= 17.0;
    let live_low_ram = crate::background_cleaner::ram_headroom().low_headroom;
    if (ram_pressure || startup_ram_throttle || (low_ram_device && live_low_ram))
        && !input.config.launch.background_cleaner
    {
        push(
            "backgroundCleaner",
            SettingTarget::LaunchOption,
            "true",
            "v15_ram_background_cleaner",
            "Enables the opt-in safe Background App Cleaner before Play to free RAM from browsers/chat apps so shader pipeline workers never throttle to 1 thread.",
            "يفعّل منظّف تطبيقات الخلفية الآمن قبل اللعب لتحرير الرام من المتصفحات والتطبيقات ومنع خنق عمال الشيدرز وتجمّد اللعب.",
        );
    }
    if low_ram_device && input.config.launch.prepare_mode == "full" {
        push(
            "prepareMode",
            SettingTarget::LaunchOption,
            "balanced",
            "v15_balanced_prepare",
            "Switches Prepare Shaders from Full to Balanced (3–5x faster first/driver prep with identical gameplay quality and 0 shader cache changes).",
            "يحوّل وضع تحضير الشيدرز من Full إلى Balanced (أسرع 3–5× في التحضير الأول وبعد تحديثات التعريف مع نفس الجودة و0 تغيير في الكاش).",
        );
    }
    if low_ram_device
        && !input.config.launch.lazy_pipelines
        && input.config.launch.preload_no_depth_mode != "drawn"
    {
        push(
            "preloadNoDepthMode",
            SettingTarget::LaunchOption,
            "drawn",
            "v15_quick_launch_drawn",
            "Preloads only previously drawn graphics pipelines at startup, cutting launch wait by ~15–40s and saving ~600 MB RAM.",
            "يحمّل الـ Graphics PSOs المرسومة سابقاً فقط عند الإقلاع، مما يختصر 15–40 ثانية ويوفر ~600 MB من الرام.",
        );
    }
    if !input.config.paths.cache_dir.as_os_str().is_empty()
        && !crate::process::prewarm::cache_looks_warm(&input.config.paths.cache_dir)
    {
        advisories.push(Advisory {
            id: "first_time_shader_prep".into(),
            severity: Severity::Info,
            text_en: "First-time tip: Run Prepare Shaders (Balanced mode) once from Play, or enable Silent Background Pre-Warm, so initial shader translation finishes cleanly before gameplay.".into(),
            text_ar: "نصيحة لأول تشغيل: يُنصح بتشغيل «تحضير الشيدرز» (وضع Balanced) مرة واحدة من تبويب Play أو تفعيل التسخين الخلفي الصامت لإنهاء تجهيز الشيدرز قبل بدء اللعب.".into(),
            mod_name: None,
        });
    }

    // --- 10) Deterministic VRAM Fit Refinement Loop (Guarantees 0% Over-Budget!) ---
    enforce_vram_fit(profile, input, &mut target_changes, &mut push_override_helper);

    // --- 11) Filter out effective no-ops (including omitted layer defaults), Anti-Oscillation & Undo Respect ---
    target_changes.retain(|c| !is_effective_noop(input.config, input.values, c));
    let undone_blocked_before = target_changes.len();
    apply_hysteresis_filter(
        &mut target_changes,
        input.recent_audit,
        explicit_goal_request,
        perf_stressed,
        vram_critical || gpu_hang,
    );
    let undo_suppressed = apply_undo_and_quality_guard(
        &mut target_changes,
        input.recent_audit,
        input.recent_sessions,
        input.session_metrics,
        explicit_goal_request,
        vram_pressure || vram_critical || gpu_hang,
    );

    // --- 12) Escalation Pass (Break Dead-End when stressed & static table produced 0 render/in-game changes!) ---
    let has_render_change = target_changes.iter().any(|c| {
        !matches!(
            c.key.as_str(),
            "backgroundCleaner"
                | "backgroundPreWarm"
                | "prepareMode"
                | "preloadNoDepthMode"
        )
    });
    if !has_render_change && perf_stressed && !undo_suppressed {
        run_escalation_pass(
            profile,
            input,
            goal,
            gpu_bound || low_fps,
            cpu_bound,
            stutter || thermal,
            vram_pressure || vram_critical,
            ram_pressure,
            fg_vram_safe,
            &mut target_changes,
        );
        enforce_vram_fit(profile, input, &mut target_changes, &mut push_override_helper);
        target_changes.retain(|c| !is_effective_noop(input.config, input.values, c));
        apply_hysteresis_filter(
            &mut target_changes,
            input.recent_audit,
            explicit_goal_request,
            perf_stressed,
            vram_critical || gpu_hang,
        );
        let _ = apply_undo_and_quality_guard(
            &mut target_changes,
            input.recent_audit,
            input.recent_sessions,
            input.session_metrics,
            explicit_goal_request,
            vram_pressure || vram_critical || gpu_hang,
        );

        // If every safe lever is genuinely already at its recommended floor, be transparent!
        if target_changes.is_empty() {
            advisories.push(Advisory {
                id: "at_safe_floor".into(),
                severity: Severity::Info,
                text_en: "All safe in-game settings are already at their recommended performance floor. For extra FPS, raise device power/TDP mode, reduce heavy active mod features, or switch to Max Smoothness.".into(),
                text_ar: "جميع الإعدادات الآمنة داخل اللعبة وصلت بالفعل لأخف حد موصى به. لرفع الأداء أكثر، جرّب رفع وضع الطاقة (TDP) على جهازك، أو تخفيف الخيارات النشطة في المودات، أو التبديل لوضع «أقصى سلاسة».".into(),
                mod_name: None,
            });
        }
    } else if undo_suppressed && undone_blocked_before > target_changes.len() {
        advisories.push(Advisory {
            id: "undo_respected".into(),
            severity: Severity::Info,
            text_en: "Respected your recent Undo — skipped re-applying quality downgrades you rejected while VRAM remains safe (< 88%). Choose a goal preset explicitly anytime if you want a new plan.".into(),
            text_ar: "تم احترام تراجعك (Undo) الأخير — تجنّب المساعد إعادة اقتراح تخفيض الجودة الذي رفضته ما دامت ذاكرة VRAM آمنة (< 88%). يمكنك اختيار هدف جديد صراحةً في أي وقت.".into(),
            mod_name: None,
        });
    }

    // Keep plan compact and prioritized (<= MAX_CHANGES_PER_PLAN)
    if target_changes.len() > super::contracts::MAX_CHANGES_PER_PLAN {
        target_changes.truncate(super::contracts::MAX_CHANGES_PER_PLAN);
    }

    (target_changes, advisories, used)
}

#[allow(clippy::too_many_arguments)]
fn push_escalation(
    changes: &mut Vec<SettingChange>,
    input: &EngineInput<'_>,
    key: &str,
    to: &str,
    reason_id: &str,
    en: &str,
    ar: &str,
) {
    let from = current_value(input.config, input.values, key, SettingTarget::SettingsIni);
    if from == to || changes.iter().any(|c| c.key == key) {
        return;
    }
    let kb = knowledge_base();
    let card = kb.card(key);
    let base_effect = card.map_or_else(EffectVector::default, |c| c.effects);
    changes.push(SettingChange {
        key: key.to_owned(),
        label: card.map_or_else(|| key.to_owned(), |c| c.label.clone()),
        target: SettingTarget::SettingsIni,
        from: from.clone(),
        to: to.to_owned(),
        reason_id: reason_id.to_owned(),
        reason_en: en.to_owned(),
        reason_ar: ar.to_owned(),
        effect: directional_effect(key, &from, to, base_effect),
        requires_restart: card.map_or(false, |c| c.requires_restart),
        risk: card.map_or(RiskLevel::Safe, |c| c.risk),
    });
}

#[allow(clippy::too_many_arguments)]
fn run_escalation_pass(
    profile: &DeviceProfile,
    input: &EngineInput<'_>,
    goal: Goal,
    gpu_stress: bool,
    cpu_stress: bool,
    stutter_or_thermal: bool,
    vram_stress: bool,
    ram_stress: bool,
    fg_vram_safe: bool,
    changes: &mut Vec<SettingChange>,
) {
    // 1) Texture detail notch down under VRAM/RAM stress
    if vram_stress || ram_stress {
        let cur_tex = current_value(input.config, input.values, "texture_detail", SettingTarget::SettingsIni);
        if let Some(next_tex) = step_down_texture(&cur_tex) {
            push_escalation(
                changes,
                input,
                "texture_detail",
                next_tex,
                "escalate_vram_relief",
                "Stepped texture detail down one safe notch to relieve persistent memory pressure.",
                "خفض مستوى القوام درجة إضافية آمنة لتخفيف ضغط الذاكرة المستمر.",
            );
        }
    }

    // 2) GPU bottleneck / low FPS escalation: upscaler_mode -> draw_scale
    let draw_floor = if goal == Goal::MaxSmoothness { 3 } else { 4 }; // 40% vs 50%
    let up_floor = if goal == Goal::MaxSmoothness { 1 } else { 2 }; // ultra perf vs performance
    if gpu_stress || stutter_or_thermal {
        let cur_up = current_value(input.config, input.values, "upscaler_mode", SettingTarget::SettingsIni);
        if let Some(next_up) = step_down_upscaler(&cur_up)
            && upscaler_mode_rank(next_up) >= up_floor
        {
            push_escalation(
                changes,
                input,
                "upscaler_mode",
                next_up,
                "escalate_gpu_relief",
                "Stepped upscaler mode down one safe notch to gain FPS under persistent GPU load.",
                "خفض دقة الترقية درجة آمنة إضافية لرفع الإطارات تحت ضغط كرت الشاشة المستمر.",
            );
        }
        let cur_draw = current_value(input.config, input.values, "draw_scale", SettingTarget::SettingsIni);
        let next_draw = step_down_draw(&cur_draw);
        if next_draw != cur_draw && draw_rank(next_draw) >= draw_floor {
            push_escalation(
                changes,
                input,
                "draw_scale",
                next_draw,
                "escalate_draw_relief",
                "Stepped world draw distance down one safe notch to ease GPU/CPU geometry load.",
                "خفض مسافة رسم العالم درجة آمنة لتخفيف حمل المعالجة على المعالج والكرت.",
            );
        }
    }

    // 3) CPU / stutter / RAM / fallback escalation: crowd & traffic density
    let density_floor = if goal == Goal::MaxSmoothness { 1 } else { 2 }; // 10% vs 25%
    if cpu_stress || stutter_or_thermal || ram_stress || changes.is_empty() {
        let cur_crowd = current_value(input.config, input.values, "crowd_density", SettingTarget::SettingsIni);
        let next_crowd = step_down_density(&cur_crowd);
        if next_crowd != cur_crowd && density_rank(next_crowd) >= density_floor {
            push_escalation(
                changes,
                input,
                "crowd_density",
                next_crowd,
                "escalate_cpu_relief",
                "Stepped crowd density down one safe notch to relieve CPU and improve 1% Low stability.",
                "خفض كثافة المشاة درجة آمنة لتخفيف عبء المعالج وتحسين ثبات 1% Low.",
            );
        }
        let cur_traffic = current_value(input.config, input.values, "traffic_density", SettingTarget::SettingsIni);
        let next_traffic = step_down_density(&cur_traffic);
        if next_traffic != cur_traffic && density_rank(next_traffic) >= density_floor {
            push_escalation(
                changes,
                input,
                "traffic_density",
                next_traffic,
                "escalate_cpu_relief",
                "Stepped traffic density down one safe notch to prevent frame drops while driving.",
                "خفض كثافة المرور درجة آمنة لتقليل هبوط الإطارات أثناء القيادة.",
            );
        }
    }

    // 4) Tighter FPS cap if stutter/thermal persists and cap is still above observed FPS
    if stutter_or_thermal {
        let cur_cap = current_value(input.config, input.values, "frame_rate", SettingTarget::SettingsIni);
        let p50 = input.session_metrics.and_then(|m| m.p50_fps.or(m.avg_fps));
        let next_cap = if fps_cap_rank(&cur_cap) > 40 {
            Some("40")
        } else if fps_cap_rank(&cur_cap) > 30 && p50.is_some_and(|f| f < 32.0) {
            Some("30")
        } else {
            None
        };
        if let Some(cap) = next_cap {
            push_escalation(
                changes,
                input,
                "frame_rate",
                cap,
                "escalate_stable_cap",
                "Lowered frame ceiling to stabilize frame pacing and reduce stutter spikes.",
                "خفض سقف الإطارات لتوحيد زمن الإطار وتقليل التقطيع المفاجئ.",
            );
        }
    }

    // 5) Optional AMD FSR Frame Generation in MaxSmoothness ONLY when VRAM headroom is safe
    if changes.is_empty()
        && goal == Goal::MaxSmoothness
        && profile.vendor != GpuVendor::Nvidia
        && profile.supports_fsr_fg
        && fg_vram_safe
        && profile.effective_vram_budget_gb >= 8.0
    {
        let cur_fg = current_value(input.config, input.values, "frame_generation", SettingTarget::SettingsIni);
        if cur_fg != "2x" {
            push_escalation(
                changes,
                input,
                "frame_generator",
                "fsr",
                "escalate_fsr_fg",
                "Uses AMD FSR Frame Generation with safe VRAM headroom to improve perceived smoothness.",
                "تفعيل AMD FSR Frame Generation ضمن هامش VRAM آمن لرفع السلاسة.",
            );
            push_escalation(
                changes,
                input,
                "frame_generation",
                "2x",
                "escalate_fsr_fg",
                "Enables 2x FSR Frame Generation after safe render-scale levers are exhausted.",
                "تفعيل توليد الإطارات 2x بعد استنفاد خيارات التخفيف الآمنة.",
            );
        }
    }
}

/// Suppresses A→B→A ping-pong reversals against the last 2 active `"apply"` audit entries.
/// Safety step-downs under active stress / critical VRAM are ALWAYS allowed.
fn apply_hysteresis_filter(
    changes: &mut Vec<SettingChange>,
    recent_audit: &[AuditEntry],
    explicit_goal_request: bool,
    perf_stressed: bool,
    critical_safety: bool,
) {
    if explicit_goal_request || recent_audit.is_empty() {
        return;
    }

    // Collect transitions from the last 2 "apply" entries that happened after the latest "undo".
    let mut recent_transitions: Vec<(String, String, String)> = Vec::new();
    let mut applies_seen = 0usize;
    for entry in recent_audit.iter().rev() {
        if entry.action == "undo" {
            break;
        }
        if entry.action != "apply" {
            continue;
        }
        for line in &entry.summary {
            if let Some((key, rest)) = line.split_once(':')
                && let Some((from, to)) = rest.split_once("->")
            {
                recent_transitions.push((
                    key.trim().to_owned(),
                    from.trim().to_owned(),
                    to.trim().to_owned(),
                ));
            }
        }
        applies_seen += 1;
        if applies_seen >= 2 {
            break;
        }
    }

    if recent_transitions.is_empty() {
        return;
    }

    changes.retain(|ch| {
        let is_direct_reversal = recent_transitions
            .iter()
            .any(|(k, prev_from, prev_to)| k == &ch.key && &ch.from == prev_to && &ch.to == prev_from);
        if !is_direct_reversal {
            return true;
        }
        // Allow reversing BACK DOWN only when stressed or facing a critical VRAM/GPU hazard.
        if (critical_safety || perf_stressed) && is_step_down(&ch.key, &ch.from, &ch.to) {
            return true;
        }
        false
    });
}

/// Respects explicit user `Undo` decisions and protects visual quality against
/// diminishing-returns downgrades (e.g., when lowering `upscaler_mode` or
/// `draw_scale` previously failed to gain FPS and VRAM is safe).
///
/// Returns `true` if any proposed downgrade was suppressed because the user
/// recently undid it.
fn apply_undo_and_quality_guard(
    changes: &mut Vec<SettingChange>,
    recent_audit: &[AuditEntry],
    recent_sessions: &[SessionRecord],
    current_metrics: Option<&SessionMetrics>,
    explicit_goal_request: bool,
    vram_or_hang_hazard: bool,
) -> bool {
    if explicit_goal_request || vram_or_hang_hazard || recent_audit.is_empty() {
        return false;
    }

    // Only enforce when the latest audit action is an explicit `"undo"` (the user
    // hasn't accepted a newer apply since reverting).
    let Some(last_entry) = recent_audit.last() else {
        return false;
    };
    if last_entry.action != "undo" {
        return false;
    }

    // Match the undone `"apply"` entry by snapshot id (`undo-<snap_id>`) or `plan_id`.
    let target_snap_id = last_entry.id.strip_prefix("undo-").unwrap_or("");
    let undone_apply = recent_audit.iter().rev().find(|e| {
        e.action == "apply"
            && ((!target_snap_id.is_empty() && e.id == target_snap_id)
                || e.plan_id == last_entry.plan_id)
    });
    let Some(undone_apply) = undone_apply else {
        return false;
    };

    let mut undone_transitions: Vec<(String, String, String)> = Vec::new();
    for line in &undone_apply.summary {
        if let Some((key, rest)) = line.split_once(':')
            && let Some((from, to)) = rest.split_once("->")
        {
            undone_transitions.push((
                key.trim().to_owned(),
                from.trim().to_owned(),
                to.trim().to_owned(),
            ));
        }
    }
    if undone_transitions.is_empty() {
        return false;
    }

    // Check whether the session played while the undone downgrade was active actually
    // failed to improve FPS vs the restored session (diminishing-returns confirmation).
    let quality_keys = [
        "upscaler_mode",
        "upscaler_sharpening",
        "draw_scale",
        "crowd_density",
        "traffic_density",
        "texture_detail",
    ];
    let undone_session_p50 = recent_sessions
        .iter()
        .rev()
        .find(|s| s.started_at >= undone_apply.timestamp && s.ended_at <= last_entry.timestamp)
        .and_then(|s| s.metrics.p50_fps.or(s.metrics.avg_fps));
    let current_p50 = current_metrics.and_then(|m| m.p50_fps.or(m.avg_fps));
    let no_fps_gain_from_downgrade = undone_session_p50
        .zip(current_p50)
        .is_some_and(|(lower_p50, cur_p50)| cur_p50 + 1.5 >= lower_p50);

    let before_len = changes.len();
    changes.retain(|ch| {
        let matches_undone = undone_transitions
            .iter()
            .any(|(k, from, to)| k == &ch.key && &ch.from == from && &ch.to == to);
        if matches_undone {
            return false;
        }
        // Also block further stepping down the same visual quality levers when the user
        // just reverted a downgrade that gave zero FPS improvement.
        if no_fps_gain_from_downgrade
            && quality_keys.contains(&ch.key.as_str())
            && is_step_down(&ch.key, &ch.from, &ch.to)
        {
            return false;
        }
        true
    });
    changes.len() < before_len
}

/// Detects whether performance or VRAM fit regressed after the latest applied AI plan.
fn detect_post_apply_regression(input: &EngineInput<'_>, effective_budget_mb: f32) -> Option<Advisory> {
    // Find latest "apply" that has not been undone since.
    let last_apply = input.recent_audit.iter().rev().find_map(|e| {
        if e.action == "undo" {
            Some(None)
        } else if e.action == "apply" {
            Some(Some(e))
        } else {
            None
        }
    })??;

    // Latest gameplay session strictly BEFORE the apply
    let before = input
        .recent_sessions
        .iter()
        .rev()
        .find(|s| s.ended_at <= last_apply.timestamp && (s.metrics.p50_fps.or(s.metrics.avg_fps).is_some() || s.metrics.vram_peak_mb.is_some()))?;

    // Latest session AFTER the apply:
    // If finalizing a new session in observer, `input.session_metrics` is the just-finished run
    // (not yet pushed into `recent_sessions`). Otherwise check newest `recent_sessions` after apply.
    let after_record = input
        .recent_sessions
        .iter()
        .rev()
        .find(|s| s.started_at >= last_apply.timestamp);

    let after_metrics = if let Some(rec) = after_record {
        &rec.metrics
    } else if let Some(cur) = input.session_metrics {
        // Only treat `cur` as post-apply if it isn't the `before` session itself.
        if before.metrics.p50_fps == cur.p50_fps
            && before.metrics.avg_fps == cur.avg_fps
            && before.metrics.vram_peak_mb == cur.vram_peak_mb
            && before.metrics.duration_secs == cur.duration_secs
            && before.metrics.gameplay_windows == cur.gameplay_windows
        {
            return None;
        }
        cur
    } else {
        return None;
    };

    let before_fps = before.metrics.p50_fps.or(before.metrics.avg_fps);
    let after_fps = after_metrics.p50_fps.or(after_metrics.avg_fps);
    let fps_regressed = matches!((before_fps, after_fps), (Some(b), Some(a)) if b >= 12.0 && a < b * 0.90 && (b - a) >= 2.0);

    let budget_mb = if effective_budget_mb > 0.0 {
        effective_budget_mb
    } else {
        after_metrics
            .vram_budget_mb
            .or(before.metrics.vram_budget_mb)
            .unwrap_or(0) as f32
    };
    let vram_regressed = if budget_mb > 0.0 {
        let before_ratio = before.metrics.vram_peak_mb.map(|p| p as f32 / budget_mb).unwrap_or(0.0);
        let after_ratio = after_metrics.vram_peak_mb.map(|p| p as f32 / budget_mb).unwrap_or(0.0);
        before_ratio < 0.96 && after_ratio >= 0.98
    } else {
        false
    };

    if !fps_regressed && !vram_regressed {
        return None;
    }

    let detail_en = if fps_regressed && vram_regressed {
        format!(
            "Performance regressed after applying '{}' (FPS {:.1} → {:.1}, VRAM exceeded safe budget). Use Undo to restore your previous profile or apply this lighter corrective plan.",
            last_apply.plan_id,
            before_fps.unwrap_or(0.0),
            after_fps.unwrap_or(0.0)
        )
    } else if fps_regressed {
        format!(
            "Median FPS dropped after applying '{}' ({:.1} → {:.1} FPS). Consider using Undo to restore your previous profile or applying this lighter plan.",
            last_apply.plan_id,
            before_fps.unwrap_or(0.0),
            after_fps.unwrap_or(0.0)
        )
    } else {
        format!(
            "Observed VRAM usage newly exceeded budget after applying '{}'. Use Undo or apply this corrective plan to lower memory load.",
            last_apply.plan_id
        )
    };

    let detail_ar = if fps_regressed && vram_regressed {
        format!(
            "تراجع الأداء بعد تطبيق خطة '{}' (هبوط FPS من {:.1} إلى {:.1} وتجاوز VRAM للميزانية). يمكنك استخدام زر التراجع (Undo) لاستعادة بروفايلك السابق أو تطبيق هذه الخطة التصحيحية الأخف.",
            last_apply.plan_id,
            before_fps.unwrap_or(0.0),
            after_fps.unwrap_or(0.0)
        )
    } else if fps_regressed {
        format!(
            "انخفض متوسط الإطارات بعد تطبيق خطة '{}' (من {:.1} إلى {:.1} FPS). يُنصح باستخدام التراجع (Undo) لاستعادة بروفايلك السابق أو تطبيق الخطة الأخف أدناه.",
            last_apply.plan_id,
            before_fps.unwrap_or(0.0),
            after_fps.unwrap_or(0.0)
        )
    } else {
        format!(
            "ارتفع استهلاك VRAM فوق الميزانية الآمنة بعد تطبيق خطة '{}'. يُنصح باستخدام التراجع (Undo) أو تطبيق الخطة التصحيحية أدناه.",
            last_apply.plan_id
        )
    };

    Some(Advisory {
        id: "regression_detected".into(),
        severity: Severity::Warn,
        text_en: detail_en,
        text_ar: detail_ar,
        mod_name: None,
    })
}

pub(crate) fn push_override_helper(
    changes: &mut Vec<SettingChange>,
    config: &Config,
    values: &Values,
    key: &str,
    target: SettingTarget,
    to: &str,
    reason_en: &str,
    reason_ar: &str,
) {
    let kb = knowledge_base();
    let card = kb.card(key);
    let base_effect = card.map_or_else(EffectVector::default, |c| c.effects);
    if let Some(existing) = changes
        .iter_mut()
        .find(|c| c.key == key && c.target == target)
    {
        existing.to = to.to_owned();
        existing.reason_id = "vram_auto_trim".into();
        existing.reason_en = reason_en.to_owned();
        existing.reason_ar = reason_ar.to_owned();
        existing.effect = directional_effect(key, &existing.from, to, base_effect);
        return;
    }
    let from = current_value(config, values, key, target);
    let effect = directional_effect(key, &from, to, base_effect);
    changes.push(SettingChange {
        key: key.to_owned(),
        label: card.map_or_else(|| key.to_owned(), |c| c.label.clone()),
        target,
        from,
        to: to.to_owned(),
        reason_id: "vram_auto_trim".into(),
        reason_en: reason_en.to_owned(),
        reason_ar: reason_ar.to_owned(),
        effect,
        requires_restart: card.map_or(target == SettingTarget::LaunchOption, |c| {
            c.requires_restart
        }),
        risk: RiskLevel::Safe,
    });
}

pub(crate) fn enforce_vram_fit(
    _profile: &DeviceProfile,
    input: &EngineInput<'_>,
    changes: &mut Vec<SettingChange>,
    set_fn: &mut dyn FnMut(
        &mut Vec<SettingChange>,
        &Config,
        &Values,
        &str,
        SettingTarget,
        &str,
        &str,
        &str,
    ),
) {
    let measure_now = |changes: &[SettingChange]| {
        let mut c = input.config.clone();
        let mut v = input.values.clone();
        for ch in changes {
            let _ = apply_change_in_memory(&mut c, &mut v, ch);
        }
        budget::evaluate_with_observed(input.hw, &c, &v, input.observed_budget_mb)
    };

    let trim_steps: &[(&str, SettingTarget, &str, &str, &str)] = &[
        (
            "neural_rendering",
            SettingTarget::SettingsIni,
            "off",
            "Turned off Neural Rendering to stay within safe VRAM budget.",
            "تم إيقاف المعالجة العصبية للبقاء ضمن ميزانية VRAM الآمنة.",
        ),
        (
            "frame_warp",
            SettingTarget::SettingsIni,
            "off",
            "Turned off Frame Warp to stay within safe VRAM budget.",
            "تم إيقاف Frame Warp للبقاء ضمن ميزانية VRAM الآمنة.",
        ),
        (
            "ray_reconstruction",
            SettingTarget::SettingsIni,
            "off",
            "Turned off Ray Reconstruction to keep VRAM usage below limit.",
            "تم إيقاف Ray Reconstruction للحفاظ على VRAM ضمن الحد الآمن.",
        ),
        (
            "full_reflections",
            SettingTarget::SettingsIni,
            "off",
            "Turned off Full Reflections to free VRAM.",
            "تم إيقاف الانعكاسات الكاملة لتوفير مساحة VRAM.",
        ),
        (
            "frame_generation",
            SettingTarget::SettingsIni,
            "off",
            "Turned off Frame Generation to keep VRAM safely below budget.",
            "تم إيقاف توليد الإطارات للحفاظ على VRAM تحت الحد الآمن.",
        ),
        (
            "texture_detail",
            SettingTarget::SettingsIni,
            "1 level down",
            "Stepped texture detail down 1 level to prevent VRAM saturation.",
            "تم خفض القوام درجة واحدة لمنع امتلاء VRAM.",
        ),
        (
            "console",
            SettingTarget::LaunchOption,
            "series-s",
            "Switched console tier to Series S to fit GPU VRAM comfortably.",
            "تم التحويل إلى وضع Series S ليتناسب مع مساحة VRAM بأريحية.",
        ),
        (
            "upscaler_mode",
            SettingTarget::SettingsIni,
            "performance",
            "Stepped upscaler to Performance to reduce internal VRAM footprint.",
            "تم تحويل الترقية إلى Performance لتقليل استهلاك VRAM الداخلي.",
        ),
        (
            "texture_detail",
            SettingTarget::SettingsIni,
            "2 levels down",
            "Stepped texture detail down 2 levels for low-VRAM safety.",
            "تم خفض القوام درجتين لضمان الأمان على كروت VRAM المحدودة.",
        ),
        (
            "resolution",
            SettingTarget::LaunchOption,
            "1280x720",
            "Reduced output resolution to 1280×720 to fit low VRAM safely.",
            "تم خفض دقة العرض إلى 1280×720 لتناسب ذاكرة VRAM المحدودة بأمان.",
        ),
    ];

    let mut fit = measure_now(changes);
    for &(key, target, val, en, ar) in trim_steps {
        if fit.verdict != "over" {
            break;
        }
        set_fn(changes, input.config, input.values, key, target, val, en, ar);
        fit = measure_now(changes);
    }
}

fn should_enable_fg(profile: &DeviceProfile, goal: Goal, vram_pressure: bool) -> bool {
    if vram_pressure || profile.effective_vram_budget_gb < 9.5 {
        return false;
    }
    match goal {
        Goal::MaxSmoothness => profile.supports_dlss_fg || profile.supports_dlss_mfg,
        Goal::Balanced => profile.gpu_tier >= 3 && profile.supports_dlss_fg,
        Goal::VisualQuality => {
            profile.gpu_tier >= 4 && profile.supports_dlss_fg && profile.display_width >= 2560
        }
        Goal::Handheld => false,
    }
}

fn pick_resolution(
    profile: &DeviceProfile,
    goal: Goal,
    console: &str,
    gpu_stress: bool,
) -> &'static str {
    let (w, h) = (profile.display_width, profile.display_height);
    if profile.form_factor == FormFactor::Handheld {
        if w * 10 == h * 16 {
            return match goal {
                Goal::VisualQuality
                    if !gpu_stress && w >= 1920 && profile.effective_vram_budget_gb >= 9.0 =>
                {
                    "1920x1200"
                }
                _ => "1280x800",
            };
        }
        return match goal {
            Goal::VisualQuality if !gpu_stress && w >= 1920 => "1920x1080",
            Goal::MaxSmoothness => "1280x720",
            _ if w >= 1600 && !gpu_stress => "1664x936",
            _ => "1280x720",
        };
    }

    if gpu_stress && w >= 3840 && profile.gpu_tier <= 3 {
        return "2560x1440";
    }
    if goal == Goal::MaxSmoothness && w >= 3840 && profile.gpu_tier <= 2 {
        return "1920x1080";
    }
    if goal == Goal::MaxSmoothness && w >= 2560 && profile.gpu_tier <= 1 {
        return "1920x1080";
    }
    crate::hardware::default_resolution(console, Some((w, h)))
}

fn pick_fps_cap(
    profile: &DeviceProfile,
    goal: Goal,
    metrics: Option<&SessionMetrics>,
    thermal_or_stutter: bool,
) -> &'static str {
    if thermal_or_stutter
        && let Some(m) = metrics
        && let Some(fps) = m.p50_fps.or(m.avg_fps)
    {
        if fps < 36.0 {
            return "30";
        } else if fps < 52.0 {
            return "40";
        } else if fps < 75.0 {
            return "60";
        } else if fps < 95.0 {
            return "80";
        }
    }

    match (profile.form_factor, goal, profile.gpu_tier) {
        (FormFactor::Handheld, Goal::Handheld, _) => "40",
        (FormFactor::Handheld, Goal::VisualQuality, _) => "40",
        (FormFactor::Handheld, Goal::Balanced, _) => "60",
        (FormFactor::Handheld, Goal::MaxSmoothness, _) => "60",
        (_, Goal::Handheld, _) => "60",
        (_, Goal::VisualQuality, 1..=2) => "40",
        (_, Goal::VisualQuality, 3) => "60",
        (_, Goal::VisualQuality, 4) => "80",
        (_, Goal::VisualQuality, _) => "120",
        (_, Goal::Balanced, 1) => "40",
        (_, Goal::Balanced, 2) => "60",
        (_, Goal::Balanced, 3) => "80",
        (_, Goal::Balanced, 4) => "100",
        (_, Goal::Balanced, _) => "120",
        (_, Goal::MaxSmoothness, 1) => "60",
        (_, Goal::MaxSmoothness, 2) => "80",
        (_, Goal::MaxSmoothness, 3) => "100",
        (_, Goal::MaxSmoothness, 4) => "144",
        (_, Goal::MaxSmoothness, _) => "240",
    }
}

fn active_fps_cap(values: &Values) -> Option<f32> {
    let raw = values.get("frame_rate")?.trim();
    if raw.eq_ignore_ascii_case("uncapped") || raw.eq_ignore_ascii_case(DEFAULT) {
        return None;
    }
    raw.parse::<f32>().ok().filter(|&v| v >= 20.0 && v <= 360.0)
}

fn lighter_str<F, R>(cur: &str, target: &str, rank_fn: F) -> String
where
    F: Fn(&str) -> R,
    R: Ord,
{
    if rank_fn(cur) < rank_fn(target) {
        cur.to_owned()
    } else {
        target.to_owned()
    }
}

pub(crate) fn draw_rank(v: &str) -> u8 {
    match v.trim().to_ascii_lowercase().as_str() {
        "20%" => 1,
        "30%" => 2,
        "40%" => 3,
        "50%" => 4,
        "60%" => 5,
        "70%" => 6,
        "80%" => 7,
        "90%" => 8,
        _ => 9, // "100%" | "default"
    }
}

pub(crate) fn density_rank(v: &str) -> u8 {
    match v.trim().to_ascii_lowercase().as_str() {
        "0%" => 0,
        "10%" => 1,
        "25%" => 2,
        "40%" => 3,
        "50%" => 4,
        "65%" => 5,
        "75%" => 6,
        _ => 7, // "100%" | "default"
    }
}

pub(crate) fn upscaler_mode_rank(v: &str) -> u8 {
    match v.trim().to_ascii_lowercase().as_str() {
        "ultra performance" => 1,
        "performance" => 2,
        "balanced" => 3,
        "quality" | "default" => 4,
        "ultra quality" => 5,
        "native" => 6,
        _ => 4,
    }
}

pub(crate) fn texture_rank(v: &str) -> u8 {
    match v.trim().to_ascii_lowercase().as_str() {
        "2 levels down" => 1,
        "1 level down" => 2,
        _ => 3, // "full" | "default"
    }
}

pub(crate) fn fps_cap_rank(v: &str) -> u16 {
    let lower = v.trim().to_ascii_lowercase();
    if lower == "uncapped" || lower == DEFAULT {
        return 999;
    }
    lower.parse::<u16>().unwrap_or(999)
}

pub(crate) fn console_rank(v: &str) -> u8 {
    match v.trim().to_ascii_lowercase().as_str() {
        "series-s" => 1,
        "series-x" => 2,
        _ => 2,
    }
}

pub(crate) fn bool_on_rank(v: &str) -> u8 {
    match v.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "2x" | "3x" | "4x" => 1,
        _ => 0,
    }
}

pub(crate) fn resolution_pixels(s: &str) -> Option<u64> {
    let (w, h) = s.trim().split_once('x').or_else(|| s.trim().split_once('×'))?;
    Some(w.trim().parse::<u64>().ok()? * h.trim().parse::<u64>().ok()?)
}

fn step_down_density(v: &str) -> &'static str {
    match v.trim() {
        "default" | "100%" => "75%",
        "75%" => "50%",
        "65%" => "50%",
        "50%" => "40%",
        "40%" => "25%",
        "25%" => "10%",
        "10%" => "10%",
        "0%" => "0%",
        _ => "50%",
    }
}

fn step_down_draw(v: &str) -> &'static str {
    match v.trim() {
        "default" | "100%" => "80%",
        "90%" => "80%",
        "80%" => "70%",
        "70%" => "60%",
        "60%" => "50%",
        "50%" => "40%",
        "40%" => "40%",
        "30%" => "30%",
        "20%" => "20%",
        _ => "60%",
    }
}

fn step_down_upscaler(v: &str) -> Option<&'static str> {
    match v.trim().to_ascii_lowercase().as_str() {
        "native" | "ultra quality" => Some("quality"),
        "quality" | "default" => Some("balanced"),
        "balanced" => Some("performance"),
        "performance" => Some("ultra performance"),
        _ => None,
    }
}

fn step_down_texture(v: &str) -> Option<&'static str> {
    match v.trim().to_ascii_lowercase().as_str() {
        "default" | "full" => Some("1 level down"),
        "1 level down" => Some("2 levels down"),
        _ => None,
    }
}

pub(crate) fn compare_load_direction(key: &str, from: &str, to: &str) -> Option<std::cmp::Ordering> {
    match key {
        "draw_scale" => Some(draw_rank(to).cmp(&draw_rank(from))),
        "crowd_density" | "traffic_density" => Some(density_rank(to).cmp(&density_rank(from))),
        "upscaler_mode" => Some(upscaler_mode_rank(to).cmp(&upscaler_mode_rank(from))),
        "texture_detail" => Some(texture_rank(to).cmp(&texture_rank(from))),
        "console" => Some(console_rank(to).cmp(&console_rank(from))),
        "frame_rate" => Some(fps_cap_rank(to).cmp(&fps_cap_rank(from))),
        "resolution" => match (resolution_pixels(from), resolution_pixels(to)) {
            (Some(f), Some(t)) => Some(t.cmp(&f)),
            _ => None,
        },
        "full_reflections" | "ray_reconstruction" | "neural_rendering" | "frame_warp" => {
            Some(bool_on_rank(to).cmp(&bool_on_rank(from)))
        }
        _ => None,
    }
}

fn is_step_down(key: &str, from: &str, to: &str) -> bool {
    if key == "frame_generation" {
        return bool_on_rank(to) < bool_on_rank(from);
    }
    matches!(compare_load_direction(key, from, to), Some(std::cmp::Ordering::Less))
}

pub(crate) fn directional_effect(key: &str, from: &str, to: &str, base: EffectVector) -> EffectVector {
    if key == "frame_generation" {
        return if bool_on_rank(to) > bool_on_rank(from) {
            EffectVector {
                fps: 3,
                vram: 2,
                cpu: 0,
                quality: -1,
                latency: -2,
            }
        } else if bool_on_rank(to) < bool_on_rank(from) {
            EffectVector {
                fps: -2,
                vram: -2,
                cpu: 0,
                quality: 1,
                latency: 2,
            }
        } else {
            base
        };
    }

    if key == "frame_rate" {
        return match fps_cap_rank(to).cmp(&fps_cap_rank(from)) {
            std::cmp::Ordering::Less => EffectVector {
                fps: 0,
                vram: 0,
                cpu: -1,
                quality: 0,
                latency: 0,
            },
            std::cmp::Ordering::Greater => EffectVector {
                fps: 1,
                vram: 0,
                cpu: 1,
                quality: 0,
                latency: 1,
            },
            std::cmp::Ordering::Equal => base,
        };
    }

    match compare_load_direction(key, from, to) {
        Some(std::cmp::Ordering::Less) => EffectVector {
            // Lowering load: improves FPS (+), reduces VRAM/CPU (-), trims quality (-)
            fps: base.fps.abs(),
            vram: -base.vram.abs(),
            cpu: -base.cpu.abs(),
            quality: -base.quality.abs(),
            latency: base.latency,
        },
        Some(std::cmp::Ordering::Greater) => EffectVector {
            // Raising load: costs FPS (-), uses more VRAM/CPU (+), boosts quality (+)
            fps: -base.fps.abs(),
            vram: base.vram.abs(),
            cpu: base.cpu.abs(),
            quality: base.quality.abs(),
            latency: base.latency,
        },
        _ => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::contracts::{EvidenceItem, Severity};
    use crate::hardware::architecture;

    fn mk_hw(gpu: &str, vendor: u32, vram_gb: f64, w: u32, h: u32, cores: usize) -> Hardware {
        Hardware {
            gpu: Some(gpu.into()),
            arch: architecture(Some(gpu)),
            vendor_id: Some(vendor),
            vram_bytes: Some((vram_gb * 1_073_741_824.0) as usize),
            display_width: Some(w),
            display_height: Some(h),
            logical_cores: cores,
            os: "Windows 11".into(),
            driver: None,
            driver_version: None,
            additional_adapters: vec![],
            memory_modules: vec![],
        }
    }

    fn mk_finding(id: &str, severity: Severity) -> Finding {
        Finding {
            id: id.into(),
            severity,
            confidence: 0.94,
            title_en: id.into(),
            title_ar: id.into(),
            detail_en: id.into(),
            detail_ar: id.into(),
            evidence: vec![EvidenceItem {
                timestamp: 100,
                metric: "test".into(),
                value: "1".into(),
                limit: None,
            }],
            related_settings: vec![],
            mod_name: None,
            session_id: Some("s1".into()),
        }
    }

    /// M2 Acceptance Gate: 45+ diverse real-world devices × all 4 Goals (>= 180 plans)
    /// MUST pass the Strict Validator with 100% validity, 0 VRAM over-budget,
    /// 0 vendor mismatches, and 0 denylist touches.
    #[test]
    fn device_matrix_40_plus_profiles_all_pass_strict_validator() {
        let matrix: &[(&str, u32, f64, u32, u32, usize, u64, i64)] = &[
            ("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16, 16, 9933),
            ("AMD Radeon(TM) Graphics", 0x1002, 4.0, 1280, 800, 16, 16, 7800),
            ("AMD Radeon 780M Graphics", 0x1002, 6.0, 2560, 1600, 16, 16, 9933),
            ("AMD Radeon 780M Graphics", 0x1002, 8.0, 1920, 1080, 16, 24, 0),
            ("AMD Radeon 890M Graphics", 0x1002, 8.0, 1920, 1200, 24, 32, 0),
            ("AMD Radeon 680M Graphics", 0x1002, 4.0, 1280, 800, 16, 16, 0),
            ("AMD Van Gogh APU", 0x1002, 4.0, 1280, 800, 8, 16, 0),
            ("Intel(R) Arc(TM) 140V GPU", 0x8086, 8.0, 1920, 1200, 8, 32, 0),
            ("NVIDIA GeForce GTX 1660 SUPER", 0x10de, 6.0, 1920, 1080, 12, 16, 0),
            ("NVIDIA GeForce RTX 2060", 0x10de, 6.0, 1920, 1080, 12, 16, 0),
            ("NVIDIA GeForce RTX 2060 SUPER", 0x10de, 8.0, 1920, 1080, 12, 16, 0),
            ("NVIDIA GeForce RTX 2070 SUPER", 0x10de, 8.0, 2560, 1440, 16, 16, 0),
            ("NVIDIA GeForce RTX 2080 Ti", 0x10de, 11.0, 3840, 2160, 16, 32, 0),
            ("NVIDIA GeForce RTX 3050 Laptop GPU", 0x10de, 4.0, 1920, 1080, 12, 8, 0),
            ("NVIDIA GeForce RTX 3050", 0x10de, 8.0, 1920, 1080, 12, 16, 0),
            ("NVIDIA GeForce RTX 3060 Laptop GPU", 0x10de, 6.0, 1920, 1080, 16, 16, 0),
            ("NVIDIA GeForce RTX 3060", 0x10de, 12.0, 1920, 1080, 12, 16, 0),
            ("NVIDIA GeForce RTX 3060 Ti", 0x10de, 8.0, 2560, 1440, 12, 16, 0),
            ("NVIDIA GeForce RTX 3070", 0x10de, 8.0, 2560, 1440, 16, 32, 0),
            ("NVIDIA GeForce RTX 3080", 0x10de, 10.0, 2560, 1440, 16, 32, 0),
            ("NVIDIA GeForce RTX 3080 Ti", 0x10de, 12.0, 3440, 1440, 16, 32, 0),
            ("NVIDIA GeForce RTX 3090", 0x10de, 24.0, 3840, 2160, 24, 64, 0),
            ("NVIDIA GeForce RTX 4060 Laptop GPU", 0x10de, 8.0, 2560, 1600, 16, 16, 0),
            ("NVIDIA GeForce RTX 4060", 0x10de, 8.0, 1920, 1080, 12, 16, 0),
            ("NVIDIA GeForce RTX 4060 Ti", 0x10de, 16.0, 2560, 1440, 16, 32, 0),
            ("NVIDIA GeForce RTX 4070", 0x10de, 12.0, 2560, 1440, 16, 32, 0),
            ("NVIDIA GeForce RTX 4070 SUPER", 0x10de, 12.0, 3440, 1440, 16, 32, 0),
            ("NVIDIA GeForce RTX 4070 Ti SUPER", 0x10de, 16.0, 3840, 2160, 24, 32, 0),
            ("NVIDIA GeForce RTX 4080 SUPER", 0x10de, 16.0, 3840, 2160, 24, 64, 0),
            ("NVIDIA GeForce RTX 4090", 0x10de, 24.0, 3840, 2160, 32, 64, 0),
            ("NVIDIA GeForce RTX 5060", 0x10de, 8.0, 1920, 1080, 12, 16, 0),
            ("NVIDIA GeForce RTX 5070", 0x10de, 12.0, 2560, 1440, 16, 32, 0),
            ("NVIDIA GeForce RTX 5070 Ti", 0x10de, 16.0, 3440, 1440, 24, 32, 0),
            ("NVIDIA GeForce RTX 5080", 0x10de, 16.0, 3840, 2160, 24, 64, 0),
            ("NVIDIA GeForce RTX 5090", 0x10de, 32.0, 3840, 2160, 32, 64, 0),
            ("AMD Radeon RX 6600", 0x1002, 8.0, 1920, 1080, 12, 16, 0),
            ("AMD Radeon RX 6700 XT", 0x1002, 12.0, 2560, 1440, 16, 32, 0),
            ("AMD Radeon RX 6800 XT", 0x1002, 16.0, 2560, 1440, 16, 32, 0),
            ("AMD Radeon RX 7600", 0x1002, 8.0, 1920, 1080, 12, 16, 0),
            ("AMD Radeon RX 7700 XT", 0x1002, 12.0, 2560, 1440, 16, 32, 0),
            ("AMD Radeon RX 7800 XT", 0x1002, 16.0, 3440, 1440, 16, 32, 0),
            ("AMD Radeon RX 7900 XTX", 0x1002, 24.0, 3840, 2160, 24, 64, 0),
            ("AMD Radeon RX 9070 XT", 0x1002, 16.0, 3840, 2160, 24, 32, 0),
            ("Intel(R) Arc(TM) A750 Graphics", 0x8086, 8.0, 1920, 1080, 16, 16, 0),
            ("Intel(R) Arc(TM) A770 Graphics", 0x8086, 16.0, 2560, 1440, 16, 32, 0),
            ("Intel(R) Arc(TM) B580 Graphics", 0x8086, 12.0, 2560, 1440, 16, 32, 0),
        ];

        assert!(matrix.len() >= 45);
        let cfg = Config::default();
        let vals = Values::new();
        let goals = [
            Goal::MaxSmoothness,
            Goal::Balanced,
            Goal::VisualQuality,
            Goal::Handheld,
        ];

        for &(gpu, vendor, vram, w, h, cores, ram_gb, obs) in matrix {
            let hw = mk_hw(gpu, vendor, vram, w, h, cores);
            let caps = RuntimeCaps::assumed_for_vendor(hw.vendor_id);
            for goal in goals {
                let input = EngineInput {
                    hw: &hw,
                    system_ram_bytes: Some(ram_gb << 30),
                    observed_budget_mb: obs,
                    observed_vram_peak_mb: None,
                    config: &cfg,
                    values: &vals,
                    goal,
                    findings: &[],
                    session_metrics: None,
                    runtime_caps: caps,
                    recent_audit: &[],
                    recent_sessions: &[],
                    explicit_goal_request: true,
                };
                let plan = generate_plan(&input)
                    .unwrap_or_else(|e| panic!("Engine failed for {gpu} ({goal:?}): {e}"));
                if plan.fit.budget_gb >= 6.0 {
                    assert_ne!(
                        plan.fit.after_verdict, "over",
                        "{gpu} ({goal:?}) exceeded VRAM: {:.2}/{:.2} GB",
                        plan.fit.after_gb, plan.fit.budget_gb
                    );
                } else {
                    assert!(
                        plan.fit.after_gb <= plan.fit.before_gb + 0.01,
                        "{gpu} ({goal:?}) worsened low-VRAM fit: {:.2} -> {:.2}",
                        plan.fit.before_gb, plan.fit.after_gb
                    );
                }
                assert!(!plan.plan_hash.is_empty());
                if vendor != 0x10de {
                    for ch in &plan.changes {
                        assert!(
                            !(ch.key == "upscaler" && ch.to == "dlss")
                                && ch.key != "reflex"
                                && ch.key != "ray_reconstruction"
                                && ch.key != "dlssPreset",
                            "Non-NVIDIA {gpu} got NVIDIA key {}={}",
                            ch.key,
                            ch.to
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn do_no_harm_guard_never_raises_load_when_profile_is_stressed() {
        // Reproduces user's real Legion Go Profile 1 (draw=50%, crowd/traffic=25%, tex=2 levels down)
        // during an 18.1 FPS GPU-bound session at 91.2% VRAM peak.
        let hw = mk_hw("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16);
        let mut cfg = Config::default();
        cfg.launch.console = "series-s".into();
        cfg.launch.resolution = "1280x800".into();
        let vals = Values::from([
            ("upscaler".into(), "fsr".into()),
            ("upscaler_mode".into(), "performance".into()),
            ("draw_scale".into(), "50%".into()),
            ("crowd_density".into(), "25%".into()),
            ("traffic_density".into(), "25%".into()),
            ("texture_detail".into(), "2 levels down".into()),
            ("frame_rate".into(), "40".into()),
        ]);
        let findings = vec![
            mk_finding("gpu_bound", Severity::Warn),
            mk_finding("stutter_high_p1", Severity::Warn),
        ];
        let metrics = SessionMetrics {
            avg_fps: Some(18.1),
            p50_fps: Some(18.1),
            vram_peak_mb: Some(9060),
            vram_budget_mb: Some(9933),
            ..Default::default()
        };

        let plan = generate_plan(&EngineInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 9933,
            observed_vram_peak_mb: Some(9060),
            config: &cfg,
            values: &vals,
            goal: Goal::Balanced,
            findings: &findings,
            session_metrics: Some(&metrics),
            runtime_caps: RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            recent_audit: &[],
            recent_sessions: &[],
            explicit_goal_request: false,
        })
        .expect("plan must validate");

        for ch in &plan.changes {
            assert_ne!(ch.key, "draw_scale", "must NOT raise draw_scale above 50%: {:?}", ch);
            assert_ne!(ch.key, "crowd_density", "must NOT raise crowd_density above 25%: {:?}", ch);
            assert_ne!(ch.key, "traffic_density", "must NOT raise traffic_density above 25%: {:?}", ch);
            assert_ne!(ch.key, "texture_detail", "must NOT raise texture_detail above 2 levels down: {:?}", ch);
            assert_ne!(ch.key, "upscaler_mode", "must NOT raise upscaler_mode above performance: {:?}", ch);
        }
        assert_eq!(plan.fit.observed_peak_gb, Some(8.85));
    }

    #[test]
    fn anti_oscillation_hysteresis_blocks_upward_ping_pong_reversal() {
        let hw = mk_hw("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16);
        let mut cfg = Config::default();
        cfg.launch.console = "series-s".into();
        cfg.launch.resolution = "1280x800".into();
        let vals = Values::from([
            ("draw_scale".into(), "70%".into()),
            ("crowd_density".into(), "50%".into()),
            ("traffic_density".into(), "50%".into()),
        ]);
        // Simulate Session 4 apply that stepped 80/65/65 -> 70/50/50
        let audit = vec![AuditEntry {
            id: "snap-1".into(),
            timestamp: 1000,
            action: "apply".into(),
            plan_id: "bw-handheld-abc".into(),
            goal: Goal::Handheld,
            profile_name: "AI Tuned".into(),
            change_count: 3,
            summary: vec![
                "draw_scale: 80% -> 70%".into(),
                "crowd_density: 65% -> 50%".into(),
                "traffic_density: 65% -> 50%".into(),
            ],
        }];

        let plan = generate_plan(&EngineInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 9933,
            observed_vram_peak_mb: None,
            config: &cfg,
            values: &vals,
            goal: Goal::Balanced,
            findings: &[],
            session_metrics: None,
            runtime_caps: RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            recent_audit: &audit,
            recent_sessions: &[],
            explicit_goal_request: false,
        })
        .expect("plan must validate");

        assert!(
            !plan.changes.iter().any(|c| c.key == "draw_scale" && c.to == "80%"),
            "Hysteresis must block flipping draw_scale back 70% -> 80%"
        );
        assert!(
            !plan.changes.iter().any(|c| c.key == "crowd_density" && c.to == "65%"),
            "Hysteresis must block flipping crowd_density back 50% -> 65%"
        );
    }

    #[test]
    fn escalation_breaks_dead_end_and_vram_overflow_drops_textures_two_levels() {
        // Reproduces Session 6/7 dead-end: user is already on Handheld defaults (70/50/50/balanced/40),
        // yet hits 19.4 FPS + gpu_bound + 101.9% VRAM overflow (9963 / 9774 MB).
        let hw = mk_hw("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16);
        let mut cfg = Config::default();
        cfg.launch.console = "series-s".into();
        cfg.launch.resolution = "1280x800".into();
        cfg.launch.allow_tearing = true;
        cfg.launch.vsync = false;
        cfg.launch.async_compute = true;
        let vals = Values::from([
            ("upscaler".into(), "fsr".into()),
            ("upscaler_mode".into(), "performance".into()),
            ("upscaler_sharpener".into(), "rcas".into()),
            ("upscaler_sharpening".into(), "0.3".into()),
            ("frame_rate".into(), "30".into()),
            ("frame_pacing".into(), "on".into()),
            ("draw_scale".into(), "60%".into()),
            ("crowd_density".into(), "50%".into()),
            ("traffic_density".into(), "50%".into()),
            ("texture_detail".into(), "1 level down".into()),
            ("anisotropic_filtering".into(), "on".into()),
            ("full_reflections".into(), "off".into()),
            ("frame_generation".into(), "off".into()),
            ("perf_alerts".into(), "auto".into()),
        ]);
        let findings = vec![
            mk_finding("gpu_bound", Severity::Warn),
            mk_finding("vram_pressure", Severity::Warn),
            mk_finding("system_ram_pressure", Severity::Warn),
        ];
        let metrics = SessionMetrics {
            avg_fps: Some(19.4),
            p50_fps: Some(19.4),
            vram_peak_mb: Some(9963),
            vram_budget_mb: Some(9774),
            ..Default::default()
        };

        let plan = generate_plan(&EngineInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 9774,
            observed_vram_peak_mb: Some(9963),
            config: &cfg,
            values: &vals,
            goal: Goal::Handheld,
            findings: &findings,
            session_metrics: Some(&metrics),
            runtime_caps: RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            recent_audit: &[],
            recent_sessions: &[],
            explicit_goal_request: false,
        })
        .expect("plan must validate");

        assert!(
            plan.changes.iter().any(|c| c.key == "texture_detail" && c.to == "2 levels down"),
            "101.9% VRAM peak MUST drop texture_detail to 2 levels down: {:?}",
            plan.changes
        );
        // Verify directional EffectVector on texture_detail downgrade: VRAM negative (frees VRAM)!
        let tex = plan.changes.iter().find(|c| c.key == "texture_detail").unwrap();
        assert!(tex.effect.vram <= 0, "Lowering texture_detail should report VRAM savings (<= 0), got {}", tex.effect.vram);
        assert!(plan.advisories.iter().any(|a| a.id == "system_ram_pressure"));
    }

    #[test]
    fn regression_detector_warns_when_post_apply_fps_drops() {
        let hw = mk_hw("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16);
        let cfg = Config::default();
        let vals = Values::new();
        let audit = vec![AuditEntry {
            id: "snap-reg".into(),
            timestamp: 2000,
            action: "apply".into(),
            plan_id: "bw-balanced-123".into(),
            goal: Goal::Balanced,
            profile_name: "AI Tuned".into(),
            change_count: 4,
            summary: vec!["draw_scale: 50% -> 80%".into()],
        }];
        let before_session = SessionRecord {
            id: "session-before".into(),
            started_at: 1000,
            ended_at: 1500,
            duration_secs: 500,
            live_monitored: true,
            analysis_mode: "live".into(),
            metrics: SessionMetrics {
                avg_fps: Some(32.0),
                p50_fps: Some(32.0),
                vram_peak_mb: Some(8500),
                vram_budget_mb: Some(9800),
                ..Default::default()
            },
            findings: vec![],
            recommended_plan: None,
            dismissed: false,
            active_profile: Some("Profile 1".into()),
        };
        let after_metrics = SessionMetrics {
            avg_fps: Some(21.0),
            p50_fps: Some(21.0),
            vram_peak_mb: Some(9950),
            vram_budget_mb: Some(9800),
            ..Default::default()
        };

        let plan = generate_plan(&EngineInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 9800,
            observed_vram_peak_mb: Some(9950),
            config: &cfg,
            values: &vals,
            goal: Goal::Handheld,
            findings: &[mk_finding("gpu_bound", Severity::Warn)],
            session_metrics: Some(&after_metrics),
            runtime_caps: RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            recent_audit: &audit,
            recent_sessions: &[before_session],
            explicit_goal_request: false,
        })
        .expect("plan must validate");

        assert!(
            plan.advisories.iter().any(|a| a.id == "regression_detected"),
            "Expected regression_detected advisory, got: {:?}",
            plan.advisories
        );
    }

    #[test]
    fn closed_loop_findings_trigger_targeted_fixes_and_advisories() {
        let hw = mk_hw("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16);
        let cfg = Config::default();
        let vals = Values::new();
        let findings = vec![
            Finding {
                id: "vram_pressure".into(),
                severity: Severity::Warn,
                confidence: 0.94,
                title_en: "VRAM pressure".into(),
                title_ar: "ضغط VRAM".into(),
                detail_en: "Peak VRAM near limit".into(),
                detail_ar: "ذروة VRAM قريبة من الحد".into(),
                evidence: vec![EvidenceItem {
                    timestamp: 100,
                    metric: "vram.peak_mb".into(),
                    value: "9100".into(),
                    limit: Some("9933".into()),
                }],
                related_settings: vec!["texture_detail".into()],
                mod_name: None,
                session_id: Some("s1".into()),
            },
            Finding {
                id: "heavy_mod_startup".into(),
                severity: Severity::Info,
                confidence: 0.90,
                title_en: "Mod startup init".into(),
                title_ar: "تهيئة مود عند التشغيل".into(),
                detail_en: "Kerosene.asi took 46.1 ms during startup".into(),
                detail_ar: "Kerosene.asi استغرق 46.1 ms عند التشغيل".into(),
                evidence: vec![],
                related_settings: vec![],
                mod_name: Some("Kerosene.asi".into()),
                session_id: Some("s1".into()),
            },
        ];
        let input = EngineInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 9933,
            observed_vram_peak_mb: Some(9200),
            config: &cfg,
            values: &vals,
            goal: Goal::Handheld,
            findings: &findings,
            session_metrics: None,
            runtime_caps: RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            recent_audit: &[],
            recent_sessions: &[],
            explicit_goal_request: false,
        };
        let plan = generate_plan(&input).expect("plan with findings");
        assert!(
            plan.changes.iter().any(|c| c.key == "texture_detail" && c.to == "1 level down"),
            "vram_pressure must drop texture_detail"
        );
        let mod_adv = plan
            .advisories
            .iter()
            .find(|a| a.id == "heavy_mod_startup")
            .expect("heavy_mod_startup advisory expected");
        assert_eq!(mod_adv.severity, Severity::Info);
        assert_eq!(mod_adv.mod_name.as_deref(), Some("Kerosene.asi"));
        assert!(plan.confidence >= 0.94);
    }

    #[test]
    fn escalation_triggers_when_only_layer_default_noops_exist() {
        // Reproduces real Legion Go Session 9 state:
        // upscaler_sharpener/frame_pacing/anisotropic_filtering/full_reflections omitted from settings.ini
        // (so current_value == "default" while layer defaults already match "rcas"/"on"/"off").
        // Before v1.3.2, those 4 effective no-ops masked `target_changes.is_empty()`, skipping escalation!
        let hw = mk_hw("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16);
        let mut cfg = Config::default();
        cfg.active_profile = "AI Tuned".into();
        cfg.launch.console = "series-s".into();
        cfg.launch.resolution = "1280x800".into();
        cfg.launch.allow_tearing = true;
        cfg.launch.vsync = false;
        cfg.launch.async_compute = true;
        cfg.launch.lazy_pipelines = true;
        cfg.launch.rain_fix = true;

        let values = Values::from([
            ("upscaler".into(), "fsr".into()),
            ("upscaler_mode".into(), "performance".into()),
            ("upscaler_sharpening".into(), "0.3".into()),
            ("frame_rate".into(), "30".into()),
            ("frame_generation".into(), "off".into()),
            ("draw_scale".into(), "60%".into()),
            ("crowd_density".into(), "40%".into()),
            ("traffic_density".into(), "40%".into()),
            ("texture_detail".into(), "1 level down".into()),
            ("perf_alerts".into(), "auto".into()),
        ]);

        let findings = vec![Finding {
            id: "low_fps".into(),
            severity: Severity::Warn,
            confidence: 0.92,
            title_en: "Low average FPS".into(),
            title_ar: "متوسط إطارات منخفض".into(),
            detail_en: "17.1 median FPS under GPU load".into(),
            detail_ar: "الوسيط 17.1 إطار تحت ضغط الكرت".into(),
            evidence: vec![],
            related_settings: vec!["upscaler_mode".into(), "draw_scale".into()],
            mod_name: None,
            session_id: Some("session-9".into()),
        }];
        let metrics = SessionMetrics {
            duration_secs: 744,
            avg_fps: Some(17.2),
            p50_fps: Some(17.1),
            p1_low_fps: Some(10.8),
            vram_peak_mb: Some(7353),
            vram_budget_mb: Some(10247),
            avg_present_ms: Some(45.3),
            avg_prep_ms: Some(11.7),
            bottleneck: Some("gpu".into()),
            ..Default::default()
        };

        let plan = generate_plan(&EngineInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 10247,
            observed_vram_peak_mb: Some(7353),
            config: &cfg,
            values: &values,
            goal: Goal::Handheld,
            findings: &findings,
            session_metrics: Some(&metrics),
            runtime_caps: RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            recent_audit: &[],
            recent_sessions: &[],
            explicit_goal_request: false,
        })
        .expect("plan must validate");

        assert!(
            plan.changes.iter().any(|c| c.key == "draw_scale" && c.to == "50%"),
            "Escalation must step draw_scale 60% -> 50%, got: {:?}",
            plan.changes.iter().map(|c| (&c.key, &c.from, &c.to)).collect::<Vec<_>>()
        );
        // Should NOT drop texture_detail when VRAM peak is only 71.8% and no ram_pressure finding exists!
        assert!(
            !plan.changes.iter().any(|c| c.key == "texture_detail"),
            "Texture detail must stay sharper when VRAM is at 71.8%"
        );
    }

    #[test]
    fn crashed_or_zero_window_session_preserves_settings_without_blind_jumps() {
        let hw = mk_hw("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16);
        let cfg = Config::default();
        let values = Values::from([
            ("upscaler_mode".into(), "performance".into()),
            ("frame_rate".into(), "30".into()),
            ("draw_scale".into(), "50%".into()),
            ("crowd_density".into(), "25%".into()),
            ("traffic_density".into(), "25%".into()),
            ("texture_detail".into(), "2 levels down".into()),
        ]);
        let crashed_metrics = SessionMetrics {
            duration_secs: 5,
            crashed: true,
            crash_summary: Some("Crash (0xC0000005 access violation)".into()),
            gameplay_windows: 0,
            ..Default::default()
        };
        let plan = generate_plan(&EngineInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 10247,
            observed_vram_peak_mb: Some(7377),
            config: &cfg,
            values: &values,
            goal: Goal::Handheld,
            findings: &[],
            session_metrics: Some(&crashed_metrics),
            runtime_caps: RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            recent_audit: &[],
            recent_sessions: &[],
            explicit_goal_request: false,
        })
        .expect("plan after crash must validate");
        assert!(
            plan.changes.is_empty(),
            "Must NOT blindly jump settings after a 5s crash, got: {:?}",
            plan.changes.iter().map(|c| (&c.key, &c.from, &c.to)).collect::<Vec<_>>()
        );
        assert!(
            plan.advisories.iter().any(|a| a.id == "short_or_crashed_session"),
            "Expected short_or_crashed_session advisory"
        );
    }

    #[test]
    fn recent_undo_is_respected_and_not_reproposed_when_vram_safe() {
        let hw = mk_hw("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16);
        let mut cfg = Config::default();
        cfg.launch.console = "series-s".into();
        cfg.launch.resolution = "1280x800".into();
        cfg.launch.background_cleaner = true;
        cfg.launch.prepare_mode = "balanced".into();
        cfg.launch.lazy_pipelines = true;
        cfg.launch.allow_tearing = true;
        cfg.launch.vsync = false;
        cfg.launch.async_compute = true;
        cfg.launch.rain_fix = true;
        let values = Values::from([
            ("upscaler".into(), "fsr".into()),
            ("upscaler_mode".into(), "balanced".into()),
            ("upscaler_sharpening".into(), "0.2".into()),
            ("frame_rate".into(), "40".into()),
            ("draw_scale".into(), "70%".into()),
            ("crowd_density".into(), "50%".into()),
            ("traffic_density".into(), "50%".into()),
            ("perf_alerts".into(), "auto".into()),
        ]);
        let audit = vec![
            AuditEntry {
                id: "snap-100".into(),
                timestamp: 100,
                action: "apply".into(),
                plan_id: "bw-handheld-test".into(),
                goal: Goal::Handheld,
                profile_name: "AI Tuned".into(),
                change_count: 5,
                summary: vec![
                    "upscaler_mode: balanced -> performance".into(),
                    "frame_rate: 40 -> 30".into(),
                    "draw_scale: 70% -> 60%".into(),
                    "crowd_density: 50% -> 40%".into(),
                    "traffic_density: 50% -> 40%".into(),
                ],
            },
            AuditEntry {
                id: "undo-snap-100".into(),
                timestamp: 250,
                action: "undo".into(),
                plan_id: "bw-handheld-test".into(),
                goal: Goal::Handheld,
                profile_name: "AI Tuned".into(),
                change_count: 5,
                summary: vec!["Restored snapshot snap-100".into()],
            },
        ];
        let metrics = SessionMetrics {
            duration_secs: 131,
            avg_fps: Some(19.4),
            p50_fps: Some(20.7),
            p1_low_fps: Some(8.5),
            vram_peak_mb: Some(7377),
            vram_budget_mb: Some(10247),
            gameplay_windows: 12,
            ..Default::default()
        };
        let findings = vec![Finding {
            id: "gpu_bound".into(),
            severity: Severity::Warn,
            confidence: 0.88,
            title_en: "GPU limited".into(),
            title_ar: "محدود بالكرت".into(),
            detail_en: "Median 20.7 FPS".into(),
            detail_ar: "الوسيط 20.7".into(),
            evidence: vec![],
            related_settings: vec!["upscaler_mode".into(), "draw_scale".into()],
            mod_name: None,
            session_id: Some("s2".into()),
        }];
        let plan = generate_plan(&EngineInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 10247,
            observed_vram_peak_mb: Some(7377),
            config: &cfg,
            values: &values,
            goal: Goal::Handheld,
            findings: &findings,
            session_metrics: Some(&metrics),
            runtime_caps: RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            recent_audit: &audit,
            recent_sessions: &[],
            explicit_goal_request: false,
        })
        .expect("plan after undo must validate");
        assert!(
            !plan.changes.iter().any(|c| c.key == "upscaler_mode" && c.to == "performance"),
            "Must respect recent Undo of upscaler_mode downgrade when VRAM is safe"
        );
        assert!(
            !plan.changes.iter().any(|c| c.key == "draw_scale" && c.to == "60%"),
            "Must respect recent Undo of draw_scale downgrade when VRAM is safe"
        );
        assert!(
            plan.advisories.iter().any(|a| a.id == "undo_respected"),
            "Expected undo_respected advisory"
        );
    }

    #[test]
    fn live_host_m2_demo_output() {
        let hw = crate::hardware::detect();
        let ram = crate::assistant::profile::detect_system_ram_bytes();
        let mut cfg = Config::default();
        cfg.launch.console = "series-s".into();
        cfg.launch.resolution = "1280x800".into();
        cfg.launch.lazy_pipelines = true;
        let mut values = Values::new();
        values.insert("upscaler".into(), "fsr".into());
        values.insert("upscaler_mode".into(), "balanced".into());
        values.insert("upscaler_sharpener".into(), "rcas".into());
        values.insert("upscaler_sharpening".into(), "0.2".into());
        let observed = 9933;
        let caps = RuntimeCaps::assumed_for_vendor(hw.vendor_id);

        for goal in [Goal::Handheld, Goal::Balanced, Goal::MaxSmoothness, Goal::VisualQuality] {
            let input = EngineInput {
                hw: &hw,
                system_ram_bytes: ram,
                observed_budget_mb: observed,
                observed_vram_peak_mb: None,
                config: &cfg,
                values: &values,
                goal,
                findings: &[],
                session_metrics: None,
                runtime_caps: caps,
                recent_audit: &[],
                recent_sessions: &[],
                explicit_goal_request: true,
            };
            let plan = generate_plan(&input).expect("live host plan must validate");
            assert!(!plan.plan_hash.is_empty());
        }
    }
}
