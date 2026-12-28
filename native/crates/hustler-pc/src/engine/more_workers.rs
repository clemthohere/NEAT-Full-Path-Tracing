// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Room for more workers than the engine has ([`super::jobs`]).
//!
//! In the first half of a frame at a noon street, the eight workers of the engine's first pool have hundreds of jobs waiting, and what the frame waits
//! for stands in line behind them. The five of the second pool rest then, and may not help: they have the numbers of the first five. Three things of the
//! engine's stop at a number of workers. With these, any number of them can work, and no two are taken for each other:
//!
//! * While several jobs change one thing, each has a copy of its own of what it changed, and a job behind them puts the copies together. The thing has
//!   eight places for them, one for each number of a worker. Three functions know these places: one looks, one makes a copy, one lets go of it. Here
//!   every thread keeps its own, with the thing it is of.
//! * How fine what a job builds is to be lies in one of eight places, too, for as long as that job runs. Two functions set it and one asks. Here it is
//!   the thread's.
//! * A file of the game's data that a worker reads takes one of sixteen pieces of memory of 64 KiB. With the seventeenth the game stops. Here there are
//!   [`FILES`].
//!
//! Nothing else asks for a worker's number: the function that tells it has six callers.
use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicUsize, Ordering::*};

use crate::title::{get, put};

/// A function of the engine's: where it is, and what it begins with.
type Begins = (usize, &'static [u8]);

/// A thing's copy that belongs to this worker, if it has one; makes one; lets go of it.
const LOOKS: Begins = (0x0502_FD30, &[0x56, 0x48, 0x83, 0xEC, 0x20]);
const MAKES: Begins = (0x0025_31E0, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20]);
const LETS_GO: Begins = (0x0510_4C50, &[0x56, 0x48, 0x83, 0xEC, 0x20]);
/// How fine: sets it, sets it to [`ANY`], and asks.
const SETS: Begins = (0x0350_9850, &[0x56, 0x48, 0x83, 0xEC, 0x20]);
const UNSETS: Begins = (0x00C4_8BD0, &[0x48, 0x83, 0xEC, 0x28, 0xE8, 0x87, 0x71, 0x3E, 0x04]);
const ASKS: Begins = (0x052E_3B40, &[0x48, 0x83, 0xEC, 0x28, 0xE8, 0x17, 0xC2, 0xD4, 0xFF]);
/// Nobody said how fine.
const ANY: u32 = 3;

/// The call that makes the sixteen pieces out of a piece of the program's own memory, and what it calls.
const PIECES: (usize, [u8; 5]) = (0x028C_24CA, [0xE8, 0x61, 0x2A, 0x03, 0x03]);
const PIECES_TO: usize = 0x058F_4F30;
const PIECE: usize = 0x1_0030;
/// More than twice the workers there can be: one may read a file from within another.
const FILES: usize = 80;

/// Where a thread's block of the program's data has its number in its pool, and the number of a thread that is no worker.
const NUMBER: usize = 0x530;
const NONE: u32 = u32::MAX;
/// So many places a thing has.
const PLACES: u32 = 8;

static MAKE: AtomicUsize = AtomicUsize::new(0);
static LET_GO: AtomicUsize = AtomicUsize::new(0);
static MAKE_PIECES: AtomicUsize = AtomicUsize::new(0);

/// The things a thread has a copy of, and the copies: hardly ever more than one.
struct Copies(RefCell<Vec<(usize, usize)>>);

impl Copies {
    fn of(&self, thing: usize) -> usize {
        self.0.borrow().iter().rev().find(|(of, _)| *of == thing).map_or(0, |&(_, copy)| copy)
    }

    fn have(&self, thing: usize, copy: usize) {
        self.0.borrow_mut().push((thing, copy));
    }

    fn let_go(&self, thing: usize) {
        self.0.borrow_mut().retain(|(of, _)| *of != thing);
    }

    /// Whether there were any.
    fn let_all_go(&self) -> bool {
        let mut all = self.0.borrow_mut();
        let some = !all.is_empty();
        all.clear();
        some
    }
}

