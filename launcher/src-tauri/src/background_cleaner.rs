//! v1.5.0 Safe Opt-In Background App Cleaner, Pre-Launch RAM Headroom Advisor,
//! WebView2 Working Set Trimmer, Play-Session Respawn Guard, and Optional Auto-Restore.
//!
//! Safety invariants (NON-NEGOTIABLE):
//! - NEVER closes Windows system, shell, security, audio, GPU driver, handheld
//!   controller/TDP utility, or Black Wall processes (enforced via an immutable
//!   fail-closed allowlist in Rust — even if a caller passes a system process name).
//! - Always attempts graceful shutdown (`WM_CLOSE`) first before terminating
//!   lingering helper processes of user-approved heavy background apps.
//! - 100% opt-in; never runs unless explicitly enabled or triggered by the user.

use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

/// Recommended minimum free physical RAM before launch so Black Wall keeps
/// >= 3 pipeline startup workers and avoids throttling to `workers=1`.
pub const RECOMMENDED_MIN_FREE_RAM_MB: u64 = 4500;

/// Live Windows physical & commit memory snapshot.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RamHeadroom {
    pub total_phys_mb: u64,
    pub avail_phys_mb: u64,
    pub total_commit_mb: u64,
    pub avail_commit_mb: u64,
    pub recommended_min_mb: u64,
    pub low_headroom: bool,
    pub shared_memory_device: bool,
}

/// One grouped user-level background application detected running on the PC.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundAppGroup {
    pub exe_name: String,
    pub display_name: String,
    pub category: String,
    pub process_count: usize,
    pub ram_mb: u64,
    pub exe_path: Option<String>,
    pub selected_by_default: bool,
    pub excluded: bool,
}

/// Complete scan snapshot returned to the UI & AI Assistant.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundScan {
    pub ram: RamHeadroom,
    pub apps: Vec<BackgroundAppGroup>,
    pub total_recoverable_mb: u64,
    pub last_closed_count: usize,
}

/// Summary returned after cleaning selected background applications.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanReport {
    pub closed_apps: Vec<String>,
    pub closed_pids: usize,
    pub skipped_protected: Vec<String>,
    pub avail_before_mb: u64,
    pub avail_after_mb: u64,
    pub freed_mb: u64,
    pub launcher_trimmed: bool,
    pub restorable_count: usize,
}

struct KnownApp {
    exe: &'static str,
    display: &'static str,
    category: &'static str,
    default_selected: bool,
}

