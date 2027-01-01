//! M4 (Upgraded v1.3.1): Lightweight Always-On Gameplay Observer & Surgical Detectors.
//!
//! Runs with ZERO LLM involvement (< 0.1% CPU) by inspecting lines already streamed
//! by `process/runner.rs`, plus post-session `vram_observed` and full `mods/ViceHook.log`.
//! Strictly gated by `config.assistant.live_monitoring` (user's ON/OFF switch).
//!
//! v1.3.1 Upgrades:
//! - Eliminates double-counting of paired `times between presents` + `X fps, Y ms/frame` lines.
//! - Filters menu/loading windows (`draws/frame < 500`) out of gameplay FPS & thermal drift.
//! - Parses `hitch:`, `pipeline: stall on draw/dispatch`, `PC memory:`, and `card memory summary`.
//! - Respects user's active `frame_rate` cap so capped runs never false-positive as `gpu_bound`.
//! - Scans the complete `ViceHook.log` (up to 2 MB) and distinguishes one-time startup mod
//!   initialization spikes (< 90s, count == 1) from recurring mid-gameplay mod stutter.

use std::{
    collections::BTreeMap,
    fs,
    io::Read,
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
    apply::{AuditEntry, FavoriteProfile},
    contracts::{EvidenceItem, Finding, Goal, RuntimeCaps, SessionMetrics, Severity},
    engine::{EngineInput, generate_plan},
    profile::{DeviceProfile, classify_device, detect_system_ram_bytes},
    session_store::SessionRecord,
};

const MAX_STORED_WINDOWS: usize = 4096;
const MIN_GAMEPLAY_DRAWS: u32 = 500;
const VICEHOOK_MAX_READ_BYTES: u64 = 2 * 1024 * 1024;
const MOD_STARTUP_WINDOW_SECS: u64 = 90;

#[derive(Clone, Debug)]
struct FrameWindow {
    elapsed_secs: u64,
    fps: f32,
    avg_ms: f32,
    median_ms: Option<f32>,
    p99_ms: Option<f32>,
    longest_ms: Option<f32>,
    draws: Option<u32>,
    prep_ms: Option<f32>,
}

#[derive(Clone, Debug, Default)]
struct ModSpikeStats {
    count: u32,
    max_ms: f32,
    any_gameplay: bool,
}

