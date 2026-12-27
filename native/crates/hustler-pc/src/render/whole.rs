// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Whether the card has what the game has (`LARP_PC_RENDER_CHECK=1`; "Looking at it" in `docs/PC_RENDER.md`).
//!
//! What the game loads reaches the card as copies: the bytes of its buffers, the data of its frames, and a view for each of its records. A copy that went
//! wrong and is never made again leaves a thing out of the picture for as long as the game has it, and nothing says so: no call fails, and what is drawn is
//! drawn from what the card has. So with the switch all that lasts comes back from the card, a piece at a time and through the windows that programs
//! read it through, and is compared with the game's memory; and each persistent view is compared with its record. The log has whatever is not the same
//! [`SURE`] times in a row, with the object it is of, and a line for each round.
//!
//! What the card writes itself is left out, by programs or by copies: the game's memory does not have that.
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

use super::buffers::Buffers;
use super::records::{TAG, Words};
use super::recorder::{Recorder, Renderer};
use super::submit::lock;
use super::views::TITLE;
use super::{files, hooks, sheet};
use crate::d3d::err;

/// What comes back from the card at a time, and in one piece at the most.
const BYTES: usize = 32 << 20;
const PIECE: u64 = 4 << 20;
/// Frames until the card is through with a copy for certain.
const FRAMES: u32 = 8;
/// So often in a row something is not the same before the log has it.
const SURE: u32 = 3;
/// Lines of the log for each kind of thing. (`=all`: as many as there are.)
const TOLD: usize = 48;
/// Bytes that differ with fewer than so many equal ones between them are one stretch.
const GAP: usize = 64;
/// Stretches of a piece that are looked at again.
const STRETCHES: usize = 256;
/// Persistent places looked at in a frame, and frames until one that seemed wrong is again.
const PLACES: u32 = 2048;
const LATER: u32 = 20;

/// Whether it is wanted: how many lines, and whether it waits for a scene to begin it (`=1,later`, `set check on`), so that all that is loaded before
/// goes at its usual pace.
fn asked() -> Option<(usize, bool)> {
    static ASKED: OnceLock<Option<(usize, bool)>> = OnceLock::new();
    *ASKED.get_or_init(|| asked_by(&std::env::var("LARP_PC_RENDER_CHECK").ok()?))
}

fn asked_by(value: &str) -> Option<(usize, bool)> {
    let value = value.trim();
    let (lines, later) = value.strip_suffix(",later").map_or((value, false), |lines| (lines, true));
    match lines {
        "1" => Some((TOLD, later)),
        "all" => Some((usize::MAX, later)),
        _ => None,
    }
}

fn lines() -> usize {
    asked().map_or(TOLD, |(lines, _)| lines)
}

/// A scene has begun it.
static BEGUN: AtomicBool = AtomicBool::new(false);

pub(super) fn on() -> bool {
    asked().is_some_and(|(_, later)| !later || BEGUN.load(Relaxed))
}

/// For a scene: `on` begins it if it waits.
pub(crate) fn try_out(value: &str) -> Result<(), String> {
    if value != "on" {
        return Err("it is on".into());
    }
    BEGUN.store(true, Relaxed);
    Ok(())
}

/// Whose bytes a piece is of, and how programs come to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Of {
    /// A buffer object of the engine's, by its address.
    Buffer { object: usize, bind: u16, flags: u16 },
    /// Constants, at the short address programs know them by.
    Short { object: usize, bind: u16, flags: u16 },
    /// Texels of 12 bytes that a persistent place shows, through a window that begins earlier.
    Texels { place: u32 },
    /// The frames' data that the processor reads too.
    Frames,
}

/// Bytes to be looked at.
#[derive(Clone, Copy, Debug)]
struct Piece {
    of: Of,
    /// All of its bytes that programs come to at one place: their title address and number.
    whole: (u64, u64),
    /// Where the piece begins in them, and its length.
    from: u64,
    len: u64,
    /// Where the processor has the first byte of the whole.
    own: u64,
    /// How often in a row it was not the same.
    times: u32,
}