/// Known safe-to-close heavy background applications (browsers, chat, media,
/// non-controller store/cloud helpers). Handheld/controller utilities and
/// Windows/GPU/AV services are NEVER in this list AND are double-blocked by
/// [`is_protected_process`].
const KNOWN_CLOSEABLE_APPS: &[KnownApp] = &[
    // Browsers (biggest RAM consumers on 16 GB devices)
    KnownApp { exe: "chrome.exe", display: "Google Chrome", category: "browser", default_selected: true },
    KnownApp { exe: "msedge.exe", display: "Microsoft Edge", category: "browser", default_selected: true },
    KnownApp { exe: "firefox.exe", display: "Mozilla Firefox", category: "browser", default_selected: true },
    KnownApp { exe: "brave.exe", display: "Brave Browser", category: "browser", default_selected: true },
    KnownApp { exe: "opera.exe", display: "Opera Browser", category: "browser", default_selected: true },
    KnownApp { exe: "opera_gx.exe", display: "Opera GX", category: "browser", default_selected: true },
    KnownApp { exe: "vivaldi.exe", display: "Vivaldi Browser", category: "browser", default_selected: true },
    KnownApp { exe: "arc.exe", display: "Arc Browser", category: "browser", default_selected: true },
    KnownApp { exe: "waterfox.exe", display: "Waterfox", category: "browser", default_selected: true },
    // Chat & Social
    KnownApp { exe: "discord.exe", display: "Discord", category: "chat", default_selected: true },
    KnownApp { exe: "discordptb.exe", display: "Discord PTB", category: "chat", default_selected: true },
    KnownApp { exe: "discordcanary.exe", display: "Discord Canary", category: "chat", default_selected: true },
    KnownApp { exe: "telegram.exe", display: "Telegram", category: "chat", default_selected: true },
    KnownApp { exe: "whatsapp.exe", display: "WhatsApp", category: "chat", default_selected: true },
    KnownApp { exe: "ms-teams.exe", display: "Microsoft Teams", category: "chat", default_selected: true },
    KnownApp { exe: "teams.exe", display: "Microsoft Teams", category: "chat", default_selected: true },
    KnownApp { exe: "slack.exe", display: "Slack", category: "chat", default_selected: true },
    KnownApp { exe: "zoom.exe", display: "Zoom", category: "chat", default_selected: false },
    // Media & Recording
    KnownApp { exe: "spotify.exe", display: "Spotify", category: "media", default_selected: true },
    KnownApp { exe: "applemusic.exe", display: "Apple Music", category: "media", default_selected: true },
    KnownApp { exe: "itunes.exe", display: "iTunes", category: "media", default_selected: false },
    KnownApp { exe: "vlc.exe", display: "VLC Media Player", category: "media", default_selected: false },
    KnownApp { exe: "obs64.exe", display: "OBS Studio", category: "media", default_selected: false },
    // Cloud Sync & Extra Game Launchers (never Steam/controller daemons or OS Cloud Files filters!)
    // NOTE: `onedrive.exe` and `googledrivefs.exe` hook Windows Cloud Files (`cldflt.sys`) and
    // Shell Known Folders; they are permanently protected in `PROTECTED_EXACT` below.
    KnownApp { exe: "dropbox.exe", display: "Dropbox", category: "cloud", default_selected: false },
    KnownApp { exe: "epicgameslauncher.exe", display: "Epic Games Launcher", category: "store", default_selected: true },
    KnownApp { exe: "epicwebhelper.exe", display: "Epic Web Helper", category: "store", default_selected: true },
    KnownApp { exe: "battle.net.exe", display: "Battle.net", category: "store", default_selected: true },
    KnownApp { exe: "eadesktop.exe", display: "EA App", category: "store", default_selected: true },
    KnownApp { exe: "upc.exe", display: "Ubisoft Connect", category: "store", default_selected: true },
    KnownApp { exe: "galaxyclient.exe", display: "GOG Galaxy", category: "store", default_selected: true },
    KnownApp { exe: "overwolf.exe", display: "Overwolf", category: "overlay", default_selected: true },
    KnownApp { exe: "wallpaper32.exe", display: "Wallpaper Engine", category: "desktop", default_selected: true },
    KnownApp { exe: "wallpaper64.exe", display: "Wallpaper Engine (64-bit)", category: "desktop", default_selected: true },
    KnownApp { exe: "widgets.exe", display: "Windows Widgets", category: "desktop", default_selected: true },
    KnownApp { exe: "phoneexperiencehost.exe", display: "Phone Link", category: "desktop", default_selected: true },
];

