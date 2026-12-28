//! What the title knows of a model, and since when: for a thing of which not one is made, while all others around it are.
//!
//! `LARP_SCENE_THINGS_MODEL=<number>[,<number>...]` beside `LARP_SCENE_THINGS` (whose lines name the models by these numbers, 16 digits) says on the
//! log whenever it changes, for each of them:
//!
//! - whether the title's list of models has it. It comes there with the file that describes it, before anything can be made of it;
//! - whether the title has set it aside there: it knows such a model and yet says to nearly all who look it up that there is none;
//! - whether its own file is in memory;
//! - which other model it waits for, and what the title noted when it asked for that one: the name, how, and whether it was there. A model is set aside
//!   while it has an addition of one kind that names another model, until that one is there. The other one is then watched as well;
//! - the file that describes it, by its number: whether the title calls it loaded, with all in it in its place, and what the title notes of a file it was
//!   asked for: how far it is, how many use it, how many files need it. The other model comes there with this file and in no other way;
//! - what the title's list of requests has of it: how many want it, by which file, and whether it was there;
//! - the first bytes of its description.
//!
//! With these models named it also says how many models are set aside whenever that changes, and at each shot which, with those they wait for, and the head
//! of the list of requests.
//!
//! `LARP_SCENE_THINGS_ASK=1` besides asks the title for these models from the first frame on, as its scripts do (REQUEST_MODEL), and keeps them. If a
//! thing that is missing in some starts is then there in all, its model came too late in the others; if not, the model is not what it waits for.
//!
//! Where the list is and how it is laid out, and what the two natives take, is from VISE by letilav0 (https://github.com/letilav0/vise, MIT;
//! docs/re-deep, wardrobe-ped-models, player-swap-and-mods and cam-hud-streaming). No code of it is used. The models set aside and what they
//! wait for were found in the title's own code (title+0xBF810, 0x5247960, 0x6E2EB0), and so was the list of requests (0x258D130, 0x9DB4C0).

use super::things::{MODEL, Memory, address, dword, qword};

/// The title's list of models (build 1.0.2.1): the address of its places, +8 the size of one.
const PLACES: usize = 0x76D_5C98;
/// By their numbers they stand in groups: +4 how many, and from +0 on every so many bytes one: +0xC its count, +0x10 its numbers, +0x20 their places,
/// and +0x2C how many are set aside, +0x30 their places.
const GROUPS: usize = 0x76D_5CD0;
const GROUP: usize = 0x58;
/// The bits of a number that say the place. (What is above them may say which file describes the model.)
const PLACE: u32 = 0x3F_FFFF;
/// In a description: the number its file is streamed by.
const STREAMED: u64 = 0x5C;
/// Bit 3 of it is asked before the title says that a model somebody waits for is there.
const FLAGS: u64 = 0x84;
/// In the addition that sets a model aside: the model it names, and what is noted of the asking: the name again, +8 how, +9 whether it was there.
const NAMES: u64 = 0x38;
const ASKED: u64 = 0x48;
/// The title's list of requests, behind where it streams from: two tables, the second one for the models others wait for. +0 how many blocks a table has,
/// a power of two, +4 how many entries, +8 where. A block has the marks of so many entries, then the entries. An entry stands in the block its name says
/// (from the eighth bit on) or, if that was full, in one of the next; its mark is the name's first seven bits.
const REQUESTS: u64 = 0x1_6960;
const REQUESTS_HEAD: usize = 0x28;
const SECOND: u64 = 0x10;
const BLOCK: usize = 0x210;
const MARKS: usize = 0x10;
const ENTRY: usize = 0x20;
/// So much of a description is told.
const TOLD: usize = 0x100;
/// Every so many frames all models that are set aside are counted.
const LOOKS: u32 = 64;
/// Frames until a model that is not there is asked for again.
const AGAIN: u32 = 30;

/// What the title's list has of a model.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Described {
    /// Where it is described.
    at: u64,
    /// The title's number for its place.
    number: u32,
    aside: bool,
    /// The number its file is streamed by.
    streamed: u32,
    /// The bit in [`FLAGS`].
    flag: bool,
}

