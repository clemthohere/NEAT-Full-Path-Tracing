// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Dispatches that go ahead of a wait that is not theirs (`docs/PC_RENDER.md`, "Barriers").
//!
//! The engine says for each use of a texture or a buffer what it waits for, and what it said so far goes in front of the next command, whatever that
//! is. So a dispatch that has nothing to do with any of it stands behind it all the same: the card finishes everything first, and the many small
//! programs of a frame run one after the other. But we know what a dispatch is given. If none of it is about to change its layout, and nothing that
//! was dispatched since the card last waited touched it in a way that matters, the dispatch goes first and the wait comes behind it, in front of the
//! first command that needs it.
//!
//! No wait is ever left out or made smaller, and nothing is added where the engine asks for none: a wait comes later than it was asked for, and it
//! covers what has gone ahead of it too. What cannot be told apart stays where it was: draws, copies, everything of our own, programs that are given a
//! table nobody knows the length of.
use super::fast::Map;
use super::waits::{ALL, COMPUTE, COPY, INDEX_INPUT, INDIRECT, MOST, PIXEL, SHADING, VERTEX, Wait, Waits};

const DEPTH: u32 = 0x20;
const TARGET: u32 = 0x40;
/// What draws and dispatches are made of.
const DRAWS: u32 = INDEX_INPUT | VERTEX | PIXEL | DEPTH | TARGET | COMPUTE | INDIRECT | SHADING;
/// More different things than these are not remembered: then it is as if a dispatch had not said what it touches.
const REMEMBERS: usize = 1024;

/// Bytes by the title's addresses: the first, and the first behind them. (Not by the card's: the same bytes can have several of those.)
pub(crate) type Bytes = [u64; 2];

/// What a dispatch can touch: all its program is given.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Access {
    /// Textures, by their numbers. (Whether it writes one is in the layout it has.)
    pub(crate) textures: Vec<u32>,
    /// Those it has a view for writing of.
    pub(crate) stored: Vec<u32>,
    pub(crate) read: Vec<Bytes>,
    pub(crate) written: Vec<Bytes>,
}

impl Access {
    pub(crate) fn bytes(&mut self, at: u64, len: u64, written: bool) {
        let (all, of) = (if written { &mut self.written } else { &mut self.read }, [at, at.saturating_add(len)]);
        if len != 0 && !all.contains(&of) {
            all.push(of);
        }
    }
}

/// Why a dispatch does not go ahead of what waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// Everything is waited for, or it is one of those that never do.
    Everything,
    /// It is waited for draws or copies.
    Others,
    /// The layout of a texture it is given changes.
    Layout,
    /// Something dispatched since the last wait touched what it touches.
    Meets,
    /// Nobody knows what it touches, or what one before it did.
    Unsaid,
}

impl Why {
    pub(crate) const ALL: [Why; 5] = [Why::Everything, Why::Others, Why::Layout, Why::Meets, Why::Unsaid];
}

/// What the list did since the card last waited, as far as a dispatch has to know it.
#[derive(Default)]
pub(crate) struct Since {
    /// What dispatches touched since the last wait of dispatches for dispatches: textures and whether they were written, bytes.
    textures: Map<u32, bool>,
    read: Map<Bytes, ()>,
    written: Map<Bytes, ()>,
    /// The card read numbers of groups.
    numbers: bool,
    /// A dispatch did not say what it touches.
    unsaid: bool,
    /// Something was drawn or cleared since the last wait for everything.
    drawn: bool,
    /// Something was copied, and nothing has waited for it yet.
    copied: bool,
    /// Something of our own ran, and nothing has waited for everything yet.
    ours: bool,
}

fn meet(a: &Bytes, b: &Bytes) -> bool {
    a[0] < b[1] && b[0] < a[1]
}

fn computes(stages: u32) -> bool {
    stages & (ALL | COMPUTE | SHADING) != 0
}