/// Immutable fail-closed list of system, security, driver, audio, handheld,
/// controller, and Black Wall executables that may NEVER be terminated.
const PROTECTED_EXACT: &[&str] = &[
    "system",
    "system idle process",
    "registry",
    "memory compression",
    "ntoskrnl.exe",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "ctfmon.exe",
    "conhost.exe",
    "taskhostw.exe",
    "runtimebroker.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "textinputhost.exe",
    "dllhost.exe",
    "audiodg.exe",
    "spoolsv.exe",
    "wudfhost.exe",
    "dashost.exe",
    "wlanext.exe",
    "werfault.exe",
    "smartscreen.exe",
    "securityhealthservice.exe",
    "securityhealthsystray.exe",
    "msmpeng.exe",
    "mpdefendercoreservice.exe",
    "nissrv.exe",
    // Cloud Files mini-filter (`cldflt.sys`) & Shell Known Folder sync agents
    // (force-closing these destabilizes Windows file/shell handles & causes launch crashes)
    "onedrive.exe",
    "onedrivestandaloneupdater.exe",
    "filecoauth.exe",
    "googledrivefs.exe",
    "dropboxupdate.exe",
    // GPU Drivers & Vendor Software
    "radeonsoftware.exe",
    "amdrsserv.exe",
    "amdow.exe",
    "amddvr.exe",
    "cncmd.exe",
    "atiesrxx.exe",
    "atieclxx.exe",
    "nvcontainer.exe",
    "nvdisplay.container.exe",
    "nvoawrappercache.exe",
    "nvidia share.exe",
    "igfxem.exe",
    "igfxtray.exe",
    // Handheld, Controller, Fan & TDP Utilities (Legion Go / ROG Ally / Steam Deck)
    "legionspace.exe",
    "lenovovantage.exe",
    "imcontroller.exe",
    "armourycrate.exe",
    "armourycrate.usersessionhelper.exe",
    "handheldcompanion.exe",
    "ds4windows.exe",
    "hidhideclient.exe",
    "rewasd.exe",
    "steam.exe",
    "steamservice.exe",
    "steamwebhelper.exe",
    "xboxpcapp.exe",
    "gamingservices.exe",
    "gamingservicesnet.exe",
    "rtss.exe",
    "msiafterburner.exe",
    // Black Wall & Local AI Sidecar (unloaded separately via SidecarGovernor)
    "blackwall.exe",
    "blackwall-launcher.exe",
    "larp.exe",
    "llama-server.exe",
    "msedgewebview2.exe",
    "powershell.exe",
    "cmd.exe",
    "windowsterminal.exe",
];

const PROTECTED_PREFIXES: &[&str] = &[
    "amd",
    "ati",
    "nv",
    "nvidia",
    "igfx",
    "intel",
    "realtek",
    "nahimic",
    "dolby",
    "lenovo",
    "legion",
    "asus",
    "armoury",
    "windows",
    "microsoft.security",
];

/// Returns `true` if `exe_name` is protected and MUST NEVER be closed or killed.
pub fn is_protected_process(exe_name: &str) -> bool {
    let lower = exe_name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    if PROTECTED_EXACT.contains(&lower.as_str()) {
        return true;
    }
    // Allow explicit entries in KNOWN_CLOSEABLE_APPS even if a prefix overlaps
    // (e.g. none currently overlap, but double-checked below).
    if KNOWN_CLOSEABLE_APPS.iter().any(|k| k.exe == lower) {
        return false;
    }
    PROTECTED_PREFIXES.iter().any(|p| lower.starts_with(p))
}

/// Strictly validates whether an executable name is permitted to be closed by
/// the Background App Cleaner (must be in the known-safe user apps catalog AND
/// not protected).
pub fn is_allowed_clean_target(exe_name: &str) -> bool {
    let lower = exe_name.trim().to_ascii_lowercase();
    !is_protected_process(&lower) && KNOWN_CLOSEABLE_APPS.iter().any(|k| k.exe == lower)
}

/// Shared state holding the list of apps closed in the latest session (for
/// optional Restore After Play and the Play-Session Respawn Guard).
#[derive(Clone, Default)]
pub struct CleanerState {
    restorable: Arc<Mutex<Vec<(String, PathBuf)>>>,
    /// Only the exact executables the user approved and closed in THIS launch.
    last_cleaned_exes: Arc<Mutex<Vec<String>>>,
    guard_stop: Arc<AtomicBool>,
}

