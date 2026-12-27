//! The engine's own waits, as it says them: what must be over (stages, and what they did to memory) and what goes on behind it.
//!
//! The engine writes them down as Direct3D's enhanced barriers do, in the same numbers. They are given to the card as they are said, as barriers
//! for all memory: a buffer of the engine's is a piece of one of ours, so the buffer itself does not matter. "Wait for everything" in the place of
//! each, which came first here, is right too, but the card then stood still between many small dispatches that have nothing to do with each other.
//! (From Tequila, github.com/recompdev/tequila 7d5d33a6 and its fixes, GPL-3.0; the rules are those of `larp-gpu`'s `barriers.rs`.)
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

/// Stages and accesses, before and after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Wait {
    pub(crate) sync: [u32; 2],
    pub(crate) access: [u32; 2],
}

pub(super) const ALL: u32 = D3D12_BARRIER_SYNC_ALL.0 as u32;
pub(super) const INDEX_INPUT: u32 = D3D12_BARRIER_SYNC_INDEX_INPUT.0 as u32;
pub(super) const VERTEX: u32 = D3D12_BARRIER_SYNC_VERTEX_SHADING.0 as u32;
pub(super) const PIXEL: u32 = D3D12_BARRIER_SYNC_PIXEL_SHADING.0 as u32;
pub(super) const COMPUTE: u32 = D3D12_BARRIER_SYNC_COMPUTE_SHADING.0 as u32;
pub(super) const SHADING: u32 = D3D12_BARRIER_SYNC_ALL_SHADING.0 as u32;
pub(super) const INDIRECT: u32 = D3D12_BARRIER_SYNC_EXECUTE_INDIRECT.0 as u32;
pub(super) const COPY: u32 = D3D12_BARRIER_SYNC_COPY.0 as u32;
/// Any access.
const COMMON: u32 = 0;
pub(super) const WRITTEN: u32 = D3D12_BARRIER_ACCESS_UNORDERED_ACCESS.0 as u32;
pub(super) const READ: u32 = D3D12_BARRIER_ACCESS_SHADER_RESOURCE.0 as u32;
pub(super) const NUMBERS: u32 = D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT.0 as u32;
const VERTICES: u32 = (D3D12_BARRIER_ACCESS_VERTEX_BUFFER.0 | D3D12_BARRIER_ACCESS_INDEX_BUFFER.0) as u32;
const COPIES: u32 = (D3D12_BARRIER_ACCESS_COPY_DEST.0 | D3D12_BARRIER_ACCESS_COPY_SOURCE.0) as u32;
const NO_ACCESS: u32 = D3D12_BARRIER_ACCESS_NO_ACCESS.0 as u32;
pub(super) const CONSTANTS: u32 = D3D12_BARRIER_ACCESS_CONSTANT_BUFFER.0 as u32;
const DEPTH_WRITTEN: u32 = D3D12_BARRIER_ACCESS_DEPTH_STENCIL_WRITE.0 as u32;
const DEPTH_READ: u32 = D3D12_BARRIER_ACCESS_DEPTH_STENCIL_READ.0 as u32;

/// The stages and accesses the engine has words for.
const STAGES: u32 = 0x1 | 0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x80 | 0x200 | 0x400 | 0x800 | 0x1000;
const ACCESSES: u32 = 0x1 | 0x2 | 0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x80 | 0x200 | 0x400 | 0x800 | 0x1000 | 0x2000 | 0x1_0000;

/// What may be done to a texture in each layout that no other contains. A barrier for all memory changes no layout: what it names of a texture's
/// accesses, before and after, must go with one of them, or the list does not close.
const TOGETHER: [u32; 5] = [0x80 | 0x400 | 0x800 | 0x10, 0x80 | 0x800 | 0x40 | 0x2000 | 0x1_0000, 0x8, 0x20 | 0x40, 0x1000];

/// More different waits than this at one place, and it is waited for everything.
pub(crate) const MOST: usize = 6;

