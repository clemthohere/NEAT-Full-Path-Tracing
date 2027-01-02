// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from Tequila v1.1.0 (recompdev/tequila @ 06488e79 / 156812b6, GPL-3.0-or-later).
//! Sound mixer filter micro-optimization (`+0x4DCD7D0`). `LARP_TICK_4DCD=0` leaves it as the game has it.
//!
//! **A filter of the mixer's** (`+0x4DCD7D0`), 256 samples a call, four at a time. Its loop waits for itself: four samples need the four before them.
//! The game keeps both halves of a sum in one register of eight and moves values between the halves twice in each turn, at three cycles a move. Here
//! the halves are two registers. The table it begins with is turned from rows to columns with eight shuffles in place of 32 calls. The operations on
//! the samples and their order are the game's.
//!
//! Note: The occlusion triangle hook (`+0x4DE9760`/`+0x4DE98B0`) from upstream `tick_4dcd.rs` is intentionally omitted here because NEAT's
//! `engine/occlusion.rs` already owns and vectorizes those RVAs (zero RVA collision).

use std::arch::x86_64::*;
use std::sync::atomic::AtomicUsize;

use super::title_code::{self, Site};

const SWITCH: &str = "LARP_TICK_4DCD";

/// 256 samples, what the filter takes of the last three samples that came in, what it takes back of the last two that went out, and those: two out, two in.
#[cfg(test)]
type Filter = unsafe extern "system" fn(*mut f32, f32, f32, f32, f32, f32, *mut f32);

const FILTER: Site = Site {
    at: 0x4dc_d7d0,
    bytes: &[
        0x55, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0xb8, 0x05, 0x00, 0x00, 0x48, 0x8d, 0xac, 0x24, 0x80, 0x00, 0x00, 0x00, 0xc5, 0x78, 0x29, 0xa5, 0x20,
    ],
};
/// Its first five instructions.
const FILTER_ENTRY: usize = 11;
/// (Never called: ours does the whole of it.)
static FILTER_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
const SAMPLES: usize = 256;

/// In place of [`FILTER`].
///
/// Four samples that go out are a sum of eight products: the four that came in, the two in and the two out before them, each times a column of a table.
///
/// # Safety
/// `samples` are 256 and `last` four, on 16 bytes each, and nobody else has them now. The processor has AVX2 and FMA, as the title asks of it everywhere.
#[target_feature(enable = "avx2,fma")]
unsafe extern "system" fn filter(samples: *mut f32, in0: f32, in1: f32, in2: f32, out1: f32, out2: f32, last: *mut f32) {
    // (The sign is turned, not the number taken from nought: that is what the title does, and it differs for nought.)
    let (out1, out2) = (-out1, -out2);
    let (by1, by2) = (_mm256_set1_ps(out1), _mm256_set1_ps(out2));
    // A row a sample. Each begins with what a sample takes itself, and puts the rows of the two before it in place of those samples.
    let row0 = _mm256_setr_ps(0.0, 0.0, 0.0, in0, in1, in2, out1, out2);
    let row1 = _mm256_fmadd_ps(row0, by1, _mm256_setr_ps(0.0, 0.0, in0, in1, in2, 0.0, out2, 0.0));
    let row2 = _mm256_fmadd_ps(row1, by1, _mm256_setr_ps(0.0, in0, in1, in2, 0.0, 0.0, 0.0, 0.0));
    let row2 = _mm256_fmadd_ps(row0, by2, row2);
    let row3 = _mm256_fmadd_ps(row2, by1, _mm256_setr_ps(in0, in1, in2, 0.0, 0.0, 0.0, 0.0, 0.0));
    let row3 = _mm256_fmadd_ps(row1, by2, row3);
    // Rows to columns: 0 to 3 in the lower halves, 4 to 7 in the upper ones.
    let pd = |v| _mm256_castps_pd(v);
    let (low01, high01) = (pd(_mm256_unpacklo_ps(row0, row1)), pd(_mm256_unpackhi_ps(row0, row1)));
    let (low23, high23) = (pd(_mm256_unpacklo_ps(row2, row3)), pd(_mm256_unpackhi_ps(row2, row3)));
    let halves = |v| (_mm256_castps256_ps128(_mm256_castpd_ps(v)), _mm256_extractf128_ps::<1>(_mm256_castpd_ps(v)));
    let (new3, old_in1) = halves(_mm256_unpacklo_pd(low01, low23));
    let (new2, old_in2) = halves(_mm256_unpackhi_pd(low01, low23));
    let (new1, old_out1) = halves(_mm256_unpacklo_pd(high01, high23));
    let (new0, old_out2) = halves(_mm256_unpackhi_pd(high01, high23));

    // SAFETY: by contract.
    unsafe {
        let v = _mm_load_ps(last);
        let (mut y1, mut y2) = (_mm_shuffle_ps::<0x00>(v, v), _mm_shuffle_ps::<0x55>(v, v));
        let (mut x1, mut x2) = (_mm_shuffle_ps::<0xaa>(v, v), _mm_shuffle_ps::<0xff>(v, v));
        for four in 0..SAMPLES / 4 {
            let at = samples.add(four * 4);
            // (The order of these sums is the title's: another one rounds differently.)
            let one = _mm_fmadd_ps(old_out1, y1, _mm_mul_ps(x1, old_in1));
            let two = _mm_fmadd_ps(old_out2, y2, _mm_mul_ps(x2, old_in2));
            let x = _mm_load_ps(at);
            (x1, x2) = (_mm_shuffle_ps::<0xff>(x, x), _mm_shuffle_ps::<0xaa>(x, x));
            let one = _mm_fmadd_ps(new1, _mm_shuffle_ps::<0x55>(x, x), _mm_fmadd_ps(x1, new3, one));
            let two = _mm_fmadd_ps(new0, _mm_shuffle_ps::<0x00>(x, x), _mm_fmadd_ps(x2, new2, two));
            let y = _mm_add_ps(two, one);
            _mm_store_ps(at, y);
            (y1, y2) = (_mm_shuffle_ps::<0xff>(y, y), _mm_shuffle_ps::<0xaa>(y, y));
        }
        _mm_store_ps(last, _mm_movelh_ps(_mm_unpacklo_ps(y1, y2), _mm_unpacklo_ps(x1, x2)));
    }
}

