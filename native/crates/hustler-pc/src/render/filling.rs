//! What compiling takes of the PC's memory, and an end to it before the PC stands still (`docs/PC_RENDER.md`, "Pipelines before play").
//!
//! A driver's compiler can take memory over a single program until there is none left. Windows then puts away what everybody else has, and nothing on
//! the PC answers any more, for minutes. Nobody can stop a compiler but by ending its process. So the process that compiles looks at itself, and ends as
//! one that crashed does when most of the PC's memory is its own and little is left. Whoever started it goes on from there ([`super::broken`]): what was
//! in hand is made alone, and what does it again alone is left out from then on.
//!
//! Many threads take much without any fault, and the driver gives nothing back while its process lives: 30 threads had 9.8 GB for the whole list, and 7.8
//! behind a quarter of it. So long before that end the process begins nothing more, ends what it has in hand, and has another one go on
//! ([`Memory::is_filling`]). Only a compiler that finds no end is still at work when it comes to the other rule, and it is alone in hand then.
//!
//! The end is from Darner by TrustNo1 (GPL-3.0-or-later), by way of Tequila 0.8.1.
use std::time::Duration;

use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use crate::system::gone;

/// Windows' own error for a process that finds no memory: one of those for which another process goes on.
const NO_MEMORY: u32 = 0xc000_0017;
const LOOK: Duration = Duration::from_millis(100);
/// With less than this to give (memory and page file), Windows soon refuses it to everybody.
const PROMISE: u64 = 2 << 30;
/// What a thread that compiles is given: with 30 of them the whole list took 9.8 GB, a third of one for each.
const HAND: u64 = 384 << 20;
/// This much is a compiler that finds no end, however much the PC has.
const ENDLESS: u64 = 16 << 30;

/// Bytes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Memory {
    /// What this process alone has, in the PC's memory or put away.
    pub(super) own: u64,
    /// The PC's, all of it and what is free.
    all: u64,
    pub(super) free: u64,
    /// What Windows can still give.
    promise: u64,
}

impl Memory {
    pub(super) fn now() -> Option<Memory> {
        let mut own = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        // SAFETY: questions about this process and the system; both structures say how large they are.
        unsafe {
            if !K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut own).cast::<PROCESS_MEMORY_COUNTERS>(), own.cb).as_bool() {
                return None;
            }
            let mut all: MEMORYSTATUSEX = std::mem::zeroed();
            all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            let known = GlobalMemoryStatusEx(&mut all) != 0;
            known.then_some(Memory { own: own.PrivateUsage as u64, all: all.ullTotalPhys, free: all.ullAvailPhys, promise: all.ullAvailPageFile })
        }
    }

    /// This process has far more than it ever needs, or it fills the PC and that is nearly full. (Where others fill it, an end of this one would not
    /// help for long.)
    pub(super) fn is_too_much(&self) -> bool {
        self.own >= ENDLESS || self.own >= self.all / 4 * 3 && self.is_scarce() || self.own >= self.all / 2 && self.promise < PROMISE
    }

    /// It is on its way there, with nothing wrong: time for another process that begins with nothing.
    pub(super) fn is_filling(&self) -> bool {
        self.own >= ENDLESS / 4 * 3 || self.own >= self.all / 2 && self.is_scarce()
    }

    /// For how many more threads that compile there is room beside a game, which itself and all others go on with what they have.
    pub(super) fn hands(&self) -> usize {
        let room = self.free.saturating_sub(self.all / 8).min(self.promise.saturating_sub(2 * PROMISE));
        (room / HAND) as usize
    }

    /// Windows can still give memory (4 GB and more), so a driver that refuses everything for want of it has a fault of its own.
    pub(super) fn is_there(&self) -> bool {
        self.promise >= 2 * PROMISE
    }

    fn is_scarce(&self) -> bool {
        self.free < self.all / 8
    }
}

/// From now on this process ends when `too_much` says so of its memory.
pub(super) fn watch(too_much: impl Fn(&Memory) -> bool + Send + 'static) {
    let look = move || {
        // SAFETY: this thread. (Its look is short, and has to come through where all others compile.)
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
        loop {
            std::thread::sleep(LOOK);
            let Some(now) = Memory::now().filter(|now| too_much(now)) else { continue };
            let [own, all, free, promise] = [now.own, now.all, now.free, now.promise].map(|bytes| bytes >> 20);
            tracing::warn!(
                "PC renderer: the driver's compiler has taken {own} MiB of this PC's {all}, {free} are free and Windows can give {promise}: this process ends \
                 before the PC stands still"
            );
            gone(NO_MEMORY);
        }
    };
    if let Err(why) = std::thread::Builder::new().name("pc-memory".into()).spawn(look) {
        tracing::warn!("PC renderer: nobody looks at what compiling takes of the memory: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_ends_only_where_it_fills_the_pc_itself() {
        const GB: u64 = 1 << 30;
        let too_much = |own, free, promise| Memory { own: own * GB, all: 16 * GB, free: free * GB, promise: promise * GB }.is_too_much();
        assert!(too_much(12, 1, 8) && !too_much(11, 1, 8));
        // There is room left, for the PC and in the page file.
        assert!(!too_much(12, 3, 8) && !too_much(9, 2, 2));
        // The page file is as good as full, whatever is free now.
        assert!(too_much(9, 4, 1));
        // Another program has it.
        assert!(!too_much(3, 1, 1) && !too_much(7, 0, 0));
        // A PC with much more is not filled first.
        let large = |own| Memory { own: own * GB, all: 128 * GB, free: 90 * GB, promise: 100 * GB }.is_too_much();
        assert!(large(16) && !large(15));
    }

    #[test]
    fn another_goes_on_long_before_that() {
        const GB: u64 = 1 << 30;
        let of = |own, all, free| Memory { own: own * GB, all: all * GB, free: free * GB, promise: 30 * GB };
        // What 30 threads had of a PC with 16 GB behind a quarter of the list: no fault of anybody's.
        let healthy = of(8, 16, 1);
        assert!(healthy.is_filling() && !healthy.is_too_much());
        // With room, or where another program has it, it goes on.
        assert!(!of(9, 16, 3).is_filling() && !of(7, 16, 0).is_filling());
        // However much there is, it does not come near the end by itself.
        assert!(of(12, 128, 90).is_filling() && !of(11, 128, 90).is_filling());
    }

    #[test]
    fn helpers_come_only_where_there_is_memory_for_them() {
        const GB: u64 = 1 << 30;
        let hands = |all, free, promise| Memory { own: 7 * GB, all: all * GB, free: free * GB, promise: promise * GB }.hands();
        // A PC with 16 GB keeps two of them free, and one with 64 GB has room for more than it has processors.
        assert_eq!([2, 3, 5].map(|free| hands(16, free, 20)), [0, 2, 8]);
        assert!(hands(64, 40, 60) > 30);
        // Windows can hardly give more, whatever is free now.
        assert_eq!((hands(16, 8, 4), hands(16, 8, 5)), (0, 2));
        let there = |promise| Memory { own: GB, all: 16 * GB, free: GB, promise: promise * GB }.is_there();
        assert!(there(4) && !there(3));
    }

    #[test]
    fn it_knows_its_own() {
        let before = Memory::now().unwrap();
        assert!(before.own > 0 && before.free <= before.all && before.all > 0 && before.promise > 0);
        // (Asked for and not touched: that counts, and costs the PC nothing.)
        let more = std::hint::black_box(Vec::<u8>::with_capacity(512 << 20));
        assert!(Memory::now().unwrap().own >= before.own + (256 << 20));
        drop(more);
    }
}
