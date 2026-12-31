//! Black Wall Offline AI Assistant (`v1.4.2`).
//!
//! Strict separation of powers:
//! - Deterministic Knowledge Base (`kb`), Device Profiler (`profile`), Expert Engine (`engine`),
//!   Strict Fail-Closed Validator (`validator`), Apply/Undo (`apply`), and Always-On Observer
//!   (`observer` + `session_store`) own ALL decisions and safety invariants.
//! - Local Offline LLM (`llm`) via `llama-server` sidecar (Qwen3-4B / Qwen3-1.7B) is strictly
//!   constrained to grammar-enforced tool calls and claim-verified explanations, and is
//!   automatically unloaded before gameplay starts.
//! - NEITHER `.gguf` models NOR `llama-server.exe` are ever downloaded automatically;
//!   downloading only occurs on explicit user click inside the Local AI tab.

pub mod apply;
pub mod compare;
pub mod contracts;
pub mod engine;
pub mod kb;
pub mod llm;
pub mod observer;
pub mod profile;
pub mod session_store;
pub mod validator;

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State, async_runtime};

use crate::{
    Launcher, Reply,
    config::Config,
    hardware::Hardware,
    reply,
    settings::{self, Values},
};

use apply::{ApplyOutcome, ApplyRequest, AuditEntry, FavoriteSummary, UndoOutcome};
use contracts::{EffectCard, Goal, PlanProposal, RuntimeCaps};
use engine::{EngineInput, generate_plan};
use kb::knowledge_base;
use llm::{ChatMessage, ModelStatus};
use profile::{DeviceProfile, classify_device, detect_system_ram_bytes};
use session_store::SessionRecord;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantOverview {
    pub profile: DeviceProfile,
    pub model_status: ModelStatus,
    pub sessions: Vec<SessionRecord>,
    pub can_undo: bool,
    pub audit_count: usize,
    pub kb_count: usize,
    pub favorite: Option<FavoriteSummary>,
    pub best_session_id: Option<String>,
}

pub fn detect_runtime_caps(hw: &Hardware, config: &Config) -> RuntimeCaps {
    let mut caps = RuntimeCaps::assumed_for_vendor(hw.vendor_id);
    if let Some(root) = config.paths.larp_exe.parent() {
        let has_fsr = root.join("fsr").is_dir();
        if has_fsr {
            caps.fsr_ready = true;
        }
        let has_sl = root.join("streamline").is_dir();
        if has_sl && hw.vendor_id == Some(0x10de) {
            caps.streamline_fg_ready = true;
        }
        if config.launch.use_mfg_unlocker
            && !config.launch.mfg_unlocker.as_os_str().is_empty()
            && config.launch.mfg_unlocker.is_file()
        {
            caps.mfg_unlocker_ready = true;
        }
    }
    caps
}

fn load_current_values(config: &Config) -> Values {
    if config.paths.data_dir.is_absolute() {
        settings::read_optional(&settings::path(&config.paths.data_dir))
            .map(|t| settings::parse(&t))
            .unwrap_or_default()
    } else {
        Values::new()
    }
}

fn load_observed_vram(hw: &Hardware, config: &Config) -> Option<settings::VramObserved> {
    config
        .paths
        .data_dir
        .is_absolute()
        .then(|| settings::load_vram_observed(&config.paths.data_dir))
        .flatten()
        .filter(|o| Some(o.gpu.as_str()) == hw.gpu.as_deref())
}

fn load_observed_budget_mb(hw: &Hardware, config: &Config) -> i64 {
    load_observed_vram(hw, config).map_or(0, |o| i64::from(o.median_budget_mb))
}

fn load_observed_peak_mb(hw: &Hardware, config: &Config) -> Option<u32> {
    load_observed_vram(hw, config).map(|o| o.peak_used_mb)
}

