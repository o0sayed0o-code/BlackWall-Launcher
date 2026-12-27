//! M4: Lightweight Always-On Gameplay Observer & Deterministic Detectors.
//!
//! Runs with ZERO LLM involvement (< 0.1% CPU) by inspecting lines already streamed
//! by `process/runner.rs`, plus post-session `vram_observed` and `mods/ViceHook.log`.
//! Strictly gated by `config.assistant.live_monitoring` (user's ON/OFF switch).

use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

use regex::Regex;

use crate::{
    config::Config,
    hardware::Hardware,
    settings::{self, Values},
};

use super::{
    contracts::{EvidenceItem, Finding, Goal, RuntimeCaps, SessionMetrics, Severity},
    engine::{EngineInput, generate_plan},
    profile::{classify_device, detect_system_ram_bytes},
    session_store::SessionRecord,
};

/// In-memory accumulator active only during a single `Kind::Play` run.
#[derive(Debug)]
pub struct LiveObserver {
    pub enabled: bool,
    pub analysis_mode: String,
    pub started_at: u64,
    fps_samples: Vec<f32>,
    frame_ms_samples: Vec<f32>,
    stutter_spikes: u32,
    vram_oom_hits: u32,
    vram_pressure_hits: u32,
    gpu_hang_code: Option<String>,
    pagefile_oom: bool,
    low_mem_32bit: bool,
    pipeline_compiles: u32,
    heavy_mods: BTreeMap<String, f32>,
}