/// Bytes that are others on the card: where they begin in a piece, how many bytes from the first to the last, and how many of those differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stretch {
    at: usize,
    len: usize,
    n: usize,
}

/// Where the card has other bytes than the game, which had the same `before` and `after` the card was asked.
fn apart(card: &[u8], before: &[u8], after: &[u8]) -> Vec<Stretch> {
    const BLOCK: usize = 4096;
    let mut all: Vec<Stretch> = Vec::new();
    for (b, ((card, before), after)) in card.chunks(BLOCK).zip(before.chunks(BLOCK)).zip(after.chunks(BLOCK)).enumerate() {
        if card == after {
            continue;
        }
        for (i, _) in card.iter().zip(before).zip(after).enumerate().filter(|(_, ((c, b), a))| c != a && a == b) {
            let i = b * BLOCK + i;
            match all.last_mut() {
                Some(s) if i <= s.at + s.len + GAP => (s.len, s.n) = (i + 1 - s.at, s.n + 1),
                _ => all.push(Stretch { at: i, len: 1, n: 1 }),
            }
        }
    }
    all
}

/// Bytes by their address, in stretches that do not touch each other: where each begins, and the one behind its last.
#[derive(Default)]
struct Ranges(BTreeMap<u64, u64>);

impl Ranges {
    const fn new() -> Ranges {
        Ranges(BTreeMap::new())
    }

    fn add(&mut self, address: u64, len: u64) {
        let (mut from, mut to) = (address, address + len);
        while let Some((&a, &b)) = self.0.range(..=to).next_back().filter(|(_, b)| **b >= from) {
            self.0.remove(&a);
            (from, to) = (from.min(a), to.max(b));
        }
        self.0.insert(from, to);
    }

    /// Whether one of these bytes is in there.
    fn touch(&self, address: u64, len: u64) -> bool {
        self.0.range(..address + len).next_back().is_some_and(|(_, &to)| to > address)
    }
}

/// Bytes the card has written by a copy, since the start.
static COPIED_TO: Mutex<Ranges> = Mutex::new(Ranges::new());

/// The card copies something to these bytes. (From the start on, whenever the check begins.)
pub(super) fn card_writes(address: u64, len: u64) {
    if len != 0 && asked().is_some() {
        lock(&COPIED_TO).add(address, len);
    }
}

/// Numbers since the last line.
#[derive(Default)]
struct Counts {
    pieces: AtomicU64,
    bytes: AtomicU64,
    /// Pieces that were gone by the time their bytes were there, and those that were not the same at a first look.
    gone: AtomicU64,
    apart: AtomicU64,
    /// Things that were not the same for good.
    wrong: AtomicU64,
}

/// What the thread that compares has in common with the one that asks the card.
#[derive(Default)]
struct Shared {
    /// What is looked at once more.
    again: Mutex<Vec<Piece>>,
    through: AtomicBool,
    counts: Counts,
}

enum Order {
    /// The card is asked for these now, each at its place in what comes back.
    Asked(Vec<(Piece, usize)>),
    /// It is through with them.
    There,
}

/// The thread that compares.
struct Comparer {
    orders: Receiver<Order>,
    shared: Arc<Shared>,
    /// What came back, for the processor.
    back: usize,
    told: HashSet<(Of, u64)>,
    lines: HashMap<&'static str, usize>,
}

impl Comparer {
    fn work(mut self) {
        let (mut before, mut after) = (vec![0u8; BYTES], vec![0u8; BYTES]);
        let mut asked = Vec::new();
        while let Ok(order) = self.orders.recv() {
            match order {
                Order::Asked(all) => {
                    asked = all;
                    asked.retain(|(p, to)| files::copied(p.own + p.from, &mut before[*to..*to + p.len as usize]));
                }
                Order::There => {
                    for (p, to) in std::mem::take(&mut asked) {
                        let of = to..to + p.len as usize;
                        self.shared.counts.pieces.fetch_add(1, Relaxed);
                        self.shared.counts.bytes.fetch_add(p.len, Relaxed);
                        if !files::copied(p.own + p.from, &mut after[of.clone()]) || !p.is_there() {
                            self.shared.counts.gone.fetch_add(1, Relaxed);
                            continue;
                        }
                        // SAFETY: a readback buffer that stays mapped, which the card is through with, and as long as the other two.
                        let card = unsafe { std::slice::from_raw_parts((self.back + to) as *const u8, p.len as usize) };
                        self.look(&p, card, &before[of.clone()], &after[of]);
                    }
                    self.shared.through.store(true, Release);
                }
            }
        }
    }