/// In-memory accumulator active only during a single `Kind::Play` run.
#[derive(Debug)]
pub struct LiveObserver {
    pub enabled: bool,
    pub analysis_mode: String,
    pub started_at: u64,
    has_interval_total: bool,
    pending_window: Option<FrameWindow>,
    gameplay_windows: Vec<FrameWindow>,
    fallback_windows: Vec<FrameWindow>,
    running_median_ms: f32,
    stutter_spikes: u32,
    hitch_count: u32,
    cpu_hitches: u32,
    gpu_hitches: u32,
    sum_prep_ms: f64,
    prep_samples: u32,
    sum_present_ms: f64,
    present_samples: u32,
    sum_draws: u64,
    draws_samples: u32,
    peak_draws: u32,
    vram_oom_hits: u32,
    vram_pressure_hits: u32,
    vram_eviction_hits: u32,
    max_vram_moved_out_mb: u32,
    live_peak_vram_mb: Option<u32>,
    live_vram_budget_mb: Option<u32>,
    live_max_vram_pressure: u32,
    ram_pressure_hits: u32,
    min_free_ram_mb: Option<u32>,
    gpu_hang_code: Option<String>,
    pagefile_oom: bool,
    low_mem_32bit: bool,
    pipeline_stalls: u32,
    max_pipeline_stall_ms: u32,
    startup_workers_throttled: bool,
    startup_tier1_paused: bool,
    avail_ram_at_start_mb: Option<u32>,
    heavy_mods: BTreeMap<String, ModSpikeStats>,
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
            has_interval_total: false,
            pending_window: None,
            gameplay_windows: Vec::new(),
            fallback_windows: Vec::new(),
            running_median_ms: 33.3,
            stutter_spikes: 0,
            hitch_count: 0,
            cpu_hitches: 0,
            gpu_hitches: 0,
            sum_prep_ms: 0.0,
            prep_samples: 0,
            sum_present_ms: 0.0,
            present_samples: 0,
            sum_draws: 0,
            draws_samples: 0,
            peak_draws: 0,
            vram_oom_hits: 0,
            vram_pressure_hits: 0,
            vram_eviction_hits: 0,
            max_vram_moved_out_mb: 0,
            live_peak_vram_mb: None,
            live_vram_budget_mb: None,
            live_max_vram_pressure: 0,
            ram_pressure_hits: 0,
            min_free_ram_mb: None,
            gpu_hang_code: None,
            pagefile_oom: false,
            low_mem_32bit: false,
            pipeline_stalls: 0,
            max_pipeline_stall_ms: 0,
            startup_workers_throttled: false,
            startup_tier1_paused: false,
            avail_ram_at_start_mb: None,
            heavy_mods: BTreeMap::new(),
        }
    }

    fn elapsed_now(&self) -> u64 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(self.started_at, |d| d.as_secs());
        now.saturating_sub(self.started_at)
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

        // 1a. Present interval distribution (`times between presents over N frames: ... total interval U us`)
        if let Some(win) = parse_interval_window(text, self.elapsed_now()) {
            if let Some(prev) = self.pending_window.take() {
                self.commit_window(prev);
            }
            self.has_interval_total = true;
            self.pending_window = Some(win);
            return;
        }

        // 1b. Paired FPS / draws line (`19.7 fps, 50.9 ms/frame (5.2 ms preparing: ...), 2609 draws/frame`)
        if let Some((fps, ms, prep_ms, draws)) = parse_fps_draws_line(text) {
            if let Some(mut pending) = self.pending_window.take() {
                pending.draws = draws;
                pending.prep_ms = prep_ms;
                self.commit_window(pending);
            } else if !self.has_interval_total {
                self.commit_window(FrameWindow {
                    elapsed_secs: self.elapsed_now(),
                    fps,
                    avg_ms: ms,
                    median_ms: Some(ms),
                    p99_ms: None,
                    longest_ms: None,
                    draws,
                    prep_ms,
                });
            }
            return;
        }

        // 2. Runtime `hitch: frame interval exceeded threshold` (exact GPU vs CPU vs PSO attribution)
        if text.contains("hitch: frame interval exceeded threshold") {
            self.observe_hitch_line(text);
            return;
        }

        // 3. Runtime `pipeline: stall on draw/dispatch` & v1.5.0 startup RAM throttling signals
        if text.contains("pipeline: stall on draw/dispatch") {
            let ms = parse_u32_field(text, "ms=").unwrap_or(0);
            self.pipeline_stalls = self.pipeline_stalls.saturating_add(1);
            if ms > self.max_pipeline_stall_ms {
                self.max_pipeline_stall_ms = ms;
            }
            return;
        }
        if text.contains("host pipeline workers: started")
            && self.avail_ram_at_start_mb.is_none()
            && let Some(mb) = parse_u32_field(text, "avail_phys_mb=Some(")
        {
            self.avail_ram_at_start_mb = Some(mb);
            return;
        }
        if text.contains("low Windows memory headroom, throttling bulk compile")
            && text.contains("workers=1")
        {
            self.startup_workers_throttled = true;
            return;
        }
        if text.contains("graphics preload admission changed")
            && text.contains("tier=1")
            && text.contains("paused=true")
        {
            self.startup_tier1_paused = true;
            return;
        }

        // 4. Runtime `PC memory:` OS RAM pressure & shedding telemetry
        if text.contains("PC memory:") {
            self.observe_pc_memory_line(text);
            return;
        }

        // 5. Runtime `card memory summary` live VRAM usage & pressure level
        if text.contains("card memory summary") {
            self.observe_card_memory_line(text);
            return;
        }

        // 5b. v1.4.0 WDDM VRAM eviction telemetry (`card memory: MOVED OUT <N> MiB`)
        if let Some(moved_mb) = parse_vram_moved_out_mb(text) {
            self.vram_eviction_hits = self.vram_eviction_hits.saturating_add(1);
            if moved_mb > self.max_vram_moved_out_mb {
                self.max_vram_moved_out_mb = moved_mb;
            }
            return;
        }

        // 6. Explicit VRAM OOM / pressure & DXGI / Pagefile / 32-bit / legacy pipeline / ViceHook
        let lower = text.to_ascii_lowercase();
        if lower.contains("out of vram") || lower.contains("e_outofmemory") {
            self.vram_oom_hits = self.vram_oom_hits.saturating_add(1);
        } else if lower.contains("memory pressure")
            || lower.contains("vram pressure")
            || lower.contains("over budget")
        {
            self.vram_pressure_hits = self.vram_pressure_hits.saturating_add(1);
        }

        for code in ["0x887a0005", "0x887a0006", "0x887a0007"] {
            if lower.contains(code) {
                self.gpu_hang_code = Some(code.to_ascii_uppercase());
            }
        }

        if lower.contains("os error 1455") || lower.contains("commit limit reached") {
            self.pagefile_oom = true;
        }

        if lower.contains("xmemvirtualalloc: failed") && lower.contains("constrained=true") {
            self.low_mem_32bit = true;
        }

        if lower.contains("compiling pipeline") || lower.contains("compiled pipeline") {
            self.pipeline_stalls = self.pipeline_stalls.saturating_add(1);
        }

        if let Some((mod_name, ms)) = parse_vicehook_stutter_line(text) {
            let is_gameplay = self.elapsed_now() >= MOD_STARTUP_WINDOW_SECS;
            let entry = self.heavy_mods.entry(mod_name).or_default();
            entry.count = entry.count.saturating_add(1);
            if ms > entry.max_ms {
                entry.max_ms = ms;
            }
            if is_gameplay || entry.count >= 2 {
                entry.any_gameplay = true;
            }
        }
    }

    fn commit_window(&mut self, win: FrameWindow) {
        let is_menu_or_loading = win.draws.is_some_and(|d| d < MIN_GAMEPLAY_DRAWS);

        if self.fallback_windows.len() >= MAX_STORED_WINDOWS {
            decimate_in_place(&mut self.fallback_windows);
        }
        self.fallback_windows.push(win.clone());

        if is_menu_or_loading {
            return;
        }

        let base_ms = win.median_ms.unwrap_or(win.avg_ms).clamp(4.0, 250.0);
        // Smooth EMA of typical gameplay frame time so stutter spikes are measured relatively
        self.running_median_ms = self.running_median_ms * 0.8 + base_ms * 0.2;

        if let Some(d) = win.draws {
            self.sum_draws = self.sum_draws.saturating_add(u64::from(d));
            self.draws_samples = self.draws_samples.saturating_add(1);
            if d > self.peak_draws {
                self.peak_draws = d;
            }
        }
        if let Some(p) = win.prep_ms {
            self.sum_prep_ms += f64::from(p);
            self.prep_samples = self.prep_samples.saturating_add(1);
        }

        // Count a true relative spike inside a reporting window only when longest frame spikes well
        // above the window's median (avoids counting steady 18 FPS as thousands of "stutters").
        if let (Some(med), Some(longest)) = (win.median_ms, win.longest_ms) {
            if longest >= (med * 1.85).max(75.0) && (longest - med) >= 35.0 {
                self.stutter_spikes = self.stutter_spikes.saturating_add(1);
            }
        } else if win.avg_ms >= (self.running_median_ms * 1.85).max(75.0)
            && (win.avg_ms - self.running_median_ms) >= 35.0
        {
            self.stutter_spikes = self.stutter_spikes.saturating_add(1);
        }

        if self.gameplay_windows.len() >= MAX_STORED_WINDOWS {
            decimate_in_place(&mut self.gameplay_windows);
        }
        self.gameplay_windows.push(win);
    }

    fn observe_hitch_line(&mut self, text: &str) {
        let dt_ms = parse_f32_field(text, "dt_ms=").unwrap_or(0.0);
        let present_ms = parse_f32_field(text, "present_ms=").unwrap_or(0.0);
        let prep_ms = parse_f32_field(text, "prep_ms=").unwrap_or(0.0);
        let gpu_wait_ms = parse_f32_field(text, "gpu_wait_ms=").unwrap_or(0.0);
        let thin_wait_ms = parse_f32_field(text, "thin_wait_ms=").unwrap_or(0.0);
        let pso_wait_ms = parse_f32_field(text, "pso_wait_ms=").unwrap_or(0.0);
        let draws = parse_u32_field(text, "draws=").unwrap_or(0);

        if pso_wait_ms >= 20.0 {
            self.pipeline_stalls = self.pipeline_stalls.saturating_add(1);
            let pso_u32 = pso_wait_ms.round() as u32;
            if pso_u32 > self.max_pipeline_stall_ms {
                self.max_pipeline_stall_ms = pso_u32;
            }
        }

        // Skip menu/transition frames unless caused by a real PSO stall
        if draws < MIN_GAMEPLAY_DRAWS && pso_wait_ms < 20.0 {
            return;
        }

        self.hitch_count = self.hitch_count.saturating_add(1);
        self.sum_prep_ms += f64::from(prep_ms);
        self.prep_samples = self.prep_samples.saturating_add(1);
        self.sum_present_ms += f64::from(present_ms);
        self.present_samples = self.present_samples.saturating_add(1);
        if draws >= MIN_GAMEPLAY_DRAWS {
            self.sum_draws = self.sum_draws.saturating_add(u64::from(draws));
            self.draws_samples = self.draws_samples.saturating_add(1);
            if draws > self.peak_draws {
                self.peak_draws = draws;
            }
        }

        // Attribute each hitch to CPU/Draw-Prep vs GPU/Present
        if prep_ms >= 14.0 || thin_wait_ms >= 8.0 || (draws >= 6500 && prep_ms >= 10.0) {
            self.cpu_hitches = self.cpu_hitches.saturating_add(1);
        }
        if (present_ms >= 35.0 || gpu_wait_ms >= 10.0) && pso_wait_ms < 20.0 {
            self.gpu_hitches = self.gpu_hitches.saturating_add(1);
        }

        // Relative stutter spike count: spike substantially above running gameplay median
        let spike_floor = (self.running_median_ms * 1.65).max(65.0);
        if dt_ms >= spike_floor && (dt_ms - self.running_median_ms) >= 30.0 {
            self.stutter_spikes = self.stutter_spikes.saturating_add(1);
        }
    }

    fn observe_pc_memory_line(&mut self, text: &str) {
        let free_mb = parse_u32_field(text, "ram_free_mb=");
        if let Some(free) = free_mb {
            self.min_free_ram_mb = Some(self.min_free_ram_mb.map_or(free, |cur| cur.min(free)));
        }
        let let_go_reads = parse_u32_field(text, "let_go_reads_mb=").unwrap_or(0);
        let let_go_heaps = parse_u32_field(text, "let_go_heaps_mb=").unwrap_or(0);
        let lower = text.to_ascii_lowercase();
        let critical_tag = lower.contains("pressure=\"critical\"")
            || lower.contains("pressure=\"still critical\"")
            || lower.contains("pressure=\"low\"")
            || lower.contains("pressure=\"still low\"");
        if critical_tag
            || free_mb.is_some_and(|f| f < 1024)
            || let_go_reads.saturating_add(let_go_heaps) >= 100
        {
            self.ram_pressure_hits = self.ram_pressure_hits.saturating_add(1);
        }
    }

    fn observe_card_memory_line(&mut self, text: &str) {
        if let Some(card_mb) = parse_u32_field(text, "card_mb=") {
            self.live_peak_vram_mb = Some(self.live_peak_vram_mb.map_or(card_mb, |p| p.max(card_mb)));
        }
        if let Some(budget_mb) = parse_u32_field(text, "budget_mb=")
            && budget_mb > 0
        {
            self.live_vram_budget_mb = Some(budget_mb);
        }
        if let Some(level) = parse_u32_field(text, "level=")
            && level > self.live_max_vram_pressure
        {
            self.live_max_vram_pressure = level;
        }
        if parse_u32_field(text, "refused=").unwrap_or(0) > 0 {
            self.vram_pressure_hits = self.vram_pressure_hits.saturating_add(1);
        }
    }

    /// Scans the complete `mods/ViceHook.log` (up to 2 MB, read-only) if present beside
    /// `blackwall.exe` or inside `mods_dir`, distinguishing one-time startup init spikes
    /// (< 90s from ViceHook launch, single hit) from recurring mid-gameplay mod stutter.
    pub fn scan_vicehook_logs(&mut self, runner_root: &Path, extra_mods_dir: &Path) {
        let mut candidates = vec![runner_root.join("mods").join("ViceHook.log")];
        if extra_mods_dir.is_absolute() {
            candidates.push(extra_mods_dir.join("ViceHook.log"));
        }
        for path in candidates {
            let Ok(meta) = fs::metadata(&path) else { continue };
            let recent = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .is_none_or(|t| t.as_secs() + 10 >= self.started_at);
            if !recent {
                continue;
            }
            let Ok(file) = fs::File::open(&path) else { continue };
            let mut buf = String::new();
            if file.take(VICEHOOK_MAX_READ_BYTES).read_to_string(&mut buf).is_err() {
                continue;
            }

            let mut log_start_secs: Option<u64> = None;
            let mut per_file_mods: BTreeMap<String, ModSpikeStats> = BTreeMap::new();
            for line in buf.lines() {
                let ts = parse_vicehook_clock_secs(line);
                if log_start_secs.is_none() && ts.is_some() {
                    log_start_secs = ts;
                }
                if let Some((mod_name, ms)) = parse_vicehook_stutter_line(line) {
                    let elapsed = match (log_start_secs, ts) {
                        (Some(start), Some(cur)) => {
                            if cur >= start {
                                cur - start
                            } else {
                                (cur + 86_400) - start // midnight wrap
                            }
                        }
                        _ => MOD_STARTUP_WINDOW_SECS, // unknown clock -> treat conservatively
                    };
                    let entry = per_file_mods.entry(mod_name).or_default();
                    entry.count = entry.count.saturating_add(1);
                    if ms > entry.max_ms {
                        entry.max_ms = ms;
                    }
                    if elapsed >= MOD_STARTUP_WINDOW_SECS || entry.count >= 2 {
                        entry.any_gameplay = true;
                    }
                }
            }

            for (mod_name, stats) in per_file_mods {
                let target = self.heavy_mods.entry(mod_name).or_default();
                target.count = target.count.max(stats.count);
                if stats.max_ms > target.max_ms {
                    target.max_ms = stats.max_ms;
                }
                target.any_gameplay |= stats.any_gameplay;
            }
        }
    }

    /// Finalizes the session, evaluates deterministic findings, and generates a
    /// strict-validated `PlanProposal` for the Post-Session Recommendation Window.
    #[allow(clippy::too_many_arguments)]
    pub fn finalize(
        mut self,
        hw: &Hardware,
        config: &Config,
        values: &Values,
        runner_root: &Path,
        crashed: bool,
        crash_summary: Option<String>,
        runtime_caps: RuntimeCaps,
        recent_audit: &[AuditEntry],
        recent_sessions: &[SessionRecord],
        favorite: Option<&FavoriteProfile>,
    ) -> SessionRecord {
        if let Some(pending) = self.pending_window.take() {
            self.commit_window(pending);
        }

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

        let observed_budget_mb = vram_obs
            .as_ref()
            .map(|o| i64::from(o.median_budget_mb))
            .or_else(|| self.live_vram_budget_mb.map(i64::from))
            .unwrap_or(0);

        let mut metrics = compute_metrics(&self, duration_secs, vram_obs.as_ref(), crashed, crash_summary);
        let session_id = format!("session-{ended_at}");

        let ram = detect_system_ram_bytes();
        let profile = classify_device(hw, ram, observed_budget_mb, runtime_caps);
        let findings = evaluate_findings(&self, &mut metrics, &profile, config, values, &session_id);

        // Generate a validated post-session proposal tailored to the device's goal + real findings.
        let goal = choose_goal_for_session(config, &profile);
        let plan = generate_plan(&EngineInput {
            hw,
            system_ram_bytes: ram,
            observed_budget_mb,
            observed_vram_peak_mb: metrics.vram_peak_mb,
            config,
            values,
            goal,
            findings: &findings,
            session_metrics: Some(&metrics),
            runtime_caps,
            recent_audit,
            recent_sessions,
            explicit_goal_request: false,
            current_session_ended_at: Some(ended_at),
            favorite,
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
            active_profile: Some(config.active_profile.clone()),
        }
    }
}

