// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! The noise the title draws hair with, without its pattern while DLSS Ray Reconstruction makes the picture.
//!
//! Which strands a pixel sees and how their light turns is chosen by noise that is a fine grating (interleaved gradient noise). The title's own
//! smoothing over the frames makes it even. Ray Reconstruction takes it for detail of the scene and enlarges it: a net of small squares over the
//! hair. The programs of the hair (`larp-shader`'s `emit/even_noise.rs`, `shaders/replace/2d0cace65bc05bb2.pixel.hlsl`) have another noise beside
//! the title's, random from pixel to pixel, and take it while a word of ours ([`word`]) is not 0.
//!
//! `LARP_HAIR_NOISE=0`: always the title's.
use std::sync::OnceLock;

/// The word those programs read (`larp_shader`'s `USER_EVEN_NOISE`).
#[inline]
pub(crate) fn word() -> u32 {
    static ON: OnceLock<bool> = OnceLock::new();
    let on = *ON.get_or_init(|| !std::env::var("LARP_HAIR_NOISE").is_ok_and(|v| is_off(&v)));
    u32::from(on && super::rrhit::raw())
}

fn is_off(value: &str) -> bool {
    value.trim() == "0" || value.trim().eq_ignore_ascii_case("off")
}