    fn look(&mut self, p: &Piece, card: &[u8], before: &[u8], after: &[u8]) {
        let all = apart(card, before, after);
        let (Some(first), Some(last)) = (all.first(), all.last()) else { return };
        if p.times == 0 {
            self.shared.counts.apart.fetch_add(1, Relaxed);
        }
        if p.times + 1 < SURE {
            let piece = |at: usize, len: usize| Piece { from: p.from + at as u64, len: len as u64, times: p.times + 1, ..*p };
            let mut again = lock(&self.shared.again);
            if p.of == Of::Frames {
                // (Much of it changes with every frame: each stretch goes its own way.)
                again.extend(all.iter().take(STRETCHES).map(|s| piece(s.at, s.len)));
            } else {
                again.push(piece(first.at, last.at + last.len - first.at));
            }
            return;
        }
        if lock(&COPIED_TO).touch(p.whole.0 + p.from, p.len) || !self.told.insert((p.of, p.whole.0 + p.from)) {
            return;
        }
        self.shared.counts.wrong.fetch_add(1, Relaxed);
        let kind = match p.of {
            Of::Buffer { .. } => "a buffer",
            Of::Short { .. } => "constants at their short address",
            Of::Texels { .. } => "texels of 12 bytes",
            Of::Frames => "the frames' data",
        };
        let lines = self.lines.entry(kind).or_default();
        *lines += 1;
        if *lines > self::lines() {
            return;
        }
        let n: usize = all.iter().map(|s| s.n).sum();
        let some = |bytes: &[u8]| bytes[first.at..].iter().take(32).map(|b| format!("{b:02x}")).collect::<String>();
        let nought = if card[first.at..last.at + last.len].iter().all(|&b| b == 0) { ", all of it noughts there" } else { "" };
        let name = if p.of == Of::Frames { format!(", {}", hooks::name_in_frames((p.own + p.from) as usize + first.at)) } else { String::new() };
        tracing::warn!(
            "check: the card has other bytes of {kind} than the game{nought}: {n} bytes in {} stretches from byte {:#x} to {:#x} of the {:#x} at {:#x}{name}; card {} game {}; {:x?}",
            all.len(),
            p.from + first.at as u64,
            p.from + (last.at + last.len) as u64,
            p.whole.1,
            p.whole.0,
            some(card),
            some(after),
            p.of
        );
    }
}

impl Piece {
    /// Whether the game still has what it is of.
    fn is_there(&self) -> bool {
        match self.of {
            Of::Buffer { object, .. } | Of::Short { object, .. } => hooks::held(object).is_some_and(|held| held == self.whole),
            Of::Texels { .. } | Of::Frames => true,
        }
    }

    /// All of some bytes, in pieces.
    fn all(of: Of, whole: (u64, u64), own: u64) -> impl Iterator<Item = Piece> {
        (0..whole.1).step_by(PIECE as usize).map(move |from| Piece { of, whole, from, len: PIECE.min(whole.1 - from), own, times: 0 })
    }

    /// Where programs find its first byte: a buffer of the card's and the place in it. `None`: nowhere.
    fn on_card(&self, r: &Renderer) -> Option<(ID3D12Resource, u64)> {
        let (address, len) = self.whole;
        let (buffer, at, room) = match self.of {
            Of::Short { .. } => {
                let short = r.space.known_short(address, len)?;
                r.space.place(short).map(|(b, at)| (b, at, r.space.room(short)))
            }
            Of::Texels { .. } => r.space.on_twelve(address, len),
            _ => r.space.place(address).map(|(b, at)| (b, at, r.space.room(address))),
        }?;
        (self.from + self.len <= room).then(|| (buffer.clone(), at + self.from))
    }
}

