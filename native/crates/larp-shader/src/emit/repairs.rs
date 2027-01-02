// SPDX-License-Identifier: GPL-3.0-or-later
// What is wrong and the rule are from EngineHook (GPL-3.0-or-later); the console machine code and tests
// are ported from Tequila v2.0.0 (`415e0594`, commit `8f4c2fee` / dev#407 by thefrizzynero).
//! Console-bytecode repairs applied before GFX10->DXIL translation (TR-340 simulated water texel step).
//!
//! The near water is 64 m with 128, 256, 512 or 1024 cells a side from Low to Ultra,
//! but its maps always have 512 texels. Three compute programs worked on the maps with
//! the side of a cell, so only High was right: the water rose at a quarter, half or
//! twice its speed, and a height was looked up a quarter or half of the way to its
//! place, or twice as far.
//!
//! The side is now `cell_side * cells / texels`, patched directly in the console's GFX10
//! code before translation. Where texels and cells are as many the title's own bits are
//! kept. Bindings stay unchanged.
//!
//! - `d98ec8f21a943f44` `CS_ExtractHeightAndVelXYZ`
//! - `ee153b918d4ef2c9` `CS_ExtractHeightAndVelXYZAndDivVel`
//! - `92b4790eb4c29f6d` `CS_ResolveHeightLookUps`
//!
//! On by default; `LARP_WATER_TEXEL=0`, `LARP_PACK_CORRECTIONS=0`, or
//! `LARP_PACK_CORRECTIONS=-water-texel` turns it off.

use crate::gfx10;

/// Words `put` in the place of the program's own `has` at byte `at`.
struct Edit {
    at: usize,
    has: &'static [u32],
    put: Vec<u32>,
}

/// A repair of one console program.
struct Repair {
    /// The container's BLAKE3 digest.
    container: [u8; 32],
    /// The correction row name.
    row: &'static str,
    edits: fn() -> Vec<Edit>,
}

const fn bytes(hex: &str) -> [u8; 32] {
    let hex = hex.as_bytes();
    assert!(hex.len() == 64);
    let mut out = [0; 32];
    let mut n = 0;
    while n < 64 {
        let digit = match hex[n] {
            c @ b'0'..=b'9' => c - b'0',
            c @ b'a'..=b'f' => c - b'a' + 10,
            _ => panic!("no digit"),
        };
        out[n / 2] = out[n / 2] << 4 | digit;
        n += 1;
    }
    out
}

const fn repair(container: &str, row: &'static str, edits: fn() -> Vec<Edit>) -> Repair {
    Repair { container: bytes(container), row, edits }
}

static REPAIRS: [Repair; 3] = [
    repair(
        "d98ec8f21a943f44587cda12f75a891eb01e7563a36e02f07345fdf013070f6a",
        "water-texel",
        || water_speed(0x47c, &[0xF424_009E, 0xFA00_0018], [0x498, 0x4ac]),
    ),
    repair(
        "ee153b918d4ef2c917942c58d8fee2ee0d735a8b356648926bc878d574ff21a8",
        "water-texel",
        || water_speed(0x484, &[0xF424_00A2, 0xFA00_0018], [0x4a4, 0x4b0]),
    ),
    repair(
        "92b4790eb4c29f6d97367288b62466152f228e62093fe90f5fc60a4d0feb23e0",
        "water-texel",
        water_height,
    ),
];

/// A literal behind the instruction, as an operand.
const LIT: u32 = 255;
const VCC: u32 = 106;
#[cfg(test)]
const EXEC: u32 = 126;

const fn v(n: u32) -> u32 {
    256 + n
}

/// A small whole number as an operand.
const fn k(n: u32) -> u32 {
    assert!(n <= 64);
    128 + n
}

const fn sop2(op: u32, to: u32, a: u32, b: u32) -> u32 {
    0x8000_0000 | op << 23 | to << 16 | b << 8 | a
}

const fn vop1(op: u32, to: u32, a: u32) -> u32 {
    0x7E00_0000 | to << 17 | op << 9 | a
}

/// Its answer is in VCC; `b` is a vector register's number.
const fn vopc(op: u32, a: u32, b: u32) -> u32 {
    0x7C00_0000 | op << 17 | b << 9 | a
}

/// `b` is a vector register's number.
const fn vop2(op: u32, to: u32, a: u32, b: u32) -> u32 {
    op << 25 | to << 17 | b << 9 | a
}

