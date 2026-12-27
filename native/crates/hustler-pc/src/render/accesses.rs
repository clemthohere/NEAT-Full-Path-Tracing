// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! What a dispatch of the engine's can touch, by what its program is given: for [`super::super::spared`].
use super::super::spared::{Access, Bytes};
use super::*;

/// With longer tables than this it is not worth looking: such a program is given everything there is.
const LONGEST: u32 = 2048;

/// What the program has of an entry of a table.
#[derive(Clone, Copy)]
enum Has {
    /// A view for reading, or for writing.
    Reads,
    Writes,
    /// The number of a view it may use either way.
    Either,
    /// The address of bytes. (Its number is not taken: if it shows a texture, the program does not get at it.)
    Address,
}

impl Recorder {
    /// Everything the dispatch whose arguments have just been set is given that the card can write. `None`: nobody knows.
    ///
    /// Left out are structures for rays with their triangles: those are built by commands of our own, which wait for everything and are waited for.
    ///
    /// # Safety
    /// As [`Recorder::dispatch`], behind [`Recorder::arguments`].
    pub(super) unsafe fn accesses(&mut self, pipe: Pipe, plan: &Arc<Plan>) -> Option<Arc<Access>> {
        // SAFETY: the caller's, all the way down.
        unsafe {
            let roots = pipe.roots(self.ctx)?;
            let key = (Arc::as_ptr(plan) as usize, [0, 1, 2, 3].map(|i| self.tables[1][i].stamp));
            let of_tables = match self.touches.get(&key) {
                Some(known) => known.clone(),
                None => {
                    let found = self.of_tables(&roots, plan).map(Arc::new);
                    self.touches.insert(key, found.clone());
                    found
                }
            }?;
            if plan.stages.iter().all(|s| s.root_srvs.is_empty() && s.root_uavs.is_empty()) {
                return Some(of_tables);
            }
            let (r, mut all) = (self.shared(), Access::clone(&of_tables));
            let (_, _, shader, unordered) = pipe.values();
            for stage in &plan.stages {
                for (views, (first, count), values, writes) in
                    [(&stage.root_srvs, roots.shader, shader, false), (&stage.root_uavs, roots.unordered, unordered, true)]
                {
                    for v in views {
                        if v.slot == paths::tables::WORLD {
                            return None;
                        }
                        let i = v.slot.wrapping_sub(first);
                        if i < count {
                            // (Nobody says how long it is: as far as the buffer goes that lies there on the card.)
                            let address = r.space.title_address(ctx!(self, values + 8 * usize::from(i)));
                            all.bytes(address, if address == 0 { 0 } else { r.space.room(address) }, writes);
                        }
                    }
                }
            }
            Some(Arc::new(all))
        }
    }

    /// Where the card reads the numbers of groups of a dispatch.
    pub(super) fn numbers_at(&self, address: u64) -> Bytes {
        let address = self.r.space.title_address(address);
        [address, address + 12]
    }

    unsafe fn of_tables(&mut self, roots: &Roots, plan: &Plan) -> Option<Access> {
        // (It takes views by numbers it finds in memory, or it is written by hand and the pack does not say.)
        if !plan.named {
            return None;
        }
        let mut all = Access::default();
        // SAFETY: the caller's.
        unsafe {
            for stage in &plan.stages {
                let addresses = stage.raw_srvs.iter().map(|v| (v.slot, v.entry)).chain(stage.cbvs.iter().map(|v| (v.slot, v.entry)));
                let views = |runs: &'_ [Run], has: Has| -> Vec<(u8, u32, Has)> { runs.iter().flat_map(|run| &run.views).map(|(_, v)| (v.slot, v.entry, has)).collect() };
                let named = addresses.map(|(slot, entry)| (slot, entry, Has::Address)).chain(views(&stage.srvs, Has::Reads)).chain(views(&stage.uavs, Has::Writes));
                for (slot, entry, has) in named {
                    if let Some(i) = roots.table_at(slot) {
                        self.of_entry_of(&mut all, i, entry, has)?;
                    }
                }
                for slot in stage.words.iter().flat_map(|w| &w.from).filter_map(|&(_, from)| if let Source::Table { slot, .. } = from { Some(slot) } else { None }) {
                    if let Some(i) = roots.table_at(slot) {
                        self.of_table(&mut all, i, slot, plan, &stage.halves)?;
                    }
                }
            }
        }
        Some(all)
    }

    /// The program is given the whole table: what it takes of it as [`Recorder::looks_up`] has it.
    unsafe fn of_table(&mut self, all: &mut Access, i: usize, slot: u8, plan: &Plan, halves: &[(u8, u32)]) -> Option<()> {
        let count = match self.tables[1][i].run {
            NONE => self.tables[1][i].cells.len() as u32,
            // SAFETY: a layout of the engine's.
            run => match u32::from(unsafe { get::<u16>(self.tables[1][i].layout + 8) }) {
                // (As many views as the engine likes.)
                0 => return None,
                said => said.min(TITLE.saturating_sub(run)),
            },
        };
        if count > LONGEST {
            return None;
        }
        for entry in 0..count {
            let numbered = plan.slot_entries.binary_search(&(slot, entry)).is_ok() || halves.binary_search(&(slot, entry)).is_ok();
            let has = if numbered { Has::Either } else { Has::Address };
            // SAFETY: the caller's.
            unsafe { self.of_entry_of(all, i, entry, has)? };
        }
        Some(())
    }

    unsafe fn of_entry_of(&mut self, all: &mut Access, i: usize, entry: u32, has: Has) -> Option<()> {
        // SAFETY: the caller's.
        unsafe {
            let c = self.cell(1, i, entry);
            if c.record == 0 {
                return Some(());
            }
            let views = &self.shared().views;
            let (texture, (_, len, unordered)) = if c.slot == NONE { (0, (0, 0, false)) } else { (views.texture_in(c.slot), views.bytes_in(c.slot)) };
            if texture != 0 {
                match has {
                    Has::Address => {}
                    Has::Writes => all.stored.push(texture),
                    Has::Reads | Has::Either => all.textures.push(texture),
                }
                return Some(());
            }
            if let Some((address, len)) = views.bytes_shown(c.record) {
                all.bytes(address, len, unordered && matches!(has, Has::Writes | Has::Either) || matches!(has, Has::Writes));
                return Some(());
            }
            // (Left is a texture of the files, or nothing. But a draw's own view that none was made for can be of any texture, and bytes nobody can
            // name any more are still bytes.)
            (len == 0 && c.va == 0 && (c.slot != NONE || matches!(has, Has::Address))).then_some(())
        }
    }
}
