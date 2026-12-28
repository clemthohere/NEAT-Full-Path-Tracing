//! What the title makes, and when: for a thing that is missing from a picture although nothing of ours is at fault.
//!
//! `LARP_SCENE_THINGS=<metres>` with a scene (`LARP_SCENE`) says on the log, for the place the scene goes to and so far around it:
//!
//! - each of the title's things that comes to life there or goes, with its model, its place and the title frame it was made in;
//! - the room there: its number, and whether the title calls it ready;
//! - a store of the title's that has run full, once, at that moment;
//! - with every `shot`, a list of all things there with their raw bytes (from +0x28 on), who holds them, and how full every store is and was.
//!
//! Two runs, one with the thing and one without, then tell whether it was never made, made late, or made and not shown. What the title knew of its
//! model meanwhile is told by `models.rs`, and how far it was with the rooms by `rooms.rs`.
//!
//! The title keeps its peds, cars and things in stores of one kind ("pools"): places of one size, and a word for each place that says whether it
//! is taken and how often it was. The one for things is known by its address. The others are found once, on a thread of their own, by the shape of
//! their heads: what the title's data points to, or holds. Those whose places hold things with a model and a position are watched as well.
//! Everything is only read, through Windows, which says so where there is no memory (any more).
//!
//! The head of a store, the address of the one for things, where in a thing its model and position are, and the call that gives the scripts' name
//! for a thing are from VISE by letilav0 (https://github.com/letilav0/vise, MIT; core/include/vise/entity_pools.hpp and docs/re-deep). No code of
//! it is used.

use std::collections::HashSet;
use std::fmt::Write;
use std::sync::mpsc::Receiver;

/// Where the title has the address of its store for things (build 1.0.2.1).
const OBJECTS: usize = 0xABB_E2E8;
/// The size of a store's head.
const HEAD: usize = 0x34;
/// As much of a thing as [`Thing::of`] reads.
const THING: usize = 0x80;
/// In what a thing's model is described by: the model's number.
pub(super) const MODEL: u64 = 0x60;
/// Metres along the side of the squares that positions are counted from.
const SQUARE: f32 = 32.0;
/// A thing is looked at every so many frames; in its first [`YOUNG`] frames, while the title still puts it in its place, oftener.
const LOOKS: usize = 32;
const YOUNG_LOOKS: usize = 4;
const YOUNG: u32 = 64;
/// More bytes of a thing than this are not told.
const TOLD: usize = 0x200;
/// More lines than this are not written about what comes and goes.
const LINES: usize = 6000;

/// The title's memory.
pub(super) trait Memory {
    /// Copies what is at `from`; `false` if there is not so much memory.
    fn read(&self, from: u64, to: &mut [u8]) -> bool;

    fn word(&self, from: u64) -> Option<u64> {
        let mut word = [0; 8];
        self.read(from, &mut word).then(|| u64::from_le_bytes(word))
    }
}

/// The memory of this process.
#[derive(Clone, Copy)]
pub(super) struct Process;

impl Memory for Process {
    fn read(&self, from: u64, to: &mut [u8]) -> bool {
        crate::render::files::copied(from, to)
    }
}

/// Who holds a thing, as the title's natives say it: its population type (6: from the street) and the thread of the script that made it (0: none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Held {
    pub(super) population: u32,
    pub(super) script: u32,
}

pub(super) fn dword(of: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(of[at..at + 4].try_into().unwrap_or_default())
}

pub(super) fn qword(of: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(of[at..at + 8].try_into().unwrap_or_default())
}

/// Could be the address of something the title has made.
pub(super) fn address(of: u64) -> bool {
    (0x1_0000..0x7FFF_FFFF_0000).contains(&of) && of % 8 == 0
}

/// The head of a store.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Head {
    places: u64,
    pub(super) size: u32,
    count: u32,
    used: u32,
    words: u64,
    mask: u32,
}

