//! Another kind of noise in place of the title's interleaved gradient noise, for the programs whose picture DLSS Ray Reconstruction makes.
//!
//! The title's noise is `frac(52.9829189 * frac(0.06711056 * x + 0.00583715 * y))` of the pixel, moved by 5.588238 times a number of the frame
//! (0 to 63) along both axes. It is a grating: its own temporal pass takes the mean of a pixel's neighbours, over which it is even. Ray
//! Reconstruction looks for noise that differs at random from pixel to pixel, takes the grating for detail of the scene and enlarges it: hair
//! under a net of small squares. The noise here is a hash of the pixel, moved on from frame to frame by the golden ratio: no pattern within a
//! frame, and as even over a pixel's frames as numbers of one kind can be.
//!
//! `shaders/replace/rr_noise.hlsli` has the same for programs written by hand.
use std::collections::HashMap;

use super::{Bin, Cast, Lower, V, Value, Why};
use crate::gfx10::{Fields, Operand};
use crate::ir::{Inst, Program, Reg};

/// 52.9829189, 0.06711056, 0.00583715 and 5.588238 as the console code has them.
const OUTER: u32 = 0x4253_ee82;
const ALONG_X: u32 = 0x3d89_7143;
const ALONG_Y: u32 = 0x3bbf_4590;
const STEP: u32 = 0x40b2_d2d8;

thread_local! {
    static WANTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with this noise in what is translated on this thread.
pub fn with_even_noise<T>(f: impl FnOnce() -> T) -> T {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            WANTED.set(self.0);
        }
    }
    let _back = Back(WANTED.replace(true));
    f()
}

/// Where the title's noise is made: its place along both axes, moved by the frame, and the number of the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Noise {
    x: Value,
    y: Value,
    frame: Value,
}

/// The instructions (block, place) of `p` that make the title's noise, if this translation is to have the other.
pub(super) fn sites(p: &Program) -> HashMap<(usize, usize), Noise> {
    if WANTED.get() { find(p) } else { HashMap::new() }
}

fn find(p: &Program) -> HashMap<(usize, usize), Noise> {
    let mut made: HashMap<Value, &Inst> = HashMap::new();
    for inst in p.blocks.iter().flat_map(|b| &b.insts) {
        made.extend(inst.writes.iter().map(|w| (w.1, inst)));
    }
    let noise = |inst: &Inst| {
        let outer = made.get(&fract_of(inst)?)?;
        let inner = made.get(&fract_of(made.get(&scaled(outer, OUTER)?)?)?)?;
        // the sum of the two axes, of which either may come first
        let (x, y) = [(ALONG_X, ALONG_Y, false), (ALONG_Y, ALONG_X, true)].into_iter().find_map(|(last, first, turned)| {
            let (a, rest) = added(inner, last)?;
            let b = scaled(made.get(&rest)?, first)?;
            Some(if turned { (b, a) } else { (a, b) })
        })?;
        Some(Noise { x, y, frame: frame_of(&made, x, 3)? })
    };
    let mut out = HashMap::new();
    for (b, block) in p.blocks.iter().enumerate() {
        out.extend(block.insts.iter().enumerate().filter_map(|(i, inst)| Some(((b, i), noise(inst)?))));
    }
    out
}

/// The operands of a plain instruction (no part of a register, no sign, no clamp).
fn plain(inst: &Inst) -> Option<&[Operand]> {
    match &inst.fields {
        Fields::Valu(v) if v.neg == 0 && v.abs == 0 && !v.clamp && v.omod == 0 => Some(&v.src),
        _ => None,
    }
}

fn value(inst: &Inst, op: Operand) -> Option<Value> {
    match op {
        Operand::Vector { reg, .. } => inst.read(Reg::V(reg)),
        Operand::Scalar { code, .. } => inst.read(Reg::S(code)),
        _ => None,
    }
}

fn fract_of(inst: &Inst) -> Option<Value> {
    if inst.name() != "v_fract_f32" {
        return None;
    }
    value(inst, *plain(inst)?.first()?)
}

/// What is multiplied by `k`, where the instruction is no more than that.
fn scaled(inst: &Inst, k: u32) -> Option<Value> {
    if !matches!(inst.name(), "v_mul_f32" | "v_mul_legacy_f32") {
        return None;
    }
    times(inst, plain(inst)?, k)
}

fn times(inst: &Inst, src: &[Operand], k: u32) -> Option<Value> {
    match *src.get(..2)? {
        [Operand::Literal(l), op] | [op, Operand::Literal(l)] if l == k => value(inst, op),
        _ => None,
    }
}

