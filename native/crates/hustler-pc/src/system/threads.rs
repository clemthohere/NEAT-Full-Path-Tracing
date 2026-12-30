//! The game's threads and the process they run in (docs/PC_SYSTEM.md, "Threads").
//!
//! The engine lays its threads out for the console: each on one of fourteen processors, some of them far above the rest. Windows knows better
//! where they run on a PC, so its wishes for places are not passed on. What its arithmetic counts on is kept: numbers next to nothing are nothing.
use std::ffi::c_void;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Media::timeBeginPeriod;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows_sys::Win32::System::SystemInformation::GROUP_AFFINITY;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

use super::imports::Ours;

pub(super) fn imports() -> Vec<Ours> {
    const THREADS: &str = "api-ms-win-core-processthreads-l1-1-0.dll";
    vec![
        (THREADS, "CreateThread", create as *const () as usize),
        (THREADS, "SetThreadPriority", priority as *const () as usize),
        ("api-ms-win-core-processthreads-l1-1-2.dll", "SetProcessPriorityBoost", boost as *const () as usize),
        ("api-ms-win-core-processtopology-l1-1-0.dll", "SetThreadGroupAffinity", place as *const () as usize),
    ]
}

/// Guarded process priority policy (Tequila v1.0.0 @ 1140273, MagdalenaBaie #392, GPL-3.0-or-later):
/// raise to `ABOVE_NORMAL` automatically on 14+ logical CPU hosts (`LARP_PC_PROCESS_PRIORITY` override).
const CONSOLE_LOGICAL_CPUS: usize = 14;

fn want_above_normal_process(raw: Option<&str>, logical_cpus: usize) -> bool {
    let Some(v) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return logical_cpus >= CONSOLE_LOGICAL_CPUS;
    };
    if v.eq_ignore_ascii_case("auto") {
        return logical_cpus >= CONSOLE_LOGICAL_CPUS;
    }
    if matches!(v.to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no" | "normal") {
        return false;
    }
    if matches!(v.to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes" | "above" | "above_normal") {
        return true;
    }
    logical_cpus >= CONSOLE_LOGICAL_CPUS
}

/// What the process asks of Windows for as long as the game runs. On its first thread, before there is a window.
pub(super) fn process() {
    let logical_cpus = std::thread::available_parallelism().map_or(0, std::num::NonZero::get);
    // SAFETY: plain settings of this process and this thread.
    unsafe {
        // It counts in the screen's own pixels.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // The engine paces itself with waits of a few milliseconds, which take up to sixteen unless one asks. And it is not slowed down when its
        // window is behind another.
        never_slowed_down(|never| {
            SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, never.cast(), size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32) != 0
        });
        timeBeginPeriod(1);
        // The screen stays on. (Somebody with a gamepad touches neither keys nor mouse.)
        SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
        // Raise process priority when requested (skip during offline shader precompile so the PC stays responsive).
        // Explicit `LARP_GAME_PRIORITY=high` (LarpSandwich_Native b6d1064) takes precedence over `ABOVE_NORMAL` auto-policy (Tequila 1140273).
        if std::env::var_os("LARP_PC_RENDER_COMPILE").is_none() {
            if std::env::var("LARP_GAME_PRIORITY").is_ok_and(|v| v.trim().eq_ignore_ascii_case("high")) {
                if SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS) != 0 {
                    tracing::info!("process: Windows priority set to High (LARP_GAME_PRIORITY=high)");
                }
            } else if want_above_normal_process(std::env::var("LARP_PC_PROCESS_PRIORITY").ok().as_deref(), logical_cpus) {
                SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
            }
        }
    }
    near_nothing_is_nothing();
}

/// Asks for both at once, for each call takes back what the one before it asked for. Older versions of Windows know only the first, and take nothing
/// with the other in it.
fn never_slowed_down(ask: impl Fn(*const PROCESS_POWER_THROTTLING_STATE) -> bool) {
    const SPEED: u32 = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    [SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, SPEED]
        .into_iter()
        .any(|what| ask(&PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: what, StateMask: 0 }));
}

/// On this thread numbers too small to be written in the usual way count as zero, as in every thread of the game's on the console.
fn near_nothing_is_nothing() {
    const RESULTS: u32 = 0x8000;
    const OPERANDS: u32 = 0x0040;
    let mut control = 0u32;
    // SAFETY: the thread's own control word for such arithmetic.
    unsafe {
        std::arch::asm!("stmxcsr [{}]", in(reg) &raw mut control, options(nostack));
        control |= RESULTS | OPERANDS;
        std::arch::asm!("ldmxcsr [{}]", in(reg) &raw const control, options(nostack));
    }
}

struct Begins {
    routine: LPTHREAD_START_ROUTINE,
    own: *mut c_void,
}

unsafe extern "system" fn begins(at: *mut c_void) -> u32 {
    // SAFETY: made by `create` for this thread alone.
    let Begins { routine, own } = *unsafe { Box::from_raw(at.cast::<Begins>()) };
    near_nothing_is_nothing();
    // SAFETY: the engine's routine, with what it wants to have there.
    routine.map_or(0, |routine| unsafe { routine(own) })
}

