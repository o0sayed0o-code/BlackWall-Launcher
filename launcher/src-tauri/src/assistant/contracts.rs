//! M0: Versioned contracts, allowlists, denylists, and core data models for the
//! Black Wall Offline AI Assistant.
//!
//! Strict separation of powers:
//! - Only the deterministic Expert Engine (`engine.rs`) and Strict Validator
//!   (`validator.rs`) may propose or approve setting changes.
//! - The optional local LLM (`llm/`) is strictly limited to intent parsing and
//!   human-language explanation grounded in verified facts.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const ASSISTANT_SCHEMA_VERSION: u32 = 1;

/// Hard maximum number of changes in a single assistant plan proposal.
pub const MAX_CHANGES_PER_PLAN: usize = 16;

/// Settings keys the assistant is NEVER allowed to propose or modify in
/// automated plans (paths, shader cache, hotkeys, controller remaps, local
/// entitlements, diagnostics).
pub const DENYLIST_KEYS: &[&str] = &[
    // Paths & storage
    "gameDir",
    "larpExe",
    "dataDir",
    "cacheDir",
    "bindings",
    "shaderReplace",
    "modsDir",
    "mfgUnlocker",
    // Shader cache & pipeline invariants (cacheDir & shaderReplace remain permanently protected!)
    "hidePipelineBanner",
    "LARP_SHADER_REPLACE",
    "LARP_CACHE_DIR",
    // Hotkeys & keybindings
    "menu_key",
    "panel_key",
    "first_person_key",
    // Entitlements, language & personal preferences
    "ultimateEdition",
    "viceCityPack",
    "gameLanguage",
    "disableNativeMods",
    "autoMinimize",
    "autoRuntimes",
    "discordRpc",
    "gpuCrashDiagnostics",
    "gpuCrashAuto",
    "gameDisplay",
    "gameDisplayName",
    "steadierSound",
    "weatherFix",
    "streamBudget",
    "cardBudget",
    "keptMipsMb",
    "mipBias",
    "dstorageCacheGb",
    "dsInput",
    "dsTriggers",
    "dsTriggerStrength",
    "dsLightbar",
    "controllerLed",
    "dsHaptics",
    // Experimental / risky toggles never auto-enabled
    "neural_rendering_scale",
    "neural_rendering_passes",
    "neural_rendering_style",
    "neural_rendering_strength",
    "neural_rendering_detail",
    "neural_rendering_local_tone",
    "neural_rendering_skin_detail",
    "neural_rendering_auto_mask",
    "neural_rendering_preset",
    "frame_warp_reach",
];

/// Portable `LaunchOptions` keys the Expert Engine and Validator may tune.
pub const TUNABLE_LAUNCH_KEYS: &[&str] = &[
    "console",
    "resolution",
    "dlssPreset",
    "rrPreset",
    "dlssInt8",
    "subrenderWorkers",
    "lazyPipelines",
    "allowTearing",
    "vsync",
    "asyncCompute",
    "deferLists",
    "preludeUploads",
    "rainFix",
    "useMfgUnlocker",
    "rrForceOn",
    "fgAhead",
    "vramRefusalPark",
    "xeMfg",
    "prepareRamGuard",
    "prepareMode",
    "preloadNoDepthMode",
    "backgroundPreWarm",
    "backgroundCleaner",
    "backgroundCleanerMode",
];

/// Safe `settings.ini` (`Page::Picture`) keys the Expert Engine and Validator may tune.
pub const TUNABLE_SETTINGS_KEYS: &[&str] = &[
    "display_mode",
    "frame_rate",
    "frame_pacing",
    "upscaler",
    "upscaler_mode",
    "upscaler_sharpening",
    "upscaler_sharpener",
    "ray_reconstruction",
    "raw_reflections",
    "neural_rendering",
    "frame_generation",
    "frame_generator",
    "reflex",
    "frame_warp",
    "texture_detail",
    "texture_sharpness",
    "anisotropic_filtering",
    "full_reflections",
    "draw_scale",
    "crowd_density",
    "traffic_density",
    "motion_blur",
    "depth_of_field",
    "perf_alerts",
    "lighting_quality",
];

