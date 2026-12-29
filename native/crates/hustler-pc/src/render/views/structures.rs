// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Persistent places whose record is of a structure for rays.
//!
//! A program that traces one structure has it bound: the recorder reads its address from the record (`structures.rs`). The rays of a lamp go through
//! the structure its light's record names, by the number of a place: that of the room it is in, of the things that move, or of one character. So
//! those places show their structures in the heap too, and the list of the raw views' shifts has a mark for them ([`SHIFT_STRUCTURE`]). The programs
//! written by hand trace a place with the mark only (`shows_structure` in `shaders/replace/trace_shadow_rays.hlsli`): what else a place may show,
//! read as a structure, hangs the card. Without the mark every one of these rays misses, and the lamp shines through everything in its room.
//!
//! A place shows its structure from the first time that is built until its memory is given back.
//!
//! `LARP_LAMP_RAYS=0`: none ever does. `set lamp_rays off` in a scene does the same, to compare.
use std::sync::OnceLock;
use std::sync::atomic::fence;

use larp_shader::emit::SHIFT_STRUCTURE;

use super::*;

/// A scene goes without.
static LEFT: AtomicBool = AtomicBool::new(false);

fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("LARP_LAMP_RAYS").map_or(true, |v| v.trim() != "0")) && !LEFT.load(Relaxed)
}

/// For a scene: `on` (as in play) or `off`. It counts from the next frame on.
pub(crate) fn try_out(value: &str) -> Result<(), String> {
    LEFT.store(
        match value {
            "on" => false,
            "off" => true,
            _ => return Err("it is on or off".into()),
        },
        Relaxed,
    );
    Ok(())
}

/// What the record of a place names.
struct Named {
    address: u64,
    /// The place's turn when it was written: in a later one it is of something else.
    turn: u32,
    shown: bool,
}

#[derive(Default)]
pub(super) struct Structures {
    by_place: HashMap<u32, Named>,
    /// The structures of instances that are there.
    built: HashSet<u64>,
    /// Slots that stopped showing a structure and wait [`kept`] frames before their descriptor is overwritten with null.
    /// `(ready_frame, place, turn, kind)`
    pub(super) pending_null: VecDeque<(u64, u32, u32, u32)>,
}

impl Structures {
    fn wants(&self, n: &Named) -> bool {
        wanted() && self.built.contains(&n.address)
    }
}

impl Views {
    fn named_structures(&self) -> MutexGuard<'_, Structures> {
        self.structures.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn same_turn(&self, place: u32, n: &Named) -> bool {
        self.turns[place as usize].load(Relaxed) == n.turn
    }

    /// Whether the place's own slot shows a structure.
    pub(crate) fn shows_structure(&self, place: u32) -> bool {
        self.named_structures().by_place.get(&place).is_some_and(|n| n.shown && self.same_turn(place, n))
    }

    /// If `place` currently shows a structure (or still awaits deferred nulling of one), marks it no longer shown and returns `true`.
    /// (Whoever calls has [`Places::making`] of `place`.)
    pub(super) fn take_shown_structure(&self, place: u32) -> bool {
        let mut all = self.named_structures();
        let shown = all
            .by_place
            .get_mut(&place)
            .filter(|n| self.same_turn(place, n))
            .is_some_and(|n| std::mem::replace(&mut n.shown, false));
        shown || all.pending_null.iter().any(|&(_, p, _, _)| p == place)
    }

    /// Clears the structure mark for `place` immediately and defers overwriting its descriptor with a null view for [`kept`] frames.
    /// (Whoever calls has [`Places::making`] of `place`.)
    pub(super) fn defer_structure_null(&self, place: u32, turn: u32, kind: u32) {
        // (The mark goes before the view does, and overwriting the live descriptor waits until no in-flight list reads it.)
        self.shifts.put(place, 0);
        fence(SeqCst);
        let mut all = self.named_structures();
        all.pending_null.retain(|&(_, p, _, _)| p != place);
        let ready_frame = self.now() + kept();
        all.pending_null.push_back((ready_frame, place, turn, kind));
    }

