// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Buffers left out of the title's tiled lighting while path traced light stands in their place.
//!
//! Two buffers of the title's lighting in tiles (`shaders/replace/tiled_lighting.hlsli`) are replaced with an all-zero buffer (`NO_BYTES`) on
//! graphics draws whose vertex program is [`TILES`]:
//!
//! * **Rim (`LEAVE_RIM`, `t9` = `(0, 44)`)**: the title's grazing boost on people, left out while `path_through` is on (`set path_through off` leaves it in).
//! * **Direct sun (`LEAVE_SUN`, `t8` = `(0, 29)`)**: `sun_power`, left out on the known tiled-lighting pixel classes while `path_sun` is on so
//!   `tiled_lighting.hlsli` skips both direct sun and the 7-slice sky harmonics (`set path_sun off` or `LARP_PATH_SUN=0` restores the title's own sun).
//!   Unknown pixel classes drawn on `TILES` are logged once and keep the title's sun safely. Compute shaders (such as `gather_classified.hlsli` volumetric
//!   fog) are never affected because only graphics draws (`n == 0`) consult this module.

use std::sync::{Mutex, PoisonError};

/// The vertex program that all of the lighting in tiles is drawn with, whatever the pixel program.
const TILES: u64 = 0x25eb_c920_75b6_2822;
/// Where its pixel programs find the rim buffer: table 0 entry 44 (register `t9` in `1cd9bc634417a981.pixel.tsrvs`).
const RIM: (u8, u32) = (0, 44);
/// Where its pixel programs find `sun_power`: table 0 entry 29 (register `t8` in `1cd9bc634417a981.pixel.tsrvs`).
const SUN: (u8, u32) = (0, 29);
/// Buffers read as bytes, as [`super::plan::TableView`] has it.
const BYTES: u8 = 11;

/// Leave out the rim buffer `(0, 44)` on `TILES`.
pub(crate) const LEAVE_RIM: u8 = 1;
/// Leave out `sun_power` `(0, 29)` on known `TILES` pixel classes.
pub(crate) const LEAVE_SUN: u8 = 2;

/// The tiled-lighting pixel programs whose `tiled_lighting.hlsli` sun gate reads `sun_power` at `(0, 29)`.
const KNOWN_SUN_CLASSES: [u64; 3] = [
    0x1cd9_bc63_4417_a981,
    0x48e7_4d16_cbfa_45e3,
    0xa9a0_b814_cd93_8ec0,
];

/// Logs each distinct pixel program hash seen on `TILES` while `path_sun` is active, once per run.
fn note_tiles_class(pixel: u64, known: bool) {
    static SEEN: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if seen.contains(&pixel) {
        return;
    }
    seen.push(pixel);
    if known {
        tracing::info!(pixel = format_args!("{pixel:016x}"), "path tracing: path_sun cutting title sun on known TILES pixel class");
    } else {
        tracing::warn!(pixel = format_args!("{pixel:016x}"), "path tracing: unknown TILES pixel class keeps title sun safely");
    }
}

/// Bitmask of buffers (`LEAVE_RIM` | `LEAVE_SUN`) to replace with `NO_BYTES` for a graphics draw.
#[inline]
pub(crate) fn left_out(vertex: Option<u64>, pixel: Option<u64>) -> u8 {
    left_out_with(super::paths::on(), super::paths::people_as_lit(), super::paths::sun_as_lit(), vertex, pixel, true)
}

fn left_out_with(pt_on: bool, rim_on: bool, sun_on: bool, vertex: Option<u64>, pixel: Option<u64>, log: bool) -> u8 {
    if !pt_on || vertex != Some(TILES) {
        return 0;
    }
    let mut mask = 0u8;
    if rim_on {
        mask |= LEAVE_RIM;
    }
    if sun_on && let Some(p) = pixel {
        let known = KNOWN_SUN_CLASSES.contains(&p);
        if log {
            note_tiles_class(p, known);
        }
        if known {
            mask |= LEAVE_SUN;
        }
    }
    mask
}