fn description(memory: &impl Memory, base: usize, model: u64) -> Option<Described> {
    let groups = u64::from(dword(&bytes::<8>(memory, (base + GROUPS) as u64)?, 4));
    if !(1..=1 << 20).contains(&groups) {
        return None;
    }
    let group: [u8; 0x38] = bytes(memory, (base + GROUPS) as u64 + model % groups * GROUP as u64)?;
    let (count, numbers, places) = (dword(&group, 0xC) as usize, qword(&group, 0x10), qword(&group, 0x20));
    if !(1..=1 << 16).contains(&count) {
        return None;
    }
    let mut all = vec![0; count * 8];
    let n = memory.read(numbers, &mut all).then(|| all.chunks_exact(8).position(|n| qword(n, 0) == model))??;
    let number = dword(&bytes::<4>(memory, places + n as u64 * 4)?, 0);
    let list: [u8; 12] = bytes(memory, (base + PLACES) as u64)?;
    let at = memory.word(qword(&list, 0) + u64::from(number & PLACE) * u64::from(dword(&list, 8)))?;
    if !address(at) || memory.word(at + MODEL) != Some(model) {
        return None;
    }
    let mut aside = vec![0; if dword(&group, 0x2C) <= 1 << 16 { dword(&group, 0x2C) as usize * 4 } else { 0 }];
    let aside = memory.read(qword(&group, 0x30), &mut aside) && aside.chunks_exact(4).any(|place| dword(place, 0) & PLACE == number & PLACE);
    Some(Described { at, number, aside, streamed: dword(&bytes::<4>(memory, at + STREAMED)?, 0), flag: bytes::<1>(memory, at + FLAGS)?[0] & 8 != 0 })
}

/// What a model waits for, out of its addition.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Waits {
    model: u64,
    asked: u64,
    how: u8,
    there: u8,
}

impl Waits {
    fn read(memory: &impl Memory, addition: u64) -> Option<Waits> {
        let noted: [u8; 16] = bytes(memory, addition + ASKED)?;
        Some(Waits { model: memory.word(addition + NAMES)?, asked: qword(&noted, 0), how: noted[8], there: noted[9] })
    }
}

impl std::fmt::Display for Waits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.model, self.asked) {
            (0, _) => write!(f, "waits for none"),
            (model, 0) => write!(f, "waits for {model:016x}, not asked for yet"),
            (model, asked) => write!(f, "waits for {model:016x}, asked for {asked:016x} ({}, there {})", self.how, self.there),
        }
    }
}

/// What the title's list of requests has of a model.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Request {
    /// How many want it.
    users: u32,
    /// The file it was asked for by, as the title holds it.
    file: u32,
    place: u32,
    how: u16,
    kind: u8,
    there: u8,
}

impl Request {
    fn find(memory: &impl Memory, streams: u64, model: u64) -> Option<Request> {
        /// Nothing is there, and nothing was.
        const EMPTY: u8 = 0x80;
        let table: [u8; 0x10] = bytes(memory, streams + REQUESTS + SECOND)?;
        let (blocks, at) = (dword(&table, 0), qword(&table, 8));
        if !blocks.is_power_of_two() || !address(at) {
            return None;
        }
        for n in 0..blocks.min(1 << 12) {
            let block: [u8; BLOCK] = bytes(memory, at + u64::from((model as u32 >> 7).wrapping_add(n) & (blocks - 1)) * BLOCK as u64)?;
            let (marks, entries) = block.split_at(MARKS);
            let of = |(entry, mark): &(&[u8], &u8)| **mark == model as u8 & 0x7F && qword(entry, 0) == model;
            if let Some((entry, _)) = entries.chunks_exact(ENTRY).zip(marks).find(of) {
                let how = u16::from_le_bytes([entry[0x1C], entry[0x1D]]);
                return Some(Request { users: dword(entry, 8), file: dword(entry, 0xC), place: dword(entry, 0x14), how, kind: entry[0x1E], there: entry[0x1F] });
            }
            if marks.contains(&EMPTY) {
                break;
            }
        }
        None
    }
}

impl std::fmt::Display for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Request { users, file, place, how, kind, there } = self;
        write!(f, "wanted by {users} (file {file:#x}, place {place:#x}, how {how}, kind {kind}, there {there})")
    }
}

/// The file that describes a model.
#[derive(Debug, Clone)]
pub(super) struct File {
    pub(super) number: u32,
    pub(super) loaded: bool,
    /// How far it is, and all the title notes of it. Nothing: it was not asked for.
    pub(super) entry: Option<(u16, String)>,
}

/// (How many use it changes without end.)
impl PartialEq for File {
    fn eq(&self, other: &File) -> bool {
        let of = |file: &File| (file.number, file.loaded, file.entry.as_ref().map(|entry| entry.0));
        of(self) == of(other)
    }
}

