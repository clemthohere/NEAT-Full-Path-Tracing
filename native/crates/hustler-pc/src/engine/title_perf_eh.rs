//! Slow-frames `int3` skip from EngineHook (dfd0ad8, `title_fixes`: `slow_frame_break`; GPL-3.0-or-later) via Tequila v1.1.0 (`engine/title_perf_eh.rs`),
//! originally from Darner.
//!
//! **Slow frames** (`LARP_SLOW_FRAMES=0` leaves the title's code). Once a frame the title looks whether what it waits for has come, and counts the
//! frames in which it has not. From the third on it stops at an `int3` (title+0x2279DAA) if nothing is left to ask for. Without a debugger that
//! ends the game, on cards that are short of memory above all. Behind the `int3` stands the jump to the function's own way out, which is all a
//! debugger would go on with: it is taken at once now.

use super::title_code::{self, Site};

/// The end of the look at slow frames: `cmp al, 1; ja the int3; test bl, 1; je out; int3; jmp out`.
const SLOW: Site = Site { at: 0x227_9DA1, bytes: &[0x3C, 0x01, 0x77, 0x05, 0xF6, 0xC3, 0x01, 0x74, 0x97, 0xCC, 0xEB, 0x94] };
const SLOW_BREAK: usize = 0x227_9DAA;

/// Call before the game runs.
pub(super) fn slow_frames(base: usize) {
    if !super::enabled("LARP_SLOW_FRAMES") {
        return tracing::info!("the engine: slow frames in a row: as the game has it (LARP_SLOW_FRAMES)");
    }
    // SAFETY: the mapped program of the build, before any thread of the game runs.
    match unsafe { go_on_when_slow(base) } {
        Ok(()) => tracing::info!("the engine: slow frames in a row do not end the game"),
        Err(why) => tracing::warn!("the engine: slow frames in a row: left out: {why}; they can end the game"),
    }
}

/// # Safety
/// `base` is the mapped program of the build, of which nothing runs yet.
unsafe fn go_on_when_slow(base: usize) -> Result<(), String> {
    // SAFETY: by contract; the bytes are compared.
    unsafe {
        title_code::compare(base, &[&SLOW])?;
        larp_loader::patch(base + SLOW_BREAK, &[0xCC], &[0x90]).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::super::title_code::image::Image;
    use super::*;

    #[test]
    fn the_break_of_slow_frames_becomes_the_way_out() {
        let image = Image::new(&[&SLOW]);
        // SAFETY: the test's own image.
        unsafe { go_on_when_slow(image.base) }.unwrap();
        let mut expected = SLOW.bytes.to_vec();
        expected[SLOW_BREAK - SLOW.at] = 0x90;
        assert_eq!(image.read(SLOW.at, expected.len()), expected);
        // Both ways to it lead through it to the function's end.
        let short = |at: usize| (SLOW.at + at + 2).wrapping_add_signed(isize::from(expected[at + 1] as i8));
        assert_eq!((short(2), short(7), short(10)), (SLOW_BREAK, 0x227_9D41, 0x227_9D41));
        Image::new(&[&SLOW]).refuses_other_code(&[&SLOW], go_on_when_slow);
    }
}