const fn vop3(op: u32, to: u32) -> u32 {
    0xD400_0000 | op << 16 | to
}

const fn of(a: u32, b: u32, c: u32) -> u32 {
    a | b << 9 | c << 18
}

const fn s_cmp_eq_u32(a: u32, b: u32) -> u32 {
    0xBF06_0000 | b << 8 | a
}

const S_CSELECT_B32: u32 = 0x0A;
/// Until every picture is read.
const WAIT_IMAGES: u32 = 0xBF8C_3F70;

const MOV: u32 = 0x01;
const READFIRSTLANE: u32 = 0x02;
const CVT_F32_U32: u32 = 0x06;
const RCP: u32 = 0x2A;
const CNDMASK: u32 = 0x01;
const MUL: u32 = 0x05;
const CMP_NE_U32: u32 = 0xCD;

/// v`to`: the side of a texel of the water's maps, from a cell's in s`side`, the cells in s`cells` and the texels in `texels`. The title's own bits where
/// there are as many of both. v`spare` and VCC are free.
const fn texels_side(to: u32, side: u32, cells: u32, texels: u32, spare: u32) -> [u32; 8] {
    [
        vop1(CVT_F32_U32, to, cells),
        vop1(CVT_F32_U32, spare, texels),
        vop1(RCP, spare, v(spare)),
        vop2(MUL, to, side, to),
        vop2(MUL, to, v(spare), to),
        vop3(CMP_NE_U32, VCC),
        of(cells, texels, 0),
        vop2(CNDMASK, to, side, to),
    ]
}

/// s2, s3: the side of a cell on each axis, which the program loads at `at` with `load` and divides the flow between two texels by, in v10 and v9 from the
/// places `over` on. The cells are 8 bytes in front of it. s10: not 0 where the texels are not as many, and then s11 says how many they are. s6 to s9 and
/// v12 to v14 are free there. (What asks s2 behind it, for how the height is shaped, asks it still.)
fn water_speed(at: usize, load: &'static [u32], over: [usize; 2]) -> Vec<Edit> {
    let cells = [load[0] & !(0x7F << 6) | 6 << 6, load[1] - 8];
    let mut across = vec![
        s_cmp_eq_u32(10, k(0)),
        sop2(S_CSELECT_B32, 8, 6, 11),
        sop2(S_CSELECT_B32, 9, 7, 11),
    ];
    across.extend(texels_side(12, 2, 6, 8, 14));
    across.extend(texels_side(13, 3, 7, 9, 14));
    across.push(vop1(RCP, 10, v(12)));
    vec![
        Edit { at, has: load, put: [&cells, load].concat() },
        Edit { at: over[0], has: &[0x7E14_5402], put: across },
        Edit { at: over[1], has: &[0x7E12_5403], put: vec![vop1(RCP, 9, v(13))] },
    ]
}

/// s32, s33: the cells, s34, s35: the side of one, in front of everything that is worked out from them; from there on the texels of the map in s16 to s23,
/// and the side of one of those. v0 to v8 and v10 on are free. (A map that is not there has no texels, and reads as 0 wherever it is asked. The other map, in
/// s8 to s15, has as many: one pass makes both. Asked for its size it would be the one that is read most, and the translation would give the two other
/// registers.)
fn water_height() -> Vec<Edit> {
    let mut put = vec![
        vop1(MOV, 0, k(0)),
        0xF038_0308, // image_get_resinfo v[10:11], v0, s[16:23]
        0x0004_0A00,
        WAIT_IMAGES,
    ];
    for (cells, side, texels) in [(32, 34, 10), (33, 35, 11)] {
        put.extend([vopc(CMP_NE_U32, k(0), texels), vop2(CNDMASK, texels, cells, texels)]);
        put.extend(texels_side(12, side, cells, v(texels), 13));
        put.extend([vop1(READFIRSTLANE, side, v(12)), vop1(READFIRSTLANE, cells, v(texels))]);
    }
    put.push(vop1(RCP, 0, 34));
    vec![Edit { at: 0xa4, has: &[0x7E00_5422], put }]
}

fn word(code: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*code.get(at..)?.first_chunk()?))
}

fn put_word(code: &mut [u8], at: usize, word: u32) -> Option<()> {
    *code.get_mut(at..)?.first_chunk_mut()? = word.to_le_bytes();
    Some(())
}