#[tauri::command]
pub async fn assistant_overview(
    state: State<'_, Launcher>,
    config: Config,
) -> Reply<AssistantOverview> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let hw = crate::hardware::detect();
        let ram = detect_system_ram_bytes();
        let obs = load_observed_budget_mb(&hw, &config);
        let caps = detect_runtime_caps(&hw, &config);
        let profile = classify_device(&hw, ram, obs, caps);
        let model_status = llm::model_status(&state.base, &config, &profile, &state.assistant_llm);
        let sessions = session_store::load_sessions(&state.base);
        let can_undo = apply::can_undo(&state.base);
        let audit_count = apply::load_audit_log(&state.base).len();
        let values = load_current_values(&config);
        let favorite = apply::load_favorite(&state.base)
            .map(|f| apply::summarize_favorite(&f, &config, &values));
        let best_session_id = session_store::best_recorded_session_id(&sessions);
        Ok(AssistantOverview {
            profile,
            model_status,
            sessions,
            can_undo,
            audit_count,
            kb_count: knowledge_base().cards.len(),
            favorite,
            best_session_id,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn assistant_propose_plan(
    state: State<'_, Launcher>,
    config: Config,
    goal: Goal,
    explicit: Option<bool>,
) -> Reply<PlanProposal> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let hw = crate::hardware::detect();
        let ram = detect_system_ram_bytes();
        let obs = load_observed_budget_mb(&hw, &config);
        let values = load_current_values(&config);
        let caps = detect_runtime_caps(&hw, &config);
        let sessions = session_store::load_sessions(&state.base);
        let recent_audit = apply::load_audit_log(&state.base);
        let favorite = apply::load_favorite(&state.base);
        let latest = sessions.last();
        let findings = latest.map(|s| s.findings.as_slice()).unwrap_or(&[]);
        let metrics = latest.map(|s| &s.metrics);
        let peak_mb = metrics
            .and_then(|m| m.vram_peak_mb)
            .or_else(|| load_observed_peak_mb(&hw, &config));
        generate_plan(&EngineInput {
            hw: &hw,
            system_ram_bytes: ram,
            observed_budget_mb: obs,
            observed_vram_peak_mb: peak_mb,
            config: &config,
            values: &values,
            goal,
            findings,
            session_metrics: metrics,
            runtime_caps: caps,
            recent_audit: &recent_audit,
            recent_sessions: &sessions,
            explicit_goal_request: explicit.unwrap_or(false),
            current_session_ended_at: latest.map(|s| s.ended_at),
            favorite: favorite.as_ref(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn assistant_compare_profiles(
    state: State<'_, Launcher>,
    config: Config,
    left_profile: Option<String>,
    right_profile: Option<String>,
) -> Reply<compare::ProfileComparison> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let hw = crate::hardware::detect();
        let ram = detect_system_ram_bytes();
        let obs = load_observed_budget_mb(&hw, &config);
        let values = load_current_values(&config);
        let caps = detect_runtime_caps(&hw, &config);
        let sessions = session_store::load_sessions(&state.base);
        let audit_log = apply::load_audit_log(&state.base);
        let undo_stack = apply::load_undo_stack(&state.base);
        let peak_mb = sessions
            .last()
            .and_then(|s| s.metrics.vram_peak_mb)
            .or_else(|| load_observed_peak_mb(&hw, &config));
        Ok(compare::compare_profiles(&compare::CompareInput {
            hw: &hw,
            system_ram_bytes: ram,
            observed_budget_mb: obs,
            observed_vram_peak_mb: peak_mb,
            config: &config,
            active_values: &values,
            runtime_caps: caps,
            sessions: &sessions,
            audit_log: &audit_log,
            undo_stack: &undo_stack,
            left_profile: left_profile.as_deref(),
            right_profile: right_profile.as_deref(),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn assistant_apply_plan(
    state: State<'_, Launcher>,
    config: Config,
    request: ApplyRequest,
) -> Reply<ApplyOutcome> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let hw = crate::hardware::detect();
        let ram = detect_system_ram_bytes();
        let obs = load_observed_budget_mb(&hw, &config);
        let values = load_current_values(&config);
        let caps = detect_runtime_caps(&hw, &config);
        reply(apply::apply_plan(
            &state.base,
            &hw,
            ram,
            obs,
            caps,
            &config,
            &values,
            &request,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn assistant_undo_last(
    state: State<'_, Launcher>,
    config: Config,
) -> Reply<UndoOutcome> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || reply(apply::undo_last_apply(&state.base, &config)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn assistant_pin_favorite(
    state: State<'_, Launcher>,
    config: Config,
    label: Option<String>,
    session_id: Option<String>,
) -> Reply<FavoriteSummary> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let values = load_current_values(&config);
        let sessions = session_store::load_sessions(&state.base);
        let chosen_session = session_id
            .as_deref()
            .and_then(|id| sessions.iter().find(|s| s.id == id))
            .or_else(|| {
                sessions
                    .iter()
                    .rev()
                    .find(|s| !s.metrics.crashed && s.metrics.p50_fps.or(s.metrics.avg_fps).is_some())
            });
        reply(apply::pin_current_as_favorite(
            &state.base,
            &config,
            &values,
            label,
            chosen_session,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn assistant_restore_favorite(
    state: State<'_, Launcher>,
    config: Config,
) -> Reply<UndoOutcome> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let values = load_current_values(&config);
        reply(apply::restore_favorite(&state.base, &config, &values))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn assistant_clear_favorite(state: State<'_, Launcher>) -> Reply<()> {
    reply(apply::clear_favorite(&state.base))
}

#[tauri::command]
pub fn assistant_dismiss_recommendation(
    state: State<'_, Launcher>,
    config: Config,
    session_id: Option<String>,
    plan: Option<PlanProposal>,
) -> Reply<()> {
    reply(apply::record_dismiss_recommendation(
        &state.base,
        &config,
        session_id.as_deref(),
        plan.as_ref(),
    ))
}

#[tauri::command]
pub fn assistant_explain_setting(key: String) -> Option<EffectCard> {
    knowledge_base().card(&key).cloned()
}

#[tauri::command]
pub async fn assistant_chat(
    state: State<'_, Launcher>,
    config: Config,
    message: String,
    lang: String,
) -> Reply<ChatMessage> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let hw = crate::hardware::detect();
        let ram = detect_system_ram_bytes();
        let obs = load_observed_budget_mb(&hw, &config);
        let values = load_current_values(&config);
        let caps = detect_runtime_caps(&hw, &config);
        let sessions = session_store::load_sessions(&state.base);
        let recent_audit = apply::load_audit_log(&state.base);
        let peak_mb = sessions
            .last()
            .and_then(|s| s.metrics.vram_peak_mb)
            .or_else(|| load_observed_peak_mb(&hw, &config));
        Ok(llm::handle_chat(
            &state.base,
            &hw,
            ram,
            obs,
            peak_mb,
            &config,
            &values,
            &sessions,
            &recent_audit,
            caps,
            &state.assistant_llm,
            &message,
            &lang,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn assistant_download_model(
    app: AppHandle,
    state: State<'_, Launcher>,
    model_id: String,
) -> Reply<PathBuf> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(llm::download_model_with_progress(&state.base, &model_id, |prog| {
            let _ = app.emit("assistant-model-progress", prog);
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Explicit opt-in download of the official `ggml-org/llama.cpp` `llama-server` sidecar
/// with fail-closed SHA-256 verification. NEVER invoked automatically!
#[tauri::command]
pub async fn assistant_download_sidecar(
    app: AppHandle,
    state: State<'_, Launcher>,
) -> Reply<PathBuf> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        state.assistant_llm.unload_for_gameplay();
        reply(llm::download_sidecar_with_progress(&state.base, |prog| {
            let _ = app.emit("assistant-model-progress", prog);
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn assistant_import_model(
    state: State<'_, Launcher>,
    mut config: Config,
    path: PathBuf,
) -> Reply<Config> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            llm::validate_gguf_file(&path)?;
            config.assistant.llm_model_path = path;
            config.save(&state.base)?;
            Ok(config)
        })())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn assistant_clear_sessions(state: State<'_, Launcher>) -> Reply<()> {
    reply(session_store::clear_sessions(&state.base))
}

#[tauri::command]
pub fn assistant_clear_all_data(state: State<'_, Launcher>) -> Reply<()> {
    state.assistant_llm.unload_for_gameplay();
    reply(session_store::clear_all_assistant_data(&state.base))
}

#[tauri::command]
pub fn assistant_unload_llm(state: State<'_, Launcher>) {
    state.assistant_llm.unload_for_gameplay();
}

#[tauri::command]
pub fn assistant_audit_log(state: State<'_, Launcher>) -> Vec<AuditEntry> {
    apply::load_audit_log(&state.base)
}

/// Called by `process/runner.rs` right after a `Kind::Play` session finishes.
#[allow(clippy::too_many_arguments)]
pub fn record_finished_session(
    app: &AppHandle,
    base: &Path,
    hw: &Hardware,
    config: &Config,
    runner_root: &Path,
    observer: observer::LiveObserver,
    crashed: bool,
    crash_summary: Option<String>,
) {
    let values = load_current_values(config);
    let caps = detect_runtime_caps(hw, config);
    let recent_audit = apply::load_audit_log(base);
    let recent_sessions = session_store::load_sessions(base);
    let favorite = apply::load_favorite(base);
    let record = observer.finalize(
        hw,
        config,
        &values,
        runner_root,
        crashed,
        crash_summary,
        caps,
        &recent_audit,
        &recent_sessions,
        favorite.as_ref(),
    );
    let _ = session_store::save_session(base, record.clone(), config.assistant.max_sessions);
    let _ = app.emit("assistant-session-complete", record);
}
