//! The engine's watchdog hears that the game goes on while a draw waits for the driver's compiler.
//!
//! A thread of the engine's looks once a second at a time that each frame writes. When it is the same thirty times in a row, it takes the game for
//! stuck and ends it with a write to address nought. On a console no frame takes that long. On a PC that has never compiled the engine's pipelines the
//! first frame of a place waits for hundreds of them, one after the other: with six cores at slow clocks for longer than half a minute, and the first
//! start of a new installation ended there.
//!
//! So whoever waits for a pipeline changes that time ([`goes_on`]), again each second it lasts, as long as the driver gets on with them: when it has not
//! begun or finished one for a minute ([`crate::render::pipelines`]), the watchdog does what it always did. Only the watchdog reads the time, and only to
//! see whether it is another.
//!
//! The driver also takes its time where nobody waits for a pipeline: the first frame of the world, with 1,700 new ones, kept it for 20.4 s in the 38 calls
//! that hand its lists over, on 16 cores at full clocks. So while it is at lists it was given ([`hands_over`]), a thread of ours says every second that the
//! game goes on, for [`LONGEST`] at the most; and so does each call that took [`WORTH`], for many such in a row are as long as one.
//!
//! Where the watchdog looks and what it does is from LARP's loader (`larp_loader::watchdog_heartbeat`), whose pipelines feed it in the same way.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};
use std::time::{Duration, Instant};

/// `mov [the time], rax` in the watchdog itself, after a pause that was too long to count, and where the time is.
const WRITES: (usize, &[u8]) = (0x221_5CE6, &[0x48, 0x89, 0x05, 0x4B, 0x06, 0xFA, 0x04]);
const TIME: usize = 0x71B_6338;

/// So often a thread looks whether the driver is at lists, and what took it no longer than that nobody has to know of.
const LOOKS: Duration = Duration::from_secs(1);
/// A driver that has been at them for longer does not come back.
const LONGEST: Duration = Duration::from_secs(180);
/// A call that took so long has come back from work, and no usual one does.
const WORTH: Duration = Duration::from_millis(100);
/// The log has those that took so long.
const TOLD_OF: Duration = Duration::from_secs(3);

/// Where the time is now, once it is known.
static AT: AtomicUsize = AtomicUsize::new(0);
/// How often somebody said that the game goes on.
static TOLD: AtomicU64 = AtomicU64::new(0);
/// For each of the card's queues, since when the driver has been at the lists it was given last ([`clock`]; 0: it is not).
static SINCE: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

/// A draw waits for a pipeline that is being made: the game is not stuck.
pub(crate) fn goes_on() {
    TOLD.fetch_add(1, Relaxed);
    let at = AT.load(Relaxed);
    if at != 0 {
        // SAFETY: the engine's own variable, eight bytes at a multiple of eight, there as long as the program is. The engine writes and compares it only.
        unsafe { &*(at as *const AtomicU64) }.fetch_add(1, Relaxed);
    }
}

/// How often [`goes_on`] was called so far: if that is another number than before, draws waited for the driver in between.
pub(super) fn told() -> u64 {
    TOLD.load(Relaxed)
}

/// Milliseconds since the first question, and never nought.
fn clock() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// The driver gets lists for one of the card's queues. It is through with them when this goes.
pub(crate) struct HandsOver(usize);

/// See [`HandsOver`]. `queue`: its number. (One thread at a time does this for the same queue.)
pub(crate) fn hands_over(queue: usize) -> HandsOver {
    if let Some(since) = SINCE.get(queue) {
        since.store(clock(), Relaxed);
    }
    HandsOver(queue)
}

impl Drop for HandsOver {
    fn drop(&mut self) {
        let Some(since) = SINCE.get(self.0) else { return };
        let took = Duration::from_millis(clock().saturating_sub(since.swap(0, Relaxed)));
        if took >= WORTH {
            goes_on();
        }
        if took >= TOLD_OF {
            tracing::info!("the engine: the driver took {:.1} s for lists of the card's queue {}; its watchdog was told that the game goes on", took.as_secs_f64(), self.0);
        }
    }
}

/// Whether the driver has been at them for long, but not for too long.
fn is_at_it(since: u64, now: u64) -> bool {
    since != 0 && (LOOKS..LONGEST).contains(&Duration::from_millis(now.saturating_sub(since)))
}

/// From now on somebody looks whether the driver is at lists.
pub(super) fn begin() {
    let look = || {
        loop {
            std::thread::sleep(LOOKS);
            let now = clock();
            if SINCE.iter().any(|since| is_at_it(since.load(Relaxed), now)) {
                goes_on();
            }
        }
    };
    if let Err(why) = std::thread::Builder::new().name("driver at lists".into()).spawn(look) {
        tracing::warn!(%why, "the engine: its watchdog does not know when the driver takes its time with lists");
    }
}

/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) {
    // SAFETY: by contract.
    match unsafe { super::seen(base, &[WRITES]) } {
        Ok(()) => AT.store(base + TIME, Relaxed),
        Err(why) => tracing::warn!("the engine: its watchdog does not know when a draw waits for the driver: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_is_where_the_watchdog_writes_it() {
        let [.., a, b, c, d] = *WRITES.1 else { unreachable!() };
        assert_eq!(WRITES.0 + WRITES.1.len() + u32::from_le_bytes([a, b, c, d]) as usize, TIME);
        assert_eq!(TIME % 8, 0);
    }

    #[test]
    fn a_driver_that_is_at_lists_goes_on_for_some_minutes() {
        let at = |seconds: u64| is_at_it(5, 5 + seconds * 1000);
        assert_eq!([0, 1, 20, 179, 180, 1000].map(at), [false, true, true, true, false, false]);
        assert!(!is_at_it(0, 20_000), "it is at none");
        // (Its own number: the renderer's tests hand lists over, too.)
        let last = SINCE.len() - 1;
        let hands = hands_over(last);
        assert_ne!(SINCE[last].load(Relaxed), 0);
        drop(hands);
        assert_eq!(SINCE[last].load(Relaxed), 0);
        drop(hands_over(SINCE.len()));
        // One that took a while counts as soon as it is over.
        let (before, hands) = (told(), hands_over(last));
        std::thread::sleep(WORTH + Duration::from_millis(20));
        drop(hands);
        assert!(told() > before);
    }

    #[test]
    fn a_wait_changes_the_time_and_other_code_is_left_alone() {
        let image = super::super::tests::Image::new(TIME + 0x1000);
        image.put(TIME, &7u64.to_le_bytes());
        image.put(WRITES.0, &[0x90; 7]);
        // SAFETY: nothing runs there.
        unsafe { install(image.base) };
        goes_on();
        assert_eq!(image.get(TIME, 8), 7u64.to_le_bytes(), "not the program these places are of");
        image.put(WRITES.0, WRITES.1);
        // SAFETY: as above.
        unsafe { install(image.base) };
        goes_on();
        assert_eq!(image.get(TIME, 8), 8u64.to_le_bytes());
        AT.store(0, Relaxed);
    }
}
