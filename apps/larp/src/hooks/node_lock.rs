//! Pairs motion-task node lock acquire/release across mid-step cancellations.
//! Adapted from recompdev/tequila v0.7.1 (GPL-3.0-or-later).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const ASK: usize = 0x50e_49a0;
const WAKE: usize = 0x62d0;

const DRIVER: (usize, [u8; 5]) = (0x50e_477f, [0xe8, 0x1c, 0x02, 0x00, 0x00]);
const TIMED: (usize, [u8; 5]) = (0x21_7e36, [0xe8, 0x65, 0xcb, 0xec, 0x04]);
const UNTIMED: (usize, [u8; 5]) = (0x50e_4b88, [0xe8, 0x13, 0xfe, 0xff, 0xff]);

const TASK_NODE: usize = 0x50;
const TASK_STATE: usize = 0x60;
const NODE_LOCK: usize = 0x8;
const ONE: u64 = 1 << 32;

const PATIENCE: Duration = Duration::from_millis(100);

type Ask = unsafe extern "system" fn(network: usize, owner: usize) -> u8;
type Wake = unsafe extern "system" fn(lock: *const AtomicU64, count: u32, seen: *mut u64) -> u8;

struct Title {
    base: usize,
    ask: Ask,
    wake: Wake,
}

static TITLE: OnceLock<Title> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);
static HELD: Held = Held::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Timed,
    Untimed,
}

impl Step {
    fn waits(self, state: u8) -> bool {
        state & if self == Self::Timed { 1 } else { 2 } == 0
    }
}

const SHARDS: usize = 64;

struct Held([Mutex<Vec<(usize, Step)>>; SHARDS]);

impl Held {
    const fn new() -> Self {
        Self([const { Mutex::new(Vec::new()) }; SHARDS])
    }

    fn of(&self, node: usize) -> MutexGuard<'_, Vec<(usize, Step)>> {
        let shard = (node >> 4 ^ node >> 10) % SHARDS;
        self.0[shard].lock().unwrap_or_else(|e| e.into_inner())
    }

    fn note(&self, node: usize, step: Step) {
        let mut held = self.of(node);
        if !held.contains(&(node, step)) {
            held.push((node, step));
        }
    }

    fn end(&self, node: usize, step: Step) -> bool {
        let mut held = self.of(node);
        let at = held.iter().position(|&h| h == (node, step));
        at.map(|at| held.swap_remove(at)).is_some()
    }
}

fn count(lock: u64) -> i32 {
    (lock >> 32) as i32
}

fn give_back(lock: &AtomicU64, wake: Wake) -> bool {
    let mut seen = lock.load(Ordering::Acquire);
    loop {
        match count(seen) {
            1.. => return false,
            0 => match lock.compare_exchange(seen, seen + ONE, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return true,
                Err(now) => seen = now,
            },
            // SAFETY: the title's own function on its own lock.
            _ if unsafe { wake(lock, 1, &mut seen) } != 0 => return true,
            _ => {}
        }
    }
}