/// What is known of the views.
#[derive(Default)]
struct Places {
    next: u32,
    /// Those that seemed wrong: how often in a row with these words, and frames until the next look.
    suspects: HashMap<u32, (String, u32, u32)>,
    told: HashSet<u32>,
    looked: u64,
    nothing: u64,
    wrong: u64,
}

struct Check {
    back: ID3D12Resource,
    orders: Sender<Order>,
    shared: Arc<Shared>,
    /// What is left of the round, and the texels its views were seen to show: which bytes, and one place that shows them.
    left: VecDeque<Piece>,
    texels: HashMap<(u64, u64), u32>,
    /// Frames since the card was asked for something.
    asked: Option<u32>,
    round: u32,
    places: Places,
    words: Vec<u8>,
}

static CHECK: Mutex<Option<Check>> = Mutex::new(None);

/// A frame ended. `records`: where the engine's persistent records begin.
///
/// # Safety
/// As [`Recorder::begin`].
pub(super) unsafe fn frame(r: &mut Recorder, buffers: &Buffers, records: u64) {
    static FAILED: AtomicBool = AtomicBool::new(false);
    if FAILED.load(Relaxed) {
        return;
    }
    let mut check = lock(&CHECK);
    if check.is_none() {
        match Check::new(&r.renderer().device) {
            Ok(c) => *check = Some(c),
            Err(why) => {
                FAILED.store(true, Relaxed);
                tracing::warn!("check: {why}");
                return;
            }
        }
    }
    if let Some(c) = check.as_mut() {
        c.places(&r.renderer(), buffers, records);
        // SAFETY: the caller's.
        unsafe { c.bytes(r, buffers) };
    }
}

impl Check {
    fn new(device: &ID3D12Device) -> Result<Check, String> {
        let back = sheet::buffer(device, BYTES as u64, D3D12_HEAP_TYPE_READBACK)?;
        let mut seen = std::ptr::null_mut();
        // SAFETY: a buffer of ours in memory the processor reads; it stays mapped for good.
        unsafe { back.Map(0, None, Some(&mut seen)) }.map_err(err("what the card has, for the check"))?;
        let (orders, taken) = channel();
        let shared = Arc::<Shared>::default();
        let comparer = Comparer { orders: taken, shared: shared.clone(), back: seen as usize, told: HashSet::new(), lines: HashMap::new() };
        std::thread::Builder::new().name("pc-check".into()).spawn(move || comparer.work()).map_err(|e| e.to_string())?;
        tracing::info!("check: what the card has is compared with what the game has (LARP_PC_RENDER_CHECK)");
        Ok(Check { back, orders, shared, left: VecDeque::new(), texels: HashMap::new(), asked: None, round: 0, places: Places::default(), words: vec![0; 32 * PLACES as usize] })
    }