thread_local! {
    /// (Without an end of its own, which every look at it would have to think of. The engine's workers end with the game.)
    static COPIES: ManuallyDrop<Copies> = const { ManuallyDrop::new(Copies(RefCell::new(Vec::new()))) };
    static FINE: Cell<u32> = const { Cell::new(ANY) };
    /// Whether this thread has asked for a job before, and whether it is one of those the engine would not have made.
    static WORKS: Cell<bool> = const { Cell::new(false) };
    static BEYOND: Cell<bool> = const { Cell::new(false) };
}

/// Whether the calling thread is one of the engine's workers.
fn works() -> bool {
    match super::thread_block() {
        0 => false,
        // SAFETY: the thread's own block, which has the number.
        block => unsafe { get::<u32>(block + NUMBER) != NONE },
    }
}

/// The calling thread is a worker beyond the engine's own.
pub(super) fn beyond() -> bool {
    BEYOND.get()
}

/// The calling worker asks for a job. Its pool has `usual` of the engine's own.
pub(super) fn asks(usual: impl Fn() -> Option<u32>) {
    if WORKS.replace(true) {
        if MAKE.load(Relaxed) != 0 && COPIES.with(|copies| copies.let_all_go()) {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!("the engine: a job ended with a copy of its own that it did not let go of"));
        }
        return;
    }
    let (block, Some(usual)) = (super::thread_block(), usual()) else { return };
    if block == 0 {
        return;
    }
    // SAFETY: the thread's own block, which has its number.
    unsafe {
        let number: u32 = get(block + NUMBER);
        BEYOND.set(number != NONE && number >= usual);
        // (The engine's own function still writes to a place of the thing's when it makes a copy, and nobody reads it.)
        if MAKE.load(Relaxed) != 0 && number != NONE {
            put(block + NUMBER, number % PLACES);
        }
    }
}

extern "system" fn looks(thing: usize) -> usize {
    COPIES.with(|copies| copies.of(thing))
}

unsafe extern "system" fn makes(thing: usize) -> usize {
    // SAFETY: the function this stands before, with its argument.
    let copy = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(MAKE.load(Relaxed))(thing) };
    // (A thread that is no worker is given the thing itself.)
    if works() {
        COPIES.with(|copies| copies.have(thing, copy));
    }
    copy
}

unsafe extern "system" fn lets_go(thing: usize) {
    COPIES.with(|copies| copies.let_go(thing));
    // SAFETY: as above.
    unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize)>(LET_GO.load(Relaxed))(thing) }
}

extern "system" fn sets(fine: u32) {
    if works() {
        FINE.set(fine);
    }
}

extern "system" fn unsets() {
    FINE.set(ANY);
}

extern "system" fn asks_how_fine() -> u32 {
    FINE.get()
}

/// Memory for as many pieces as there can be files open: where it is, and its bytes. It stays.
fn room() -> (usize, usize) {
    let ours: &'static mut [u128] = Vec::leak(vec![0; FILES * PIECE / size_of::<u128>()]);
    (ours.as_mut_ptr() as usize, size_of_val(ours))
}

/// In place of the engine's call: the pieces are cut out of memory of ours, which has more of them.
unsafe extern "system" fn pieces(of: usize, _engines: usize, _bytes: usize) {
    let (at, bytes) = room();
    // SAFETY: the function the call was to, with memory as long as it is told.
    unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize, usize)>(MAKE_PIECES.load(Relaxed))(of, at, bytes) }
}