/// Where the models are described that are set aside.
fn set_aside(memory: &impl Memory, base: usize) -> Option<Vec<u64>> {
    let groups = dword(&bytes::<8>(memory, (base + GROUPS) as u64)?, 4) as usize;
    let list: [u8; 12] = bytes(memory, (base + PLACES) as u64)?;
    let mut all = vec![0; if (1..=1 << 20).contains(&groups) { groups * GROUP + 8 } else { return None }];
    // (The last group ends eight bytes behind the last whole [`GROUP`].)
    if !memory.read((base + GROUPS) as u64, &mut all) {
        return None;
    }
    let mut found = Vec::new();
    for group in all.chunks(GROUP).filter(|g| g.len() == GROUP) {
        let count = dword(group, 0x2C) as usize;
        let mut places = vec![0; if count <= 1 << 16 { count * 4 } else { 0 }];
        if count == 0 || !memory.read(qword(group, 0x30), &mut places) {
            continue;
        }
        let described = |place: &[u8]| memory.word(qword(&list, 0) + u64::from(dword(place, 0) & PLACE) * u64::from(dword(&list, 8)));
        found.extend(places.chunks_exact(4).filter_map(described).filter(|&at| address(at)));
    }
    Some(found)
}

fn bytes<const N: usize>(memory: &impl Memory, from: u64) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    memory.read(from, &mut bytes).then_some(bytes)
}

/// What the log said last of a model.
#[derive(Debug, Clone, PartialEq)]
struct Known {
    described: Option<Described>,
    /// Its file is in memory; `None`: the title cannot be asked.
    there: Option<bool>,
    waits: Option<Waits>,
    file: Option<File>,
    request: Option<Request>,
}

impl Known {
    /// What is known of it beside its description.
    fn beside(&self) -> String {
        let file = self.file.as_ref().map_or(String::new(), |File { number, loaded, entry }| {
            let entry = entry.as_ref().map_or("no entry", |entry| &entry.1);
            format!(", its describing file {number:#x} {}loaded ({entry})", if *loaded { "" } else { "not " })
        });
        file + &self.request.map_or(String::new(), |request| format!(", {request}"))
    }
}

struct Wanted {
    model: u64,
    known: Option<Known>,
    asked: Option<u32>,
}

pub(super) struct Models {
    base: usize,
    wanted: Vec<Wanted>,
    ask: bool,
    /// How many are set aside.
    aside: Option<usize>,
}

/// What the title says and does about models.
pub(super) trait Title {
    /// The file streamed by this number is in memory.
    fn there(&self, streamed: u32) -> Option<bool>;
    /// The addition that sets the model aside that is described there.
    fn addition(&self, described: u64) -> Option<u64>;
    /// The file that describes the model of this name.
    fn described_by(&self, model: u64) -> Option<File>;
    /// Where the title has what it streams from.
    fn streams(&self) -> Option<u64>;
    fn ask_for(&self, model: u64);
}

/// The numbers `LARP_SCENE_THINGS_MODEL` names.
pub(super) fn numbers(text: &str) -> Vec<u64> {
    text.split(',').filter_map(|n| u64::from_str_radix(n.trim().trim_start_matches("0x"), 16).ok()).filter(|&n| n != 0).collect()
}

impl Models {
    pub(super) fn new(base: usize, models: &[u64], ask: bool) -> Models {
        Models { base, wanted: models.iter().map(|&model| Wanted { model, known: None, asked: None }).collect(), ask, aside: None }
    }

