//! Pools of the title's own that stop it with an `int3` when they run out. Title 1.0.2.1 only.
//!
//! - `LARP_POOL_FULL` (on by default; `0` leaves the trap): a take from an element pool (title+0xC32580) that finds
//!   the free list empty, or no storage behind it, runs into an `int3`. The take has another way out, for a key it
//!   does not know: it returns 0, and its four callers check for that. The trap becomes a jump there.
//!
//! - `LARP_POOL_ROOM` (on by default; `0` leaves the title's numbers): two more pools get more places. Nobody asks whether one is
//!   free there, so with none left the title stops, at +0x515566B and +0x3E425DA, and there is no other way out. One has the world's
//!   objects that are there in full (from afar each is a short entry only): 3,000, not 1,500. The other has an entry of 16 bytes for
//!   each thing the title knows by its name: 60,000, not 40,000. Both are made once, at the start, for as many as this says, and so is
//!   what lies beside them; it costs some 3 MiB. The log says how full they get. From Darner by TrustNo1 (GPL-3.0-or-later), by way of
//!   Tequila 0.8.1.
//!
//! The frame task graph's pool, the other one that stops the title, is `batch_contexts`'s.
//!
//! Adapted from larp-more-better v0.8.1 (`poolfull.rs`, GPL-3.0-or-later). Left out: the detour that only
//! counts empty takes.
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

/// `xor edi, edi; jmp` to the take's end with nothing, then the trap and the `xor edi, edi` behind it, which only
/// the trap leads to.
const TRAP_AT: usize = 0xC3_263B;
const TRAP: [u8; 10] = [0x31, 0xFF, 0xE9, 0xA6, 0x00, 0x00, 0x00, 0xCC, 0x31, 0xFF];
/// The trap as a jump to the first of those.
const NO_TRAP: [u8; 10] = [0x31, 0xFF, 0xE9, 0xA6, 0x00, 0x00, 0x00, 0xEB, 0xF7, 0xCC];

/// A pool that gets more places.
struct Room {
    /// Where the title asks its list of pools how many places this one has (`call` +0x50CEF40), and how many there are now.
    asks: (usize, [u8; 5]),
    places: u32,
    /// Where the title has its address.
    pool: usize,
    /// The most of them in use at the start of a frame so far.
    most: AtomicU32,
}

static ROOMS: [Room; 2] = [
    // (A handle has 17 bits for the place; the last two of them have a meaning of their own.)
    Room { asks: (0x5BB_10E0, [0xE8, 0x5B, 0xDE, 0x51, 0xFF]), places: 3_000, pool: 0x98F_1478, most: AtomicU32::new(0) },
    // (Here it has 16, and 0xFFFE ends the list of the free ones.)
    Room { asks: (0x5DC_1020, [0xE8, 0x1B, 0xDF, 0x30, 0xFF]), places: 60_000, pool: 0x98D_26A0, most: AtomicU32::new(0) },
];
/// In a pool: how many places it has, and how many of them are in use.
const COUNT: usize = 0xC;
const USED: usize = 0x10;

/// The image with more room (0: it has none).
static BASE: AtomicUsize = AtomicUsize::new(0);

/// `mov eax, places`: the answer in the place of the question.
const fn says(places: u32) -> [u8; 5] {
    let n = places.to_le_bytes();
    [0xB8, n[0], n[1], n[2], n[3]]
}

/// How many places of the pool whose address is at `at` are in use, and how many it has; nothing before the title has made it.
///
/// # Safety
/// The title's variable for a pool: it is set once the pool is made, and the pool stays.
unsafe fn used(at: usize) -> Option<[u32; 2]> {
    // SAFETY: by contract.
    unsafe {
        let pool = (*(at as *const AtomicUsize)).load(Relaxed);
        (pool != 0).then(|| [USED, COUNT].map(|field| (*((pool + field) as *const AtomicU32)).load(Relaxed)))
    }
}