/// Returns true if a key is strictly forbidden for automated modification.
pub fn is_denylisted(key: &str) -> bool {
    DENYLIST_KEYS.iter().any(|&k| k.eq_ignore_ascii_case(key))
        || key.starts_with("controller_")
        || key.starts_with("left_stick_")
        || key.starts_with("right_stick_")
        || key.starts_with("hdr_")
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum Goal {
    MaxSmoothness,
    #[default]
    Balanced,
    VisualQuality,
    Handheld,
}

impl Goal {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MaxSmoothness => "max-smoothness",
            Self::Balanced => "balanced",
            Self::VisualQuality => "visual-quality",
            Self::Handheld => "handheld",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::MaxSmoothness => "Max Smoothness (FPS)",
            Self::Balanced => "Balanced (Recommended)",
            Self::VisualQuality => "Visual Quality",
            Self::Handheld => "Handheld / Battery",
        }
    }

    pub fn label_ar(self) -> &'static str {
        match self {
            Self::MaxSmoothness => "أقصى سلاسة (FPS)",
            Self::Balanced => "متوازن (موصى به)",
            Self::VisualQuality => "أفضل صورة",
            Self::Handheld => "وضع الأجهزة المحمولة / البطارية",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SettingTarget {
    SettingsIni,
    LaunchOption,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum RiskLevel {
    Safe,
    Caution,
    Experimental,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VendorRequirement {
    Any,
    Nvidia,
    Amd,
    Intel,
}

/// Relative directional impact (-3..=+3) when moving this setting toward higher quality/enabled.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EffectVector {
    pub fps: i8,
    pub vram: i8,
    pub cpu: i8,
    pub quality: i8,
    pub latency: i8,
}

impl EffectVector {
    pub const fn new(fps: i8, vram: i8, cpu: i8, quality: i8, latency: i8) -> Self {
        Self {
            fps,
            vram,
            cpu,
            quality,
            latency,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_valid(&self) -> bool {
        [self.fps, self.vram, self.cpu, self.quality, self.latency]
            .into_iter()
            .all(|v| (-3..=3).contains(&v))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EffectCard {
    pub key: String,
    pub target: SettingTarget,
    pub page: String,
    pub label: String,
    pub choices: Vec<String>,
    pub default_value: String,
    pub requires_restart: bool,
    pub tunable_by_assistant: bool,
    pub risk: RiskLevel,
    pub requires_vendor: VendorRequirement,
    pub effects: EffectVector,
    pub summary_en: String,
    pub summary_ar: String,
    pub when_to_change_en: String,
    pub when_to_change_ar: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceItem {
    pub timestamp: u64,
    pub metric: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub severity: Severity,
    pub confidence: f32,
    pub title_en: String,
    pub title_ar: String,
    pub detail_en: String,
    pub detail_ar: String,
    pub evidence: Vec<EvidenceItem>,
    pub related_settings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mod_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IssueCatalogEntry {
    pub id: &'static str,
    pub severity: Severity,
    pub title_en: &'static str,
    pub title_ar: &'static str,
    pub cause_en: &'static str,
    pub cause_ar: &'static str,
    pub guidance_en: &'static str,
    pub guidance_ar: &'static str,
    pub related_settings: &'static [&'static str],
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SettingChange {
    pub key: String,
    pub label: String,
    pub target: SettingTarget,
    pub from: String,
    pub to: String,
    pub reason_id: String,
    pub reason_en: String,
    pub reason_ar: String,
    pub effect: EffectVector,
    pub requires_restart: bool,
    pub risk: RiskLevel,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FitSummary {
    pub before_verdict: String,
    pub after_verdict: String,
    pub before_gb: f32,
    pub after_gb: f32,
    pub budget_gb: f32,
    /// Real observed peak VRAM from gameplay telemetry (when available), shown alongside
    /// the static budget model estimate so users see actual runtime memory consumption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_peak_gb: Option<f32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanAlternative {
    pub kind: String,
    pub goal: Goal,
    pub label_en: String,
    pub label_ar: String,
    pub estimated_vram_gb: f32,
    pub change_count: usize,
    pub verdict: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Advisory {
    pub id: String,
    pub severity: Severity,
    pub text_en: String,
    pub text_ar: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mod_name: Option<String>,
}

/// Deterministic comparison between an active/proposed trial and the user's pinned ★ Favorite baseline.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TrialComparison {
    /// `"experimental"`, `"worse_than_favorite"`, `"better_than_favorite"`, or `"matches_favorite"`.
    pub verdict: String,
    pub favorite_label: String,
    pub favorite_pinned_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorite_avg_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorite_p50_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorite_p1_low_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial_avg_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial_p50_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial_p1_low_fps: Option<f32>,
    pub headline_en: String,
    pub headline_ar: String,
    pub detail_en: String,
    pub detail_ar: String,
    pub suggest_restore_favorite: bool,
    pub suggest_promote_favorite: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanProposal {
    pub schema: u32,
    pub plan_id: String,
    pub goal: Goal,
    pub goal_label_en: String,
    pub goal_label_ar: String,
    pub device_label: String,
    pub form_factor: String,
    pub changes: Vec<SettingChange>,
    pub fit: FitSummary,
    pub confidence: f32,
    pub risk: RiskLevel,
    pub alternatives: Vec<PlanAlternative>,
    pub advisories: Vec<Advisory>,
    pub findings_used: Vec<String>,
    pub plan_hash: String,
    pub created_at: u64,
    /// True when the user has a pinned ★ Favorite profile and this proposal deviates from it
    /// (badged clearly as "Experimental Trial / للتجربة فقط").
    #[serde(default)]
    pub is_experimental_trial: bool,
    /// Deterministic comparison against the user's pinned ★ Favorite profile (when set).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial_comparison: Option<TrialComparison>,
}

/// Persisted user preferences for the Offline AI Assistant (saved in `launcher-config.json`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AssistantSettings {
    /// Master switch for the Assistant (floating button & features).
    pub enabled: bool,
    /// L1 Observer switch: monitor game logs/metrics during play.
    pub live_monitoring: bool,
    /// Option B: allow lightweight in-game overlay notices (no LLM during gameplay).
    pub in_game_notices: bool,
    /// Show the compact Post-Session Recommendation window briefly after gameplay ends.
    pub post_session_popup: bool,
    /// `"live_and_post"` or `"post_only"`.
    pub analysis_mode: String,
    /// Preferred optimization goal.
    pub default_goal: Goal,
    /// True once the user explicitly picked a goal in the Assistant UI; when false,
    /// post-session recommendations automatically follow `DeviceProfile.recommended_goal`
    /// (e.g., `Handheld` on Legion Go / ROG Ally, `Balanced` on Desktop).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub goal_overridden: bool,
    /// Remembered floating button position (percentage 0..=100 of viewport).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fab_x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fab_y: Option<f32>,
    /// Selected offline model tier: `"auto"`, `"qwen3-4b"`, `"qwen3-1.7b"`, or `"none"`.
    pub llm_model: String,
    /// Optional manually imported `.gguf` model path.
    #[serde(default)]
    pub llm_model_path: PathBuf,
    /// Session history retention cap (default: 20).
    pub max_sessions: usize,
}

impl Default for AssistantSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            live_monitoring: true,
            in_game_notices: true,
            post_session_popup: true,
            analysis_mode: "live_and_post".into(),
            default_goal: Goal::Balanced,
            goal_overridden: false,
            fab_x: None,
            fab_y: None,
            llm_model: "qwen3-4b".into(),
            llm_model_path: PathBuf::new(),
            max_sessions: 20,
        }
    }
}

/// Optional runtime capabilities (DLSS/FSR/Streamline availability) passed to the
/// Engine and Validator so we never recommend a generator whose runtime is missing.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCaps {
    pub dlss_sr_ready: bool,
    pub dlss_rr_ready: bool,
    pub streamline_fg_ready: bool,
    pub mfg_unlocker_ready: bool,
    pub fsr_ready: bool,
    pub xess_ready: bool,
}

impl RuntimeCaps {
    /// Conservative assumption when inspecting offline/virtual hardware in tests.
    pub fn assumed_for_vendor(vendor_id: Option<u32>) -> Self {
        let nvidia = vendor_id == Some(0x10de);
        Self {
            dlss_sr_ready: nvidia,
            dlss_rr_ready: nvidia,
            streamline_fg_ready: nvidia,
            mfg_unlocker_ready: false,
            fsr_ready: true,
            xess_ready: vendor_id == Some(0x8086),
        }
    }
}

/// Summarized metrics recorded from a real gameplay session (populated by M4 Observer).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionMetrics {
    pub duration_secs: u64,
    pub avg_fps: Option<f32>,
    pub p50_fps: Option<f32>,
    pub p1_low_fps: Option<f32>,
    pub avg_frame_ms: Option<f32>,
    pub p99_frame_ms: Option<f32>,
    pub vram_peak_mb: Option<u32>,
    pub vram_budget_mb: Option<u32>,
    pub max_vram_pressure: u32,
    pub stutter_spikes: u32,
    pub crashed: bool,
    pub crash_summary: Option<String>,
    /// Number of real 3D gameplay reporting windows (`draws >= 500`, menus/loading excluded).
    #[serde(default)]
    pub gameplay_windows: u32,
    /// Average draw calls per frame during real gameplay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_draws: Option<u32>,
    /// Average CPU command-prep time (`prep_ms`) reported during gameplay/hitches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_prep_ms: Option<f32>,
    /// Average present/GPU wait time (`present_ms`) reported during hitches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_present_ms: Option<f32>,
    /// Total runtime `hitch:` lines during active 3D gameplay.
    #[serde(default)]
    pub hitch_count: u32,
    /// Count of runtime `pipeline: stall on draw/dispatch` events.
    #[serde(default)]
    pub pipeline_stalls: u32,
    /// Count of `PC memory:` critical/low RAM pressure or shedding events.
    #[serde(default)]
    pub ram_pressure_hits: u32,
    /// Minimum observed free Windows OS RAM (MB) during gameplay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_free_ram_mb: Option<u32>,
    /// Attributed primary bottleneck (`"gpu"`, `"cpu"`, `"vram"`, `"ram"`, `"mixed"`, `"capped"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottleneck: Option<String>,
    /// `v1.5.0` True if startup pipeline workers were throttled to 1 due to low free RAM.
    #[serde(default)]
    pub startup_workers_throttled: bool,
    /// `v1.5.0` True if Tier-1 drawn graphics preload was paused due to low free RAM.
    #[serde(default)]
    pub startup_tier1_paused: bool,
    /// `v1.5.0` Observed free Windows physical RAM (MB) at startup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avail_ram_at_start_mb: Option<u32>,
}