impl LiveObserver {
    pub fn new(live_monitoring: bool, analysis_mode: String) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self {
            enabled: live_monitoring,
            analysis_mode,
            started_at: now,
            fps_samples: Vec::new(),
            frame_ms_samples: Vec::new(),
            stutter_spikes: 0,
            vram_oom_hits: 0,
            vram_pressure_hits: 0,
            gpu_hang_code: None,
            pagefile_oom: false,
            low_mem_32bit: false,
            pipeline_compiles: 0,
            heavy_mods: BTreeMap::new(),
        }
    }

    /// Observe a single stdout/stderr line from the running game process.
    /// Does NOTHING when `live_monitoring` is turned off by the user.
    pub fn observe_line(&mut self, line: &str) {
        if !self.enabled {
            return;
        }
        let text = line.trim();
        if text.is_empty() {
            return;
        }

        // 1. Present interval distribution (`times between presents over N frames: ... total interval U us`)
        static RE_INTERVAL: OnceLock<Regex> = OnceLock::new();
        let re_interval = RE_INTERVAL.get_or_init(|| {
            Regex::new(r"\btimes between presents over (\d+) frames:.*\btotal interval (\d+) us\b")
                .unwrap()
        });
        if let Some(cap) = re_interval.captures(text)
            && let (Ok(frames), Ok(us)) = (cap[1].parse::<u64>(), cap[2].parse::<u64>())
            && frames > 0
            && us > 0
        {
            let fps = (frames as f64 * 1e6 / us as f64) as f32;
            let ms = (us as f64 / (frames as f64 * 1000.0)) as f32;
            self.record_frame_sample(fps, ms);
        } else {
            static RE_FPS: OnceLock<Regex> = OnceLock::new();
            let re_fps = RE_FPS.get_or_init(|| {
                Regex::new(r"(?i)\b(\d+(?:\.\d+)?)\s*fps,?\s+(\d+(?:\.\d+)?)\s*ms/frame\b").unwrap()
            });
            if let Some(cap) = re_fps.captures(text)
                && let (Ok(fps), Ok(ms)) = (cap[1].parse::<f32>(), cap[2].parse::<f32>())
                && fps.is_finite()
                && ms.is_finite()
                && fps > 0.1
                && fps < 1000.0
            {
                self.record_frame_sample(fps, ms);
            }
        }

        // 2. Explicit VRAM OOM / pressure
        let lower = text.to_ascii_lowercase();
        if lower.contains("out of vram") || lower.contains("e_outofmemory") {
            self.vram_oom_hits = self.vram_oom_hits.saturating_add(1);
        } else if lower.contains("memory pressure") || lower.contains("vram pressure") || lower.contains("over budget") {
            self.vram_pressure_hits = self.vram_pressure_hits.saturating_add(1);
        }

        // 3. DXGI GPU hang / device removed
        for code in ["0x887a0005", "0x887a0006", "0x887a0007"] {
            if lower.contains(code) {
                self.gpu_hang_code = Some(code.to_ascii_uppercase());
            }
        }

        // 4. Windows Pagefile / commit limit (os error 1455)
        if lower.contains("os error 1455") || lower.contains("commit limit reached") {
            self.pagefile_oom = true;
        }

        // 5. 32-bit low memory refused
        if lower.contains("xmemvirtualalloc: failed") && lower.contains("constrained=true") {
            self.low_mem_32bit = true;
        }

        // 6. Runtime pipeline compile stalls
        if lower.contains("compiling pipeline") || lower.contains("compiled pipeline") {
            self.pipeline_compiles = self.pipeline_compiles.saturating_add(1);
        }

        // 7. Heavy mod plugin timing line (also scanned from ViceHook.log at exit)
        if let Some((mod_name, ms)) = parse_vicehook_stutter_line(text) {
            let entry = self.heavy_mods.entry(mod_name).or_insert(0.0);
            if ms > *entry {
                *entry = ms;
            }
        }
    }

    fn record_frame_sample(&mut self, fps: f32, ms: f32) {
        if self.fps_samples.len() < 7200 {
            self.fps_samples.push(fps);
            self.frame_ms_samples.push(ms);
        }
        if ms >= 55.0 {
            self.stutter_spikes = self.stutter_spikes.saturating_add(1);
        }
    }

    /// Scans `mods/ViceHook.log` (read-only tail) if present beside `blackwall.exe`
    /// or inside `mods_dir` to detect plugins taking > 5 ms/frame.
    pub fn scan_vicehook_logs(&mut self, runner_root: &Path, extra_mods_dir: &Path) {
        let mut candidates = vec![runner_root.join("mods").join("ViceHook.log")];
        if extra_mods_dir.is_absolute() {
            candidates.push(extra_mods_dir.join("ViceHook.log"));
        }
        for path in candidates {
            let Ok(meta) = fs::metadata(&path) else { continue };
            // Only consider logs written/modified during or right before this session
            let recent = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .is_none_or(|t| t.as_secs() + 10 >= self.started_at);
            if !recent {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&path) {
                for line in text.lines().rev().take(600) {
                    if let Some((mod_name, ms)) = parse_vicehook_stutter_line(line) {
                        let entry = self.heavy_mods.entry(mod_name).or_insert(0.0);
                        if ms > *entry {
                            *entry = ms;
                        }
                    }
                }
            }
        }
    }

    /// Finalizes the session, evaluates deterministic findings, and generates a
    /// strict-validated `PlanProposal` for the Post-Session Recommendation Window.
    pub fn finalize(
        mut self,
        hw: &Hardware,
        config: &Config,
        values: &Values,
        runner_root: &Path,
        crashed: bool,
        crash_summary: Option<String>,
        runtime_caps: RuntimeCaps,
    ) -> SessionRecord {
        let ended_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(self.started_at, |d| d.as_secs());
        let duration_secs = ended_at.saturating_sub(self.started_at);

        if self.enabled || self.analysis_mode == "post_only" {
            self.scan_vicehook_logs(runner_root, &config.paths.mods_dir);
        }

        // Read observed VRAM telemetry written by Black Wall runtime
        let vram_obs = config
            .paths
            .data_dir
            .is_absolute()
            .then(|| settings::load_vram_observed(&config.paths.data_dir))
            .flatten()
            .filter(|o| Some(o.gpu.as_str()) == hw.gpu.as_deref());

        let observed_budget_mb = vram_obs.as_ref().map_or(0, |o| i64::from(o.median_budget_mb));
        let metrics = compute_metrics(&self, duration_secs, vram_obs.as_ref(), crashed, crash_summary);
        let session_id = format!("session-{ended_at}");

        let ram = detect_system_ram_bytes();
        let profile = classify_device(hw, ram, observed_budget_mb, runtime_caps);
        let findings = evaluate_findings(&self, &metrics, &profile, config, &session_id);

        // Generate a validated post-session proposal tailored to the user's goal + real findings.
        let goal = choose_goal_for_session(config.assistant.default_goal, &profile);
        let plan = generate_plan(&EngineInput {
            hw,
            system_ram_bytes: ram,
            observed_budget_mb,
            config,
            values,
            goal,
            findings: &findings,
            session_metrics: Some(&metrics),
            runtime_caps,
        })
        .ok();

        SessionRecord {
            id: session_id,
            started_at: self.started_at,
            ended_at,
            duration_secs,
            live_monitored: self.enabled,
            analysis_mode: self.analysis_mode,
            metrics,
            findings,
            recommended_plan: plan,
            dismissed: false,
        }
    }
}