/// Once a frame.
pub(super) fn look() {
    let base = BASE.load(Relaxed);
    if base != 0 {
        for room in &ROOMS {
            // SAFETY: the image `install` was given.
            if let Some([used, _]) = unsafe { used(base + room.pool) } {
                room.most.fetch_max(used, Relaxed);
            }
        }
    }
}

/// How full they are, for the log.
pub(crate) fn line() -> Option<String> {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return None;
    }
    let of = |room: &Room| {
        // SAFETY: as above.
        let [now, all] = unsafe { used(base + room.pool) }?;
        Some(format!("{now} of {all}, at most {}", room.most.load(Relaxed).max(now)))
    };
    let [objects, names] = [of(&ROOMS[0])?, of(&ROOMS[1])?];
    Some(format!("the title's pools: the world's objects there in full: {objects}; things by name: {names}"))
}

/// Places it in the image at `base`, if it is the build this is for. Call before the title runs.
///
/// # Safety
/// The program of this build is mapped at `base` and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    if super::on_unless_off("LARP_POOL_FULL") {
        // SAFETY: whole instructions of this exact image, compared first; no branch leads to the bytes behind the
        // trap, and no title code runs yet.
        match unsafe { larp_loader::patch(base + TRAP_AT, &TRAP, &NO_TRAP) } {
            Ok(()) => tracing::info!("pool take: a full pool gives nothing, no trap (LARP_POOL_FULL)"),
            Err(e) => tracing::warn!("pool take: the title's trap kept: {e}"),
        }
    }
    if super::on_unless_off("LARP_POOL_ROOM") {
        let code = ROOMS.each_ref().map(|room| (room.asks.0, &room.asks.1[..]));
        // SAFETY: by contract; one instruction of the same length for each, and both are compared before either is changed.
        let done = unsafe {
            super::seen(base, &code).and_then(|()| ROOMS.iter().try_for_each(|r| super::change(base, r.asks.0, &r.asks.1, &says(r.places), "room in a pool")))
        };
        match done {
            Ok(()) => {
                BASE.store(base, Relaxed);
                tracing::info!("the title's pools: room for {} objects of the world and {} things by name (LARP_POOL_ROOM)", ROOMS[0].places, ROOMS[1].places);
            }
            Err(e) => tracing::warn!("the title's pools keep their size: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trap_becomes_a_jump_to_the_way_out() {
        let trap = TRAP.iter().position(|&b| b == 0xCC).unwrap();
        assert_eq!((&NO_TRAP[..trap], NO_TRAP[trap]), (&TRAP[..trap], 0xEB));
        assert_eq!(trap as i64 + 2 + i64::from(NO_TRAP[trap + 1] as i8), 0);
    }

    #[test]
    fn the_pools_are_told_their_places() {
        assert_eq!(ROOMS.each_ref().map(|room| says(room.places)), [[0xB8, 0xB8, 0x0B, 0, 0], [0xB8, 0x60, 0xEA, 0, 0]]);
        for (room, [before, end]) in ROOMS.iter().zip([[1_500, 0x1_FFFE], [40_000, 0xFFFE]]) {
            assert!(room.places > before && room.places < end);
            // Both ask the same function: the title's look into its list.
            let by = i32::from_le_bytes(room.asks.1[1..].try_into().unwrap());
            assert_eq!((room.asks.0 + 5).wrapping_add_signed(by as isize), 0x50C_EF40);
        }
    }

    #[test]
    fn what_is_in_use_is_read_from_the_pool() {
        let pool = [0u32, 0, 0x730, 3_000, 1_234, 0];
        let mut address = 0usize;
        // SAFETY: a variable as the title has one, and behind it what is read of a pool.
        let now = |address: &usize| unsafe { used(std::ptr::from_ref(address) as usize) };
        assert_eq!(now(&address), None);
        address = pool.as_ptr() as usize;
        assert_eq!(now(&address), Some([1_234, 3_000]));
    }
}
