// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! People without the title's bright edges, while the light is path traced.
//!
//! The title's lighting in tiles (`shaders/replace/tiled_lighting.hlsli`) makes the light from all around and what is mirrored stronger on people, the
//! more the flatter they are looked at, by numbers from a small buffer of its own ("rim"). No lamp or sun stands behind that: it makes them stand out
//! from a light made of probes, which knows nothing of what is behind them. Path traced light has the edges that are there, so the gain would come on
//! top of them. The buffer is left out then: in its place the programs read a buffer of nothing, and all noughts are a gain of nothing. No program
//! changes, and whenever the title's own light is on it finds its buffer again.
//!
//! `set path_through off` in a scene leaves the gain in, to compare.

/// The vertex program that all of the lighting in tiles is drawn with, whatever the pixel program.
const TILES: u64 = 0x25eb_c920_75b6_2822;
/// Where its pixel programs find the buffer: the title's table and the entry in it (register t9 in `shaders/replace/1cd9bc634417a981.pixel.tsrvs`).
const RIM: (u8, u32) = (0, 44);
/// Buffers read as bytes, as [`super::plan::TableView`] has it.
const BYTES: u8 = 11;

/// Whether a draw with this vertex program is to do without it.
#[inline]
pub(crate) fn left_out(vertex: Option<u64>) -> bool {
    super::paths::on() && vertex == Some(TILES) && super::paths::people_as_lit()
}

/// Whether this is where the buffer is found.
#[inline]
pub(crate) fn at(slot: u8, entry: u32) -> bool {
    (slot, entry) == RIM
}

/// Whether this view shows it.
#[inline]
pub(crate) fn shown_by(v: &super::plan::TableView) -> bool {
    at(v.slot, v.entry) && v.shape & 63 == BYTES
}

/// The entry, for programs that find their views by the numbers in the title's table.
pub(crate) fn numbered(slot: u8, numbers: &[(u8, u32)]) -> Option<u32> {
    (slot == RIM.0 && numbers.contains(&RIM)).then_some(RIM.1)
}

#[cfg(test)]
mod tests {
    use super::super::plan::TableView;
    use super::*;

    /// All three programs of the lighting that are ours name the buffer at the same place, and take nothing else from it than the gain.
    #[test]
    fn the_buffer_is_where_the_programs_read_it() {
        for views in [
            include_str!("../../../../shaders/replace/1cd9bc634417a981.pixel.tsrvs"),
            include_str!("../../../../shaders/replace/48e74d16cbfa45e3.pixel.tsrvs"),
            include_str!("../../../../shaders/replace/a9a0b814cd938ec0.pixel.tsrvs"),
        ] {
            assert!(views.lines().any(|l| l.trim() == format!("9 {} {} raw", RIM.0, RIM.1)));
        }
        let program = include_str!("../../../../shaders/replace/tiled_lighting.hlsli");
        assert!(program.contains("ByteAddressBuffer rim : register(t9, space2);"));
        let gain = "const float3 more = asfloat(rim.Load3(at_rim)) * (asfloat(rim.Load(24u + at_rim)) * part);";
        assert!(program.contains(gain), "with noughts there it is nothing");
        assert_eq!(program.matches("rim.Load").count(), 4);
    }

    #[test]
    fn only_that_view_of_that_draw() {
        let view = |slot, entry, shape| TableView { shift_index: 9, slot, entry, shape };
        assert!(shown_by(&view(0, 44, 11)) && shown_by(&view(0, 44, 11 | 0x40)));
        assert!(!shown_by(&view(1, 44, 11)) && !shown_by(&view(0, 43, 11)) && !shown_by(&view(0, 44, 2)));
        assert_eq!(numbered(0, &[(0, 7), (0, 44)]), Some(44));
        assert_eq!(numbered(1, &[(1, 44)]), None);
        assert_eq!(numbered(0, &[(0, 45)]), None);
        // (Nobody asked for path traced light here.)
        assert!(!left_out(Some(TILES)));
    }
}