/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    // SAFETY: by contract. All are compared before the first is changed.
    unsafe {
        super::seen(base, &[LOOKS, MAKES, LETS_GO, SETS, UNSETS, ASKS, (PIECES.0, &PIECES.1)]).map_err(|why| format!("the engine: more workers: {why}"))?;
        let no = |what: &'static str| move |why| format!("the engine: {what}: {why}");
        for ((rva, entry), ours, original) in [(MAKES, makes as *const () as usize, &MAKE), (LETS_GO, lets_go as *const () as usize, &LET_GO)] {
            larp_loader::detour(base + rva, entry, &[], ours, original).map_err(no("a worker's own copies"))?;
        }
        for ((rva, entry), ours) in [
            (LOOKS, looks as *const () as usize),
            (SETS, sets as *const () as usize),
            (UNSETS, unsets as *const () as usize),
            (ASKS, asks_how_fine as *const () as usize),
        ] {
            larp_loader::replace(base + rva, entry, ours).map_err(no("what a worker keeps"))?;
        }
        MAKE_PIECES.store(base + PIECES_TO, Release);
        larp_loader::call_site(base + PIECES.0, &PIECES.1, pieces as *const () as usize).map_err(no("room for files"))?;
    }
    tracing::info!("the engine: there is room for more workers: each keeps its own copies, and {FILES} files can be open");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calls_go_where_it_says() {
        let away = i32::from_le_bytes(PIECES.1[1..].try_into().unwrap());
        assert_eq!((PIECES.1[0], (PIECES.0 + 5).wrapping_add_signed(away as isize)), (0xE8, PIECES_TO));
        // Both of these begin with the call that asks for the worker's number.
        for (at, entry) in [UNSETS, ASKS] {
            let away = i32::from_le_bytes(entry[5..].try_into().unwrap());
            assert_eq!((entry[4], (at + 9).wrapping_add_signed(away as isize)), (0xE8, 0x0502_FD60));
        }
    }

    #[test]
    fn each_thread_finds_its_own_copy_and_no_other() {
        let copies = || Copies(RefCell::new(Vec::new()));
        let (one, other) = (copies(), copies());
        assert_eq!(one.of(0x1000), 0);
        one.have(0x1000, 0xA);
        other.have(0x1000, 0xB);
        one.have(0x2000, 0xC);
        assert_eq!([one.of(0x1000), one.of(0x2000), one.of(0x3000), other.of(0x1000), other.of(0x2000)], [0xA, 0xC, 0, 0xB, 0]);
        one.let_go(0x1000);
        assert_eq!([one.of(0x1000), one.of(0x2000), other.of(0x1000)], [0, 0xC, 0xB]);
        assert_eq!([one.let_all_go(), one.let_all_go()], [true, false]);
        assert_eq!(one.of(0x2000), 0);
    }

    #[test]
    fn how_fine_is_the_threads_own() {
        // (No worker, so nothing it sets counts; a worker's does until it is unset.)
        sets(1);
        assert_eq!(asks_how_fine(), ANY);
        FINE.set(1);
        assert_eq!((asks_how_fine(), std::thread::spawn(|| asks_how_fine()).join().unwrap()), (1, ANY));
        unsets();
        assert_eq!(asks_how_fine(), ANY);
    }

    #[test]
    fn there_are_as_many_pieces_as_it_says() {
        let (at, bytes) = room();
        assert_eq!((at % 16, bytes / PIECE, bytes % PIECE), (0, FILES, 0));
    }

    #[test]
    fn the_engines_functions_are_changed_together_or_not_at_all() {
        let all = [LOOKS, MAKES, LETS_GO, SETS, UNSETS, ASKS, (PIECES.0, &PIECES.1[..])];
        let image = super::super::tests::Image::new(0x600_0000);
        all.iter().for_each(|(at, bytes)| image.put(*at, bytes));
        image.put(ASKS.0, &[0x90; 9]);
        assert!(unsafe { install(image.base) }.is_err());
        assert!(all[..5].iter().all(|(at, bytes)| image.get(*at, bytes.len()) == *bytes));
        image.put(ASKS.0, ASKS.1);
        unsafe { install(image.base) }.unwrap();
        assert!(all[..6].iter().all(|(at, _)| image.get(*at, 1) == [0xE9]) && image.get(PIECES.0, 5) != PIECES.1);
        // What was the engine's function is still there to be called.
        assert!([&MAKE, &LET_GO].iter().all(|original| original.load(Relaxed) != 0));
    }
}