/// What is multiplied by `k`, and what is added to it.
fn added(inst: &Inst, k: u32) -> Option<(Value, Value)> {
    let src = plain(inst)?;
    let scaled = times(inst, src, k)?;
    match inst.name() {
        "v_fmac_f32" | "v_mac_f32" | "v_mac_legacy_f32" => {
            let Fields::Valu(v) = &inst.fields else { return None };
            Some((scaled, value(inst, v.dst?)?))
        }
        "v_fma_f32" | "v_mad_f32" | "v_mad_legacy_f32" | "v_fmaak_f32" | "v_madak_f32" => Some((scaled, value(inst, *src.get(2)?)?)),
        _ => None,
    }
}

/// The number of the frame the place `x` along an axis was moved by.
fn frame_of(made: &HashMap<Value, &Inst>, x: Value, steps: u32) -> Option<Value> {
    let inst = made.get(&x)?;
    let src = plain(inst)?;
    if let Some(frame) = times(inst, src, STEP) {
        return Some(frame);
    }
    if steps == 0 {
        return None;
    }
    // only what is added goes in whole
    let terms: Vec<Value> = match inst.name() {
        "v_add_f32" | "v_mov_b32" => src.iter().filter_map(|&op| value(inst, op)).collect(),
        "v_fma_f32" | "v_mad_f32" => src.get(2).and_then(|&op| value(inst, op)).into_iter().collect(),
        "v_fmac_f32" | "v_mac_f32" => {
            let Fields::Valu(v) = &inst.fields else { return None };
            v.dst.and_then(|op| value(inst, op)).into_iter().collect()
        }
        _ => return None,
    };
    terms.into_iter().find_map(|v| frame_of(made, v, steps - 1))
}

impl Lower<'_> {
    /// The other noise for the instruction being emitted, if it makes the title's.
    pub(super) fn even_noise(&mut self) -> Result<Option<V>, Why> {
        let Some(&Noise { x, y, frame }) = self.noises.get(&self.cur_site) else { return Ok(None) };
        let c = self.cur;
        let frame = self.float_of(frame)?;
        let step = self.s.m.f32(STEP);
        let moved = self.s.m.bin(c, Bin::Mul, frame, step);
        let axis = |l: &mut Self, v: Value| -> Result<V, Why> {
            // in halves of a pixel: some programs name a pixel by its middle
            let v = l.float_of(v)?;
            let v = l.s.m.bin(c, Bin::Sub, v, moved);
            let two = l.s.m.f32(2.0f32.to_bits());
            let v = l.s.m.bin(c, Bin::Mul, v, two);
            let v = l.unary(26, v);
            Ok(l.s.m.cast(c, Cast::FpToSi, v, l.s.t.i32))
        };
        let (x, y) = (axis(self, x)?, axis(self, y)?);
        let k = |l: &mut Self, op: Bin, v: V, k: u32| {
            let k = l.s.m.i32(k);
            l.s.m.bin(c, op, v, k)
        };
        // PCG's hash (RXS M XS, 32 bits) of the pixel
        let y = k(self, Bin::Shl, y, 16);
        let key = self.s.m.bin(c, Bin::Add, x, y);
        let key = k(self, Bin::Mul, key, 747_796_405);
        let key = k(self, Bin::Add, key, 2_891_336_453);
        let by = k(self, Bin::LShr, key, 28);
        let by = k(self, Bin::Add, by, 4);
        let high = self.s.m.bin(c, Bin::LShr, key, by);
        let word = self.s.m.bin(c, Bin::Xor, high, key);
        let word = k(self, Bin::Mul, word, 277_803_737);
        let high = k(self, Bin::LShr, word, 22);
        let word = self.s.m.bin(c, Bin::Xor, high, word);
        // the golden ratio on for each frame, as a fraction of 2^32
        let frame = self.s.m.cast(c, Cast::FpToUi, frame, self.s.t.i32);
        let on = k(self, Bin::Mul, frame, 0x9e37_79b9);
        let word = self.s.m.bin(c, Bin::Add, word, on);
        let word = k(self, Bin::LShr, word, 8);
        let r = self.s.m.cast(c, Cast::UiToFp, word, self.s.t.f32);
        let unit = self.s.m.f32((1.0f32 / 16_777_216.0).to_bits());
        Ok(Some(self.s.m.bin(c, Bin::Mul, r, unit)))
    }
}
