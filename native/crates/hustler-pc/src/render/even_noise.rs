// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! The noise the title draws hair with, without its pattern while DLSS Ray Reconstruction makes the picture.
//!
//! Which strands a pixel sees and how their light turns is chosen by noise that is a fine grating (interleaved gradient noise). The title's own
//! smoothing over the frames makes it even. Ray Reconstruction takes it for detail of the scene and enlarges it: a net of small squares over the
//! hair. The programs of the hair (`larp-shader`'s `emit/even_noise.rs`, `shaders/replace/2d0cace65bc05bb2.pixel.hlsl`) have another noise beside
//! the title's, random from pixel to pixel, and take it while a word of ours ([`word`]) is not 0.
//!
//! `LARP_HAIR_NOISE=0`: always the title's. `set hair_noise off` in a scene does the same, to compare.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// A scene has it as the title does.
static LEFT: AtomicBool = AtomicBool::new(false);

/// The word those programs read (`larp_shader`'s `USER_EVEN_NOISE`).
#[inline]
pub(crate) fn word() -> u32 {
    static WANTED: OnceLock<bool> = OnceLock::new();
    let wanted = *WANTED.get_or_init(|| std::env::var("LARP_HAIR_NOISE").map_or(true, |v| v.trim() != "0"));
    u32::from(wanted && !LEFT.load(Relaxed) && super::rrhit::raw())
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
    fn the_program_written_by_hand_reads_the_word() {
        // (Without Ray Reconstruction it says no, which is the title's way.)
        assert_eq!(word(), 0);
        assert!(try_out("off").is_ok() && try_out("on").is_ok() && try_out("1").is_err());
        // The last of the title's 15 words is before it, as larp-shader hands them to a program with nothing promoted.
        assert!(include_str!("../../../../shaders/replace/2d0cace65bc05bb2.pixel.hlsl").contains("const uint evenNoise   = ud[3].w;"));
    }
}