    /// The record of `slot` is of the structure at `address`. (Whoever writes it has [`Places::making`] of it.)
    pub(super) fn structure(&self, slot: u32, address: u64) {
        if Self::of_ring(slot) {
            // (The recorder binds those itself.)
            return self.null(slot, decode::BUFFER);
        }
        let was_shown = {
            let mut all = self.named_structures();
            let shown = if let Some(n) = all.by_place.get_mut(&slot).filter(|n| self.same_turn(slot, n)) {
                // (Written anew with the same: lists may be reading it.)
                if n.address == address {
                    return;
                }
                std::mem::replace(&mut n.shown, false)
            } else {
                false
            };
            shown || all.pending_null.iter().any(|&(_, p, _, _)| p == slot)
        };
        let turn = self.turn(slot, None);
        if was_shown {
            self.defer_structure_null(slot, turn, decode::BUFFER);
        } else {
            self.null(slot, decode::BUFFER);
        }
        if address != 0 {
            self.named_structures().by_place.insert(slot, Named { address, turn, shown: false });
            self.show_or_not(slot);
        } else {
            self.named_structures().by_place.remove(&slot);
        }
    }

    /// The place shows its structure if that is there, else nothing. (Whoever calls has [`Places::making`] of it.)
    fn show_or_not(&self, place: u32) {
        let (address, shown, turn) = {
            let mut all = self.named_structures();
            let Some(n) = all.by_place.get(&place).filter(|n| self.same_turn(place, n)) else { return };
            let (address, wants, turn) = (n.address, all.wants(n), n.turn);
            let n = all.by_place.get_mut(&place).expect("just seen");
            if std::mem::replace(&mut n.shown, wants) == wants {
                return;
            }
            if wants {
                all.pending_null.retain(|&(_, p, _, _)| p != place);
            }
            (address, wants, turn)
        };
        if !shown {
            self.defer_structure_null(place, turn, decode::BUFFER);
            return;
        }
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_UNKNOWN,
            ViewDimension: D3D12_SRV_DIMENSION_RAYTRACING_ACCELERATION_STRUCTURE,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { RaytracingAccelerationStructure: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_SRV { Location: address } },
        };
        for h in [&self.plain, &self.seen] {
            // SAFETY: the address of a structure in our own heap. (The title's address of one is the card's.)
            unsafe { self.device.CreateShaderResourceView(None, Some(&desc), h.at(place)) };
        }
        // (And comes after it.)
        fence(SeqCst);
        self.shifts.put(place, SHIFT_STRUCTURE);
        self.counts.structures.fetch_add(1, Relaxed);
    }

    /// Structures are built by a list that is recorded now: where, and whether of instances. Only those are for programs to trace.
    pub(crate) fn structures_built(&self, all: impl Iterator<Item = (u64, bool)>) {
        let mut places = Vec::new();
        {
            let mut known = self.named_structures();
            let mut changed = HashSet::new();
            for (address, of_instances) in all {
                if if of_instances { known.built.insert(address) } else { known.built.remove(&address) } {
                    changed.insert(address);
                }
            }
            if !changed.is_empty() {
                places.extend(known.by_place.iter().filter(|(_, n)| changed.contains(&n.address)).map(|(&place, _)| place));
            }
        }
        self.show_all(&places);
    }

    /// A frame has ended. `stands`: whether something is built at an address yet.
    pub(crate) fn structures_frame(&self, stands: impl Fn(u64) -> bool) {
        let now = self.now();
        let (places, nulls): (Vec<u32>, Vec<(u32, u32, u32)>) = {
            let mut known = self.named_structures();
            known.built.retain(|&address| stands(address));
            known.by_place.retain(|&place, n| self.same_turn(place, n));
            let places = known.by_place.iter().filter(|(_, n)| known.wants(n) != n.shown).map(|(&place, _)| place).collect();
            let mut nulls = Vec::new();
            while known.pending_null.front().is_some_and(|&(ready_frame, ..)| ready_frame <= now) {
                let (_, place, turn, kind) = known.pending_null.pop_front().expect("just seen");
                nulls.push((place, turn, kind));
            }
            (places, nulls)
        };
        self.show_all(&places);
        for (place, turn, kind) in nulls {
            let _making = self.places.making(place);
            if self.turns.get(place as usize).is_some_and(|t| t.load(Relaxed) == turn) && !self.shows_structure(place) {
                self.null(place, kind);
            }
        }
    }

    fn show_all(&self, places: &[u32]) {
        for &place in places {
            let _making = self.places.making(place);
            self.show_or_not(place);
        }
    }

    pub(super) fn structures_line(&self) -> String {
        let known = self.named_structures();
        let shown = known.by_place.values().filter(|n| n.shown).count();
        format!(
            "{} places name structures for rays and {shown} show them ({} times one began to), {} structures of instances are there",
            known.by_place.len(),
            self.counts.structures.load(Relaxed),
            known.built.len()
        )
    }
}
