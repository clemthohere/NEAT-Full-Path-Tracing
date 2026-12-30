//! What Windows has moved out of the card's memory, and when it is to come back (`docs/PC_RENDER.md`, "The files' textures").
//!
//! When there is not enough of the card's memory for everybody, Windows puts some of the game's into ordinary memory, the files' textures first
//! ([`super::card::stays`]), and may leave it there once there is room again. The card reads that over the bus from then on, many times slower. DXGI
//! counts it as if it still lay on the card; Task Manager's GPU Process Memory counters (`Dedicated Usage` and `Shared Usage`) know better. Nobody
//! can tell Windows to bring a heap back. But what is made anew while there is room lies on the card. So the files' textures move into new heaps
//! then ([`super::files_card`]), and the old ones go.
//!
//! The counters are asked for on a thread of their own, and only when the card's memory has been short: on a card with room for everything nobody asks.
//! Wine and unified-memory (UMA / BIOS-carveout APU) adapters have no separate local segment to demote and skip tracking.
//!
//! `LARP_PC_RENDER_FETCH_BACK=0` leaves them where they are. `=<MiB>` acts as if Windows had moved so many out, once, to see that the move does no harm.
//!
//! From Darner by TrustNo1 (commits dadeba34 and 8217d0a5, GPL-3.0-or-later), by way of Tequila v0.8.1 / v1.0.0. That it asks only when memory has
//! been short, and tries again when room ran out on the way, is NEAT's.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::LUID;
use windows_sys::Win32::System::Performance::*;

use super::card;

/// How often the counters are read, and how many times after the card's memory was short last.
const EVERY: Duration = Duration::from_secs(3);
const AFTER: u32 = 40;
/// A missed reading must not count toward the time spent waiting for steady headroom.
const FRESH_FOR: Duration = EVERY.saturating_mul(2);
/// Less than this is not spoken of: the two answers it is the difference of are not from the same moment, and a little is always outside.
pub(crate) const WORTH_A_WORD: u64 = 64 << 20;
/// With so much more outside than what stayed there the last time, and so much room for so long, textures move.
const OUTSIDE: u64 = 192 << 20;
const ROOM: u64 = 384 << 20;
const STEADY: Duration = Duration::from_secs(10);
/// With less room than this on the way they stop: a new heap would be the next one to be moved out.
const TIGHT: u64 = 64 << 20;

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub(super) bytes: u64,
    pub(super) at: Instant,
    pub(super) valid_since: Instant,
}

impl Sample {
    pub(super) fn fresh(self, now: Instant) -> bool {
        now.checked_duration_since(self.at).is_some_and(|age| age <= FRESH_FOR)
    }
}

static LAST: Mutex<Option<Sample>> = Mutex::new(None);
/// What the last reading that came to anything said, however long ago that was.
static KNOWN: AtomicU64 = AtomicU64::new(0);
static PRETENDED: AtomicU64 = AtomicU64::new(0);
static WAS_SHORT: AtomicBool = AtomicBool::new(false);

/// A fresh estimate, or no estimate yet (or any more).
pub(super) fn sample() -> Option<Sample> {
    let last = *LAST.lock().unwrap_or_else(|e| e.into_inner());
    last.filter(|s| s.fresh(Instant::now()))
}

/// Bytes of the card's memory that Windows has moved out, if they are worth a word.
pub(crate) fn bytes() -> Option<u64> {
    let pretended = PRETENDED.load(Relaxed);
    let current = if pretended != 0 { pretended } else { sample().map_or(0, |s| s.bytes) };
    Some(current).filter(|&bytes| bytes >= WORTH_A_WORD)
}

/// To decide by where more of the card's memory is taken: a reading that failed or is overdue does not say that Windows brought anything back, so the
/// last one holds until there is another. (Before the first: nothing, as where nobody can tell.)
#[allow(dead_code)]
pub(super) fn known() -> u64 {
    let pretended = PRETENDED.load(Relaxed);
    if pretended != 0 { pretended } else { KNOWN.load(Relaxed) }
}

