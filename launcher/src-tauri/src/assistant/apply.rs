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
    contracts::{Goal, RuntimeCaps, SettingChange},
    profile::classify_device,
    validator::validate_changes,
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

fn assistant_dir(base: &Path) -> PathBuf {
    base.join("assistant")
}

fn undo_path(base: &Path) -> PathBuf {
    assistant_dir(base).join("undo-stack.json")
}

fn audit_path(base: &Path) -> PathBuf {
    assistant_dir(base).join("audit-log.json")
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
}
