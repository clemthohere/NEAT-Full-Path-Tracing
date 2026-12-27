// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Shade that does not flash: the light from all around keeps its history beside things (`shaders/replace/34fb51b8a0312e82.compute.hlsl`, which says
//! why the title's own way lost it). A word of ours in the place of one of the engine's, which that program does not read, turns it on while DLSS Ray
//! Reconstruction makes the picture. Otherwise the title's own way stays, for which its own smoothing is made.
//!
//! `LARP_STEADY_LIGHT=0`: always as the title has it. `set steady_light off` in a scene does the same, to compare.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The program that mixes this frame's light from all around with that of the frames before.
const HISTORY: u64 = 0x34fb_51b8_a031_2e82;

/// A scene has it as the title does.
static LEFT: AtomicBool = AtomicBool::new(false);

/// The words of ours for a program that reads them, by their numbers. (Always for that one: what the engine left there is not meant for it.)
#[inline]
pub(crate) fn words(hash: u64) -> Option<[(u32, u32); 2]> {
    if hash != HISTORY {
        return None;
    }
    static WANTED: OnceLock<bool> = OnceLock::new();
    let wanted = *WANTED.get_or_init(|| std::env::var("LARP_STEADY_LIGHT").map_or(true, |v| v.trim() != "0"));
    let on = wanted && !LEFT.load(Relaxed) && super::rrhit::raw();
    Some([(0, u32::from(on)), super::raw_shadows::NO_WORD])
}

/// For a scene: `on` (as in play) or `off`.
pub(crate) fn try_out(value: &str) -> Result<(), String> {
    LEFT.store(
        match value {
            "on" => false,
            "off" => true,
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
    fn one_program_has_the_word_and_reads_it() {
        // (Without Ray Reconstruction it says no, which is the title's way.)
        assert_eq!(words(HISTORY), Some([(0, 0), super::super::raw_shadows::NO_WORD]));
        assert_eq!(words(1), None);
        assert!(try_out("off").is_ok() && try_out("on").is_ok() && try_out("1").is_err());
        let program = include_str!("../../../../shaders/replace/34fb51b8a0312e82.compute.hlsl");
        assert!(program.contains("const bool steady = ud[0].x != 0u;"));
    }
}
