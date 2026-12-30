//! Path traced plant shadows and 48 m wind-swaying tree-leaf BLAS updates.
//!
//! Adapted from Tequila (https://github.com/recompdev/tequila, `native/crates/tequila-pc/src/engine/pt_plants.rs`),
//! larp-more-better v0.9.0 (`native/rt_scene.rs`), and jorjanion (GPL-3.0-or-later).
//!
//! Runs through the title's main RT scene fill hook (`super::ray_scene`, `INSERT_CALL` -> `INSERT`) so that while
//! NEAT path tracing is running (`LARP_PT_PLANT_SHADOWS`, default on), the inserted BVH settings disable plant cell
//! culling (`PLANT_CELL = 0.0`) and enable plant wind BLAS updates out to 48 m (`PLANT_WIND_ON = 1`,
//! `PLANT_WIND_REACH = 48.0`). Restores the title's requested BVH settings when path tracing turns off.

use std::sync::atomic::{
    AtomicBool,
    Ordering::{Acquire, Relaxed, Release},
};

use crate::render::paths;

const MAIN_SCENE: usize = 0x0852_7dc8;
const REQUESTED_BVH_SETTINGS: usize = 0x140;
const INSERTED_BVH_SETTINGS: usize = 0x2b0;

#[cfg(test)]
const INSERT_CALL: usize = 0x016e_fab6;
const INSERT: usize = 0x0326_1fd0;
#[cfg(test)]
const CALL: [u8; 5] = [0xe8, 0x15, 0x25, 0xb7, 0x01];
const INSERT_ENTRY: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xf8,
];

const PLANT_WIND_ON: usize = 0x44;
const PLANT_WIND_REACH: usize = 0x48;
const PLANT_CELL: usize = 0x4c;
const PLANT_WIND_METRES: f32 = 48.0;

const DYNAMIC_STRUCTURES: usize = 0x0840_d8ec;
const LARGE_STRUCTURE_POOL: usize = 0x0842_07d8;
const INSTANCE_CAP: usize = 0x20;
const INSTANCES: usize = 0x24;

static INSTALLED: AtomicBool = AtomicBool::new(false);
static PLANTS_OVERRIDDEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PlantSettings {
    wind: u8,
    reach: f32,
    cell: f32,
}

impl PlantSettings {
    const EVERY_PLANT_SWAYING: Self = Self {
        wind: 1,
        reach: PLANT_WIND_METRES,
        cell: 0.0,
    };

    unsafe fn of(settings: usize) -> Self {
        // SAFETY: caller provides a valid BVH settings block inside the scene object.
        unsafe {
            Self {
                wind: crate::title::get(settings + PLANT_WIND_ON),
                reach: crate::title::get(settings + PLANT_WIND_REACH),
                cell: crate::title::get(settings + PLANT_CELL),
            }
        }
    }

    unsafe fn store(self, settings: usize) {
        // SAFETY: caller provides a valid writable BVH settings block inside the scene object.
        unsafe {
            ((settings + PLANT_WIND_ON) as *mut u8).write(self.wind);
            ((settings + PLANT_WIND_REACH) as *mut f32).write(self.reach);
            ((settings + PLANT_CELL) as *mut f32).write(self.cell);
        }
    }
}

unsafe fn shape_plants(scene: usize, sun_needs_every_plant: bool) -> PlantSettings {
    // SAFETY: caller holds the live main scene before INSERT reads INSERTED_BVH_SETTINGS.
    unsafe {
        let plants = if sun_needs_every_plant {
            PlantSettings::EVERY_PLANT_SWAYING
        } else {
            PlantSettings::of(scene + REQUESTED_BVH_SETTINGS)
        };
        plants.store(scene + INSERTED_BVH_SETTINGS);
        plants
    }
}

fn dynamic_structure_limit(large_pool: u8) -> u32 {
    if large_pool != 0 { 1024 } else { 384 }
}

/// Applies or restores the main RT scene's plant BVH settings immediately before `INSERT` runs.
///
/// # Safety
/// `base` is the mapped title image and `scene` is the live argument passed to `INSERT`.
pub(super) unsafe fn before_insert(base: usize, scene: usize) -> Option<PlantSettings> {
    if !INSTALLED.load(Acquire) || base == 0 || scene == 0 {
        return None;
    }
    // SAFETY: verified retail build and live scene pointer on the scene-fill thread.
    unsafe {
        if scene != crate::title::get::<usize>(base + MAIN_SCENE) {
            return None;
        }
        if paths::plant_shadows_active() {
            PLANTS_OVERRIDDEN.store(true, Relaxed);
            Some(shape_plants(scene, true))
        } else {
            if PLANTS_OVERRIDDEN.load(Relaxed) && PLANTS_OVERRIDDEN.swap(false, Relaxed) {
                shape_plants(scene, false);
                paths::clear_plant_wind_override();
            }
            None
        }
    }
}