/// Whether `(slot, entry)` is left out under `mask`.
#[inline]
pub(crate) fn at(mask: u8, slot: u8, entry: u32) -> bool {
    (mask & LEAVE_RIM != 0 && (slot, entry) == RIM) || (mask & LEAVE_SUN != 0 && (slot, entry) == SUN)
}

/// Whether this view shows a buffer left out under `mask`.
#[inline]
pub(crate) fn shown_by(mask: u8, v: &super::plan::TableView) -> bool {
    at(mask, v.slot, v.entry) && v.shape & 63 == BYTES
}

/// Subset of `mask` bits that actually appear in `run`, used as the low 2 bits of the cached run key.
#[inline]
pub(crate) fn mask_for(mask: u8, run: &super::plan::Run) -> u8 {
    let mut used = 0u8;
    for (_, v) in &run.views {
        if v.shape & 63 == BYTES {
            if mask & LEAVE_RIM != 0 && (v.slot, v.entry) == RIM {
                used |= LEAVE_RIM;
            }
            if mask & LEAVE_SUN != 0 && (v.slot, v.entry) == SUN {
                used |= LEAVE_SUN;
            }
        }
    }
    used
}

/// The entries left out under `mask`, for programs that find their views by the numbers in the title's table.
pub(crate) fn numbered(mask: u8, slot: u8, numbers: &[(u8, u32)]) -> [Option<u32>; 2] {
    [
        (mask & LEAVE_RIM != 0 && slot == RIM.0 && numbers.contains(&RIM)).then_some(RIM.1),
        (mask & LEAVE_SUN != 0 && slot == SUN.0 && numbers.contains(&SUN)).then_some(SUN.1),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::plan::{Run, TableView};
    use super::*;

    /// All three tiled-lighting pixel programs name both `rim` `(0, 44)` and `sun_power` `(0, 29)` at the same places, and zeroing `sun_power`
    /// cuts both direct sun and the 7-slice sky harmonics cleanly in `tiled_lighting.hlsli`.
    #[test]
    fn the_buffers_are_where_the_programs_read_them() {
        for views in [
            include_str!("../../../../shaders/replace/1cd9bc634417a981.pixel.tsrvs"),
            include_str!("../../../../shaders/replace/48e74d16cbfa45e3.pixel.tsrvs"),
            include_str!("../../../../shaders/replace/a9a0b814cd938ec0.pixel.tsrvs"),
        ] {
            assert!(views.lines().any(|l| l.trim() == format!("9 {} {} raw", RIM.0, RIM.1)));
            assert!(views.lines().any(|l| l.trim() == format!("8 {} {} raw", SUN.0, SUN.1)));
        }
        let program = include_str!("../../../../shaders/replace/tiled_lighting.hlsli");
        assert!(program.contains("ByteAddressBuffer rim : register(t9, space2);"));
        assert!(program.contains("ByteAddressBuffer sun_power : register(t8, space2);"));
        let gain = "const float3 more = asfloat(rim.Load3(at_rim)) * (asfloat(rim.Load(24u + at_rim)) * part);";
        assert!(program.contains(gain), "with noughts there it is nothing");
        assert_eq!(program.matches("rim.Load").count(), 4);
        assert!(
            program.contains("const bool sunny = asuint(pass[3].x) != 0u && sun_power.Load(84u + begins(8u)) != 0u;"),
            "zeroed sun_power must gate sunny off"
        );
        assert!(
            program.contains("const float shadow = sunny ? sun_shadow(px, shadow_here, tile, uint2(words94.y, word110), raw_depth) : 0.0f;"),
            "sun_shadow must be skipped when sunny is false"
        );
    }

    /// Volumetric fog (`gather_classified.hlsli`) is a compute shader and never reads `t8` `(0, 29)`, so zeroing `t8` on `TILES`
    /// never zeroes volumetric fog sun lighting.
    #[test]
    fn gather_classified_fog_never_reads_t8_29() {
        let fog = include_str!("../../../../shaders/replace/gather_classified.hlsli");
        assert!(!fog.contains("sun_power"), "gather_classified.hlsli must not depend on tiled_lighting sun_power");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
        let mut checked = 0usize;
        for entry in std::fs::read_dir(&dir).expect("read shaders/replace") {
            let path = entry.expect("dir entry").path();
            if path.extension().and_then(|e| e.to_str()) != Some("tsrvs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("read tsrvs");
            if text.contains("gather_classified") {
                checked += 1;
                assert!(
                    !text.lines().any(|l| {
                        let mut parts = l.split_whitespace();
                        matches!((parts.nth(1), parts.next()), (Some("0"), Some("29")))
                    }),
                    "{} must not bind (0, 29)",
                    path.display()
                );
            }
        }
        assert!(checked >= 20, "expected to audit all gather_classified compute tsrvs, found {checked}");
    }

    #[test]
    fn only_those_views_of_known_tiles_draws() {
        let view = |slot, entry, shape| TableView { shift_index: 9, slot, entry, shape };
        let both = LEAVE_RIM | LEAVE_SUN;
        // Rim only
        assert!(shown_by(LEAVE_RIM, &view(0, 44, 11)) && shown_by(LEAVE_RIM, &view(0, 44, 11 | 0x40)));
        assert!(!shown_by(LEAVE_RIM, &view(0, 29, 11)));
        // Sun only
        assert!(shown_by(LEAVE_SUN, &view(0, 29, 11)) && shown_by(LEAVE_SUN, &view(0, 29, 11 | 0x40)));
        assert!(!shown_by(LEAVE_SUN, &view(0, 44, 11)));
        // Both
        assert!(shown_by(both, &view(0, 44, 11)) && shown_by(both, &view(0, 29, 11)));
        assert!(!shown_by(both, &view(1, 29, 11)) && !shown_by(both, &view(0, 28, 11)) && !shown_by(both, &view(0, 29, 2)));
        assert_eq!(numbered(LEAVE_RIM, 0, &[(0, 7), (0, 29), (0, 44)]), [Some(44), None]);
        assert_eq!(numbered(LEAVE_SUN, 0, &[(0, 7), (0, 29), (0, 44)]), [None, Some(29)]);
        assert_eq!(numbered(both, 0, &[(0, 7), (0, 29), (0, 44)]), [Some(44), Some(29)]);
        assert_eq!(numbered(both, 1, &[(1, 44), (1, 29)]), [None, None]);
        assert_eq!(numbered(both, 0, &[(0, 45)]), [None, None]);

        let run = Run { param: 0, count: 2, views: vec![(0, view(0, 29, 11)), (1, view(0, 44, 11))] };
        assert_eq!(mask_for(0, &run), 0);
        assert_eq!(mask_for(LEAVE_RIM, &run), LEAVE_RIM);
        assert_eq!(mask_for(LEAVE_SUN, &run), LEAVE_SUN);
        assert_eq!(mask_for(both, &run), both);
        assert!(std::mem::align_of::<Run>() >= 4, "2 low bits of Run pointer must be free for cache key");

        // Known pixel classes get LEAVE_SUN; unknown classes keep engine sun safely; non-TILES gets 0.
        for &known in &KNOWN_SUN_CLASSES {
            assert_eq!(left_out_with(true, true, true, Some(TILES), Some(known), false), both);
            assert_eq!(left_out_with(true, true, false, Some(TILES), Some(known), false), LEAVE_RIM);
            assert_eq!(left_out_with(true, false, true, Some(TILES), Some(known), false), LEAVE_SUN);
            assert_eq!(left_out_with(false, true, true, Some(TILES), Some(known), false), 0);
        }
        assert_eq!(left_out_with(true, true, true, Some(TILES), Some(0xdead_beef_cafe_babe), false), LEAVE_RIM);
        assert_eq!(left_out_with(true, false, true, Some(TILES), Some(0xdead_beef_cafe_babe), false), 0);
        assert_eq!(left_out_with(true, true, true, Some(0x1234), Some(KNOWN_SUN_CLASSES[0]), false), 0);
        // (Nobody asked for path traced light here.)
        assert_eq!(left_out(Some(TILES), Some(KNOWN_SUN_CLASSES[0])), 0);
    }
}