/// Call before the game runs.
pub(super) fn install(base: usize) {
    // SAFETY: the mapped program of the build, before any thread of the game runs.
    title_code::guard(SWITCH, "a filter of the mixer's", "it takes longer", || unsafe { place_filter(base) });
}

/// # Safety
/// `base` is the mapped program of the build, of which nothing runs yet; the bytes at the site are compared.
unsafe fn place_filter(base: usize) -> Result<(), String> {
    // SAFETY: by contract.
    unsafe { title_code::compare(base, &[&FILTER]) }?;
    // SAFETY: the start of a function, whole instructions without an address in them; ours has its signature and is never freed.
    unsafe { larp_loader::detour(base + FILTER.at, &FILTER.bytes[..FILTER_ENTRY], &[], filter as *const () as usize, &FILTER_ORIGINAL) }
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::title_code::image::Image;
    use super::*;

    struct Random(u64);
    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() >> 20) as usize % n
        }
        fn part(&mut self) -> f32 {
            (self.next() >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        }
        fn share(&mut self) -> f32 {
            self.part().abs()
        }
    }

    fn same(a: f32, b: f32) -> bool {
        a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
    }

    #[repr(C, align(32))]
    #[derive(Clone, PartialEq)]
    struct Block {
        samples: [f32; SAMPLES],
        last: [f32; 4],
    }
    impl Block {
        fn new(r: &mut Random) -> Self {
            Self { samples: std::array::from_fn(|_| r.part()), last: std::array::from_fn(|_| r.part()) }
        }
        fn run(&mut self, filter: Filter, by: [f32; 5]) {
            // SAFETY: as many as the filter takes, on 32 bytes.
            unsafe { filter(self.samples.as_mut_ptr(), by[0], by[1], by[2], by[3], by[4], self.last.as_mut_ptr()) }
        }
        fn is(&self, other: &Self) -> bool {
            self.samples.iter().chain(&self.last).zip(other.samples.iter().chain(&other.last)).all(|(a, b)| same(*a, *b))
        }
    }

    fn numbers(r: &mut Random) -> [f32; 5] {
        let (sin, cos) = (std::f32::consts::PI * 10f32.powf(-3.0 + 2.9 * r.share())).sin_cos();
        let a = sin / (0.6 + 8.0 * r.share());
        let side = match r.below(5) {
            0 | 1 => 1.0 - cos,
            2 | 3 => -1.0 - cos,
            _ => return [3.0, 3.0, 3.0, 0.5, 0.5].map(|most| r.part() * most),
        };
        [side.abs() / 2.0, side, side.abs() / 2.0, -2.0 * cos, 1.0 - a].map(|x| x / (1.0 + a))
    }

    fn plainly(block: &mut Block, [in0, in1, in2, out1, out2]: [f32; 5]) {
        let (o1, o2) = (-out1, -out2);
        let rows = |row: &[f32; 8], by: f32, to: [f32; 8]| -> [f32; 8] { std::array::from_fn(|n| row[n].mul_add(by, to[n])) };
        let row0 = [0.0, 0.0, 0.0, in0, in1, in2, o1, o2];
        let row1 = rows(&row0, o1, [0.0, 0.0, in0, in1, in2, 0.0, o2, 0.0]);
        let row2 = rows(&row0, o2, rows(&row1, o1, [0.0, in0, in1, in2, 0.0, 0.0, 0.0, 0.0]));
        let row3 = rows(&row1, o2, rows(&row2, o1, [in0, in1, in2, 0.0, 0.0, 0.0, 0.0, 0.0]));
        let [mut y1, mut y2, mut x1, mut x2] = block.last;
        for four in block.samples.chunks_exact_mut(4) {
            let x = [four[0], four[1], four[2], four[3]];
            for (out, row) in four.iter_mut().zip([&row0, &row1, &row2, &row3]) {
                let one = x[1].mul_add(row[2], x[3].mul_add(row[0], row[6].mul_add(y1, x1 * row[4])));
                let two = x[0].mul_add(row[3], x[2].mul_add(row[1], row[7].mul_add(y2, x2 * row[5])));
                *out = two + one;
            }
            (y1, y2, x1, x2) = (four[3], four[2], x[3], x[2]);
        }
        block.last = [y1, y2, x1, x2];
    }

    #[test]
    fn the_filter_is_the_one_written_down_plainly() {
        let mut r = Random(0x9e37_79b9_7f4a_7c15);
        for _ in 0..400 {
            let (mut ours, by) = (Block::new(&mut r), numbers(&mut r));
            let mut plain = ours.clone();
            ours.run(filter, by);
            plainly(&mut plain, by);
            assert!(ours.is(&plain), "{by:?}");
            assert_ne!(ours.samples[SAMPLES - 1], 0.0);
        }
    }

    #[test]
    fn refuses_other_code_for_filter() {
        let image = Image::new(&[&FILTER]);
        image.refuses_other_code(&[&FILTER], place_filter);
    }
}
