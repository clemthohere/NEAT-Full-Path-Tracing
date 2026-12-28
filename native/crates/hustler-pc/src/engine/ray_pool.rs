//! Room for more moving objects among what rays can hit. From larp-more-better v0.9.0 (GPL-3.0-or-later), by way of Tequila 0.7.2.
//!
//! The engine has two sizes for that room and chooses by the quality of its ray tracing: 1,024 objects at the highest, else 384. In a crowded place
//! more than those move, and the others are not in reflections and shadows. So a card with the memory for it has the large room at every quality. The same
//! function chooses by the quality which animated things count at all; that choice stays the player's.
//!
//! It chooses the room for the corners of what moves, too: 1,048,576 at the lowest quality, three times that at the next two, six times at the highest.
//! Cars and people take theirs anew each frame ([`TAKE`]), and the first one that does not fit fills the room up: whoever comes behind finds none, not even
//! for a coarse model. So with a few cars near the camera one that stands still farther off leaves its puddle and comes back, all the more since they are
//! taken from farther away ([`super::far_objects`]). On a smaller card the lowest quality has the next one's room for that, for 40 MiB: the engine makes its
//! buffers from the same number right behind the call. That is Ememas07's, from Tequila 0.8.1 (GPL-3.0-or-later). The log says how full it gets.
//!
//! `LARP_BVH_LARGE_POOL=0` leaves all of it to the engine.
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::*};

use crate::title::{get, put};

/// The least memory a card must have for the large room.
const ROOMY: u64 = 10 << 30;
/// The highest quality.
const HIGHEST: u32 = 3;
/// The one call of the engine's function that chooses, that function, and where it says that animated things count.
const CALL: (usize, [u8; 5]) = (0xBF_B0D8, [0xE8, 0x63, 0x36, 0x66, 0x02]);
const CHOOSE: usize = 0x325_E740;
const ANIMATED: usize = 0x840_D8E2;
/// For how many corners it has room, how many are taken in this frame, and what takes them: `(corners, geometries) -> whether there was room`.
const CORNERS: usize = 0x842_07DC;
const TAKEN: usize = 0x840_D90C;
const TAKE: usize = 0x7_51C0;
/// The room for corners at the lowest quality, and at the next two.
const LOWEST: u32 = 0x10_0000;
const NEXT: u32 = 0x30_0000;
/// In the function: how it begins, with its look at the quality; the choice of the large room; the store to [`ANIMATED`], its last. Then the two stores to
/// [`CORNERS`]; the two buffers made from that number behind the call; who asks for corners, and who counts what is taken.
const SEEN: [(usize, &[u8]); 10] = [
    (CHOOSE, &[0x48, 0x83, 0xEC, 0x28, 0x83, 0xF9, 0x03, 0x74, 0x3E]),
    (0x325_E78C, &[0xC6, 0x05, 0x45, 0x20, 0x1C, 0x05, 0x01]),
    (0x325_E824, &[0x88, 0x05, 0xB8, 0xF0, 0x1A, 0x05, 0x48, 0x83, 0xC4, 0x28, 0xC3]),
    (0x325_E759, &[0xC7, 0x05, 0x79, 0x20, 0x1C, 0x05, 0x00, 0x00, 0x10, 0x00]),
    (0x325_E7D0, &[0xC7, 0x05, 0x02, 0x20, 0x1C, 0x05, 0x00, 0x00, 0x30, 0x00]),
    (0xBF_B18E, &[0x8B, 0x15, 0x48, 0x56, 0x82, 0x07]),
    (0xBF_B1FC, &[0x8B, 0x1D, 0xDA, 0x55, 0x82, 0x07]),
    (TAKE, &[0x03, 0x0D, 0x46, 0x87, 0x39, 0x08, 0x8B, 0x05, 0x10, 0xB6, 0x3A, 0x08, 0x39, 0xC1, 0x76, 0x08, 0x89, 0x05, 0x36, 0x87, 0x39, 0x08]),
    (0x4EE_032A, &[0x8B, 0x3D, 0xDC, 0xD5, 0x52, 0x03]),
    (0x4EE_03B0, &[0x03, 0x7E, 0x1C, 0x89, 0x3D, 0x53, 0xD5, 0x52, 0x03]),
];

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The card has the memory for the large room.
static LARGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How often it was looked at how full the room for corners is, how often it was full, and the most that were taken.
static LOOKS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static MOST: AtomicU32 = AtomicU32::new(0);