impl Since {
    /// Why a dispatch has to stand behind `waits`; `None`: it may go ahead of them. It touches `what`, of which `textures` are all textures and whether
    /// it writes them, and the card reads its numbers of groups at `numbers`.
    pub(crate) fn holds(&self, waits: &Waits, what: Option<&Access>, textures: &[(u32, bool)], numbers: Option<Bytes>) -> Option<Why> {
        if self.ours || waits.each().any(|w| *w == Wait::FULL) || waits.each().count() + 2 >= MOST {
            // (Two more that differ from all others, and it would be waited for everything.)
            return Some(Why::Everything);
        }
        // What a wait of dispatches is about is looked up below. A wait of other stages can be for anything they did.
        let others = |w: &Wait| w.sync[0] & !DRAWS != 0 || self.drawn && w.sync[0] & !COMPUTE != 0;
        // (The numbers of groups are read by nobody we know of before the dispatch itself: here the engine's word counts.)
        let of_numbers = |w: &Wait| numbers.is_some() && w.sync[1] & (ALL | INDIRECT) != 0;
        if self.copied || waits.each().any(|w| others(w) || of_numbers(w)) {
            return Some(Why::Others);
        }
        let Some(what) = what.filter(|_| !self.unsaid) else { return Some(Why::Unsaid) };
        let texture = |&(id, writes): &(u32, bool)| self.textures.get(&id).is_some_and(|&wrote| writes || wrote);
        let after_a_write = |b: &Bytes| !self.written.is_empty() && self.written.keys().any(|w| meet(b, w));
        let after_a_read = |b: &Bytes| self.read.keys().any(|r| meet(b, r));
        let meets = textures.iter().any(texture)
            || what.read.iter().chain(&what.written).chain(&numbers).any(after_a_write)
            || what.written.iter().any(after_a_read);
        meets.then_some(Why::Meets)
    }

    /// The dispatch is in the list.
    pub(crate) fn dispatched(&mut self, what: Option<&Access>, textures: &[(u32, bool)], numbers: Option<Bytes>) {
        self.numbers |= numbers.is_some();
        let Some(what) = what else {
            self.unsaid = true;
            return;
        };
        if self.unsaid {
            return;
        }
        textures.iter().for_each(|&(id, writes)| *self.textures.entry(id).or_default() |= writes);
        self.read.extend(what.read.iter().chain(&numbers).map(|b| (*b, ())));
        self.written.extend(what.written.iter().map(|b| (*b, ())));
        if self.textures.len() + self.read.len() + self.written.len() > REMEMBERS {
            self.unsaid = true;
        }
    }

    /// A draw or a clear is in the list.
    pub(crate) fn drawn(&mut self) {
        self.drawn = true;
    }

    /// Copies are, and what waits for them is said behind them ([`Wait::COPIED`]).
    pub(crate) fn copied(&mut self) {
        self.copied = true;
    }

    /// Work of our own is, and everything that comes waits for it.
    pub(crate) fn ours(&mut self) {
        self.ours = true;
    }

    /// `waits` go into the list. `spares`: where dispatches wait for dispatches among them, they wait for all that was dispatched, for whatever a
    /// dispatch can do, and nothing of it has to be remembered any more. (The card makes no difference between that and the engine's own words.)
    pub(crate) fn waits(&mut self, waits: &mut Waits, spares: bool) {
        let dispatched = self.unsaid || !(self.textures.is_empty() && self.read.is_empty() && self.written.is_empty());
        if spares && dispatched && waits.each().any(|w| computes(w.sync[0]) && computes(w.sync[1])) {
            waits.add(Wait::DISPATCHED);
            if self.numbers {
                waits.add(Wait::NUMBERS_READ);
            }
            self.forget();
        }
        if waits.each().any(|w| *w == Wait::FULL) {
            self.begins();
        }
        if waits.each().any(|w| w.sync[0] & COPY != 0 && w.sync[1] == ALL) {
            self.copied = false;
        }
    }

    /// All of a texture changes its layout, and that waits for everybody who used it.
    pub(crate) fn changed(&mut self, texture: u32) {
        self.textures.remove(&texture);
    }

    fn forget(&mut self) {
        self.textures.clear();
        self.read.clear();
        self.written.clear();
        (self.numbers, self.unsaid) = (false, false);
    }

    /// Whatever there was has been waited for.
    pub(crate) fn begins(&mut self) {
        self.forget();
        (self.drawn, self.copied, self.ours) = (false, false, false);
    }
}

#[cfg(test)]
mod tests {
    use super::super::waits::{NUMBERS, READ, WRITTEN};
    use super::*;

    fn bytes(read: &[Bytes], written: &[Bytes]) -> Access {
        Access { read: read.to_vec(), written: written.to_vec(), ..Default::default() }
    }

    fn waits(all: &[[u32; 4]]) -> Waits {
        let mut waits = Waits::default();
        all.iter().for_each(|&[a, b, c, d]| waits.add(Wait { sync: [a, b], access: [c, d] }));
        waits
    }

    const BEHIND_A_DISPATCH: [u32; 4] = [COMPUTE, COMPUTE, WRITTEN, READ];