/// Takes a reading (`None`: it failed) for all who ask.
fn publish(last: &Mutex<Option<Sample>>, known: &AtomicU64, at: Instant, bytes: Option<u64>) {
    let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
    *last = updated(*last, at, bytes);
    if let Some(bytes) = bytes {
        known.store(bytes, Relaxed);
    }
}

fn updated(last: Option<Sample>, at: Instant, bytes: Option<u64>) -> Option<Sample> {
    Some(Sample {
        bytes: bytes?,
        at,
        valid_since: last.filter(|s| s.fresh(at)).map_or(at, |s| s.valid_since),
    })
}

/// What `LARP_PC_RENDER_FETCH_BACK` says: nothing, or so many MiB.
fn asked() -> Option<u64> {
    static ASKED: OnceLock<Option<u64>> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var("LARP_PC_RENDER_FETCH_BACK").ok()?.trim().parse().ok())
}

/// Some times a second: whether the memory of this card is short. From the first time it is, somebody looks at what lies outside.
pub(super) fn look(card_luid: impl FnOnce() -> LUID, short: bool) {
    static BEGUN: Once = Once::new();
    match asked() {
        Some(0) => {}
        Some(pretended) => PRETENDED.store(pretended << 20, Relaxed),
        None if short => {
            WAS_SHORT.store(true, Relaxed);
            BEGUN.call_once(|| {
                if card::on_wine() || card::is_uma() {
                    return;
                }
                let card = card_luid();
                if let Err(why) = std::thread::Builder::new().name("pc-strayed".into()).spawn(move || watch(card)) {
                    tracing::warn!("PC renderer: nobody looks at what Windows moves out of the card's memory: {why}");
                }
            });
        }
        None => {}
    }
}

