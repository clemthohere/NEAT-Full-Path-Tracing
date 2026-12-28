//! How much of each surface the haze lets through, for the guides of DLSS Ray Reconstruction (`let_through` in `shaders/rr_decode.hlsl`).
//!
//! The picture Ray Reconstruction is given has the title's haze in it, its guides came from the surfaces alone. In a hurricane next to nothing of a
//! glass tower comes through, but the guides said "black glass" there. (The dark panes such a tower had were in the picture itself: `docs/PC_RENDER.md`, "Haze in
//! front of a surface".)
//! The title keeps what its haze lets through in a volume as wide and high as the picture, with slices that lie closer together near the eye. The last
//! pass over its haze reads it, together with the rule that says in which slice a distance lies: both are noted there ([`noted`]) for the decode.
//!
//! (Where the volume and its rule lie and how they are read is from VIPT 0.3.4 by noasden, <https://github.com/noasden/VIPT>, GPL-3.0-or-later:
//! `fogLight` in `shaders/paths/instead.hlsl`.)
//!
//! `LARP_RR_HAZE=0`: the guides say nothing of the haze. `set haze_guides off` in a scene does the same, to compare.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError, Weak};

use super::rrhit::{Given, Read};
use super::textures::Tex;

/// The last pass over the haze, for the lamps that shine in it ([`super::paths`] adds its own light there).
pub(crate) const PROGRAM: u64 = 0x9c15_f00b_c280_65f6;
/// Where it is given the volume, and the bytes with the rule: a table and an entry in it.
const VOLUME: (u8, u32) = (1, 3);
const RULE: (u8, u32) = (0, 8);
/// The first byte there of how far away the last slice ends, and of the two numbers that say how the slices lie.
const REACH: u32 = 576;
const SLICES: u32 = 592;

/// At `z` metres along the view it is `slices[0] * log2(min(z / reach, 1) * slices[1] + 1)` into the volume, of 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rule {
    pub(crate) slices: [f32; 2],
    pub(crate) reach: f32,
}

impl Rule {
    /// `None` for numbers that are no such rule: the last slice would not lie anywhere near the end.
    fn of([reach, _]: [f32; 2], slices: [f32; 2]) -> Option<Rule> {
        let last = slices[0] * (slices[1] + 1.0).log2();
        let is = (1.0..=1e6).contains(&reach) && slices.iter().all(|s| s.is_finite() && *s > 0.0) && (0.5..=2.0).contains(&last);
        is.then_some(Rule { slices, reach })
    }
}

struct Noted {
    volume: Weak<Tex>,
    rule: Rule,
    frame: u64,
}

static NOTE: Mutex<Option<Noted>> = Mutex::new(None);
/// A scene has the guides without it.
static LEFT: AtomicBool = AtomicBool::new(false);
/// How much of a surface the guides tell of at the least, however thick the haze before it is.
const LEAST: f32 = 0.0;
static TRIED: AtomicU32 = AtomicU32::new(LEAST.to_bits());

/// [`LEAST`], or what a scene tries, as the shader's word.
pub(super) fn least() -> u32 {
    TRIED.load(Relaxed)
}

fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("LARP_RR_HAZE").map_or(true, |v| v.trim() != "0")) && !LEFT.load(Relaxed)
}

/// [`PROGRAM`] is about to run.
pub(super) fn noted(given: &mut dyn Given, frame: u64) {
    let Some(volume) = given.texture(VOLUME.0, VOLUME.1).filter(|t| t.title.volume()) else { return };
    let said = [REACH, SLICES].map(|from| given.constants(RULE.0, RULE.1, from));
    let new = said[0].zip(said[1]).and_then(|(reach, slices)| Rule::of(reach, slices));
    let mut note = NOTE.lock().unwrap_or_else(PoisonError::into_inner);
    // (The rule is the same all the time. Where it cannot be read once, the one before it holds.)
    let old = note.as_ref().map(|n| n.rule);
    let Some(rule) = new.or(old) else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(?said, "DLSS Ray Reconstruction: no rule for the slices of the haze, its guides say nothing of the haze yet");
        }
        return;
    };
    if old != Some(rule) {
        let size = [volume.title.width as u32, volume.title.height, volume.title.depth];
        tracing::info!(?size, format = volume.format, reach = rule.reach, slices = ?rule.slices, "DLSS Ray Reconstruction: its guides know the haze");
    }
    *note = Some(Noted { volume: std::sync::Arc::downgrade(&volume), rule, frame });
}

/// What a fresh frame left of it, if the guides are to know it.
pub(super) fn find(now: u64) -> Option<(Read, Rule)> {
    let note = NOTE.lock().unwrap_or_else(PoisonError::into_inner);
    let n = note.as_ref().filter(|n| wanted() && n.frame.abs_diff(now) <= super::rrhit::FRESH)?;
    let read = Read::shares(&n.volume);
    if read.is_none()
        && let Some(volume) = n.volume.upgrade()
    {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(format = volume.format, casts = ?volume.casts, "DLSS Ray Reconstruction: the haze is in a format its guides cannot read");
        }
    }
    Some((read?, n.rule))
}

/// For a scene: `on` (as in play), `off`, or from 0 to 1 the least of a surface that is told of ([`LEAST`]).
pub(crate) fn try_out(value: &str) -> Result<(), String> {
    let least = match value {
        "on" | "off" => LEAST,
        _ => value.parse().ok().filter(|v| (0.0..=1.0).contains(v)).ok_or("it is on, off or a number from 0 to 1")?,
    };
    LEFT.store(value == "off", Relaxed);
    TRIED.store(least.to_bits(), Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_ends_with_the_last_slice() {
        // What the title says: ten doublings, up to 10 km.
        let rule = Rule { slices: [0.1, 1023.0], reach: 10000.0 };
        assert_eq!(Rule::of([10000.0, 1.0], [0.1, 1023.0]), Some(rule));
        for (reach, slices) in [(0.0, [0.1, 1023.0]), (f32::NAN, [0.1, 1023.0]), (10000.0, [0.0, 0.0]), (10000.0, [-0.1, 1023.0]), (10000.0, [0.1, f32::INFINITY]), (10000.0, [5.0, 31.0])] {
            assert_eq!(Rule::of([reach, 0.0], slices), None, "{reach} {slices:?}");
        }
    }

    #[test]
    fn the_places_are_those_path_traced_light_reads() {
        let program = include_str!("../../shaders/paths/instead.hlsl");
        assert!(program.contains(&format!("farBuf.Load2({SLICES}u + shift)")) && program.contains(&format!("farBuf.Load({REACH}u + shift)")));
        assert!(program.contains("saturate(rule.x * log2(saturate(z / reach) * rule.y + 1.0))"));
        assert_eq!(super::super::paths::Role::of(PROGRAM), Some(super::super::paths::Role::Haze));
    }

    #[test]
    fn a_scene_turns_it_off_and_on() {
        assert!(try_out("off").is_ok() && !wanted());
        assert!(try_out("0.4").is_ok() && wanted() && least() == 0.4f32.to_bits());
        assert!(try_out("on").is_ok() && least() == LEAST.to_bits() && ["", "2", "nan", "-0.1"].iter().all(|v| try_out(v).is_err()));
    }
}