fn take(lock: &AtomicU64, patience: Duration) -> bool {
    let began = Instant::now();
    loop {
        let seen = lock.load(Ordering::Acquire);
        if count(seen) > 0 {
            if lock.compare_exchange(seen, seen - ONE, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                return true;
            }
        } else if began.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(1));
        } else {
            return false;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Done {
    Nothing,
    GivenBack,
    Taken,
    LeftOut,
}

fn turn(held: &Held, node: usize, lock: &AtomicU64, step: Step, waits: bool, skip: bool, wake: Wake) -> Done {
    if skip && waits && held.end(node, step) && give_back(lock, wake) {
        return Done::GivenBack;
    }
    Done::Nothing
}

fn begins(held: &Held, node: usize, step: Step, skip: bool) {
    if skip {
        held.end(node, step);
    } else {
        held.note(node, step);
    }
}

fn ends(
    held: &Held,
    node: usize,
    lock: &AtomicU64,
    step: Step,
    skip: bool,
    wake: Wake,
    patience: Duration,
) -> Done {
    let noted = held.end(node, step);
    if skip {
        return if noted && give_back(lock, wake) { Done::GivenBack } else { Done::Nothing };
    }
    if noted && count(lock.load(Ordering::Acquire)) <= 0 {
        Done::Nothing
    } else if take(lock, patience) {
        Done::Taken
    } else {
        Done::LeftOut
    }
}

#[cold]
fn report(done: Done, at: &str, step: Step, node: usize, network: usize, lock: u64) {
    static TIMES: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
    let (n, what) = match done {
        Done::Nothing => return,
        Done::GivenBack => (0, "left out while it held its node's lock: given back"),
        Done::Taken => (1, "went on without its node's lock: taken first"),
        Done::LeftOut => (2, "went on without its node's lock, which stayed taken: left out"),
    };
    let times = TIMES[n].fetch_add(1, Ordering::Relaxed) + 1;
    if !times.is_power_of_two() {
        return;
    }
    let base = TITLE.get().map_or(0, |t| t.base);
    // SAFETY: the node the title works on now, whose first field is its vtable.
    let class = unsafe { (node as *const usize).read() }.wrapping_sub(base);
    tracing::warn!(
        times,
        at,
        ?step,
        node = format_args!("{node:#x}"),
        class = format_args!("{class:#x}"),
        network = network != 0,
        lock = format_args!("{lock:#x}"),
        "hook: a motion task's step was {what} (LARP_NODE_LOCK_PAIR)"
    );
}

unsafe fn lock_of<'a>(node: usize) -> &'a AtomicU64 {
    // SAFETY: by contract; the title changes it with locked instructions.
    unsafe { &*((node + NODE_LOCK) as *const AtomicU64) }
}

unsafe extern "system" fn driver_asked(network: usize, owner: usize, task: usize, timed: u32) -> u8 {
    let title = TITLE.get().expect("published before the call sites");
    // SAFETY: the title's own arguments.
    let answer = unsafe { (title.ask)(network, owner) };
    if answer != 0 && ON.load(Ordering::Relaxed) {
        // SAFETY: the driver has just read the node from this task.
        let (node, state) = unsafe {
            (((task + TASK_NODE) as *const usize).read(), ((task + TASK_STATE) as *const u8).read())
        };
        let step = if timed as u8 != 0 { Step::Timed } else { Step::Untimed };
        // SAFETY: as above.
        let lock = unsafe { lock_of(node) };
        let before = lock.load(Ordering::Relaxed);
        let done = turn(&HELD, node, lock, step, step.waits(state), true, title.wake);
        if done != Done::Nothing {
            report(done, "driver", step, node, network, before);
        }
    }
    answer
}

fn half_asked(network: usize, owner: usize, node: usize, first: bool, step: Step) -> u8 {
    let title = TITLE.get().expect("published before the call sites");
    // SAFETY: the title's own arguments.
    let answer = unsafe { (title.ask)(network, owner) };
    if !ON.load(Ordering::Relaxed) {
        return answer;
    }
    if first {
        begins(&HELD, node, step, answer != 0);
        return answer;
    }
    // SAFETY: the node this half works on.
    let lock = unsafe { lock_of(node) };
    let before = lock.load(Ordering::Relaxed);
    let done = ends(&HELD, node, lock, step, answer != 0, title.wake, PATIENCE);
    if done != Done::Nothing {
        report(done, "half", step, node, network, before);
    }
    if done == Done::LeftOut { 1 } else { answer }
}

unsafe extern "system" fn timed_asked(network: usize, owner: usize, node: usize, first: u32) -> u8 {
    half_asked(network, owner, node, first as u8 != 0, Step::Timed)
}

unsafe extern "system" fn untimed_asked(network: usize, owner: usize, node: usize, first: u32) -> u8 {
    half_asked(network, owner, node, first as u8 != 0, Step::Untimed)
}

#[unsafe(naked)]
unsafe extern "system" fn driver_asks(network: usize, owner: usize) -> u8 {
    core::arch::naked_asm!("mov r8, rsi", "mov r9d, r15d", "jmp {to}", to = sym driver_asked)
}

#[unsafe(naked)]
unsafe extern "system" fn timed_asks(network: usize, owner: usize) -> u8 {
    core::arch::naked_asm!("mov r8, rdi", "mov r9d, ebx", "jmp {to}", to = sym timed_asked)
}

#[unsafe(naked)]
unsafe extern "system" fn untimed_asks(network: usize, owner: usize) -> u8 {
    core::arch::naked_asm!("mov r8, rsi", "mov r9d, ebx", "jmp {to}", to = sym untimed_asked)
}

fn enabled(raw: Option<&str>) -> bool {
    !raw.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

pub(super) fn install(hash: &str, base: usize) {
    if !super::WATCHDOG_BUILD.eq_ignore_ascii_case(hash) {
        return;
    }
    if !enabled(std::env::var("LARP_NODE_LOCK_PAIR").ok().as_deref()) {
        tracing::info!("hook: motion task locks are the title's own (LARP_NODE_LOCK_PAIR=0)");
        return;
    }
    // SAFETY: two functions of this exact image, mapped before the title runs.
    let title = unsafe {
        Title {
            base,
            ask: std::mem::transmute::<usize, Ask>(base + ASK),
            wake: std::mem::transmute::<usize, Wake>(base + WAKE),
        }
    };
    if TITLE.set(title).is_err() {
        return;
    }
    for ((rva, bytes), hook) in [
        (DRIVER, driver_asks as *const () as usize),
        (TIMED, timed_asks as *const () as usize),
        (UNTIMED, untimed_asks as *const () as usize),
    ] {
        // SAFETY: the loader checks the call's bytes; no title code runs yet.
        if let Err(error) = unsafe { larp_loader::call_site(base + rva, &bytes, hook) } {
            tracing::warn!(rva = format_args!("{rva:#x}"), %error, "hook: motion task locks not paired");
            return;
        }
    }
    ON.store(true, Ordering::Release);
    tracing::info!("hook: motion task locks paired (LARP_NODE_LOCK_PAIR)");
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: u64 = 0x1_0000_007f;
    const TAKEN: u64 = 0x7f;

    unsafe extern "system" fn wake(lock: *const AtomicU64, n: u32, seen: *mut u64) -> u8 {
        let (lock, seen) = unsafe { (&*lock, &mut *seen) };
        let next = if count(*seen).unsigned_abs() > n {
            seen.wrapping_add(u64::from(n) << 32)
        } else {
            u64::from((count(*seen) + n as i32) as u32) << 32 | *seen & 0x7fff_ff80 | 0x7f
        };
        match lock.compare_exchange(*seen, next, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => 1,
            Err(now) => {
                *seen = now;
                0
            }
        }
    }

    fn first_half(held: &Held, lock: &AtomicU64, step: Step, skip: bool) {
        begins(held, 0x1000, step, skip);
        if !skip {
            assert!(take(lock, Duration::ZERO));
        }
    }

    fn second_half(held: &Held, lock: &AtomicU64, step: Step, skip: bool) -> Done {
        let done = ends(held, 0x1000, lock, step, skip, wake, Duration::from_millis(5));
        if !skip && done != Done::LeftOut {
            lock.fetch_add(ONE, Ordering::AcqRel);
        }
        done
    }

    fn open(held: &Held) -> usize {
        held.0.iter().map(|s| s.lock().unwrap().len()).sum()
    }

    #[test]
    fn the_calls_name_the_question() {
        for (rva, bytes) in [DRIVER, TIMED, UNTIMED] {
            let to = i32::from_le_bytes(bytes[1..].try_into().unwrap());
            assert_eq!((rva + 5).wrapping_add_signed(to as isize), ASK);
        }
    }

    #[test]
    fn a_step_that_runs_to_its_end_is_left_to_the_title() {
        let (held, lock) = (Held::new(), AtomicU64::new(FREE));
        for step in [Step::Timed, Step::Untimed] {
            first_half(&held, &lock, step, false);
            assert_eq!(lock.load(Ordering::Relaxed), TAKEN);
            assert_eq!(second_half(&held, &lock, step, false), Done::Nothing);
            first_half(&held, &lock, step, true);
            assert_eq!(second_half(&held, &lock, step, true), Done::Nothing);
            assert_eq!((lock.load(Ordering::Relaxed), open(&held)), (FREE, 0));
        }
    }

    #[test]
    fn a_waiting_step_that_is_left_out_does_not_keep_the_lock() {
        let (held, lock) = (Held::new(), AtomicU64::new(FREE));
        let turn = |step: Step, state: u8, skip| {
            turn(&held, 0x1000, &lock, step, step.waits(state), skip, wake)
        };
        first_half(&held, &lock, Step::Timed, false);
        assert_eq!(turn(Step::Timed, 2, false), Done::Nothing);
        assert_eq!(lock.load(Ordering::Relaxed), TAKEN);
        assert_eq!(turn(Step::Untimed, 2, true), Done::Nothing);
        assert_eq!(lock.load(Ordering::Relaxed), TAKEN);
        assert_eq!(turn(Step::Timed, 2, true), Done::GivenBack);
        assert_eq!(lock.load(Ordering::Relaxed), FREE);
        assert_eq!(turn(Step::Timed, 2, true), Done::Nothing);
        assert_eq!(lock.load(Ordering::Relaxed), FREE);
        assert_eq!(turn(Step::Timed, 2, false), Done::Nothing);
        assert_eq!(second_half(&held, &lock, Step::Timed, false), Done::Taken);
        assert_eq!((lock.load(Ordering::Relaxed), open(&held)), (FREE, 0));
    }

    #[test]
    fn a_sleeper_gets_the_lock_of_a_step_that_is_left_out() {
        let (held, lock) = (Held::new(), AtomicU64::new(FREE));
        first_half(&held, &lock, Step::Untimed, false);
        lock.store((-2i32 as u32 as u64) << 32 | 0x20 << 7 | 5, Ordering::Relaxed);
        assert_eq!(second_half(&held, &lock, Step::Untimed, true), Done::GivenBack);
        assert_eq!(count(lock.load(Ordering::Relaxed)), -1);
        assert_eq!(lock.load(Ordering::Relaxed) as u32, 0x20 << 7 | 5);
        assert!(give_back(&lock, wake));
        assert_eq!(lock.load(Ordering::Relaxed), 0x20 << 7 | 0x7f);
    }

    #[test]
    fn a_second_half_without_its_first_does_not_make_a_second_permit() {
        let (held, lock) = (Held::new(), AtomicU64::new(FREE));
        first_half(&held, &lock, Step::Timed, true);
        assert_eq!(second_half(&held, &lock, Step::Timed, false), Done::Taken);
        assert_eq!(lock.load(Ordering::Relaxed), FREE);
        lock.store(TAKEN, Ordering::Relaxed);
        assert_eq!(second_half(&held, &lock, Step::Timed, false), Done::LeftOut);
        assert_eq!(lock.load(Ordering::Relaxed), TAKEN);
    }

    #[test]
    fn a_note_of_a_node_that_is_gone_frees_nothing() {
        let (held, lock) = (Held::new(), AtomicU64::new(FREE));
        first_half(&held, &lock, Step::Timed, false);
        lock.store(FREE, Ordering::Relaxed);
        assert_eq!(turn(&held, 0x1000, &lock, Step::Timed, true, true, wake), Done::Nothing);
        assert_eq!(lock.load(Ordering::Relaxed), FREE);
        held.note(0x1000, Step::Timed);
        assert_eq!(second_half(&held, &lock, Step::Timed, false), Done::Taken);
        assert_eq!((lock.load(Ordering::Relaxed), open(&held)), (FREE, 0));
    }

    #[unsafe(naked)]
    unsafe extern "system" fn with_registers(
        asks: usize,
        network: usize,
        rdi: usize,
        rsi: usize,
        ebx: u32,
        r15d: u32,
    ) -> u8 {
        core::arch::naked_asm!(
            "push rdi",
            "push rsi",
            "push rbx",
            "push r15",
            "sub rsp, 40",
            "mov rax, rcx",
            "mov rcx, rdx",
            "xor edx, edx",
            "mov rdi, r8",
            "mov rsi, r9",
            "mov ebx, [rsp + 112]",
            "mov r15d, [rsp + 120]",
            "call rax",
            "add rsp, 40",
            "pop r15",
            "pop rbx",
            "pop rsi",
            "pop rdi",
            "ret",
        )
    }

    #[test]
    fn the_stubs_hand_on_the_titles_registers() {
        unsafe extern "system" fn ask(answer: usize, _: usize) -> u8 {
            answer as u8
        }
        assert!(TITLE.set(Title { base: 0, ask, wake }).is_ok());
        ON.store(true, Ordering::Release);
        let node = [const { AtomicU64::new(0) }; 16];
        let lock = &node[1];
        lock.store(FREE, Ordering::Relaxed);
        let mut task = [0u64; 16];
        let at = node.as_ptr() as usize;
        task[TASK_NODE / 8] = at as u64;
        let (yes, no) = (0xcafe_0001u32, 0xcafe_0000u32);
        let half = |step: Step, skip: usize, first: u32| {
            let (asks, rdi, rsi) = match step {
                Step::Timed => (timed_asks as *const () as usize, at, 0),
                Step::Untimed => (untimed_asks as *const () as usize, 0, at),
            };
            unsafe { with_registers(asks, skip, rdi, rsi, first, 7) }
        };
        for (step, flag, waits) in [(Step::Timed, yes, 2u64), (Step::Untimed, no, 1)] {
            assert_eq!(half(step, 0, yes), 0);
            lock.fetch_sub(ONE, Ordering::Relaxed);
            task[TASK_STATE / 8] = 0xab00 | waits;
            let driver = driver_asks as *const () as usize;
            let task = task.as_ptr() as usize;
            assert_eq!(unsafe { with_registers(driver, 0, 0, task, 7, flag) }, 0);
            assert_eq!(lock.load(Ordering::Relaxed), TAKEN);
            assert_eq!(unsafe { with_registers(driver, 1, 0, task, 7, flag) }, 1);
            assert_eq!(lock.load(Ordering::Relaxed), FREE);
            assert_eq!(half(step, 0, no), 0);
            assert_eq!(lock.load(Ordering::Relaxed), TAKEN);
            lock.fetch_add(ONE, Ordering::Relaxed);
            assert_eq!(open(&HELD), 0);
        }
    }
}