impl Head {
    fn of(bytes: &[u8]) -> Option<Head> {
        let head = Head { places: qword(bytes, 0), size: dword(bytes, 0x8), count: dword(bytes, 0xC), used: dword(bytes, 0x10), words: qword(bytes, 0x28), mask: dword(bytes, 0x30) };
        let fits = address(head.places)
            && address(head.words)
            && (8..=0x1_0000).contains(&head.size)
            && head.size % 4 == 0
            && head.count != 0
            && head.used <= head.count
            && head.mask >= 0xFF
            && head.mask.wrapping_add(1).is_power_of_two()
            && head.count - 1 <= head.mask;
        fits.then_some(head)
    }

    pub(super) fn read(memory: &impl Memory, at: u64) -> Option<Head> {
        let mut bytes = [0; HEAD];
        if memory.read(at, &mut bytes) { Head::of(&bytes) } else { None }
    }

    /// The word of each place.
    pub(super) fn words(&self, memory: &impl Memory) -> Option<Vec<u32>> {
        let mut bytes = vec![0; self.count as usize * 4];
        memory.read(self.words, &mut bytes).then(|| bytes.chunks_exact(4).map(|w| dword(w, 0)).collect())
    }

    /// The word is that of a place with something in it. (That of an empty one has the next empty place there.)
    pub(super) fn taken(&self, word: u32) -> bool {
        word & self.mask == self.mask
    }

    pub(super) fn place(&self, n: usize) -> u64 {
        self.places + n as u64 * u64::from(self.size)
    }
}

/// A thing with a model and a position.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Thing {
    model: u64,
    at: [f32; 3],
}

impl Thing {
    /// `None`: not one, or not yet.
    fn of(memory: &impl Memory, bytes: &[u8]) -> Option<Thing> {
        let description = qword(bytes, 0x20);
        let near = [0x70, 0x74, 0x78].map(|at| f32::from_bits(dword(bytes, at)));
        // (Within its square, or a little beside it. Up and down is not counted in squares.)
        if !address(qword(bytes, 0)) || !address(description) || !near.iter().all(|v| v.is_finite()) || near[0].abs() > 4.0 * SQUARE || near[1].abs() > 4.0 * SQUARE {
            return None;
        }
        let squares = dword(bytes, 0x7C);
        let model = memory.word(description + MODEL).filter(|&m| m != 0)?;
        Some(Thing { model, at: [near[0] + SQUARE * f32::from(squares as u16 as i16), near[1] + SQUARE * f32::from((squares >> 16) as u16 as i16), near[2]] })
    }

    fn read(memory: &impl Memory, from: u64) -> Option<Thing> {
        let mut bytes = [0; THING];
        if memory.read(from, &mut bytes) { Thing::of(memory, &bytes) } else { None }
    }

    fn away(&self, from: [f32; 3]) -> f32 {
        (0..3).map(|i| (self.at[i] - from[i]).powi(2)).sum::<f32>().sqrt()
    }
}

impl std::fmt::Display for Thing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:016x} at {:.2} {:.2} {:.2}", self.model, self.at[0], self.at[1], self.at[2])
    }
}

/// What is known of one place of a watched store.
#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    /// Its word; 0: nothing is there.
    word: u32,
    /// The title frame it was made in, or the first one of the watch if it was there already.
    made: u32,
    /// It is near.
    near: Option<Thing>,
}

/// A store of the title's.
struct Store {
    /// Where its head is, and where in the title's image that is found.
    at: u64,
    found: usize,
    head: Head,
    most: u32,
    /// What is in its places, if they are watched.
    seen: Option<Vec<Seen>>,
}

