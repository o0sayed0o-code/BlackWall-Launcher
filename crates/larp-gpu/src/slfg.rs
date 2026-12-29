//! Streamline DLSS-G recovery, auto menu pause, explicit VRAM release & opt-in pre-allocation.
//! Adapted from recompdev/tequila v0.7.1 / v0.8.2 and larp-more-better v0.8.0 (GPL-3.0-or-later).

use std::sync::atomic::{AtomicBool, Ordering::{Acquire, Release}};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::ID3D12GraphicsCommandList;
use windows::core::Interface;

const STALL_WATCHDOG_FRAMES: u32 = 60;
const REARM_COOLDOWN: Duration = Duration::from_secs(2);
const MOST_FUTILE_REARMS: u32 = 3;
static MENU_FG_PAUSE: AtomicBool = AtomicBool::new(false);

/// Native Pause/Map/Settings without live preview, in addition to Black Wall's F10 menu.
pub fn set_menu_fg_pause(paused: bool) {
    MENU_FG_PAUSE.store(paused, Release);
}

pub fn menu_fg_pause_active() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    (MENU_FG_PAUSE.load(Acquire) || crate::overlay::menu_shown())
        && *ON.get_or_init(|| crate::enabled_by_default("LARP_MENU_FG_PAUSE"))
}

#[derive(Default)]
pub(super) struct Recovery {
    unfocused: bool,
    pending: bool,
    stalls: u32,
    tries: u32,
    last: Option<Instant>,
}

pub(super) static RECOVERY: Mutex<Recovery> = Mutex::new(Recovery {
    unfocused: false,
    pending: false,
    stalls: 0,
    tries: 0,
    last: None,
});

impl Recovery {
    /// Observe focus before any early exit. Only a successful tagged
    /// re-arm consumes the edge, even across a run of untagged presents.
    pub(super) fn focus(&mut self, focused: bool) -> bool {
        if !focused {
            self.stalls = 0;
        } else if self.unfocused {
            self.pending = true;
            self.tries = 0;
            self.last = None;
        }
        self.unfocused = !focused;
        focused && self.pending
    }

    pub(super) fn rearmed(&mut self, now: Instant) {
        self.pending = false;
        self.stalls = 0;
        self.last = Some(now);
    }

    pub(super) fn pause(&mut self) {
        self.stalls = 0;
    }

    pub(super) fn stalled(&mut self, shown: u32, status: u32, now: Instant) -> bool {
        if self.unfocused || self.pending {
            self.stalls = 0;
            return false;
        }
        if shown > 1 {
            self.stalls = 0;
            self.tries = 0;
            return false;
        }
        // Recover after persistent SDK query failures, with a longer cooldown
        // when all three attempts have been exhausted.
        if self.tries >= MOST_FUTILE_REARMS {
            if self.last.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_secs(15)) {
                return false;
            }
            self.tries = 0;
        }
        if status != 0 && status != u32::MAX {
            self.stalls = 0;
            return false;
        }
        self.stalls = self.stalls.saturating_add(1);
        if self.stalls >= STALL_WATCHDOG_FRAMES
            && self.last.is_none_or(|at| now.saturating_duration_since(at) >= REARM_COOLDOWN)
        {
            self.tries += 1;
            self.rearmed(now);
            return true;
        }
        false
    }
}

/// The SDK owns the plugin's allocations. Leave short pauses on the
/// cached retain path and explicitly free only a departed generator once
/// pre-switch submissions finish. Cancel if DLSS-G is reselected.
static RELEASE_AFTER: Mutex<Option<u64>> = Mutex::new(None);

pub(crate) fn leaving() {
    *RELEASE_AFTER.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::host::submissions().0);
}

pub(crate) fn release_if_idle(selected: bool, side_idle: bool) {
    let mut pending = RELEASE_AFTER.lock().unwrap_or_else(|e| e.into_inner());
    if selected {
        *pending = None;
    }
    let Some(sent) = *pending else { return };
    if !side_idle || crate::host::submissions().1 < sent {
        return;
    }
    *pending = None;
    drop(pending);
    if crate::streamline::active() && !free_resources() {
        tracing::warn!("Streamline could not release DLSS-G resources");
    }
}

/// `sl::ViewportHandle` matching `streamline::dlssg`.
#[repr(C)]
struct Viewport {
    next: *mut std::ffi::c_void,
    kind: windows::core::GUID,
    version: usize,
    value: u32,
}

const FEATURE_DLSS_G: u32 = 1000;

fn viewport() -> Viewport {
    Viewport {
        next: std::ptr::null_mut(),
        kind: windows::core::GUID::from_u128(0x171b6435_9b3c_4fc8_9994_fbe52569aaa4),
        version: 1,
        value: 0,
    }
}