    /// One frame, on the title's script thread. `all`: what is known is told also where nothing has changed. Gives the lines for the log.
    pub(super) fn tick(&mut self, memory: &impl Memory, frame: u32, title: &impl Title, all: bool) -> Vec<String> {
        let mut told = Vec::new();
        let mut waited_for = Vec::new();
        let streams = title.streams();
        for wanted in &mut self.wanted {
            let model = wanted.model;
            let described = description(memory, self.base, model);
            let waits = described.and_then(|d| title.addition(d.at)).and_then(|addition| Waits::read(memory, addition));
            let request = streams.and_then(|streams| Request::find(memory, streams, model));
            let known = Known { described, there: described.and_then(|d| title.there(d.streamed)), waits, file: title.described_by(model), request };
            waited_for.extend(waits.map(|w| w.model).filter(|&model| model != 0));
            if all || wanted.known.as_ref() != Some(&known) {
                told.push(match described {
                    None => format!("model {model:016x}: not in the title's list{}", known.beside()),
                    Some(Described { at, number, aside, streamed, flag }) => {
                        let file = known.there.map_or("not known", |there| if there { "in memory" } else { "not in memory" });
                        let aside = if aside { ", set aside" } else { "" };
                        let waits = waits.map_or(String::new(), |waits| format!(", {waits}")) + &known.beside();
                        let flag = u8::from(flag);
                        let raw = bytes::<TOLD>(memory, at).iter().flatten().fold(String::new(), |all, b| all + &format!("{b:02x}"));
                        format!("model {model:016x}: in the title's list as {number:#x}{aside}, its file {file}, streamed as {streamed:#x}, flag {flag}{waits}, {raw}")
                    }
                });
            }
            let there = known.there;
            wanted.known = Some(known);
            let due = wanted.asked.is_none_or(|asked| there == Some(false) && frame.wrapping_sub(asked) >= AGAIN);
            if self.ask && described.is_some() && due {
                title.ask_for(model);
                told.push(format!("model {model:016x}: asked for{}", if wanted.asked.is_some() { " again" } else { "" }));
                wanted.asked = Some(frame);
            }
        }
        for model in waited_for {
            if !self.wanted.iter().any(|w| w.model == model) {
                self.wanted.push(Wanted { model, known: None, asked: None });
            }
        }
        if (all || frame.is_multiple_of(LOOKS))
            && let Some(aside) = set_aside(memory, self.base)
        {
            if all || self.aside != Some(aside.len()) {
                told.push(format!("models set aside: {}", aside.len()));
            }
            self.aside = Some(aside.len());
            if all && let Some(head) = streams.and_then(|streams| bytes::<REQUESTS_HEAD>(memory, streams + REQUESTS)) {
                told.push(format!("requests: {}", head.iter().fold(String::new(), |all, b| all + &format!("{b:02x}"))));
            }
            for at in aside.into_iter().filter(|_| all) {
                let waits = title.addition(at).and_then(|addition| Waits::read(memory, addition));
                told.push(format!("aside: {:016x}{}", memory.word(at + MODEL).unwrap_or(0), waits.map_or(String::new(), |waits| format!(" {waits}"))));
            }
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::super::things::tests::{BASE, Pieces};
    use super::*;

    const NIGHTSTAND: u64 = 0xE9C7_9B99_3E71_11F0;

    /// A list of seven groups in which the nightstand is the second of three in its own, at place 5, without a description yet.
    fn list(memory: &Pieces) {
        let (places, groups) = ((BASE + PLACES) as u64, (BASE + GROUPS) as u64);
        memory.put(places, &[0; 0x400]);
        memory.word(places, 0x50_0000);
        memory.dword(places + 8, 16);
        memory.put(0x50_0000, &[0; 16 * 8]);
        memory.dword(groups + 4, 7);
        let group = groups + NIGHTSTAND % 7 * GROUP as u64;
        memory.dword(group + 0xC, 3);
        memory.word(group + 0x10, 0x51_0000);
        memory.word(group + 0x20, 0x52_0000);
        memory.put(0x51_0000, &[1u64, NIGHTSTAND, 2].map(u64::to_le_bytes).concat());
        // (Above the place's bits stands something else.)
        memory.put(0x52_0000, &[3u32, 5 | 0x40_0000, 4].map(u32::to_le_bytes).concat());
        memory.put(0x60_0000, &[0; TOLD]);
        memory.word(0x60_0000 + MODEL, NIGHTSTAND);
        memory.dword(0x60_0000 + STREAMED, 0x1234);
        memory.word(group + 0x30, 0x53_0000);
        memory.put(0x53_0000, &[3u32, 5].map(u32::to_le_bytes).concat());
    }

    #[derive(Default)]
    struct Fake {
        there: Cell<bool>,
        addition: Cell<Option<u64>>,
        file: RefCell<Option<File>>,
        streams: Cell<Option<u64>>,
        asked: RefCell<Vec<u64>>,
    }

    impl Title for Fake {
        fn there(&self, streamed: u32) -> Option<bool> {
            assert_eq!(streamed, 0x1234);
            Some(self.there.get())
        }
        fn addition(&self, described: u64) -> Option<u64> {
            self.addition.get().filter(|_| described == 0x60_0000)
        }
        fn described_by(&self, model: u64) -> Option<File> {
            self.file.borrow().clone().filter(|_| model == 0xDEAD)
        }
        fn streams(&self) -> Option<u64> {
            self.streams.get()
        }
        fn ask_for(&self, model: u64) {
            self.asked.borrow_mut().push(model);
        }
    }

    #[test]
    fn a_model_is_told_when_the_title_describes_it_and_when_its_file_comes() {
        let (memory, title) = (Pieces::default(), Fake::default());
        list(&memory);
        let mut models = Models::new(BASE, &[NIGHTSTAND], false);
        let mut tick = |frame, all| models.tick(&memory, frame, &title, all);
        assert_eq!(tick(1, false), ["model e9c79b993e7111f0: not in the title's list"]);
        assert!(tick(2, false).is_empty());
        memory.word(0x50_0000 + 5 * 16, 0x60_0000);
        let told = tick(3, false);
        assert!(told.len() == 1 && told[0].starts_with("model e9c79b993e7111f0: in the title's list as 0x400005, its file not in memory, streamed as 0x1234, flag 0, 00"), "{told:?}");
        title.there.set(true);
        assert!(tick(4, false)[0].contains("its file in memory"));
        assert!(tick(5, false).is_empty());
        assert_eq!(tick(6, true).len(), 2, "the model, and how many are set aside");
        assert!(title.asked.borrow().is_empty());
    }

    #[test]
    fn a_model_is_asked_for_once_it_is_described_and_again_while_it_does_not_come() {
        let (memory, title) = (Pieces::default(), Fake::default());
        list(&memory);
        let mut models = Models::new(BASE, &[NIGHTSTAND], true);
        let mut asked = |frames: std::ops::Range<u32>| {
            frames.for_each(|frame| drop(models.tick(&memory, frame, &title, false)));
            title.asked.take().len()
        };
        assert_eq!(asked(0..10), 0);
        memory.word(0x50_0000 + 5 * 16, 0x60_0000);
        assert_eq!(asked(10..40), 1);
        assert_eq!(asked(40..70), 1);
        title.there.set(true);
        assert_eq!(asked(70..300), 0);
        // The title has given it up.
        title.there.set(false);
        assert_eq!(asked(300..301), 1);
    }

    #[test]
    fn a_model_that_is_set_aside_is_told_so() {
        let (memory, title) = (Pieces::default(), Fake::default());
        list(&memory);
        memory.word(0x50_0000 + 5 * 16, 0x60_0000);
        let mut models = Models::new(BASE, &[NIGHTSTAND], false);
        let aside = (BASE + GROUPS) as u64 + NIGHTSTAND % 7 * GROUP as u64 + 0x2C;
        assert!(models.tick(&memory, 1, &title, false)[0].contains("as 0x400005, its file"));
        memory.dword(aside, 1);
        assert!(models.tick(&memory, 2, &title, false).is_empty(), "another place is");
        memory.dword(aside, 2);
        assert!(models.tick(&memory, 3, &title, false)[0].contains("as 0x400005, set aside, its file"));
    }

    #[test]
    fn the_model_that_one_waits_for_is_told_and_watched_too() {
        let (memory, title) = (Pieces::default(), Fake::default());
        list(&memory);
        memory.word(0x50_0000 + 5 * 16, 0x60_0000);
        memory.put(0x54_0000, &[0; 0x60]);
        memory.word(0x54_0000 + NAMES, 0xDEAD);
        title.addition.set(Some(0x54_0000));
        let mut models = Models::new(BASE, &[NIGHTSTAND], false);
        assert!(models.tick(&memory, 1, &title, false)[0].contains("flag 0, waits for 000000000000dead, not asked for yet, 00"));
        assert_eq!(models.tick(&memory, 2, &title, false), ["model 000000000000dead: not in the title's list"]);
        memory.word(0x54_0000 + ASKED, 0xDEAD);
        memory.put(0x54_0000 + ASKED + 8, &[0, 1]);
        let told = models.tick(&memory, 3, &title, false);
        assert!(told.len() == 1 && told[0].contains("waits for 000000000000dead, asked for 000000000000dead (0, there 1), 00"), "{told:?}");
    }

    #[test]
    fn the_file_and_the_request_of_a_model_that_never_comes_are_told() {
        let (memory, title) = (Pieces::default(), Fake::default());
        list(&memory);
        let (streams, blocks) = (0x70_0000, 0x80_0000);
        title.streams.set(Some(streams));
        let table = streams + REQUESTS + SECOND;
        memory.put(streams + REQUESTS, &[0; REQUESTS_HEAD]);
        // Four blocks, the second of which (0xDEAD >> 7 is 0x1BD) is full: it stands in the one after that, behind another with the same mark.
        memory.dword(table, 4);
        memory.word(table + 8, blocks);
        memory.put(blocks, &[0x80; 4 * BLOCK]);
        memory.put(blocks + BLOCK as u64, &[0; BLOCK]);
        let mut models = Models::new(BASE, &[0xDEAD], false);
        assert_eq!(models.tick(&memory, 1, &title, false), ["model 000000000000dead: not in the title's list"]);
        let file = |users: u32, state| Some(File { number: 0x77, loaded: false, entry: Some((state, format!("state {state}, {users} users"))) });
        *title.file.borrow_mut() = file(1, 2);
        let next = blocks + 2 * BLOCK as u64;
        memory.put(next, &[0x2D, 0x2D]);
        let entry = next + (MARKS + ENTRY) as u64;
        memory.word(entry, 0xDEAD);
        memory.dword(entry + 8, 1);
        memory.dword(entry + 0xC, 0x1000_0077);
        memory.dword(entry + 0x14, PLACE);
        memory.put(entry + 0x1C, &[2, 0, 0, 0]);
        let told = models.tick(&memory, 2, &title, false);
        assert_eq!(told, ["model 000000000000dead: not in the title's list, its describing file 0x77 not loaded (state 2, 1 users), wanted by 1 (file 0x10000077, place 0x3fffff, how 2, kind 0, there 0)"]);
        // (Another user is not worth a line, the next step is.)
        *title.file.borrow_mut() = file(2, 2);
        assert!(models.tick(&memory, 3, &title, false).is_empty());
        *title.file.borrow_mut() = file(2, 4);
        assert!(models.tick(&memory, 4, &title, false)[0].contains("(state 4, 2 users)"));
        let told = models.tick(&memory, 40, &title, true);
        assert!(told.iter().any(|line| line.starts_with("requests: 0000") && line.len() == 10 + 2 * REQUESTS_HEAD), "{told:?}");
    }

    #[test]
    fn all_that_are_set_aside_are_counted_and_named_at_a_shot() {
        let (memory, title) = (Pieces::default(), Fake::default());
        list(&memory);
        memory.word(0x50_0000 + 5 * 16, 0x60_0000);
        let mut models = Models::new(BASE, &[], false);
        assert_eq!(models.tick(&memory, LOOKS, &title, false), ["models set aside: 0"]);
        memory.dword((BASE + GROUPS) as u64 + NIGHTSTAND % 7 * GROUP as u64 + 0x2C, 2);
        assert!(models.tick(&memory, LOOKS + 1, &title, false).is_empty());
        // (Place 3 has no model.)
        assert_eq!(models.tick(&memory, 2 * LOOKS, &title, false), ["models set aside: 1"]);
        assert!(models.tick(&memory, 3 * LOOKS, &title, false).is_empty());
        assert_eq!(models.tick(&memory, 200, &title, true), ["models set aside: 1", "aside: e9c79b993e7111f0"]);
    }

    #[test]
    fn a_list_that_is_not_as_expected_has_nothing() {
        let memory = Pieces::default();
        assert_eq!(description(&memory, BASE, NIGHTSTAND), None);
        list(&memory);
        memory.word(0x50_0000 + 5 * 16, 0x60_0000);
        assert_eq!(description(&memory, BASE, NIGHTSTAND), Some(Described { at: 0x60_0000, number: 0x40_0005, aside: false, streamed: 0x1234, flag: false }));
        assert_eq!(description(&memory, BASE, NIGHTSTAND + 7), None, "another number of the same group");
        memory.word(0x60_0000 + MODEL, 1);
        assert_eq!(description(&memory, BASE, NIGHTSTAND), None, "its place has another model by now");
        memory.dword((BASE + GROUPS) as u64 + 4, 0);
        assert_eq!(description(&memory, BASE, NIGHTSTAND), None);
    }

    #[test]
    fn the_models_are_named_as_the_log_names_them() {
        assert_eq!(numbers("e9c79b993e7111f0, 0x984A14C449F3CDB2,,nothing"), [NIGHTSTAND, 0x984A_14C4_49F3_CDB2]);
        assert!(numbers("").is_empty());
    }
}