impl CleanerState {
    pub fn restorable_count(&self) -> usize {
        self.restorable.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn guard_targets(&self) -> Vec<String> {
        self.last_cleaned_exes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn record_cleaned_exes(&self, exes: &[String]) {
        let mut guard = self
            .last_cleaned_exes
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.clear();
        for exe in exes {
            let lower = exe.trim().to_ascii_lowercase();
            if is_allowed_clean_target(&lower) && !guard.contains(&lower) {
                guard.push(lower);
            }
        }
    }

    pub fn clear_guard_targets(&self) {
        self.last_cleaned_exes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    pub fn stop_guard(&self) {
        self.guard_stop.store(true, Ordering::SeqCst);
    }

    pub fn start_guard(&self, watched_exes: Vec<String>) {
        self.guard_stop.store(true, Ordering::SeqCst);
        let safe_exes: Vec<String> = watched_exes
            .into_iter()
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| is_allowed_clean_target(s))
            .collect();
        if safe_exes.is_empty() {
            return;
        }
        self.guard_stop.store(false, Ordering::SeqCst);
        let flag = self.guard_stop.clone();
        thread::spawn(move || {
            for _ in 0..7200 {
                // Max ~8 hours safety ceiling
                for _ in 0..20 {
                    if flag.load(Ordering::SeqCst) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(200));
                }
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                // Always send graceful WM_CLOSE first even in guard mode.
                let _ = close_exe_list_internal(&safe_exes, true);
            }
        });
    }

    pub fn record_restorable(&self, entries: Vec<(String, PathBuf)>) {
        if entries.is_empty() {
            return;
        }
        let mut guard = self.restorable.lock().unwrap_or_else(|e| e.into_inner());
        let mut seen: HashSet<String> = guard.iter().map(|(e, _)| e.to_ascii_lowercase()).collect();
        for (exe, path) in entries {
            let key = exe.to_ascii_lowercase();
            if seen.insert(key) && path.is_file() {
                guard.push((exe, path));
            }
        }
    }

    pub fn restore_closed_apps(&self) -> Vec<String> {
        let items = {
            let mut guard = self.restorable.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *guard)
        };
        let mut launched = Vec::new();
        for (exe, path) in items {
            if !path.is_file() {
                continue;
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const DETACHED_PROCESS: u32 = 0x0000_0008;
                if std::process::Command::new(&path)
                    .creation_flags(DETACHED_PROCESS)
                    .spawn()
                    .is_ok()
                {
                    launched.push(exe);
                }
            }
        }
        launched
    }
}

/// Reads live Windows physical & commit memory headroom.
pub fn ram_headroom() -> RamHeadroom {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `mem` is properly initialized with its struct size.
        if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() {
            let total_phys_mb = mem.ullTotalPhys >> 20;
            let avail_phys_mb = mem.ullAvailPhys >> 20;
            let total_commit_mb = mem.ullTotalPageFile >> 20;
            let avail_commit_mb = mem.ullAvailPageFile >> 20;
            let shared_memory_device = total_phys_mb > 0 && total_phys_mb <= 17_000;
            let low_headroom = avail_phys_mb < RECOMMENDED_MIN_FREE_RAM_MB;
            return RamHeadroom {
                total_phys_mb,
                avail_phys_mb,
                total_commit_mb,
                avail_commit_mb,
                recommended_min_mb: RECOMMENDED_MIN_FREE_RAM_MB,
                low_headroom,
                shared_memory_device,
            };
        }
    }
    RamHeadroom {
        recommended_min_mb: RECOMMENDED_MIN_FREE_RAM_MB,
        ..Default::default()
    }
}