/// The stores whose heads the title's data points to or holds: where each is, and where in the image that is.
fn stores(memory: &impl Memory, base: usize, data: &[(usize, usize)]) -> Vec<(u64, usize)> {
    const PIECE: usize = 64 << 10;
    let mut found = Vec::new();
    let mut looked = HashSet::new();
    // (A head in the data itself may reach over the end of a piece.)
    let mut piece = vec![0; PIECE + HEAD];
    for &(from, bytes) in data {
        for start in (0..bytes).step_by(PIECE) {
            let here = (bytes - start).min(PIECE + HEAD);
            let address_of = |at: usize| (base + from + start + at) as u64;
            if !memory.read(address_of(0), &mut piece[..here]) {
                continue;
            }
            for at in (0..here.min(PIECE).saturating_sub(7)).step_by(8) {
                let word = qword(&piece, at);
                if !address(word) {
                    continue;
                }
                if at + HEAD <= here && Head::of(&piece[at..at + HEAD]).is_some() && looked.insert(address_of(at)) {
                    found.push((address_of(at), from + start + at));
                }
                if looked.insert(word) && Head::read(memory, word).is_some() {
                    found.push((word, from + start + at));
                }
            }
        }
    }
    // (Of what merely looks like one the words cannot be read, or say something else than its count.)
    found.retain(|&(at, _)| {
        Head::read(memory, at).is_some_and(|head| {
            head.words(memory).is_some_and(|words| {
                let taken = words.iter().filter(|&&w| head.taken(w)).count();
                taken.abs_diff(head.used as usize) <= 8 + head.count as usize / 50
            })
        })
    });
    found.sort_unstable_by_key(|&(_, rva)| rva);
    found
}

pub(super) struct Things<M> {
    memory: M,
    base: usize,
    metres: f32,
    stores: Vec<Store>,
    /// The search for the other stores.
    others: Option<Receiver<Vec<(u64, usize)>>>,
    room: Option<(i32, bool)>,
    lines: usize,
}

impl<M: Memory + Copy + Send + 'static> Things<M> {
    /// `data`: the parts of the title's image it writes to, from where and how many bytes. Not before the world is up: the title makes its stores
    /// while it starts.
    pub(super) fn new(memory: M, base: usize, data: Vec<(usize, usize)>, metres: f32) -> Self {
        let (tell, others) = std::sync::mpsc::channel();
        let look = move || {
            let _ = tell.send(stores(&memory, base, &data));
        };
        let others = std::thread::Builder::new().name("scene things".into()).spawn(look).map_or(None, |_| Some(others));
        Things { memory, base, metres, stores: Vec::new(), others, room: None, lines: 0 }
    }

    /// Takes a store up, unless it is known or none (any more).
    fn take(&mut self, at: u64, found: usize) {
        if self.stores.iter().any(|s| s.at == at) {
            return;
        }
        let Some(head) = Head::read(&self.memory, at) else { return };
        let watched = found == OBJECTS || self.holds_things(&head);
        let seen = watched.then(|| vec![Seen::default(); head.count as usize]);
        self.stores.push(Store { at, found, head, most: 0, seen });
    }

    /// At least half of what is in its first taken places has a model and a position.
    fn holds_things(&self, head: &Head) -> bool {
        if (head.size as usize) < THING {
            return false;
        }
        let Some(words) = head.words(&self.memory) else { return false };
        let first: Vec<usize> = (0..words.len()).filter(|&n| head.taken(words[n])).take(64).collect();
        let things = first.iter().filter(|&&n| Thing::read(&self.memory, head.place(n)).is_some()).count();
        things != 0 && things * 2 >= first.len()
    }

    /// One frame. `at` is the place that is looked at, `room` the title's room there and whether it is ready. Gives the lines for the log.
    pub(super) fn tick(&mut self, frame: u32, at: [f32; 3], room: Option<(i32, bool)>) -> Vec<String> {
        let mut told = Vec::new();
        if self.stores.is_empty()
            && let Some(objects) = self.memory.word((self.base + OBJECTS) as u64)
            && address(objects)
        {
            self.take(objects, OBJECTS);
        }
        if let Some(found) = self.others.as_ref().and_then(|others| others.try_recv().ok()) {
            self.others = None;
            let count = found.len();
            found.into_iter().for_each(|(at, rva)| self.take(at, rva));
            let watched = self.stores.iter().filter(|s| s.seen.is_some()).fold(String::new(), |mut all, s| {
                let _ = write!(all, " title+{:#x} ({} of {:#x} bytes)", s.found, s.head.count, s.head.size);
                all
            });
            told.push(format!("{count} stores of the title's; watched:{watched}"));
        }
        if room.is_some() && room != self.room {
            self.room = room;
            let (number, ready) = room.unwrap_or_default();
            told.push(format!("room {number}, {}", if ready { "ready" } else { "not ready" }));
        }
        for store in &mut self.stores {
            let Some(head) = Head::read(&self.memory, store.at) else { continue };
            // (Some are made for one thing, or a handful, and always full.)
            if head.used == head.count && store.most < head.count && head.count >= 16 {
                told.push(format!("the store title+{:#x} is full: {} of {:#x} bytes", store.found, head.count, head.size));
            }
            store.most = store.most.max(head.used);
            store.head = head;
            if let Some(seen) = &mut store.seen {
                look(&self.memory, &head, seen, frame, at, self.metres, &mut told);
            }
        }
        if self.lines >= LINES {
            return Vec::new();
        }
        self.lines += told.len();
        if self.lines >= LINES {
            told.push("no more lines about what comes and goes".into());
        }
        told
    }

    /// All there is near `at`, and how full every store is.
    pub(super) fn all(&self, at: [f32; 3], held: &dyn Fn(u64) -> Option<Held>) -> Vec<String> {
        let mut told = Vec::new();
        for store in &self.stores {
            let head = &store.head;
            let size = (head.size as usize).min(TOLD);
            let Some(words) = head.words(&self.memory).filter(|_| size >= THING) else { continue };
            let mut near = Vec::new();
            for n in (0..words.len()).filter(|&n| head.taken(words[n])) {
                let mut bytes = vec![0; size];
                if !self.memory.read(head.place(n), &mut bytes) {
                    continue;
                }
                if let Some(thing) = Thing::of(&self.memory, &bytes).filter(|t| t.away(at) <= self.metres) {
                    near.push((n, thing, bytes));
                }
            }
            near.sort_by(|(_, a, _), (_, b, _)| (a.model, a.at.map(f32::to_bits)).cmp(&(b.model, b.at.map(f32::to_bits))));
            for (n, thing, bytes) in near {
                let made = store.seen.as_ref().and_then(|seen| seen.get(n)).map_or(0, |s| s.made);
                // (The scripts' name for it only fits the title's own things.)
                let held = if store.found == OBJECTS { held(head.place(n)) } else { None };
                let held = held.map_or("held by no script".into(), |h| format!("population {}, script {}", h.population, h.script));
                let kind = qword(&bytes, 0).wrapping_sub(self.base as u64);
                let raw = bytes[0x28..].iter().fold(String::new(), |mut all, b| {
                    let _ = write!(all, "{b:02x}");
                    all
                });
                told.push(format!("there: {thing}, {:.1} m, title+{:#x} place {n}, made in {made}, {held}, kind title+{kind:#x}, {raw}", thing.away(at), store.found));
            }
        }
        told.extend(self.stores.iter().map(|s| format!("store: title+{:#x} has {} of {}, {} at most, of {:#x} bytes", s.found, s.head.used, s.head.count, s.most, s.head.size)));
        told
    }
}

