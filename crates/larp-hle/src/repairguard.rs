//! A guard for the supported build against repairs that repeat on a vehicle
//! with nothing to repair (e.g. mod menu auto-repair spamming `SET_VEHICLE_FIXED`).
//!
//! Adapted from recompdev/tequila v0.7.1 (GPL-3.0-or-later).
//!
//! Off with `LARP_VEHICLE_REPAIR_GUARD=0`. RVAs are from preferred base
//! `0x140000000`; the image's BLAKE3 hash and every entry prologue are verified
//! before anything is hooked.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const KNOWN_BUILD: &str = "b99f876b74d4a77f";

const REPAIR: usize = 0x04a9_d780;
const REPAIR_ENTRY: [u8; 7] = [0x48, 0x83, 0xec, 0x38, 0x48, 0x8b, 0x01];
const VEHICLE: usize = 0x00d3_5050;
const VEHICLE_ENTRY: [u8; 5] = [0x56, 0x48, 0x83, 0xec, 0x20];
const HEALTH: [(usize, &[u8]); 3] = [
    (
        0x0173_3d60,
        &[
            0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x10, 0x01, 0x48, 0x8d, 0x4c, 0x24, 0x20, 0xba, 0xe0, 0xb0, 0x47,
            0xc6,
        ],
    ),
    (0x01a9_c9c0, &[0x56, 0x57, 0x48, 0x81, 0xec, 0xa8, 0, 0, 0]),
    (
        0x04aa_a890,
        &[
            0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x10, 0x01, 0x48, 0x8d, 0x4c, 0x24, 0x20, 0xba, 0xcc, 0x72, 0x5b,
            0x1a,
        ],
    ),
];

type Handle = [u64; 2];

const ROW_MS: u64 = 2_000;
const FREE_CALLS: u32 = 3;
const REFRESH_MS: u64 = 60_000;
const WHOLE: f32 = 0.999;
const MOST_SAID: u32 = 8;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ROW: Mutex<Row> = Mutex::new(Row::new());

struct Row {
    vehicle: usize,
    calls: u32,
    last_ms: u64,
    repaired_ms: u64,
    left_out: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Repair,
    FirstLeftOut(u64),
    LeftOut,
}

impl Row {
    const fn new() -> Self {
        Self { vehicle: 0, calls: 0, last_ms: 0, repaired_ms: 0, left_out: false }
    }

    fn answer(&mut self, vehicle: usize, now: u64, whole: impl FnOnce() -> bool) -> Answer {
        let gap = now.saturating_sub(self.last_ms);
        if self.vehicle != vehicle || self.calls == 0 || gap > ROW_MS {
            *self = Self { vehicle, calls: 0, last_ms: now, repaired_ms: now, left_out: false };
        }
        self.last_ms = now;
        self.calls = self.calls.saturating_add(1);
        if self.calls <= FREE_CALLS || now.saturating_sub(self.repaired_ms) >= REFRESH_MS || !whole() {
            self.repaired_ms = now;
            return Answer::Repair;
        }
        if std::mem::replace(&mut self.left_out, true) { Answer::LeftOut } else { Answer::FirstLeftOut(gap) }
    }
}

fn guard_enabled(raw: Option<&str>) -> bool {
    !raw.is_some_and(|v| v.trim() == "0")
}

fn build_matches(blake3_hex: &str) -> bool {
    blake3_hex.to_ascii_lowercase().starts_with(KNOWN_BUILD)
}

fn whole(health: [f32; 3]) -> bool {
    health.iter().all(|&h| h >= WHOLE)
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !build_matches(blake3_hex) {
        return;
    }
    if !guard_enabled(std::env::var("LARP_VEHICLE_REPAIR_GUARD").ok().as_deref()) {
        tracing::info!("vehicle repair guard: off (LARP_VEHICLE_REPAIR_GUARD=0)");
        return;
    }
    let is = |rva: usize, entry: &[u8]| {
        // SAFETY: code of the mapped image, by the caller's promise.
        let same = unsafe { std::slice::from_raw_parts((base + rva) as *const u8, entry.len()) } == entry;
        if !same {
            tracing::warn!("vehicle repair guard: the code at title+{rva:#x} is another; not used");
        }
        same
    };
    if !is(VEHICLE, &VEHICLE_ENTRY) || !HEALTH.iter().all(|&(rva, entry)| is(rva, entry)) {
        return;
    }
    BASE.store(base, Ordering::Release);
    // SAFETY: the function takes one pointer and answers nothing, no branch
    // aims into its first two instructions, and the title has not started.
    match unsafe {
        larp_loader::detour(base + REPAIR, &REPAIR_ENTRY, &[], repair as *const () as usize, &ORIGINAL)
    } {
        Ok(()) => tracing::info!(
            "vehicle repair guard: repeated repairs of a whole vehicle are left out (LARP_VEHICLE_REPAIR_GUARD=0 turns it off)"
        ),
        Err(error) => tracing::warn!(%error, "vehicle repair guard: not installed"),
    }
}