    #[test]
    fn a_dispatch_goes_ahead_of_what_is_not_about_it() {
        let mut since = Since::default();
        let (first, second, reader) = (bytes(&[[0, 100]], &[[100, 200]]), bytes(&[[0, 100]], &[[200, 300]]), bytes(&[[150, 160]], &[[300, 400]]));
        since.dispatched(Some(&first), &[], None);
        let mut said = waits(&[BEHIND_A_DISPATCH]);
        // Both read the same and write something else; the third reads what the first wrote.
        assert_eq!(since.holds(&said, Some(&second), &[], None), None);
        since.dispatched(Some(&second), &[], None);
        assert_eq!(since.holds(&said, Some(&reader), &[], None), Some(Why::Meets));
        // It writes what the first two read; it writes what one wrote.
        assert_eq!(since.holds(&said, Some(&bytes(&[], &[[99, 100]])), &[], None), Some(Why::Meets));
        assert_eq!(since.holds(&said, Some(&bytes(&[], &[[299, 301]])), &[], None), Some(Why::Meets));
        assert_eq!(since.holds(&said, Some(&bytes(&[], &[[300, 301]])), &[], None), None);
        // The wait comes in front of the third and covers whatever the two did: nothing is held any more.
        since.waits(&mut said, true);
        assert!(said.each().any(|w| *w == Wait::DISPATCHED), "{}", said.says());
        since.dispatched(Some(&reader), &[], None);
        assert_eq!(since.holds(&waits(&[BEHIND_A_DISPATCH]), Some(&bytes(&[], &[[0, 150], [160, 300]])), &[], None), None);
        assert_eq!(since.holds(&waits(&[BEHIND_A_DISPATCH]), Some(&bytes(&[], &[[0, 151]])), &[], None), Some(Why::Meets));
    }

    #[test]
    fn textures_are_told_apart_by_what_is_done_to_them() {
        let mut since = Since::default();
        let (said, given) = (waits(&[BEHIND_A_DISPATCH]), Access::default());
        since.dispatched(Some(&given), &[(1, false), (2, true)], None);
        let holds = |since: &Since, texture| since.holds(&said, Some(&given), &[texture], None);
        assert_eq!([(1, false), (1, true), (2, false), (2, true), (3, true)].map(|t| holds(&since, t).is_some()), [false, true, true, true, false]);
        // Its layout changed: that waited for everybody who used it.
        since.changed(2);
        assert_eq!(holds(&since, (2, true)), None);
        // Whoever read and then wrote it has written it.
        since.dispatched(Some(&given), &[(1, true)], None);
        since.dispatched(Some(&given), &[(1, false)], None);
        assert_eq!(holds(&since, (1, false)), Some(Why::Meets));
    }

    #[test]
    fn what_is_not_known_stays_where_it_was() {
        let (any, dispatch) = (Access::default(), waits(&[BEHIND_A_DISPATCH]));
        let holds = |since: &Since, waits: &Waits, numbers| since.holds(waits, Some(&any), &[], numbers);
        let mut since = Since::default();
        assert_eq!(since.holds(&dispatch, None, &[], None), Some(Why::Unsaid));
        assert_eq!(holds(&since, &waits(&[[ALL, ALL, 0, 0]]), None), Some(Why::Everything));
        // Waits for draws: only where there were none.
        let draws = waits(&[[PIXEL | COMPUTE, COMPUTE, READ, WRITTEN]]);
        assert_eq!(holds(&since, &draws, None), None);
        since.drawn();
        assert_eq!((holds(&since, &draws, None), holds(&since, &dispatch, None)), (Some(Why::Others), None));
        // Copies, and the wait that is said behind them.
        since.copied();
        assert_eq!(holds(&since, &dispatch, None), Some(Why::Others));
        let mut copied = Waits::default();
        copied.add(Wait::COPIED);
        assert_eq!(holds(&Since::default(), &copied, None), Some(Why::Others));
        since.waits(&mut copied, true);
        assert_eq!(holds(&since, &dispatch, None), None);
        // The numbers of groups: the engine's word counts.
        let numbers = waits(&[[COMPUTE, COMPUTE | INDIRECT, WRITTEN, READ | NUMBERS]]);
        assert_eq!((holds(&since, &numbers, None), holds(&since, &numbers, Some([0, 12]))), (None, Some(Why::Others)));
        // Our own work: a wait for everything, and nothing less.
        since.ours();
        since.waits(&mut waits(&[BEHIND_A_DISPATCH]), true);
        assert_eq!(holds(&since, &dispatch, None), Some(Why::Everything));
        since.waits(&mut waits(&[[ALL, ALL, 0, 0]]), true);
        assert_eq!(holds(&since, &draws, None), None);
        // One that did not say what it touches: all behind it stay, until dispatches were waited for.
        since.dispatched(None, &[], None);
        assert_eq!(holds(&since, &dispatch, None), Some(Why::Unsaid));
        since.waits(&mut waits(&[[COMPUTE, PIXEL, WRITTEN, READ]]), true);
        assert_eq!(holds(&since, &dispatch, None), Some(Why::Unsaid));
        since.waits(&mut waits(&[BEHIND_A_DISPATCH]), true);
        assert_eq!(holds(&since, &dispatch, None), None);
        // More than is worth remembering.
        (0..=REMEMBERS as u64).for_each(|n| since.dispatched(Some(&bytes(&[[n, n + 1]], &[])), &[], None));
        assert_eq!(holds(&since, &dispatch, None), Some(Why::Unsaid));
    }

