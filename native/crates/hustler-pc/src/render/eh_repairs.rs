// SPDX-License-Identifier: GPL-3.0-or-later
//! No barrier on the copying queue (`docs/PC_RENDER.md`, "The files' textures"), after EngineHook `dfd0ad8` (GPL-3.0-or-later): `record_global` in
//! `texture/layout.rs`, `Section::apart_after` and `Order::cut_between` in `resource/upload_order.rs`. EngineHook names Kestrel Next and leonida for it.
//! Ported via Tequila v1.1.0 (`recompdev/tequila`, `37173de1` / `156812b6`, GPL-3.0-or-later).
//!
//! A texture that gets finer takes the levels it has already from the older one, and the older one may have been filled a moment ago. A barrier stood
//! in the copying queue's list for that, in front of every such texture, whether the older one was filled in that list or long before. Other projects
//! saw AMD's copy engine hang at barriers there, and each holds up all copies behind it. Between two calls of `ExecuteCommandLists` on one queue none
//! is needed: the first is through, and what it wrote is there, before the second begins. So a list ends where its next job copies out of a texture
//! that the same list fills ([`cut`]), and no list has a barrier.
//!
//! A list more costs the thread that sends it far more than a barrier. So jobs that wait for the same end go together ([`gathered`]): 64 textures
//! that get finer twice at a time make two lists and not 65.
//!
//! `LARP_PC_EH_REPAIRS=0`: one list, with the barriers, as before.
use std::collections::HashSet;
use std::hash::BuildHasherDefault;
use std::sync::OnceLock;

use super::fast::{Map, Sum};

/// See the module.
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| super::card::says("LARP_PC_EH_REPAIRS"))
}

/// What a job of a list does; textures by their addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Copies {
    pub(super) handle: u64,
    /// It copies levels out of this one ...
    pub(super) from: Option<usize>,
    /// ... into this one,
    pub(super) into: usize,
    /// ... or only waits until another job has filled that.
    pub(super) fills: bool,
}

/// The first of `jobs` that copies out of a texture one before it fills: it begins another list. None: all go in one.
pub(super) fn cut(jobs: impl Iterator<Item = Copies> + Clone) -> Option<usize> {
    // (Mostly the textures are new, and nothing is copied out of any.)
    let last = jobs.clone().enumerate().filter(|(_, j)| j.from.is_some()).last()?.0;
    let mut filled = HashSet::<usize, BuildHasherDefault<Sum>>::default();
    jobs.take(last + 1).position(|j| {
        let after = j.from.is_some_and(|from| filled.contains(&from));
        filled.extend(j.fills.then_some(j.into));
        after
    })
}

/// Whether `next` can go behind `jobs` in their list.
#[cfg(test)]
pub(super) fn follows(mut jobs: impl Iterator<Item = Copies>, next: Copies) -> bool {
    next.from.is_none_or(|from| jobs.all(|j| !j.fills || j.into != from))
}