/// What each stage does to memory. A barrier has to name one of these accesses for each of its stages, or the list does not close.
const DOES: [(u32, u32); 10] = [
    (INDEX_INPUT, 0x4),
    (VERTEX, 0x1 | CONSTANTS | WRITTEN | READ),
    (PIXEL, CONSTANTS | WRITTEN | READ | 0x1_0000),
    (COMPUTE, CONSTANTS | WRITTEN | READ),
    (SHADING, 0x1 | CONSTANTS | WRITTEN | READ | 0x1_0000),
    (0x20, DEPTH_WRITTEN | DEPTH_READ),
    (0x40, 0x8),
    (COPY, COPIES),
    (0x400, 0x1000 | 0x2000),
    (INDIRECT, NUMBERS),
];

/// Whether these stages do that: each something of it, and nothing of it is left.
fn valid(sync: u32, access: u32) -> bool {
    if sync == 0 {
        return access == NO_ACCESS;
    }
    if sync & ALL != 0 || access == COMMON || access == NO_ACCESS {
        return true;
    }
    let each = || DOES.iter().filter(|(stage, _)| sync & stage != 0).map(|(_, does)| does);
    each().all(|does| access & does != 0) && access & !each().fold(0, |all, does| all | does) == 0
}

impl Wait {
    /// Everything before, for everything after.
    pub(crate) const FULL: Wait = Wait { sync: [ALL; 2], access: [COMMON; 2] };

    /// Behind a dispatch, for another that writes the same memory.
    pub(crate) const REWRITTEN: Wait = Wait { sync: [COMPUTE; 2], access: [WRITTEN; 2] };

    /// Behind dispatches, for whatever another can do; and behind some whose numbers the card read, for one that writes such.
    pub(crate) const DISPATCHED: Wait = Wait { sync: [COMPUTE; 2], access: [WRITTEN, WRITTEN | READ | CONSTANTS] };
    pub(crate) const NUMBERS_READ: Wait = Wait { sync: [COMPUTE | INDIRECT, COMPUTE], access: [READ | NUMBERS, WRITTEN] };

    /// Behind a copy, for whatever comes.
    pub(crate) const COPIED: Wait = Wait { sync: [COPY, ALL], access: [COPIES, COMMON] };

    /// Behind programs or a copy that wrote bytes, for a copy of ours that reads them. (The engine does not say that one does: it knows of none.)
    pub(crate) const FETCHED: Wait =
        Wait { sync: [SHADING | COPY, COPY], access: [WRITTEN | D3D12_BARRIER_ACCESS_COPY_DEST.0 as u32, D3D12_BARRIER_ACCESS_COPY_SOURCE.0 as u32] };

    /// A barrier of the engine's. `None`: it waits for nothing, or nothing waits.
    pub(crate) fn of(sync: [u32; 2], access: [u32; 2]) -> Option<Wait> {
        let known = sync.iter().all(|s| s & !STAGES == 0) && access.iter().all(|&a| a == NO_ACCESS || a & !ACCESSES == 0);
        if !known || !valid(sync[0], access[0]) || !valid(sync[1], access[1]) {
            return Some(Wait::FULL);
        }
        if sync.contains(&0) {
            return None;
        }
        // (`ALL` stands alone.)
        let mut w = Wait { sync: sync.map(|s| if s & ALL != 0 { ALL } else { s }), access };
        // Some shaders read vertices or indices, and the dispatch that cuts parts reads their numbers.
        // They wait for writes, and another write has to wait for them. ALL covers their stages but not their accesses.
        for (s, a) in w.sync.iter_mut().zip(&mut w.access) {
            if *s & INDEX_INPUT != 0 {
                *s |= VERTEX;
            }
            if *s & INDIRECT != 0 {
                *s |= COMPUTE;
            }
            if *a & (VERTICES | NUMBERS) != 0 {
                *a |= READ;
            }
        }
        if !w.goes_together() {
            w.access = [COMMON; 2];
        }
        Some(w)
    }