/// Trims Black Wall Launcher's own working set (and its direct WebView2 child
/// processes) right before launching GTA VI, freeing ~150–350 MB of physical RAM
/// cleanly without closing the launcher.
pub fn trim_launcher_working_set() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };
        use windows::Win32::System::Threading::{
            GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
        };

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn K32EmptyWorkingSet(hprocess: *mut core::ffi::c_void) -> i32;
        }

        let mut trimmed = false;
        // SAFETY: trimming our own process working set is always valid.
        unsafe {
            let cur = GetCurrentProcess();
            if K32EmptyWorkingSet(cur.0) != 0 {
                trimmed = true;
            }
        }

        // Also trim direct WebView2 children owned by this launcher PID.
        let my_pid = std::process::id();
        // SAFETY: standard Win32 Toolhelp32 snapshot iteration.
        unsafe {
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut entry = PROCESSENTRY32W {
                    dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                    ..Default::default()
                };
                if Process32FirstW(snap, &mut entry).is_ok() {
                    loop {
                        if entry.th32ParentProcessID == my_pid {
                            let name = utf16_z_to_string(&entry.szExeFile).to_ascii_lowercase();
                            if name == "msedgewebview2.exe"
                                && let Ok(h) = OpenProcess(
                                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                                    false,
                                    entry.th32ProcessID,
                                )
                            {
                                let _ = K32EmptyWorkingSet(h.0);
                                let _ = CloseHandle(h);
                                trimmed = true;
                            }
                        }
                        if Process32NextW(snap, &mut entry).is_err() {
                            break;
                        }
                    }
                }
                let _ = CloseHandle(snap);
            }
        }
        return trimmed;
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Scans running processes and returns ONLY safe-to-close user background apps
/// grouped by executable with exact RAM consumption in MiB.
pub fn scan_background_apps(exclusions: &[String], state: &CleanerState) -> BackgroundScan {
    let ram = ram_headroom();
    let excluded_set: HashSet<String> = exclusions
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();

    let mut apps = Vec::new();
    #[cfg(windows)]
    {
        let raw = enumerate_processes_windows();
        let mut grouped: BTreeMap<String, (usize, u64, Option<String>)> = BTreeMap::new();
        for p in raw {
            let lower = p.exe_name.to_ascii_lowercase();
            if !is_allowed_clean_target(&lower) {
                continue;
            }
            let entry = grouped.entry(lower).or_insert((0, 0, None));
            entry.0 += 1;
            entry.1 = entry.1.saturating_add(p.working_set_bytes);
            if entry.2.is_none() && p.exe_path.is_some() {
                entry.2 = p.exe_path;
            }
        }
        for (exe_lower, (count, bytes, path)) in grouped {
            let Some(meta) = KNOWN_CLOSEABLE_APPS.iter().find(|k| k.exe == exe_lower) else {
                continue;
            };
            let ram_mb = (bytes >> 20).max(1);
            let excluded = excluded_set.contains(&exe_lower);
            apps.push(BackgroundAppGroup {
                exe_name: meta.exe.to_owned(),
                display_name: meta.display.to_owned(),
                category: meta.category.to_owned(),
                process_count: count,
                ram_mb,
                exe_path: path,
                selected_by_default: meta.default_selected && !excluded,
                excluded,
            });
        }
        apps.sort_by(|a, b| b.ram_mb.cmp(&a.ram_mb).then_with(|| a.display_name.cmp(&b.display_name)));
    }

    let total_recoverable_mb = apps
        .iter()
        .filter(|a| !a.excluded)
        .map(|a| a.ram_mb)
        .sum();

    BackgroundScan {
        ram,
        apps,
        total_recoverable_mb,
        last_closed_count: state.restorable_count(),
    }
}

/// Closes the user-approved background applications cleanly (`WM_CLOSE` first,
/// then helper cleanup), trims Black Wall's working set, records executable
/// paths for optional post-game restore, and returns exact RAM freed.
pub fn clean_background_apps(
    requested_exes: &[String],
    exclusions: &[String],
    state: &CleanerState,
) -> CleanReport {
    let before = ram_headroom().avail_phys_mb;
    let excluded_set: HashSet<String> = exclusions
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();

    let mut approved = Vec::new();
    let mut skipped_protected = Vec::new();
    for raw in requested_exes {
        let lower = raw.trim().to_ascii_lowercase();
        if lower.is_empty() || excluded_set.contains(&lower) {
            continue;
        }
        if is_allowed_clean_target(&lower) {
            if !approved.contains(&lower) {
                approved.push(lower);
            }
        } else {
            skipped_protected.push(raw.clone());
        }
    }

    let (closed_apps, closed_pids, restorable) = close_exe_list_internal(&approved, true);
    state.record_cleaned_exes(&closed_apps);
    state.record_restorable(restorable);
    let launcher_trimmed = trim_launcher_working_set();

    // Give Windows a brief beat to reclaim freed pages so the post-clean reading is accurate.
    if closed_pids > 0 || launcher_trimmed {
        thread::sleep(Duration::from_millis(250));
    }
    let after = ram_headroom().avail_phys_mb;
    let freed_mb = after.saturating_sub(before);

    CleanReport {
        closed_apps,
        closed_pids,
        skipped_protected,
        avail_before_mb: before,
        avail_after_mb: after,
        freed_mb,
        launcher_trimmed,
        restorable_count: state.restorable_count(),
    }
}

