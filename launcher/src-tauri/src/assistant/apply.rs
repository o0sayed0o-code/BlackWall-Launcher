//! M3: Preview-approved Application, `AI Tuned` Profile Creation, Snapshots,
//! Exact Byte-for-Byte Undo, and Local Audit Log.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{
    config::{Config, LaunchOptions, SettingsProfile},
    hardware::Hardware,
    settings::{self, Values},
};

use super::{
    contracts::{Goal, PlanProposal, RuntimeCaps, SettingChange, SettingTarget, TUNABLE_SETTINGS_KEYS},
    kb::knowledge_base,
    profile::classify_device,
    session_store::{self, SessionRecord},
    validator::{current_value, validate_changes},
};

const MAX_UNDO_STACK: usize = 10;
const MAX_AUDIT_ENTRIES: usize = 50;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyRequest {
    pub plan_id: String,
    pub plan_hash: String,
    pub goal: Goal,
    /// Keys explicitly kept checked by the user in the Diff / Recommendation Window.
    pub selected_keys: Vec<String>,
    pub changes: Vec<SettingChange>,
    /// True (default): creates/updates a dedicated profile (e.g., "AI Tuned") without
    /// overwriting the user's previous profile.
    pub as_new_profile: bool,
    #[serde(default)]
    pub profile_name: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoSnapshot {
    pub id: String,
    pub applied_at: u64,
    pub plan_id: String,
    pub goal: Goal,
    pub previous_active_profile: String,
    pub previous_launch: LaunchOptions,
    pub previous_settings: Values,
    pub created_profile: Option<String>,
    pub replaced_existing_profile: Option<SettingsProfile>,
    pub applied_changes: Vec<SettingChange>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: String,
    pub timestamp: u64,
    pub action: String, // "apply" | "undo"
    pub plan_id: String,
    pub goal: Goal,
    pub profile_name: String,
    pub change_count: usize,
    pub summary: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOutcome {
    pub snapshot_id: String,
    pub active_profile: String,
    pub applied_count: usize,
    pub config: Config,
    pub values: Values,
    pub can_undo: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoOutcome {
    pub restored_snapshot_id: String,
    pub active_profile: String,
    pub config: Config,
    pub values: Values,
    pub can_undo: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p50_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p1_low_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vram_peak_mb: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vram_budget_mb: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipeline_stalls: Option<u32>,
}

/// User-scoped pinned ★ Favorite baseline stored at `<base>/assistant/favorite.json`.
/// Never hardcoded into the binary; created only when the user explicitly pins a favorite.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteProfile {
    pub id: String,
    pub label: String,
    pub pinned_at: u64,
    pub profile_name: String,
    pub launch: LaunchOptions,
    pub settings: Values,
    #[serde(default)]
    pub metrics: FavoriteMetrics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_snapshot_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteDiffRow {
    pub key: String,
    pub label: String,
    pub favorite_value: String,
    pub current_value: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteSummary {
    pub id: String,
    pub label: String,
    pub pinned_at: u64,
    pub profile_name: String,
    pub metrics: FavoriteMetrics,
    pub highlights: Vec<String>,
    pub matches_current: bool,
    pub diff_count_from_current: usize,
    pub diffs_from_current: Vec<FavoriteDiffRow>,
}

fn assistant_dir(base: &Path) -> PathBuf {
    base.join("assistant")
}

fn undo_path(base: &Path) -> PathBuf {
    assistant_dir(base).join("undo-stack.json")
}

fn audit_path(base: &Path) -> PathBuf {
    assistant_dir(base).join("audit-log.json")
}

fn favorite_path(base: &Path) -> PathBuf {
    assistant_dir(base).join("favorite.json")
}

pub fn load_favorite(base: &Path) -> Option<FavoriteProfile> {
    fs::read_to_string(favorite_path(base))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

pub fn save_favorite(base: &Path, favorite: &FavoriteProfile) -> Result<()> {
    let dir = assistant_dir(base);
    fs::create_dir_all(&dir)?;
    let bytes = serde_json::to_vec_pretty(favorite)?;
    settings::atomic_write(&favorite_path(base), &bytes)
}

pub fn clear_favorite(base: &Path) -> Result<()> {
    let path = favorite_path(base);
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

/// Lists exact tunable graphics/launch differences between the pinned ★ Favorite
/// and the currently active `(config, values)` state.
pub fn favorite_diffs_from_current(
    fav: &FavoriteProfile,
    current_config: &Config,
    current_values: &Values,
) -> Vec<FavoriteDiffRow> {
    let mut fav_cfg = current_config.clone();
    fav_cfg.launch = fav.launch.clone();
    let kb = knowledge_base();
    let mut rows = Vec::new();
    for &key in TUNABLE_SETTINGS_KEYS {
        let a = current_value(&fav_cfg, &fav.settings, key, SettingTarget::SettingsIni);
        let b = current_value(current_config, current_values, key, SettingTarget::SettingsIni);
        if a != b {
            let label = kb.card(key).map_or_else(|| key.to_owned(), |c| c.label.clone());
            rows.push(FavoriteDiffRow {
                key: key.to_owned(),
                label,
                favorite_value: a,
                current_value: b,
            });
        }
    }
    for &key in &[
        "console",
        "resolution",
        "dlssPreset",
        "rrPreset",
        "dlssInt8",
        "asyncCompute",
    ] {
        let a = current_value(&fav_cfg, &fav.settings, key, SettingTarget::LaunchOption);
        let b = current_value(current_config, current_values, key, SettingTarget::LaunchOption);
        if a != b {
            let label = kb.card(key).map_or_else(|| key.to_owned(), |c| c.label.clone());
            rows.push(FavoriteDiffRow {
                key: key.to_owned(),
                label,
                favorite_value: a,
                current_value: b,
            });
        }
    }
    rows
}

pub fn favorite_diff_count(
    fav: &FavoriteProfile,
    current_config: &Config,
    current_values: &Values,
) -> usize {
    favorite_diffs_from_current(fav, current_config, current_values).len()
}

pub fn favorite_matches_current(
    fav: &FavoriteProfile,
    current_config: &Config,
    current_values: &Values,
) -> bool {
    favorite_diff_count(fav, current_config, current_values) == 0
}

pub fn summarize_favorite(
    fav: &FavoriteProfile,
    current_config: &Config,
    current_values: &Values,
) -> FavoriteSummary {
    let mut fav_cfg = current_config.clone();
    fav_cfg.launch = fav.launch.clone();
    let mut highlights = Vec::new();
    let up = current_value(&fav_cfg, &fav.settings, "upscaler", SettingTarget::SettingsIni);
    let up_mode = current_value(&fav_cfg, &fav.settings, "upscaler_mode", SettingTarget::SettingsIni);
    if up != "off" && up != "default" {
        highlights.push(format!("{} {}", up.to_uppercase(), up_mode));
    }
    let draw = current_value(&fav_cfg, &fav.settings, "draw_scale", SettingTarget::SettingsIni);
    if draw != "default" {
        highlights.push(format!("Draw {draw}"));
    }
    let cap = current_value(&fav_cfg, &fav.settings, "frame_rate", SettingTarget::SettingsIni);
    if cap != "default" {
        highlights.push(format!("{cap} FPS cap"));
    }
    let tex = current_value(&fav_cfg, &fav.settings, "texture_detail", SettingTarget::SettingsIni);
    highlights.push(format!("Textures {tex}"));
    let crowd = current_value(&fav_cfg, &fav.settings, "crowd_density", SettingTarget::SettingsIni);
    if crowd != "default" {
        highlights.push(format!("Crowd {crowd}"));
    }

    let diffs_from_current = favorite_diffs_from_current(fav, current_config, current_values);
    let diff_count = diffs_from_current.len();
    FavoriteSummary {
        id: fav.id.clone(),
        label: fav.label.clone(),
        pinned_at: fav.pinned_at,
        profile_name: fav.profile_name.clone(),
        metrics: fav.metrics.clone(),
        highlights,
        matches_current: diff_count == 0,
        diff_count_from_current: diff_count,
        diffs_from_current,
    }
}

/// Pins the player's current settings (and optional recorded session metrics) as their ★ Favorite baseline.
pub fn pin_current_as_favorite(
    base: &Path,
    current_config: &Config,
    current_values: &Values,
    label: Option<String>,
    session: Option<&SessionRecord>,
) -> Result<FavoriteSummary> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let clean_label = label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 60)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{} ★", current_config.active_profile));

    let metrics = session
        .map(|s| FavoriteMetrics {
            session_id: Some(s.id.clone()),
            avg_fps: s.metrics.avg_fps,
            p50_fps: s.metrics.p50_fps,
            p1_low_fps: s.metrics.p1_low_fps,
            vram_peak_mb: s.metrics.vram_peak_mb,
            vram_budget_mb: s.metrics.vram_budget_mb,
            pipeline_stalls: Some(s.metrics.pipeline_stalls),
        })
        .unwrap_or_default();

    let fav = FavoriteProfile {
        id: format!("fav-{now}"),
        label: clean_label,
        pinned_at: now,
        profile_name: current_config.active_profile.clone(),
        launch: current_config.launch.portable(),
        settings: current_values.clone(),
        metrics,
        source_snapshot_id: None,
    };
    save_favorite(base, &fav)?;

    let _ = append_audit(
        base,
        AuditEntry {
            id: fav.id.clone(),
            timestamp: now,
            action: "favorite_pin".into(),
            plan_id: fav.id.clone(),
            goal: current_config.assistant.default_goal,
            profile_name: fav.profile_name.clone(),
            change_count: 0,
            summary: vec![format!("Pinned Favorite: {}", fav.label)],
        },
    );

    Ok(summarize_favorite(&fav, current_config, current_values))
}

/// Restores the user's pinned ★ Favorite baseline atomically while preserving their current
/// v1.5.0 booster/cleaner preferences and pushing a reversible snapshot to the Undo stack.
pub fn restore_favorite(
    base: &Path,
    current_config: &Config,
    current_values: &Values,
) -> Result<UndoOutcome> {
    let fav = load_favorite(base).context("No ★ Favorite configuration is pinned yet.")?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    // Save current state to Undo stack first so restoring ★ Favorite is 100% reversible too.
    let mut stack = load_undo_stack(base);
    stack.push(UndoSnapshot {
        id: format!("pre-fav-{now}"),
        applied_at: now,
        plan_id: fav.id.clone(),
        goal: current_config.assistant.default_goal,
        previous_active_profile: current_config.active_profile.clone(),
        previous_launch: current_config.launch.clone(),
        previous_settings: current_values.clone(),
        created_profile: None,
        replaced_existing_profile: None,
        applied_changes: vec![],
    });
    if stack.len() > MAX_UNDO_STACK {
        let excess = stack.len() - MAX_UNDO_STACK;
        stack.drain(0..excess);
    }

    let mut restored = current_config.clone();
    // Restore visual/render launch options from Favorite while keeping current booster/cleaner/path preferences intact!
    restored.launch.console = fav.launch.console.clone();
    restored.launch.resolution = fav.launch.resolution.clone();
    restored.launch.dlss_preset = fav.launch.dlss_preset.clone();
    restored.launch.rr_preset = fav.launch.rr_preset.clone();
    restored.launch.dlss_int8 = fav.launch.dlss_int8.clone();
    restored.launch.async_compute = fav.launch.async_compute;
    restored.launch.allow_tearing = fav.launch.allow_tearing;
    restored.launch.vsync = fav.launch.vsync;
    restored.launch.defer_lists = fav.launch.defer_lists.clone();
    restored.launch.prelude_uploads = fav.launch.prelude_uploads.clone();
    restored.launch.rain_fix = fav.launch.rain_fix;

    let restored_values = if restored.paths.data_dir.is_absolute() {
        let path = settings::path(&restored.paths.data_dir);
        let current_text = settings::read_optional(&path)?;
        let rewritten = settings::apply_profile(&current_text, &fav.settings)?;
        settings::atomic_write(&path, rewritten.as_bytes())
            .context("Restoring settings.ini from ★ Favorite")?;
        settings::parse(&rewritten)
    } else {
        fav.settings.clone()
    };

    restored
        .save(base)
        .context("Saving launcher-config.json after restoring ★ Favorite")?;
    save_undo_stack(base, &stack)?;

    let _ = append_audit(
        base,
        AuditEntry {
            id: format!("restore-{}", fav.id),
            timestamp: now,
            action: "restore_favorite".into(),
            plan_id: fav.id.clone(),
            goal: current_config.assistant.default_goal,
            profile_name: restored.active_profile.clone(),
            change_count: 0,
            summary: vec![format!("Restored ★ Favorite: {}", fav.label)],
        },
    );

    Ok(UndoOutcome {
        restored_snapshot_id: fav.id,
        active_profile: restored.active_profile.clone(),
        config: restored,
        values: restored_values,
        can_undo: !stack.is_empty(),
    })
}

/// Records that the user dismissed / declined a trial recommendation to stay on their
/// preferred (★ Favorite) setup, so the assistant stops repeating those exact trial
/// changes during healthy runs while still alerting on any real future hazard.
pub fn record_dismiss_recommendation(
    base: &Path,
    config: &Config,
    session_id: Option<&str>,
    plan: Option<&PlanProposal>,
) -> Result<()> {
    let mut resolved_plan = plan.cloned();
    if let Some(sid) = session_id {
        if let Ok(Some(rec)) = session_store::mark_session_dismissed(base, sid)
            && resolved_plan.is_none()
        {
            resolved_plan = rec.recommended_plan;
        }
    }
    let Some(p) = resolved_plan else {
        return Ok(());
    };
    if p.changes.is_empty() {
        return Ok(());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let summary: Vec<String> = p
        .changes
        .iter()
        .map(|c| format!("{}: {} -> {}", c.key, c.from, c.to))
        .collect();
    append_audit(
        base,
        AuditEntry {
            id: format!("dismiss-{now}"),
            timestamp: now,
            action: "dismiss_trial".into(),
            plan_id: p.plan_id,
            goal: p.goal,
            profile_name: config.active_profile.clone(),
            change_count: summary.len(),
            summary,
        },
    )
}

pub fn load_undo_stack(base: &Path) -> Vec<UndoSnapshot> {
    fs::read_to_string(undo_path(base))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_undo_stack(base: &Path, stack: &[UndoSnapshot]) -> Result<()> {
    let dir = assistant_dir(base);
    fs::create_dir_all(&dir)?;
    let bytes = serde_json::to_vec_pretty(stack)?;
    settings::atomic_write(&undo_path(base), &bytes)
}

pub fn load_audit_log(base: &Path) -> Vec<AuditEntry> {
    fs::read_to_string(audit_path(base))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn append_audit(base: &Path, entry: AuditEntry) -> Result<()> {
    let dir = assistant_dir(base);
    fs::create_dir_all(&dir)?;
    let mut log = load_audit_log(base);
    log.push(entry);
    if log.len() > MAX_AUDIT_ENTRIES {
        let excess = log.len() - MAX_AUDIT_ENTRIES;
        log.drain(0..excess);
    }
    let bytes = serde_json::to_vec_pretty(&log)?;
    settings::atomic_write(&audit_path(base), &bytes)
}

pub fn can_undo(base: &Path) -> bool {
    !load_undo_stack(base).is_empty()
}

/// Re-validates the user-selected changes through the Strict Fail-Closed Validator,
/// saves a complete Undo Snapshot, persists `launcher-config.json` and `settings.ini`,
/// and records an audit entry.
pub fn apply_plan(
    base: &Path,
    hw: &Hardware,
    system_ram_bytes: Option<u64>,
    observed_budget_mb: i64,
    caps: RuntimeCaps,
    current_config: &Config,
    current_values: &Values,
    request: &ApplyRequest,
) -> Result<ApplyOutcome> {
    let selected: Vec<SettingChange> = request
        .changes
        .iter()
        .filter(|c| request.selected_keys.iter().any(|k| k == &c.key))
        .cloned()
        .collect();
    ensure!(!selected.is_empty(), "Select at least one change to apply.");

    let profile = classify_device(hw, system_ram_bytes, observed_budget_mb, caps);
    let validated = validate_changes(
        &profile,
        hw,
        current_config,
        current_values,
        &selected,
        observed_budget_mb,
        false,
    )
    .map_err(|errs| {
        let joined = errs
            .into_iter()
            .map(|e| format!("{}: {}", e.key, e.message))
            .collect::<Vec<_>>()
            .join("; ");
        anyhow::anyhow!("Plan rejected by strict validator: {joined}")
    })?;

    ensure!(
        !validated.changes.is_empty(),
        "All selected settings already match their target values."
    );

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let snap_id = format!("snap-{now}-{}", &validated.plan_hash[..8.min(validated.plan_hash.len())]);

    let mut next_config = validated.candidate_config.clone();
    let next_values = validated.candidate_values.clone();

    let mut created_profile = None;
    let mut replaced_existing_profile = None;

    if request.as_new_profile {
        let desired_name = request
            .profile_name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty() && n.len() <= 40)
            .unwrap_or("AI Tuned")
            .to_owned();

        // Preserve current active profile cleanly inside `config.profiles` if switching away.
        if current_config.active_profile != desired_name {
            let mut prev_snap = SettingsProfile {
                launch: current_config.launch.portable(),
                settings: current_values.clone(),
            };
            prev_snap.store_defaults();
            prev_snap.store_overlay();
            next_config
                .profiles
                .insert(current_config.active_profile.clone(), prev_snap);
            replaced_existing_profile = next_config.profiles.remove(&desired_name);
            created_profile = Some(desired_name.clone());
            next_config.active_profile = desired_name;
        }
    }

    // Write settings.ini first (if data_dir is configured), then launcher-config.json.
    let persisted_values = if next_config.paths.data_dir.is_absolute() {
        let mut diff_map = Values::new();
        for ch in &validated.changes {
            if ch.target == super::contracts::SettingTarget::SettingsIni {
                diff_map.insert(ch.key.clone(), ch.to.clone());
            }
        }
        if !diff_map.is_empty() {
            settings::save(&next_config.paths.data_dir, &diff_map)
                .context("Writing assistant changes to settings.ini")?
        } else {
            next_values.clone()
        }
    } else {
        next_values.clone()
    };

    next_config
        .save(base)
        .context("Saving launcher-config.json after applying assistant plan")?;

    let snapshot = UndoSnapshot {
        id: snap_id.clone(),
        applied_at: now,
        plan_id: request.plan_id.clone(),
        goal: request.goal,
        previous_active_profile: current_config.active_profile.clone(),
        previous_launch: current_config.launch.clone(),
        previous_settings: current_values.clone(),
        created_profile,
        replaced_existing_profile,
        applied_changes: validated.changes.clone(),
    };

    let mut stack = load_undo_stack(base);
    stack.push(snapshot);
    if stack.len() > MAX_UNDO_STACK {
        let excess = stack.len() - MAX_UNDO_STACK;
        stack.drain(0..excess);
    }
    save_undo_stack(base, &stack)?;

    let summary = validated
        .changes
        .iter()
        .map(|c| format!("{}: {} -> {}", c.key, c.from, c.to))
        .collect();
    let _ = append_audit(
        base,
        AuditEntry {
            id: snap_id.clone(),
            timestamp: now,
            action: "apply".into(),
            plan_id: request.plan_id.clone(),
            goal: request.goal,
            profile_name: next_config.active_profile.clone(),
            change_count: validated.changes.len(),
            summary,
        },
    );

    Ok(ApplyOutcome {
        snapshot_id: snap_id,
        active_profile: next_config.active_profile.clone(),
        applied_count: validated.changes.len(),
        config: next_config,
        values: persisted_values,
        can_undo: true,
    })
}

/// Restores the exact pre-apply `(Config, Values)` state from the latest snapshot.
pub fn undo_last_apply(base: &Path, current_config: &Config) -> Result<UndoOutcome> {
    let mut stack = load_undo_stack(base);
    let snap = stack
        .pop()
        .context("No assistant snapshot available to undo.")?;

    let mut restored = current_config.clone();
    restored.launch = snap.previous_launch.clone();
    restored.active_profile = snap.previous_active_profile.clone();

    if let Some(created) = &snap.created_profile {
        // Restore any previously stored profile of that name, or remove the newly created one.
        restored.profiles.remove(created);
        if let Some(old_prof) = snap.replaced_existing_profile {
            restored.profiles.insert(created.clone(), old_prof);
        }
        // Remove the temporary backup copy of previous_active_profile since it's active again.
        restored.profiles.remove(&snap.previous_active_profile);
    }

    let restored_values = if restored.paths.data_dir.is_absolute() {
        let path = settings::path(&restored.paths.data_dir);
        let current_text = settings::read_optional(&path)?;
        let rewritten = settings::apply_profile(&current_text, &snap.previous_settings)?;
        settings::atomic_write(&path, rewritten.as_bytes())
            .context("Restoring settings.ini from assistant undo snapshot")?;
        settings::parse(&rewritten)
    } else {
        snap.previous_settings.clone()
    };

    restored
        .save(base)
        .context("Restoring launcher-config.json from assistant undo snapshot")?;
    save_undo_stack(base, &stack)?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let _ = append_audit(
        base,
        AuditEntry {
            id: format!("undo-{}", snap.id),
            timestamp: now,
            action: "undo".into(),
            plan_id: snap.plan_id,
            goal: snap.goal,
            profile_name: restored.active_profile.clone(),
            change_count: snap.applied_changes.len(),
            summary: vec![format!("Restored snapshot {}", snap.id)],
        },
    );

    Ok(UndoOutcome {
        restored_snapshot_id: snap.id,
        active_profile: restored.active_profile.clone(),
        config: restored,
        values: restored_values,
        can_undo: !stack.is_empty(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::engine::{EngineInput, generate_plan};
    use crate::hardware::architecture;

    #[test]
    fn apply_as_ai_tuned_profile_and_undo_restores_exact_state() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let data_dir = base.join("data");
        fs::create_dir_all(&data_dir).unwrap();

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

        let mut cfg = Config::default();
        cfg.paths.data_dir = data_dir.clone();
        cfg.launch.console = "series-s".into();
        cfg.launch.resolution = "1280x800".into();
        cfg.save(base).unwrap();

        let initial_vals = Values::from([("upscaler_sharpening".into(), "0.2".into())]);
        settings::save(&data_dir, &initial_vals).unwrap();
        let initial_ini = fs::read_to_string(settings::path(&data_dir)).unwrap();
        let initial_parsed = settings::parse(&initial_ini);

        let caps = RuntimeCaps::assumed_for_vendor(hw.vendor_id);
        let plan = generate_plan(&EngineInput {
            hw: &hw,
            system_ram_bytes: Some(16 << 30),
            observed_budget_mb: 9933,
            observed_vram_peak_mb: None,
            config: &cfg,
            values: &initial_parsed,
            goal: Goal::Handheld,
            findings: &[],
            session_metrics: None,
            runtime_caps: caps,
            recent_audit: &[],
            recent_sessions: &[],
            explicit_goal_request: true,
            current_session_ended_at: None,
            favorite: None,
        })
        .unwrap();

        // Select only a subset individually (user individual toggle requirement!)
        let picked_keys: Vec<String> = plan.changes.iter().take(3).map(|c| c.key.clone()).collect();
        let req = ApplyRequest {
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.plan_hash.clone(),
            goal: Goal::Handheld,
            selected_keys: picked_keys.clone(),
            changes: plan.changes.clone(),
            as_new_profile: true,
            profile_name: Some("AI Tuned".into()),
        };

        let applied = apply_plan(base, &hw, Some(16 << 30), 9933, caps, &cfg, &initial_parsed, &req)
            .expect("apply should succeed");
        assert_eq!(applied.active_profile, "AI Tuned");
        assert_eq!(applied.applied_count, 3);
        assert!(applied.can_undo);
        assert!(applied.config.profiles.contains_key("Default"));
        assert_eq!(load_audit_log(base).len(), 1);

        // Undo must restore exact original active profile, launch, and settings.ini values!
        let undone = undo_last_apply(base, &applied.config).expect("undo should succeed");
        assert_eq!(undone.active_profile, cfg.active_profile);
        assert_eq!(undone.config.launch, cfg.launch);
        assert_eq!(undone.values, initial_parsed);
        assert!(!undone.can_undo);
        assert!(!undone.config.profiles.contains_key("AI Tuned"));
        assert_eq!(load_audit_log(base).len(), 2);
    }

    #[test]
    fn favorite_pin_and_restore_preserves_cleaner_prefs_and_is_undoable() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let data_dir = base.join("data");
        fs::create_dir_all(&data_dir).unwrap();

        let mut cfg = Config::default();
        cfg.paths.data_dir = data_dir.clone();
        cfg.active_profile = "AI Tuned".into();
        cfg.launch.console = "series-s".into();
        cfg.launch.resolution = "1280x800".into();
        cfg.save(base).unwrap();

        let fav_vals = Values::from([
            ("upscaler".into(), "fsr".into()),
            ("upscaler_mode".into(), "balanced".into()),
            ("draw_scale".into(), "70%".into()),
            ("frame_rate".into(), "40".into()),
        ]);
        settings::save(&data_dir, &fav_vals).unwrap();
        let parsed_fav = settings::parse(&fs::read_to_string(settings::path(&data_dir)).unwrap());

        let summary = pin_current_as_favorite(
            base,
            &cfg,
            &parsed_fav,
            Some("My Sweet Spot".into()),
            None,
        )
        .expect("pin favorite");
        assert!(summary.matches_current);
        assert_eq!(summary.diff_count_from_current, 0);

        // Simulate switching to a lower experimental trial + enabling v1.5.0 drawn quick launch
        cfg.launch.background_cleaner = true;
        cfg.launch.preload_no_depth_mode = "drawn".into();
        let trial_vals = Values::from([
            ("upscaler".into(), "fsr".into()),
            ("upscaler_mode".into(), "performance".into()),
            ("draw_scale".into(), "50%".into()),
            ("frame_rate".into(), "30".into()),
        ]);
        settings::save(&data_dir, &trial_vals).unwrap();
        let parsed_trial = settings::parse(&fs::read_to_string(settings::path(&data_dir)).unwrap());

        let loaded = load_favorite(base).expect("favorite persisted");
        assert!(!favorite_matches_current(&loaded, &cfg, &parsed_trial));

        // Restoring ★ Favorite must restore balanced/70%/40 while KEEPING background_cleaner & drawn!
        let restored = restore_favorite(base, &cfg, &parsed_trial).expect("restore favorite");
        assert_eq!(restored.values.get("upscaler_mode").map(String::as_str), Some("balanced"));
        assert_eq!(restored.values.get("draw_scale").map(String::as_str), Some("70%"));
        assert_eq!(restored.values.get("frame_rate").map(String::as_str), Some("40"));
        assert!(restored.config.launch.background_cleaner);
        assert_eq!(restored.config.launch.preload_no_depth_mode, "drawn");
        assert!(restored.can_undo);
    }
}
