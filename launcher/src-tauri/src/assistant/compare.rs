//! Deterministic Profile Comparison & Smart Hybrid Merge Engine (`v1.3.2`).
//!
//! Compares any two Black Wall profiles (e.g., user's custom `Profile 1` vs `AI Tuned`),
//! aligns real gameplay telemetry per profile from `sessions.json` (plus chronological
//! fallback for pre-v1.3.2 sessions via `audit-log.json`), and synthesizes a strictly
//! validated **Smart Hybrid** proposal combining the strengths of both profiles.
//!
//! Zero LLM involvement in decisions — 100% deterministic, allowlist-checked, VRAM-safe.

use std::{
    cmp::Ordering,
    collections::BTreeSet,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

use crate::{
    budget,
    config::Config,
    hardware::Hardware,
    settings::{self, Values},
};

use super::{
    apply::{AuditEntry, UndoSnapshot},
    contracts::{
        ASSISTANT_SCHEMA_VERSION, Advisory, EffectVector, Finding, PlanProposal, RiskLevel,
        RuntimeCaps, SettingChange, SettingTarget, Severity, TUNABLE_LAUNCH_KEYS,
        TUNABLE_SETTINGS_KEYS, is_denylisted,
    },
    engine::{
        EngineInput, bool_on_rank, compare_load_direction, directional_effect, enforce_vram_fit,
        fps_cap_rank, push_override_helper, texture_rank, upscaler_mode_rank,
    },
    kb::knowledge_base,
    observer::choose_goal_for_session,
    profile::{DeviceProfile, FormFactor, classify_device},
    session_store::SessionRecord,
    validator::{current_value, effective_setting_value, is_effective_noop, validate_changes},
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDiffItem {
    pub key: String,
    pub label: String,
    pub target: SettingTarget,
    pub is_tunable: bool,
    pub left_value: String,
    pub right_value: String,
    /// `"left_lighter"` | `"right_lighter"` | `"neutral"`
    pub advantage: String,
    pub note_en: String,
    pub note_ar: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileVramSummary {
    pub estimated_gb: f32,
    pub budget_gb: f32,
    pub verdict: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileTelemetrySummary {
    pub session_count: usize,
    pub duration_secs: u64,
    pub avg_fps: Option<f32>,
    pub p50_fps: Option<f32>,
    pub p1_low_fps: Option<f32>,
    pub p99_frame_ms: Option<f32>,
    pub vram_peak_gb: Option<f32>,
    pub vram_budget_gb: Option<f32>,
    pub ram_pressure_hits: u32,
    pub findings_count: usize,
    /// `"recorded"` when directly tagged on session, `"inferred"` for legacy pre-v1.3.2 sessions.
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileComparison {
    pub available_profiles: Vec<String>,
    pub active_profile: String,
    pub left_profile: String,
    pub right_profile: String,
    pub identical_count: usize,
    pub diffs: Vec<ProfileDiffItem>,
    pub left_vram: ProfileVramSummary,
    pub right_vram: ProfileVramSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_telemetry: Option<ProfileTelemetrySummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right_telemetry: Option<ProfileTelemetrySummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hybrid_plan: Option<PlanProposal>,
    pub verdict_en: String,
    pub verdict_ar: String,
}

pub struct CompareInput<'a> {
    pub hw: &'a Hardware,
    pub system_ram_bytes: Option<u64>,
    pub observed_budget_mb: i64,
    pub observed_vram_peak_mb: Option<u32>,
    pub config: &'a Config,
    pub active_values: &'a Values,
    pub runtime_caps: RuntimeCaps,
    pub sessions: &'a [SessionRecord],
    pub audit_log: &'a [AuditEntry],
    pub undo_stack: &'a [UndoSnapshot],
    pub left_profile: Option<&'a str>,
    pub right_profile: Option<&'a str>,
}

pub fn list_available_profiles(config: &Config) -> Vec<String> {
    let mut set = BTreeSet::new();
    set.insert(config.active_profile.clone());
    for name in config.profiles.keys() {
        set.insert(name.clone());
    }
    let mut ordered = Vec::with_capacity(set.len());
    if set.remove("Default") {
        ordered.push("Default".into());
    }
    ordered.extend(set);
    ordered
}

fn resolve_profile_state(
    config: &Config,
    active_values: &Values,
    name: &str,
) -> Option<(Config, Values)> {
    if name == config.active_profile {
        return Some((config.clone(), active_values.clone()));
    }
    let saved = config.profiles.get(name)?;
    let mut cfg = config.clone();
    cfg.active_profile = name.to_owned();
    cfg.launch = saved.launch.with_local_from(&config.launch);
    Some((cfg, saved.settings.clone()))
}

fn pick_default_pair(
    available: &[String],
    active: &str,
    requested_left: Option<&str>,
    requested_right: Option<&str>,
) -> (String, String) {
    let has = |name: &str| available.iter().any(|p| p == name);

    let right = requested_right
        .filter(|n| !n.is_empty() && has(n))
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if has("AI Tuned") {
                "AI Tuned".into()
            } else {
                active.to_owned()
            }
        });

    let left = requested_left
        .filter(|n| !n.is_empty() && has(n))
        .map(str::to_owned)
        .unwrap_or_else(|| {
            // Prefer the user's custom non-Default, non-right profile (e.g. "Profile 1")
            if let Some(custom) = available
                .iter()
                .find(|p| p.as_str() != right && p.as_str() != "Default" && p.as_str() != "AI Tuned")
            {
                custom.clone()
            } else if let Some(other) = available.iter().find(|p| p.as_str() != right) {
                other.clone()
            } else {
                right.clone()
            }
        });

    (left, right)
}

fn estimate_vram(
    hw: &Hardware,
    cfg: &Config,
    vals: &Values,
    observed_budget_mb: i64,
) -> ProfileVramSummary {
    let fit = budget::evaluate_with_observed(hw, cfg, vals, observed_budget_mb);
    let round2 = |v: f32| (v * 100.0).round() / 100.0;
    ProfileVramSummary {
        estimated_gb: round2(fit.estimated_gb),
        budget_gb: round2(fit.budget_gb),
        verdict: fit.verdict.into(),
    }
}

fn infer_pre_ai_profile(
    available: &[String],
    undo_stack: &[UndoSnapshot],
) -> Option<String> {
    if let Some(first_snap) = undo_stack
        .iter()
        .find(|s| s.previous_active_profile != "AI Tuned")
    {
        return Some(first_snap.previous_active_profile.clone());
    }
    available
        .iter()
        .find(|p| p.as_str() != "AI Tuned" && p.as_str() != "Default")
        .cloned()
        .or_else(|| available.iter().find(|p| p.as_str() != "AI Tuned").cloned())
}

/// Reconstructs which profile a legacy (pre-v1.3.2) session ran on using the audit timeline.
fn infer_legacy_session_profile(
    session: &SessionRecord,
    audit_log: &[AuditEntry],
    pre_ai_profile: Option<&str>,
) -> Option<String> {
    let mut state: Option<String> = pre_ai_profile.map(str::to_owned);
    for entry in audit_log {
        if entry.timestamp > session.started_at {
            break;
        }
        if entry.action == "apply" || entry.action == "undo" {
            state = Some(entry.profile_name.clone());
        }
    }
    state
}

fn summarize_profile_telemetry(
    profile_name: &str,
    sessions: &[SessionRecord],
    audit_log: &[AuditEntry],
    pre_ai_profile: Option<&str>,
) -> Option<ProfileTelemetrySummary> {
    let mut matched: Vec<(&SessionRecord, &'static str)> = Vec::new();
    for s in sessions {
        if let Some(ref tagged) = s.active_profile {
            if tagged == profile_name {
                matched.push((s, "recorded"));
            }
        } else if let Some(inferred) = infer_legacy_session_profile(s, audit_log, pre_ai_profile)
            && inferred == profile_name
        {
            matched.push((s, "inferred"));
        }
    }
    if matched.is_empty() {
        return None;
    }

    // Prefer the most recent substantial gameplay session (>= 60s with FPS data),
    // falling back to the latest session with FPS or VRAM data.
    let (best, source) = matched
        .iter()
        .rev()
        .find(|(s, _)| {
            s.duration_secs >= 60
                && s.metrics.p50_fps.or(s.metrics.avg_fps).is_some()
        })
        .or_else(|| {
            matched
                .iter()
                .rev()
                .find(|(s, _)| s.metrics.p50_fps.or(s.metrics.avg_fps).is_some())
        })
        .or_else(|| matched.last())
        .copied()?;

    let m = &best.metrics;
    let to_gb = |mb: u32| ((mb as f64 / 1024.0) * 100.0).round() as f32 / 100.0;

    Some(ProfileTelemetrySummary {
        session_count: matched.len(),
        duration_secs: best.duration_secs,
        avg_fps: m.avg_fps,
        p50_fps: m.p50_fps,
        p1_low_fps: m.p1_low_fps,
        p99_frame_ms: m.p99_frame_ms,
        vram_peak_gb: m.vram_peak_mb.filter(|&v| v > 0).map(to_gb),
        vram_budget_gb: m.vram_budget_mb.filter(|&v| v > 0).map(to_gb),
        ram_pressure_hits: m.ram_pressure_hits,
        findings_count: best.findings.len(),
        source: source.into(),
    })
}

fn describe_diff(
    key: &str,
    left_name: &str,
    right_name: &str,
    left_v: &str,
    right_v: &str,
) -> (String, String, String) {
    match compare_load_direction(key, left_v, right_v) {
        Some(Ordering::Greater) => {
            // right_v > left_v load => left is lighter, right is heavier/sharper
            let (en, ar) = match key {
                "upscaler_mode" => (
                    format!("{left_name} renders fewer pixels (faster GPU); {right_name} renders sharper."),
                    format!("{left_name} أخف على كرت الشاشة (إطارات أعلى)؛ {right_name} يعطي صورة أحدّ."),
                ),
                "draw_scale" => (
                    format!("{left_name} lowers geometry & draw calls; {right_name} extends view distance."),
                    format!("{left_name} أخف على عدد الرسمات والأداء؛ {right_name} يوسّع مسافة الرؤية."),
                ),
                "crowd_density" | "traffic_density" => (
                    format!("{left_name} eases CPU/1% Low load; {right_name} makes streets livelier."),
                    format!("{left_name} أخف على المعالج وثبات 1% Low؛ {right_name} يزيد حيوية الشوارع."),
                ),
                "texture_detail" => (
                    format!("{left_name} uses less VRAM; {right_name} keeps sharper textures."),
                    format!("{left_name} يوفّر VRAM أكثر؛ {right_name} يمنح خامات أوضح."),
                ),
                _ => (
                    format!("{left_name} is lighter on hardware; {right_name} aims higher."),
                    format!("{left_name} أخف على العتاد؛ {right_name} أعلى جودة/حمل."),
                ),
            };
            ("left_lighter".into(), en, ar)
        }
        Some(Ordering::Less) => {
            // right_v < left_v load => right is lighter, left is heavier/sharper
            let (en, ar) = match key {
                "upscaler_mode" => (
                    format!("{right_name} renders fewer pixels (faster GPU); {left_name} renders sharper."),
                    format!("{right_name} أخف على كرت الشاشة (إطارات أعلى)؛ {left_name} يعطي صورة أحدّ."),
                ),
                "draw_scale" => (
                    format!("{right_name} lowers geometry & draw calls; {left_name} extends view distance."),
                    format!("{right_name} أخف على عدد الرسمات والأداء؛ {left_name} يوسّع مسافة الرؤية."),
                ),
                "crowd_density" | "traffic_density" => (
                    format!("{right_name} eases CPU/1% Low load; {left_name} makes streets livelier."),
                    format!("{right_name} أخف على المعالج وثبات 1% Low؛ {left_name} يزيد حيوية الشوارع."),
                ),
                "texture_detail" => (
                    format!("{right_name} uses less VRAM; {left_name} keeps sharper textures."),
                    format!("{right_name} يوفّر VRAM أكثر؛ {left_name} يمنح خامات أوضح."),
                ),
                _ => (
                    format!("{right_name} is lighter on hardware; {left_name} aims higher."),
                    format!("{right_name} أخف على العتاد؛ {left_name} أعلى جودة/حمل."),
                ),
            };
            ("right_lighter".into(), en, ar)
        }
        _ => (
            "neutral".into(),
            match key {
                "upscaler_sharpening" => "Edge sharpening filter intensity (negligible FPS cost).".into(),
                "perf_alerts" => "In-game performance alert notifications.".into(),
                _ => format!("Differs between {left_name} and {right_name}."),
            },
            match key {
                "upscaler_sharpening" => "قوة فلتر الحدة بعد الترقية (بتكلفة أداء شبه معدومة).".into(),
                "perf_alerts" => "تنبيهات الأداء الخفيفة داخل اللعبة.".into(),
                _ => format!("قيمة مختلفة بين {left_name} و{right_name}."),
            },
        ),
    }
}

/// Picks the optimal merged value for a tunable setting between `left` and `right`,
/// guided by real hardware class, FPS stress, and observed VRAM headroom.
fn pick_hybrid_value(
    key: &str,
    left_v: &str,
    right_v: &str,
    stressed: bool,
    vram_comfortable: bool,
    vram_tight: bool,
) -> (String, &'static str) {
    // Returns (chosen_value, origin: "left" | "right" | "derived")
    match key {
        "texture_detail" => {
            let l_rank = texture_rank(left_v);
            let r_rank = texture_rank(right_v);
            if vram_comfortable && !vram_tight {
                // Keep sharper textures when VRAM headroom is comfortable (e.g., 71.8% peak),
                // but avoid jumping to full/"default" on stressed handhelds if a 1-level-down option exists.
                let prefer_cap = if stressed { 2 } else { 3 };
                let l_ok = l_rank <= prefer_cap;
                let r_ok = r_rank <= prefer_cap;
                match (l_ok, r_ok) {
                    (true, true) => {
                        if r_rank > l_rank {
                            (right_v.to_owned(), "right")
                        } else {
                            (left_v.to_owned(), "left")
                        }
                    }
                    (true, false) => (left_v.to_owned(), "left"),
                    (false, true) => (right_v.to_owned(), "right"),
                    (false, false) => {
                        if r_rank < l_rank {
                            (right_v.to_owned(), "right")
                        } else {
                            (left_v.to_owned(), "left")
                        }
                    }
                }
            } else if r_rank < l_rank {
                (right_v.to_owned(), "right")
            } else {
                (left_v.to_owned(), "left")
            }
        }
        "upscaler_mode"
        | "draw_scale"
        | "crowd_density"
        | "traffic_density"
        | "console"
        | "resolution"
        | "full_reflections"
        | "ray_reconstruction"
        | "neural_rendering"
        | "frame_warp" => {
            let cmp = compare_load_direction(key, left_v, right_v);
            if stressed {
                // Prefer lighter/smoother value under load
                match cmp {
                    Some(Ordering::Less) => (right_v.to_owned(), "right"),
                    _ => (left_v.to_owned(), "left"),
                }
            } else {
                // Ample headroom -> prefer sharper/richer value
                match cmp {
                    Some(Ordering::Greater) => (right_v.to_owned(), "right"),
                    _ => (left_v.to_owned(), "left"),
                }
            }
        }
        "frame_rate" => {
            let lr = fps_cap_rank(left_v);
            let rr = fps_cap_rank(right_v);
            if stressed {
                if rr < lr {
                    (right_v.to_owned(), "right")
                } else {
                    (left_v.to_owned(), "left")
                }
            } else if rr > lr {
                (right_v.to_owned(), "right")
            } else {
                (left_v.to_owned(), "left")
            }
        }
        "frame_generation" => {
            if vram_tight {
                if bool_on_rank(right_v) < bool_on_rank(left_v) {
                    (right_v.to_owned(), "right")
                } else {
                    (left_v.to_owned(), "left")
                }
            } else {
                (right_v.to_owned(), "right")
            }
        }
        "perf_alerts" => {
            if right_v == "auto" {
                ("auto".into(), "right")
            } else {
                (left_v.to_owned(), "left")
            }
        }
        _ => (right_v.to_owned(), "right"),
    }
}

fn build_hybrid_plan(
    input: &CompareInput<'_>,
    device: &DeviceProfile,
    left_name: &str,
    right_name: &str,
    diffs: &[ProfileDiffItem],
    left_vram: &ProfileVramSummary,
    right_vram: &ProfileVramSummary,
    left_tel: Option<&ProfileTelemetrySummary>,
    right_tel: Option<&ProfileTelemetrySummary>,
) -> Option<PlanProposal> {
    if left_name == right_name {
        return None;
    }

    let latest_session = input.sessions.last();
    let findings: &[Finding] = latest_session.map(|s| s.findings.as_slice()).unwrap_or(&[]);
    let latest_metrics = latest_session.map(|s| &s.metrics);

    let best_fps = [
        right_tel.and_then(|t| t.p50_fps.or(t.avg_fps)),
        left_tel.and_then(|t| t.p50_fps.or(t.avg_fps)),
        latest_metrics.and_then(|m| m.p50_fps.or(m.avg_fps)),
    ]
    .into_iter()
    .flatten()
    .reduce(f32::min);

    let stressed = device.form_factor == FormFactor::Handheld
        || best_fps.is_some_and(|fps| fps < 35.0)
        || findings.iter().any(|f| {
            matches!(
                f.id.as_str(),
                "low_fps" | "gpu_bound" | "cpu_bound" | "stutter_spikes" | "vram_pressure"
            )
        });

    // Check real VRAM peak ratio (prefer right/latest session since AI Tuned reflects recent texture level)
    let peak_ratio = right_tel
        .and_then(|t| match (t.vram_peak_gb, t.vram_budget_gb) {
            (Some(p), Some(b)) if b > 0.1 => Some(p / b),
            _ => None,
        })
        .or_else(|| {
            latest_metrics.and_then(|m| match (m.vram_peak_mb, m.vram_budget_mb) {
                (Some(p), Some(b)) if b > 0 => Some(p as f32 / b as f32),
                _ => None,
            })
        })
        .or_else(|| match (input.observed_vram_peak_mb, input.observed_budget_mb) {
            (Some(p), b) if b > 0 => Some(p as f32 / b as f32),
            _ => None,
        });

    let vram_tight = peak_ratio.is_some_and(|r| r >= 0.88)
        || findings.iter().any(|f| f.id == "vram_pressure")
        || (left_vram.verdict == "over" && right_vram.verdict == "over");
    let vram_comfortable = !vram_tight
        && peak_ratio.map_or(
            right_vram.verdict == "fits" && device.effective_vram_budget_gb >= 8.0,
            |r| r < 0.82,
        );

    let kb = knowledge_base();
    let mut candidate_changes: Vec<SettingChange> = Vec::new();
    let mut from_left_count = 0usize;
    let mut from_right_count = 0usize;
    let mut merged_upscaler_mode: Option<String> = None;

    for diff in diffs.iter().filter(|d| d.is_tunable) {
        if diff.key == "upscaler_sharpening" {
            continue; // aligned cleanly after merged upscaler_mode is decided
        }
        let (chosen, origin) = pick_hybrid_value(
            &diff.key,
            &diff.left_value,
            &diff.right_value,
            stressed,
            vram_comfortable,
            vram_tight,
        );
        if diff.key == "upscaler_mode" {
            merged_upscaler_mode = Some(chosen.clone());
        }
        if origin == "left" {
            from_left_count += 1;
        } else if origin == "right" {
            from_right_count += 1;
        }

        let cur = current_value(input.config, input.active_values, &diff.key, diff.target);
        let card = kb.card(&diff.key);
        let base_effect = card.map_or_else(EffectVector::default, |c| c.effects);
        let picked_from = if origin == "left" { left_name } else { right_name };
        let (reason_en, reason_ar) = if diff.key == "texture_detail" && vram_comfortable {
            (
                format!("Kept sharper textures from {picked_from} — observed VRAM has comfortable headroom."),
                format!("الاحتفاظ بخامات أوضح من {picked_from} — ذاكرة VRAM لديها مساحة حرة آمنة."),
            )
        } else if stressed {
            (
                format!("Adopted smoother/lighter value from {picked_from} for higher FPS & 1% Low."),
                format!("اعتماد القيمة الأخف والأكثر سلاسة من {picked_from} لرفع الإطارات وثبات 1% Low."),
            )
        } else {
            (
                format!("Adopted best balanced value from {picked_from}."),
                format!("اعتماد القيمة الأفضل توازناً من {picked_from}."),
            )
        };

        let ch = SettingChange {
            key: diff.key.clone(),
            label: diff.label.clone(),
            target: diff.target,
            from: cur.clone(),
            to: chosen.clone(),
            reason_id: "hybrid_profile_merge".into(),
            reason_en,
            reason_ar,
            effect: directional_effect(&diff.key, &cur, &chosen, base_effect),
            requires_restart: card.map_or(diff.target == SettingTarget::LaunchOption, |c| {
                c.requires_restart
            }),
            risk: card.map_or(RiskLevel::Safe, |c| c.risk),
        };
        if !is_effective_noop(input.config, input.active_values, &ch) {
            candidate_changes.push(ch);
        }
    }

    // Align upscaler_sharpening with merged upscaler_mode if sharpening differed
    if let Some(sharp_diff) = diffs.iter().find(|d| d.key == "upscaler_sharpening" && d.is_tunable) {
        let eff_mode = merged_upscaler_mode.unwrap_or_else(|| {
            effective_setting_value(
                input.config,
                input.active_values,
                "upscaler_mode",
                SettingTarget::SettingsIni,
            )
        });
        let target_sharp = if upscaler_mode_rank(&eff_mode) <= 2 {
            "0.3"
        } else {
            "0.2"
        };
        let cur = current_value(
            input.config,
            input.active_values,
            "upscaler_sharpening",
            SettingTarget::SettingsIni,
        );
        let ch = SettingChange {
            key: sharp_diff.key.clone(),
            label: sharp_diff.label.clone(),
            target: SettingTarget::SettingsIni,
            from: cur,
            to: target_sharp.into(),
            reason_id: "hybrid_sharpening_match".into(),
            reason_en: "Matches sharpening cleanly to the hybrid upscaler mode.".into(),
            reason_ar: "يضبط الحدة بما يتناسب بدقة مع وضع الترقية المختار في الدمج.".into(),
            effect: EffectVector {
                quality: 1,
                ..Default::default()
            },
            requires_restart: false,
            risk: RiskLevel::Safe,
        };
        if !is_effective_noop(input.config, input.active_values, &ch) {
            candidate_changes.push(ch);
        }
    }

    let goal = choose_goal_for_session(input.config, device);
    let eng_input = EngineInput {
        hw: input.hw,
        system_ram_bytes: input.system_ram_bytes,
        observed_budget_mb: input.observed_budget_mb,
        observed_vram_peak_mb: input.observed_vram_peak_mb,
        config: input.config,
        values: input.active_values,
        goal,
        findings,
        session_metrics: latest_metrics,
        runtime_caps: input.runtime_caps,
        recent_audit: input.audit_log,
        recent_sessions: input.sessions,
        explicit_goal_request: true,
        current_session_ended_at: None,
        favorite: None,
    };
    enforce_vram_fit(device, &eng_input, &mut candidate_changes, &mut push_override_helper);
    candidate_changes.retain(|c| !is_effective_noop(input.config, input.active_values, c));

    let validated = validate_changes(
        device,
        input.hw,
        input.config,
        input.active_values,
        &candidate_changes,
        input.observed_budget_mb,
        false,
    )
    .ok()?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    let observed_peak_gb = input
        .observed_vram_peak_mb
        .or_else(|| latest_metrics.and_then(|m| m.vram_peak_mb))
        .filter(|&mb| mb > 0)
        .map(|mb| ((mb as f64 / 1024.0) * 100.0).round() as f32 / 100.0);

    let mut fit = validated.fit;
    fit.observed_peak_gb = observed_peak_gb;

    let advisories = vec![Advisory {
        id: "hybrid_summary".into(),
        severity: Severity::Info,
        text_en: format!(
            "Smart Hybrid combines {from_left_count} strength(s) from \"{left_name}\" and {from_right_count} from \"{right_name}\" without touching \"{left_name}\"."
        ),
        text_ar: format!(
            "الدمج الهجين يجمع {from_left_count} ميزة من «{left_name}» مع {from_right_count} ميزة من «{right_name}» ويحفظها في AI Tuned دون المساس ببروفايل «{left_name}»."
        ),
        mod_name: None,
    }];

    Some(PlanProposal {
        schema: ASSISTANT_SCHEMA_VERSION,
        plan_id: format!(
            "bw-hybrid-{}",
            &validated.plan_hash[..10.min(validated.plan_hash.len())]
        ),
        goal,
        goal_label_en: format!("Smart Hybrid ({left_name} + {right_name})"),
        goal_label_ar: format!("الدمج الهجين ({left_name} + {right_name})"),
        device_label: format!(
            "{} · {:.1} GB VRAM · {}×{}",
            device.gpu_name, device.vram_gb, device.display_width, device.display_height
        ),
        form_factor: device.form_factor.as_str().into(),
        changes: validated.changes,
        fit,
        confidence: 0.94,
        risk: validated.risk,
        alternatives: vec![],
        advisories,
        findings_used: findings.iter().map(|f| f.id.clone()).collect(),
        plan_hash: validated.plan_hash,
        created_at: now,
        is_experimental_trial: false,
        trial_comparison: None,
    })
}

fn build_verdict(
    left_name: &str,
    right_name: &str,
    diffs: &[ProfileDiffItem],
    left_tel: Option<&ProfileTelemetrySummary>,
    right_tel: Option<&ProfileTelemetrySummary>,
    hybrid_plan: Option<&PlanProposal>,
) -> (String, String) {
    if left_name == right_name {
        return (
            "Only one profile exists right now. Create a custom profile or apply an AI plan to compare side by side.".into(),
            "يوجد بروفايل واحد فقط حالياً. أنشئ بروفايلاً مخصصاً أو طبّق خطة ذكاء للمقارنة جنباً إلى جنب.".into(),
        );
    }
    if diffs.is_empty() {
        return (
            format!("\"{left_name}\" and \"{right_name}\" currently have identical effective settings."),
            format!("البروفايلان «{left_name}» و«{right_name}» متطابقان تماماً في الإعدادات الفعلية حالياً."),
        );
    }

    let left_lighter = diffs.iter().filter(|d| d.advantage == "left_lighter").count();
    let right_lighter = diffs.iter().filter(|d| d.advantage == "right_lighter").count();
    let hybrid_changes = hybrid_plan.map_or(0, |p| p.changes.len());

    let tel_part_en = match (
        left_tel.and_then(|t| t.p50_fps.or(t.avg_fps)),
        right_tel.and_then(|t| t.p50_fps.or(t.avg_fps)),
    ) {
        (Some(lf), Some(rf)) => format!(
            " Recorded gameplay: \"{left_name}\" {:.1} FPS vs \"{right_name}\" {:.1} FPS.",
            lf, rf
        ),
        _ => String::new(),
    };
    let tel_part_ar = match (
        left_tel.and_then(|t| t.p50_fps.or(t.avg_fps)),
        right_tel.and_then(|t| t.p50_fps.or(t.avg_fps)),
    ) {
        (Some(lf), Some(rf)) => format!(
            " نتائج اللعب المسجلة: «{left_name}» {:.1} FPS مقابل «{right_name}» {:.1} FPS.",
            lf, rf
        ),
        _ => String::new(),
    };

    let hybrid_en = if hybrid_changes > 0 {
        format!(" Smart Hybrid proposes {hybrid_changes} validated tweak(s) to combine the best of both.")
    } else {
        " Your active profile already matches the Smart Hybrid optimum.".into()
    };
    let hybrid_ar = if hybrid_changes > 0 {
        format!(" يقترح الدمج الهجين {hybrid_changes} تعديلات موثّقة تجمع أقوى ما في البروفايلين.")
    } else {
        " بروفايلك النشط يطابق بالفعل أفضل دمج هجين بينهما.".into()
    };

    let en = format!(
        "Found {} differing setting(s): \"{left_name}\" is lighter on {left_lighter} lever(s), \"{right_name}\" is lighter on {right_lighter}.{tel_part_en}{hybrid_en}",
        diffs.len()
    );
    let ar = format!(
        "تم رصد {} فروقات فعلية: «{left_name}» أخف في {left_lighter} إعداد، و«{right_name}» أخف في {right_lighter}.{tel_part_ar}{hybrid_ar}",
        diffs.len()
    );
    (en, ar)
}

pub fn compare_profiles(input: &CompareInput<'_>) -> ProfileComparison {
    let device = classify_device(
        input.hw,
        input.system_ram_bytes,
        input.observed_budget_mb,
        input.runtime_caps,
    );
    let available = list_available_profiles(input.config);
    let (left_name, right_name) = pick_default_pair(
        &available,
        &input.config.active_profile,
        input.left_profile,
        input.right_profile,
    );

    let (left_cfg, left_vals) = resolve_profile_state(input.config, input.active_values, &left_name)
        .unwrap_or_else(|| (input.config.clone(), input.active_values.clone()));
    let (right_cfg, right_vals) =
        resolve_profile_state(input.config, input.active_values, &right_name)
            .unwrap_or_else(|| (input.config.clone(), input.active_values.clone()));

    let kb = knowledge_base();
    let mut diffs: Vec<ProfileDiffItem> = Vec::new();
    let mut identical_count = 0usize;

    // 1. Compare all allowlisted tunable launch options
    for &key in TUNABLE_LAUNCH_KEYS {
        let lv = effective_setting_value(&left_cfg, &left_vals, key, SettingTarget::LaunchOption);
        let rv = effective_setting_value(&right_cfg, &right_vals, key, SettingTarget::LaunchOption);
        if lv == rv {
            identical_count += 1;
            continue;
        }
        let label = kb.card(key).map_or_else(|| key.to_owned(), |c| c.label.clone());
        let (advantage, note_en, note_ar) = describe_diff(key, &left_name, &right_name, &lv, &rv);
        diffs.push(ProfileDiffItem {
            key: key.into(),
            label,
            target: SettingTarget::LaunchOption,
            is_tunable: true,
            left_value: lv,
            right_value: rv,
            advantage,
            note_en,
            note_ar,
        });
    }

    // 2. Compare all allowlisted tunable settings.ini keys
    for &key in TUNABLE_SETTINGS_KEYS {
        let lv = effective_setting_value(&left_cfg, &left_vals, key, SettingTarget::SettingsIni);
        let rv = effective_setting_value(&right_cfg, &right_vals, key, SettingTarget::SettingsIni);
        if lv == rv {
            identical_count += 1;
            continue;
        }
        let label = kb.card(key).map_or_else(|| key.to_owned(), |c| c.label.clone());
        let (advantage, note_en, note_ar) = describe_diff(key, &left_name, &right_name, &lv, &rv);
        diffs.push(ProfileDiffItem {
            key: key.into(),
            label,
            target: SettingTarget::SettingsIni,
            is_tunable: true,
            left_value: lv,
            right_value: rv,
            advantage,
            note_en,
            note_ar,
        });
    }

    // 3. Account for custom/untested settings preserved or differing between both profiles
    let mut extra_keys: BTreeSet<&str> = BTreeSet::new();
    for k in left_vals.keys().chain(right_vals.keys()) {
        let ks = k.as_str();
        if !TUNABLE_SETTINGS_KEYS.contains(&ks)
            && !is_denylisted(ks)
            && settings::in_profiles(ks)
        {
            extra_keys.insert(ks);
        }
    }
    for key in extra_keys {
        let lv = effective_setting_value(&left_cfg, &left_vals, key, SettingTarget::SettingsIni);
        let rv = effective_setting_value(&right_cfg, &right_vals, key, SettingTarget::SettingsIni);
        if lv == rv {
            identical_count += 1;
            continue;
        }
        let label = kb.card(key).map_or_else(|| key.to_owned(), |c| c.label.clone());
        diffs.push(ProfileDiffItem {
            key: key.into(),
            label,
            target: SettingTarget::SettingsIni,
            is_tunable: false,
            left_value: lv,
            right_value: rv,
            advantage: "neutral".into(),
            note_en: "Custom advanced setting (kept read-only in comparison).".into(),
            note_ar: "إعداد متقدم مخصص (يُعرض للشفافية دون تعديل تلقائي).".into(),
        });
    }

    let left_vram = estimate_vram(input.hw, &left_cfg, &left_vals, input.observed_budget_mb);
    let right_vram = estimate_vram(input.hw, &right_cfg, &right_vals, input.observed_budget_mb);

    let pre_ai = infer_pre_ai_profile(&available, input.undo_stack);
    let left_telemetry = summarize_profile_telemetry(
        &left_name,
        input.sessions,
        input.audit_log,
        pre_ai.as_deref(),
    );
    let right_telemetry = summarize_profile_telemetry(
        &right_name,
        input.sessions,
        input.audit_log,
        pre_ai.as_deref(),
    );

    let hybrid_plan = build_hybrid_plan(
        input,
        &device,
        &left_name,
        &right_name,
        &diffs,
        &left_vram,
        &right_vram,
        left_telemetry.as_ref(),
        right_telemetry.as_ref(),
    );

    let (verdict_en, verdict_ar) = build_verdict(
        &left_name,
        &right_name,
        &diffs,
        left_telemetry.as_ref(),
        right_telemetry.as_ref(),
        hybrid_plan.as_ref(),
    );

    ProfileComparison {
        available_profiles: available,
        active_profile: input.config.active_profile.clone(),
        left_profile: left_name,
        right_profile: right_name,
        identical_count,
        diffs,
        left_vram,
        right_vram,
        left_telemetry,
        right_telemetry,
        hybrid_plan,
        verdict_en,
        verdict_ar,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        assistant::contracts::{Goal, SessionMetrics},
        config::SettingsProfile,
        hardware::architecture,
    };

    fn legion_go_hw() -> Hardware {
        Hardware {
            gpu: Some("AMD Radeon(TM) Graphics".into()),
            arch: architecture(Some("AMD Radeon(TM) Graphics")),
            vendor_id: Some(0x1002),
            vram_bytes: Some(6 << 30),
            display_width: Some(1280),
            display_height: Some(800),
            logical_cores: 16,
            os: "Windows 11".into(),
            driver: None,
            driver_version: None,
            additional_adapters: vec![],
            memory_modules: vec![],
        }
    }

    #[test]
    fn compares_custom_profile_and_ai_tuned_and_builds_hybrid_merge() {
        let hw = legion_go_hw();
        let mut cfg = Config::default();
        cfg.active_profile = "AI Tuned".into();
        cfg.launch.console = "series-s".into();
        cfg.launch.resolution = "1280x800".into();

        // Active AI Tuned settings (Session 9 state)
        let ai_values = Values::from([
            ("upscaler".into(), "fsr".into()),
            ("upscaler_mode".into(), "performance".into()),
            ("upscaler_sharpening".into(), "0.3".into()),
            ("frame_rate".into(), "30".into()),
            ("draw_scale".into(), "60%".into()),
            ("crowd_density".into(), "40%".into()),
            ("traffic_density".into(), "40%".into()),
            ("texture_detail".into(), "1 level down".into()),
            ("perf_alerts".into(), "auto".into()),
            ("bvh_quality".into(), "low".into()),
        ]);

        // Saved Profile 1 (User's custom lighter world/crowds, balanced upscaler, softer textures)
        let profile1_values = Values::from([
            ("upscaler".into(), "fsr".into()),
            ("upscaler_mode".into(), "balanced".into()),
            ("upscaler_sharpening".into(), "0.2".into()),
            ("frame_rate".into(), "30".into()),
            ("draw_scale".into(), "50%".into()),
            ("crowd_density".into(), "25%".into()),
            ("traffic_density".into(), "25%".into()),
            ("texture_detail".into(), "2 levels down".into()),
            ("perf_alerts".into(), "off".into()),
            ("bvh_quality".into(), "low".into()),
        ]);
        cfg.profiles.insert(
            "Profile 1".into(),
            SettingsProfile {
                launch: cfg.launch.portable(),
                settings: profile1_values,
            },
        );

        let audit = vec![AuditEntry {
            id: "snap-1".into(),
            timestamp: 2000,
            action: "apply".into(),
            plan_id: "bw-handheld-1".into(),
            goal: Goal::Handheld,
            profile_name: "AI Tuned".into(),
            change_count: 5,
            summary: vec![],
        }];

        let sessions = vec![
            SessionRecord {
                id: "s-profile1".into(),
                started_at: 1000,
                ended_at: 1800,
                duration_secs: 800,
                live_monitored: true,
                analysis_mode: "live".into(),
                metrics: SessionMetrics {
                    avg_fps: Some(18.1),
                    p50_fps: Some(17.1),
                    p1_low_fps: Some(11.2),
                    vram_peak_mb: Some(8916),
                    vram_budget_mb: Some(9780),
                    ..Default::default()
                },
                findings: vec![],
                recommended_plan: None,
                dismissed: false,
                active_profile: None, // legacy pre-v1.3.2 session -> inferred via audit!
            },
            SessionRecord {
                id: "s-ai".into(),
                started_at: 2500,
                ended_at: 3244,
                duration_secs: 744,
                live_monitored: true,
                analysis_mode: "live".into(),
                metrics: SessionMetrics {
                    avg_fps: Some(17.2),
                    p50_fps: Some(17.1),
                    p1_low_fps: Some(10.8),
                    vram_peak_mb: Some(7353),
                    vram_budget_mb: Some(10247),
                    ..Default::default()
                },
                findings: vec![],
                recommended_plan: None,
                dismissed: false,
                active_profile: Some("AI Tuned".into()),
            },
        ];

        let cmp = compare_profiles(&CompareInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 10247,
            observed_vram_peak_mb: Some(7353),
            config: &cfg,
            active_values: &ai_values,
            runtime_caps: RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            sessions: &sessions,
            audit_log: &audit,
            undo_stack: &[],
            left_profile: None,
            right_profile: None,
        });

        assert_eq!(cmp.left_profile, "Profile 1");
        assert_eq!(cmp.right_profile, "AI Tuned");
        assert_eq!(cmp.diffs.len(), 7, "Exactly the 7 real diffs should be shown");
        assert!(cmp.identical_count >= 10, "Shared settings must be counted");

        // Telemetry matched both profiles cleanly!
        let lt = cmp.left_telemetry.as_ref().expect("Profile 1 telemetry inferred");
        assert_eq!(lt.source, "inferred");
        assert_eq!(lt.avg_fps, Some(18.1));
        let rt = cmp.right_telemetry.as_ref().expect("AI Tuned telemetry recorded");
        assert_eq!(rt.source, "recorded");
        assert_eq!(rt.avg_fps, Some(17.2));

        // Smart Hybrid combines performance + 1 level down (already active on AI Tuned)
        // WITH draw_scale=50%, crowd_density=25%, traffic_density=25% from Profile 1!
        let hybrid = cmp.hybrid_plan.expect("Hybrid plan must be generated");
        let keys: Vec<(&str, &str)> = hybrid
            .changes
            .iter()
            .map(|c| (c.key.as_str(), c.to.as_str()))
            .collect();
        assert!(keys.contains(&("draw_scale", "50%")), "got {:?}", keys);
        assert!(keys.contains(&("crowd_density", "25%")), "got {:?}", keys);
        assert!(keys.contains(&("traffic_density", "25%")), "got {:?}", keys);
        // Keeps sharper 1 level down textures (VRAM peak is only 71.8%!) & performance upscaler!
        assert!(!keys.iter().any(|(k, _)| *k == "texture_detail"));
        assert!(!keys.iter().any(|(k, _)| *k == "upscaler_mode"));
        assert_ne!(hybrid.fit.after_verdict, "over");
    }
}
