//! Where the threads go on which the driver compiles again beside the game.
//!
//! What a program came to be used for the driver sees while it runs, and it compiles some of them once more, better. Direct3D gives it threads for that, named
//! "D3D Background Thread" and a number, which take a processor only where nobody else wants it. But a core has two, which share its caches and units, a busy
//! chip runs slower, and with path tracing they were seen to have 2 to 5 processors for minutes. Direct3D can be told to leave it only where Windows is set up
//! for developers. The older layer kept them on the last core: a street took 24.3 ms a frame in place of 25.3 there (`larp-gpu`'s `driverthreads.rs`).
//!
//! `LARP_PC_DRIVER_THREADS=one` or `two`: they have the last core, or the last two, of the chip the engine's workers are on, or of the only one. What they do
//! takes longer then, and so do the gigabytes they need for a large program. `any`, as it is without: wherever the process' threads may go. In a scene both
//! ways can take turns (`driver=` in `LARP_PC_TURNS`, [`super::turns`]). The log says how much they had.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{OpenThread, SetThreadSelectedCpuSets, THREAD_SET_LIMITED_INFORMATION};

/// So often somebody looks which there are.
const LOOKS: Duration = Duration::from_secs(5);
/// With turns: these begin and end at any time.
const LOOKS_IN_TURNS: Duration = Duration::from_secs(1);
/// A chip with fewer processors has none to give away.
const LEAST: usize = 12;

/// How many cores they have between them (0: wherever they like).
static CORES: AtomicU32 = AtomicU32::new(0);
/// What they took since the last line, in microseconds, and how many there are.
static TOOK: AtomicU64 = AtomicU64::new(0);
static THREADS: AtomicU32 = AtomicU32::new(0);

pub(super) fn cores(text: &str) -> Option<u32> {
    match text.trim() {
        "any" => Some(0),
        "one" => Some(1),
        "two" => Some(2),
        _ => None,
    }
}

/// From now on they have so many cores.
pub(super) fn have(cores: u32) {
    CORES.store(cores, Relaxed);
}

/// Those for so many cores, each with two processors that Windows numbers side by side. (None: anywhere.)
fn last(chip: &[u32], cores: u32) -> &[u32] {
    if chip.len() < LEAST { &[] } else { &chip[chip.len() - 2 * cores as usize..] }
}

fn place(thread: u32, on: &[u32]) {
    // SAFETY: a handle for the one call, closed behind it, and as many numbers as it says.
    unsafe {
        let thread = OpenThread(THREAD_SET_LIMITED_INFORMATION, 0, thread);
        if !thread.is_null() {
            SetThreadSelectedCpuSets(thread, if on.is_empty() { std::ptr::null() } else { on.as_ptr() }, on.len() as u32);
            CloseHandle(thread);
        }
    }
}

/// What is known of each: how many cores it was given, and the time it had taken.
#[derive(Default)]
struct Known(HashMap<u32, (u32, Duration)>);

impl Known {
    /// `now`: all there are and the time each has taken. Which are to be placed for `cores`, and what all took since the last time.
    fn look(&mut self, now: &[(u32, Duration)], cores: u32) -> (Vec<u32>, Duration) {
        self.0.retain(|id, _| now.iter().any(|(is, _)| is == id));
        let (mut placed, mut took) = (Vec::new(), Duration::ZERO);
        for &(id, time) in now {
            // (What a new one did before it was seen counts for nothing: nobody knows when that was.)
            let (had, before) = self.0.insert(id, (cores, time)).unwrap_or((0, time));
            took += time.saturating_sub(before);
            if had != cores {
                placed.push(id);
            }
        }
        (placed, took)
    }
}

/// `chip`: the processors of the one the engine's workers are on.
pub(super) fn install(chip: Vec<u32>, turns: bool) {
    let watch = move || {
        let mut known = Known::default();
        loop {
            std::thread::sleep(if turns { LOOKS_IN_TURNS } else { LOOKS });
            let (now, cores) = (crate::render::driver_threads(), CORES.load(Relaxed));
            let (placed, took) = known.look(&now, cores);
            placed.into_iter().for_each(|thread| place(thread, last(&chip, cores)));
            TOOK.fetch_add(took.as_micros() as u64, Relaxed);
            THREADS.store(now.len() as u32, Relaxed);
        }
    };
    if let Err(why) = std::thread::Builder::new().name("driver's threads".into()).spawn(watch) {
        tracing::warn!(%why, "the engine: nobody looks after the driver's threads");
    }
}

/// How much they had since the last line, if it is worth one.
pub(crate) fn line() -> Option<String> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let since = LAST.lock().unwrap_or_else(PoisonError::into_inner).replace(Instant::now())?.elapsed();
    let processors = TOOK.swap(0, Relaxed) as f64 / 1e6 / since.as_secs_f64().max(1e-3);
    (processors >= 0.05).then(|| format!("the driver compiles again beside the game: {processors:.1} processors' time on {} threads", THREADS.load(Relaxed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_cores_of_a_chip_are_theirs() {
        let chip: Vec<u32> = (100..116).collect();
        assert_eq!([0, 1, 2].map(|cores| last(&chip, cores).to_vec()), [vec![], vec![114, 115], vec![112, 113, 114, 115]]);
        assert!(last(&chip[..8], 2).is_empty() && last(&[], 1).is_empty());
        assert_eq!(["any", " one", "two", "three", ""].map(cores), [Some(0), Some(1), Some(2), None, None]);
    }

    #[test]
    fn each_is_placed_once_and_only_what_it_did_since_counts() {
        let s = Duration::from_secs;
        let mut known = Known::default();
        // As usual nobody is placed anywhere.
        assert_eq!(known.look(&[(1, s(50)), (2, s(3))], 0), (vec![], s(0)));
        assert_eq!(known.look(&[(1, s(52)), (2, s(4))], 2), (vec![1, 2], s(3)));
        // One is gone and another has come.
        assert_eq!(known.look(&[(2, s(5)), (3, s(9))], 2), (vec![3], s(1)));
        assert_eq!(known.look(&[(2, s(5)), (3, s(9))], 0), (vec![2, 3], s(0)));
        assert_eq!(known.look(&[], 0), (vec![], s(0)));
    }

    #[test]
    fn a_thread_can_be_placed_and_let_go() {
        // SAFETY: a plain question.
        let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        let chips = super::super::turns::chips();
        place(me, &chips[0][..1]);
        place(me, &[]);
        // (And one that is long gone does no harm.)
        place(u32::MAX - 3, &chips[0]);
    }
}