/// `jobs` in an order that makes as few lists as can be: first those that need nothing of the others, then those that need what these fill, and so on. A
/// handle's jobs stay in their order, and so do those that have to do with one texture.
pub(super) fn gathered<J>(jobs: Vec<J>, copies: impl Fn(&J) -> Copies) -> Vec<J> {
    if cut(jobs.iter().map(&copies)).is_none() {
        return jobs;
    }
    let (mut handles, mut met, mut filled) = (Map::<u64, u32>::default(), Map::<usize, u32>::default(), Map::<usize, u32>::default());
    let mut all: Vec<(u32, J)> = jobs
        .into_iter()
        .map(|job| {
            let j = copies(&job);
            let behind = j.from.and_then(|from| filled.get(&from)).map_or(0, |turn| turn + 1);
            let with = [handles.get(&j.handle), met.get(&j.into), j.from.and_then(|from| met.get(&from))];
            let turn = with.into_iter().flatten().fold(behind, |turn, &t| turn.max(t));
            handles.insert(j.handle, turn);
            j.from.into_iter().chain([j.into]).for_each(|t| _ = met.insert(t, turn));
            if j.fills {
                filled.insert(j.into, turn);
            }
            (turn, job)
        })
        .collect();
    all.sort_by_key(|&(turn, _)| turn);
    all.into_iter().map(|(_, job)| job).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (Of a handle of its own, the number of the texture.)
    fn upgrade(from: usize, into: usize) -> Copies {
        Copies { from: Some(from), ..new(into) }
    }

    fn new(into: usize) -> Copies {
        Copies { handle: into as u64, from: None, into, fills: true }
    }

    fn hit(into: usize) -> Copies {
        Copies { fills: false, ..new(into) }
    }

    fn cut_of(jobs: &[Copies]) -> Option<usize> {
        cut(jobs.iter().copied())
    }

    /// The lists `jobs` go in.
    fn lists(mut jobs: &[Copies]) -> Vec<&[Copies]> {
        let mut lists = Vec::new();
        while let Some(at) = cut_of(jobs) {
            let (list, rest) = jobs.split_at(at);
            lists.push(list);
            jobs = rest;
        }
        lists.push(jobs);
        lists
    }

    fn dice() -> impl FnMut(usize) -> usize {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        move |n| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as usize % n
        }
    }

    #[test]
    fn a_list_ends_only_in_front_of_a_job_that_needs_what_it_fills() {
        assert_eq!(cut_of(&[]), None);
        assert_eq!(cut_of(&[new(1), new(2), new(3)]), None, "nothing is copied out of a texture");
        assert_eq!(cut_of(&[upgrade(1, 2), upgrade(3, 4), upgrade(5, 6)]), None, "the older ones were filled before this list");
        assert_eq!(cut_of(&[new(1), upgrade(1, 2)]), Some(1));
        assert_eq!(cut_of(&[new(1), new(2), upgrade(9, 3), upgrade(2, 4), upgrade(4, 5)]), Some(3), "the first of two");
        assert_eq!(cut_of(&[upgrade(1, 2), upgrade(1, 3)]), None, "two may copy out of one");
        assert_eq!(cut_of(&[upgrade(1, 1)]), None, "a job is not cut in two");
        assert_eq!(cut_of(&[hit(1), upgrade(1, 2)]), None, "the list that filled it is another one");
    }

    /// Any row of jobs, cut until nothing is left to cut: every job goes once and in its order, no list copies out of what it fills itself, and none ends
    /// before it has to.
    #[test]
    fn lists_have_every_job_in_order_and_are_as_long_as_they_can_be() {
        let (mut dice, mut cuts) = (dice(), 0);
        for _ in 0..4_000 {
            let textures = 2 + dice(24);
            let jobs: Vec<_> = (0..dice(70))
                .map(|_| match dice(4) {
                    0 => hit(dice(textures)),
                    1 => new(dice(textures)),
                    _ => upgrade(dice(textures), dice(textures)),
                })
                .collect();
            let clean = |list: &[Copies]| (0..list.len()).all(|i| list[i].from.is_none_or(|f| list[..i].iter().all(|j| !j.fills || j.into != f)));
            let lists = lists(&jobs);
            assert_eq!(lists.concat(), jobs);
            assert!(lists.iter().all(|list| clean(list) && (1..list.len()).all(|i| follows(list[..i].iter().copied(), list[i]))));
            for two in lists.windows(2) {
                assert!(!two[0].is_empty() && !clean(&[two[0], &two[1][..1]].concat()));
                assert!(!follows(two[0].iter().copied(), two[1][0]));
            }
            cuts += lists.len() - 1;
        }
        assert!(cuts > 1_000, "{cuts}");
    }

    #[test]
    fn textures_that_get_finer_twice_at_a_time_make_two_lists() {
        let jobs: Vec<_> = (0..64).flat_map(|n| [100 + n, 200 + n].map(|into| Copies { handle: n as u64, ..upgrade(into - 100, into) })).collect();
        assert_eq!(lists(&jobs).len(), 65, "one after the other");
        let ordered = gathered(jobs.clone(), |j| *j);
        let lists = lists(&ordered);
        assert_eq!(lists.iter().map(|l| l.len()).collect::<Vec<_>>(), [64, 64]);
        assert!(lists[0].iter().zip(lists[1]).all(|(first, then)| first.handle == then.handle && then.from == Some(first.into)));
        // Where nothing needs another job nothing changes its place.
        let jobs: Vec<_> = (0..64).map(|n| if n % 3 == 0 { hit(n) } else { upgrade(n, 100 + n) }).collect();
        assert_eq!(gathered(jobs.clone(), |j| *j), jobs);
    }

    /// Any jobs there can be (each fills a texture nobody had before; a hit is on one that some job, or an earlier list, has filled): all of them go, those
    /// of one handle and of one texture in their order, in no more lists than any such order needs.
    #[test]
    fn gathered_jobs_keep_every_order_that_counts() {
        let (mut dice, mut moved) = (dice(), 0);
        for _ in 0..2_000 {
            let handles = 1 + dice(12);
            // What each handle has. (The first ones were filled before.)
            let mut latest: Vec<usize> = (0..handles).collect();
            let mut textures = handles;
            let mut jobs = Vec::new();
            for _ in 0..dice(70) {
                let handle = dice(handles);
                let job = match dice(5) {
                    0 => hit(latest[dice(handles)]),
                    1 => new(textures),
                    _ => upgrade(latest[handle], textures),
                };
                textures += usize::from(job.fills);
                latest[handle] = job.into;
                jobs.push(Copies { handle: handle as u64, ..job });
            }
            // (By its place in the row: two hits look the same.)
            let rows = gathered(jobs.iter().copied().enumerate().collect(), |j: &(usize, Copies)| j.1);
            moved += usize::from(!rows.is_sorted_by_key(|j| j.0));
            let mut places = vec![usize::MAX; jobs.len()];
            rows.iter().enumerate().for_each(|(at, j)| places[j.0] = at);
            assert!(!places.contains(&usize::MAX));
            let names = |j: &Copies| [Some(j.into), j.from];
            // How many lists have to be through before a job's.
            let mut before = vec![0; jobs.len()];
            for (b, then) in jobs.iter().enumerate() {
                for (a, first) in jobs[..b].iter().enumerate() {
                    let together = first.handle == then.handle || names(first).iter().flatten().any(|t| names(then).contains(&Some(*t)));
                    assert!(!together || places[a] < places[b], "{first:?} before {then:?}");
                    if together {
                        before[b] = before[b].max(before[a] + usize::from(first.fills && then.from == Some(first.into)));
                    }
                }
            }
            let ordered: Vec<_> = rows.into_iter().map(|j| j.1).collect();
            assert_eq!(lists(&ordered).len(), 1 + before.iter().max().unwrap_or(&0));
        }
        assert!(moved > 500, "{moved}");
    }
}