#[cfg(windows)]
struct ProcInfo {
    pid: u32,
    exe_name: String,
    working_set_bytes: u64,
    exe_path: Option<String>,
}

#[cfg(windows)]
fn utf16_z_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[cfg(windows)]
fn enumerate_processes_windows() -> Vec<ProcInfo> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };

    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            ppsmemcounters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    let my_pid = std::process::id();
    let mut out = Vec::new();
    // SAFETY: standard Win32 Toolhelp32 snapshot & read-only process metadata queries.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid > 4 && pid != my_pid {
                    let exe_name = utf16_z_to_string(&entry.szExeFile);
                    let mut working_set_bytes = 0u64;
                    let mut exe_path = None;
                    if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                        let mut counters = ProcessMemoryCounters {
                            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
                            ..Default::default()
                        };
                        if K32GetProcessMemoryInfo(h.0, &mut counters, counters.cb) != 0 {
                            working_set_bytes = counters.working_set_size as u64;
                        }
                        let mut path_buf = vec![0u16; 512];
                        let mut size = path_buf.len() as u32;
                        if QueryFullProcessImageNameW(
                            h,
                            PROCESS_NAME_FORMAT(0),
                            windows::core::PWSTR(path_buf.as_mut_ptr()),
                            &mut size,
                        )
                        .is_ok()
                            && size > 0
                        {
                            exe_path = Some(String::from_utf16_lossy(&path_buf[..size as usize]));
                        }
                        let _ = CloseHandle(h);
                    }
                    out.push(ProcInfo {
                        pid,
                        exe_name,
                        working_set_bytes,
                        exe_path,
                    });
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

#[cfg(windows)]
fn post_wm_close_to_pids(pids: &HashSet<u32>) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
    };

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        // SAFETY: `lparam` points to the live `HashSet<u32>` for the duration of `EnumWindows`.
        let targets = unsafe { &*(lparam.0 as *const HashSet<u32>) };
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if targets.contains(&pid) {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        windows::core::BOOL(1)
    }

    if pids.is_empty() {
        return;
    }
    // SAFETY: `pids` stays alive and immutable across the synchronous `EnumWindows` call.
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM((pids as *const HashSet<u32>) as isize));
    }
}

