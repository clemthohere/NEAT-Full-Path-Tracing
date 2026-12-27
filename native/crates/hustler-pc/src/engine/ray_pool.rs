//! Room for 1,024 moving objects among what rays can hit, where the card has the memory. From larp-more-better v0.9.0 (GPL-3.0-or-later), by way of
//! Tequila 0.7.2.
//!
//! The engine has two sizes for that room and chooses by the quality of its ray tracing: 1,024 objects at the highest, else 384. In a crowded place
//! more than those move, and the others are not in reflections and shadows. The same function chooses by the quality which animated things count at
//! all; that choice stays the player's.
//!
//! `LARP_BVH_LARGE_POOL=0` leaves it to the engine.
use std::sync::atomic::{AtomicUsize, Ordering::*};

/// The least memory a card must have.
const ROOMY: u64 = 10 << 30;
/// The highest quality.
const HIGHEST: u32 = 3;
/// The one call of the engine's function that chooses, that function, and where it says that animated things count.
const CALL: (usize, [u8; 5]) = (0xBF_B0D8, [0xE8, 0x63, 0x36, 0x66, 0x02]);
const CHOOSE: usize = 0x325_E740;
const ANIMATED: usize = 0x840_D8E2;
/// In the function: how it begins, with its look at the quality; the choice of the large room; the store to [`ANIMATED`], its last.
const SEEN: [(usize, &[u8]); 3] = [
    (CHOOSE, &[0x48, 0x83, 0xEC, 0x28, 0x83, 0xF9, 0x03, 0x74, 0x3E]),
    (0x325_E78C, &[0xC6, 0x05, 0x45, 0x20, 0x1C, 0x05, 0x01]),
    (0x325_E824, &[0x88, 0x05, 0xB8, 0xF0, 0x1A, 0x05, 0x48, 0x83, 0xC4, 0x28, 0xC3]),
];

static BASE: AtomicUsize = AtomicUsize::new(0);

extern "system" fn choose(quality: u32) {
    let base = BASE.load(Relaxed);
    // SAFETY: the function whose place this took, on its thread, and the byte it writes last. It makes all of the room for the size it chooses.
    unsafe {
        std::mem::transmute::<usize, extern "system" fn(u32)>(base + CHOOSE)(HIGHEST);
        ((base + ANIMATED) as *mut u8).write(u8::from(quality == HIGHEST));
    }
}

/// # Safety
/// As [`super::install`].
pub(super) unsafe fn install(base: usize, memory: u64) {
    if memory < ROOMY || !super::on_unless_off("LARP_BVH_LARGE_POOL") {
        return;
    }
    // SAFETY: by contract.
    let done = unsafe {
        super::seen(base, &SEEN).and_then(|()| {
            BASE.store(base, Relaxed);
            larp_loader::call_site(base + CALL.0, &CALL.1, choose as *const () as usize).map_err(|e| e.to_string())
        })
    };
    match done {
        Ok(()) => tracing::info!("the engine: room for 1,024 moving objects among what rays can hit ({} MiB of memory on the card)", memory >> 20),
        Err(why) => tracing::warn!("the engine: its own room for moving objects among what rays can hit stays: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_call_is_one_of_the_function_that_chooses() {
        let by = i32::from_le_bytes(CALL.1[1..].try_into().unwrap());
        assert_eq!((CALL.0 + 5).wrapping_add_signed(by as isize), CHOOSE);
        // The last store of the function is to the byte we write after it.
        let (at, code) = SEEN[2];
        assert_eq!(at + 6 + u32::from_le_bytes(code[2..6].try_into().unwrap()) as usize, ANIMATED);
    }
}
