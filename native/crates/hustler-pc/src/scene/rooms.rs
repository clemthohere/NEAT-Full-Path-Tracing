//! How far the title is with each room around a place: for things of a room that never come.
//!
//! With `LARP_SCENE_THINGS` the log also says of every room of the title's (a motel has one for each door) within [`METRES`] of the scene's place when
//! its state changes: from 0, nothing, to 4, all there. IS_INTERIOR_READY says yes above 3. Beside the lines of `things.rs` and `models.rs` that tells
//! whether a room was filled before the title knew a model that belongs in it.
//!
//! Where the title keeps its rooms and what in one is its place, its state and its name is from VISE by letilav0
//! (https://github.com/letilav0/vise, MIT; docs/re-deep/interiors-props-timecycles). No code of it is used.

use super::things::{Head, Memory, address, dword, qword};

/// Where the title has the address of its store for rooms (build 1.0.2.1).
const ROOMS: usize = 0x9E5_76C8;
/// In a room: where it is in the world, its state, and the number of what it is made from.
const AT: usize = 0x20;
const STATE: usize = 0xC1;
const NAME: usize = 0x110;
/// As much of one as that takes.
const ROOM: usize = NAME + 8;
const METRES: f32 = 40.0;
/// Every so many frames all rooms are looked through for those that are near.
const LOOKS: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Room {
    /// Its place in the store.
    n: usize,
    word: u32,
    from: u64,
    name: u64,
    at: [f32; 3],
    state: u8,
}

impl std::fmt::Display for Room {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "interior {} ({:016x}) at {:.1} {:.1} {:.1}", self.n, self.name, self.at[0], self.at[1], self.at[2])
    }
}

pub(super) struct Rooms {
    base: usize,
    near: Vec<Room>,
    looked: Option<u32>,
}

impl Rooms {
    pub(super) fn new(base: usize) -> Rooms {
        Rooms { base, near: Vec::new(), looked: None }
    }

    /// One frame; `at` is the place that is looked at. Gives the lines for the log.
    pub(super) fn tick(&mut self, memory: &impl Memory, frame: u32, at: [f32; 3]) -> Vec<String> {
        let mut told = Vec::new();
        for room in &mut self.near {
            let mut state = [0];
            if memory.read(room.from + STATE as u64, &mut state) && state[0] != room.state {
                told.push(format!("{room}: state {} is {}", room.state, state[0]));
                room.state = state[0];
            }
        }
        if self.looked.is_some_and(|looked| frame.wrapping_sub(looked) < LOOKS) {
            return told;
        }
        self.looked = Some(frame);
        let near = self.around(memory, at);
        for gone in self.near.iter().filter(|was| !near.iter().any(|is| (is.n, is.word) == (was.n, was.word))) {
            told.push(format!("{gone}: far or gone, state {}", gone.state));
        }
        for new in near.iter().filter(|is| !self.near.iter().any(|was| (is.n, is.word) == (was.n, was.word))) {
            told.push(format!("{new}: state {}", new.state));
        }
        self.near = near;
        told
    }

    fn around(&self, memory: &impl Memory, at: [f32; 3]) -> Vec<Room> {
        let store = memory.word((self.base + ROOMS) as u64).filter(|&store| address(store)).and_then(|store| Head::read(memory, store));
        let Some(head) = store.filter(|head| head.size as usize >= ROOM) else { return Vec::new() };
        let words = head.words(memory).unwrap_or_default();
        let taken = words.into_iter().enumerate().filter(|&(_, word)| head.taken(word));
        taken
            .filter_map(|(n, word)| {
                let (from, mut bytes) = (head.place(n), [0; ROOM]);
                let there = memory.read(from, &mut bytes).then(|| [0, 4, 8].map(|i| f32::from_bits(dword(&bytes, AT + i))))?;
                let away = (0..3).map(|i| (there[i] - at[i]).powi(2)).sum::<f32>().sqrt();
                (away <= METRES).then(|| Room { n, word, from, name: qword(&bytes, NAME), at: there, state: bytes[STATE] })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::things::tests::{BASE, Pieces};
    use super::*;

    const HEAD: u64 = 0x70_0000;
    const MOTEL: [f32; 3] = [-5362.5, 3485.6, 66.7];

    /// A store of four rooms, of which one is at the motel and one far away.
    fn rooms() -> Pieces {
        let memory = Pieces::default();
        memory.put((BASE + ROOMS) as u64, &HEAD.to_le_bytes());
        memory.put(HEAD, &[0; 0x38]);
        memory.word(HEAD, HEAD + 0x1000);
        memory.dword(HEAD + 8, 0x200);
        memory.dword(HEAD + 0xC, 4);
        memory.dword(HEAD + 0x10, 2);
        memory.word(HEAD + 0x28, HEAD + 0x100);
        memory.dword(HEAD + 0x30, 0xFFFF);
        memory.put(HEAD + 0x100, &[0x1_FFFFu32, 2, 0x1_FFFF, 3].map(u32::to_le_bytes).concat());
        memory.put(HEAD + 0x1000, &[0; 4 * 0x200]);
        for (n, x) in [(0, 900.0), (2, MOTEL[0] + 6.0)] {
            let room = HEAD + 0x1000 + n * 0x200;
            [x, MOTEL[1], MOTEL[2]].iter().zip(0..).for_each(|(v, i)| memory.dword(room + AT as u64 + i * 4, v.to_bits()));
            memory.word(room + NAME as u64, 0xABCD);
        }
        memory
    }

    #[test]
    fn each_state_of_a_room_near_by_is_told_once_and_in_its_frame() {
        let memory = rooms();
        let mut rooms = Rooms::new(BASE);
        let state = |state: u8| memory.put(HEAD + 0x1000 + 2 * 0x200 + STATE as u64, &[state]);
        assert_eq!(rooms.tick(&memory, 1, MOTEL), ["interior 2 (000000000000abcd) at -5356.5 3485.6 66.7: state 0"]);
        assert!(rooms.tick(&memory, 2, MOTEL).is_empty());
        state(2);
        assert_eq!(rooms.tick(&memory, 3, MOTEL), ["interior 2 (000000000000abcd) at -5356.5 3485.6 66.7: state 0 is 2"]);
        assert!((4..100).all(|frame| rooms.tick(&memory, frame, MOTEL).is_empty()));
        assert_eq!(rooms.tick(&memory, 200, [0.0; 3]), ["interior 2 (000000000000abcd) at -5356.5 3485.6 66.7: far or gone, state 2"]);
    }

    #[test]
    fn without_the_store_no_room_is_told() {
        assert!(Rooms::new(BASE).tick(&Pieces::default(), 1, MOTEL).is_empty());
    }
}
