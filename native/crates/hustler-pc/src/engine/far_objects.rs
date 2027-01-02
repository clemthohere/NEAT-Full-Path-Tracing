//! Cars and people come into the ray-traced reflections from farther away. From Tequila 0.8 (Ememas07) and Tequila v2.0.0 (`01178b9d` by thefrizzynero, GPL-3.0-or-later).
//!
//! Two size tests can leave a moving object out. The visibility scan uses its entity kind (person or vehicle), then scene insertion has its own
//! two thresholds. Extending insertion alone leaves the scan at 1.5 degrees from Low through Ultra, a gap visible on wet roads.
//!
//! Here every quality has the fifth level's angle (1.0 degree) for moving objects, and nothing else of it: the angles for all that stands still,
//! the distances, the counts and the size of the pool stay as the quality says. More objects are in the scene for it, at most as many as the pool
//! has places ([`super::ray_pool`]).
//!
//! The table is one of 15 angles, one for each kind of object, in the scene at [`TABLE`]; two of them are insertion ([`INSERTION`]) and two are
//! the visibility scan ([`super::steady_reflections::MOVING`]). The function that fills it ([`FILL`]) is reached by one jump, at the start and
//! whenever the player changes the quality. Scenes with numbers of their own (cutscenes, the photo mode) are filled elsewhere and stay as they are.
//!
//! `LARP_RT_FAR_OBJECTS=0` leaves it to the engine. `LARP_RT_FAR_SCAN=0` restores insertion-only capping.
use std::sync::atomic::{AtomicUsize, Ordering::*};

use super::steady_reflections;
use crate::title::get;

/// The jump to what fills the table, and that function: `(quality)`.
const JUMP: (usize, [u8; 5]) = (0x5C1_364D, [0xE9, 0x5E, 0x01, 0x00, 0x00]);
const FILL: usize = 0x5C1_37B0;
/// Where the engine keeps the address of its scene, and the table in it.
const SCENE: usize = 0x852_7DC8;
const TABLE: usize = 0x140;
/// The two slots read at insertion, separate from the entity kinds used by the scan.
const INSERTION: [usize; 2] = [9, 10];
/// The fifth level's, in degrees.
const ANGLE: f32 = 1.0;

/// What must be there as well: the function's start, the one that says where the table is, and the two places that read ours of the scene's copy.
const SEEN: [(usize, &[u8]); 4] = [
    (FILL, &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0xC5, 0xF8, 0x29, 0x74, 0x24, 0x20]),
    (0x07B_5750, &[0x48, 0x8D, 0x81, 0x40, 0x01, 0x00, 0x00, 0xC3]),
    (0x326_208E, &[0xC5, 0x7A, 0x10, 0x86, 0xD4, 0x02, 0x00, 0x00]),
    (0x326_2126, &[0xC5, 0xFA, 0x10, 0x86, 0xD8, 0x02, 0x00, 0x00]),
];

// The phase builder gets the requested or inserted table, then scales entries 1 and 4
// into the visibility scan's angles at phase + 0x7a4 and + 0x7b0. Keep its scales.
const SCAN_SEEN: [(usize, &[u8]); 5] = [
    (0x4DB_802D, &[0x48, 0x8D, 0x90, 0xB0, 0x02, 0x00, 0x00, 0x48, 0x05, 0x40, 0x01, 0x00, 0x00]),
    (0x0A1_EEDD, &[0xC5, 0xFA, 0x10, 0x57, 0x04]),
    (0x0A1_EEF7, &[0xC5, 0xFA, 0x11, 0x96, 0xA4, 0x07, 0x00, 0x00]),
    (0x0A1_EF43, &[0xC5, 0xFA, 0x10, 0x57, 0x10]),
    (0x0A1_EF5D, &[0xC5, 0xFA, 0x11, 0x96, 0xB0, 0x07, 0x00, 0x00]),
];

static BASE: AtomicUsize = AtomicUsize::new(0);

/// The angle in the place of the engine's: never a larger one, and nothing that is no angle is touched.
fn farther(own: f32) -> f32 {
    if own > ANGLE { ANGLE } else { own }
}

pub(super) fn adjust(angles: &mut [f32; 15], scan: bool) {
    for kind in INSERTION {
        angles[kind] = farther(angles[kind]);
    }
    if scan {
        for kind in steady_reflections::MOVING {
            angles[kind] = farther(angles[kind]);
        }
    }
}

extern "system" fn fill<const SCAN: bool>(quality: u32) {
    let base = BASE.load(Acquire);
    // SAFETY: the function the jump went to, with its argument; then the 15 angles of the table it has just filled, on its own thread. Without a scene
    // it fills nothing.
    unsafe {
        std::mem::transmute::<usize, extern "system" fn(u32)>(base + FILL)(quality);
        let scene: usize = get(base + SCENE);
        if scene != 0 {
            adjust(&mut *((scene + TABLE) as *mut [f32; 15]), SCAN);
        }
    }
}

/// # Safety
/// As [`super::install`].
pub(super) unsafe fn install(base: usize) {
    if !super::on_unless_off("LARP_RT_FAR_OBJECTS") {
        return;
    }
    // SAFETY: by contract; a tail jump, and `fill` takes what the function it named takes.
    let scan = super::on_unless_off("LARP_RT_FAR_SCAN") && unsafe { super::seen(base, &SCAN_SEEN) }.is_ok();
    let target = if scan { fill::<true> as *const () } else { fill::<false> as *const () };
    let done = unsafe {
        super::seen(base, &SEEN).and_then(|()| {
            BASE.store(base, Release);
            larp_loader::jmp_site(base + JUMP.0, &JUMP.1, target as usize).map_err(|e| e.to_string())
        })
    };
    match done {
        Ok(()) => tracing::info!("the engine: rays can hit what moves from {ANGLE} degree on, at every quality (visibility scan: {scan})"),
        Err(why) => tracing::warn!("the engine: its own distances for moving objects among what rays can hit stay: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_nearer_than_the_engine_has_it() {
        assert_eq!([2.0, 1.5, 1.0, 0.5, 0.0].map(farther), [1.0, 1.0, 1.0, 0.5, 0.0]);
        assert!(farther(f32::NAN).is_nan());
        let [a, b, c, d, e] = JUMP.1;
        assert_eq!((a, JUMP.0 + 5 + u32::from_le_bytes([b, c, d, e]) as usize), (0xE9, FILL));
    }

    #[test]
    fn far_reflections_cover_both_tests_and_leave_static_kinds_alone() {
        for scan in [false, true] {
            let mut angles = [1.5; 15];
            angles[9] = 2.0;
            angles[10] = 0.75;
            adjust(&mut angles, scan);
            for (kind, angle) in angles.into_iter().enumerate() {
                let expected = match kind {
                    1 | 4 if scan => 1.0,
                    9 => 1.0,
                    10 => 0.75,
                    _ => 1.5,
                };
                assert_eq!(angle, expected, "kind {kind}, scan {scan}");
            }
        }
    }
}
