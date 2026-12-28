//! What the title knows of a model, and since when: for a thing of which not one is made, while all others around it are.
//!
//! `LARP_SCENE_THINGS_MODEL=<number>[,<number>...]` beside `LARP_SCENE_THINGS` (whose lines name the models by these numbers, 16 digits) says on the
//! log whenever it changes, for each of them:
//!
//! - whether the title's list of models has it. It comes there with the file that describes it, before anything can be made of it;
//! - whether the title has set it aside there: it knows such a model and yet says to nearly all who look it up that there is none;
//! - whether its own file is in memory;
//! - the first bytes of its description.
//!
//! `LARP_SCENE_THINGS_ASK=1` besides asks the title for these models from the first frame on, as its scripts do (REQUEST_MODEL), and keeps them. If a
//! thing that is missing in some starts is then there in all, its model came too late in the others; if not, the model is not what it waits for.
//!
//! Where the list is and how it is laid out, and what the two natives take, is from VISE by letilav0 (https://github.com/letilav0/vise, MIT;
//! docs/re-deep, wardrobe-ped-models, player-swap-and-mods and cam-hud-streaming). No code of it is used. The models set aside were found in the title's
//! look-up (title+0xBF810).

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
/// So much of a description is told.
const TOLD: usize = 0x100;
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
    Some(Described { at, number, aside, streamed: dword(&bytes::<4>(memory, at + STREAMED)?, 0) })
}

fn bytes<const N: usize>(memory: &impl Memory, from: u64) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    memory.read(from, &mut bytes).then_some(bytes)
}

/// What the log said last of a model.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Known {
    described: Option<Described>,
    /// Its file is in memory; `None`: the title cannot be asked.
    there: Option<bool>,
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
}

/// What the title says and does about models.
pub(super) trait Title {
    /// The file streamed by this number is in memory.
    fn there(&self, streamed: u32) -> Option<bool>;
    fn ask_for(&self, model: u64);
}

/// The numbers `LARP_SCENE_THINGS_MODEL` names.
pub(super) fn numbers(text: &str) -> Vec<u64> {
    text.split(',').filter_map(|n| u64::from_str_radix(n.trim().trim_start_matches("0x"), 16).ok()).filter(|&n| n != 0).collect()
}

impl Models {
    pub(super) fn new(base: usize, models: &[u64], ask: bool) -> Models {
        Models { base, wanted: models.iter().map(|&model| Wanted { model, known: None, asked: None }).collect(), ask }
    }

    /// One frame, on the title's script thread. `all`: what is known is told also where nothing has changed. Gives the lines for the log.
    pub(super) fn tick(&mut self, memory: &impl Memory, frame: u32, title: &impl Title, all: bool) -> Vec<String> {
        let mut told = Vec::new();
        for wanted in &mut self.wanted {
            let model = wanted.model;
            let described = description(memory, self.base, model);
            let known = Known { described, there: described.and_then(|d| title.there(d.streamed)) };
            if all || wanted.known != Some(known) {
                wanted.known = Some(known);
                told.push(match described {
                    None => format!("model {model:016x}: not in the title's list"),
                    Some(Described { at, number, aside, streamed }) => {
                        let file = known.there.map_or("not known", |there| if there { "in memory" } else { "not in memory" });
                        let aside = if aside { ", set aside" } else { "" };
                        let raw = bytes::<TOLD>(memory, at).iter().flatten().fold(String::new(), |all, b| all + &format!("{b:02x}"));
                        format!("model {model:016x}: in the title's list as {number:#x}{aside}, its file {file}, streamed as {streamed:#x}, {raw}")
                    }
                });
            }
            let due = wanted.asked.is_none_or(|asked| known.there == Some(false) && frame.wrapping_sub(asked) >= AGAIN);
            if self.ask && described.is_some() && due {
                title.ask_for(model);
                told.push(format!("model {model:016x}: asked for{}", if wanted.asked.is_some() { " again" } else { "" }));
                wanted.asked = Some(frame);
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
        asked: RefCell<Vec<u64>>,
    }

    impl Title for Fake {
        fn there(&self, streamed: u32) -> Option<bool> {
            assert_eq!(streamed, 0x1234);
            Some(self.there.get())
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
        assert!(told.len() == 1 && told[0].starts_with("model e9c79b993e7111f0: in the title's list as 0x400005, its file not in memory, streamed as 0x1234, 00"), "{told:?}");
        title.there.set(true);
        assert!(tick(4, false)[0].contains("its file in memory"));
        assert!(tick(5, false).is_empty());
        assert_eq!(tick(6, true).len(), 1);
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
    fn a_list_that_is_not_as_expected_has_nothing() {
        let memory = Pieces::default();
        assert_eq!(description(&memory, BASE, NIGHTSTAND), None);
        list(&memory);
        memory.word(0x50_0000 + 5 * 16, 0x60_0000);
        assert_eq!(description(&memory, BASE, NIGHTSTAND), Some(Described { at: 0x60_0000, number: 0x40_0005, aside: false, streamed: 0x1234 }));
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