    /// Whether Direct3D takes its accesses in a barrier for all memory.
    fn goes_together(&self) -> bool {
        let [before, after] = self.access;
        // (Behind a depth that was written comes a depth and nothing else, not even any access.)
        if before & DEPTH_WRITTEN != 0 && (after == COMMON || after & !(DEPTH_WRITTEN | DEPTH_READ) != 0) {
            return false;
        }
        if before == COMMON || after == COMMON {
            // (Any access before has any behind it. The other way round is taken.)
            return after == COMMON && before != NO_ACCESS;
        }
        if before == NO_ACCESS || after == NO_ACCESS {
            return false;
        }
        let of_textures = (before | after) & TOGETHER.iter().fold(0, |all, l| all | l);
        TOGETHER.iter().any(|l| of_textures & !l == 0)
    }

    fn covers(&self, o: &Wait) -> bool {
        let stages = |s: u32| if s & SHADING != 0 { s | VERTEX | PIXEL | COMPUTE } else { s };
        (0..2).all(|i| {
            (self.sync[i] == ALL || stages(self.sync[i]) & stages(o.sync[i]) == stages(o.sync[i]))
                && (self.access[i] == COMMON || o.access[i] != COMMON && self.access[i] & o.access[i] == o.access[i])
        })
    }

    /// The two in one, where it asks for no pair of stages that neither does.
    fn with(&self, o: &Wait) -> Option<Wait> {
        if self.sync != o.sync {
            return None;
        }
        let either = |i: usize| if self.access[i] == COMMON || o.access[i] == COMMON { COMMON } else { self.access[i] | o.access[i] };
        let w = Wait { sync: self.sync, access: [either(0), either(1)] };
        w.goes_together().then_some(w)
    }

    fn api(&self) -> D3D12_GLOBAL_BARRIER {
        D3D12_GLOBAL_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC(self.sync[0] as i32),
            SyncAfter: D3D12_BARRIER_SYNC(self.sync[1] as i32),
            AccessBefore: D3D12_BARRIER_ACCESS(self.access[0] as i32),
            AccessAfter: D3D12_BARRIER_ACCESS(self.access[1] as i32),
        }
    }
}

/// Whether the engine's waits are given on as they are said (`LARP_PC_RENDER_EXACT_WAITS=0`: for each it is waited for everything).
pub(crate) fn exact() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_PC_RENDER_EXACT_WAITS").map_or(true, |v| v.trim() != "0")) && !is_old(Old::Waits)
}

/// Whether a dispatch goes ahead of waits that are not its own (`LARP_PC_RENDER_GO_AHEAD=1`; see [`super::spared`]).
pub(crate) fn ahead() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_PC_RENDER_GO_AHEAD").is_ok_and(|v| v.trim() == "1"))
}

/// What can go the old way for a while, to tell in one run what the new one saves (`old=` in `engine/turns.rs`): what `LARP_PC_RENDER_EXACT_WAITS=0`,
/// `LARP_PC_RENDER_LEAN_LISTS=0`, `LARP_PC_RENDER_HAND_ALL=1` and no `LARP_PC_RENDER_GO_AHEAD` do for the whole run. (Each is asked for anew in front of every command or list, and
/// either way is right behind the other.)
#[derive(Clone, Copy)]
pub(crate) enum Old {
    Waits = 1,
    Lists = 2,
    Depth = 4,
    /// Ray Reconstruction runs on the engine's queue, and all behind it waits ([`super::overlap`]). The window keeps the queue it has.
    End = 8,
    /// Every dispatch stands behind what waits ([`super::spared`]).
    Ahead = 16,
}

static OLD: AtomicU8 = AtomicU8::new(0);

/// The bits for `old=waits`, `lists`, `depth`, `end`, `ahead` or `all`.
pub(crate) fn old_by(what: &str) -> Option<u8> {
    Some(match what {
        "waits" => Old::Waits as u8,
        "lists" => Old::Lists as u8,
        "depth" => Old::Depth as u8,
        "end" => Old::End as u8,
        "ahead" => Old::Ahead as u8,
        "all" => Old::Waits as u8 | Old::Lists as u8 | Old::Depth as u8 | Old::End as u8 | Old::Ahead as u8,
        _ => return None,
    })
}