/// The room for corners in the place of the engine's.
fn corners(quality: u32, own: u32) -> u32 {
    if quality == 0 && own == LOWEST { NEXT } else { own }
}

extern "system" fn choose(quality: u32) {
    let base = BASE.load(Relaxed);
    // SAFETY: the function whose place this took, on its thread, and two of what it writes. It makes all of the room for the size it chooses, but for the
    // buffers for corners, which are made behind this.
    unsafe {
        let engines = std::mem::transmute::<usize, extern "system" fn(u32)>(base + CHOOSE);
        if LARGE.load(Relaxed) {
            engines(HIGHEST);
            put(base + ANIMATED, u8::from(quality == HIGHEST));
        } else {
            engines(quality);
            put(base + CORNERS, corners(quality, get(base + CORNERS)));
        }
    }
}

/// Behind a frame's objects, where its structure of instances is built.
pub(crate) fn look() {
    let base = BASE.load(Relaxed);
    if base != 0 {
        // SAFETY: two numbers of the engine's.
        let [taken, room] = unsafe { [TAKEN, CORNERS].map(|at| get::<u32>(base + at)) };
        LOOKS[0].fetch_add(1, Relaxed);
        LOOKS[1].fetch_add(u64::from(taken >= room), Relaxed);
        MOST.fetch_max(taken, Relaxed);
    }
}

/// How full the room for corners was, for the log.
pub(crate) fn line() -> Option<String> {
    let (base, [looks, full]) = (BASE.load(Relaxed), LOOKS.each_ref().map(|n| n.load(Relaxed)));
    (base != 0 && looks != 0).then(|| {
        // SAFETY: as above.
        let room: u32 = unsafe { get(base + CORNERS) };
        format!("corners of what moves among what rays can hit: at most {} of {room} in a frame, full in {full} of {looks}", MOST.load(Relaxed))
    })
}

/// # Safety
/// As [`super::install`].
pub(super) unsafe fn install(base: usize, memory: u64) {
    if !super::on_unless_off("LARP_BVH_LARGE_POOL") {
        return;
    }
    // SAFETY: by contract.
    let done = unsafe {
        super::seen(base, &SEEN).and_then(|()| {
            LARGE.store(memory >= ROOMY, Relaxed);
            larp_loader::call_site(base + CALL.0, &CALL.1, choose as *const () as usize).map_err(|e| e.to_string())
        })
    };
    let has = memory >> 20;
    match done {
        Ok(()) => {
            BASE.store(base, Relaxed);
            if memory >= ROOMY {
                tracing::info!("the engine: room for 1,024 moving objects among what rays can hit ({has} MiB of memory on the card)");
            } else {
                tracing::info!("the engine: its lowest quality has the next one's room for corners of what moves among what rays can hit ({has} MiB of memory on the card)");
            }
        }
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
        // The stores to the room for corners have the numbers, and those who read it and what is taken name the same places.
        for (n, room) in [(3, LOWEST), (4, NEXT)] {
            let (at, code) = SEEN[n];
            let [to, number] = [2, 6].map(|from| u32::from_le_bytes(code[from..from + 4].try_into().unwrap()));
            assert_eq!((at + code.len() + to as usize, number), (CORNERS, room));
        }
        for (n, from, to) in [(5, 0, CORNERS), (6, 0, CORNERS), (7, 0, TAKEN), (7, 6, CORNERS), (7, 16, TAKEN), (8, 0, TAKEN), (9, 3, TAKEN)] {
            let (at, code) = SEEN[n];
            assert_eq!(at + from + 6 + u32::from_le_bytes(code[from + 2..from + 6].try_into().unwrap()) as usize, to, "{n}");
        }
    }

    #[test]
    fn the_lowest_quality_alone_gets_the_next_ones_room_for_corners() {
        assert_eq!([0, 1, 2, 3].map(|quality| corners(quality, LOWEST)), [NEXT, LOWEST, LOWEST, LOWEST]);
        // Nothing but the engine's own number is changed, so never to a smaller one.
        assert_eq!([0, NEXT, 2 * NEXT].map(|own| corners(0, own)), [0, NEXT, 2 * NEXT]);
    }
}
