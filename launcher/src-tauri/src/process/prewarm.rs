//! v1.5.0 Silent Background Shader Pre-Warming (`BackgroundPreWarm`).
//!
//! Runs `blackwall.exe prepare-shaders --mode <balanced|fast|full>` quietly at
//! `BELOW_NORMAL_PRIORITY_CLASS` while the launcher is idle (settings/catalog
//! browsing) ONLY when opted in (`config.launch.background_pre_warm == true`)
//! and ONLY when the cache actually needs warming. Resumable via `journal.rs`,
//! and yields cleanly (`< 250ms`) the instant the user clicks Play, starts
//! foreground Prepare Shaders, or closes the launcher.

use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::Child,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use anyhow::Result;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::config::Config;

use super::{Kind, LaunchContext, configure_for_vendor, planned, preparation, runtime_dir};

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreWarmStatus {
    pub active: bool,
    pub cache_warm: bool,
    pub mode: String,
    pub done: Option<u64>,
    pub total: Option<u64>,
    pub detail: String,
}

#[derive(Clone, Default)]
pub struct BackgroundPreWarm {
    inner: Arc<Mutex<PreWarmInner>>,
    stop_flag: Arc<AtomicBool>,
}

#[derive(Default)]
struct PreWarmInner {
    child: Option<Child>,
    status: PreWarmStatus,
}

/// Fast O(1) check of whether the shader/pipeline cache already has warmed
/// pipeline fingerprints or compiled pipeline blobs.
///
/// The engine writes pipeline blobs into `<cache_dir>/pipelines/blobs/` (and
/// `blobs-<host>/` under vkd3d) alongside `created-*.bin` / `warmed-pipelines-v1-*.bin`,
/// so we inspect both `<cache_dir>/pipelines/` and `<cache_dir>/` itself.
pub fn cache_looks_warm(cache_dir: &Path) -> bool {
    if cache_dir.as_os_str().is_empty() || !cache_dir.is_dir() {
        return false;
    }
    let candidates = [cache_dir.join("pipelines"), cache_dir.to_path_buf()];
    for root in &candidates {
        if !root.is_dir() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(root) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if (name.starts_with("warmed-pipelines-v1-") || name.starts_with("created-"))
                        && name.ends_with(".bin")
                    {
                        return true;
                    }
                    if (name == "blobs" || name.starts_with("blobs-"))
                        && entry.file_type().is_ok_and(|t| t.is_dir())
                        && dir_has_at_least_subdirs(&entry.path(), 16)
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn dir_has_at_least_subdirs(dir: &Path, min_subdirs: usize) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut subdirs = 0usize;
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            subdirs += 1;
            if subdirs >= min_subdirs {
                return true;
            }
        }
    }
    false
}

impl BackgroundPreWarm {
    pub fn status(&self, cache_dir: &Path) -> PreWarmStatus {
        let mut st = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status
            .clone();
        if !st.active {
            st.cache_warm = cache_looks_warm(cache_dir);
        }
        st
    }

