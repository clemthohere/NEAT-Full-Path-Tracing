// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! "capture" in a scene ([`crate::scene`]), never for a player: their own head as it is drawn, from many sides, with the light on it by one rule after the other and by the
//! reference, and the light that comes to it. Whoever reads it works out the exact light on that shape elsewhere, and says how far off our rules are on a real head.
//!
//! What the card does is in `shaders/paths/capture.hlsl`; this says when ([`Course`]), and writes the files. One capture takes some 40 seconds:
//!  - its programs and its memory are made (240 MB, half of it on the card; none of it is there without a capture);
//!  - a coarse look at the picture says where the head is ([`head_in`]);
//!  - the scene's camera goes round it, 23 views of two frames each, and back;
//!  - the light is added up: 24 frames for each rule, of which the first eight only let go of the light of the rule before, and all of that twelve times over;
//!  - a thread of its own packs and writes the files.
//!
//! Whatever goes wrong is one line in the log, and the scene goes on.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;

use super::{GONE, ORDER_FROM, ORDERED, WORDS, own_buffer, passes, reference_words};
use crate::render::sheet;

// How the card's buffer is laid out (the same numbers are in `shaders/paths/capture.hlsl`).
const BOX_W: usize = 448;
const BOX_H: usize = 512;
const BOX: usize = BOX_W * BOX_H;
const RING: usize = 24;
const AGAIN: usize = 24;
const LOOK: usize = 25;
const LOOK_W: usize = 860;
const LOOK_H: usize = 360;
const LOOK_STEP: usize = 4;
const RULES: usize = 4;
const PLACES: usize = 6;
const AROUND_W: usize = 256;
const AROUND_H: usize = 128;
const AT_MIDDLE: usize = 0;
const AT_NOW: usize = 16;
const AT_RING: usize = 32;
const AT_PLACES: usize = 416;
const AT_COUNTS: usize = 512;
const AT_HEADS: usize = 1024;
const HEAD: usize = 128;
const AT_VIEWS: usize = 8192;
const AT_SUMS: usize = AT_VIEWS + (RING + 1) * BOX * 16;
const AT_BESIDE: usize = AT_SUMS + (RULES + 1) * BOX * 16;
const AT_SKY: usize = AT_BESIDE + BOX * 4;
const AT_AROUND: usize = AT_SKY + BOX * 4;
const AT_END: usize = AT_AROUND + 2 * PLACES * AROUND_W * AROUND_H * 16;
/// What the coarse look is brought back as.
const LOOKED: usize = AT_VIEWS + LOOK_W * LOOK_H * 16;

/// Groups of "captureSeen" for the look, of all that go over the box, and of "captureAround".
pub(super) const OF_LOOK: [u32; 3] = [(LOOK_W as u32).div_ceil(8), (LOOK_H as u32).div_ceil(8), 1];
pub(super) const OF_BOX: [u32; 3] = [BOX_W as u32 / 8, BOX_H as u32 / 8, 1];
pub(super) const OF_AROUND: [u32; 3] = [AROUND_W as u32 / 8, AROUND_H as u32 / 8, PLACES as u32];

/// So many frames a rule has at a time; the first of them still have ways of light of the one before (they are kept for two frames: `PATH_TURNS`).
const TURN: u32 = 24;
const SETTLES: u32 = 8;
/// All rules have their turn so often, but the reference and the light around so many frames at the least.
const ROUNDS: u32 = 12;
const FRAMES: u32 = 320;
/// How far from the head the ring's cameras stand, and how much of the world the box is high there: 0.9 mm a pixel.
const AWAY: f32 = 1.0;
const HIGH: f32 = 0.46;
/// Of a pixel whose surface was another one in more than so much of the frames nothing is said.
const SEEN_ENOUGH: f32 = 0.25;

/// The rule (`path_order`) that the reference and the light around are worked out by whatever the frame's own is: they are one and the same for all of a capture. This one is no switch of ours,
/// and in programs that have the rules of older versions behind switches, to compare, it is the newest.
const TRULY: u32 = 16384;

/// The words for those two.
pub(super) fn long_ways(words: [u32; WORDS]) -> [u32; WORDS] {
    let mut words = reference_words(words);
    words[1] = 1 | TRULY << ORDER_FROM;
    words
}

/// Where the scene's camera is to stand, as its `camera` has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stand {
    pub(crate) at: [f32; 3],
    pub(crate) pitch: f32,
    pub(crate) heading: f32,
    pub(crate) fov: f32,
}

/// What the scene is told each tick.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Turn {
    /// It goes on, with the camera there; none: where the scene had it.
    Stand(Option<Stand>),
    /// It is over: what was written, or why nothing was.
    Over(Result<String, String>),
}

/// What a frame's light does for it ([`passes::Run::light`]).
#[derive(Debug, Default, PartialEq)]
pub(super) struct Does {
    /// Where to.
    pub(super) to: u64,
    /// Words of ours it needs there first: the place, and four of them.
    pub(super) rows: Vec<[u32; 5]>,
    /// What "captureSeen" looks at (its "WHAT").
    pub(super) seen: Option<u32>,
    /// The light is added up; inside it: for which rule, if the frame has settled on one.
    pub(super) light: Option<Option<u32>>,
}

type Three = [f32; 3];

