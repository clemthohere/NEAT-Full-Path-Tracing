// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Rain that leaves behind it what it is: the drops keep their own motion and depth to themselves while DLSS makes the picture.
//!
//! What can be seen through leaves its vector and its depth in a picture of its own, and a pass before the upscaling puts them over those of the scene
//! behind. For a pane that is right. A drop of rain is one or two pixels wide, somewhere else in each frame and 20 to 30 pixels on from one frame to the
//! next: a pixel in fifty has the vector of a drop, and one in ten has such a one beside it, which DLSS goes by as well, being nearer. All those look
//! for what they were in the frames before at a place that has nothing to do with them, and begin anew. A line of a sign that is thinner than a pixel was
//! only there in the frames whose shift hit it, and flickered in rain, but stood still in dry air.
//!
//! So the program of the drops ([`DROPS`]) writes that picture in vain here: it is given a view of nothing in its place. It is the only picture the program
//! writes other than as a target, and the depth of what can be seen through, which the haze and what is drawn later go by, is one of its targets and stays.
//!
//! `LARP_RAIN_VECTORS=1`: always as the title has it. `set rain_vectors on` in a scene does the same, to compare.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The pixel program that draws the rain among what can be seen through, before its colour.
const DROPS: u64 = 0x6497_4027_a11d_aa59;
/// Where it takes that picture from: a table of the title's and the entry in it. (By the number in the table's words, not as a view of its own.)
pub(super) const WRITES: (u8, u32) = (0, 246);

/// A scene has it as the title does.
static TITLES: AtomicBool = AtomicBool::new(false);

/// Whether what this pixel program writes, but for its targets, is to go nowhere.
#[inline]
pub(super) fn in_vain(pixel: Option<u64>) -> bool {
    pixel == Some(DROPS) && wanted() && super::dlss::active()
}

fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("LARP_RAIN_VECTORS").map_or(true, |v| v.trim() != "1")) && !TITLES.load(Relaxed)
}

/// For a scene: `off` (as in play) or `on`, the title's way.
pub(crate) fn try_out(value: &str) -> Result<(), String> {
    TITLES.store(
        match value {
            "off" => false,
            "on" => true,
            _ => return Err("it is on or off".into()),
        },
        Relaxed,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_drops_write_in_vain_and_only_for_dlss() {
        // (There is no DLSS here, and the title's own way of smoothing knows what to do with the drops.)
        assert!(wanted() && !in_vain(Some(DROPS)) && !in_vain(Some(1)) && !in_vain(None));
        assert!(try_out("on").is_ok() && !wanted());
        assert!(try_out("off").is_ok() && wanted() && try_out("1").is_err());
    }
}
