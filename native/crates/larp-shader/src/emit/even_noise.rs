//! Another kind of noise in place of the title's interleaved gradient noise, for the programs whose picture DLSS Ray Reconstruction makes.
//!
//! The title's noise is `frac(52.9829189 * frac(0.06711056 * x + 0.00583715 * y))` of the pixel, moved by 5.588238 times a number of the frame
//! (0 to 63) along both axes. It is a grating: its own temporal pass takes the mean of a pixel's neighbours, over which it is even. Ray
//! Reconstruction looks for noise that differs at random from pixel to pixel, takes the grating for detail of the scene and enlarges it: hair
//! under a net of small squares. The noise here is a hash of the pixel, moved on from frame to frame by the golden ratio: no pattern within a
//! frame, and as even over a pixel's frames as numbers of one kind can be.
//!
//! The program has both, and takes this one while a word of the host's says so ([`USER_EVEN_NOISE`]): Super Resolution and the title's own
//! temporal pass get what the title made for them. `shaders/replace/rr_noise.hlsli` has the same for programs written by hand.
use std::collections::HashMap;

use super::super::shader::USER_EVEN_NOISE;
use super::{Bin, Cast, Lower, Reg, RootType, V, Value, Why, pred};
use crate::gfx10::{Fields, Operand};
use crate::ir::{Inst, Program};

/// 52.9829189, 0.06711056, 0.00583715 and 5.588238 as the console code has them.
const OUTER: u32 = 0x4253_ee82;
const ALONG_X: u32 = 0x3d89_7143;
const ALONG_Y: u32 = 0x3bbf_4590;
const STEP: u32 = 0x40b2_d2d8;

/// The programs that have it: those that choose which strands of hair a pixel sees and turn the strands' normals, from the way the title
/// draws them to the G-buffer. (Thousands of others use the title's noise, to fade things out or for single rays; no net was seen of theirs.)
const PROGRAMS: [u64; 14] = [
    0x0c03_80d9_ec64_8626, // CS_ResolveToGBufferTiled_6
    0x0ccc_1487_7cbe_c21e, // _1
    0x0ce8_8770_4e52_e51d, // PS_HairStrandGBuffer
    0x1204_a7eb_55bd_b895, // CS_ResolveToMirrorGBuffer
    0x1c81_6562_6a58_1de4, // CS_ResolveToGBufferTiled_0
    0x2d0c_ace6_5bc0_5bb2, // PS_HairStrandVBuffer (by hand too: `shaders/replace`)
    0x4454_eab1_bf64_eca9, // PS_HairStrandGBuffer
    0x54bc_c847_8432_ba15, // CS_ResolveToGBufferTiled_7
    0x7383_50c1_a01b_713a, // _3
    0xa83a_0864_ccef_9b67, // _2
    0xb6df_66af_105d_8b2d, // CS_VisHair
    0xd240_837d_597c_e9d1, // CS_ResolveToGBufferTiled_4
    0xedc4_3d3e_658a_4b9d, // CS_VisHair
    0xf7fe_cc64_e2b9_8ed5, // CS_ResolveToGBufferTiled_5
];

/// Where the title's noise is made: its place along both axes, moved by the frame, and the number of the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Noise {
    x: Value,
    y: Value,
    frame: Value,
}

/// The instructions (block, place) of program `hash` that make the title's noise, if it is one of [`PROGRAMS`].
pub(super) fn sites(p: &Program, hash: u64) -> HashMap<(usize, usize), Noise> {
    if PROGRAMS.contains(&hash) { find(p) } else { HashMap::new() }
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
    /// `titles`, what the instruction being emitted makes; where that is the title's noise and the host says so ([`USER_EVEN_NOISE`]), the other.
    pub(super) fn even_noise(&mut self, titles: V) -> Result<V, Why> {
        let Some(&Noise { x, y, frame }) = self.noises.get(&self.cur_site) else { return Ok(titles) };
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
        // PCG's hash (Melissa O'Neill's RXS M XS, 32 bits, as Mark Jarzynski and Marc Olano use it in "Hash Functions for GPU Rendering", 2020)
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
        let ours = self.s.m.bin(c, Bin::Mul, r, unit);
        let wanted = self.host_word(RootType::Other(USER_EVEN_NOISE), 0, 0);
        let zero = self.s.m.i32(0);
        let wanted = self.s.m.cmp(c, pred::NE, wanted, zero);
        Ok(self.s.m.select(c, wanted, ours, titles))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `v_<op> v<to>, <src0>, v<src1>`; VGPR n as src0 is 256 + n, 255 the literal behind the instruction.
    fn vop2(op: u32, to: u32, src0: u32, src1: u32) -> u32 {
        op << 25 | to << 17 | src1 << 9 | src0
    }

    fn fract(to: u32, from: u32) -> u32 {
        0x7e00_0000 | to << 17 | 0x20 << 9 | (256 + from)
    }

    /// The title's noise of the pixel (v0, v1) in frame v2, as its compiler writes it, with `outer` in the place of 52.98.
    fn noise(outer: u32) -> Program {
        let (add, mul, fmac) = (0x03, 0x07, 0x2b);
        let code = [
            vop2(mul, 3, 255, 2),
            STEP,
            vop2(add, 4, 256 + 3, 0),
            vop2(add, 5, 256 + 3, 1),
            vop2(mul, 5, 255, 5),
            ALONG_Y,
            vop2(fmac, 5, 255, 4),
            ALONG_X,
            fract(5, 5),
            vop2(mul, 5, 255, 5),
            outer,
            fract(6, 5),
            0xbf81_0000,
        ];
        crate::ir::build(&code.map(u32::to_le_bytes).concat(), false, 8).unwrap()
    }

    #[test]
    fn the_titles_noise_is_found_with_its_pixel_and_frame() {
        let p = noise(OUTER);
        let insts = &p.blocks[0].insts;
        let (last, noise) = find(&p).into_iter().next().expect("the noise");
        assert_eq!((find(&p).len(), last), (1, (0, 7)));
        let writes = |i: usize| insts[i].writes[0].1;
        assert_eq!((noise.x, noise.y), (writes(1), writes(2)));
        assert_eq!(Some(noise.frame), insts[0].read(Reg::V(2)));
    }

    #[test]
    fn another_noise_and_other_programs_stay() {
        assert!(find(&noise(0x4228_0000)).is_empty());
        assert!(sites(&noise(OUTER), 0x1234).is_empty() && !sites(&noise(OUTER), PROGRAMS[0]).is_empty());
        assert!(PROGRAMS.is_sorted());
    }
}