pub(crate) fn go_old(bits: u8) {
    OLD.store(bits, Relaxed);
}

pub(super) fn is_old(what: Old) -> bool {
    OLD.load(Relaxed) & what as u8 != 0
}

/// The waits in front of the next command.
#[derive(Default)]
pub(crate) struct Waits(Vec<Wait>);

impl Waits {
    pub(crate) fn add(&mut self, w: Wait) {
        if self.0.iter().any(|o| o.covers(&w)) {
            return;
        }
        self.0.retain(|o| !w.covers(o));
        if let Some((o, both)) = self.0.iter_mut().find_map(|o| o.with(&w).map(|both| (o, both))) {
            *o = both;
        } else if self.0.len() == MOST {
            self.all();
        } else {
            self.0.push(w);
        }
    }

    /// For everything.
    pub(crate) fn all(&mut self) {
        self.0.clear();
        self.0.push(Wait::FULL);
    }

    pub(crate) fn none(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn each(&self) -> impl Iterator<Item = &Wait> {
        self.0.iter()
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn api(&self) -> impl Iterator<Item = D3D12_GLOBAL_BARRIER> + '_ {
        self.0.iter().map(Wait::api)
    }

    /// For people: `all`, or the stages before and after with what they did to memory.
    #[cold]
    pub(crate) fn says(&self) -> String {
        if self.0.contains(&Wait::FULL) {
            return "all".into();
        }
        let each: Vec<String> = self.0.iter().map(|w| format!("{:x}:{:x}>{:x}:{:x}", w.sync[0], w.access[0], w.sync[1], w.access[1])).collect();
        each.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engines_waits_are_given_on_as_they_are_said() {
        let w = |s0, s1, a0, a1| Wait::of([s0, s1], [a0, a1]);
        // Shaders wrote, shaders read.
        assert_eq!(w(COMPUTE, PIXEL, WRITTEN, READ), Some(Wait { sync: [COMPUTE, PIXEL], access: [WRITTEN, READ] }));
        assert_eq!(w(COMPUTE, COMPUTE, WRITTEN, WRITTEN), Some(Wait::REWRITTEN));
        // Nothing waits, or nothing is waited for.
        assert_eq!(w(0, COMPUTE, NO_ACCESS, READ), None);
        assert_eq!(w(COMPUTE, 0, WRITTEN, NO_ACCESS), None);
        // Words nobody knows: everything.
        assert_eq!(w(0x4_0000, COMPUTE, WRITTEN, READ), Some(Wait::FULL));
        assert_eq!(w(COMPUTE, PIXEL, 0x4000, READ), Some(Wait::FULL));
        // A target that shaders read is another layout: the stages stay, the accesses are any.
        assert_eq!(w(0x40, PIXEL, 0x8, READ), Some(Wait { sync: [0x40, PIXEL], access: [0, 0] }));
        assert_eq!(w(COMPUTE, PIXEL, 0, READ).unwrap().access, [0, 0]);
        // Numbers of groups, and indices, are read by shaders too.
        let numbers = w(COMPUTE, INDIRECT, WRITTEN, NUMBERS).unwrap();
        assert_eq!((numbers.sync[1], numbers.access[1]), (INDIRECT | COMPUTE, NUMBERS | READ));
        let indices = w(COMPUTE, INDEX_INPUT, WRITTEN, 0x4).unwrap();
        assert_eq!((indices.sync[1], indices.access[1]), (INDEX_INPUT | VERTEX, 0x4 | READ));
    }

    #[test]
    fn known_bits_can_still_name_an_access_outside_its_stages() {
        assert_eq!(Wait::of([COPY, PIXEL], [WRITTEN, READ]), Some(Wait::FULL));
        assert_eq!(Wait::of([COMPUTE, PIXEL], [WRITTEN, NUMBERS]), Some(Wait::FULL));
        assert_eq!(Wait::of([COMPUTE, 0], [WRITTEN, READ]), Some(Wait::FULL));
    }

    #[test]
    fn every_stage_has_an_access_of_its_own() {
        // Direct3D refuses a list with one that has none, whatever the others do.
        assert_eq!(Wait::of([COMPUTE | INDIRECT, COMPUTE], [WRITTEN, READ]), Some(Wait::FULL));
        assert_eq!(Wait::of([COMPUTE | COPY, PIXEL], [WRITTEN, READ]), Some(Wait::FULL));
        assert_eq!(Wait::of([COMPUTE | PIXEL, PIXEL], [WRITTEN, READ]), Some(Wait { sync: [COMPUTE | PIXEL, PIXEL], access: [WRITTEN, READ] }));
        for w in [Wait::DISPATCHED, Wait::NUMBERS_READ, Wait::REWRITTEN, Wait::COPIED, Wait::FETCHED] {
            assert!((0..2).all(|i| valid(w.sync[i], w.access[i])) && w.goes_together(), "{w:x?}");
        }
    }

    #[test]
    fn behind_a_written_depth_comes_a_depth_or_anything_is_said_on_both_sides() {
        // Direct3D refuses a list with any other access behind one, those of buffers too.
        let behind = |sync, access| Wait::of([0x20, sync], [DEPTH_WRITTEN, access]).unwrap();
        for (sync, access) in [(ALL, COMMON), (PIXEL, READ), (COMPUTE, CONSTANTS), (INDEX_INPUT, 0x4), (INDIRECT, NUMBERS), (ALL, CONSTANTS | DEPTH_READ)] {
            assert_eq!(behind(sync, access).access, [COMMON; 2], "{sync:x} {access:x}");
        }
        assert_eq!(behind(0x20, DEPTH_WRITTEN | DEPTH_READ).access, [DEPTH_WRITTEN, DEPTH_WRITTEN | DEPTH_READ]);
        // Nor does one get there when two waits become one.
        let mut both = Waits::default();
        both.add(behind(ALL, DEPTH_READ));
        both.add(Wait { sync: [0x20, ALL], access: [NUMBERS, CONSTANTS] });
        assert_eq!(both.0.len(), 2);
    }

    #[test]
    fn shader_reads_of_indices_and_arguments_count_on_both_sides() {
        for (stage, access, shader) in [(INDEX_INPUT, 4, VERTEX), (VERTEX, 1, VERTEX), (INDIRECT, NUMBERS, COMPUTE)] {
            let before = Wait::of([stage, COMPUTE], [access, WRITTEN]).unwrap();
            assert_eq!((before.sync[0], before.access[0]), (stage | shader, access | READ));
            let after = Wait::of([COMPUTE, ALL], [WRITTEN, access]).unwrap();
            assert_eq!((after.sync[1], after.access[1]), (ALL, access | READ));
        }
    }

    #[test]
    fn waits_of_one_place_become_few_and_none_is_lost() {
        let mut all = Waits::default();
        let one = Wait::of([COMPUTE, COMPUTE], [WRITTEN, READ]).unwrap();
        all.add(one);
        all.add(one);
        assert_eq!(all.0, [one]);
        all.add(Wait::of([COMPUTE, COMPUTE], [WRITTEN, WRITTEN]).unwrap());
        assert_eq!(all.0, [Wait { sync: [COMPUTE; 2], access: [WRITTEN, READ | WRITTEN] }]);
        // Other stages: beside it.
        all.add(Wait::of([COMPUTE, PIXEL], [WRITTEN, READ]).unwrap());
        assert_eq!(all.0.len(), 2);
        // All shaders' covers both.
        all.add(Wait::of([SHADING, SHADING], [WRITTEN, READ | WRITTEN]).unwrap());
        assert_eq!(all.0.len(), 1);
        all.add(Wait::FULL);
        assert_eq!(all.0, [Wait::FULL]);
        all.add(one);
        assert_eq!(all.0, [Wait::FULL]);
        all.clear();
        assert!(all.none());
        for i in 0..=MOST as u32 {
            all.add(Wait { sync: [1 << [2, 3, 4, 5, 6, 7, 9][i as usize], 0x400], access: [0, 0] });
        }
        assert_eq!(all.0, [Wait::FULL]);
    }
}