/// `code` with the `edits`, which rise, and every branch and address of its own code where it was. And how far a place has moved.
fn edited(code: &[u8], edits: &[Edit]) -> Option<(Vec<u8>, impl Fn(usize) -> usize + use<>)> {
    let mut at = 0;
    for e in edits {
        let has = e.has.iter().enumerate().all(|(n, &is)| word(code, e.at + 4 * n) == Some(is));
        if e.at < at || !has {
            return None;
        }
        at = e.at + 4 * e.has.len();
    }
    // (A place at an edit is where the new words begin.)
    let steps: Vec<(usize, isize)> =
        edits.iter().map(|e| (e.at, 4 * (e.put.len() as isize - e.has.len() as isize))).collect();
    let moved = move |place: usize| {
        place.wrapping_add_signed(steps.iter().filter(|(at, _)| *at < place).map(|(_, by)| by).sum())
    };

    let mut out = code.to_vec();
    let all = gfx10::decode(code).ok()?;
    for (n, i) in all.iter().enumerate() {
        let Some(name) = i.name() else { continue };
        // (`s_swappc_b64` calls what fetches the vertices, which is no code of this program and comes back behind the call.)
        if name == "s_branch" || name.starts_with("s_cbranch_") {
            let by = i64::from(*i.words.first()? as u16 as i16);
            let to = usize::try_from(i.offset as i64 + 4 + 4 * by).ok()?;
            let by = (moved(to) as i64 - moved(i.offset) as i64 - 4) / 4;
            put_word(&mut out, i.offset, i.words[0] & 0xFFFF_0000 | u32::from(i16::try_from(by).ok()? as u16))?;
        } else if name == "s_getpc_b64" {
            // Its only use here: the low half, with what is far behind added by the next instruction.
            let add = all.get(n + 1).filter(|a| a.name() == Some("s_add_u32") && a.words.len() == 2)?;
            let low = i.words[0] >> 16 & 0x7F;
            if add.words[0] != sop2(0, low, low, LIT) {
                return None;
            }
            let here = i.offset + 4;
            let to = here + usize::try_from(add.words[1]).ok().filter(|&by| here + by <= code.len())?;
            put_word(&mut out, add.offset + 4, (moved(to) - moved(i.offset) - 4) as u32)?;
        } else if ["s_call_b64", "s_subvector_loop_begin", "s_subvector_loop_end"].contains(&name) {
            return None;
        }
    }
    // (From the last to the first: a place before is where it was.)
    for e in edits.iter().rev() {
        out.splice(e.at..e.at + 4 * e.has.len(), e.put.iter().flat_map(|w| w.to_le_bytes()));
    }
    Some((out, moved))
}

fn hash_of(repair: &Repair) -> u64 {
    u64::from_be_bytes(*repair.container.first_chunk().expect("thirty-two are more"))
}

fn parse_water_texel_enabled(water_texel: Option<&str>, pack_corrections: Option<&str>) -> bool {
    if water_texel.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")) {
        return false;
    }
    let Some(spec) = pack_corrections else {
        return true;
    };
    let trimmed = spec.trim();
    if matches!(trimmed.to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no") {
        return false;
    }
    for token in trimmed.split(|c: char| c == ',' || c.is_ascii_whitespace()).filter(|t| !t.is_empty()) {
        if token.eq_ignore_ascii_case("-water-texel") {
            return false;
        }
    }
    true
}

/// Whether the TR-340 `water-texel` console-bytecode repairs are active.
pub(super) fn water_texel_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        parse_water_texel_enabled(
            std::env::var("LARP_WATER_TEXEL").ok().as_deref(),
            std::env::var("LARP_PACK_CORRECTIONS").ok().as_deref(),
        )
    })
}

/// Whether `hash` is one of the TR-340 `water-texel` programs and the repair is enabled.
pub(super) fn active_for(hash: u64) -> bool {
    water_texel_enabled() && REPAIRS.iter().any(|r| hash_of(r) == hash)
}