fn choose_goal_for_session(preferred: Goal, _profile: &super::profile::DeviceProfile) -> Goal {
    preferred
}

pub fn parse_vicehook_stutter_line(line: &str) -> Option<(String, f32)> {
    static RE_VH: OnceLock<Regex> = OnceLock::new();
    let re = RE_VH.get_or_init(|| {
        Regex::new(r"plugin\s+([A-Za-z0-9_.\-]+\.(?:asi|dll|lua))\s+takes\s+(\d+(?:\.\d+)?)\s*ms\s+a\s+frame")
            .unwrap()
    });
    let cap = re.captures(line)?;
    let name = cap[1].to_owned();
    let ms: f32 = cap[2].parse().ok()?;
    (ms >= 5.0).then_some((name, ms))
}

fn compute_metrics(
    obs: &LiveObserver,
    duration_secs: u64,
    vram_obs: Option<&crate::budget::vram::VramObserved>,
    crashed: bool,
    crash_summary: Option<String>,
) -> SessionMetrics {
    let mut fps_sorted = obs.fps_samples.clone();
    fps_sorted.sort_by(|a, b| a.total_cmp(b));
    let mut ms_sorted = obs.frame_ms_samples.clone();
    ms_sorted.sort_by(|a, b| a.total_cmp(b));

    let avg_fps = (!obs.fps_samples.is_empty())
        .then(|| obs.fps_samples.iter().sum::<f32>() / obs.fps_samples.len() as f32)
        .map(round1);
    let p50_fps = percentile(&fps_sorted, 0.50).map(round1);
    let p1_low_fps = percentile(&fps_sorted, 0.01).map(round1);
    let avg_frame_ms = (!obs.frame_ms_samples.is_empty())
        .then(|| obs.frame_ms_samples.iter().sum::<f32>() / obs.frame_ms_samples.len() as f32)
        .map(round1);
    let p99_frame_ms = percentile(&ms_sorted, 0.99).map(round1);

    SessionMetrics {
        duration_secs,
        avg_fps,
        p50_fps,
        p1_low_fps,
        avg_frame_ms,
        p99_frame_ms,
        vram_peak_mb: vram_obs.map(|o| o.peak_used_mb),
        vram_budget_mb: vram_obs.map(|o| o.median_budget_mb),
        max_vram_pressure: vram_obs.map_or(0, |o| o.max_pressure_level),
        stutter_spikes: obs.stutter_spikes,
        crashed,
        crash_summary,
    }
}

fn percentile(sorted: &[f32], p: f32) -> Option<f32> {
    if sorted.is_empty() {
        return None;
    }
    let idx = ((sorted.len() - 1) as f32 * p.clamp(0.0, 1.0)).round() as usize;
    sorted.get(idx).copied()
}

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