    /// Looks at some of the persistent places, and at those that seemed wrong some frames ago.
    fn places(&mut self, r: &Renderer, buffers: &Buffers, records: u64) {
        if records == 0 {
            return;
        }
        let held = |address: u64| buffers.within(address, 1);
        let mut look = |p: &mut Places, place: u32, w: &Words| {
            let found = r.views.look_at_place(place, w, &held);
            p.nothing += u64::from(found.nothing);
            if let Some(bytes) = found.texels.filter(|&(address, len)| buffers.within(address, len)) {
                self.texels.insert(bytes, place);
            }
            let Some(wrong) = found.wrong else {
                p.suspects.remove(&place);
                return;
            };
            let s = p.suspects.entry(place).or_insert_with(|| (wrong.clone(), 0, LATER));
            (s.1, s.2) = (if s.0 == wrong { s.1 + 1 } else { 1 }, LATER);
            s.0 = wrong;
            if s.1 == SURE && p.told.insert(place) {
                p.wrong += 1;
                if p.told.len() <= lines() {
                    tracing::warn!("check: persistent place {place}: {}; its record is {w:x?}", s.0);
                }
            }
        };
        let words = |bytes: &[u8]| -> Words { std::array::from_fn(|i| u32::from_le_bytes([bytes[4 * i], bytes[4 * i + 1], bytes[4 * i + 2], bytes[4 * i + 3]])) };
        let at = |place: u32| records + 32 * u64::from(place);
        let p = &mut self.places;
        let mut due = Vec::new();
        for (&place, s) in &mut p.suspects {
            s.2 -= 1;
            if s.2 == 0 {
                due.push(place);
            }
        }
        for place in due {
            let mut bytes = [0u8; 32];
            if files::copied(at(place), &mut bytes) {
                look(p, place, &words(&bytes));
            }
        }
        // (They are committed in pages as more are used.)
        const PAGE: usize = 4096;
        let some = PLACES.min(TITLE - p.next) as usize;
        for (n, page) in self.words[..32 * some].chunks_mut(PAGE).enumerate() {
            let first = p.next + (n * PAGE / 32) as u32;
            if !files::copied(at(first), page) {
                continue;
            }
            for (i, w) in page.chunks_exact(32).map(words).enumerate().filter(|(_, w)| w[0] == TAG) {
                let place = first + i as u32;
                p.looked += 1;
                if !p.suspects.contains_key(&place) {
                    look(p, place, &w);
                }
            }
        }
        p.next += some as u32;
        if p.next >= TITLE {
            tracing::info!("check: {} views are looked at, {} of textures that show nothing (yet), {} views are wrong", p.looked, p.nothing, p.wrong);
            (p.next, p.looked, p.nothing) = (0, 0, 0);
        }
    }

    /// Hands on what came back from the card, and asks for the next.
    ///
    /// # Safety
    /// As [`Recorder::begin`].
    unsafe fn bytes(&mut self, r: &mut Recorder, buffers: &Buffers) {
        if let Some(since) = &mut self.asked {
            *since += 1;
            if *since == FRAMES {
                let _ = self.orders.send(Order::There);
            }
            if !self.shared.through.swap(false, AcqRel) {
                return;
            }
            self.asked = None;
        }
        let renderer = r.renderer();
        let mut waiting: VecDeque<Piece> = std::mem::take(&mut *lock(&self.shared.again)).into();
        if waiting.is_empty() && self.left.is_empty() {
            self.next_round(&renderer, buffers);
        }
        let (mut ask, mut to) = (Vec::new(), 0usize);
        while let Some(p) = waiting.pop_front().or_else(|| self.left.pop_front()) {
            if to + p.len as usize > BYTES {
                self.left.push_front(p);
                break;
            }
            if let Some(from) = p.on_card(&renderer) {
                ask.push((p, to, from));
                to = (to + p.len as usize).next_multiple_of(16);
            }
        }
        self.left.extend(waiting);
        if ask.is_empty() {
            return;
        }
        let back = &self.back;
        let copy = |list: &ID3D12GraphicsCommandList7| {
            for (p, to, (from, at)) in &ask {
                // SAFETY: a list of ours, bytes inside a buffer that stays and inside the one they go to.
                unsafe { list.CopyBufferRegion(back, *to as u64, from, *at, p.len) };
            }
        };
        // SAFETY: the caller's.
        if unsafe { r.aside(&[], copy) } {
            let _ = self.orders.send(Order::Asked(ask.into_iter().map(|(p, to, _)| (p, to)).collect()));
            self.asked = Some(0);
        }
    }