pub fn choose_goal_for_session(config: &Config, profile: &DeviceProfile) -> Goal {
    if config.assistant.goal_overridden {
        config.assistant.default_goal
    } else {
        profile.recommended_goal
    }
}

fn decimate_in_place<T>(vec: &mut Vec<T>) {
    let mut keep = true;
    vec.retain(|_| {
        let k = keep;
        keep = !keep;
        k
    });
}

fn parse_interval_window(text: &str, elapsed_secs: u64) -> Option<FrameWindow> {
    static RE_FULL: OnceLock<Regex> = OnceLock::new();
    let re_full = RE_FULL.get_or_init(|| {
        Regex::new(
            r"\btimes between presents over (\d+) frames: shortest \d+(?:\.\d+)? ms, median (\d+(?:\.\d+)?), 95th percentile \d+(?:\.\d+)?, 99th (\d+(?:\.\d+)?), longest (\d+(?:\.\d+)?);.*\btotal interval (\d+) us\b",
        )
        .unwrap()
    });
    if let Some(cap) = re_full.captures(text) {
        let frames: u64 = cap[1].parse().ok()?;
        let median_ms: f32 = cap[2].parse().ok()?;
        let p99_ms: f32 = cap[3].parse().ok()?;
        let longest_ms: f32 = cap[4].parse().ok()?;
        let us: u64 = cap[5].parse().ok()?;
        if frames > 0 && us > 0 {
            let fps = (frames as f64 * 1e6 / us as f64) as f32;
            let avg_ms = (us as f64 / (frames as f64 * 1000.0)) as f32;
            return Some(FrameWindow {
                elapsed_secs,
                fps,
                avg_ms,
                median_ms: Some(median_ms),
                p99_ms: Some(p99_ms),
                longest_ms: Some(longest_ms),
                draws: None,
                prep_ms: None,
            });
        }
    }

    static RE_SHORT: OnceLock<Regex> = OnceLock::new();
    let re_short = RE_SHORT.get_or_init(|| {
        Regex::new(r"\btimes between presents over (\d+) frames:.*\btotal interval (\d+) us\b").unwrap()
    });
    let cap = re_short.captures(text)?;
    let frames: u64 = cap[1].parse().ok()?;
    let us: u64 = cap[2].parse().ok()?;
    if frames == 0 || us == 0 {
        return None;
    }
    let fps = (frames as f64 * 1e6 / us as f64) as f32;
    let avg_ms = (us as f64 / (frames as f64 * 1000.0)) as f32;
    Some(FrameWindow {
        elapsed_secs,
        fps,
        avg_ms,
        median_ms: None,
        p99_ms: None,
        longest_ms: None,
        draws: None,
        prep_ms: None,
    })
}

fn parse_fps_draws_line(text: &str) -> Option<(f32, f32, Option<f32>, Option<u32>)> {
    static RE_FPS: OnceLock<Regex> = OnceLock::new();
    let re_fps = RE_FPS.get_or_init(|| {
        Regex::new(r"(?i)\b(\d+(?:\.\d+)?)\s*fps,?\s+(\d+(?:\.\d+)?)\s*ms/frame\b").unwrap()
    });
    let cap = re_fps.captures(text)?;
    let fps: f32 = cap[1].parse().ok()?;
    let ms: f32 = cap[2].parse().ok()?;
    if !fps.is_finite() || !ms.is_finite() || fps <= 0.1 || fps >= 1000.0 {
        return None;
    }

    static RE_PREP: OnceLock<Regex> = OnceLock::new();
    let re_prep = RE_PREP.get_or_init(|| Regex::new(r"\((\d+(?:\.\d+)?)\s*ms\s+preparing").unwrap());
    let prep_ms = re_prep.captures(text).and_then(|c| c[1].parse::<f32>().ok());

    static RE_DRAWS: OnceLock<Regex> = OnceLock::new();
    let re_draws = RE_DRAWS.get_or_init(|| Regex::new(r"\b(\d+)\s+draws/frame\b").unwrap());
    let draws = re_draws.captures(text).and_then(|c| c[1].parse::<u32>().ok());

    Some((fps, ms, prep_ms, draws))
}

