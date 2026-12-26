//! Streamline DLSS-G recovery & auto menu pause.
//! Adapted from recompdev/tequila v0.7.1 and larp-more-better v0.8.0 (GPL-3.0-or-later).

use std::sync::atomic::{AtomicBool, Ordering::{Acquire, Release}};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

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

#[cfg(test)]
mod tests {
    use super::*;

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
