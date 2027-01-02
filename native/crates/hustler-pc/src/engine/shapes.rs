//! Pictures of a size the engine has none of: those wider than 16:9, or less wide.
//!
//! The engine takes the size of its window and its back buffers from a list of its own, and of a size that is not in it another that is. So the
//! entry it takes on an ordinary screen gets the size of this run; the camera and the pictures it draws into follow the size of the settings
//! ([`crate::settings`]). From Darner's `hooks.rs` (`ultrawide_output`, GPL-3.0-or-later).
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use larp_game::settings::title_lists;

/// The entry: width, height, and eight bytes that stay.
const ENTRY: usize = 0x0615_C100;
/// blake3 of its sixteen bytes.
const IS: &str = "abfb5438d8153b6a0b8d08f33f4f0066e5383925b55aacc5f669131f3f51d4cf";

static FITTED: AtomicBool = AtomicBool::new(false);

/// Whether [`fit`] put an unlisted size into the engine's list.
pub fn fitted() -> bool {
    FITTED.load(Relaxed)
}

/// Puts the size into the engine's list unless it has it.
///
/// # Safety
/// The program of this build is mapped at `base` and has not made its window yet.
pub unsafe fn fit(base: usize, width: u32, height: u32) -> Result<(), String> {
    if title_lists(width, height) {
        return Ok(());
    }
    // SAFETY: by contract, the list is there.
    let old = unsafe { ((base + ENTRY) as *const [u8; 16]).read_unaligned() };
    if blake3::hash(&old).to_hex().as_str() != IS {
        return Err(format!("the engine: its list of sizes is another, so there is no picture of {width}x{height}"));
    }
    // SAFETY: by contract; the bytes are those just read.
    unsafe { super::change(base, ENTRY, &old, &entry(old, width, height), "its list of sizes") }?;
    FITTED.store(true, Relaxed);
    tracing::info!("the engine: its list of sizes has {width}x{height} now");
    Ok(())
}

fn entry(mut is: [u8; 16], width: u32, height: u32) -> [u8; 16] {
    is[..4].copy_from_slice(&width.to_le_bytes());
    is[4..8].copy_from_slice(&height.to_le_bytes());
    is
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_entry_gets_another_size_and_keeps_the_rest() {
        let new = super::entry([7; 16], 3440, 1440);
        assert_eq!(new, [0x70, 0x0D, 0, 0, 0xA0, 0x05, 0, 0, 7, 7, 7, 7, 7, 7, 7, 7]);
    }

    #[test]
    fn listed_16_9_sizes_leave_the_list_untouched() {
        for (w, h) in [(1280, 720), (1664, 936), (1920, 1080), (2560, 1440), (3840, 2160)] {
            // SAFETY: title_lists returns true, so base=0 is never dereferenced.
            assert_eq!(unsafe { super::fit(0, w, h) }, Ok(()), "{w}x{h}");
        }
    }
}
