//! What Windows has moved out of the card's memory, and when it is to come back (`docs/PC_RENDER.md`, "The files' textures").
//!
//! When there is not enough of the card's memory for everybody, Windows puts some of the game's into ordinary memory, the files' textures first
//! ([`super::card::stays`]), and may leave it there once there is room again. The card reads that over the bus from then on, many times slower. DXGI
//! counts it as if it still lay on the card; the counter Task Manager shows knows better. Nobody can tell Windows to bring a heap back. But what is made
//! anew while there is room lies on the card. So the files' textures move into new heaps then ([`super::files_card`]), and the old ones go.
//!
//! The counter is asked for on a thread of its own, and only when the card's memory has been short: on a card with room for everything nobody asks.
//!
//! `LARP_PC_RENDER_FETCH_BACK=0` leaves them where they are. `=<MiB>` acts as if Windows had moved so many out, once, to see that the move does no harm.
//!
//! From Darner by TrustNo1 (GPL-3.0-or-later), by way of Tequila 0.8.1. That it asks only when memory has been short, and tries again when room ran out
//! on the way, is ours.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::LUID;
use windows_sys::Win32::System::Performance::*;

use super::card;

/// How often the counter is read, and how many times after the card's memory was short last.
const EVERY: Duration = Duration::from_secs(3);
const AFTER: u32 = 40;
/// Less than this is not spoken of: the two answers it is the difference of are not from the same moment, and a little is always outside.
const WORTH_A_WORD: u64 = 64 << 20;
/// With so much more outside than what stayed there the last time, and so much room for so long, textures move.
const OUTSIDE: u64 = 192 << 20;
const ROOM: u64 = 384 << 20;
const STEADY: Duration = Duration::from_secs(10);
/// With less room than this on the way they stop: a new heap would be the next one to be moved out.
const TIGHT: u64 = 64 << 20;

static BYTES: AtomicU64 = AtomicU64::new(0);
static WAS_SHORT: AtomicBool = AtomicBool::new(false);

/// Bytes of the card's memory that Windows has moved out, if they are worth a word.
pub(crate) fn bytes() -> Option<u64> {
    Some(BYTES.load(Relaxed)).filter(|&bytes| bytes >= WORTH_A_WORD)
}

/// What `LARP_PC_RENDER_FETCH_BACK` says: nothing, or so many MiB.
fn asked() -> Option<u64> {
    static ASKED: OnceLock<Option<u64>> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var("LARP_PC_RENDER_FETCH_BACK").ok()?.trim().parse().ok())
}

/// Some times a second: whether the memory of this card is short. From the first time it is, somebody looks at what lies outside.
pub(super) fn look(card: impl FnOnce() -> LUID, short: bool) {
    static BEGUN: Once = Once::new();
    match asked() {
        Some(0) => {}
        Some(pretended) => BYTES.store(pretended << 20, Relaxed),
        None if short => {
            WAS_SHORT.store(true, Relaxed);
            BEGUN.call_once(|| {
                let card = card();
                if let Err(why) = std::thread::Builder::new().name("pc-strayed".into()).spawn(move || watch(card)) {
                    tracing::warn!("PC renderer: nobody looks at what Windows moves out of the card's memory: {why}");
                }
            });
        }
        None => {}
    }
}

fn watch(card: LUID) {
    let (mut counter, mut usual, mut left) = (None, WORTH_A_WORD, 0);
    loop {
        std::thread::sleep(EVERY);
        left = if WAS_SHORT.swap(false, Relaxed) || bytes().is_some() { AFTER } else { left.saturating_sub(1) };
        if left == 0 {
            continue;
        }
        if counter.is_none() {
            counter = Counter::of(card);
        }
        let Some((shared, [_, _, beside])) = counter.as_ref().and_then(Counter::read).zip(card::memory()) else { continue };
        BYTES.store(outside(shared, beside, &mut usual), Relaxed);
    }
}

/// The counter has `shared`, DXGI `beside`. A little more is always there, for what is none of ours to place: the least there ever was.
fn outside(shared: u64, beside: u64, usual: &mut u64) -> u64 {
    let more = shared.saturating_sub(beside);
    *usual = more.min(*usual);
    more - *usual
}