/// Records scene fill statistics after `INSERT` completes when plant shadows were applied.
///
/// # Safety
/// `base` is the mapped title image and `scene` is the live main scene just filled by `INSERT`.
pub(super) unsafe fn after_insert(base: usize, scene: usize, applied: Option<PlantSettings>) {
    let Some(applied) = applied else { return };
    // SAFETY: verified retail build and live main scene after `INSERT` returned.
    unsafe {
        paths::note_plant_filled_scene(paths::PlantFilledScene {
            wind: applied.wind != 0,
            dynamic_structures: [
                crate::title::get(base + DYNAMIC_STRUCTURES),
                dynamic_structure_limit(crate::title::get(base + LARGE_STRUCTURE_POOL)),
            ],
            instances: [
                crate::title::get(scene + INSTANCES),
                crate::title::get(scene + INSTANCE_CAP),
            ],
        });
    }
}

/// Verifies `INSERT`'s prologue and arms plant shadows for `super::ray_scene`'s `INSERT_CALL` hook.
///
/// # Safety
/// The title is mapped at `base`, verified as `crate::title::BUILD`, before startup, and
/// `super::ray_scene::install` has already verified and hooked `INSERT_CALL` -> `INSERT`.
pub(super) unsafe fn install(base: usize) {
    let enabled = super::on_unless_off("LARP_PT_PLANT_SHADOWS");
    paths::set_plant_shadows_enabled(enabled);
    if base == 0 {
        return;
    }
    // SAFETY: by contract, `base + INSERT` lies inside the mapped title image.
    if let Err(why) = unsafe { super::seen(base, &[(INSERT, &INSERT_ENTRY)]) } {
        tracing::warn!("RT plants: keeping original scene fill ({why})");
        return;
    }
    INSTALLED.store(true, Release);
    if enabled {
        tracing::info!(
            "RT plants: enabled path traced plant shadows and 48 m wind BLAS updates via scene fill hook (LARP_PT_PLANT_SHADOWS=0 to disable)"
        );
    } else {
        tracing::info!("RT plants: disabled by LARP_PT_PLANT_SHADOWS=0");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_bytes_target_insert() {
        let rel = i32::from_le_bytes(CALL[1..].try_into().unwrap()) as isize;
        assert_eq!((INSERT_CALL + 5).wrapping_add_signed(rel), INSERT);
    }

    #[test]
    fn shape_plants_overrides_and_restores_requested_settings() {
        let mut scene = vec![0u8; 0x340];
        let base = scene.as_mut_ptr() as usize;
        let requested = PlantSettings {
            wind: 0,
            reach: 12.5,
            cell: 2.25,
        };
        // SAFETY: `scene` is large enough for both BVH settings blocks.
        unsafe {
            requested.store(base + REQUESTED_BVH_SETTINGS);
            let applied = shape_plants(base, true);
            assert_eq!(applied, PlantSettings::EVERY_PLANT_SWAYING);
            assert_eq!(PlantSettings::of(base + INSERTED_BVH_SETTINGS), PlantSettings::EVERY_PLANT_SWAYING);
            assert_eq!(PlantSettings::of(base + REQUESTED_BVH_SETTINGS), requested);

            let restored = shape_plants(base, false);
            assert_eq!(restored, requested);
            assert_eq!(PlantSettings::of(base + INSERTED_BVH_SETTINGS), requested);
        }
    }

    #[test]
    fn dynamic_structure_limit_matches_retail_pool_flag() {
        assert_eq!(dynamic_structure_limit(0), 384);
        assert_eq!(dynamic_structure_limit(1), 1024);
    }

    #[test]
    fn install_requires_matching_insert_prologue() {
        let image = super::super::tests::Image::new(INSERT + 0x100);
        let mut wrong = INSERT_ENTRY;
        wrong[0] = 0xcc;
        image.put(INSERT, &wrong);
        INSTALLED.store(false, Release);
        // SAFETY: synthetic image with committed prologue bytes at `INSERT`.
        unsafe { install(image.base) };
        assert!(!INSTALLED.load(Acquire));

        image.put(INSERT, &INSERT_ENTRY);
        // SAFETY: synthetic image with matching prologue bytes at `INSERT`.
        unsafe { install(image.base) };
        assert!(INSTALLED.load(Acquire));
        INSTALLED.store(false, Release);
    }
}