    /// Stops any active background pre-warm cleanly so `Play`, foreground
    /// `Prepare Shaders`, or launcher shutdown never contend with it.
    pub fn stop(&self, app: Option<&AppHandle>) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let child_to_kill = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let child = inner.child.take();
            if inner.status.active {
                inner.status.active = false;
                inner.status.detail = "Paused".into();
                if let Some(app) = app {
                    let _ = app.emit("bg-prewarm-status", &inner.status);
                }
            }
            child
        };
        if let Some(mut child) = child_to_kill {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Starts silent low-priority background shader preparation if opted in,
    /// idle, and the cache is not yet warm (or when `force == true`).
    pub fn start(&self, app: AppHandle, mut config: Config, force: bool) -> Result<PreWarmStatus> {
        let cache_dir = config.paths.cache_dir.clone();
        if !force && cache_looks_warm(&cache_dir) {
            let st = PreWarmStatus {
                active: false,
                cache_warm: true,
                mode: config.launch.prepare_mode.clone(),
                done: None,
                total: None,
                detail: "Cache already warm".into(),
            };
            {
                let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                inner.status = st.clone();
            }
            let _ = app.emit("bg-prewarm-status", &st);
            return Ok(st);
        }

        // Prevent duplicate background runs.
        {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.status.active {
                return Ok(inner.status.clone());
            }
        }

        config.validate()?;
        let ctx = LaunchContext::new(&mut config, Kind::Shaders)?;
        let root = runtime_dir(&config.paths.larp_exe)?;
        let vendor = crate::hardware::detect().vendor_id;
        let _ = configure_for_vendor(&mut config, Kind::Shaders, vendor)?;
        let mut cmd = planned(&ctx, &config, &root, Kind::Shaders, false)?;

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        }

        self.stop_flag.store(false, Ordering::SeqCst);
        let mut child = cmd.spawn()?;
        let stdout = child.stdout.take();
        let mode = config.launch.prepare_mode.clone();

        let initial = PreWarmStatus {
            active: true,
            cache_warm: false,
            mode: mode.clone(),
            done: Some(0),
            total: None,
            detail: "Scanning shaders quietly in background…".into(),
        };
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.child = Some(child);
            inner.status = initial.clone();
        }
        let _ = app.emit("bg-prewarm-status", &initial);

        let handle = self.clone();
        let stop_flag = self.stop_flag.clone();
        thread::spawn(move || {
            if let Some(out) = stdout {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    if stop_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Some((done, total)) = preparation::progress(&line) {
                        let mut inner = handle.inner.lock().unwrap_or_else(|e| e.into_inner());
                        if !inner.status.active {
                            break;
                        }
                        inner.status.done = Some(done);
                        inner.status.total = Some(total);
                        inner.status.detail = format!("{done}/{total}");
                        let _ = app.emit("bg-prewarm-status", &inner.status);
                    }
                }
            }
            // Wait for child exit cleanly if not already killed by stop().
            loop {
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                let exited = {
                    let mut inner = handle.inner.lock().unwrap_or_else(|e| e.into_inner());
                    match inner.child.as_mut() {
                        Some(child) => match child.try_wait() {
                            Ok(Some(status)) => {
                                inner.child = None;
                                Some(status.success())
                            }
                            Ok(None) => None,
                            Err(_) => {
                                inner.child = None;
                                Some(false)
                            }
                        },
                        None => Some(false),
                    }
                };
                if let Some(ok) = exited {
                    let mut inner = handle.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.status.active = false;
                    inner.status.cache_warm = ok || cache_looks_warm(&cache_dir);
                    inner.status.detail = if ok {
                        "Background pre-warm complete".into()
                    } else {
                        "Stopped".into()
                    };
                    let _ = app.emit("bg-prewarm-status", &inner.status);
                    break;
                }
                thread::sleep(Duration::from_millis(150));
            }
        });

        Ok(initial)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_looks_warm_detects_warmed_fingerprints_and_cold_dirs() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!cache_looks_warm(dir.path()));
        std::fs::write(dir.path().join("warmed-pipelines-v1-abcd.bin"), b"ok").unwrap();
        assert!(cache_looks_warm(dir.path()));
    }

    #[test]
    fn cache_looks_warm_detects_pipelines_subdir_blobs_and_manifests() {
        let dir = tempfile::tempdir().unwrap();
        let blobs = dir.path().join("pipelines").join("blobs");
        std::fs::create_dir_all(&blobs).unwrap();
        assert!(!cache_looks_warm(dir.path()));
        for i in 0..16 {
            std::fs::create_dir_all(blobs.join(format!("{i:02x}"))).unwrap();
        }
        assert!(cache_looks_warm(dir.path()));

        let dir2 = tempfile::tempdir().unwrap();
        let pipes = dir2.path().join("pipelines");
        std::fs::create_dir_all(&pipes).unwrap();
        std::fs::write(pipes.join("warmed-pipelines-v1-9999.bin"), b"ok").unwrap();
        assert!(cache_looks_warm(dir2.path()));
    }
}
