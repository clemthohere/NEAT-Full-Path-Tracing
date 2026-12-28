//! Cars and people come into the ray-traced reflections from farther away. From Tequila 0.8, by Ememas07 (GPL-3.0-or-later).
//!
//! The engine takes a moving object into the scene that rays can hit once its radius fills an angle from the camera, and all of it at once: its
//! reflection was not there, and in the next frame it is. The angle goes by the quality of the ray tracing structures: 2 degrees at Low, 1.5 from
//! Medium to Ultra. For a car that is about 75 and 100 m, where one sees it happen on a wet road. (A large truck fills the angle much farther away.)
//! The engine has a fifth level with 1 degree, which is about 150 m for a car; none of its settings leads there.
//!
//! Here every quality has that fifth level's angle for moving objects, and nothing else of it: the angles for all that stands still, the distances,
//! the counts and the size of the pool stay as the quality says. More objects are in the scene for it, at most as many as the pool has places
//! ([`super::ray_pool`]).
//!
//! The table is one of 15 angles, one for each kind of object, in the scene at [`TABLE`]; two of them are the moving objects' ([`MOVING`]). The
//! function that fills it ([`FILL`]) is reached by one jump, at the start and whenever the player changes the quality. Scenes with numbers of their
//! own (cutscenes, the photo mode) are filled elsewhere and stay as they are.
//!
//! `LARP_RT_FAR_OBJECTS=0` leaves it to the engine.
use std::sync::atomic::{AtomicUsize, Ordering::*};

use crate::title::{get, put};

/// The jump to what fills the table, and that function: `(quality)`.
const JUMP: (usize, [u8; 5]) = (0x5C1_364D, [0xE9, 0x5E, 0x01, 0x00, 0x00]);
const FILL: usize = 0x5C1_37B0;
/// Where the engine keeps the address of its scene, and the table in it.
const SCENE: usize = 0x852_7DC8;
const TABLE: usize = 0x140;
/// The moving objects' two in the table: those the engine marks as near and the others.
const MOVING: [usize; 2] = [9, 10];
/// The fifth level's, in degrees.
const ANGLE: f32 = 1.0;

/// What must be there as well: the function's start, the one that says where the table is, and the two places that read ours of the scene's copy.
const SEEN: [(usize, &[u8]); 4] = [
    (FILL, &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0xC5, 0xF8, 0x29, 0x74, 0x24, 0x20]),
    (0x07B_5750, &[0x48, 0x8D, 0x81, 0x40, 0x01, 0x00, 0x00, 0xC3]),
    (0x326_208E, &[0xC5, 0x7A, 0x10, 0x86, 0xD4, 0x02, 0x00, 0x00]),
    (0x326_2126, &[0xC5, 0xFA, 0x10, 0x86, 0xD8, 0x02, 0x00, 0x00]),
];

static BASE: AtomicUsize = AtomicUsize::new(0);

/// The angle in the place of the engine's: never a larger one, and nothing that is no angle is touched.
fn farther(own: f32) -> f32 {
    if own > ANGLE { ANGLE } else { own }
}

/// The two of the table of the scene at `scene`.
///
/// # Safety
/// A scene of the engine's, which nobody else writes now.
unsafe fn of_scene(scene: usize) {
    for kind in MOVING {
        let at = scene + TABLE + kind * 4;
        // SAFETY: by contract.
        unsafe { put(at, farther(get(at))) };
    }
}

extern "system" fn fill(quality: u32) {
    let base = BASE.load(Relaxed);
    // SAFETY: the function the jump went to, with its argument; then two numbers of the table it has just filled, on its own thread. Without a scene
    // it fills nothing.
    unsafe {
        std::mem::transmute::<usize, extern "system" fn(u32)>(base + FILL)(quality);
        let scene: usize = get(base + SCENE);
        if scene != 0 {
            of_scene(scene);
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
    let done = unsafe {
        super::seen(base, &SEEN).and_then(|()| {
            BASE.store(base, Relaxed);
            larp_loader::jmp_site(base + JUMP.0, &JUMP.1, fill as *const () as usize).map_err(|e| e.to_string())
        })
    };
    match done {
        Ok(()) => tracing::info!("the engine: rays can hit what moves from {ANGLE} degree on, at every quality"),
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
    fn only_the_moving_objects_angles_change() {
        let mut scene = [1.5f32; (TABLE + 64) / 4];
        // SAFETY: the array above, which is as long as what is written.
        unsafe { of_scene(scene.as_mut_ptr() as usize) };
        for (word, angle) in scene.into_iter().enumerate() {
            let moves = word.checked_sub(TABLE / 4).is_some_and(|kind| MOVING.contains(&kind));
            assert_eq!(angle, if moves { ANGLE } else { 1.5 }, "word {word:#x}");
        }
    }
}