unsafe extern "system" fn repair(handle: *const Handle) {
    // SAFETY: the title's own argument, or a mod's, as the title reads it.
    let left_out = std::panic::catch_unwind(|| unsafe { left_out(handle) }).unwrap_or(false);
    if left_out {
        return;
    }
    // SAFETY: the detour stored the function before the first call got here.
    unsafe {
        let original: unsafe extern "system" fn(*const Handle) =
            std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
        original(handle);
    }
}

unsafe fn left_out(handle: *const Handle) -> bool {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 || handle.is_null() {
        return false;
    }
    // SAFETY: two words, read as the title's function reads them.
    let copy = unsafe { handle.read_unaligned() };
    if copy[0] == 0 {
        return false;
    }
    let vehicle = {
        let mut own = copy;
        // SAFETY: the function the repair itself asks, its entry checked.
        unsafe {
            let vehicle_of: unsafe extern "system" fn(*mut Handle) -> usize = std::mem::transmute(base + VEHICLE);
            vehicle_of(&raw mut own)
        }
    };
    if vehicle == 0 {
        return false;
    }
    let reads_whole = || {
        whole(HEALTH.map(|(rva, _)| {
            let mut own = copy;
            // SAFETY: what the health natives call with such a handle, entries checked.
            unsafe {
                let health: unsafe extern "system" fn(*mut Handle) -> f32 = std::mem::transmute(base + rva);
                health(&raw mut own)
            }
        }))
    };
    needless(vehicle, reads_whole)
}

fn needless(vehicle: usize, whole: impl FnOnce() -> bool) -> bool {
    static SAID: AtomicU32 = AtomicU32::new(0);
    let answer = ROW.lock().unwrap_or_else(|e| e.into_inner()).answer(vehicle, now_ms(), whole);
    if let Answer::FirstLeftOut(gap_ms) = answer
        && SAID.fetch_add(1, Ordering::Relaxed) < MOST_SAID
    {
        tracing::warn!(
            gap_ms,
            "vehicle repair guard: something repairs a whole vehicle again and again (a mod's automatic repair?); \
             leaving out redundant repairs until it is damaged (LARP_VEHICLE_REPAIR_GUARD=0 lets them through)"
        );
    }
    answer != Answer::Repair
}

#[cfg(test)]
mod tests {
    use super::{
        Answer, FREE_CALLS, HEALTH, REFRESH_MS, REPAIR_ENTRY, Row, build_matches, guard_enabled, whole,
    };

    const CAR: usize = 0x1000;

    fn every(row: &mut Row, from: u64, gap: u64, times: u64, whole: bool) -> Vec<Answer> {
        (0..times).map(|n| row.answer(CAR, from + n * gap, || whole)).collect()
    }

    #[test]
    fn a_loop_on_a_whole_car_is_left_out_from_the_fourth_call() {
        let got = every(&mut Row::new(), 5_000, 500, 6, true);
        assert_eq!(&got[..3], [Answer::Repair; 3]);
        assert_eq!(got[3], Answer::FirstLeftOut(500));
        assert_eq!(&got[4..], [Answer::LeftOut; 2]);
    }

    #[test]
    fn a_damaged_car_is_repaired_at_every_call() {
        let mut row = Row::new();
        assert_eq!(every(&mut row, 0, 500, 10, false), [Answer::Repair; 10]);
        assert_eq!(row.answer(CAR, 5_000, || true), Answer::FirstLeftOut(500));
        assert_eq!(row.answer(CAR, 5_500, || false), Answer::Repair);
    }

    #[test]
    fn single_repairs_and_other_cars_start_a_new_row() {
        assert_eq!(every(&mut Row::new(), 0, 3_000, 10, true), [Answer::Repair; 10]);
        let mut row = Row::new();
        every(&mut row, 0, 500, 6, true);
        assert_eq!(row.answer(CAR + 0x1000, 3_000, || true), Answer::Repair);
        assert_eq!(row.answer(CAR, 3_100, || true), Answer::Repair);
    }

    #[test]
    fn a_whole_car_is_still_repaired_once_a_minute() {
        let got = every(&mut Row::new(), 0, 500, 4 * REFRESH_MS / 500, true);
        let repaired = got.iter().filter(|a| **a == Answer::Repair).count();
        assert_eq!(repaired, FREE_CALLS as usize + 3);
    }

    #[test]
    fn whole_needs_all_three_and_a_number() {
        assert!(whole([1.0; 3]));
        assert!(!whole([1.0, 0.98, 1.0]));
        assert!(!whole([1.0, 1.0, f32::NAN]));
    }

    #[test]
    fn the_guard_is_on_unless_zero_and_only_for_its_build() {
        assert!(guard_enabled(None) && guard_enabled(Some("1")));
        assert!(!guard_enabled(Some(" 0 ")));
        assert!(build_matches("B99F876B74D4A77F0123"));
        assert!(!build_matches(""));
        assert!(REPAIR_ENTRY.len() >= 5 && HEALTH.iter().all(|(_, entry)| entry.len() >= 5));
    }
}