fn close_exe_list_internal(
    approved_lower: &[String],
    graceful_wait: bool,
) -> (Vec<String>, usize, Vec<(String, PathBuf)>) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess,
            WaitForSingleObject,
        };

        if approved_lower.is_empty() {
            return (Vec::new(), 0, Vec::new());
        }
        let wanted: HashSet<&str> = approved_lower
            .iter()
            .map(String::as_str)
            .filter(|s| is_allowed_clean_target(s))
            .collect();
        if wanted.is_empty() {
            return (Vec::new(), 0, Vec::new());
        }

        let procs = enumerate_processes_windows();
        let mut target_pids = HashSet::new();
        let mut closed_app_set: HashSet<String> = HashSet::new();
        let mut restorable: Vec<(String, PathBuf)> = Vec::new();
        let mut restorable_seen: HashSet<String> = HashSet::new();

        for p in procs {
            let lower = p.exe_name.to_ascii_lowercase();
            if !wanted.contains(lower.as_str()) {
                continue;
            }
            target_pids.insert(p.pid);
            closed_app_set.insert(lower.clone());
            if let Some(path) = p.exe_path
                && restorable_seen.insert(lower.clone())
            {
                restorable.push((lower, PathBuf::from(path)));
            }
        }
        if target_pids.is_empty() {
            return (Vec::new(), 0, Vec::new());
        }

        // Step 1: Graceful WM_CLOSE so browsers/chat apps save session state cleanly.
        post_wm_close_to_pids(&target_pids);
        if graceful_wait {
            thread::sleep(Duration::from_millis(1200));
        }

        // Step 2: Clean up any remaining helper/renderer processes of ONLY those approved apps.
        let mut closed_pids = 0usize;
        for pid in &target_pids {
            // SAFETY: only PIDs verified against `is_allowed_clean_target` are targeted.
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, *pid) {
                    let wait = WaitForSingleObject(h, 0);
                    if wait.0 == 0 {
                        // Already exited cleanly from WM_CLOSE!
                        closed_pids += 1;
                    } else if TerminateProcess(h, 0).is_ok() {
                        let _ = WaitForSingleObject(h, 500);
                        closed_pids += 1;
                    }
                    let _ = CloseHandle(h);
                } else {
                    // Process already exited after WM_CLOSE.
                    closed_pids += 1;
                }
            }
        }

        let mut closed_apps: Vec<String> = closed_app_set.into_iter().collect();
        closed_apps.sort();
        return (closed_apps, closed_pids, restorable);
    }
    #[cfg(not(windows))]
    {
        let _ = (approved_lower, graceful_wait);
        (Vec::new(), 0, Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immutable_allowlist_blocks_all_system_driver_handheld_and_launcher_processes() {
        for critical in [
            "explorer.exe",
            "EXPLORER.EXE",
            "dwm.exe",
            "csrss.exe",
            "lsass.exe",
            "svchost.exe",
            "audiodg.exe",
            "MsMpEng.exe",
            "RadeonSoftware.exe",
            "AMDRSServ.exe",
            "nvcontainer.exe",
            "LegionSpace.exe",
            "HandheldCompanion.exe",
            "steam.exe",
            "blackwall.exe",
            "blackwall-launcher.exe",
            "llama-server.exe",
            "msedgewebview2.exe",
            "OneDrive.exe",
            "onedrive.exe",
            "OneDriveStandaloneUpdater.exe",
            "FileCoAuth.exe",
            "GoogleDriveFS.exe",
            "",
        ] {
            assert!(
                is_protected_process(critical),
                "{critical} must be protected"
            );
            assert!(
                !is_allowed_clean_target(critical),
                "{critical} must never be allowed as a clean target"
            );
        }
    }

    #[test]
    fn known_heavy_user_apps_are_allowed_and_unknown_exes_are_rejected_fail_closed() {
        for ok in ["chrome.exe", "msedge.exe", "Discord.exe", "spotify.exe"] {
            assert!(!is_protected_process(ok), "{ok} should be cleanable");
            assert!(is_allowed_clean_target(ok), "{ok} should be allowed");
        }
        for unknown in ["my_unsaved_editor.exe", "notepad.exe", "word.exe", "custom_tool.exe"] {
            assert!(
                !is_allowed_clean_target(unknown),
                "unknown app {unknown} must be rejected fail-closed"
            );
        }
    }

    #[test]
    fn guard_targets_only_track_explicitly_cleaned_allowed_apps() {
        let state = CleanerState::default();
        assert!(state.guard_targets().is_empty());
        state.record_cleaned_exes(&[
            "chrome.exe".into(),
            "OneDrive.exe".into(),
            "explorer.exe".into(),
            "discord.exe".into(),
        ]);
        assert_eq!(state.guard_targets(), vec!["chrome.exe", "discord.exe"]);
        state.clear_guard_targets();
        assert!(state.guard_targets().is_empty());
    }

    #[test]
    fn clean_rejects_protected_requests_without_touching_them() {
        let state = CleanerState::default();
        let report = clean_background_apps(
            &["explorer.exe".into(), "blackwall-launcher.exe".into()],
            &[],
            &state,
        );
        assert!(report.closed_apps.is_empty());
        assert_eq!(report.closed_pids, 0);
        assert_eq!(report.skipped_protected.len(), 2);
    }
}