fn export(name: &std::ffi::CStr) -> Option<unsafe extern "system" fn() -> isize> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    // SAFETY: NUL-terminated names; Streamline keeps sl.interposer.dll loaded for the run.
    unsafe {
        let module = GetModuleHandleW(windows::core::w!("sl.interposer.dll").as_ptr());
        if module.is_null() { None } else { GetProcAddress(module, name.as_ptr().cast()) }
    }
}

fn free_resources() -> bool {
    type Free = unsafe extern "C" fn(u32, *const Viewport) -> i32;
    let Some(raw) = export(c"slFreeResources") else { return false };
    // SAFETY: SDK export passed a live version-1 viewport.
    unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Free>(raw)(FEATURE_DLSS_G, &viewport()) == 0 }
}

/// `slAllocateResources` for DLSS-G on the open list `list`: its result.
pub(crate) fn allocate_resources(list: &ID3D12GraphicsCommandList) -> Option<i32> {
    type Allocate = unsafe extern "C" fn(*mut std::ffi::c_void, u32, *const Viewport) -> i32;
    let raw = export(c"slAllocateResources")?;
    // SAFETY: SDK export passed an open list of the Streamline device and a live viewport.
    Some(unsafe {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, Allocate>(raw)(
            list.as_raw(),
            FEATURE_DLSS_G,
            &viewport(),
        )
    })
}

/// Presents without inputs before opt-in `LARP_FG_AHEAD=1` pre-allocates DLSS-G resources.
const AHEAD_AFTER: u32 = 60;

#[derive(Default)]
struct Ahead {
    presents: u32,
    asked: bool,
}

impl Ahead {
    fn due(&mut self) -> bool {
        self.presents = self.presents.saturating_add(1);
        !self.asked && self.presents >= AHEAD_AFTER
    }
}

static AHEAD: Mutex<Ahead> = Mutex::new(Ahead { presents: 0, asked: false });

/// Opt-in `LARP_FG_AHEAD=1` (off by default): returns true once enough untagged
/// presents have passed and pre-allocation has not yet run.
pub(crate) fn ahead_due() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    let enabled = *ON.get_or_init(|| {
        std::env::var("LARP_FG_AHEAD").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true"))
    });
    if !enabled {
        return false;
    }
    AHEAD.lock().unwrap_or_else(|e| e.into_inner()).due()
}

pub(crate) fn mark_ahead_done() {
    AHEAD.lock().unwrap_or_else(|e| e.into_inner()).asked = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resources_are_asked_for_ahead_once() {
        let mut ahead = Ahead::default();
        assert!((1..AHEAD_AFTER).all(|_| !ahead.due()));
        assert!(ahead.due() && ahead.due());
        ahead.asked = true;
        assert!(!ahead.due());
    }

    #[test]
    fn watchdog_limits_retries_then_recovers_after_a_cooldown() {
        let mut r = Recovery::default();
        let mut now = Instant::now();
        for _ in 0..3 {
            for _ in 0..59 {
                assert!(!r.stalled(1, 0, now));
            }
            assert!(r.stalled(1, 0, now));
            now += REARM_COOLDOWN;
        }
        for _ in 0..100 {
            assert!(!r.stalled(1, 0, now));
        }
        now += Duration::from_secs(15);
        for _ in 0..59 {
            assert!(!r.stalled(1, u32::MAX, now));
        }
        assert!(r.stalled(1, u32::MAX, now));
    }

    #[test]
    fn focus_rearm_survives_untagged_frames() {
        let mut r = Recovery::default();
        assert!(!r.focus(true));
        assert!(!r.focus(false));
        assert!(r.focus(true));
        r.pause();
        assert!(r.focus(true));
        r.rearmed(Instant::now());
        assert!(!r.focus(true));
    }

    #[test]
    fn watchdog_counts_consecutive_focused_frames_with_cooldown() {
        let mut r = Recovery::default();
        let now = Instant::now();
        r.focus(false);
        for _ in 0..100 {
            assert!(!r.stalled(1, 0, now));
        }
        assert!(r.focus(true));
        r.rearmed(now);
        for _ in 0..60 {
            assert!(!r.stalled(1, 0, now));
        }
        let now = now + REARM_COOLDOWN;
        assert!(!r.stalled(1, 1, now));
        for _ in 0..59 {
            assert!(!r.stalled(1, 0, now));
        }
        assert!(r.stalled(1, 0, now));
        assert!(!r.stalled(2, 0, now));
        assert_eq!(r.tries, 0);
    }
}