    #[test]
    fn numbers_the_card_read_are_waited_for_by_who_writes_them() {
        // (With the stage that reads them in the wait for dispatches Direct3D refuses the list: nothing such a stage does is among its accesses.)
        let mut since = Since::default();
        since.dispatched(Some(&bytes(&[], &[[100, 200]])), &[], Some([0, 12]));
        let mut said = waits(&[BEHIND_A_DISPATCH]);
        since.waits(&mut said, true);
        assert_eq!(said.each().copied().collect::<Vec<_>>(), [Wait::DISPATCHED, Wait::NUMBERS_READ]);
        // Nobody's were read since.
        since.dispatched(Some(&bytes(&[], &[[100, 200]])), &[], None);
        let mut said = waits(&[BEHIND_A_DISPATCH]);
        since.waits(&mut said, true);
        assert_eq!(said.each().copied().collect::<Vec<_>>(), [Wait::DISPATCHED]);
    }

    #[test]
    fn where_nobody_goes_ahead_the_engines_waits_stay_as_they_are() {
        let mut since = Since::default();
        since.dispatched(None, &[], Some([0, 12]));
        let mut said = waits(&[BEHIND_A_DISPATCH, [COMPUTE, PIXEL, WRITTEN, READ]]);
        let before = said.says();
        since.waits(&mut said, false);
        assert_eq!(said.says(), before);
    }