/// Patches `code` in-place when `container` matches one of [`REPAIRS`] and `water-texel` is enabled.
pub(super) fn apply(container: &[u8], code: &mut Vec<u8>) -> bool {
    if !water_texel_enabled() {
        return false;
    }
    let digest = blake3::hash(container);
    let Some(repair) = REPAIRS.iter().find(|r| r.container == *digest.as_bytes()) else {
        return false;
    };
    match edited(code, &(repair.edits)()) {
        Some((patched, _)) => {
            *code = patched;
            true
        }
        None => {
            eprintln!("{:016x}: {} does not fit, the program stays as the game has it", hash_of(repair), repair.row);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What one lane of a console's card has after `code`: only what the repair of the water's maps is made of. The picture in s16 to s23 has `texels` a side.
    struct Lane {
        s: [u32; 108],
        v: [u32; 32],
        scc: bool,
        texels: [u32; 2],
    }

    impl Lane {
        fn of(&self, operand: u32) -> u32 {
            match operand {
                0..=107 => self.s[operand as usize],
                128..=192 => operand - 128,
                EXEC => 1,
                256.. => self.v[operand as usize - 256],
                _ => panic!("the operand {operand}"),
            }
        }

        fn run(&mut self, code: &[u32]) {
            let float = f32::from_bits;
            let mut code = code.iter().copied();
            while let Some(w) = code.next() {
                let (a, b) = (w & 0x1FF, v(w >> 9 & 0xFF));
                let (to, low, high) = ((w >> 17 & 0xFF) as usize, w & 0xFF, w >> 8 & 0xFF);
                if w == WAIT_IMAGES {
                } else if w >> 16 == 0xBF06 {
                    self.scc = self.of(low) == self.of(high);
                } else if w >> 26 == 0x3C {
                    // A picture's size, of its first level.
                    let place = code.next().unwrap();
                    assert_eq!((w, place & 0x1F_00FF, self.v[0]), (0xF038_0308, 0x0004_0000, 0));
                    let to = (place >> 8 & 0xFF) as usize;
                    self.v[to..to + 2].copy_from_slice(&self.texels);
                } else if w & 0xFFFF_00FF == vop3(CMP_NE_U32, VCC) {
                    let pair = code.next().unwrap();
                    self.s[VCC as usize] = u32::from(self.of(pair & 0x1FF) != self.of(pair >> 9 & 0x1FF));
                } else if w >> 30 == 2 {
                    let to = (w >> 16 & 0x7F) as usize;
                    assert_eq!(w >> 23 & 0x7F, S_CSELECT_B32);
                    self.s[to] = self.of(if self.scc { low } else { high });
                } else if w >> 25 == 0x3F {
                    // `vop1`, `vopc` and, below, `vop2`.
                    let x = self.of(a);
                    match w >> 9 & 0xFF {
                        super::MOV => self.v[to] = x,
                        READFIRSTLANE => self.s[to] = x,
                        CVT_F32_U32 => self.v[to] = (x as f32).to_bits(),
                        RCP => self.v[to] = (1.0 / float(x)).to_bits(),
                        op => panic!("{op:#x}"),
                    }
                } else if w >> 25 == 0x3E {
                    assert_eq!(w >> 17 & 0xFF, CMP_NE_U32);
                    self.s[VCC as usize] = u32::from(self.of(a) != self.of(b));
                } else {
                    self.v[to] = match w >> 25 {
                        CNDMASK => self.of(if self.s[VCC as usize] != 0 { b } else { a }),
                        MUL => (float(self.of(a)) * float(self.of(b))).to_bits(),
                        op => panic!("{op:#x}"),
                    };
                }
            }
        }
    }

    /// The side of the near water in metres, and the texels of its maps.
    const WATER: (f32, u32) = (64.0, 512);

    /// The console's own words of the repair, in front of what the program works out with them, at every level of `water_simulation`.
    #[test]
    fn the_waters_side_is_a_texels_in_the_consoles_registers() {
        let level = |n: u32| (64 << (n + 1), 64.0 / (64 << (n + 1)) as f32);
        let water: Vec<Vec<_>> =
            REPAIRS.iter().filter(|r| r.row == "water-texel").map(|r| (r.edits)().into_iter().map(|e| e.put).collect()).collect();
        let [speed @ .., height] = &water[..] else { panic!("three programs") };
        assert_eq!(speed.len(), 2);
        for three in speed {
            assert_eq!(three.len(), 3);
            // The cells come from the words in front of the side, into registers of their own.
            let (own, title) = three[0].split_at(2);
            assert_eq!((own[0] >> 6 & 0x7F, own[1]), (6, 0xFA00_0010));
            assert_eq!((own[0] & 0x3F, title[1]), (title[0] & 0x3F, 0xFA00_0018));
            let over = |cells: u32, side: f32, told: [u32; 2]| {
                let mut lane = Lane { s: [0; 108], v: [0; 32], scc: false, texels: [0; 2] };
                (lane.s[2], lane.s[3], lane.s[6], lane.s[7], lane.s[10], lane.s[11]) =
                    (side.to_bits(), side.to_bits(), cells, cells, told[0], told[1]);
                let before = lane.s;
                lane.run(&three[1]);
                lane.run(&three[2]);
                // What is read behind it is there: what the title was told, and the side of a cell.
                assert_eq!([2, 3, 10, 11].map(|n| lane.s[n]), [2, 3, 10, 11].map(|n| before[n]));
                [lane.v[10], lane.v[9]].map(f32::from_bits)
            };
            for n in 0..4 {
                let (cells, side) = level(n);
                let told = if cells == WATER.1 { [0, 0] } else { [cells.max(WATER.1) / cells.min(WATER.1), WATER.1] };
                assert_eq!(over(cells, side, told), [WATER.1 as f32 / WATER.0; 2], "level {n}");
            }
            for (cells, side) in [(256, 1.0f32), (512, 0.3), (100, 0.07)] {
                assert_eq!(over(cells, side, [0, 0]), [1.0 / side; 2]);
            }
        }

        let [put] = &height[..] else { panic!("one place in one program") };
        let square = |cells: u32, side: f32, texels: u32| {
            let mut lane = Lane { s: [0; 108], v: [0; 32], scc: false, texels: [texels; 2] };
            (lane.s[32], lane.s[33], lane.s[34], lane.s[35]) = (cells, cells, side.to_bits(), side.to_bits());
            lane.v[9] = 0xC61C_4000; // (The title's number for no height, which it set before.)
            lane.run(put);
            assert_eq!(
                (lane.v[9], lane.v[0], lane.s[32], lane.s[34]),
                (0xC61C_4000, (1.0 / f32::from_bits(lane.s[34])).to_bits(), lane.s[33], lane.s[35])
            );
            (lane.s[32], f32::from_bits(lane.s[34]))
        };
        for n in 0..4 {
            let (cells, side) = level(n);
            assert_eq!(square(cells, side, WATER.1), (WATER.1, WATER.0 / WATER.1 as f32), "level {n}");
            // Without a map all is the title's.
            assert_eq!(square(cells, side, 0), (cells, side));
        }
        for (cells, side) in [(256, 1.0f32), (512, 0.3), (100, 0.07)] {
            assert_eq!(square(cells, side, cells), (cells, side));
        }
    }

    #[test]
    fn edited_relocates_branches_and_rejects_mismatched_words() {
        const S_NOP: u32 = 0xBF80_0000;
        const S_ENDPGM: u32 = 0xBF81_0000;
        // s_branch +1 (skips word 1 -> lands on word 2 = s_endpgm)
        let orig = [0xBF82_0001u32, S_NOP, S_ENDPGM];
        let bytes: Vec<u8> = orig.iter().flat_map(|w| w.to_le_bytes()).collect();
        // Expand word 1 from 1 dword to 3 dwords -> branch delta must grow from +1 to +3.
        let edits = [Edit { at: 4, has: &[S_NOP], put: vec![S_NOP, S_NOP, S_NOP] }];
        let (patched, moved) = edited(&bytes, &edits).unwrap();
        assert_eq!(moved(8), 16);
        assert_eq!(word(&patched, 0), Some(0xBF82_0003));
        assert_eq!(word(&patched, 16), Some(S_ENDPGM));

        // Mismatched expected bytes leave None.
        let wrong = [Edit { at: 4, has: &[0xDEAD_BEEF], put: vec![S_NOP] }];
        assert!(edited(&bytes, &wrong).is_none());
    }

    #[test]
    fn water_texel_switches_and_hashes_are_exact() {
        assert!(parse_water_texel_enabled(None, None));
        assert!(parse_water_texel_enabled(Some("1"), None));
        assert!(!parse_water_texel_enabled(Some("0"), None));
        assert!(!parse_water_texel_enabled(Some("off"), None));
        assert!(!parse_water_texel_enabled(None, Some("0")));
        assert!(!parse_water_texel_enabled(None, Some("-water-texel")));
        assert!(!parse_water_texel_enabled(None, Some("-skin-tiles,-water-texel")));
        assert!(parse_water_texel_enabled(None, Some("-skin-tiles")));

        let hashes: Vec<u64> = REPAIRS.iter().map(hash_of).collect();
        assert_eq!(hashes, [0xd98e_c8f2_1a94_3f44, 0xee15_3b91_8d4e_f2c9, 0x92b4_790e_b4c2_9f6d]);
        for h in hashes {
            assert!(active_for(h));
            assert!(!active_for(h ^ 1));
        }
    }
}