fn minus(a: Three, b: Three) -> Three {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Where the head is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Known {
    middle: Three,
    top: f32,
    throat: Three,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// The programs and the memory are being made.
    Making,
    /// The coarse look, of so many frames.
    Look(u32),
    /// It was brought back in that frame.
    Looked(u64),
    /// The camera goes round: so many of the scene's ticks.
    Ring(u32),
    /// It is back, and the light settles again: so many frames.
    Back(u32),
    /// The light is added up.
    Count(u32),
    Again,
    /// All of it was brought back in that frame.
    Read(u64),
    /// The thread is at work.
    Writing,
}

/// The light is added up for so long at the most.
const LONG_MS: u128 = 120_000;

impl Stage {
    /// In so many milliseconds it is over, or something is wrong. (A driver that has never seen the programs works two minutes on the longest; the light of four rules takes 77 s at 15 frames a second, and ends by itself after [`LONG_MS`].)
    fn most(self) -> u128 {
        match self {
            Stage::Making => 240_000,
            Stage::Count(_) => 150_000,
            Stage::Writing => 90_000,
            _ => 20_000,
        }
    }
}

/// How a capture goes on, frame by frame: without a card, so that it can be tested.
struct Course {
    rules: Vec<u32>,
    player: Three,
    stage: Stage,
    since_ms: u128,
    known: Option<Known>,
    stands: Vec<Stand>,
    rows: Vec<[u32; 5]>,
    /// The size of the picture it began with.
    picture: Option<[u32; 2]>,
    /// By which rule the last frames' light was made, and how many of them there were.
    rule: (u32, u32),
    /// So many bytes are to be brought back behind this frame's light.
    fetch: usize,
}

impl Course {
    fn new(rules: Vec<u32>, player: Three, now_ms: u128) -> Course {
        let rules = rules.into_iter().take(RULES).collect();
        Course { rules, player, stage: Stage::Making, since_ms: now_ms, known: None, stands: Vec::new(), rows: Vec::new(), picture: None, rule: (0, 0), fetch: 0 }
    }

    fn goes(&mut self, stage: Stage, now_ms: u128) {
        (self.stage, self.since_ms) = (stage, now_ms);
    }

    fn late(&self, now_ms: u128) -> Option<String> {
        let ms = now_ms.saturating_sub(self.since_ms);
        (ms >= self.stage.most()).then(|| format!("nothing came of it for {} s ({:?})", ms / 1000, self.stage))
    }

    /// For how many frames the light is added up.
    fn counts(&self) -> u32 {
        let all = self.rules.len() as u32 * TURN;
        all * ROUNDS.max(FRAMES.div_ceil(all))
    }

    /// The rule that the next frames' light is to be made by; none: the scene's own.
    fn wanted(&self) -> Option<u32> {
        let Stage::Count(frames) = self.stage else { return None };
        Some(self.rules[(frames / TURN) as usize % self.rules.len()])
    }

    /// The light of a frame is made: what it does for this. `order`: by which rule; `frame`: its number; `ms`: how long the capture has been going on.
    fn light(&mut self, order: u32, picture: [u32; 2], frame: u64, now_ms: u128, ms: u32) -> Result<Does, String> {
        if *self.picture.get_or_insert(picture) != picture {
            return Err("the picture's size changed".into());
        }
        let mut does = Does::default();
        match self.stage {
            Stage::Look(frames) => {
                does.seen = Some(0);
                // (What "captureColour" says of a frame was asked for before the first one of these began.)
                if frames < 3 {
                    self.stage = Stage::Look(frames + 1);
                } else {
                    self.fetch = LOOKED;
                    self.goes(Stage::Looked(frame), now_ms);
                }
            }
            Stage::Ring(_) => does.seen = Some(1),
            Stage::Back(frames) => {
                // (The last views are still on their way. The first one is not taken again: the camera is back there.)
                does.seen = (frames < 12).then_some(2);
                self.stage = Stage::Back(frames + 1);
                if frames >= 70 {
                    self.goes(Stage::Count(0), now_ms);
                }
            }
            Stage::Count(frames) => {
                let same = if self.rule.0 == order { self.rule.1 + 1 } else { 0 };
                self.rule = (order, same);
                let which = self.rules.iter().position(|&rule| rule == order).filter(|_| same >= SETTLES);
                does.light = Some(which.map(|which| which as u32));
                self.stage = Stage::Count(frames + 1);
                // (By the clock as well: a slow card goes on with what there is by then, long before [`Stage::most`] would throw all of it away.)
                if frames + 1 >= self.counts() || now_ms.saturating_sub(self.since_ms) >= LONG_MS {
                    self.goes(Stage::Again, now_ms);
                }
            }
            Stage::Again => {
                does.seen = Some(3);
                self.fetch = AT_END;
                self.goes(Stage::Read(frame), now_ms);
            }
            Stage::Making | Stage::Looked(_) | Stage::Read(_) | Stage::Writing => return Ok(does),
        }
        does.rows = std::mem::take(&mut self.rows);
        does.rows.push([AT_NOW as u32, ms, 0, 0, 0]);
        Ok(does)
    }

    /// The coarse look is there.
    fn looked(&mut self, bytes: &[u8], now_ms: u128) -> Result<(), String> {
        let (known, first) = head_in(bytes, self.player)?;
        let view = View::of(bytes, LOOK).ok_or("no picture was looked at")?;
        self.stands = stands(&known, first, view.full[1]);
        let word = |v: Three, w: u32| [v[0].to_bits(), v[1].to_bits(), v[2].to_bits(), w];
        let row = |at: usize, [a, b, c, d]: [u32; 4]| [at as u32, a, b, c, d];
        self.rows.push(row(AT_MIDDLE, word(known.middle, 1)));
        let places = std::iter::once(first).chain(self.stands.iter().map(|s| s.at));
        self.rows.extend(places.enumerate().map(|(i, at)| row(AT_RING + 16 * i, word(at, 1))));
        self.rows.extend(places_of(&known, first).into_iter().enumerate().map(|(i, at)| row(AT_PLACES + 16 * i, word(at, 1))));
        self.known = Some(known);
        self.goes(Stage::Ring(0), now_ms);
        Ok(())
    }

    /// One tick of the scene: where its camera stands. Each view stands for two of them: right behind a cut the title still leaves out what the camera before did not see.
    fn stand(&mut self, now_ms: u128) -> Option<Stand> {
        let Stage::Ring(ticks) = self.stage else { return None };
        let view = ticks as usize / 2;
        if view > self.stands.len() {
            self.goes(Stage::Back(0), now_ms);
            return None;
        }
        self.stage = Stage::Ring(ticks + 1);
        // (The first is where the camera stands.)
        view.checked_sub(1).map(|i| self.stands[i])
    }
}

/// Where the light from around is asked for: the middle of the head, the throat, and 35 cm from the middle to both sides, before and behind, as the first camera sees it.
fn places_of(known: &Known, first: Three) -> [Three; PLACES] {
    let [x, y, z] = known.middle;
    let (fx, fy) = (first[0] - x, first[1] - y);
    let long = fx.hypot(fy).max(1e-3);
    let (fx, fy) = (0.35 * fx / long, 0.35 * fy / long);
    [known.middle, known.throat, [x - fy, y + fx, z], [x + fy, y - fx, z], [x + fx, y + fy, z], [x - fx, y - fy, z]]
}

/// The ring: all but its first view, which is the picture's own (`first` is where that camera stands). `high`: how many pixels the picture is.
fn stands(known: &Known, first: Three, high: u32) -> Vec<Stand> {
    const ROWS: [(f32, f32, u32); 4] = [(5.0, 15.0, 12), (45.0, 0.0, 6), (-35.0, 45.0, 4), (80.0, 0.0, 1)]; // how far up, from where on, how many
    let to = minus(first, known.middle);
    let begin = to[1].atan2(to[0]);
    let fov = (2.0 * (0.5 * HIGH / BOX_H as f32 * high as f32 / AWAY).atan()).to_degrees().clamp(10.0, 90.0);
    let one = |up: f32, turn: f32| {
        let (up, turn) = (up.to_radians(), begin + turn.to_radians());
        let out = [up.cos() * turn.cos(), up.cos() * turn.sin(), up.sin()];
        // (0 is north, 90 west: a camera looks along (-sin, cos).)
        let heading = out[0].atan2(-out[1]).to_degrees().rem_euclid(360.0);
        Stand { at: std::array::from_fn(|i| known.middle[i] + AWAY * out[i]), pitch: -up.to_degrees(), heading, fov }
    };
    ROWS.iter().flat_map(|&(up, from, many)| (0..many).map(move |i| one(up, from + 360.0 / many as f32 * i as f32))).collect()
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn real(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(word(bytes, at))
}
fn three(bytes: &[u8], at: usize) -> Three {
    std::array::from_fn(|i| real(bytes, at + 4 * i))
}

/// What the card says of a view, 128 bytes ("captureSeen").
#[derive(Clone, Debug, PartialEq)]
struct View {
    full: [u32; 2],
    from: [u32; 2],
    size: [u32; 2],
    tick: u32,
    ms: u32,
    axes: [Three; 3],
    position: Three,
    exposure: f32,
    level: f32,
    sun_on: bool,
    sun: Three,
    sun_way: Three,
}

impl View {
    /// None: that view was never drawn.
    fn of(bytes: &[u8], which: usize) -> Option<View> {
        let at = AT_HEADS + which * HEAD;
        let two = |at: usize| [word(bytes, at), word(bytes, at + 4)];
        let view = View {
            full: two(at),
            from: two(at + 8),
            size: two(at + 16),
            tick: word(bytes, at + 24),
            ms: word(bytes, at + 28),
            axes: [three(bytes, at + 32), three(bytes, at + 48), three(bytes, at + 64)],
            exposure: real(bytes, at + 44),
            level: real(bytes, at + 60),
            sun_on: word(bytes, at + 76) != 0,
            position: three(bytes, at + 80),
            sun: [real(bytes, at + 92), real(bytes, at + 108), real(bytes, at + 112)],
            sun_way: three(bytes, at + 96),
        };
        let most = if which == LOOK { [LOOK_W, LOOK_H] } else { [BOX_W, BOX_H] };
        (word(bytes, at + 124) == 1 && (0..2).all(|i| (1..=most[i]).contains(&(view.size[i] as usize)))).then_some(view)
    }

    /// Where a pixel of the whole picture looks, not of length one ("viewRay").
    fn way(&self, x: f32, y: f32) -> Three {
        let (u, v) = ((x + 0.5) / self.full[0] as f32 * 2.0 - 1.0, 1.0 - (y + 0.5) / self.full[1] as f32 * 2.0);
        std::array::from_fn(|i| self.axes[0][i] * u + self.axes[1][i] * v + self.axes[2][i])
    }

    fn json(&self, file: &str) -> String {
        let [x, y, z] = self.axes.map(list);
        format!(
            r#"{{"file": "{file}", "full": [{}, {}], "box": [{}, {}, {}, {}], "axis_x": {x}, "axis_y": {y}, "axis_z": {z}, "position": {}, "jitter": [0, 0], "tick": {}, "ms": {}}}"#,
            self.full[0], self.full[1], self.from[0], self.from[1], self.size[0], self.size[1], list(self.position), self.tick, self.ms
        )
    }
}

/// Where the player's head is in the coarse look, and where its camera stood: people's pixels near them, the highest of those, and what lies a head's height below that.
fn head_in(bytes: &[u8], player: Three) -> Result<(Known, Three), String> {
    let view = View::of(bytes, LOOK).ok_or("no picture was looked at")?;
    let mut all: Vec<Three> = Vec::new();
    for y in 0..view.size[1] as usize {
        for x in 0..view.size[0] as usize {
            let at = AT_VIEWS + (y * LOOK_W + x) * 16;
            let z = real(bytes, at);
            if word(bytes, at + 8) & 1 == 0 || !(z > 0.0) {
                continue;
            }
            let way = view.way((x * LOOK_STEP) as f32, (y * LOOK_STEP) as f32);
            let p: Three = std::array::from_fn(|i| view.position[i] + way[i] * z);
            let off = minus(p, player);
            if off[0].hypot(off[1]) < 0.6 && (-0.6..1.3).contains(&off[2]) {
                all.push(p);
            }
        }
    }
    if all.len() < 60 {
        return Err(format!("the player is not in the picture ({} pixels of them)", all.len() * LOOK_STEP * LOOK_STEP));
    }
    all.sort_by(|a, b| a[2].total_cmp(&b[2]));
    let top = all[all.len() - 1 - all.len() * 3 / 1000][2];
    let of: Vec<&Three> = all.iter().filter(|p| (top - 0.24..=top).contains(&p[2])).collect();
    let mean = |i: usize| of.iter().map(|p| p[i]).sum::<f32>() / of.len() as f32;
    let (x, y) = (mean(0), mean(1));
    // (They are of its near side: the middle lies behind.)
    let (dx, dy) = (x - view.position[0], y - view.position[1]);
    let long = dx.hypot(dy).max(1e-3);
    let (x, y) = (x + 0.07 * dx / long, y + 0.07 * dy / long);
    Ok((Known { middle: [x, y, top - 0.13], top, throat: [x, y, top - 0.29] }, view.position))
}

/// To so many bits behind the first one, for what is packed.
fn shorter(v: f32, bits: u32) -> f32 {
    let off = 23 - bits;
    if v == 0.0 || !v.is_finite() { v } else { f32::from_bits((v.to_bits() + (1 << (off - 1))) >> off << off) }
}

fn pack(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut packed = vec![0; zlib_rs::compress_bound(raw.len())];
    let (packed, how) = zlib_rs::compress_slice(&mut packed, raw, zlib_rs::DeflateConfig::new(6));
    if how != zlib_rs::ReturnCode::Ok || packed.len() < 6 {
        return Err(format!("it could not be packed ({how:?})"));
    }
    // (As gzip: the same but for what stands before and behind.)
    let mut file = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    file.extend(&packed[2..packed.len() - 4]);
    file.extend(zlib_rs::crc32::crc32(0, raw).to_le_bytes());
    file.extend((raw.len() as u32).to_le_bytes());
    Ok(file)
}

fn number(v: f32) -> String {
    if v.is_finite() { format!("{v}") } else { "0".into() }
}
fn list<const N: usize>(v: [f32; N]) -> String {
    format!("[{}]", v.map(number).join(", "))
}

/// Writes all files of what the card made. Gives how many bytes they are, and what is worth a line in the log.
fn write(bytes: &[u8], rules: &[u32], known: &Known, folder: &Path) -> Result<String, String> {
    let said = |e: std::io::Error| format!("{}: {e}", folder.display());
    let first = View::of(bytes, 0).ok_or("the first view was never drawn")?;
    std::fs::create_dir_all(folder).map_err(said)?;
    let mut all = 0;
    let mut file = |name: &str, raw: &[u8]| -> Result<(), String> {
        let packed = pack(raw)?;
        all += packed.len();
        std::fs::File::create(folder.join(name)).and_then(|mut f| f.write_all(&packed)).map_err(|e| format!("{name}: {e}"))
    };
    let picture = |which: usize, view: &View| {
        let mut raw = Vec::with_capacity((view.size[0] * view.size[1]) as usize * 16);
        for y in 0..view.size[1] as usize {
            for x in 0..view.size[0] as usize {
                let at = AT_VIEWS + (which * BOX + y * BOX_W + x) * 16;
                let faces = word(bytes, at + 4);
                let less = |v: u32| (v + 8).min(0xffff) & !15;
                raw.extend(shorter(real(bytes, at), 15).to_le_bytes());
                raw.extend((less(faces & 0xffff) | less(faces >> 16) << 16).to_le_bytes());
                raw.extend(&bytes[at + 8..at + 16]);
            }
        }
        raw
    };
    let mut views = Vec::new();
    for which in 0..RING {
        if let Some(view) = View::of(bytes, which) {
            let name = format!("view-{which:02}.bin.gz");
            file(&name, &picture(which, &view))?;
            views.push(view.json(&name));
        }
    }
    let again = match View::of(bytes, AGAIN) {
        Some(view) => {
            file("again.bin.gz", &picture(AGAIN, &view))?;
            view.json("again.bin.gz")
        }
        None => "null".into(),
    };
    let frames = |which: usize| word(bytes, AT_COUNTS + 4 * which);
    let (mut lights, mut lit) = (Vec::new(), Vec::new());
    let named = rules.iter().enumerate().map(|(i, rule)| (i, format!("{rule}"), format!("path_order {rule}")));
    for (which, name, rule) in named.chain([(RULES, "reference".into(), "reference".into())]) {
        let (mut raw, mut counted, mut pixels) = (Vec::new(), 0.0f64, 0u32);
        for y in 0..first.size[1] as usize {
            for x in 0..first.size[0] as usize {
                let at = AT_SUMS + (which * BOX + y * BOX_W + x) * 16;
                let many = real(bytes, at + 12);
                let enough = many >= 1.0 && many >= SEEN_ENOUGH * frames(which) as f32;
                let light = if enough { three(bytes, at).map(|v| shorter(v / many, 12)) } else { [-1.0; 3] };
                light.iter().for_each(|v| raw.extend(v.to_le_bytes()));
                if enough {
                    counted += f64::from(many);
                    pixels += 1;
                }
            }
        }
        let name = format!("light-{name}.bin.gz");
        file(&name, &raw)?;
        let counted = counted / f64::from(pixels.max(1));
        lights.push(format!(r#"{{"file": "{name}", "view": 0, "rule": "{rule}", "frames": {}, "counted": {counted:.1}, "pixels": {pixels}}}"#, frames(which)));
        lit.push(format!("{} frames on {pixels} pixels by {rule}", frames(which)));
    }
    let many = frames(RULES + 1);
    let mut around = [Vec::new(), Vec::new()];
    for (which, ours) in (0..2 * PLACES).map(|i| (i, i < PLACES)) {
        let mut raw = Vec::with_capacity(AROUND_W * AROUND_H * 16);
        for i in 0..AROUND_W * AROUND_H {
            let at = AT_AROUND + (which * AROUND_W * AROUND_H + i) * 16;
            three(bytes, at).iter().for_each(|v| raw.extend(shorter(v / many.max(1) as f32, 12).to_le_bytes()));
            let near = real(bytes, at + 12);
            raw.extend(if near > 0.0 { shorter(many as f32 / near, 12) } else { 0.0 }.to_le_bytes());
        }
        let place = which % PLACES;
        let name = format!("around-{}{place}.bin.gz", if ours { "" } else { "truth-" });
        file(&name, &raw)?;
        around[usize::from(!ours)].push(format!(r#"{{"file": "{name}", "at": {}, "size": [{AROUND_W}, {AROUND_H}], "frames": {many}}}"#, list(three(bytes, AT_PLACES + 16 * place))));
    }
    let json = format!(
        "{{\n\"version\": 2,\n\"views\": [\n{}\n],\n\"again\": {again},\n\"exposure\": {}, \"level\": {},\n\"sun\": {{\"way\": {}, \"light\": {}, \"on\": {}}},\n\"head\": {{\"middle\": {}, \"top\": {}, \"throat\": {}}},\n\"lights\": [\n{}\n],\n\"around\": [\n{}\n],\n\"around_truth\": [\n{}\n],\n\"people_left_out\": true\n}}\n",
        views.join(",\n"),
        number(first.exposure),
        number(first.level),
        list(first.sun_way),
        list(first.sun),
        first.sun_on,
        list(known.middle),
        number(known.top),
        list(known.throat),
        lights.join(",\n"),
        around[0].join(",\n"),
        around[1].join(",\n"),
    );
    // (The last one: who finds it finds all.)
    std::fs::write(folder.join("capture.json"), json).map_err(said)?;
    Ok(format!("{} of {RING} views, {}, the light around of {many} frames, {:.1} MB", views.len(), lit.join(", "), all as f64 / 1e6))
}

/// The card's memory for it, and what can be read.
struct Memory {
    own: ID3D12Resource,
    va: u64,
    back: ID3D12Resource,
}

impl Memory {
    fn new(device: &ID3D12Device) -> Result<Memory, String> {
        let own = own_buffer(device, AT_END as u64)?;
        let back = sheet::buffer(device, AT_END as u64, D3D12_HEAP_TYPE_READBACK)?;
        // SAFETY: a live buffer. (A new one is all noughts.)
        let va = unsafe { own.GetGPUVirtualAddress() };
        Ok(Memory { own, va, back })
    }

    /// What was brought back, `many` bytes: `then` sees it.
    fn read<T>(&self, many: usize, then: impl FnOnce(&[u8]) -> Result<T, String>) -> Result<T, String> {
        let mut place = std::ptr::null_mut();
        // SAFETY: a buffer for reading that is at least so long, which the card is through with; it is unmapped only behind the last look at it.
        unsafe {
            self.back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: many }), Some(&mut place)).map_err(|e| format!("what the card made cannot be read: {e}"))?;
            let out = then(std::slice::from_raw_parts(place.cast::<u8>(), many));
            self.back.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
            out
        }
    }
}

struct Capture {
    course: Course,
    folder: PathBuf,
    began: Instant,
    /// What the scene had for `path_order`.
    order: u32,
    memory: Option<Arc<Memory>>,
    over: Option<Result<String, String>>,
}

static CAPTURE: Mutex<Option<Capture>> = Mutex::new(None);
/// There is one: nothing else here is asked for before.
static THERE: AtomicBool = AtomicBool::new(false);
/// The memory of one that is over, and since when: the card may still be at work with it.
static LEAVING: Mutex<Vec<(u64, Arc<Memory>)>> = Mutex::new(Vec::new());
/// The scene has one: its programs are made as soon as the others are there.
static EXPECTED: AtomicBool = AtomicBool::new(false);

fn lock() -> std::sync::MutexGuard<'static, Option<Capture>> {
    CAPTURE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Capture {
    fn ms(&self) -> u128 {
        self.began.elapsed().as_millis()
    }

    /// The card is asked for nothing more.
    fn ends(&mut self, how: Result<String, String>) {
        if self.over.is_none() {
            ORDERED.store(self.order, Relaxed);
            self.over = Some(how);
        }
        if let Some(memory) = self.memory.take() {
            LEAVING.lock().unwrap_or_else(PoisonError::into_inner).push((crate::render::frames::now(), memory));
        }
    }
}

/// The scene that was read has a `capture`.
pub(crate) fn expect() {
    EXPECTED.store(true, Relaxed);
}

/// A capture into that folder, of the light by each of these rules (`path_order`; none: the one that is set). `player`: the middle of their body.
pub(crate) fn begin(folder: &Path, rules: &[u32], player: [f32; 3]) {
    expect();
    let (order, now) = (ORDERED.load(Relaxed), Instant::now());
    let rules = if rules.is_empty() { vec![order] } else { rules.to_vec() };
    let mut capture = Capture { course: Course::new(rules, player, 0), folder: folder.to_path_buf(), began: now, order, memory: None, over: None };
    if !super::on() {
        capture.ends(Err("path tracing is off".into()));
    }
    *lock() = Some(capture);
    THERE.store(true, Relaxed);
}

/// The scene's tick while it waits for that.
pub(crate) fn turn() -> Turn {
    let mut held = lock();
    let Some(capture) = held.as_mut() else { return Turn::Over(Err("there is none".into())) };
    let ms = capture.ms();
    if let Some(why) = capture.course.late(ms).filter(|_| capture.over.is_none()) {
        capture.ends(Err(why));
    }
    if let Some(how) = capture.over.take() {
        *held = None;
        THERE.store(false, Relaxed);
        return Turn::Over(how);
    }
    Turn::Stand(capture.course.stand(ms))
}

/// Somebody plays, or the scene is over.
pub(crate) fn give_up() {
    if THERE.swap(false, Relaxed)
        && let Some(mut capture) = lock().take()
    {
        capture.ends(Err("it was given up".into()));
    }
}

/// An engine's frame ended.
pub(super) fn frame(device: &ID3D12Device, now: u64) {
    if !EXPECTED.load(Relaxed) {
        return;
    }
    LEAVING.lock().unwrap_or_else(PoisonError::into_inner).retain(|(since, _)| now < since + GONE);
    let own = super::there().map(|(world, own)| (own, world.size));
    if let Some((own, size)) = own {
        own.prepare_captures(device, size);
    }
    if !THERE.load(Relaxed) {
        return;
    }
    let mut held = lock();
    let Some(capture) = held.as_mut().filter(|capture| capture.over.is_none()) else { return };
    if let Err(why) = capture.frame(device, own.map(|own| own.0), now) {
        capture.ends(Err(why));
    }
}

impl Capture {
    fn frame(&mut self, device: &ID3D12Device, own: Option<&'static passes::Own>, now: u64) -> Result<(), String> {
        let ms = self.ms();
        match self.course.stage {
            Stage::Making => match own.and_then(passes::Own::captures) {
                Some(true) => {
                    self.memory = Some(Arc::new(Memory::new(device)?));
                    self.course.goes(Stage::Look(0), ms);
                }
                Some(false) => return Err("the card refused its programs".into()),
                None => {}
            },
            Stage::Looked(at) if now >= at + GONE => {
                let memory = self.memory.clone().ok_or("its memory is gone")?;
                memory.read(LOOKED, |bytes| self.course.looked(bytes, ms))?;
                if let Some(known) = &self.course.known {
                    tracing::info!(head = ?known, "path tracing: a capture goes round this head");
                }
            }
            Stage::Count(_) => ORDERED.store(self.course.wanted().unwrap_or(self.order), Relaxed),
            Stage::Again => ORDERED.store(self.order, Relaxed),
            Stage::Read(at) if now >= at + GONE => {
                let memory = self.memory.clone().ok_or("its memory is gone")?;
                let known = self.course.known.ok_or("no head is known")?;
                let (rules, folder) = (self.course.rules.clone(), self.folder.clone());
                let work = move || {
                    let how = memory.read(AT_END, |bytes| write(bytes, &rules, &known, &folder));
                    drop(memory);
                    // (Another one may have begun, if this one was given up.)
                    if let Some(capture) = lock().as_mut().filter(|capture| capture.folder == folder && capture.course.stage == Stage::Writing) {
                        capture.ends(how);
                    }
                };
                std::thread::Builder::new().name("a scene's capture".into()).spawn(work).map_err(|e| format!("no thread to write it: {e}"))?;
                self.course.goes(Stage::Writing, ms);
            }
            _ => {}
        }
        Ok(())
    }
}

/// Whether the colours of the coming frame's surfaces are wanted ("captureColour").
pub(crate) fn colours() -> bool {
    THERE.load(Relaxed) && lock().as_ref().is_some_and(|c| c.memory.is_some() && c.over.is_none())
}

/// The light of a frame is made, by these words: what it does for a capture.
pub(super) fn light(words: &[u32], picture: [u32; 2]) -> Option<Does> {
    if !THERE.load(Relaxed) {
        return None;
    }
    let mut held = lock();
    let capture = held.as_mut().filter(|capture| capture.over.is_none())?;
    let (to, ms) = (capture.memory.as_ref()?.va, capture.ms());
    match capture.course.light(words[1] >> ORDER_FROM, picture, crate::render::frames::now(), ms, ms as u32) {
        Ok(does) => (!does.rows.is_empty()).then_some(Does { to, ..does }),
        Err(why) => {
            capture.ends(Err(why));
            None
        }
    }
}

/// Behind that light: what the capture made is brought to where it can be read, if it is time.
pub(crate) fn fetch(list: &ID3D12GraphicsCommandList7) {
    if !THERE.load(Relaxed) {
        return;
    }
    let mut held = lock();
    let Some(capture) = held.as_mut() else { return };
    let many = std::mem::take(&mut capture.course.fetch);
    let Some(memory) = capture.memory.as_ref().filter(|_| many != 0) else { return };
    // SAFETY: two buffers that are at least so long; both outlive the frame ([`LEAVING`]).
    super::told::copied(list, || unsafe { list.CopyBufferRegion(&memory.back, 0, &memory.own, 0, many as u64) });
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYER: Three = [-600.0, -180.0, 3.0];
    const MIDDLE: Three = [-600.0, -180.0, 3.65];

    fn dot(a: Three, b: Three) -> f32 {
        a.iter().zip(b).map(|(a, b)| a * b).sum()
    }

    fn put(bytes: &mut [u8], at: usize, words: &[u32]) {
        words.iter().enumerate().for_each(|(i, w)| bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&w.to_le_bytes()));
    }

    /// A camera at `at` that looks at `to`, with a picture of 1280 x 720 that sees `half` (the tangent) up.
    fn head(bytes: &mut [u8], which: usize, at: Three, to: Three, half: f32, from: [u32; 2], size: [u32; 2]) {
        let unit = |v: Three| v.map(|c| c / dot(v, v).sqrt());
        let cross = |a: Three, b: Three| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let z = unit(minus(to, at));
        let x = unit(cross(z, [0.0, 0.0, 1.0]));
        let y = cross(x, z);
        let row = AT_HEADS + which * HEAD;
        let four = |v: Three, w: f32| [v[0].to_bits(), v[1].to_bits(), v[2].to_bits(), w.to_bits()];
        put(bytes, row, &[1280, 720, from[0], from[1], size[0], size[1], 77, 5]);
        put(bytes, row + 32, &four(x.map(|c| c * half * 16.0 / 9.0), 0.25));
        put(bytes, row + 48, &four(y.map(|c| c * half), 0.18));
        put(bytes, row + 64, &four(z, f32::from_bits(1)));
        put(bytes, row + 80, &four(at, 9.0));
        put(bytes, row + 96, &four([0.0, 0.6, 0.8], 8.0));
        put(bytes, row + 112, &[7.0f32.to_bits(), 0, 0, 1]);
    }

    /// A ball for a head on a post for a body, as the coarse look has them.
    fn looked_at(camera: Three) -> Vec<u8> {
        let mut bytes = vec![0; LOOKED];
        head(&mut bytes, LOOK, camera, MIDDLE, 0.5, [0, 0], [320, 180]);
        let view = View::of(&bytes, LOOK).unwrap();
        for y in 0..180 {
            for x in 0..320 {
                let way = view.way((x * 4) as f32, (y * 4) as f32);
                // (Nearest of the ball, 12 cm, and of a second one below it, 25 cm.)
                let hit = |middle: Three, r: f32| {
                    let to = minus(middle, camera);
                    let (a, b, c) = (dot(way, way), dot(way, to), dot(to, to) - r * r);
                    let d = b * b - a * c;
                    (d > 0.0).then(|| (b - d.sqrt()) / a)
                };
                let z = [hit(MIDDLE, 0.12), hit([MIDDLE[0], MIDDLE[1], MIDDLE[2] - 0.45], 0.25)].into_iter().flatten().fold(f32::MAX, f32::min);
                let words = if z < f32::MAX { [z.to_bits(), 0, 1 | 4, 0] } else { [30.0f32.to_bits(), 0, 0, 0] };
                put(&mut bytes, AT_VIEWS + (y * LOOK_W + x) * 16, &words);
            }
        }
        bytes
    }

    #[test]
    fn the_layout_is_that_of_its_programs() {
        let text = include_str!("../../../shaders/paths/capture.hlsl");
        let named = |name: &str| {
            let line = text.lines().find_map(|line| line.strip_prefix(&format!("#define {name} "))).unwrap_or_else(|| panic!("{name}"));
            line.split("//").next().unwrap().trim().trim_end_matches('u').parse::<usize>().unwrap_or_else(|_| panic!("{name}: {line}"))
        };
        for (name, ours) in [
            ("BOX_W", BOX_W), ("BOX_H", BOX_H), ("RING", RING), ("AGAIN", AGAIN), ("LOOK", LOOK), ("LOOK_W", LOOK_W), ("LOOK_H", LOOK_H), ("LOOK_STEP", LOOK_STEP),
            ("RULES", RULES), ("PLACES", PLACES), ("AROUND_W", AROUND_W), ("AROUND_H", AROUND_H), ("AT_MIDDLE", AT_MIDDLE), ("AT_NOW", AT_NOW), ("AT_RING", AT_RING),
            ("AT_PLACES", AT_PLACES), ("AT_COUNTS", AT_COUNTS), ("AT_HEADS", AT_HEADS), ("AT_VIEWS", AT_VIEWS),
        ] {
            assert_eq!(named(name), ours, "{name}");
        }
        for (name, says) in [
            ("BOX", "(BOX_W * BOX_H)"),
            ("AT_SUMS", "(AT_VIEWS + (RING + 1u) * BOX * 16u)"),
            ("AT_BESIDE", "(AT_SUMS + (RULES + 1u) * BOX * 16u)"),
            ("AT_SKY", "(AT_BESIDE + BOX * 4u)"),
            ("AT_AROUND", "(AT_SKY + BOX * 4u)"),
            ("AT_END", "(AT_AROUND + 2u * PLACES * AROUND_W * AROUND_H * 16u)"),
        ] {
            assert!(text.contains(&format!("#define {name} {says}")), "{name}");
        }
        assert!(AT_PLACES == AT_RING + RING * 16 && AT_PLACES + PLACES * 16 <= AT_COUNTS && AT_COUNTS + 4 * (RULES + 2) <= AT_HEADS && AT_HEADS + (LOOK + 1) * HEAD <= AT_VIEWS);
        assert!(LOOKED <= AT_SUMS && OF_AROUND.map(|n| n as usize) == [AROUND_W / 8, AROUND_H / 8, PLACES] && text.contains("[numthreads(8, 8, 1)]\nvoid captureAround"));
    }

    #[test]
    fn a_head_is_found_and_looked_at_from_all_sides() {
        let camera = [-599.3, -179.2, 3.7];
        let (known, first) = head_in(&looked_at(camera), PLAYER).unwrap();
        assert_eq!(first, camera);
        for i in 0..3 {
            assert!((known.middle[i] - MIDDLE[i]).abs() < 0.03, "{known:?}");
        }
        assert!((known.top - 3.77).abs() < 0.02 && known.throat[2] < known.middle[2] - 0.1);
        let ring = stands(&known, first, 720);
        assert_eq!(ring.len(), RING - 1);
        for (i, s) in ring.iter().enumerate() {
            let (up, turn) = (s.pitch.to_radians(), s.heading.to_radians());
            let along = [-turn.sin() * up.cos(), turn.cos() * up.cos(), up.sin()];
            let meets: Three = std::array::from_fn(|k| s.at[k] + AWAY * along[k]);
            assert!((0..3).all(|k| (meets[k] - known.middle[k]).abs() < 1e-3), "{s:?} looks past it at {meets:?}");
            // (The card knows a view by where its camera stands.)
            assert!(ring[..i].iter().map(|o| o.at).chain([first]).all(|o| dot(minus(o, s.at), minus(o, s.at)).sqrt() > 0.1), "{s:?}");
        }
        // 512 pixels are 46 cm there.
        assert!((2.0 * (ring[0].fov.to_radians() / 2.0).tan() * AWAY * 512.0 / 720.0 - HIGH).abs() < 1e-3);
        let far = [PLAYER[0] + 5.0, PLAYER[1], PLAYER[2]];
        assert!(head_in(&looked_at(camera), far).unwrap_err().contains("not in the picture"));
        assert!(head_in(&vec![0; LOOKED], PLAYER).is_err());
    }

    /// A whole capture by the numbers the scene and the card give, in the order they come in.
    #[test]
    fn a_capture_goes_all_its_way() {
        let picture = [1280, 720];
        let mut c = Course::new(vec![0, 8704, 16384], PLAYER, 0);
        assert_eq!((c.light(0, picture, 1, 0, 0), c.stand(0)), (Ok(Does::default()), None));
        c.goes(Stage::Look(0), 10);
        for frame in 0..4 {
            assert_eq!(c.fetch, 0);
            assert_eq!(c.light(0, picture, frame, 20, 20).unwrap().seen, Some(0));
        }
        assert_eq!((c.stage, std::mem::take(&mut c.fetch)), (Stage::Looked(3), LOOKED));
        assert!(c.light(0, picture, 5, 20, 20).unwrap().rows.is_empty(), "nothing while that is on its way");
        c.looked(&looked_at([-599.3, -179.2, 3.7]), 30).unwrap();
        let does = c.light(0, picture, 30, 40, 40).unwrap();
        assert_eq!((does.seen, does.light, does.rows.len()), (Some(1), None, 1 + RING + PLACES + 1));
        assert!(does.rows.iter().any(|row| row[0] == AT_MIDDLE as u32 && row[4] == 1) && does.rows.last() == Some(&[AT_NOW as u32, 40, 0, 0, 0]));
        assert_eq!(c.light(0, picture, 31, 40, 41).unwrap().rows.len(), 1, "they are told once");
        let ring: Vec<_> = std::iter::from_fn(|| matches!(c.stage, Stage::Ring(_)).then(|| c.stand(50))).collect();
        assert_eq!(ring.len(), 2 * RING + 1);
        assert!(ring[..2] == [None, None] && ring[2] == ring[3] && ring[3] != ring[4] && ring[47].is_some() && ring[48].is_none());
        let mut back = 0;
        while let Stage::Back(_) = c.stage {
            assert_eq!(c.light(0, picture, 40, 60, 60).unwrap().seen, (back < 12).then_some(2));
            back += 1;
        }
        assert_eq!(back, 71);
        // The rules by turns, each asked for a frame before; and once the scene's thread is late by two.
        let (mut had, mut order, mut frames) = ([0; 3], 0, 0);
        while let Stage::Count(_) = c.stage {
            let next = c.wanted().unwrap();
            let does = c.light(order, picture, 100, 70, 70).unwrap();
            if let Some(which) = does.light.unwrap() {
                assert_eq!(c.rules[which as usize], order);
                had[which as usize] += 1;
            }
            order = next;
            frames += 1;
        }
        assert_eq!(frames, 3 * TURN * ROUNDS);
        assert!(had.iter().all(|&n| n >= (TURN - SETTLES - 1) * ROUNDS), "{had:?}");
        assert_eq!(c.wanted(), None);
        assert_eq!(c.light(0, picture, 900, 80, 80).unwrap().seen, Some(3));
        assert_eq!((c.stage, c.fetch), (Stage::Read(900), AT_END));
        assert_eq!(Course::new(vec![0], PLAYER, 0).counts(), 336, "the reference has enough of them with one rule, too");
    }

    #[test]
    fn the_reference_is_the_same_whatever_the_rule() {
        let words = |order: u32| long_ways([3, 2 | order << ORDER_FROM, 1, 7, 0, 1, 0, 9]);
        assert_eq!(words(0), words(8192));
        assert_eq!((words(0)[1] >> ORDER_FROM, words(0)[1] & 255, words(0)[7]), (TRULY, 1, 9));
        // (Whoever gives that bit a meaning for the light has to give the reference another.)
        let ours = [include_str!("../../../shaders/paths/trace.hlsl"), include_str!("../../../shaders/paths/path.hlsl"), include_str!("../../../shaders/paths/stages.hlsl")];
        assert!(ours.iter().all(|text| !text.contains("TRIES(16384u)")));
    }

    #[test]
    fn a_capture_that_gets_nowhere_ends() {
        let mut c = Course::new(vec![0], PLAYER, 1000);
        assert!(c.late(240_999).is_none() && c.late(241_000).unwrap().contains("240 s (Making)"));
        c.goes(Stage::Look(0), 5000);
        assert!(c.late(24_999).is_none() && c.late(25_000).is_some());
        c.light(0, [1280, 720], 1, 5000, 0).unwrap();
        assert!(c.light(0, [1920, 1080], 2, 5000, 0).is_err());
    }

    #[test]
    fn light_that_comes_slowly_is_kept() {
        let mut c = Course::new(vec![0, 512], PLAYER, 0);
        c.goes(Stage::Count(0), 1000);
        c.light(0, [1280, 720], 1, LONG_MS + 999, 0).unwrap();
        assert!(c.stage == Stage::Count(1));
        c.light(0, [1280, 720], 2, LONG_MS + 1000, 0).unwrap();
        assert!(c.stage == Stage::Again && c.late(LONG_MS + 1000).is_none());
    }

    fn unpack(file: &Path) -> Vec<u8> {
        let packed = std::fs::read(file).unwrap();
        assert_eq!(packed[..4], [0x1f, 0x8b, 8, 0]);
        let size = u32::from_le_bytes(packed[packed.len() - 4..].try_into().unwrap()) as usize;
        let mut raw = vec![0; size];
        let config = zlib_rs::InflateConfig { window_bits: -15 };
        let (raw, how) = zlib_rs::decompress_slice(&mut raw, &packed[10..packed.len() - 8], config);
        assert_eq!((how, raw.len()), (zlib_rs::ReturnCode::Ok, size));
        assert_eq!(zlib_rs::crc32::crc32(0, raw).to_le_bytes(), packed[packed.len() - 8..packed.len() - 4]);
        raw.to_vec()
    }

    /// What is written is read back, by the format alone.
    #[test]
    fn the_files_have_what_the_card_made() {
        let mut bytes = vec![0; AT_END];
        // Two views of the ring, of 16 x 8 pixels; the others were never drawn.
        for which in [0, 5, AGAIN] {
            head(&mut bytes, which, [1.0, 2.0, 3.0], [1.0, 7.0, 3.0], 0.5, [100, 50], [16, 8]);
            for i in 0..8 * BOX_W {
                put(&mut bytes, AT_VIEWS + (which * BOX + i) * 16, &[(1.0 + i as f32 / 1e6).to_bits(), 0x8007_fff9, 0xabcdef25, i as u32]);
            }
        }
        // By rule 0 three frames of (2, 4, 6) on each pixel but the first, by the reference one of ten frames on all.
        for i in 1..8 * BOX_W {
            put(&mut bytes, AT_SUMS + i * 16, &[6.0f32, 12.0, 18.0, 3.0].map(f32::to_bits));
        }
        for i in 0..8 * BOX_W {
            put(&mut bytes, AT_SUMS + (RULES * BOX + i) * 16, &[1.0f32, 1.0, 1.0, 1.0].map(f32::to_bits));
        }
        put(&mut bytes, AT_COUNTS, &[3, 3, 0, 0, 10, 4]);
        put(&mut bytes, AT_PLACES + 16, &[1.5f32, 2.5, 3.5, 1.0].map(f32::to_bits));
        // The first place's light: 8 in four frames from its first direction, 2 m away in two of them and the sky in the others.
        put(&mut bytes, AT_AROUND, &[8.0f32, 4.0, 0.0, 1.0].map(f32::to_bits));
        let folder = std::env::temp_dir().join(format!("hustler-capture-{}", std::process::id()));
        let known = Known { middle: [1.0, 2.5, 3.0], top: 3.13, throat: [1.0, 2.5, 2.84] };
        let said = write(&bytes, &[0, 8704], &known, &folder).unwrap();
        assert!(said.starts_with("2 of 24 views, 3 frames on 127 pixels by path_order 0, 3 frames on 0 pixels by path_order 8704, 10 frames on 0 pixels by reference, the light around of 4 frames"), "{said}");
        let json = std::fs::read_to_string(folder.join("capture.json")).unwrap();
        for part in [
            r#""version": 2"#,
            r#"{"file": "view-00.bin.gz", "full": [1280, 720], "box": [100, 50, 16, 8], "axis_x": [0.8888889, 0, 0], "axis_y": [0, 0, 0.5], "axis_z": [0, 1, 0], "position": [1, 2, 3], "jitter": [0, 0], "tick": 77, "ms": 5}"#,
            r#""file": "view-05.bin.gz""#,
            r#""again": {"file": "again.bin.gz""#,
            r#""exposure": 0.25, "level": 0.18"#,
            r#""sun": {"way": [0, 0.6, 0.8], "light": [9, 8, 7], "on": true}"#,
            r#"{"file": "light-0.bin.gz", "view": 0, "rule": "path_order 0", "frames": 3, "counted": 3.0, "pixels": 127}"#,
            r#""file": "light-reference.bin.gz", "view": 0, "rule": "reference", "frames": 10"#,
            r#"{"file": "around-1.bin.gz", "at": [1.5, 2.5, 3.5], "size": [256, 128], "frames": 4}"#,
            r#""file": "around-truth-5.bin.gz""#,
            r#""head": {"middle": [1, 2.5, 3], "top": 3.13, "throat": [1, 2.5, 2.84]}"#,
        ] {
            assert!(json.contains(part), "{part}\n{json}");
        }
        assert_eq!((json.matches('{').count(), json.matches('[').count()), (json.matches('}').count(), json.matches(']').count()));
        assert!(!json.contains("view-01"));
        let view = unpack(&folder.join("view-05.bin.gz"));
        assert_eq!(view.len(), 16 * 8 * 16);
        // (The second pixel of the third row.)
        let i = 2 * BOX_W + 1;
        let one = &view[(2 * 16 + 1) * 16..][..16];
        assert!((real(one, 0) - (1.0 + i as f32 / 1e6)).abs() <= 1.0 / 65536.0);
        assert_eq!((word(one, 4), word(one, 8), word(one, 12)), (0x8000_fff0, 0xabcdef25, i as u32));
        let light = unpack(&folder.join("light-0.bin.gz"));
        assert_eq!((light.len(), three(&light, 0), three(&light, 12)), (16 * 8 * 12, [-1.0; 3], [2.0, 4.0, 6.0]));
        let rare = unpack(&folder.join("light-reference.bin.gz"));
        assert_eq!(three(&rare, 24), [-1.0; 3], "one of ten frames says too little");
        let around = unpack(&folder.join("around-0.bin.gz"));
        assert_eq!((around.len(), three(&around, 0), real(&around, 12), real(&around, 28)), (256 * 128 * 16, [2.0, 1.0, 0.0], 4.0, 0.0));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn numbers_are_cut_short_but_not_changed_much() {
        for v in [1.0f32, 0.3, 1234.567, -7.1e-9, 65000.0] {
            assert!((shorter(v, 12) / v - 1.0).abs() <= 1.0 / 8192.0 && shorter(v, 12).to_bits() & 0x7ff == 0);
        }
        assert_eq!((shorter(0.0, 12), shorter(1.999_999_9, 12)), (0.0, 2.0));
    }

    /// The whole of it on the software card the tests draw with, but for its programs: a copy comes back whole.
    #[test]
    fn what_the_card_has_comes_back() {
        let Some(gpu) = crate::render::testgpu::Gpu::get() else { return };
        let memory = Memory::new(&gpu.device).unwrap();
        assert!(memory.va != 0);
        assert_eq!(memory.read(64, |bytes| Ok(bytes.len())).unwrap(), 64);
        assert_eq!(memory.read(64, |_| Err::<(), _>("so".into())), Err("so".to_owned()));
    }
}