unsafe extern "system" fn create(
    security: *const SECURITY_ATTRIBUTES,
    stack: usize,
    routine: LPTHREAD_START_ROUTINE,
    own: *mut c_void,
    flags: u32,
    number: *mut u32,
) -> HANDLE {
    let at = Box::into_raw(Box::new(Begins { routine, own }));
    // SAFETY: as the engine asked, with ours in front.
    unsafe {
        let thread = CreateThread(security, stack, Some(begins), at.cast(), flags, number);
        if thread.is_null() {
            drop(Box::from_raw(at));
        }
        thread
    }
}

/// How high a thread may stand where there are few processors: the engine's many threads far above the rest would leave the driver's none.
fn at_most(wish: i32, processors: usize) -> i32 {
    const FEW: usize = 12;
    if processors <= FEW && (THREAD_PRIORITY_ABOVE_NORMAL + 1..THREAD_PRIORITY_TIME_CRITICAL).contains(&wish) {
        THREAD_PRIORITY_ABOVE_NORMAL
    } else {
        wish
    }
}

extern "system" fn priority(thread: HANDLE, wish: i32) -> i32 {
    static PROCESSORS: OnceLock<usize> = OnceLock::new();
    let processors = *PROCESSORS.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get()));
    // SAFETY: the engine's thread.
    unsafe { SetThreadPriority(thread, at_most(wish, processors)) }
}

/// (Windows lifts a thread that was just woken a little. The console's games do without.)
extern "system" fn boost(_process: HANDLE, _off: i32) -> i32 {
    1
}

/// The thread stays where Windows puts it.
extern "system" fn place(thread: HANDLE, _wish: *const GROUP_AFFINITY, before: *mut GROUP_AFFINITY) -> i32 {
    // SAFETY: the engine's thread, and its room for the answer.
    if before.is_null() { 1 } else { unsafe { GetThreadGroupAffinity(thread, before) } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_priority_gates_auto_to_14_plus_threads_and_honors_overrides() {
        for small in [4, 8, 12, 13] {
            assert!(!want_above_normal_process(None, small));
            assert!(!want_above_normal_process(Some("auto"), small));
            assert!(want_above_normal_process(Some("above"), small));
            assert!(want_above_normal_process(Some("1"), small));
        }
        for roomy in [14, 16, 24, 32] {
            assert!(want_above_normal_process(None, roomy));
            assert!(want_above_normal_process(Some(" AUTO "), roomy));
            for normal in ["0", "off", "FALSE", "no", "normal", " NORMAL "] {
                assert!(!want_above_normal_process(Some(normal), roomy));
            }
        }
    }

    fn control() -> u32 {
        let mut control = 0u32;
        // SAFETY: as above.
        unsafe { std::arch::asm!("stmxcsr [{}]", in(reg) &raw mut control, options(nostack)) };
        control & 0x8040
    }

    #[test]
    fn a_thread_of_the_games_begins_with_its_arithmetic() {
        unsafe extern "system" fn routine(own: *mut c_void) -> u32 {
            // SAFETY: the test's own number.
            unsafe { own.cast::<u32>().write(control()) };
            41
        }
        let mut seen = 0u32;
        // SAFETY: a thread that is waited for.
        unsafe {
            let thread = create(std::ptr::null(), 0, Some(routine), (&raw mut seen).cast(), 0, std::ptr::null_mut());
            assert!(!thread.is_null());
            WaitForSingleObject(thread, INFINITE);
            let mut code = 0;
            assert!(GetExitCodeThread(thread, &mut code) != 0 && code == 41);
        }
        assert_eq!((seen, control()), (0x8040, 0));
    }

    #[test]
    fn full_speed_and_short_waits_are_asked_for_in_one_call() {
        const SPEED: u32 = 1;
        const WAITS: u32 = 4;
        let asked_of = |knows: u32| {
            let asked = std::cell::RefCell::new(Vec::new());
            never_slowed_down(|state| {
                // SAFETY: what is handed to Windows.
                let PROCESS_POWER_THROTTLING_STATE { Version: version, ControlMask: what, StateMask: slowed } = unsafe { *state };
                asked.borrow_mut().push((version, what, slowed));
                what & !knows == 0
            });
            asked.into_inner()
        };
        assert_eq!(asked_of(SPEED | WAITS), [(1, SPEED | WAITS, 0)]);
        // An older Windows.
        assert_eq!(asked_of(SPEED), [(1, SPEED | WAITS, 0), (1, SPEED, 0)]);
        assert_eq!(asked_of(0).len(), 2);
    }

    #[test]
    fn few_processors_hold_priorities_down() {
        let all = [-15, -1, 0, 1, 2, 15];
        assert_eq!(all.map(|wish| at_most(wish, 8)), [-15, -1, 0, 1, 1, 15]);
        assert_eq!(all.map(|wish| at_most(wish, 16)), all);
    }

    #[test]
    fn places_are_asked_for_and_not_taken() {
        // SAFETY: this thread, and room for the answer.
        unsafe {
            let (mut now, mut before): (GROUP_AFFINITY, GROUP_AFFINITY) = (std::mem::zeroed(), std::mem::zeroed());
            let wish = GROUP_AFFINITY { Mask: 1, Group: 0, Reserved: [0; 3] };
            assert_eq!(place(GetCurrentThread(), &wish, &mut before), 1);
            assert!(GetThreadGroupAffinity(GetCurrentThread(), &mut now) != 0);
            assert!(before.Mask == now.Mask && now.Mask.count_ones() > 1);
        }
    }
}