/// One frame of a watched store.
fn look(memory: &impl Memory, head: &Head, seen: &mut [Seen], frame: u32, at: [f32; 3], metres: f32, told: &mut Vec<String>) {
    let Some(words) = head.words(memory) else { return };
    for (n, (word, seen)) in words.into_iter().zip(seen).enumerate() {
        let word = if head.taken(word) { word } else { 0 };
        let new = word != seen.word;
        if new {
            if let Some(thing) = seen.near {
                told.push(format!("goes: {thing}, place {n}, made in {}", seen.made));
            }
            *seen = Seen { word, made: frame, near: None };
        }
        if word == 0 {
            continue;
        }
        let every = if frame.wrapping_sub(seen.made) < YOUNG { YOUNG_LOOKS } else { LOOKS };
        if !new && !(n + frame as usize).is_multiple_of(every) {
            continue;
        }
        let near = Thing::read(memory, head.place(n)).filter(|t| t.away(at) <= metres);
        match (seen.near, near) {
            (None, Some(thing)) => told.push(format!("comes: {thing}, place {n}, made in {}", seen.made)),
            (Some(thing), None) => told.push(format!("is far: {thing}, place {n}, made in {}", seen.made)),
            (Some(was), Some(thing)) if was.model != thing.model => told.push(format!("another model: {was} is {thing}, place {n}, made in {}", seen.made)),
            _ => {}
        }
        seen.near = near;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use super::*;

    pub(in super::super) const BASE: usize = 0x1_4000_0000;
    const DATA: usize = 0x5000;

    /// Memory in pieces, by where each begins.
    #[derive(Clone, Default)]
    pub(in super::super) struct Pieces(Rc<RefCell<BTreeMap<u64, Vec<u8>>>>);

    impl Pieces {
        pub(in super::super) fn put(&self, at: u64, bytes: &[u8]) {
            let mut all = self.0.borrow_mut();
            if let Some((from, piece)) = all.range_mut(..=at).next_back()
                && let Some(to) = piece.get_mut((at - from) as usize..(at - from) as usize + bytes.len())
            {
                return to.copy_from_slice(bytes);
            }
            all.insert(at, bytes.to_vec());
        }
        pub(in super::super) fn word(&self, at: u64, word: u64) {
            self.put(at, &word.to_le_bytes());
        }
        pub(in super::super) fn dword(&self, at: u64, word: u32) {
            self.put(at, &word.to_le_bytes());
        }
        /// An empty store of eight places of 0x110 bytes, its head at `at`.
        fn store(&self, at: u64) {
            self.put(at, &[0; 0x38]);
            self.word(at, at + 0x1000);
            self.dword(at + 8, 0x110);
            self.dword(at + 0xC, 8);
            self.word(at + 0x28, at + 0x100);
            self.dword(at + 0x30, 0x1_FFFF);
            self.put(at + 0x100, &[0; 32]);
            self.put(at + 0x1000, &[0; 8 * 0x110]);
        }
        fn thing(&self, store: u64, n: u64, model: u64, times: u32, near: [f32; 3], squares: [i16; 2]) {
            let thing = store + 0x1000 + n * 0x110;
            let description = 0x9000_0000 + model * 0x100;
            self.put(description, &[0; 0x68]);
            self.word(description + MODEL, model);
            self.word(thing, BASE as u64 + 0x100);
            self.word(thing + 0x20, description);
            near.iter().zip(0..).for_each(|(v, i)| self.dword(thing + 0x70 + i * 4, v.to_bits()));
            self.dword(thing + 0x7C, u32::from(squares[0] as u16) | u32::from(squares[1] as u16) << 16);
            self.dword(store + 0x100 + n * 4, 0x1_FFFF | times << 17);
            self.dword(store + 0x10, dword(&self.bytes(store + 0x10, 4), 0) + 1);
        }
        fn gone(&self, store: u64, n: u64) {
            self.dword(store + 0x100 + n * 4, 3);
            self.dword(store + 0x10, dword(&self.bytes(store + 0x10, 4), 0) - 1);
        }
        fn bytes(&self, at: u64, n: usize) -> Vec<u8> {
            let mut to = vec![0; n];
            assert!(self.read(at, &mut to));
            to
        }
    }

    impl Memory for Pieces {
        fn read(&self, from: u64, to: &mut [u8]) -> bool {
            let all = self.0.borrow();
            let Some((at, piece)) = all.range(..=from).next_back() else { return false };
            let from = (from - at) as usize;
            piece.get(from..from + to.len()).is_some_and(|piece| {
                to.copy_from_slice(piece);
                true
            })
        }
    }

    fn things(memory: &Pieces, others: &[(u64, usize)]) -> Vec<Store> {
        others.iter().map(|&(at, found)| Store { at, found, head: Head::read(memory, at).unwrap(), most: 0, seen: Some(vec![Seen::default(); 8]) }).collect()
    }

    #[test]
    fn a_thing_that_comes_and_goes_near_the_place_is_told_with_its_model_and_its_frame() {
        let memory = Pieces::default();
        memory.store(0x10_0000);
        let mut store = things(&memory, &[(0x10_0000, OBJECTS)]).remove(0);
        let mut seen = store.seen.take().unwrap();
        let mut tick = |frame| {
            let mut told = Vec::new();
            look(&memory, &Head::read(&memory, 0x10_0000).unwrap(), &mut seen, frame, [-5362.5, 3485.6, 66.7], 12.0, &mut told);
            told
        };
        assert!(tick(1).is_empty());
        // (-168 and 108 squares of 32 metres.)
        memory.thing(0x10_0000, 2, 0xABCD, 1, [9.0, 26.0, 66.0], [-168, 108]);
        memory.thing(0x10_0000, 3, 0xABCD, 1, [9.0, 26.0, 66.0], [-160, 108]);
        assert_eq!(tick(2), ["comes: 000000000000abcd at -5367.00 3482.00 66.00, place 2, made in 2"]);
        assert!(tick(3).is_empty());
        memory.gone(0x10_0000, 2);
        assert_eq!(tick(4), ["goes: 000000000000abcd at -5367.00 3482.00 66.00, place 2, made in 2"]);
        // Another one in the same place between two frames.
        memory.thing(0x10_0000, 2, 0xABCD, 2, [9.0, 26.0, 66.0], [-168, 108]);
        tick(5);
        memory.gone(0x10_0000, 2);
        memory.thing(0x10_0000, 2, 0x1234, 3, [9.0, 26.0, 66.0], [-168, 108]);
        let told = tick(6);
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(told[0].starts_with("goes: 000000000000abcd") && told[1].starts_with("comes: 0000000000001234"), "{told:?}");
    }

    #[test]
    fn a_thing_put_in_its_place_later_is_told_then() {
        let memory = Pieces::default();
        memory.store(0x10_0000);
        let mut seen = vec![Seen::default(); 8];
        memory.thing(0x10_0000, 0, 7, 1, [0.0; 3], [0, 0]);
        let mut told = Vec::new();
        for frame in 1..=8 {
            if frame == 2 {
                memory.dword(0x10_1000 + 0x7C, 10);
            }
            look(&memory, &Head::read(&memory, 0x10_0000).unwrap(), &mut seen, frame, [320.0, 0.0, 0.0], 5.0, &mut told);
        }
        assert_eq!(told, ["comes: 0000000000000007 at 320.00 0.00 0.00, place 0, made in 1"]);
    }

    #[test]
    fn stores_are_found_by_what_the_data_points_to_and_holds_and_by_their_words() {
        let memory = Pieces::default();
        let data = (BASE + DATA) as u64;
        memory.put(data, &vec![0; 0x3_0000]);
        memory.store(0x10_0000);
        memory.thing(0x10_0000, 1, 7, 1, [0.0; 3], [0, 0]);
        // One whose words say something else than its count, and one with no words at all.
        memory.store(0x20_0000);
        memory.dword(0x20_0000 + 0xC, 8);
        memory.dword(0x20_0000 + 0x10, 8);
        memory.store(0x30_0000);
        memory.word(0x30_0000 + 0x28, 0x66_0000);
        memory.word(data + 0x40, 0x10_0000);
        memory.word(data + 0x80, 0x10_0000);
        memory.word(data + 0x48, 0x20_0000);
        memory.word(data + 0x50, 0x30_0000);
        memory.word(data + 0x58, 0x77_0000);
        // A head in the data, over the end of a piece.
        memory.store(0x40_0000);
        let inline = data + 0xFFF0;
        memory.put(inline, &memory.bytes(0x40_0000, HEAD));
        let found = stores(&memory, BASE, &[(DATA, 0x3_0000)]);
        // (0x20_0000 passes: with so few places the count may be out by eight.)
        assert_eq!(found, [(0x10_0000, DATA + 0x40), (0x20_0000, DATA + 0x48), (inline, DATA + 0xFFF0)]);
    }

    #[test]
    fn a_head_that_cannot_be_is_none() {
        let memory = Pieces::default();
        memory.store(0x10_0000);
        let good = memory.bytes(0x10_0000, HEAD);
        assert_eq!(Head::of(&good), Some(Head { places: 0x10_1000, size: 0x110, count: 8, used: 0, words: 0x10_0100, mask: 0x1_FFFF }));
        for (at, value) in [(0x0, 1u32), (0x8, 0), (0x8, 0x111), (0xC, 0), (0xC, 0x4_0000), (0x10, 9), (0x28, 0x10_0101), (0x30, 0x1_FFFE), (0x30, 0x7F)] {
            let mut bad = good.clone();
            bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert_eq!(Head::of(&bad), None, "{at:#x} = {value:#x}");
        }
    }
}
