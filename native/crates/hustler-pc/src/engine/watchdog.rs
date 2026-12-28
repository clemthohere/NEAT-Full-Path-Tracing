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
//! Where the watchdog looks and what it does is from LARP's loader (`larp_loader::watchdog_heartbeat`), whose pipelines feed it in the same way.
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};

/// `mov [the time], rax` in the watchdog itself, after a pause that was too long to count, and where the time is.
const WRITES: (usize, &[u8]) = (0x221_5CE6, &[0x48, 0x89, 0x05, 0x4B, 0x06, 0xFA, 0x04]);
const TIME: usize = 0x71B_6338;

/// Where the time is now, once it is known.
static AT: AtomicUsize = AtomicUsize::new(0);
/// How often somebody said that the game goes on.
static TOLD: AtomicU64 = AtomicU64::new(0);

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