fn watch(luid: LUID) {
    let (mut counter, mut state, mut left) = (None, State::default(), 0);
    loop {
        std::thread::sleep(EVERY);
        left = if WAS_SHORT.swap(false, Relaxed) || bytes().is_some() { AFTER } else { left.saturating_sub(1) };
        if left == 0 {
            continue;
        }
        if counter.is_none() {
            counter = Counter::of(luid);
        }
        let at = Instant::now();
        // Sample DXGI first so monotonic growth during loading leaves `dedicated >= used` instead of inflating `used - dedicated`.
        let groups = card::groups();
        let reading = counter.as_ref().and_then(Counter::read);
        if reading.is_none() {
            // A failed query can no longer make progress: try opening a fresh one next time.
            counter = None;
        }
        let bytes = groups.zip(reading).map(|([[room, used], [non_local_room, beside]], (shared, dedicated))| {
            let short = card::was_short() || room == 0 || used + card::SHORT > room;
            measure(
                Reading { used, dedicated, shared, beside, non_local_room, uma: false, short },
                &mut state,
            )
        });
        publish(&LAST, &KNOWN, at, bytes);
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct State {
    was_short: bool,
    usual_shared: Option<u64>,
}

#[derive(Clone, Copy, Debug)]
struct Reading {
    used: u64,
    dedicated: Option<u64>,
    shared: u64,
    beside: u64,
    non_local_room: u64,
    uma: bool,
    short: bool,
}

/// A real local-to-system demotion appears simultaneously as a deficit of `Dedicated Usage` below DXGI's `LOCAL` usage and as an excess of
/// `Shared Usage` above DXGI's `NON_LOCAL` usage plus the process's non-DXGI shared baseline. While no local deficit of [`WORTH_A_WORD`] exists,
/// any change in `shared - beside` (startup upscaler/driver buffers or later DLSS/Frame Generation mode switches) updates that baseline.
fn measure(s: Reading, state: &mut State) -> u64 {
    if card::shares_memory(s.uma, Some([[0, s.used], [s.non_local_room, s.beside]])) {
        return 0;
    }
    let Some(dedicated) = s.dedicated else {
        let mut fallback = (state.was_short, state.usual_shared);
        let bytes = outside(s.shared, s.beside, s.short, &mut fallback);
        (state.was_short, state.usual_shared) = fallback;
        return bytes;
    };
    let more = s.shared.saturating_sub(s.beside);
    state.was_short |= s.short;
    let local_deficit = s.used.saturating_sub(dedicated);
    if local_deficit < WORTH_A_WORD {
        state.usual_shared = Some(more);
        return 0;
    }
    let least = match state.usual_shared {
        Some(u) => u.min(more),
        None => more.saturating_sub(local_deficit),
    };
    state.usual_shared = Some(least);
    local_deficit.min(more - least)
}

/// Fallback when only `Shared Usage` is available: before the card's memory was ever short, nothing of ours was put away for want of room, so what
/// grows in `shared` while the game, DLSS and the driver start is what is usually there. Once memory has been short, only a lower figure
/// updates that baseline, and anything above it counts as moved out by Windows.
fn outside(shared: u64, beside: u64, short: bool, state: &mut (bool, Option<u64>)) -> u64 {
    let more = shared.saturating_sub(beside);
    state.0 |= short;
    if !state.0 {
        state.1 = Some(more);
        return 0;
    }
    let least = state.1.map_or(more, |u| u.min(more));
    state.1 = Some(least);
    more - least
}

/// `\GPU Process Memory(..)\Shared Usage` and `Dedicated Usage` of this process, sampled in one query. Its query is closed with it.
struct Counter {
    query: PDH_HQUERY,
    shared: PDH_HCOUNTER,
    dedicated: Option<PDH_HCOUNTER>,
}

impl Counter {
    fn of(card: LUID) -> Option<Counter> {
        let prefix = format!(
            "\\GPU Process Memory(pid_{}_luid_0x{:08X}_0x{:08X}_phys_0)\\",
            std::process::id(),
            card.HighPart,
            card.LowPart
        );
        let wide = |name: &str| format!("{prefix}{name}\0").encode_utf16().collect::<Vec<u16>>();
        let shared_path = wide("Shared Usage");
        let dedicated_path = wide("Dedicated Usage");
        let mut it = Counter { query: std::ptr::null_mut(), shared: std::ptr::null_mut(), dedicated: None };
        // SAFETY: room for the handles, and null-terminated UTF-16 counter paths.
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut it.query) != 0 {
                return None;
            }
            (PdhAddEnglishCounterW(it.query, shared_path.as_ptr(), 0, &mut it.shared) == 0).then_some(())?;
            let mut dedicated = std::ptr::null_mut();
            if PdhAddEnglishCounterW(it.query, dedicated_path.as_ptr(), 0, &mut dedicated) == 0 {
                it.dedicated = Some(dedicated);
            }
        }
        it.read().map(|_| it)
    }

    fn read(&self) -> Option<(u64, Option<u64>)> {
        let value_of = |counter: PDH_HCOUNTER| -> Option<u64> {
            let mut value = PDH_FMT_COUNTERVALUE::default();
            // SAFETY: a counter of `self.query` after `PdhCollectQueryData`, asked for as a 64-bit integer.
            unsafe {
                let good = PdhGetFormattedCounterValue(counter, PDH_FMT_LARGE, std::ptr::null_mut(), &mut value) == 0
                    && matches!(value.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA);
                good.then(|| counter_bytes(value.Anonymous.largeValue)).flatten()
            }
        };
        // SAFETY: `self.query` is open and read exclusively by its owner.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let shared = value_of(self.shared)?;
        let dedicated = self.dedicated.and_then(value_of);
        Some((shared, dedicated))
    }
}

