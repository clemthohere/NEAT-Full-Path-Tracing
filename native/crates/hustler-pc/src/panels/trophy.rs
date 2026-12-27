// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! What is said over the picture when a trophy is got: one after the other, each for some seconds.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::page::{ACCENT, Colour, HEAD, How, Page, QUIET, Side, TEXT, VALUE, WARN};

/// A trophy that was got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) name: &'static str,
    pub(crate) about: &'static str,
    pub(crate) worth: u32,
    /// It is worth more than the others.
    pub(crate) golden: bool,
    /// There is none left to get.
    pub(crate) all: bool,
}

/// How long one is there.
const STAYS: Duration = Duration::from_secs(6);
/// So many wait for their turn. (Whoever gets more at once finds them on the launcher's page.)
const WAIT: usize = 3;

/// A cup, row by row.
const CUP: [&str; 11] = [
    "############",
    "# ######## #",
    "# ######## #",
    "# ######## #",
    " # ###### # ",
    "  ########  ",
    "    ####    ",
    "     ##     ",
    "     ##     ",
    "    ####    ",
    "  ########  ",
];

/// What became of it with a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Turn {
    Begins(Notice),
    Ends,
}

#[derive(Default)]
pub(super) struct Notices {
    waiting: VecDeque<Notice>,
    /// The one that is seen, and until when.
    seen: Option<(Notice, Instant)>,
}

impl Notices {
    pub(super) fn add(&mut self, notice: Notice) {
        // (The last of all is worth another's place.)
        if notice.all && self.waiting.len() == WAIT {
            self.waiting.pop_back();
        }
        if self.waiting.len() < WAIT {
            self.waiting.push_back(notice);
        }
    }

    /// `free`: nothing is in the way of the next one.
    pub(super) fn turn(&mut self, now: Instant, free: bool) -> Option<Turn> {
        let ended = self.seen.take_if(|(_, until)| now >= *until).map(|_| Turn::Ends);
        if self.seen.is_some() || !free {
            return ended;
        }
        let Some(next) = self.waiting.pop_front() else { return ended };
        self.seen = Some((next, now + STAYS));
        Some(Turn::Begins(next))
    }

    pub(super) fn page(&self) -> Option<Page> {
        self.seen.as_ref().map(|(notice, _)| page(notice))
    }
}

fn page(notice: &Notice) -> Page {
    const WIDTH: f32 = 30.0;
    const LEFT: f32 = 4.9;
    let (metal, light): (Colour, Colour) = if notice.golden { (WARN, WARN) } else { (VALUE, ACCENT) };
    let mut p = Page::wide(WIDTH);
    let high = p.more(5.0) + 5.0;
    p.fill([0.0, 0.0], [4.0, high], HEAD);
    p.fill([0.0, 0.0], [0.24, high], light);
    const DOT: f32 = 0.2;
    let from = [2.12 - CUP[0].len() as f32 * DOT / 2.0, (high - CUP.len() as f32 * DOT) / 2.0];
    for (row, dots) in CUP.iter().enumerate() {
        let y = from[1] + row as f32 * DOT;
        let mut column = 0;
        for run in dots.split_inclusive(' ') {
            let filled = run.trim_end().len();
            if filled > 0 {
                p.fill([from[0] + column as f32 * DOT, y], [filled as f32 * DOT, DOT], metal);
            }
            column += run.len();
        }
    }
    let room = WIDTH - LEFT - 1.0;
    let says = if notice.all { "All trophies unlocked" } else { "Trophy unlocked" };
    p.words([LEFT, 0.4], [room - 4.0, 1.2], says, How::of(light).em(0.85).bold());
    p.words([LEFT + room - 4.0, 0.4], [4.0, 1.2], format!("{} G", notice.worth), How::of(metal).em(0.95).bold().at(Side::Right));
    p.words([LEFT, 1.55], [room, 1.6], notice.name, How::of(TEXT).em(1.15).bold());
    p.words([LEFT, 3.15], [room, 1.3], notice.about, How::of(QUIET).em(0.9));
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &'static str, all: bool) -> Notice {
        Notice { name, about: "about", worth: 20, golden: all, all }
    }

    #[test]
    fn they_come_one_after_the_other() {
        let (mut notices, start) = (Notices::default(), Instant::now());
        assert!(notices.turn(start, true).is_none() && notices.page().is_none());
        let (one, two) = (of("one", false), of("two", false));
        notices.add(one);
        notices.add(two);
        assert_eq!(notices.turn(start, false), None, "it waits for the menu to close");
        assert_eq!(notices.turn(start, true), Some(Turn::Begins(one)));
        assert_eq!(notices.turn(start + STAYS / 2, true), None);
        assert_eq!(notices.turn(start + STAYS, true), Some(Turn::Begins(two)));
        assert_eq!(notices.turn(start + STAYS * 2, false), Some(Turn::Ends));
        assert!(notices.page().is_none());
        // Of very many at once the last of all is not lost.
        (0..9).for_each(|_| notices.add(one));
        notices.add(of("last", true));
        assert_eq!((notices.waiting.len(), notices.waiting.back().unwrap().all), (WAIT, true));
    }

    #[test]
    fn it_says_what_was_got() {
        let text = |notice| page(&notice).text().join("|");
        assert_eq!(text(of("Name", false)), "Trophy unlocked|20 G|Name|about");
        assert!(text(of("Name", true)).starts_with("All trophies unlocked"));
        assert!(CUP.iter().all(|row| row.len() == CUP[0].len()));
    }
}
