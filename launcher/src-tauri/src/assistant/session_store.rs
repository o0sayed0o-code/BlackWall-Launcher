//! M4: Local Session Store (keeps last N sessions, default 20, clearable on demand).

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::settings;

use super::contracts::{Finding, PlanProposal, SessionMetrics};

pub const DEFAULT_MAX_SESSIONS: usize = 20;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub id: String,
    pub started_at: u64,
    pub ended_at: u64,
    pub duration_secs: u64,
    pub live_monitored: bool,
    pub analysis_mode: String,
    pub metrics: SessionMetrics,
    pub findings: Vec<Finding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommended_plan: Option<PlanProposal>,
    #[serde(default)]
    pub dismissed: bool,
    /// Name of the active launcher profile during this session (`v1.3.2+`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile: Option<String>,
}

fn sessions_path(base: &Path) -> PathBuf {
    base.join("assistant").join("sessions.json")
}

pub fn load_sessions(base: &Path) -> Vec<SessionRecord> {
    fs::read_to_string(sessions_path(base))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save_session(base: &Path, record: SessionRecord, max_sessions: usize) -> Result<Vec<SessionRecord>> {
    let dir = base.join("assistant");
    fs::create_dir_all(&dir)?;
    let cap = max_sessions.clamp(1, 50);
    let mut list = load_sessions(base);
    list.push(record);
    if list.len() > cap {
        let excess = list.len() - cap;
        list.drain(0..excess);
    }
    let bytes = serde_json::to_vec_pretty(&list)?;
    settings::atomic_write(&sessions_path(base), &bytes)?;
    Ok(list)
}

pub fn clear_sessions(base: &Path) -> Result<()> {
    let p = sessions_path(base);
    if p.exists() {
        fs::remove_file(p)?;
    }
    Ok(())
}

/// Privacy kill-switch: deletes all assistant state (sessions, undo stack, audit log).
pub fn clear_all_assistant_data(base: &Path) -> Result<()> {
    let dir = base.join("assistant");
    for file in ["sessions.json", "undo-stack.json", "audit-log.json"] {
        let p = dir.join(file);
        if p.exists() {
            let _ = fs::remove_file(p);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_store_enforces_20_session_retention_and_clear() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..25 {
            let rec = SessionRecord {
                id: format!("sess-{i}"),
                started_at: 1000 + i,
                ended_at: 1100 + i,
                duration_secs: 100,
                live_monitored: true,
                analysis_mode: "live_and_post".into(),
                metrics: SessionMetrics::default(),
                findings: vec![],
                recommended_plan: None,
                dismissed: false,
                active_profile: Some("Default".into()),
            };
            save_session(tmp.path(), rec, DEFAULT_MAX_SESSIONS).unwrap();
        }
        let loaded = load_sessions(tmp.path());
        assert_eq!(loaded.len(), 20);
        assert_eq!(loaded[0].id, "sess-5");
        assert_eq!(loaded[19].id, "sess-24");

        clear_sessions(tmp.path()).unwrap();
        assert!(load_sessions(tmp.path()).is_empty());
    }
}