    /// Pieces of memory, and who does what to them.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Kind {
        Dispatch { knows: bool, numbers: Option<usize> },
        Draw,
        Copy,
        Ours,
    }

    #[derive(Clone, Debug)]
    struct Command {
        kind: Kind,
        reads: Vec<usize>,
        writes: Vec<usize>,
    }

    /// What went into the list.
    enum Went {
        Command(usize),
        Waits(Vec<Wait>),
    }

    struct Dice(u64);

    impl Dice {
        fn below(&mut self, n: u64) -> u64 {
            self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            (self.0 >> 33) % n
        }
        fn some(&mut self, most: u64, of: u64) -> Vec<usize> {
            (0..self.below(most + 1)).map(|_| self.below(of) as usize).collect()
        }
    }

    /// The stage a command does something to a piece in, and what it does.
    fn does(c: &Command, piece: usize) -> Vec<(u32, u32, bool)> {
        let (stage, reads, writes) = match c.kind {
            Kind::Dispatch { .. } => (COMPUTE, READ, WRITTEN),
            Kind::Draw => (PIXEL, READ, WRITTEN),
            Kind::Copy => (COPY, 0x800, 0x400),
            Kind::Ours => (ALL, 0, 0),
        };
        let mut all = Vec::new();
        if matches!(c.kind, Kind::Dispatch { numbers: Some(at), .. } if at == piece) {
            all.push((INDIRECT, NUMBERS, false));
        }
        if c.reads.contains(&piece) {
            all.push((stage, reads, false));
        }
        if c.writes.contains(&piece) {
            all.push((stage, writes, true));
        }
        all
    }

    /// Frames of anything in any order, with an engine that says every wait that is needed and some that are not: whatever has to wait still does.
    #[test]
    fn nobody_goes_ahead_of_a_wait_that_is_its_own() {
        const PIECES: u64 = 12;
        let of = |piece: &usize| [*piece as u64 * 256, *piece as u64 * 256 + 256];
        let (mut ahead, mut fewer) = (0, 0);
        for seed in 0..3000 {
            let mut dice = Dice(seed);
            let mix = dice.below(3);
            let commands: Vec<Command> = (0..40)
                .map(|_| {
                    let kind = match dice.below(24) {
                        0 if mix > 0 => Kind::Draw,
                        1 if mix > 1 => Kind::Copy,
                        2 if mix > 1 => Kind::Ours,
                        3 => Kind::Dispatch { knows: false, numbers: None },
                        4 | 5 => Kind::Dispatch { knows: true, numbers: Some(dice.below(PIECES) as usize) },
                        _ => Kind::Dispatch { knows: true, numbers: None },
                    };
                    Command { kind, reads: dice.some(2, PIECES), writes: dice.some(2, PIECES) }
                })
                .collect();
            let (mut said, mut since, mut went) = (Waits::default(), Since::default(), Vec::new());
            // (The same with every wait in front of the next command.)
            let (mut plain, mut calls) = (Waits::default(), 0);
            // What was done to each piece since it was last written, for the engine to say what waits for it.
            let mut used: Vec<Vec<(usize, u32, u32, bool)>> = vec![Vec::new(); PIECES as usize];
            let mut needed = Vec::new();
            for (n, c) in commands.iter().enumerate() {
                for (piece, used) in used.iter_mut().enumerate() {
                    let now = does(c, piece);
                    for &(stage, access, writes) in &now {
                        for &(first, before, was, wrote) in used.iter().filter(|u| writes || u.3) {
                            let wait = Wait::of([before, stage], [was, access]).expect("a wait");
                            said.add(wait);
                            plain.add(wait);
                            needed.push((first, n, [before, stage], wrote.then_some([was, access])));
                        }
                    }
                    if now.iter().any(|d| d.2) {
                        used.clear();
                    }
                    used.extend(now.into_iter().map(|(stage, access, writes)| (n, stage, access, writes)));
                }
                if dice.below(6) == 0 {
                    let wait = Wait::of([COMPUTE, PIXEL], [WRITTEN, READ]).expect("a wait");
                    said.add(wait);
                    plain.add(wait);
                }
                let access = bytes(&c.reads.iter().map(of).collect::<Vec<_>>(), &c.writes.iter().map(of).collect::<Vec<_>>());
                let (what, numbers) = match c.kind {
                    Kind::Dispatch { knows, numbers } => (knows.then_some(&access), numbers.map(|p| of(&p))),
                    _ => (None, None),
                };
                calls += usize::from(!plain.none());
                plain.clear();
                if c.kind == Kind::Ours && !said.none() {
                    said.all();
                }
                let goes = matches!(c.kind, Kind::Dispatch { .. }) && !said.none() && since.holds(&said, what, &[], numbers).is_none();
                if goes {
                    ahead += 1;
                } else if !said.none() {
                    since.waits(&mut said, true);
                    went.push(Went::Waits(said.each().copied().collect()));
                    said.clear();
                }
                match c.kind {
                    Kind::Dispatch { .. } => since.dispatched(what, &[], numbers),
                    Kind::Draw => since.drawn(),
                    Kind::Copy => since.copied(),
                    Kind::Ours => since.ours(),
                }
                went.push(Went::Command(n));
                match c.kind {
                    Kind::Copy => [&mut said, &mut plain].into_iter().for_each(|w| w.add(Wait::COPIED)),
                    Kind::Ours => [&mut said, &mut plain].into_iter().for_each(Waits::all),
                    _ => {}
                }
            }
            let puts = went.iter().filter(|w| matches!(w, Went::Waits(_))).count();
            assert!(puts <= calls, "seed {seed}: more calls than without");
            fewer += calls - puts;
            // Between a command and whoever has to wait for it is a wait that says so.
            let place = |n: usize| went.iter().position(|w| matches!(w, Went::Command(c) if *c == n)).expect("all of them went");
            for (first, last, [before, after], seen) in needed {
                let covers = |all: u32, part: u32, any: u32| all == any || all & part == part;
                let there = went[place(first)..place(last)].iter().any(|w| match w {
                    Went::Waits(all) => all.iter().any(|w| {
                        // (Whoever writes over what was read only has to come later.)
                        let sees = seen.is_none_or(|[was, access]| covers(w.access[0], was, 0) && covers(w.access[1], access, 0));
                        covers(w.sync[0], before, ALL) && covers(w.sync[1], after, ALL) && sees
                    }),
                    Went::Command(_) => false,
                });
                assert!(there, "seed {seed}: {last} ({:?}) does not wait for {first} ({:?}): {before:x}>{after:x} {seen:x?}", commands[last], commands[first]);
            }
        }
        assert!(ahead > 5000 && fewer > 1000, "{ahead} went ahead, {fewer} calls fewer");
        println!("{ahead} went ahead, {fewer} calls fewer");
    }
}
