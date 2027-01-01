//! M4: Local Session Store (keeps last N sessions, default 20, clearable on demand).

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::settings;

use super::contracts::{Finding, PlanProposal, SessionMetrics};

#[allow(dead_code)]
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

/// Marks a recorded session's recommendation as dismissed by the user.
pub fn mark_session_dismissed(base: &Path, session_id: &str) -> Result<Option<SessionRecord>> {
    let mut list = load_sessions(base);
    let mut matched = None;
    for s in &mut list {
        if s.id == session_id {
            s.dismissed = true;
            matched = Some(s.clone());
            break;
        }
    }
    if matched.is_some() {
        let dir = base.join("assistant");
        fs::create_dir_all(&dir)?;
        let bytes = serde_json::to_vec_pretty(&list)?;
        settings::atomic_write(&sessions_path(base), &bytes)?;
    }
    Ok(matched)
}

/// Privacy kill-switch: deletes all assistant state (sessions, undo stack, audit log, favorite).
pub fn clear_all_assistant_data(base: &Path) -> Result<()> {
    let dir = base.join("assistant");
    for file in ["sessions.json", "undo-stack.json", "audit-log.json", "favorite.json"] {
        let p = dir.join(file);
        if p.exists() {
            let _ = fs::remove_file(p);
        }
    }
    Ok(())
}

/// Deterministically identifies the highest-performing non-crashed gameplay session
/// in the local history (balanced across Median FPS, Avg FPS, 1% Low stability, and low stalls).
pub fn best_recorded_session_id(sessions: &[SessionRecord]) -> Option<String> {
    let mut best: Option<(f32, u64, &str)> = None;
    for s in sessions {
        let m = &s.metrics;
        if m.crashed || m.gameplay_windows < 5 {
            continue;
        }
        let Some(p50) = m.p50_fps.or(m.avg_fps) else {
            continue;
        };
        let avg = m.avg_fps.unwrap_or(p50);
        let p1 = m.p1_low_fps.unwrap_or(p50 * 0.5);
        let stall_penalty = (m.pipeline_stalls as f32 * 0.015).min(3.0);
        let ram_penalty = if m.max_vram_pressure > 0 { 2.0 } else { 0.0 };
        let score = (p50 * 0.50) + (avg * 0.30) + (p1 * 0.20) - stall_penalty - ram_penalty;
        let better = match best {
            None => true,
            Some((best_score, best_ended, _)) => {
                score > best_score + 0.05
                    || ((score - best_score).abs() <= 0.05 && s.ended_at > best_ended)
            }
        };
        if better {
            best = Some((score, s.ended_at, s.id.as_str()));
        }
    }
    best.map(|(_, _, id)| id.to_owned())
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