/// `\GPU Process Memory(..)\Shared Usage` of this process. Its query is closed with it.
struct Counter {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Counter {
    fn of(card: LUID) -> Option<Counter> {
        let (pid, high, low) = (std::process::id(), card.HighPart, card.LowPart);
        let path = format!("\\GPU Process Memory(pid_{pid}_luid_0x{high:08X}_0x{low:08X}_phys_0)\\Shared Usage\0");
        let path: Vec<u16> = path.encode_utf16().collect();
        let mut it = Counter { query: std::ptr::null_mut(), counter: std::ptr::null_mut() };
        // SAFETY: room for both handles, and a text with an end.
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut it.query) != 0 {
                return None;
            }
            (PdhAddEnglishCounterW(it.query, path.as_ptr(), 0, &mut it.counter) == 0).then_some(())?;
        }
        it.read().map(|_| it)
    }

    fn read(&self) -> Option<u64> {
        let mut value = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: the query's own counter, and room for its value, which is asked for as a large number and read as one.
        unsafe {
            let good = PdhCollectQueryData(self.query) == 0
                && PdhGetFormattedCounterValue(self.counter, PDH_FMT_LARGE, std::ptr::null_mut(), &mut value) == 0
                && matches!(value.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA);
            good.then(|| value.Anonymous.largeValue.max(0) as u64)
        }
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        if !self.query.is_null() {
            // SAFETY: opened above, and nobody has it any more.
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

// ---- When they come back -----------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Back {
    #[default]
    No,
    /// There is something to bring back and room for it, since then.
    Wanted(Instant),
    /// All heaps from before then are emptied, for so much that was outside.
    Moving(Instant, u64),
    /// They were, then: soon the counter says what it brought.
    Over(Instant, u64),
}

/// Whether the files' textures move into new memory just now.
#[derive(Default)]
pub(super) struct Return {
    back: Back,
    /// So much was still outside after the last time: something else than those textures.
    stayed: u64,
}

impl Return {
    /// Looks at it anew: so many bytes are outside, and so many are the game's of those Windows gives it. What the log is to say of it.
    pub(super) fn look(&mut self, now: Instant, outside: u64, [used, room]: [u64; 2]) -> Option<String> {
        let wanted = outside >= self.stayed + OUTSIDE && used + ROOM <= room;
        let mib = outside >> 20;
        match self.back {
            Back::No if wanted => self.back = Back::Wanted(now),
            Back::No => self.stayed = self.stayed.min(outside),
            Back::Wanted(_) if !wanted => self.back = Back::No,
            Back::Wanted(since) if now - since >= STEADY => {
                self.back = Back::Moving(now, outside);
                return Some(format!("Windows has moved {mib} MiB out of the card's memory, and there is room again: the files' textures move into new memory"));
            }
            // (The oldest heaps go first: the next time those that are left do.)
            Back::Moving(..) if used + TIGHT > room => {
                self.back = Back::No;
                return Some(format!("the files' textures stop moving into new memory: the game has {} of {} MiB again", used >> 20, room >> 20));
            }
            Back::Over(at, before) if now - at >= STEADY => {
                (self.back, self.stayed) = (Back::No, outside);
                return Some(format!("of {} MiB outside the card's memory {mib} are left", before >> 20));
            }
            _ => {}
        }
        None
    }

    /// If they move: out of all heaps from before then.
    pub(super) fn since(&self) -> Option<Instant> {
        if let Back::Moving(since, _) = self.back { Some(since) } else { None }
    }

    /// No heap from before then is left to be emptied.
    pub(super) fn is_done(&mut self, now: Instant) {
        if let Back::Moving(_, outside) = self.back {
            self.back = Back::Over(now, outside);
        }
    }

    /// As if they had been wanted for long enough.
    #[cfg(test)]
    pub(super) fn begin(&mut self) {
        self.back = Back::Moving(Instant::now(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::testgpu::Gpu;
    use super::*;

    const MIB: u64 = 1 << 20;

    #[test]
    fn what_is_always_there_does_not_count() {
        let mut usual = WORTH_A_WORD;
        let mut seen = |shared, beside| outside(shared * MIB, beside * MIB, &mut usual) / MIB;
        // (Before anything else was seen, too: the first look comes when memory is short already.)
        assert_eq!([seen(2607, 1745), seen(1748, 1720), seen(1717, 1689), seen(2607, 1745), seen(1700, 1745)], [798, 0, 0, 834, 0]);
    }

    #[test]
    fn they_come_back_once_there_is_room_and_not_for_what_stays() {
        let (mut r, begin) = (Return::default(), Instant::now());
        let room = 8 << 30;
        let at = |r: &mut Return, second, outside, free| r.look(begin + Duration::from_secs(second), outside * MIB, [room - free * MIB, room]).is_some();
        // Too little is outside; there is no room; there is for a moment.
        assert!(!at(&mut r, 0, 100, 2000) && !at(&mut r, 20, 100, 2000));
        assert!(!at(&mut r, 21, 900, 300) && !at(&mut r, 40, 900, 300));
        assert!(!at(&mut r, 41, 900, 500) && !at(&mut r, 45, 900, 300) && !at(&mut r, 46, 900, 500) && !at(&mut r, 55, 900, 500));
        assert_eq!(r.since(), None);
        assert!(at(&mut r, 56, 900, 500));
        assert_eq!(r.since(), Some(begin + Duration::from_secs(56)));
        // They go on while there is a little, and stop with none; then it begins again.
        assert!(!at(&mut r, 57, 900, 70) && r.since().is_some());
        assert!(at(&mut r, 58, 900, 60) && r.since().is_none());
        assert!(!at(&mut r, 59, 700, 500) && at(&mut r, 69, 700, 500));
        r.is_done(begin + Duration::from_secs(80));
        assert!(r.since().is_none() && !at(&mut r, 85, 300, 500) && at(&mut r, 90, 300, 500));
        // What stayed is no reason to do it again, until more is outside.
        assert!(!at(&mut r, 91, 300, 500) && !at(&mut r, 110, 300, 500) && !at(&mut r, 130, 480, 500) && r.back == Back::No);
        assert!(!at(&mut r, 131, 492, 500) && at(&mut r, 141, 492, 500));
        r.is_done(begin + Duration::from_secs(142));
        assert!(at(&mut r, 152, 300, 500));
        // It went in the meantime: that is the measure from then on.
        assert!(!at(&mut r, 153, 0, 500) && !at(&mut r, 154, 200, 500) && at(&mut r, 164, 200, 500));
        // Without moving nothing is over.
        let mut r = Return::default();
        r.is_done(begin);
        assert_eq!(r.back, Back::No);
    }

    #[test]
    fn windows_knows_what_this_process_has() {
        let Some(gpu) = Gpu::get() else { return };
        // SAFETY: a plain question.
        let card = unsafe { gpu.device.GetAdapterLuid() };
        let counter = Counter::of(card).expect("the counter of this process");
        println!("{} MiB of the PC's memory for the card", counter.read().expect("its value") >> 20);
    }
}