fn parse_f32_field(text: &str, prefix: &str) -> Option<f32> {
    let idx = text.find(prefix)?;
    let rest = &text[idx + prefix.len()..];
    let token: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    token.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn parse_u32_field(text: &str, prefix: &str) -> Option<u32> {
    let idx = text.find(prefix)?;
    let rest = &text[idx + prefix.len()..];
    let token: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    token.parse::<u32>().ok()
}

fn parse_vicehook_clock_secs(line: &str) -> Option<u64> {
    static RE_CLK: OnceLock<Regex> = OnceLock::new();
    let re = RE_CLK.get_or_init(|| Regex::new(r"^\[(\d{2}):(\d{2}):(\d{2})(?:\.\d+)?\]").unwrap());
    let cap = re.captures(line.trim_start())?;
    let h: u64 = cap[1].parse().ok()?;
    let m: u64 = cap[2].parse().ok()?;
    let s: u64 = cap[3].parse().ok()?;
    Some(h * 3600 + m * 60 + s)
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

fn active_frame_rate_cap(values: &Values) -> Option<f32> {
    let raw = values.get("frame_rate")?.trim();
    if raw.eq_ignore_ascii_case("default") || raw.eq_ignore_ascii_case("unlimited") {
        return None;
    }
    raw.parse::<f32>().ok().filter(|&v| v >= 20.0 && v <= 500.0)
}

fn compute_metrics(
    obs: &LiveObserver,
    duration_secs: u64,
    vram_obs: Option<&crate::budget::vram::VramObserved>,
    crashed: bool,
    crash_summary: Option<String>,
) -> SessionMetrics {
    let windows = if !obs.gameplay_windows.is_empty() {
        &obs.gameplay_windows
    } else {
        &obs.fallback_windows
    };

    let mut fps_sorted: Vec<f32> = windows.iter().map(|w| w.fps).collect();
    fps_sorted.sort_by(|a, b| a.total_cmp(b));
    let mut ms_sorted: Vec<f32> = windows.iter().map(|w| w.avg_ms).collect();
    ms_sorted.sort_by(|a, b| a.total_cmp(b));

    let avg_fps = (!windows.is_empty())
        .then(|| windows.iter().map(|w| w.fps).sum::<f32>() / windows.len() as f32)
        .map(round1);
    let p50_fps = percentile(&fps_sorted, 0.50).map(round1);
    let avg_frame_ms = (!windows.is_empty())
        .then(|| windows.iter().map(|w| w.avg_ms).sum::<f32>() / windows.len() as f32)
        .map(round1);

    // Prefer true per-frame 99th percentile from `times between presents` when available!
    let mut p99_ms_samples: Vec<f32> = windows.iter().filter_map(|w| w.p99_ms).collect();
    p99_ms_samples.sort_by(|a, b| a.total_cmp(b));
    let (p99_frame_ms, p1_low_fps) = if !p99_ms_samples.is_empty() {
        let p99 = percentile(&p99_ms_samples, 0.90).unwrap_or(0.0);
        let p1_raw = if p99 > 0.5 { 1000.0 / p99 } else { 0.0 };
        let p1 = p50_fps.map_or(p1_raw, |med| p1_raw.min(med));
        (Some(round1(p99)), Some(round1(p1)))
    } else {
        (
            percentile(&ms_sorted, 0.99).map(round1),
            percentile(&fps_sorted, 0.01).map(round1),
        )
    };

    let vram_peak_mb = match (vram_obs.map(|o| o.peak_used_mb), obs.live_peak_vram_mb) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    let vram_budget_mb = vram_obs
        .map(|o| o.median_budget_mb)
        .or(obs.live_vram_budget_mb);
    let max_vram_pressure = vram_obs
        .map_or(0, |o| o.max_pressure_level)
        .max(obs.live_max_vram_pressure);

    let avg_draws = (obs.draws_samples > 0)
        .then(|| (obs.sum_draws / u64::from(obs.draws_samples)) as u32);
    let avg_prep_ms = (obs.prep_samples > 0)
        .then(|| round1((obs.sum_prep_ms / f64::from(obs.prep_samples)) as f32));
    let avg_present_ms = (obs.present_samples > 0)
        .then(|| round1((obs.sum_present_ms / f64::from(obs.present_samples)) as f32));

    SessionMetrics {
        duration_secs,
        avg_fps,
        p50_fps,
        p1_low_fps,
        avg_frame_ms,
        p99_frame_ms,
        vram_peak_mb,
        vram_budget_mb,
        max_vram_pressure,
        stutter_spikes: obs.stutter_spikes,
        crashed,
        crash_summary,
        gameplay_windows: obs.gameplay_windows.len() as u32,
        avg_draws,
        avg_prep_ms,
        avg_present_ms,
        hitch_count: obs.hitch_count,
        pipeline_stalls: obs.pipeline_stalls,
        ram_pressure_hits: obs.ram_pressure_hits,
        min_free_ram_mb: obs.min_free_ram_mb,
        bottleneck: None,
        startup_workers_throttled: obs.startup_workers_throttled,
        startup_tier1_paused: obs.startup_tier1_paused,
        avail_ram_at_start_mb: obs.avail_ram_at_start_mb,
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
    metrics: &mut SessionMetrics,
    profile: &DeviceProfile,
    config: &Config,
    values: &Values,
    session_id: &str,
) -> Vec<Finding> {
    let mut out = Vec::new();
    let ts = obs.started_at;

    // 1) VRAM OOM or Pressure (accurate wording for exceeded vs approached!)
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
    } else {
        let vram_ratio = metrics
            .vram_peak_mb
            .zip(metrics.vram_budget_mb)
            .and_then(|(peak, bud)| (bud > 0).then_some(peak as f32 / bud as f32));
        if metrics.max_vram_pressure >= 2
            || obs.vram_pressure_hits >= 2
            || vram_ratio.is_some_and(|r| r >= 0.92)
        {
            let peak_mb = metrics.vram_peak_mb.unwrap_or(0);
            let bud_mb = metrics.vram_budget_mb.unwrap_or(0);
            let pct = vram_ratio.map_or(0, |r| (r * 100.0).round() as u32);
            let exceeded = bud_mb > 0 && peak_mb > bud_mb;
            let peak_str = metrics
                .vram_peak_mb
                .map_or_else(|| "high".into(), |v| format!("{v} MB"));
            let bud_str = metrics.vram_budget_mb.map(|v| format!("{v} MB"));

            let (title_en, title_ar, detail_en, detail_ar) = if exceeded {
                (
                    format!("VRAM Budget Exceeded ({peak_mb} / {bud_mb} MB · {pct}%)"),
                    format!("تجاوزت ذروة VRAM الحد الآمن ({peak_mb} / {bud_mb} MB · {pct}%)"),
                    format!(
                        "Observed peak VRAM ({peak_mb} MB) exceeded the GPU safe budget ({bud_mb} MB, {pct}%). Stepping down texture detail will restore safe headroom and reduce stutters."
                    ),
                    format!(
                        "تجاوزت ذروة استهلاك VRAM ({peak_mb} MB) ميزانية كرت الشاشة ({bud_mb} MB بنسبة {pct}%). خفض دقة القوام سيستعيد هامش الأمان ويقلل التقطيع."
                    ),
                )
            } else {
                (
                    format!("High VRAM Pressure During Play ({pct}%)"),
                    format!("ضغط مرتفع على ذاكرة الفيديو VRAM أثناء اللعب ({pct}%)"),
                    format!(
                        "Observed peak VRAM ({peak_str}) approached the GPU budget (pressure level {}). Trimming VRAM headroom prevents texture softening and stutters.",
                        metrics.max_vram_pressure
                    ),
                    format!(
                        "اقتربت ذروة استهلاك VRAM ({peak_str}) من الحد الآمن (مستوى الضغط {}). توفير مساحة VRAM يمنع نعومة القوام والتقطيع.",
                        metrics.max_vram_pressure
                    ),
                )
            };

            out.push(Finding {
                id: "vram_pressure".into(),
                severity: Severity::Warn,
                confidence: 0.95,
                title_en,
                title_ar,
                detail_en,
                detail_ar,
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
    }

    // 1b) v1.4.0 WDDM VRAM Eviction (`card memory: MOVED OUT <N> MiB`)
    if obs.vram_eviction_hits > 0 && obs.max_vram_moved_out_mb >= 64 {
        let mb = obs.max_vram_moved_out_mb;
        out.push(Finding {
            id: "vram_eviction_thrash".into(),
            severity: Severity::Warn,
            confidence: 0.96,
            title_en: format!("VRAM Spilled to System RAM ({mb} MiB Moved Out)"),
            title_ar: format!("تسرّب ذاكرة كرت الشاشة للرام ({mb} MiB منقولة)"),
            detail_en: format!(
                "Windows WDDM evicted up to {mb} MiB of GPU memory into system RAM ({} event(s)). Enabling v1.4.0's 8–12 GB VRAM Spill Guard & Compact Heaps or stepping texture detail down restores smooth frame times.",
                obs.vram_eviction_hits
            ),
            detail_ar: format!(
                "اضطر نظام ويندوز لنقل حتى {mb} MiB من ذاكرة كرت الشاشة إلى الرام ({} مرة). تفعيل حماية امتلاء VRAM في v1.4.0 أو تخفيف القوام يعيد السلاسة.",
                obs.vram_eviction_hits
            ),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "vram.moved_out_mb".into(),
                value: format!("{mb} MiB"),
                limit: Some("64 MiB".into()),
            }],
            related_settings: vec![
                "vramRefusalPark".into(),
                "texture_detail".into(),
                "upscaler_mode".into(),
                "ray_reconstruction".into(),
            ],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 2) Critical Windows System RAM Pressure (from `PC memory:` telemetry)
    if obs.ram_pressure_hits > 0 {
        let min_free = metrics.min_free_ram_mb.unwrap_or(0);
        out.push(Finding {
            id: "system_ram_pressure".into(),
            severity: Severity::Warn,
            confidence: 0.94,
            title_en: format!("Critical System RAM Pressure (Min Free: {min_free} MB)"),
            title_ar: format!("ضغط حرج على ذاكرة النظام RAM (أدنى متاح: {min_free} MB)"),
            detail_en: format!(
                "Black Wall logged critical Windows RAM pressure ({} events, dropping to {min_free} MB free) and shed cached buffers. Close background apps and keep texture/density settings light on shared-memory systems.",
                obs.ram_pressure_hits
            ),
            detail_ar: format!(
                "رصد Black Wall ضغطاً حرجاً على ذاكرة النظام ({} مرات، وصل المتاح إلى {min_free} MB) واضطر لتفريغ الكاش. أغلق تطبيقات الخلفية وخفّف القوام والزحام خاصة في أجهزة الذاكرة المشتركة.",
                obs.ram_pressure_hits
            ),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "ram.min_free_mb".into(),
                value: format!("{min_free} MB"),
                limit: Some("1024 MB".into()),
            }],
            related_settings: vec!["backgroundCleaner".into(), "texture_detail".into(), "draw_scale".into(), "crowd_density".into(), "traffic_density".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 2b) v1.5.0 Startup Pipeline RAM Throttling (`workers=1` or `tier=1 paused` with < 4.5 GB free RAM)
    if obs.startup_workers_throttled
        || (obs.startup_tier1_paused && obs.avail_ram_at_start_mb.is_some_and(|mb| mb < 4500))
    {
        let start_mb = obs.avail_ram_at_start_mb.unwrap_or(0);
        let (detail_en, detail_ar) = if config.launch.background_cleaner {
            (
                format!(
                    "Free RAM at launch ({start_mb} MB) dropped below 4,500 MB, forcing startup pipeline workers to throttle. Background App Cleaner is already enabled — close remaining heavy apps in the pre-launch dialog and add the Windows Defender cache exclusion in System → PC Setup for faster launches."
                ),
                format!(
                    "الرام الحر عند تشغيل اللعبة ({start_mb} MB) كان أقل من 4,500 MB مما أبطأ عمال الشيدرز. منظّف تطبيقات الخلفية مفعّل لديك بالفعل — أغلق التطبيقات الثقيلة المتبقية قبل اللعب وفعّل استثناء Windows Defender لمجلد الكاش من «النظام ← إعداد الجهاز» لتسريع الإقلاع."
                ),
            )
        } else {
            (
                format!(
                    "Free RAM at launch ({start_mb} MB) dropped below 4,500 MB, forcing startup pipeline workers to throttle and pausing Tier-1 graphics preload. Enable Background App Cleaner right in this Assistant window to free RAM before Play."
                ),
                format!(
                    "الرام الحر عند تشغيل اللعبة ({start_mb} MB) كان أقل من 4,500 MB، فاضطر المحرك لخفض عمال الشيدرز وإيقاف التحميل المسبق. فعّل «منظّف تطبيقات الخلفية» مباشرة من نافذة المساعد لتسريع الإقلاع وتقليل التقطيع."
                ),
            )
        };
        out.push(Finding {
            id: "startup_ram_throttle".into(),
            severity: Severity::Warn,
            confidence: 0.95,
            title_en: format!("Startup Pipeline Throttled by Low Free RAM ({start_mb} MB Free)"),
            title_ar: format!("تباطؤ تجهيز الشيدرز عند البدء بسبب نقص الرام الحر ({start_mb} MB متاح)"),
            detail_en,
            detail_ar,
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "ram.avail_at_start_mb".into(),
                value: format!("{start_mb} MB"),
                limit: Some("4500 MB".into()),
            }],
            related_settings: vec!["backgroundCleaner".into(), "backgroundCleanerMode".into(), "preloadNoDepthMode".into(), "prepareMode".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 2c) Frame Generation Low Real-FPS Warning (< 20 real FPS causes artifacts & input lag — Suspect v3.2.1 insight)
    let fg_active = values
        .get("frame_generation")
        .is_some_and(|v| !v.eq_ignore_ascii_case("off") && !v.eq_ignore_ascii_case("default"));
    if fg_active
        && let Some(p50) = metrics.p50_fps.or(metrics.avg_fps)
        && p50 < 20.0
    {
        out.push(Finding {
            id: "fg_low_base_fps".into(),
            severity: Severity::Warn,
            confidence: 0.94,
            title_en: format!("Frame Generation Active Below 20 Real FPS ({p50:.1} FPS)"),
            title_ar: format!("توليد الإطارات مفعّل تحت 20 إطاراً حقيقياً ({p50:.1} FPS)"),
            detail_en: format!(
                "Observed base frame rate ({p50:.1} FPS) is below 20 FPS while Frame Generation is enabled, which causes heavy ghosting, broken motion, and high input latency. Turn Frame Generation off or raise real FPS above 25+ first."
            ),
            detail_ar: format!(
                "معدل الإطارات الحقيقي ({p50:.1} FPS) أقل من 20 إطاراً مع تفعيل توليد الإطارات (Frame Generation)، مما يسبب تشوّهاً وظلالاً وزيادة التأخير. يُنصح بإيقاف Frame Generation أو رفع الإطارات الحقيقية أولاً."
            ),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "fps.base_for_fg".into(),
                value: format!("{p50:.1} FPS"),
                limit: Some("20.0 FPS".into()),
            }],
            related_settings: vec!["frame_generation".into(), "upscaler_mode".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 3) GPU Hang / DXGI Device Removed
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

    // 4) Pagefile OOM & 32-bit low memory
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

    // 5) Real Frame-Time Stutter / Low 1% FPS (relative to median, not steady low FPS!)
    if let (Some(avg), Some(p1)) = (metrics.avg_fps, metrics.p1_low_fps) {
        let p50 = metrics.p50_fps.unwrap_or(avg);
        let severe_drop = p50 >= 20.0 && p1 < p50 * 0.58;
        if severe_drop || metrics.stutter_spikes >= 6 {
            out.push(Finding {
                id: "stutter_high_p1".into(),
                severity: Severity::Warn,
                confidence: 0.90,
                title_en: format!("Frame-Time Stutter Detected (1% Low {p1} vs Median {p50} FPS)"),
                title_ar: format!("تم رصد تقطيع إطارات (1% Low {p1} مقابل وسيط {p50} FPS)"),
                detail_en: "Frame intervals spiked noticeably above typical frame time. Keeping Frame Pacing on with a steady FPS cap and lighter crowd/traffic/draw settings smooths 1% Low frame times.".into(),
                detail_ar: "حدثت قفزات ملحوظة في زمن الإطار أعلى من المعتاد. تفعيل Frame Pacing مع سقف إطارات ثابت وتخفيف الزحام والمرور ومسافة الرسم يحسّن 1% Low.".into(),
                evidence: vec![
                    EvidenceItem {
                        timestamp: ts,
                        metric: "fps.p50".into(),
                        value: format!("{p50}"),
                        limit: None,
                    },
                    EvidenceItem {
                        timestamp: ts,
                        metric: "fps.p1_low".into(),
                        value: format!("{p1}"),
                        limit: None,
                    },
                ],
                related_settings: vec!["frame_pacing".into(), "frame_rate".into(), "draw_scale".into(), "crowd_density".into(), "traffic_density".into()],
                mod_name: None,
                session_id: Some(session_id.into()),
            });
        }
    }

    // 6) Bottleneck Attribution (respects active `frame_rate` cap & real `hitch:` prep vs present data!)
    if let Some(avg) = metrics.avg_fps {
        let p50 = metrics.p50_fps.unwrap_or(avg);
        let tier_target: f32 = if profile.gpu_tier == 1 { 38.0 } else { 55.0 };
        let user_cap = active_frame_rate_cap(values);
        let effective_target = user_cap.map_or(tier_target, |cap| tier_target.min(cap * 0.92));

        if p50 >= effective_target && avg >= effective_target * 0.95 {
            if user_cap.is_some() {
                metrics.bottleneck = Some("capped".into());
            }
        } else {
            let high_cpu_prep = metrics.avg_prep_ms.is_some_and(|p| p >= 14.0)
                && metrics.avg_draws.is_some_and(|d| d >= 5500);
            let high_gpu_present = metrics.avg_present_ms.is_some_and(|p| p >= 35.0);
            let cpu_dominant = obs.cpu_hitches > obs.gpu_hitches.saturating_mul(2)
                || (profile.logical_cores <= 8 && profile.gpu_tier >= 3 && !high_gpu_present);

            if high_cpu_prep && high_gpu_present {
                metrics.bottleneck = Some("mixed".into());
                out.push(Finding {
                    id: "gpu_bound".into(),
                    severity: Severity::Warn,
                    confidence: 0.90,
                    title_en: format!("GPU-Limited Frame Rate (Median {p50} FPS)"),
                    title_ar: format!("الأداء محدود بكرت الشاشة (وسيط {p50} FPS)"),
                    detail_en: "GPU present time is saturated. Keeping upscaler mode light and trimming draw distance improves frame rate.".into(),
                    detail_ar: "زمن معالجة كرت الشاشة مشبع. إبقاء الترقية الذكية خفيفة وتخفيف مسافة الرسم يرفع الإطارات.".into(),
                    evidence: vec![EvidenceItem {
                        timestamp: ts,
                        metric: "fps.p50".into(),
                        value: format!("{p50}"),
                        limit: Some(format!("{effective_target:.0}")),
                    }],
                    related_settings: vec!["upscaler_mode".into(), "draw_scale".into(), "frame_generation".into()],
                    mod_name: None,
                    session_id: Some(session_id.into()),
                });
                out.push(Finding {
                    id: "cpu_bound".into(),
                    severity: Severity::Warn,
                    confidence: 0.89,
                    title_en: format!(
                        "High CPU Draw-Call Load ({} draws/frame · {:.1} ms prep)",
                        metrics.avg_draws.unwrap_or(0),
                        metrics.avg_prep_ms.unwrap_or(0.0)
                    ),
                    title_ar: format!(
                        "ضغط مرتفع على المعالج في أوامر الرسم ({} draw/frame · {:.1} ms تحضير)",
                        metrics.avg_draws.unwrap_or(0),
                        metrics.avg_prep_ms.unwrap_or(0.0)
                    ),
                    detail_en: "High draw-call counts and command preparation time are slowing frames. Lowering draw distance, crowd density, and traffic density directly cuts CPU draw calls.".into(),
                    detail_ar: "ارتفاع عدد أوامر الرسم وزمن التحضير يبطئ الإطارات. خفض مسافة الرسم وكثافة المشاة والمرور يقلل هذا الحمل مباشرة.".into(),
                    evidence: vec![EvidenceItem {
                        timestamp: ts,
                        metric: "cpu.prep_ms".into(),
                        value: format!("{:.1} ms", metrics.avg_prep_ms.unwrap_or(0.0)),
                        limit: Some("14.0 ms".into()),
                    }],
                    related_settings: vec!["draw_scale".into(), "crowd_density".into(), "traffic_density".into()],
                    mod_name: None,
                    session_id: Some(session_id.into()),
                });
            } else if cpu_dominant || (high_cpu_prep && !high_gpu_present) {
                metrics.bottleneck = Some("cpu".into());
                out.push(Finding {
                    id: "cpu_bound".into(),
                    severity: Severity::Warn,
                    confidence: 0.87,
                    title_en: format!("Likely CPU / Draw-Call Bottleneck (Median {p50} FPS)"),
                    title_ar: format!("اختناق في المعالج وأوامر الرسم (وسيط {p50} FPS)"),
                    detail_en: "Lowering draw distance, crowd density, and traffic density relieves CPU simulation and draw submission threads.".into(),
                    detail_ar: "تخفيف مسافة الرسم وكثافة المشاة والمرور يخفف الضغط على أنوية المعالج.".into(),
                    evidence: vec![EvidenceItem {
                        timestamp: ts,
                        metric: "fps.p50".into(),
                        value: format!("{p50}"),
                        limit: Some(format!("{effective_target:.0}")),
                    }],
                    related_settings: vec!["draw_scale".into(), "crowd_density".into(), "traffic_density".into()],
                    mod_name: None,
                    session_id: Some(session_id.into()),
                });
            } else {
                metrics.bottleneck = Some("gpu".into());
                out.push(Finding {
                    id: "gpu_bound".into(),
                    severity: Severity::Warn,
                    confidence: 0.88,
                    title_en: format!("GPU-Limited Frame Rate (Median {p50} FPS)"),
                    title_ar: format!("الأداء محدود بكرت الشاشة (وسيط {p50} FPS)"),
                    detail_en: "Stepping down upscaler mode or trimming draw distance and world density lifts FPS noticeably.".into(),
                    detail_ar: "تخفيف وضع الترقية الذكية أو مسافة الرسم وكثافة العالم سيرفع الإطارات بشكل واضح.".into(),
                    evidence: vec![EvidenceItem {
                        timestamp: ts,
                        metric: "fps.p50".into(),
                        value: format!("{p50}"),
                        limit: Some(format!("{effective_target:.0}")),
                    }],
                    related_settings: vec!["upscaler_mode".into(), "draw_scale".into(), "frame_generation".into()],
                    mod_name: None,
                    session_id: Some(session_id.into()),
                });
            }
        }
    }

    // 7) Thermal / Heat-Soak Drift (v1.6.0 draw-normalized STAPM detector across ALL FPS tiers >= 12!)
    let post_warmup: Vec<&FrameWindow> = obs
        .gameplay_windows
        .iter()
        .filter(|w| w.elapsed_secs >= 60)
        .collect();
    if metrics.duration_secs >= 900 && post_warmup.len() >= 24 {
        let third = post_warmup.len() / 3;
        let early = &post_warmup[..third];
        let late = &post_warmup[post_warmup.len() - third..];
        let first_avg = early.iter().map(|w| w.fps).sum::<f32>() / third as f32;
        let last_avg = late.iter().map(|w| w.fps).sum::<f32>() / third as f32;
        let early_draws: Vec<u32> = early.iter().filter_map(|w| w.draws).collect();
        let late_draws: Vec<u32> = late.iter().filter_map(|w| w.draws).collect();
        let similar_or_lighter_scene = if !early_draws.is_empty() && !late_draws.is_empty() {
            let e_d = early_draws.iter().map(|&d| f64::from(d)).sum::<f64>() / early_draws.len() as f64;
            let l_d = late_draws.iter().map(|&d| f64::from(d)).sum::<f64>() / late_draws.len() as f64;
            l_d <= e_d * 1.15
        } else {
            true
        };
        let drop_pct = if first_avg > 0.1 {
            ((first_avg - last_avg) / first_avg) * 100.0
        } else {
            0.0
        };
        if first_avg >= 12.0 && drop_pct >= 12.0 && (first_avg - last_avg) >= 1.5 && similar_or_lighter_scene {
            out.push(Finding {
                id: "thermal_drift".into(),
                severity: Severity::Info,
                confidence: 0.90,
                title_en: format!("Gradual Thermal Heat-Soak Drift ({first_avg:.1} → {last_avg:.1} FPS · -{drop_pct:.0}%)"),
                title_ar: format!("تهدئة حرارية تدريجية أثناء اللعب الطويل ({first_avg:.1} ← {last_avg:.1} FPS · -{drop_pct:.0}%)"),
                detail_en: format!(
                    "Late-session FPS drifted down {drop_pct:.0}% ({first_avg:.1} → {last_avg:.1} FPS) at similar or lighter draw load — typical STAPM heat-soak after 15–30+ minutes on handhelds/laptops (not a settings defect). Raise your fan curve (Custom 20–25W), enable Slow Charging under load, or switch XeSS → FSR for cooler marathon runs."
                ),
                detail_ar: format!(
                    "تراجعت الإطارات تدريجياً بنسبة {drop_pct:.0}% في آخر الجلسة ({first_avg:.1} ← {last_avg:.1} FPS) عند نفس تعقيد المشهد أو أقل — تهدئة حرارية طبيعية (STAPM) بعد اللعب المتواصل وليست خللاً في الإعدادات. ارفع منحنى المروحة (20–25W)، فعّل الشحن البطيء أثناء اللعب، أو جرّب FSR في الجلسات الطويلة جداً."
                ),
                evidence: vec![EvidenceItem {
                    timestamp: ts,
                    metric: "fps.thermal_drift".into(),
                    value: format!("{first_avg:.1} -> {last_avg:.1} (-{drop_pct:.0}%)"),
                    limit: Some("-12%".into()),
                }],
                related_settings: vec!["frame_rate".into(), "upscaler".into()],
                mod_name: None,
                session_id: Some(session_id.into()),
            });
        }
    } else if metrics.duration_secs >= 600 && post_warmup.len() >= 30 {
        let third = post_warmup.len() / 3;
        let first_avg = post_warmup[..third].iter().map(|w| w.fps).sum::<f32>() / third as f32;
        let last_avg = post_warmup[post_warmup.len() - third..].iter().map(|w| w.fps).sum::<f32>() / third as f32;
        if first_avg >= 22.0 && last_avg < first_avg * 0.82 && (first_avg - last_avg) >= 3.5 {
            out.push(Finding {
                id: "thermal_throttle".into(),
                severity: Severity::Warn,
                confidence: 0.88,
                title_en: format!("Sustained FPS Drop Over Play ({:.0} → {:.0} FPS)", first_avg, last_avg),
                title_ar: format!("هبوط تدريجي مستمر بالإطارات ({:.0} ← {:.0} FPS)", first_avg, last_avg),
                detail_en: "Sustained gameplay FPS dropped over a long session, indicating thermal or TDP power throttling. Capping FPS and keeping Handheld settings light stabilizes thermals.".into(),
                detail_ar: "انخفضت الإطارات تدريجياً خلال اللعب الطويل مما يشير لخنق حراري أو حد طاقة (TDP). تثبيت سقف FPS وإبقاء إعدادات المحمول خفيفة يحافظ على الثبات.".into(),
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

    // 7b) v1.6.0 Night / Local Lighting Draw-Call Spike Detector (suggests Night Stutter Relief: lighting_quality -> low!)
    let lighting_is_low = values
        .get("lighting_quality")
        .is_some_and(|v| v.eq_ignore_ascii_case("low"));
    let heavy_draws = metrics.avg_draws.is_some_and(|d| d >= 4200) || obs.peak_draws >= 4800;
    let rough_pacing = metrics.p99_frame_ms.is_some_and(|p| p >= 105.0)
        || metrics.stutter_spikes >= 6
        || obs.gpu_hitches >= 10;
    if !lighting_is_low && heavy_draws && rough_pacing {
        let shown_draws = obs.peak_draws.max(metrics.avg_draws.unwrap_or(0));
        out.push(Finding {
            id: "night_draw_spike".into(),
            severity: Severity::Warn,
            confidence: 0.91,
            title_en: format!("Heavy Local Lighting / Night Draw Spike ({shown_draws} draws/frame)"),
            title_ar: format!("طفرة إضاءة ليلية مرتفعة ({shown_draws} draw/frame)"),
            detail_en: format!(
                "Local streetlamps and dynamic lights pushed scene draws to {shown_draws}/frame with elevated P99 frame spikes. Turning on Night Stutter Relief (lighting_quality → low) trims night draw load and boosts 1% Low smoothness while keeping texture detail and Black Wall Vision clarity intact."
            ),
            detail_ar: format!(
                "رفعت أعمدة الإنارة والإضاءة الموضعية الليلية أوامر الرسم إلى {shown_draws} draw/frame مع ارتفاع طفرات P99. تفعيل «تخفيف تقطيع الليل» (lighting_quality ← low) يخفف حمل الليل ويرفع 1% Low مع إبقاء دقة الخامات ونقاء Black Wall Vision كما هي."
            ),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "scene.peak_draws".into(),
                value: format!("{shown_draws} draws"),
                limit: Some("4800 draws".into()),
            }],
            related_settings: vec!["lighting_quality".into(), "draw_scale".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 8) Mod / Plugin Spikes (distinguishes one-time startup init from ongoing gameplay stutter!)
    for (mod_name, stats) in &obs.heavy_mods {
        if stats.count == 1 && !stats.any_gameplay {
            out.push(Finding {
                id: "heavy_mod_startup".into(),
                severity: Severity::Info,
                confidence: 0.94,
                title_en: format!("One-Time Startup Mod Pause: {mod_name} ({:.1} ms)", stats.max_ms),
                title_ar: format!("وقفة تحميل أولية لمرة واحدة للمود {mod_name} ({:.1} ms)", stats.max_ms),
                detail_en: format!(
                    "ViceHook logged '{mod_name}' taking {:.1} ms once during initial startup (first 90s) and never again during gameplay. Disabling non-essential startup update/workshop checks and menu animations in its settings reduces launch delay.",
                    stats.max_ms
                ),
                detail_ar: format!(
                    "سجّل ViceHook أن المود '{mod_name}' استغرق {:.1} مللي ثانية لمرة واحدة فقط أثناء التحميل الأولي (أول 90 ثانية) ولم يتكرر أثناء اللعب. تعطيل فحص التحديثات والأنيميشن غير الأساسية في إعدادات المود يخفف زمن الإقلاع دون فقدان ميزاته.",
                    stats.max_ms
                ),
                evidence: vec![EvidenceItem {
                    timestamp: ts,
                    metric: format!("mod.{mod_name}.startup_ms"),
                    value: format!("{:.1} ms", stats.max_ms),
                    limit: Some("startup-once".into()),
                }],
                related_settings: vec![],
                mod_name: Some(mod_name.clone()),
                session_id: Some(session_id.into()),
            });
        } else {
            out.push(Finding {
                id: "heavy_mod".into(),
                severity: Severity::Warn,
                confidence: 0.95,
                title_en: format!(
                    "Heavy Mod Spike During Play: {mod_name} ({:.1} ms · {}x)",
                    stats.max_ms, stats.count
                ),
                title_ar: format!(
                    "تأخير إطارات أثناء اللعب بسبب المود {mod_name} ({:.1} ms · {} مرات)",
                    stats.max_ms, stats.count
                ),
                detail_en: format!(
                    "ViceHook logged '{mod_name}' taking up to {:.1} ms/frame during gameplay ({} spikes over 5 ms). Review heavy per-frame mod options or test toggling it in the Mods tab.",
                    stats.max_ms, stats.count
                ),
                detail_ar: format!(
                    "سجّل ViceHook أن المود '{mod_name}' استغرق حتى {:.1} مللي ثانية في الإطار أثناء اللعب ({} مرات فوق 5 ms). راجع خياراته الثقيلة أو جرّب إيقافه مؤقتاً من تبويب المودات.",
                    stats.max_ms, stats.count
                ),
                evidence: vec![EvidenceItem {
                    timestamp: ts,
                    metric: format!("mod.{mod_name}.frame_ms"),
                    value: format!("{:.1} ms", stats.max_ms),
                    limit: Some("5.0 ms".into()),
                }],
                related_settings: vec![],
                mod_name: Some(mod_name.clone()),
                session_id: Some(session_id.into()),
            });
        }
    }

    // 9) Runtime Pipeline Stalls (`pipeline: stall on draw/dispatch` or legacy compiles)
    if obs.pipeline_stalls >= 5 || obs.max_pipeline_stall_ms >= 60 {
        out.push(Finding {
            id: "shader_prep_incomplete".into(),
            severity: Severity::Info,
            confidence: 0.90,
            title_en: format!(
                "{} Runtime Pipeline Stalls (Peak {} ms)",
                obs.pipeline_stalls, obs.max_pipeline_stall_ms
            ),
            title_ar: format!(
                "رُصد {} تعثّر تجميع شيدرز أثناء اللعب (الذروة {} ms)",
                obs.pipeline_stalls, obs.max_pipeline_stall_ms
            ),
            detail_en: "Running Prepare Shaders once from the Play tab reduces pipeline stall hitches in new areas without affecting your cache format.".into(),
            detail_ar: "تشغيل تجهيز الشيدرز (Prepare Shaders) مرة من تبويب Play يقلل تعثّر تجميع الشيدرز في المناطق الجديدة دون المساس بتوافق الكاش.".into(),
            evidence: vec![EvidenceItem {
                timestamp: ts,
                metric: "shaders.pipeline_stalls".into(),
                value: format!("{} (peak {} ms)", obs.pipeline_stalls, obs.max_pipeline_stall_ms),
                limit: None,
            }],
            related_settings: vec!["lazyPipelines".into()],
            mod_name: None,
            session_id: Some(session_id.into()),
        });
    }

    // 10) Turing/Ampere heavy DLSS preset advisory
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

    fn legion_go_hw() -> Hardware {
        Hardware {
            gpu: Some("AMD Radeon Graphics".into()),
            arch: architecture(Some("AMD Radeon Graphics")),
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
    fn golden_log_detectors_catch_stutter_vram_dxgi_ram_pso_and_heavy_mod() {
        let mut obs = LiveObserver::new(true, "live_and_post".into());
        // Simulate paired real Black Wall lines (no double-counting!) + real hitches + RAM Critical + PSO stall
        for _ in 0..10 {
            obs.observe_line("times between presents over 98 frames: shortest 49.7 ms, median 50.0, 95th percentile 63.8, 99th 71.7, longest 72.8; change from one to the next: median 3.2 ms, 95th percentile 16.4, largest 21.9; total interval 5152055 us");
            obs.observe_line("18.8 fps, 53.3 ms/frame (15.8 ms preparing: copies 0.2 ms 0.2 MB; 0.4 ms on the GPU; 0.1 ms copying back 0.0 MB), 7880 draws/frame; dropped per frame: 0");
        }
        assert_eq!(obs.gameplay_windows.len(), 10, "paired interval+fps lines MUST NOT double-count");
        assert_eq!(obs.stutter_spikes, 0, "steady 19 FPS must NOT inflate stutter_spikes");

        // Now inject real relative hitch spikes, PSO stall, Critical PC RAM, DXGI hang, VRAM pressure
        for _ in 0..6 {
            obs.observe_line("WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=118.5 present_ms=48.3 dlssfg_ms=0.0 prep_ms=34.5 pre_prep_ms=0.9 gpu_wait_ms=0.0 thin_wait_ms=0.1 reflex_ms=0.0 frame_wait_ms=0.0 heapfeed_ms=0.0 pso_wait_ms=0.0 residency_ms=0.0 draws=12667");
        }
        obs.observe_line("INFO larp_gpu::pipeline::make: pipeline: stall on draw/dispatch ms=83 kind=\"graphics_no_depth\"");
        obs.observe_line("INFO larp_gpu::ram: PC memory: free, held by the layer, pressure=\"still Critical\" ram_mb=9924 ram_free_mb=746 commit_limit_mb=33476 commit_free_mb=5697 let_go_reads_mb=137 let_go_heaps_mb=64");
        obs.observe_line("INFO larp_gpu::cardmem: card memory summary card_mb=9963 budget_mb=9774 level=0 refused=0");
        obs.observe_line("larp: host GPU failure: 0x887A0006 DXGI_ERROR_DEVICE_HUNG");

        let hw = legion_go_hw();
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
            &[],
            &[],
            None,
        );

        let ids: Vec<&str> = rec.findings.iter().map(|f| f.id.as_str()).collect();
        assert!(ids.contains(&"stutter_high_p1"), "missing stutter_high_p1: {ids:?}");
        assert!(ids.contains(&"gpu_hang"), "missing gpu_hang: {ids:?}");
        assert!(ids.contains(&"vram_pressure"), "missing vram_pressure: {ids:?}");
        assert!(ids.contains(&"system_ram_pressure"), "missing system_ram_pressure: {ids:?}");
        assert!(ids.contains(&"shader_prep_incomplete"), "missing shader_prep_incomplete: {ids:?}");
        assert!(ids.contains(&"cpu_bound"), "missing mixed cpu_bound for 12k draws / 34.5ms prep: {ids:?}");
        assert!(ids.contains(&"gpu_bound"), "missing gpu_bound: {ids:?}");
        assert_eq!(rec.metrics.min_free_ram_mb, Some(746));
        assert_eq!(rec.metrics.pipeline_stalls, 1);
        assert!(rec.recommended_plan.is_some());
        // Handheld default goal must be Handheld (not Balanced!) unless overridden
        assert_eq!(rec.recommended_plan.unwrap().goal, Goal::Handheld);
    }

    #[test]
    fn capped_30fps_session_and_menu_windows_do_not_trigger_false_positives() {
        let mut obs = LiveObserver::new(true, "live_and_post".into());
        // Menu windows (74 draws/frame at 30 FPS) MUST be filtered out of gameplay stats
        for _ in 0..8 {
            obs.observe_line("times between presents over 100 frames: shortest 33.2 ms, median 33.3, 95th percentile 33.5, 99th 34.0, longest 35.0; total interval 3333000 us");
            obs.observe_line("30.0 fps, 33.3 ms/frame (0.6 ms preparing: copies 0.0 ms), 74 draws/frame");
        }
        assert_eq!(obs.gameplay_windows.len(), 0, "menu windows (<500 draws) must be excluded");

        // Gameplay locked at user's 30 FPS cap (3000 draws/frame)
        for _ in 0..10 {
            obs.observe_line("times between presents over 100 frames: shortest 33.1 ms, median 33.3, 95th percentile 34.0, 99th 35.2, longest 36.1; total interval 3340000 us");
            obs.observe_line("29.9 fps, 33.4 ms/frame (5.0 ms preparing: copies 0.2 ms), 3100 draws/frame");
        }
        assert_eq!(obs.gameplay_windows.len(), 10);

        let hw = legion_go_hw();
        let cfg = Config::default();
        let vals = Values::from([("frame_rate".into(), "30".into())]);
        let tmp = tempfile::tempdir().unwrap();
        let rec = obs.finalize(
            &hw,
            &cfg,
            &vals,
            tmp.path(),
            false,
            None,
            RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            &[],
            &[],
            None,
        );

        let ids: Vec<&str> = rec.findings.iter().map(|f| f.id.as_str()).collect();
        assert!(!ids.contains(&"gpu_bound"), "30 FPS cap hit cleanly must NOT report gpu_bound: {ids:?}");
        assert!(!ids.contains(&"thermal_throttle"), "short run must NOT report thermal_throttle: {ids:?}");
        assert_eq!(rec.metrics.bottleneck.as_deref(), Some("capped"));
    }

    #[test]
    fn full_vicehook_log_over_1200_lines_catches_startup_spike_and_classifies_it() {
        let tmp = tempfile::tempdir().unwrap();
        let mods_dir = tmp.path().join("mods");
        fs::create_dir_all(&mods_dir).unwrap();

        let mut log = String::from("[17:28:42.444] ViceHook 0.29.2 loaded\n");
        for i in 0..177 {
            log.push_str(&format!("[17:28:45.000] pattern item_{i}\n"));
        }
        // Line 179 (+52s after start): one-time startup spike
        log.push_str("[17:29:34.102] plugin Kerosene.asi takes 46.1 ms a frame (over 5 ms): the game may stutter\n");
        // Followed by 1,100 normal lines (> 600 lines after line 179!)
        for i in 0..1100 {
            log.push_str(&format!("[18:20:00.000] [Kerosene] normal log entry {i}\n"));
        }
        fs::write(mods_dir.join("ViceHook.log"), log).unwrap();

        let obs = LiveObserver::new(true, "live_and_post".into());
        let hw = legion_go_hw();
        let cfg = Config::default();
        let vals = Values::new();
        let rec = obs.finalize(
            &hw,
            &cfg,
            &vals,
            tmp.path(),
            false,
            None,
            RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            &[],
            &[],
            None,
        );

        assert!(
            rec.findings.iter().any(|f| f.id == "heavy_mod_startup" && f.mod_name.as_deref() == Some("Kerosene.asi")),
            "must catch line-179 Kerosene spike in 1280-line ViceHook.log as heavy_mod_startup: {:?}",
            rec.findings
        );
        assert!(
            !rec.findings.iter().any(|f| f.id == "heavy_mod"),
            "single startup spike within 90s must NOT trigger mid-gameplay Warn"
        );
    }

    #[test]
    fn live_monitoring_toggle_off_records_zero_live_samples() {
        let mut obs = LiveObserver::new(false, "post_only".into());
        obs.observe_line("58.0 fps, 17.2 ms/frame");
        obs.observe_line("larp: host GPU failure: 0x887A0006");
        assert!(obs.gameplay_windows.is_empty());
        assert!(obs.fallback_windows.is_empty());
        assert!(obs.gpu_hang_code.is_none());
    }

    #[test]
    fn detects_wddm_vram_eviction_moved_out_logs() {
        let mut obs = LiveObserver::new(true, "live_and_post".into());
        obs.observe_line("WARN card memory: MOVED OUT 312 MiB (evicted to system RAM; local 7400 / 7100 MiB)");
        assert_eq!(obs.vram_eviction_hits, 1);
        assert_eq!(obs.max_vram_moved_out_mb, 312);

        let hw = legion_go_hw();
        let cfg = Config::default();
        let vals = Values::new();
        let tmp = tempfile::tempdir().unwrap();
        let rec = obs.finalize(
            &hw,
            &cfg,
            &vals,
            tmp.path(),
            false,
            None,
            RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            &[],
            &[],
            None,
        );
        assert!(
            rec.findings.iter().any(|f| f.id == "vram_eviction_thrash"),
            "expected vram_eviction_thrash finding, got {:?}",
            rec.findings
        );
    }

    #[test]
    fn startup_ram_throttle_adapts_wording_when_cleaner_already_enabled_and_warns_low_fg_fps() {
        let mut obs = LiveObserver::new(true, "live_and_post".into());
        obs.observe_line("host pipeline workers: started workers=4 while_held=4 logical=16 ram_gib=Some(9) avail_phys_mb=Some(4370)");
        obs.observe_line("pipelines: graphics preload admission changed tier=1 paused=true floor_mb=2048");
        for _ in 0..6 {
            obs.observe_line("times between presents over 90 frames: shortest 50.0 ms, median 58.0, 95th percentile 65.0, 99th 72.0, longest 80.0; total interval 5100000 us");
            obs.observe_line("17.2 fps, 58.1 ms/frame (6.0 ms preparing: copies 0.2 ms), 4500 draws/frame");
        }

        let hw = legion_go_hw();
        let mut cfg = Config::default();
        cfg.launch.background_cleaner = true;
        let vals = Values::from([("frame_generation".into(), "2x".into())]);
        let tmp = tempfile::tempdir().unwrap();
        let rec = obs.finalize(
            &hw,
            &cfg,
            &vals,
            tmp.path(),
            false,
            None,
            RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            &[],
            &[],
            None,
        );

        let throttle = rec
            .findings
            .iter()
            .find(|f| f.id == "startup_ram_throttle")
            .expect("expected startup_ram_throttle finding");
        assert!(
            throttle.detail_en.contains("already enabled"),
            "must recognize backgroundCleaner is already enabled: {}",
            throttle.detail_en
        );
        assert!(
            throttle.detail_ar.contains("مفعّل لديك بالفعل"),
            "Arabic wording must recognize cleaner is already enabled: {}",
            throttle.detail_ar
        );
        assert!(
            rec.findings.iter().any(|f| f.id == "fg_low_base_fps"),
            "expected fg_low_base_fps warning when FG=2x below 20 FPS: {:?}",
            rec.findings
        );
    }

    #[test]
    fn v16_observer_detects_thermal_drift_and_night_draw_spike_accurately() {
        let mut obs = LiveObserver::new(true, "live_and_post".into());
        // Simulate a 20-minute Legion Go session where FPS drifts 17.5 -> 14.5 at similar/lighter draws
        // plus heavy nighttime streetlamp draw spikes (5,400 draws, P99 = 115 ms).
        obs.started_at = obs.started_at.saturating_sub(1200);
        for i in 0..30 {
            let late = i >= 18;
            let fps = if late { 14.4 } else { 17.6 };
            let draws = if i < 6 { 5400 } else if late { 3600 } else { 4000 };
            obs.commit_window(FrameWindow {
                elapsed_secs: 100 + i * 35,
                fps,
                avg_ms: 1000.0 / fps,
                median_ms: Some(1000.0 / fps),
                p99_ms: Some(if i < 6 { 118.0 } else { 96.0 }),
                longest_ms: Some(130.0),
                draws: Some(draws),
                prep_ms: Some(8.8),
            });
        }
        let hw = legion_go_hw();
        let cfg = Config::default();
        let vals = Values::from([("lighting_quality".into(), "medium".into())]);
        let tmp = tempfile::tempdir().unwrap();
        let rec = obs.finalize(
            &hw,
            &cfg,
            &vals,
            tmp.path(),
            false,
            None,
            RuntimeCaps::assumed_for_vendor(hw.vendor_id),
            &[],
            &[],
            None,
        );
        let ids: Vec<&str> = rec.findings.iter().map(|f| f.id.as_str()).collect();
        assert!(ids.contains(&"thermal_drift"), "expected thermal_drift on 17.6 -> 14.4 drift: {ids:?}");
        assert!(ids.contains(&"night_draw_spike"), "expected night_draw_spike at 5400 draws + 118ms P99: {ids:?}");
    }
}

fn parse_vram_moved_out_mb(text: &str) -> Option<u32> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)card memory:\s*MOVED OUT\s+(\d+)\s*MiB").unwrap());
    re.captures(text).and_then(|c| c.get(1)).and_then(|m| m.as_str().parse().ok())
}