    /// Everything once more.
    fn next_round(&mut self, r: &Renderer, buffers: &Buffers) {
        if self.round != 0 {
            let c = &self.shared.counts;
            let [pieces, bytes, gone, apart] = [&c.pieces, &c.bytes, &c.gone, &c.apart].map(|c| c.swap(0, Relaxed));
            tracing::info!(
                "check: round {} is over: {pieces} pieces of {} MiB, {gone} gone meanwhile, {apart} not the same at a first look; since the start {} are not the same for good",
                self.round,
                bytes >> 20,
                c.wrong.load(Relaxed)
            );
        }
        self.round += 1;
        let (mut all, mut written) = (Vec::new(), Ranges::default());
        for (object, address, len) in buffers.every() {
            /// Programs write it.
            const WRITTEN: u16 = 0x80;
            let mut head = [0u8; 0x12];
            if !files::copied(object as u64, &mut head) {
                continue;
            }
            let half = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
            let (bind, flags) = (half(0xe), half(0x10));
            // (What both write at any time is never the same for long.)
            if bind & WRITTEN != 0 || flags & 3 >= 2 {
                written.add(address, len);
            } else {
                all.push((object, address, len, bind, flags));
            }
        }
        lock(&COPIED_TO).0.iter().for_each(|(&from, &to)| written.add(from, to - from));
        // (The game makes several buffers over the same bytes: once is enough.)
        all.sort_unstable_by_key(|&(object, address, len, ..)| (address, Reverse(len), object));
        let mut end = 0;
        for (object, address, len, bind, flags) in all {
            const CONSTANTS: u16 = 4;
            if written.touch(address, len) {
                continue;
            }
            if address + len > end {
                end = address + len;
                self.left.extend(Piece::all(Of::Buffer { object, bind, flags }, (address, len), address));
            }
            if bind & CONSTANTS != 0 && address + len > super::space::SHORT {
                self.left.extend(Piece::all(Of::Short { object, bind, flags }, (address, len), address));
            }
        }
        if let Some((address, own, len)) = r.space.read_too() {
            self.left.extend(Piece::all(Of::Frames, (address, len), own as u64));
        }
        for (bytes, place) in self.texels.drain().filter(|&((address, len), _)| !written.touch(address, len)) {
            self.left.extend(Piece::all(Of::Texels { place }, bytes, bytes.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_of_it() {
        assert_eq!(["1", " all ", "all,later", "0", "later", ""].map(asked_by), [Some((TOLD, false)), Some((usize::MAX, false)), Some((usize::MAX, true)), None, None, None]);
    }

    #[test]
    fn only_what_the_game_left_alone_counts_and_near_bytes_are_one_stretch() {
        let (mut card, before, mut after) = (vec![7u8; 20_000], vec![7u8; 20_000], vec![7u8; 20_000]);
        assert_eq!(apart(&card, &before, &after), []);
        // The game wrote byte 5000 after the card was asked: nobody knows what the card should have.
        after[5000] = 9;
        assert_eq!(apart(&card, &before, &after), []);
        // Two that lie near each other, over the edge of a block, and one far from them.
        [4090, 4100, 4300].iter().for_each(|&i| card[i] = 0);
        assert_eq!(apart(&card, &before, &after), [Stretch { at: 4090, len: 11, n: 2 }, Stretch { at: 4300, len: 1, n: 1 }]);
        card[19_999] = 1;
        assert_eq!(apart(&card, &before, &after).last(), Some(&Stretch { at: 19_999, len: 1, n: 1 }));
    }

    #[test]
    fn stretches_that_touch_are_one() {
        let mut r = Ranges::default();
        [(100, 50), (300, 10), (150, 10), (290, 5), (90, 5)].iter().for_each(|&(at, len)| r.add(at, len));
        assert_eq!(r.0.iter().map(|(&a, &b)| (a, b)).collect::<Vec<_>>(), [(90, 95), (100, 160), (290, 295), (300, 310)]);
        assert!(r.touch(159, 1) && r.touch(0, 91) && r.touch(0, 1000) && !r.touch(160, 130) && !r.touch(95, 5) && !r.touch(310, 5));
        r.add(94, 250);
        assert_eq!(r.0.iter().map(|(&a, &b)| (a, b)).collect::<Vec<_>>(), [(90, 344)]);
    }

    #[test]
    fn a_whole_is_looked_at_in_pieces_without_a_gap() {
        let of = Of::Texels { place: 3 };
        let all: Vec<_> = Piece::all(of, (0x1000, 2 * PIECE + 5), 0x9000).map(|p| (p.from, p.len, p.own)).collect();
        assert_eq!(all, [(0, PIECE, 0x9000), (PIECE, PIECE, 0x9000), (2 * PIECE, 5, 0x9000)]);
        assert_eq!(Piece::all(of, (0x1000, 0), 0).count(), 0);
    }
}