fn evaluate_findings(
    obs: &LiveObserver,
    metrics: &SessionMetrics,
    profile: &super::profile::DeviceProfile,
    config: &Config,
    session_id: &str,
) -> Vec<Finding> {
    let mut out = Vec::new();
    let ts = obs.started_at;

    // 1) VRAM OOM or Pressure
    if obs.vram_oom_hits > 0 {
        out.push(Finding {
            id: "vram_oom".into(),
            severity: Severity::Error,
            confidence: 0.98,
            title_en: "Out of VRAM Detected".into(),
            title_ar: "نفاد ذاكرة كرت الشاشة (Out of VRAM)".into(),
            detail_en: "The game reported an Out-of-VRAM failure. Lowering texture detail, console tier, or upscaler scale will stabilize playback.".into(),
            detail_ar: "أبلغت اللعبة عن نفاد ذاكرة VRAM. خفض القوام أو وضع الكونسول أو الترقية سيحل المشكلة.".into(),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "vram.oom_events".into(),
                value: obs.vram_oom_hits.to_string(),
                limit: Some("0".into()),
            }],
            related_settings: vec!["console".into(), "texture_detail".into(), "upscaler_mode".into(), "resolution".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    } else if metrics.max_vram_pressure >= 2
        || obs.vram_pressure_hits >= 2
        || metrics
            .vram_peak_mb
            .zip(metrics.vram_budget_mb)
            .is_some_and(|(peak, bud)| bud > 0 && (peak as f32 / bud as f32) >= 0.92)
    {
        let peak_str = metrics
            .vram_peak_mb
            .map_or_else(|| "high".into(), |v| format!("{v} MB"));
        let bud_str = metrics.vram_budget_mb.map(|v| format!("{v} MB"));
        out.push(Finding {
            id: "vram_pressure".into(),
            severity: Severity::Warn,
            confidence: 0.94,
            title_en: "High VRAM Pressure During Play".into(),
            title_ar: "ضغط مرتفع على ذاكرة الفيديو (VRAM) أثناء اللعب".into(),
            detail_en: format!(
                "Observed peak VRAM ({peak_str}) approached the GPU budget (pressure level {}). Trimming VRAM headroom will prevent texture softening and stutters.",
                metrics.max_vram_pressure
            ),
            detail_ar: format!(
                "وصلت ذروة استهلاك VRAM ({peak_str}) قرب الحد الآمن (مستوى الضغط {}). تقليل استهلاك الذاكرة سيمنع التقطيع ونعومة القوام.",
                metrics.max_vram_pressure
            ),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "vram.peak_mb".into(),
                value: peak_str,
                limit: bud_str,
            }],
            related_settings: vec!["texture_detail".into(), "upscaler_mode".into(), "ray_reconstruction".into(), "console".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 2) GPU Hang / DXGI Device Removed
    if let Some(code) = &obs.gpu_hang_code {
        out.push(Finding {
            id: "gpu_hang".into(),
            severity: Severity::Error,
            confidence: 0.96,
            title_en: format!("GPU Driver Reset ({code})"),
            title_ar: format!("توقف/إعادة تشغيل تعريف كرت الشاشة ({code})"),
            detail_en: "Direct3D 12 encountered a device removal or hang. Disabling experimental toggles and leaving extra VRAM headroom improves stability.".into(),
            detail_ar: "واجه Direct3D 12 توقفاً في كرت الشاشة. تعطيل الميزات التجريبية وترك مساحة VRAM إضافية يعزز الاستقرار.".into(),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "dxgi.hresult".into(),
                value: code.clone(),
                limit: None,
            }],
            related_settings: vec!["neural_rendering".into(), "frame_warp".into(), "ray_reconstruction".into(), "texture_detail".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 3) Pagefile OOM & 32-bit low memory
    if obs.pagefile_oom {
        out.push(Finding {
            id: "pagefile_oom".into(),
            severity: Severity::Error,
            confidence: 0.98,
            title_en: "Windows Virtual Memory (Pagefile) Limit Reached".into(),
            title_ar: "تم الوصول لحد الذاكرة الافتراضية في ويندوز (Pagefile)".into(),
            detail_en: "Open System → Health to review and apply the recommended Windows Pagefile fix.".into(),
            detail_ar: "افتح تبويب System لمراجعة وتطبيق حجم Pagefile الموصى به في ويندوز.".into(),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "windows.error".into(),
                value: "1455".into(),
                limit: None,
            }],
            related_settings: vec!["console".into(), "texture_detail".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }
    if obs.low_mem_32bit {
        out.push(Finding {
            id: "low_memory_32bit".into(),
            severity: Severity::Error,
            confidence: 0.95,
            title_en: "32-Bit Low Memory Space Exhausted".into(),
            title_ar: "ضيق مساحة الذاكرة المنخفضة (أقل من 4 GB)".into(),
            detail_en: "Close third-party overlays or temporarily test with mods disabled in the Mods tab.".into(),
            detail_ar: "أغلق برامج الـ Overlay الخارجية أو اختبر التشغيل بإيقاف المودات مؤقتاً من تبويب Mods.".into(),
            evidence: vec![],
            related_settings: vec![],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 4) Stutter / Low 1% FPS
    if let (Some(avg), Some(p1)) = (metrics.avg_fps, metrics.p1_low_fps)
        && ((avg >= 35.0 && p1 < avg * 0.58) || metrics.stutter_spikes >= 6)
    {
        out.push(Finding {
            id: "stutter_high_p1".into(),
            severity: Severity::Warn,
            confidence: 0.90,
            title_en: format!("Frame-Time Stutter Detected (1% Low {p1} vs Avg {avg} FPS)"),
            title_ar: format!("تم رصد تقطيع إطارات (1% Low {p1} مقابل متوسط {avg} FPS)"),
            detail_en: "Frame intervals spiked noticeably. Enabling Frame Pacing with a steady FPS cap and lowering crowd/traffic load smooths 1% Low frame times.".into(),
            detail_ar: "حدثت قفزات ملحوظة في زمن الإطار. تفعيل Frame Pacing مع سقف إطارات ثابت وتخفيف الزحام والمرور يحسّن 1% Low.".into(),
            evidence: vec![
                EvidenceItem {
                    timestamp: ts,
                    metric: "fps.avg".into(),
                    value: format!("{avg}"),
                    limit: None,
                },
                EvidenceItem {
                    timestamp: ts,
                    metric: "fps.p1_low".into(),
                    value: format!("{p1}"),
                    limit: None,
                },
            ],
            related_settings: vec!["frame_pacing".into(), "frame_rate".into(), "crowd_density".into(), "traffic_density".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 5) GPU-bound vs CPU-bound FPS below target
    if let Some(avg) = metrics.avg_fps {
        let target = if profile.gpu_tier == 1 { 38.0 } else { 55.0 };
        if avg < target {
            if profile.logical_cores <= 8 && profile.gpu_tier >= 3 {
                out.push(Finding {
                    id: "cpu_bound".into(),
                    severity: Severity::Warn,
                    confidence: 0.85,
                    title_en: format!("Likely CPU Bottleneck (Avg {avg} FPS)"),
                    title_ar: format!("اختناق محتمل في المعالج (متوسط {avg} FPS)"),
                    detail_en: "Lowering crowd density, traffic density, and draw distance relieves CPU simulation threads.".into(),
                    detail_ar: "تخفيف كثافة المشاة والمرور ومسافة الرسم يخفف الضغط على أنوية المعالج.".into(),
                    evidence: vec![EvidenceItem {
                        timestamp: ts,
                        metric: "fps.avg".into(),
                        value: format!("{avg}"),
                        limit: Some(format!("{target}")),
                    }],
                    related_settings: vec!["crowd_density".into(), "traffic_density".into(), "draw_scale".into()],
                    mod_name: None,
                    session_id: Some(session_id.into()),
                });
            } else {
                out.push(Finding {
                    id: "gpu_bound".into(),
                    severity: Severity::Warn,
                    confidence: 0.88,
                    title_en: format!("GPU-Limited Frame Rate (Avg {avg} FPS)"),
                    title_ar: format!("الأداء محدود بكرت الشاشة (متوسط {avg} FPS)"),
                    detail_en: "Stepping down the upscaler mode or trimming draw distance will lift FPS noticeably.".into(),
                    detail_ar: "تخفيف وضع الترقية الذكية أو مسافة الرسم سيرفع الإطارات بشكل واضح.".into(),
                    evidence: vec![EvidenceItem {
                        timestamp: ts,
                        metric: "fps.avg".into(),
                        value: format!("{avg}"),
                        limit: Some(format!("{target}")),
                    }],
                    related_settings: vec!["upscaler_mode".into(), "draw_scale".into(), "frame_generation".into()],
                    mod_name: None,
                    session_id: Some(session_id.into()),
                });
            }
        }
    }

    // 6) Thermal / TDP Throttling drift (first third vs last third FPS drop >= 18% over >= 3 min)
    if metrics.duration_secs >= 180 && obs.fps_samples.len() >= 18 {
        let third = obs.fps_samples.len() / 3;
        let first_avg = obs.fps_samples[..third].iter().sum::<f32>() / third as f32;
        let last_avg = obs.fps_samples[obs.fps_samples.len() - third..].iter().sum::<f32>() / third as f32;
        if first_avg >= 25.0 && last_avg < first_avg * 0.82 {
            out.push(Finding {
                id: "thermal_throttle".into(),
                severity: Severity::Warn,
                confidence: 0.86,
                title_en: format!("FPS Dropped Over Time ({:.0} → {:.0} FPS)", first_avg, last_avg),
                title_ar: format!("هبوط تدريجي بالإطارات ({:.0} ← {:.0} FPS)", first_avg, last_avg),
                detail_en: "Sustained FPS drop suggests thermal or power (TDP) throttling. Capping FPS and using Handheld/Balanced settings keeps performance steady.".into(),
                detail_ar: "الهبوط التدريجي يشير لاحتمال خنق حراري أو حد طاقة (TDP). تثبيت سقف FPS واستخدام وضع المحمول يحافظ على الثبات.".into(),
                evidence: vec![EvidenceItem {
                    timestamp: ts,
                    metric: "fps.drift".into(),
                    value: format!("{first_avg:.1} -> {last_avg:.1}"),
                    limit: Some("-18%".into()),
                }],
                related_settings: vec!["frame_rate".into(), "upscaler_mode".into(), "draw_scale".into()],
                mod_name: None,
                session_id: Some(session_id.into()),
            });
        }
    }

    // 7) Heavy Mod / Plugin Frame Spike (from ViceHook.log)
    for (mod_name, peak_ms) in &obs.heavy_mods {
        out.push(Finding {
            id: "heavy_mod".into(),
            severity: Severity::Warn,
            confidence: 0.95,
            title_en: format!("Heavy Mod Spike: {mod_name} ({peak_ms:.1} ms/frame)"),
            title_ar: format!("تأخير إطارات بسبب المود {mod_name} ({peak_ms:.1} ms)"),
            detail_en: format!(
                "ViceHook logged '{mod_name}' taking {peak_ms:.1} ms in a single frame (over 5 ms budget). Check its options or toggle it in the Mods tab if stuttering occurs."
            ),
            detail_ar: format!(
                "سجّل ViceHook أن المود '{mod_name}' استغرق {peak_ms:.1} مللي ثانية في إطار واحد (أكثر من 5 ms). راجع خياراته أو جرّب إيقافه من تبويب المودات عند وجود تقطيع."
            ),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: format!("mod.{mod_name}.frame_ms"),
                value: format!("{peak_ms:.1} ms"),
                limit: Some("5.0 ms".into()),
            }],
            related_settings: vec![],
            mod_name: Some(mod_name.clone()),
            session_id: Some(session_id.into()),
        });
    }

    // 8) Heavy runtime pipeline compiles
    if obs.pipeline_compiles >= 25 {
        out.push(Finding {
            id: "shader_prep_incomplete".into(),
            severity: Severity::Info,
            confidence: 0.88,
            title_en: format!("{} Pipelines Compiled During Play", obs.pipeline_compiles),
            title_ar: format!("تم تجميع {} مسار شيدرز أثناء اللعب", obs.pipeline_compiles),
            detail_en: "Running Prepare Shaders once from the Play tab reduces hitching in new areas without affecting your cache format.".into(),
            detail_ar: "تشغيل تجهيز الشيدرز مرة من تبويب Play يقلل التقطيع في المناطق الجديدة دون المساس بتوافق الكاش.".into(),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "shaders.runtime_compiles".into(),
                value: obs.pipeline_compiles.to_string(),
                limit: None,
            }],
            related_settings: vec!["lazyPipelines".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 9) Turing/Ampere heavy DLSS preset advisory
    if matches!(profile.arch.as_str(), "turing" | "ampere")
        && matches!(config.launch.dlss_preset.as_str(), "M" | "L")
    {
        out.push(Finding {
            id: "dlss_heavy_preset".into(),
            severity: Severity::Warn,
            confidence: 0.96,
            title_en: format!("Demanding DLSS Preset {} on {}", config.launch.dlss_preset, profile.arch),
            title_ar: format!("إعداد DLSS Preset {} ثقيل على معمارية {}", config.launch.dlss_preset, profile.arch),
            detail_en: "DLSS Preset K runs significantly faster on RTX 20/30 cards with minimal quality difference.".into(),
            detail_ar: "إعداد DLSS Preset K يعمل بسرعة أعلى بكثير على كروت RTX 20/30 مع الحفاظ على جودة ممتازة.".into(),
            evidence: vec![],
            related_settings: vec!["dlssPreset".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::architecture;

    #[test]
    fn golden_log_detectors_catch_stutter_vram_dxgi_and_heavy_mod() {
        let mut obs = LiveObserver::new(true, "live_and_post".into());
        // Simulate normal 55 FPS frames + sharp stutter drops to 18 FPS + real ViceHook mod spike + DXGI hang
        for _ in 0..20 {
            obs.observe_line("times between presents over 60 frames: total interval 1090000 us");
        }
        obs.observe_line("18.2 fps, 55.0 ms/frame");
        obs.observe_line("16.5 fps, 60.6 ms/frame");
        obs.observe_line("larp: host GPU failure: 0x887A0006 DXGI_ERROR_DEVICE_HUNG");
        obs.observe_line("[17:41:26.010] plugin Kerosene.asi takes 34.5 ms a frame (over 5 ms): the game may stutter");
        obs.observe_line("warn: memory pressure high");
        obs.observe_line("warn: memory pressure high");

        let hw = Hardware {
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
        };
        let cfg = Config::default();
        let vals = Values::new();
        let tmp = tempfile::tempdir().unwrap();
        let rec = obs.finalize(
            &hw,
            &cfg,
            &vals,
            tmp.path(),
            true,
            Some("DXGI_ERROR_DEVICE_HUNG".into()),
            RuntimeCaps::assumed_for_vendor(hw.vendor_id),
        );

        let ids: Vec<&str> = rec.findings.iter().map(|f| f.id.as_str()).collect();
        assert!(ids.contains(&"stutter_high_p1"), "missing stutter_high_p1: {ids:?}");
        assert!(ids.contains(&"gpu_hang"), "missing gpu_hang: {ids:?}");
        assert!(ids.contains(&"heavy_mod"), "missing heavy_mod: {ids:?}");
        assert!(ids.contains(&"vram_pressure"), "missing vram_pressure: {ids:?}");
        assert!(rec.recommended_plan.is_some());
    }

    #[test]
    fn live_monitoring_toggle_off_records_zero_live_samples() {
        let mut obs = LiveObserver::new(false, "post_only".into());
        obs.observe_line("58.0 fps, 17.2 ms/frame");
        obs.observe_line("larp: host GPU failure: 0x887A0006");
        assert!(obs.fps_samples.is_empty());
        assert!(obs.gpu_hang_code.is_none());
    }
}