fn counter_bytes(value: i64) -> Option<u64> {
    u64::try_from(value).ok()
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
        let mut state = (false, None);
        let seen = [(1748, 1720), (1717, 1689), (2607, 1745), (1773, 1745)].map(|(shared, beside)| outside(shared, beside, true, &mut state));
        assert_eq!(seen, [0, 0, 834, 0]);
    }

    #[test]
    fn a_reading_expires_after_two_periods_and_failure_breaks_continuity() {
        let start = Instant::now();
        let first = updated(None, start, Some(100)).unwrap();
        assert!(first.fresh(start + FRESH_FOR));
        assert!(!first.fresh(start + FRESH_FOR + Duration::from_millis(1)));
        let later = start + EVERY;
        let next = updated(Some(first), later, Some(120)).unwrap();
        assert_eq!(next.valid_since, start);
        assert_eq!(next.bytes, 120);
        assert!(updated(Some(next), later + EVERY, None).is_none());
        let retry = updated(None, later + EVERY * 2, Some(130)).unwrap();
        assert_eq!(retry.valid_since, later + EVERY * 2);
        let expired = later + FRESH_FOR + Duration::from_millis(1);
        let after_gap = updated(Some(next), expired, Some(140)).unwrap();
        assert_eq!(after_gap.valid_since, expired);
    }

    #[test]
    fn a_failed_reading_leaves_what_was_known() {
        let (last, known, start) = (Mutex::new(None), AtomicU64::new(0), Instant::now());
        let away = 2 * WORTH_A_WORD;
        publish(&last, &known, start, Some(away));
        assert_eq!(known.load(Relaxed), away);
        publish(&last, &known, start + EVERY, None);
        assert!(last.lock().unwrap().is_none());
        assert_eq!(known.load(Relaxed), away);
        publish(&last, &known, start + EVERY * 2, Some(away));
        assert!(!last.lock().unwrap().unwrap().fresh(start + EVERY * 9));
        assert_eq!(known.load(Relaxed), away);
        publish(&last, &known, start + EVERY * 10, Some(0));
        assert_eq!(known.load(Relaxed), 0);
    }

    #[test]
    fn a_negative_counter_is_not_a_zero_reading() {
        assert_eq!(counter_bytes(-1), None);
        assert_eq!(counter_bytes(0), Some(0));
        assert_eq!(counter_bytes(123), Some(123));
    }

    #[test]
    fn what_grows_before_memory_was_ever_short_is_part_of_what_is_usually_there() {
        let mut state = (false, None);
        assert_eq!(outside(1538, 1510, false, &mut state), 0);
        assert_eq!(outside(2414, 1583, false, &mut state), 0);
        assert_eq!(outside(2617, 1786, true, &mut state), 0);
        assert_eq!(outside(2917, 1786, true, &mut state), 300);
        assert_eq!(outside(2617, 1786, false, &mut state), 0);
        assert_eq!(outside(1814, 1786, false, &mut state), 0);
        assert_eq!(outside(2014, 1786, true, &mut state), 200);
    }

    #[test]
    fn dedicated_usage_catches_never_short_eviction_and_ignores_post_short_shared_growth() {
        let mut state = State::default();
        let discrete = |used_mb, ded_mb: Option<u64>, shared_mb, beside_mb, short| Reading {
            used: used_mb * MIB,
            dedicated: ded_mb.map(|d| d * MIB),
            shared: shared_mb * MIB,
            beside: beside_mb * MIB,
            non_local_room: 16_384 * MIB,
            uma: false,
            short,
        };
        assert_eq!(measure(discrete(1981, Some(2010), 1538, 1510, false), &mut state), 0);
        assert_eq!(measure(discrete(2450, Some(2450), 2414, 1583, false), &mut state), 0);
        assert_eq!(measure(discrete(8000, Some(7616), 2798, 1583, false), &mut state), 384 * MIB);
        assert_eq!(measure(discrete(8000, Some(8000), 2414, 1583, false), &mut state), 0);
        assert_eq!(measure(discrete(6500, Some(6500), 2414, 1583, true), &mut state), 0);
        assert_eq!(measure(discrete(6650, Some(6660), 2664, 1583, false), &mut state), 0);
        assert_eq!(measure(discrete(6850, Some(6650), 2864, 1583, true), &mut state), 200 * MIB);
        assert_eq!(measure(discrete(6850, Some(6850), 2664, 1583, false), &mut state), 0);
        assert_eq!(measure(discrete(6978, Some(6850), 2664, 1583, false), &mut state), 0);
        let mut fallback = State::default();
        assert_eq!(measure(discrete(2000, None, 2414, 1583, false), &mut fallback), 0);
        assert_eq!(measure(discrete(6800, None, 2714, 1583, true), &mut fallback), 300 * MIB);
    }

    #[test]
    fn bios_carveout_uma_adapters_never_report_shared_overflow_as_evicted() {
        let mut state = State::default();
        let carveout_no_nonlocal = Reading {
            used: 5120 * MIB,
            dedicated: Some(2048 * MIB),
            shared: 3072 * MIB,
            beside: 0,
            non_local_room: 0,
            uma: false,
            short: true,
        };
        assert_eq!(measure(carveout_no_nonlocal, &mut state), 0);
        let explicit_uma = Reading { non_local_room: 8192 * MIB, uma: true, ..carveout_no_nonlocal };
        assert_eq!(measure(explicit_uma, &mut state), 0);
    }

    #[test]
    fn they_come_back_once_there_is_room_and_not_for_what_stays() {
        let (mut r, begin) = (Return::default(), Instant::now());
        let room = 8 << 30;
        let at = |r: &mut Return, second, outside, free| r.look(begin + Duration::from_secs(second), outside * MIB, [room - free * MIB, room]).is_some();
        assert!(!at(&mut r, 0, 100, 2000) && !at(&mut r, 20, 100, 2000));
        assert!(!at(&mut r, 21, 900, 300) && !at(&mut r, 40, 900, 300));
        assert!(!at(&mut r, 41, 900, 500) && !at(&mut r, 45, 900, 300) && !at(&mut r, 46, 900, 500) && !at(&mut r, 55, 900, 500));
        assert_eq!(r.since(), None);
        assert!(at(&mut r, 56, 900, 500));
        assert_eq!(r.since(), Some(begin + Duration::from_secs(56)));
        assert!(!at(&mut r, 57, 900, 70) && r.since().is_some());
        assert!(at(&mut r, 58, 900, 60) && r.since().is_none());
        assert!(!at(&mut r, 59, 700, 500) && at(&mut r, 69, 700, 500));
        r.is_done(begin + Duration::from_secs(80));
        assert!(r.since().is_none() && !at(&mut r, 85, 300, 500) && at(&mut r, 90, 300, 500));
        assert!(!at(&mut r, 91, 300, 500) && !at(&mut r, 110, 300, 500) && !at(&mut r, 130, 480, 500) && r.back == Back::No);
        assert!(!at(&mut r, 131, 492, 500) && at(&mut r, 141, 492, 500));
        r.is_done(begin + Duration::from_secs(142));
        assert!(at(&mut r, 152, 300, 500));
        assert!(!at(&mut r, 153, 0, 500) && !at(&mut r, 154, 200, 500) && at(&mut r, 164, 200, 500));
        let mut r = Return::default();
        r.is_done(begin);
        assert_eq!(r.back, Back::No);
    }

    #[test]
    fn windows_knows_what_this_process_has() {
        let Some(gpu) = Gpu::get() else { return };
        // SAFETY: a plain question.
        let luid = unsafe { gpu.device.GetAdapterLuid() };
        let counter = Counter::of(luid).expect("the counter of this process");
        let (shared, dedicated) = counter.read().expect("its value");
        println!(
            "{} MiB of the PC's memory for the card, {:?} MiB on the card itself",
            shared >> 20,
            dedicated.map(|d| d >> 20)
        );
    }
}
