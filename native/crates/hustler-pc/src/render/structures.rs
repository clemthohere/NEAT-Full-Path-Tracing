//! The recorder's part of [`super::super::rays`]: structures are built, brought up to date, made smaller, and bound.
use std::sync::atomic::AtomicBool;

use super::super::micromaps::Moved;
use super::super::micromaps_bake::RECORD;
use super::super::rays::{self, ALLOW_COMPACTION, ALLOW_UPDATE, Built, Geometry, Inputs, MORE, NOWHERE, NearSnapshot, NearStats, PACKED_HEAD, Program as Step, SMALL_HEAD, TOP};
use super::super::{micromaps, paths, pictures, records, tape, written};
use super::*;

/// Room for builds to work in, at first. A build that needs more gets it.
const BENCH: u64 = 32 << 20;
/// Threads of a group of our programs, and what one thread of the unpacking of triangles does.
const THREADS: u32 = 64;
const TRIANGLES_A_THREAD: u32 = 2;

/// Memory of the card's for what lies between the engine's data and a structure: unpacked triangles and corners, the builder's own notes, and
/// the sizes structures can be made smaller to. What one build wrote there is of no use to the next.
pub(super) struct Bench {
    buffer: ID3D12Resource,
    va: u64,
    bytes: u64,
    used: u64,
}

/// A structure the engine wants built.
struct Job {
    of: Inputs,
    to: u64,
    /// It is there already and its corners moved.
    again: bool,
    /// The engine's buffer that takes the size it can be made smaller to (0: none).
    size_to: usize,
    of_file: bool,
}

/// Where a [`Merge`] reads its source instances from.
#[derive(Clone, Copy)]
enum MergeSource {
    /// Unmodified engine instance list in title memory (built in the same `Recorder::structures` batch).
    Engine(Inputs),
    /// GPU-owned snapshot buffer (`Rays::near_cache`) captured from an earlier `SCENES[1]` build batch.
    Snapshot { va: u64, count: u32 },
}

/// Instances of another structure merged behind this one's own (`more` of `shaders/rays.hlsl`).
#[derive(Clone, Copy)]
struct Merge {
    /// Unmodified engine instance list or GPU-owned snapshot to read from.
    source: MergeSource,
    /// 0: unfiltered copy (`cap == source.count`); non-zero: compact-copy only matching small props into `cap` slots.
    mask_want: u32,
    /// Slots reserved behind the target structure's own instances.
    cap: u32,
}

/// The words one of our programs is given.
#[derive(Clone, Copy)]
struct Given {
    all: [u32; 25],
    count: u32,
}

impl Given {
    fn new(words: &[&[u32]]) -> Given {
        let mut given = Given { all: [0; 25], count: 0 };
        for &w in words.iter().copied().flatten() {
            given.all[given.count as usize] = w;
            given.count += 1;
        }
        given
    }
}

/// One of our programs, with what it reads and writes.
struct Run {
    step: Step,
    words: Given,
    from: [u64; 2],
    to: u64,
    /// The second thing it writes, if it does.
    beside: u64,
    /// The materials' records, if it reads them.
    records: u64,
    /// The other list of instances, if it reads one.
    known: u64,
    groups: u32,
}

/// Geometry that is kept for later ([`super::super::micromaps`]): from where, to where in their memory, and how much.
struct Keep {
    from: ID3D12Resource,
    at: u64,
    to: u64,
    bytes: u64,
}

/// Raw `SCENES[1]` instance descriptors copied into a `Rays`-owned snapshot slot for cross-batch `OF_SUN` merges.
struct SnapshotCopy {
    from: ID3D12Resource,
    at: u64,
    to: ID3D12Resource,
    bytes: u64,
}

/// Batch-local decode sharing for packed indices and small corners (Tequila v1.0.0 @ 6c821b9,
/// after VK v0.9.2 #20, GPL-3.0-or-later). Only indices into the current `unpacking` vec are kept,
/// never GPU addresses across flushes.
struct Decodes {
    slots: [[[u32; 2]; 256]; 2],
    v2: bool,
}

impl Default for Decodes {
    fn default() -> Self {
        Self { slots: [[[0; 2]; 256]; 2], v2: rays::rt_v2() }
    }
}

impl Decodes {
    /// Returns `(output_va, shared)`. Only an exact match against a live producer in `runs`
    /// whose destination address satisfies `allow` can hit.
    #[allow(clippy::too_many_arguments)]
    fn output(
        &mut self,
        runs: &mut Vec<Run>,
        step: Step,
        from: u64,
        words: [u32; 5],
        allow: impl Fn(u64) -> bool,
        reserve: impl FnOnce() -> u64,
        opt: bool,
    ) -> (u64, bool) {
        debug_assert!(matches!(step, Step::Triangles | Step::Corners));
        if opt {
            let index = (from.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 56) as usize;
            let slot = &mut self.slots[usize::from(step == Step::Corners)][index];
            let find = |i: u32| {
                runs.get(i as usize).filter(|run| {
                    run.step == step
                        && run.from[0] == from
                        && run.words.count == 5
                        && run.words.all[..5] == words
                        && allow(run.to)
                })
            };
            if let Some(run) = find(slot[0]) {
                return (run.to, true);
            }
            if self.v2 {
                if slot[1] != slot[0]
                    && let Some(run) = find(slot[1])
                {
                    slot.swap(0, 1);
                    return (run.to, true);
                }
                slot[1] = slot[0];
            }
            slot[0] = runs.len() as u32;
        }
        let to = reserve();
        let per_group = if step == Step::Triangles { THREADS * TRIANGLES_A_THREAD } else { THREADS };
        let groups = words[0].div_ceil(per_group);
        runs.push(Run {
            step,
            words: Given::new(&[&words]),
            from: [from; 2],
            to,
            beside: 0,
            records: 0,
            known: 0,
            groups,
        });
        (to, false)
    }
}

/// Builds that can run beside each other, and what has to run before them.
#[derive(Default)]
struct Batch {
    unpacking: Vec<Run>,
    decodes: Decodes,
    /// What reads the same as the builds.
    beside: Vec<Run>,
    keeps: Vec<Keep>,
    snapshots: Vec<SnapshotCopy>,
    builds: Vec<Build>,
    sizes: Vec<Size>,
}

/// Where a smaller size goes: into this buffer of the engine's, from the bench.
struct Size {
    buffer: ID3D12Resource,
    to: u64,
    bench: ID3D12Resource,
    from: u64,
}

struct Build {
    to: u64,
    of: Inputs,
    again: bool,
    /// Instances, where they are on the card.
    instances: u64,
    geometries: Vec<D3D12_RAYTRACING_GEOMETRY_DESC>,
    notes: u64,
    /// Where on the bench its smaller size goes, and the engine's buffer for that.
    size: Option<(u64, usize)>,
    /// Its double with micromaps moves along, or in its place; and what it works in.
    double: Option<(Moved, u64)>,
}

/// An address on the card as our programs take one: on 16 bytes, and what is left of it.
fn split(va: u64) -> (u64, u32) {
    (va & !15, (va & 15) as u32)
}

impl Recorder {
    /// The engine builds structures: for each its record (its sizes, the buffer for its smaller size, what it is made of), where it goes, and
    /// whether it is there already (empty: none of them).
    ///
    /// # Safety
    /// As [`Recorder::begin`]; records of the engine's.
    pub(crate) unsafe fn build(&mut self, records: &[usize], to: &[u64], again: &[u8]) {
        let job = |(i, (&record, &to)): (usize, (&usize, &u64))| {
            let again = again.get(i).is_some_and(|&a| a != 0);
            // SAFETY: the caller's.
            let (of, size_to) = unsafe { (get::<Inputs>(record + 0x28), get::<usize>(record + 0x20)) };
            let small = !again && of.kind != TOP && of.flags & ALLOW_COMPACTION != 0;
            Job { of, to, again, size_to: if small { size_to } else { 0 }, of_file: false }
        };
        let jobs: Vec<Job> = records.iter().zip(to).enumerate().map(job).collect();
        // SAFETY: the caller's.
        unsafe { self.structures(&jobs) };
    }

    /// The engine unpacks structures of the game's files: they are built out of the geometry that came with them.
    ///
    /// # Safety
    /// As [`Self::build`].
    pub(crate) unsafe fn unpack(&mut self, to: &[u64], records: &[usize]) {
        let known = records.iter().zip(to).filter(|(record, to)| **record != 0 && **to != 0);
        // SAFETY: the caller's.
        let jobs: Vec<Job> =
            known.map(|(&record, &to)| Job { of: unsafe { get(record + 0x28) }, to, again: false, size_to: 0, of_file: true }).collect();
        // SAFETY: the caller's.
        unsafe { self.structures(&jobs) };
    }

    /// The engine makes structures smaller: from where, to where.
    ///
    /// # Safety
    /// As [`Recorder::begin`].
    pub(crate) unsafe fn make_small(&mut self, from: &[u64], to: &[u64]) {
        // SAFETY: the caller's, all the way down.
        unsafe {
            if from.is_empty() || !self.shared().rays.on() || !self.begin() {
                return;
            }
            self.barriers();
            self.traces();
            let r = self.shared();
            let list = self.list();
            self.mark(clock::STRUCTURES, || "structures for rays".into());
            self.tracker.memory();
            self.tracker.emit(&list);
            for (&from, &to) in from.iter().zip(to) {
                let (Some((_, Some(source))), Some((room, _))) = (r.rays.at(from), r.rays.found(to)) else {
                    r.why("a structure to be made smaller that was never built, or has no memory of ours");
                    continue;
                };
                if source.flags & ALLOW_COMPACTION == 0 || source.small {
                    r.why("a structure to be made smaller that was not built for it");
                    self.structures(&[Job { of: Inputs::of_nothing(), to, again: false, size_to: 0, of_file: false }]);
                    continue;
                }
                debug_assert!(room != 0);
                list.CopyRaytracingAccelerationStructure(to, from, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_COMPACT);
                r.rays.made_small(from, to);
                r.rays.counts.made_small.fetch_add(1, Relaxed);
            }
            r.views.structures_built(to.iter().map(|&to| (to, false)));
            rays::barrier(&list);
            self.tracker.memory();
            self.worked = true;
        }
    }

    /// What the open list does reads or changes structures ([`super::recorder::Open::traces`]).
    fn traces(&mut self) {
        if let Some(open) = &mut self.open {
            open.traces = true;
        }
    }

    /// The structure an entry of a table names. One that was never built is one with nothing in it.
    ///
    /// # Safety
    /// As [`Recorder::begin`].
    pub(super) unsafe fn structure_of(&mut self, n: usize, i: usize, entry: u32) -> u64 {
        self.traces();
        let r = self.shared();
        // SAFETY: the caller's.
        match unsafe { self.structure_named(n, i, entry) } {
            Some(at) if r.rays.at(at).is_some_and(|(_, built)| built.is_some()) => at,
            // (Nothing is shown there, or nobody built it.)
            other => {
                if let Some(at) = other
                    && r.rays.on()
                {
                    r.why_of("a structure for rays that was not built", || format!("{at:#x}"));
                }
                r.rays.nothing
            }
        }
    }

    /// The address in the record there, whether something is built at it or not.
    ///
    /// # Safety
    /// As [`Recorder::begin`].
    pub(super) unsafe fn structure_named(&mut self, n: usize, i: usize, entry: u32) -> Option<u64> {
        // SAFETY: the caller's; a record of ours has eight words.
        let at = unsafe {
            let record = self.cell(n, i, entry).record;
            if record == 0 { None } else { records::structure_of(&get::<records::Words>(record as usize)) }
        };
        at.filter(|&at| at != 0)
    }

    unsafe fn structures(&mut self, jobs: &[Job]) {
        // SAFETY: the caller's, all the way down.
        unsafe {
            if jobs.is_empty() || !self.shared().rays.on() || !self.begin() {
                return;
            }
            self.barriers();
            self.traces();
            let r = self.shared();
            let mut batch = Batch::default();
            let since = Instant::now();
            let completed = self.completed(jobs);
            // If `OF_SUN` is not in the same `builds()` call as `SCENES[1]`, snapshot `SCENES[1]`'s raw engine
            // instance descriptors into a `Rays`-owned GPU ring slot so `OF_SUN`'s separate batch can safely merge them.
            let snapshot_near = paths::sun_small_props()
                .filter(|&[sun, _]| !jobs.iter().any(|j| j.to == sun && j.of.kind == TOP && j.of.count != 0))
                .map(|[_, near]| near);
            let mut pending_snapshot: Option<(usize, NearSnapshot)> = None;
            // (Those of instances that are built.)
            let mut tops = Vec::new();
            for job in jobs {
                let more = completed.iter().flatten().find(|&&(to, _)| to == job.to).map(|&(_, more)| more);
                let done = self.prepare(&mut batch, job, more);
                if done.is_ok() && job.of.kind == TOP {
                    tops.push(job.to);
                    if snapshot_near == Some(job.to)
                        && job.of.count != 0
                        && pending_snapshot.is_none()
                        && let Some((slot, to_buf, va)) = r.rays.reserve_near_slot()
                    {
                        let count = job.of.count.min(MORE);
                        let bytes = 64 * u64::from(count);
                        let address = r.space.title_address(job.of.at);
                        self.reach("a ray structure's input", address, bytes);
                        self.reads_at(address, bytes);
                        if let Some((from, at)) = r.space.place(address).filter(|_| r.space.room(address) >= bytes) {
                            let stats = (!SUN_MERGED_LOGGED.load(Relaxed)).then(|| count_near_0x04(r, job.of, None).0).flatten();
                            batch.snapshots.push(SnapshotCopy { from: from.clone(), at, to: to_buf, bytes });
                            pending_snapshot = Some((slot, NearSnapshot { source: job.to, count, va, frame: r.rays.now(), compute_queue: self.compute_queue, stats }));
                        }
                    }
                }
                if let Err(why) = done {
                    r.why(&why);
                    // Rays may come to it nevertheless: then there is nothing in it.
                    if empty_instead(&job.of, r.rays.at(job.to), r.rays.least) {
                        let _ = self.prepare(&mut batch, &Job { of: Inputs::of_nothing(), to: job.to, again: false, size_to: 0, of_file: false }, None);
                    }
                }
            }
            self.finish(&mut batch);
            if let Some((slot, snap)) = pending_snapshot {
                r.rays.publish_near_slot(slot, snap);
            }
            let there = jobs.iter().filter(|j| r.rays.at(j.to).is_some_and(|(_, built)| built.is_some()));
            r.views.structures_built(there.map(|j| (j.to, tops.contains(&j.to))));
            paths::built(&tops, r.rays.now());
            if jobs.iter().any(|j| j.of.kind == TOP && paths::blinks(j.to, j.of.count, r.rays.now())) {
                r.why("things that rays to the lamps can hit went and came back within some frames");
            }
            if jobs.iter().any(|j| j.of.kind == TOP) {
                self.micromaps();
            }
            r.rays.counts.recording.fetch_add(since.elapsed().as_nanos() as u64, Relaxed);
            if listing::scene() {
                for job in jobs.iter().filter(|j| j.of.kind == TOP) {
                    let mut instances = vec![0u8; 64 * job.of.count as usize];
                    if r.space.read(r.space.title_address(job.of.at), instances.as_mut_ptr(), instances.len() as u64) {
                        listing::lay(format!("-top-{:x}.bin", job.to), instances);
                    }
                }
            }
            if pictures::filming() {
                let of = |r: Option<(u64, u64)>| r.map_or([0; 2], |(address, count)| [address, count]);
                let ([shown, shown_count], [rows, count]) = (of(r.views.shown_records()), of(written::rows()));
                let on_card = |a: u64| if a == 0 { 0 } else { r.space.va(r.space.title_address(a)) };
                pictures::film_note(pictures::Note::Records, &[r.rays.now(), on_card(shown), shown_count, on_card(rows), count]);
                for job in jobs.iter().filter(|j| j.of.kind == TOP) {
                    let mut instances = vec![0u8; 64 * job.of.count as usize];
                    if r.space.read(r.space.title_address(job.of.at), instances.as_mut_ptr(), instances.len() as u64) {
                        pictures::film_list(job.to, &instances);
                    }
                }
            }
            if listing::on() {
                let pipe = if self.compute_queue { Pipe::Async } else { Pipe::Compute };
                let what: Vec<String> = jobs.iter().map(|j| format!("{:#x}{} of {}", j.to, if j.again { " again" } else { "" }, j.of.count)).collect();
                self.write_down(pipe, &format!("structures {}", what.join(", ")), None, None, None);
            }
        }
    }

    /// Which structures get instances of another besides their own ([`paths::completed`] and [`paths::sun_small_props`]), if there is room.
    /// Both pairs read unmodified source buffers (`jobs` or a GPU-owned snapshot), so there is no cyclic dependency even if `OF_SUN == OF_LAMPS`.
    fn completed(&self, jobs: &[Job]) -> [Option<(u64, Merge)>; 2] {
        const WHY_LAMPS: &str = "things the lamps' rays meet, for which the probes' structure has no room";
        let lamps = paths::completed().and_then(|[near, more]| self.merge_pair(jobs, near, more, 0, MORE, WHY_LAMPS));
        let sun = paths::sun_small_props().and_then(|[sun, near]| self.sun_merge(jobs, sun, near));
        [lamps, sun]
    }

    fn merge_pair(&self, jobs: &[Job], target: u64, source: u64, mask_want: u32, max_cap: u32, why: &'static str) -> Option<(u64, Merge)> {
        let job = |to: u64| jobs.iter().find(|j| j.to == to && j.of.kind == TOP && j.of.count != 0);
        let (first, second) = (job(target)?, job(source)?);
        let r = self.shared();
        // (The engine asked how big it gets, and was told more: `Rays::sizes_of`.)
        let some = second.of.at_most(MORE);
        let want_cap = if mask_want == 0 { some.count } else { some.count.min(max_cap) };
        let (needs, room) = (r.rays.sizes(&first.of.and(want_cap), &[])[0], r.rays.found(target).map_or(0, |(room, _)| room));
        if needs <= room {
            if mask_want == 0 && some.count < second.of.count {
                r.example(why, 4, || format!("{} and {} instances take {needs} bytes of {room}", first.of.count, second.of.count));
                r.why(why);
            }
            // (Of too many the last ones stay out, the same in every frame.)
            return Some((target, Merge { source: MergeSource::Engine(some), mask_want, cap: want_cap }));
        }
        let fit = fit_instances(&r.rays, first.of, want_cap, room);
        r.example(why, 4, || {
            format!("{} and {} instances take {needs} bytes of {room} (keeping {fit})", first.of.count, second.of.count)
        });
        r.why(why);
        // (When filtering with `mask_want != 0`, keep scanning `some` so all candidates up to `MORE` are checked and compacted into `fit` slots.)
        let merged = if mask_want == 0 { second.of.at_most(fit) } else { some };
        (fit > 0).then_some((target, Merge { source: MergeSource::Engine(merged), mask_want, cap: fit }))
    }

    /// Compacts non-duplicate `0x04` small props from `SCENES[1]` (`near`) into `OF_SUN` (`sun`), supporting both
    /// same-batch builds and cross-batch / cross-queue builds via `Rays`'s 4-slot GPU snapshot ring.
    fn sun_merge(&self, jobs: &[Job], sun: u64, near: u64) -> Option<(u64, Merge)> {
        const WHY_SUN: &str = "small props of the probes' structure, for which the sun's shadow structure has no room";
        const SUN_SMALL_PROPS_CAP: u32 = 1024;
        let job = |to: u64| jobs.iter().find(|j| j.to == to && j.of.kind == TOP && j.of.count != 0);
        let first = job(sun)?;
        let r = self.shared();
        let sun_queue = if self.compute_queue { "async" } else { "graphics" };
        let (same_batch, used_cached_near, near_queue, near_count, source, snap_stats, same_batch_of) = match job(near) {
            Some(second) => {
                let some = second.of.at_most(MORE);
                (true, false, sun_queue, some.count, MergeSource::Engine(some), None, Some(second.of))
            }
            None => match r.rays.near_snapshot(near, r.rays.now(), self.compute_queue) {
                Some(snap) => (
                    false,
                    true,
                    if snap.compute_queue { "async" } else { "graphics" },
                    snap.count,
                    MergeSource::Snapshot { va: snap.va, count: snap.count },
                    snap.stats,
                    None,
                ),
                None => {
                    if !SUN_CHECK_LOGGED.swap(true, Relaxed) {
                        let lamps = paths::OF_LAMPS.load(Relaxed);
                        tracing::info!(
                            sun = format_args!("{sun:#x}"),
                            near = format_args!("{near:#x}"),
                            lamps = format_args!("{lamps:#x}"),
                            same_batch = false,
                            used_cached_near = false,
                            sun_queue,
                            near_queue = "none",
                            sun_before = first.of.count,
                            near_count = 0u32,
                            cap = 0u32,
                            room = r.rays.found(sun).map_or(0, |(room, _)| room),
                            needs = 0u64,
                            result = "no_cached_near_yet",
                            "sun_merge_check"
                        );
                    }
                    return None;
                }
            },
        };
        let want_cap = near_count.min(SUN_SMALL_PROPS_CAP);
        let (needs, room) = (r.rays.sizes(&first.of.and(want_cap), &[])[0], r.rays.found(sun).map_or(0, |(room, _)| room));
        let cap = if needs <= room {
            want_cap
        } else {
            let fit = fit_instances(&r.rays, first.of, want_cap, room);
            r.example(WHY_SUN, 4, || format!("{} and {near_count} instances take {needs} bytes of {room} (keeping {fit})", first.of.count));
            r.why(WHY_SUN);
            fit
        };
        let result = if cap > 0 { "merged" } else { "no_room" };
        let log_first = !SUN_CHECK_LOGGED.swap(true, Relaxed);
        let log_merged = cap > 0 && !SUN_MERGED_LOGGED.swap(true, Relaxed);
        if log_first || log_merged {
            let lamps = paths::OF_LAMPS.load(Relaxed);
            let (stats, dedup) = match same_batch_of {
                Some(of) => count_near_0x04(r, of, Some(first.of)),
                None => (snap_stats, None),
            };
            let s = stats.unwrap_or_default();
            let valid = s.total_0x04.saturating_sub(s.lamp_owned_0x04).saturating_sub(s.bad_blas_0x04);
            let expected_added = dedup.map(|d| valid.saturating_sub(d));
            tracing::info!(
                sun = format_args!("{sun:#x}"),
                near = format_args!("{near:#x}"),
                lamps = format_args!("{lamps:#x}"),
                same_batch,
                used_cached_near,
                sun_queue,
                near_queue,
                sun_before = first.of.count,
                near_count,
                cap,
                room,
                needs,
                near_0x04_total = s.total_0x04,
                near_0x04_lamp_owned = s.lamp_owned_0x04,
                near_0x04_bad_blas = s.bad_blas_0x04,
                near_0x04_dedup = ?dedup,
                near_0x04_expected_added = ?expected_added,
                result,
                "sun_merge_check"
            );
        }
        (cap > 0).then_some((sun, Merge { source, mask_want: 0x04, cap }))
    }

    /// Keeps all that rays can hit for files beside the frame's list, if it is wanted ([`listing::rays`]).
    ///
    /// # Safety
    /// As [`Recorder::begin`].
    pub(crate) unsafe fn keep_rays(&mut self) {
        // SAFETY: the caller's; buffers that live as long as the renderer.
        unsafe {
            if !listing::scene() || !self.begin() {
                return;
            }
            listing::lay("-structures.txt".into(), self.shared().rays.text().into_bytes());
            if !listing::rays() {
                return;
            }
            self.barriers();
            self.traces();
            let (list, r) = (self.list(), self.shared());
            self.tracker.memory();
            self.tracker.emit(&list);
            for (end, buffer, bytes) in r.rays.all() {
                listing::keep(&list, &r.device, end.into(), buffer, 0, bytes);
            }
            listing::lay("-past.txt".into(), r.rays.past().into_bytes());
            self.tracker.memory();
            self.worked = true;
        }
    }

    /// The card's address of bytes of the engine's (0: they are nowhere).
    fn on_card(&mut self, address: u64, len: u64) -> u64 {
        let space = &self.shared().space;
        let address = space.title_address(address);
        self.reach("a ray structure's input", address, len);
        self.reads_at(address, len);
        space.va(address)
    }

    /// Sees to it that the empty bench has room for so much.
    pub(super) unsafe fn room_on_bench(&mut self, bytes: u64) -> Result<(), String> {
        // SAFETY: the caller's.
        unsafe { self.make_room(&mut Batch::default(), bytes, 0) }
    }
    pub(super) fn bench_buffer(&self) -> (ID3D12Resource, u64) {
        let b = self.bench.as_ref().expect("a bench");
        (b.buffer.clone(), b.va)
    }

    /// Room on the bench, which was seen to have it.
    pub(super) fn bench(&mut self, bytes: u64) -> u64 {
        let b = self.bench.as_mut().expect("a bench");
        let at = b.used;
        b.used = (at + bytes).next_multiple_of(256);
        debug_assert!(b.used <= b.bytes);
        b.va + at
    }

    /// Adds a job to those that can run beside each other. What is in the way of it runs first. (`more`: the instances of another structure, which come
    /// into this one behind its own.)
    unsafe fn prepare(&mut self, batch: &mut Batch, job: &Job, more: Option<Merge>) -> Result<(), String> {
        let r = self.shared();
        let all = &r.rays;
        let top = job.of.kind == TOP;
        // SAFETY: the caller's: geometry the engine has described.
        let geometries = unsafe { job.of.geometries() };
        let (room, before) = all.found(job.to).ok_or_else(|| {
            const WHY: &str = "a structure without memory of ours";
            r.example(WHY, 12, || {
                let triangles: u32 = geometries.iter().map(Geometry::triangles).sum();
                let kind = if top { "instances" } else { "geometries" };
                let how = if job.of_file { "of a file" } else if job.again { "brought up to date" } else { "built" };
                format!("{:#x}, {how}, of {} {kind} with {triangles} triangles, flags {:#x}: {}", job.to, job.of.count, job.of.flags, all.whereabouts(job.to))
            });
            WHY
        })?;
        let more = more
            .map(|m| {
                let (va, count) = match m.source {
                    MergeSource::Engine(src) => (self.on_card(src.at, 64 * u64::from(src.count)), src.count),
                    MergeSource::Snapshot { va, count } => (va, count),
                };
                (va, count, m.mask_want, m.cap)
            })
            .filter(|m| m.0 != 0 && m.3 != 0);
        let of = job.of.and(more.map_or(0, |m| m.3));
        let sum = job.of.sum(&geometries);
        // (One of instances never is: as many as it was built with would have to be there, and nobody looks at that.)
        if top && job.again {
            r.why("a structure of instances the engine wants brought up to date: it is built anew");
        }
        let again = job.again && !top && before.is_some_and(|b| b.sum == sum && b.flags & ALLOW_UPDATE != 0);
        let rt_v2 = rays::rt_v2();
        // Skip `GetRaytracingAccelerationStructurePrebuildInfo` on identical bottom-level `PERFORM_UPDATE` refits:
        // for `!top`, `before.sum == sum` guarantees geometry count, flags, formats, and vertex/index counts match.
        let cached_scratch = if !top && again && rt_v2 {
            let s = all.update_scratch(job.to);
            if s != 0 { s } else { before.map_or(0, |b| b.sizes[2]) }
        } else {
            0
        };
        let (sizes, update_scratch, notes) = if cached_scratch != 0 {
            let prev_sizes = before.map_or([0, 0, cached_scratch], |b| b.sizes);
            (prev_sizes, cached_scratch, cached_scratch.max(256).next_multiple_of(256))
        } else {
            let sizes = match before {
                // (With the same sum it is made of the same: the driver says the same, too.)
                Some(b) if again && tape::on() => b.sizes,
                // (Asked now: what the engine was told once may have been for fewer instances.)
                _ => all.sizes(&of, &geometries),
            };
            if !again && sizes[0] > room {
                return Err("a structure that takes more than its memory".into());
            }
            (sizes, if top { 0 } else { sizes[2] }, sizes[if again { 2 } else { 1 }].max(256).next_multiple_of(256))
        };

        // Where everything is, before anything is written down of it.
        let instances = if top { self.on_card(job.of.at, 64 * u64::from(job.of.count)) } else { 0 };
        if top && job.of.count != 0 && instances == 0 {
            return Err("a structure whose instances are nowhere".into());
        }
        let mut places = Vec::with_capacity(geometries.len());
        for g in &geometries {
            let [numbers, corners] = g.bytes();
            let numbers_at = if g.counts().0 != 0 { self.on_card(g.numbers_at(), numbers) } else { 0 };
            // (What says how to read small corners lies in front of them.)
            let head = if g.small() { SMALL_HEAD } else { 0 };
            let corners_at = match if corners != 0 { self.on_card(g.corners_at() - head, head + corners) } else { 0 } {
                0 => 0,
                at => at + head,
            };
            if numbers != 0 && g.counts().0 != 0 && numbers_at == 0 || corners != 0 && corners_at == 0 {
                return Err("a structure whose triangles are nowhere".into());
            }
            places.push([numbers_at, corners_at]);
        }

        if top && crash::on() {
            // SAFETY: the caller's.
            unsafe { self.look_at(job) };
        }
        // (An entry with the micromaps that is there already: the structure moves, or is built anew in its place.)
        let stays = |entry: &u32| again || before.is_some_and(|b| b.sum == sum) && all.micromaps().is_some_and(|m| m.stays(*entry, &geometries));
        let moves = if top { None } else { all.leaf_of(job.to).filter(stays) };
        let of_double = moves.zip(all.micromaps()).map_or(0, |(entry, m)| m.notes(entry).next_multiple_of(256));
        let descriptions = if top { 64 * u64::from(of.count) } else { 0 };
        let needs = notes + of_double + 512 + descriptions + geometries.iter().map(|g| g.unpacked().iter().sum::<u64>()).sum::<u64>();
        // SAFETY: the caller's.
        unsafe { self.make_room(batch, needs, job.to) }?;
        let mut build = Build { to: job.to, of, again, instances, geometries: Vec::with_capacity(geometries.len()), notes: 0, size: None, double: None };
        let triangles: u32 = geometries.iter().map(Geometry::triangles).sum();
        // (The word behind the triangles is the entry of the leaves.)
        let kept = if top { 4 * u64::from(of.count) } else { 4 * (geometries.len() as u64 + 3) + 4 * u64::from(triangles) };
        let leafy = geometries.iter().filter(|g| !g.solid()).map(Geometry::triangles).sum();
        let is = Built { flags: job.of.wanted(), sum, sizes, small: again && before.is_some_and(|b| b.small), of: [of.count, triangles, leafy], file: job.of_file };
        // SAFETY: the caller's.
        let leaf = all.micromaps().filter(|_| !top && !again && moves.is_none()).and_then(|m| unsafe { m.wants(&job.of, &geometries) });
        let entry = moves.or(leaf.as_ref().map(|l| l.entry));
        let place = all.built(job.to, is, kept, top, entry);
        if rt_v2 {
            all.set_update_scratch(job.to, update_scratch);
        }
        // An updatable BLAS keeps its unpacked 16-bit index buffers across refits (skip when `leaf` copies unpacked bytes from `self.bench`).
        let use_ib_cache = rt_v2 && !top && (is.flags & ALLOW_UPDATE) != 0 && leaf.is_none();
        if !top && (!again || !use_ib_cache) {
            all.clear_cached_ibs(job.to);
        }
        let double = moves.zip(all.micromaps()).and_then(|(entry, m)| m.moves(entry, !again, all.now()));

        let mut first = 0;
        for (i, (g, &[mut numbers_at, mut corners_at])) in geometries.iter().zip(&places).enumerate() {
            let [numbers, corners] = g.unpacked();
            if numbers != 0 {
                let key = (g.numbers_at(), g.triangles(), g.counts().1, g.turned());
                let hit = (use_ib_cache && again).then(|| all.cached_ib_hit(job.to, i, key, numbers, self.number)).flatten();
                if let Some(va) = hit {
                    numbers_at = va;
                } else {
                    let (from, at) = split(numbers_at);
                    let end = self.end_of(g.numbers_at(), at);
                    let words = [g.triangles(), at, end, g.counts().1, u32::from(g.turned())];
                    let list_number = self.number;
                    let bench_bounds = leaf.is_some().then(|| self.bench.as_ref().map(|b| (b.va, b.bytes))).flatten();
                    let (output, shared) = batch.decodes.output(
                        &mut batch.unpacking,
                        Step::Triangles,
                        from,
                        words,
                        |to| bench_bounds.is_none_or(|(va, len)| to.checked_sub(va).is_some_and(|off| off + numbers <= len)),
                        || {
                            let own = use_ib_cache.then(|| all.cached_ib(job.to, i, key, numbers, false, list_number)).flatten();
                            own.map_or_else(|| self.bench(numbers), |(va, _)| va)
                        },
                        rt_v2,
                    );
                    if shared && use_ib_cache {
                        all.forget_cached_ib(job.to, i);
                    }
                    numbers_at = output;
                }
            } else if g.turned() {
                r.why("a geometry whose triangles are turned and not packed");
            }
            if corners != 0 {
                let (from, at) = split(corners_at - SMALL_HEAD);
                let end = self.end_of(g.corners_at() - SMALL_HEAD, at);
                let words = [g.counts().1, at, end, g.stride() as u32, 0];
                let bench_bounds = leaf.is_some().then(|| self.bench.as_ref().map(|b| (b.va, b.bytes))).flatten();
                let (output, _) = batch.decodes.output(
                    &mut batch.unpacking,
                    Step::Corners,
                    from,
                    words,
                    |to| bench_bounds.is_none_or(|(va, len)| to.checked_sub(va).is_some_and(|off| off + corners <= len)),
                    || self.bench(corners),
                    rt_v2,
                );
                corners_at = output;
            }
            // (Rows of four floats, in the record itself.)
            let rows = match g.transform() {
                0 => [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                // SAFETY: the caller's.
                at => unsafe { get(at as usize) },
            };
            let moved = if g.transform() == 0 {
                0
            } else {
                let (at, to) = self.room(48, 16);
                // SAFETY: room for them.
                unsafe { to.cast::<[f32; 12]>().write_unaligned(rows) };
                r.views.tables.va + at
            };
            build.geometries.push(g.for_card([moved, numbers_at, corners_at]));
            if let Some(leaf) = leaf.as_ref().filter(|l| place != NOWHERE && !l.places.is_empty()) {
                let unpacked = [numbers != 0, corners != 0];
                let plain = [g.numbers_at(), g.corners_at()];
                for (part, at) in [numbers_at, corners_at].into_iter().enumerate().filter(|p| p.1 != 0) {
                    let bytes = if unpacked[part] { g.unpacked()[part] } else { g.bytes()[part] };
                    let from = if unpacked[part] {
                        self.bench.as_ref().and_then(|b| {
                            let off = at.checked_sub(b.va)?;
                            (off + bytes <= b.bytes).then(|| (b.buffer.clone(), off))
                        })
                    } else {
                        let address = r.space.title_address(plain[part]);
                        r.space.place(address).filter(|_| r.space.room(address) >= bytes).map(|(buffer, at)| (buffer.clone(), at))
                    };
                    match from {
                        Some((from, at)) => batch.keeps.push(Keep { from, at, to: leaf.places[i][part], bytes }),
                        None => {
                            r.why("leaves whose geometry lies in two buffers");
                            all.micromaps().inspect(|m| m.without(leaf.entry));
                        }
                    }
                }
            }
            if place != NOWHERE {
                let ((from, at), (others, numbers_from)) = (split(corners_at), split(numbers_at));
                let here = if g.counts().1 == 0 { 0 } else { g.triangles() };
                let words = Given::new(&[
                    &rows.map(f32::to_bits),
                    &[here, first, i as u32, geometries.len() as u32],
                    &[g.corners_format(), if g.small() { 12 } else { g.stride() as u32 }, at, g.counts().1],
                    &[g.number_bytes(), numbers_from, place, triangles, entry.unwrap_or(NOWHERE)],
                ]);
                let of_nothing = r.nothing.va;
                let from = [if from == 0 { of_nothing } else { from }, if others == 0 { of_nothing } else { others }];
                batch.beside.push(Run { step: Step::Positions, words, from, to: all.pool(), beside: 0, records: 0, known: 0, groups: here.div_ceil(THREADS).max(1) });
            }
            first += g.triangles();
        }
        if top && job.of.count != 0 {
            let (table, [low, high, entries]) = all.places();
            let (from, at) = split(instances);
            // (For the leaves: where the records of the materials are.)
            let known = r.views.records().filter(|_| !micromaps::blind(r.rays.now()));
            let (address, bytes) = known.map_or((0, 0), |(address, count)| (address, RECORD * count));
            let (records, records_at) = split(if address != 0 && all.micromaps().is_some() { self.on_card(address, bytes) } else { 0 });
            let bytes = if records != 0 { bytes.min(r.space.room(r.space.title_address(address))) as u32 } else { 0 };
            let leaves = all.micromaps().map_or(0, |m| m.list().1);
            let of_leaves = [leaves, records_at, records_at + bytes];
            let words = Given::new(&[&[job.of.count, at, place, low, high, entries], &of_leaves, &[0, 0, 0, 0]]);
            let beside = self.bench(descriptions);
            build.instances = beside;
            let run = Run { step: Step::Instances, words, from: [from, table], to: all.pool(), beside, records, known: 0, groups: job.of.count.div_ceil(THREADS) };
            if let Some((second, count, mask_want, cap)) = more {
                let ((known, known_at), (from, at)) = ((from, at), split(second));
                let words = Given::new(&[&[count, at, place, low, high, entries], &of_leaves, &[job.of.count, known_at, mask_want, cap]]);
                batch.unpacking.push(Run { step: Step::More, words, from: [from, table], known, groups: 1, ..run });
            }
            batch.unpacking.push(run);
        }
        build.notes = self.bench(notes);
        build.double = double.map(|d| (d, self.bench(of_double)));
        if job.size_to != 0 {
            build.size = Some((self.bench(8), job.size_to));
        }
        batch.builds.push(build);

        let c = &all.counts;
        if top {
            c.of_instances.fetch_add(1, Relaxed);
            c.instances.fetch_add(of.count.into(), Relaxed);
        } else {
            if again { &c.updated } else { &c.built }.fetch_add(1, Relaxed);
            c.anew.fetch_add(u64::from(job.again && !again), Relaxed);
            c.of_files.fetch_add(u64::from(job.of_file), Relaxed);
            c.triangles.fetch_add(triangles.into(), Relaxed);
        }
        Ok(())
    }

    /// What the instances of a structure name that the builder must not see ([`crash`]): read from the card's memory, slowly.
    unsafe fn look_at(&self, job: &Job) {
        let r = self.shared();
        for i in 0..job.of.count {
            let mut d = [0u32; 16];
            // SAFETY: our own words; memory that was seen to be there.
            if !unsafe { r.space.read(r.space.title_address(job.of.at + 64 * u64::from(i)), d.as_mut_ptr().cast(), 64) } {
                r.why("instances that cannot be read");
                return;
            }
            let at = u64::from(d[14]) | u64::from(d[15]) << 32;
            let bad = match r.rays.at(at) {
                Some((_, Some(built))) if built.flags & !0x3f == 0 => None,
                Some((_, Some(_))) => Some("an instance of a structure with odd flags"),
                Some((_, None)) => Some("an instance of a structure nobody built"),
                None if at == 0 => Some("an instance of no structure"),
                None if r.rays.holds(at) => Some("an instance of a structure that was given back or never taken"),
                None => Some("an instance of a structure that is not ours"),
            };
            if let Some(why) = bad {
                r.why_of(why, || format!("{i} of {} for {:#x}: {d:x?}", job.of.count, job.to));
            }
            if d[..12].iter().any(|f| f & 0x7f80_0000 == 0x7f80_0000) {
                r.why_of("an instance that lies nowhere", || format!("{i} of {} for {:#x}: {d:x?}", job.of.count, job.to));
            }
        }
    }

    /// How far a program of ours may read from an address of the engine's on, counted from the 16 bytes it lies in (`at` behind them).
    fn end_of(&self, address: u64, at: u32) -> u32 {
        let space = &self.shared().space;
        (space.room(space.title_address(address)) + u64::from(at)).min(0xffff_fff0) as u32 & !3
    }

    /// Sees to it that the bench has room for a build. (`to`: what is built there twice is built one after the other.)
    unsafe fn make_room(&mut self, batch: &mut Batch, bytes: u64, to: u64) -> Result<(), String> {
        let full = self.bench.as_ref().is_none_or(|b| b.used + bytes > b.bytes);
        if full || batch.builds.iter().any(|b| b.to == to) {
            // SAFETY: the caller's.
            unsafe { self.finish(batch) };
        }
        if self.bench.as_ref().is_none_or(|b| bytes > b.bytes) {
            let r = self.shared();
            let bytes = bytes.next_power_of_two().max(BENCH);
            let buffer = rays::own_buffer(&r.device, bytes)?;
            // SAFETY: a plain query.
            let va = unsafe { buffer.GetGPUVirtualAddress() };
            if let Some(old) = self.bench.replace(Bench { buffer, va, bytes, used: 0 }) {
                r.rays.no_longer(old.buffer);
            }
        }
        Ok(())
    }

    /// Records everything of a batch.
    unsafe fn finish(&mut self, batch: &mut Batch) {
        let mut batch = std::mem::take(batch);
        if let Some(b) = &mut self.bench {
            b.used = 0;
        }
        if batch.builds.is_empty() && batch.snapshots.is_empty() {
            return;
        }
        let r = self.shared();
        // The engine's processor reads the sizes some frames from now. Until then they say nothing.
        for (at, object) in batch.builds.iter().filter_map(|b| b.size) {
            // SAFETY: the caller's: a buffer of the engine's, whose memory is there.
            unsafe {
                let address = r.space.title_address(self.arguments_in(object, 0));
                self.reach("a ray structure's size", address, 8);
                if let Some(p) = r.space.pointer(address) {
                    p.cast::<u64>().write_unaligned(0);
                }
                let (Some((buffer, to)), Some(bench)) = (r.space.place(address), &self.bench) else {
                    r.why("a structure's smaller size has nowhere to go");
                    continue;
                };
                batch.sizes.push(Size { buffer: buffer.clone(), to, bench: bench.buffer.clone(), from: at - bench.va });
            }
        }
        // SAFETY: the caller's.
        if !unsafe { self.begin() } {
            return;
        }
        let list = self.list();
        self.mark(clock::STRUCTURES, || "structures for rays".into());
        self.tracker.memory();
        self.tracker.emit(&list);
        if batch.programs() {
            self.state = 0;
            self.sets[1] = Set::default();
        }
        let crumb = |b: &Build| {
            self.crumb(|| format!("build {:#x} kind {} of {} flags {:#x}{}", b.to, b.of.kind, b.of.count, b.of.wanted(), if b.again { " again" } else { "" }));
        };
        // SAFETY: the caller's list.
        unsafe { batch.write(&r.rays, &list, crumb) };
        self.tracker.memory();
        self.worked = true;
    }
}

impl Batch {
    /// Programs of ours run for it.
    fn programs(&self) -> bool {
        !self.unpacking.is_empty() || !self.beside.is_empty()
    }

    /// Writes all of it into a list that whatever it reads was waited for in. `says` is told of each build before that is written.
    ///
    /// # Safety
    /// A list that is open, on the thread that has it; buffers and structures that are there until the card is through with it.
    unsafe fn write(&self, rays: &Rays, list: &List, mut says: impl FnMut(&Build)) {
        let since = Instant::now();
        // SAFETY: the caller's; programs of ours, whose root signature has these parameters.
        unsafe {
            // (Those that only the programs for instances use are always something.)
            let (nothing, _) = rays.places();
            let (leaves, _, seen) = rays.micromaps().map_or((nothing, 0, rays.pool()), |m| m.list());
            let run = |runs: &[Run]| {
                if runs.is_empty() {
                    return;
                }
                let mut last = None;
                list.SetComputeRootShaderResourceView(5, leaves);
                list.SetComputeRootUnorderedAccessView(7, seen);
                for step in runs {
                    if last != Some(step.step) {
                        last = Some(step.step);
                        list.SetPipelineState(rays.program(step.step));
                    }
                    list.SetComputeRoot32BitConstants(0, &step.words.all[..step.words.count as usize], 0);
                    list.SetComputeRootShaderResourceView(1, step.from[0]);
                    list.SetComputeRootShaderResourceView(2, step.from[1]);
                    list.SetComputeRootUnorderedAccessView(3, step.to);
                    list.SetComputeRootUnorderedAccessView(4, if step.beside != 0 { step.beside } else { step.to });
                    list.SetComputeRootShaderResourceView(6, if step.records != 0 { step.records } else { nothing });
                    list.SetComputeRootShaderResourceView(8, if step.known != 0 { step.known } else { nothing });
                    list.Dispatch(step.groups, 1, 1);
                }
            };
            if self.programs() {
                list.SetComputeRootSignature(&rays.signature);
            }
            if !self.unpacking.is_empty() {
                run(&self.unpacking);
                if rays::rt_v2() {
                    rays::barrier_after_unpack(list, !self.keeps.is_empty());
                } else {
                    rays::barrier(list);
                }
                rays.counts.unpacked.fetch_add(self.unpacking.iter().filter(|r| !matches!(r.step, Step::Instances | Step::More)).count() as u64, Relaxed);
            }
            run(&self.beside);
            if let Some(m) = rays.micromaps() {
                for k in &self.keeps {
                    list.CopyBufferRegion(m.kept().resource(), k.to, &k.from, k.at, k.bytes);
                }
            }
            for s in &self.snapshots {
                list.CopyBufferRegion(&s.to, 0, &s.from, s.at, s.bytes);
            }
            for b in &self.builds {
                says(b);
                let flags = if b.again { rays.again(b.of.wanted()) } else { b.of.wanted() };
                let count = if b.of.kind == TOP { b.of.count } else { b.geometries.len() as u32 };
                let (to, kind, instances, source, notes) = (b.to, b.of.kind, b.instances, if b.again { b.to } else { 0 }, b.notes);
                let size = b.size.map(|(at, _)| D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC {
                    DestBuffer: at,
                    InfoType: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_COMPACTED_SIZE,
                });
                let build = move |list: &ID3D12GraphicsCommandList7, geometries: &[D3D12_RAYTRACING_GEOMETRY_DESC]| {
                    let desc = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                        DestAccelerationStructureData: to,
                        Inputs: rays::inputs(kind, flags, count, instances, geometries),
                        SourceAccelerationStructureData: source,
                        ScratchAccelerationStructureData: notes,
                    };
                    list.BuildRaytracingAccelerationStructure(&desc, size.as_ref().map(std::slice::from_ref));
                };
                if b.double.as_ref().is_none_or(|(d, _)| !d.alone) {
                    list.tell(&b.geometries, build, true);
                }
                if let Some((Moved { link, whole, .. }, notes)) = &b.double {
                    let (link, whole, notes) = (link.clone(), *whole, *notes);
                    let flags = if whole { link.flags() } else { rays.again(link.flags()) };
                    list.tell(&b.geometries, move |list, geometries: &[D3D12_RAYTRACING_GEOMETRY_DESC]| link.build(list, geometries, whole, flags, notes), true);
                }
            }
            rays::barrier(list);
            for s in &self.sizes {
                list.CopyBufferRegion(&s.buffer, s.to, &s.bench, s.from, 8);
            }
            if !self.sizes.is_empty() {
                rays::barrier(list);
            }
        }
        rays.counts.writing.fetch_add(since.elapsed().as_nanos() as u64, Relaxed);
    }
}

/// 1-shot telemetry flags: once on the first `OF_SUN` check while `sun_small_props()` is active, and once on the first successful merge.
static SUN_CHECK_LOGGED: AtomicBool = AtomicBool::new(false);
static SUN_MERGED_LOGGED: AtomicBool = AtomicBool::new(false);

/// Largest `0..want_cap` extra instances that still fit within `room` bytes of the target TLAS.
fn fit_instances(rays: &Rays, first: Inputs, want_cap: u32, room: u64) -> u32 {
    let base = rays.sizes(&first, &[])[0];
    if room < base {
        return 0;
    }
    let (mut lo, mut hi) = (0, want_cap);
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if rays.sizes(&first.and(mid), &[])[0] <= room {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// 1-shot CPU breakdown of `0x04` candidates in `near_of` (matching `want_filtered` in `shaders/rays.hlsl`),
/// plus optional exact translation deduplication count against `sun_of` when both are in the same batch.
fn count_near_0x04(r: &Renderer, near_of: Inputs, sun_of: Option<Inputs>) -> (Option<NearStats>, Option<u32>) {
    let near_n = near_of.count.min(MORE) as usize;
    let mut near_raw = vec![0u8; 64 * near_n];
    // SAFETY: `near_raw` has `64 * near_n` bytes; `space.read` bounds-checks title memory.
    if !unsafe { r.space.read(r.space.title_address(near_of.at), near_raw.as_mut_ptr(), near_raw.len() as u64) } {
        return (None, None);
    }
    let sun_pos = sun_of.and_then(|s| {
        let sun_n = s.count as usize;
        let mut sun_raw = vec![0u8; 64 * sun_n];
        // SAFETY: `sun_raw` has `64 * sun_n` bytes; `space.read` bounds-checks title memory.
        if !unsafe { r.space.read(r.space.title_address(s.at), sun_raw.as_mut_ptr(), sun_raw.len() as u64) } {
            return None;
        }
        let mut set = std::collections::HashSet::with_capacity(sun_n);
        for chunk in sun_raw.chunks_exact(64) {
            let w = |i: usize| u32::from_le_bytes(chunk[4 * i..4 * i + 4].try_into().unwrap());
            set.insert([w(3), w(7), w(11)]);
        }
        Some(set)
    });
    let mut stats = NearStats::default();
    let mut dedup = 0u32;
    for chunk in near_raw.chunks_exact(64) {
        let w = |i: usize| u32::from_le_bytes(chunk[4 * i..4 * i + 4].try_into().unwrap());
        let mask = w(12) >> 24;
        if (mask & 0x04) == 0 || (mask & 0x59) != 0 {
            continue;
        }
        stats.total_0x04 += 1;
        if (w(13) & 0xff_c000) != 0 {
            stats.lamp_owned_0x04 += 1;
            continue;
        }
        let blas = u64::from(w(14)) | u64::from(w(15)) << 32;
        if blas == 0 || !r.rays.at(blas).is_some_and(|(_, built)| built.is_some()) {
            stats.bad_blas_0x04 += 1;
            continue;
        }
        if let Some(ref set) = sun_pos
            && set.contains(&[w(3), w(7), w(11)])
        {
            dedup += 1;
        }
    }
    (Some(stats), sun_pos.map(|_| dedup))
}

/// Whether a structure with nothing in it is built where this one could not be. Not for one of instances: that would be a structure of triangles
/// where rays begin, which takes the card down. Whoever names it gets the empty one of instances ([`Recorder::structure_of`]). `there`: the room at the
/// place and what is built in it; `least`: what one with nothing in it takes.
fn empty_instead(of: &Inputs, there: Option<(u64, Option<Built>)>, least: u64) -> bool {
    of.kind != TOP && of.count != 0 && matches!(there, Some((room, None)) if room >= least)
}

/// (The least a packed buffer is, for a source that says nothing.)
const _: () = assert!(PACKED_HEAD == 12 && NOWHERE == u32::MAX);

#[cfg(test)]
mod tests {
    use super::*;

    /// Rays that come to a structure that could not be built find nothing, and go on. (Also in place of one of instances there was one of triangles.)
    #[test]
    fn only_in_place_of_triangles_is_there_one_with_nothing_in_it() {
        let (triangles, top) = (Inputs::new(rays::BOTTOM, 0, 3, 0), Inputs::new(TOP, 0, 3, 0));
        assert!(empty_instead(&triangles, Some((512, None)), 256));
        assert!(!empty_instead(&top, Some((512, None)), 256));
        // There is no room, one was built there before, or it was to have nothing in it itself.
        let before = Built { flags: 0, sum: 1, sizes: [256; 3], small: false, of: [1; 3], file: false };
        assert!([None, Some((128, None)), Some((512, Some(before)))].into_iter().all(|there| !empty_instead(&triangles, there, 256)));
        assert!(!empty_instead(&Inputs::of_nothing(), Some((512, None)), 256));
    }

    #[test]
    fn a_second_decode_requires_every_word_and_a_live_producer_after_flush() {
        let mut cache = Decodes { v2: true, ..Default::default() };
        let mut runs = Vec::new();
        for step in [Step::Triangles, Step::Corners] {
            for i in 0..5 {
                let a = [129, 4, 4096, 8, 0];
                let mut b = a;
                b[i] ^= 1;
                runs.clear();
                assert_eq!(cache.output(&mut runs, step, 16, a, |_| true, || 256, true), (256, false));
                assert_eq!(cache.output(&mut runs, step, 16, b, |_| true, || 512, true), (512, false));
                for (words, address) in [(a, 256), (b, 512)] {
                    assert_eq!(cache.output(&mut runs, step, 16, words, |_| true, || panic!("extra scratch"), true), (address, true));
                }
                runs.clear();
                assert_eq!(cache.output(&mut runs, step, 16, b, |_| true, || 768, true), (768, false));
                assert_eq!(cache.output(&mut runs, step, 16, a, |_| true, || 1024, true), (1024, false));
            }
        }
    }

    #[test]
    fn interleaved_decodes_share_only_live_outputs_and_their_scratch() {
        let measure = |v2: bool, distinct: u64| {
            let mut cache = Decodes { v2, ..Default::default() };
            let mut runs = Vec::new();
            let mut used = 0;
            for i in 0..192u64 {
                let k = i % distinct;
                let from = 0x1000_0000 + (k / 2) * 4096;
                let words = [512, (k % 2) as u32 * 4, 4096, 12, 0];
                cache.output(&mut runs, Step::Triangles, from, words, |_| true, || {
                    let at = used;
                    used += 6144;
                    at
                }, true);
            }
            (runs.len(), used)
        };
        let one_way = measure(false, 64);
        let two_way = measure(true, 64);
        assert!(two_way.0 < one_way.0);
        assert_eq!(two_way, (64, 64 * 6144));
        for v2 in [false, true] {
            assert_eq!(measure(v2, 192), (192, 192 * 6144));
        }
    }

    /// Regression test for `025-verify-v0182` (`E_INVALIDARG 0x80070057` on taped `Close()`):
    /// a `leaf.is_some()` BLAS that copies unpacked bytes out of `self.bench` must never reuse
    /// an earlier `ALLOW_UPDATE` BLAS's `ib_cache` VA from `Decodes`, which lay outside `self.bench`
    /// and turned `at - b.va` into an out-of-bounds `CopyBufferRegion` offset.
    #[test]
    fn leaf_decode_never_shares_an_ib_cache_output_outside_the_bench() {
        let mut cache = Decodes { v2: true, ..Default::default() };
        let mut runs = Vec::new();
        let from = 0x1000_0000u64;
        let words = [512, 0, 4096, 128, 0];
        let bytes = 3072u64;
        let ib_cache_va = 0x2000_0000u64;
        let bench_va = 0x8000_0000u64;
        let bench_len = 16384u64;
        let in_bench = |to: u64| to.checked_sub(bench_va).is_some_and(|off| off + bytes <= bench_len);

        // First BLAS (`leaf.is_none()`, `use_ib_cache = true`) unpacks into `ib_cache`.
        assert_eq!(cache.output(&mut runs, Step::Triangles, from, words, |_| true, || ib_cache_va, true), (ib_cache_va, false));
        // Second BLAS in the same batch (`leaf.is_some()`) needs a `bench` destination and must not hit `ib_cache_va`.
        let (leaf_va, shared) = cache.output(&mut runs, Step::Triangles, from, words, in_bench, || bench_va + 256, true);
        assert!(!shared && leaf_va == bench_va + 256 && in_bench(leaf_va));
        assert_eq!(runs.len(), 2);
        // A third `leaf.is_some()` BLAS in the same batch safely shares the `bench` output.
        assert_eq!(cache.output(&mut runs, Step::Triangles, from, words, in_bench, || panic!("extra bench"), true), (bench_va + 256, true));
        // A fourth `leaf.is_none()` BLAS can still share without allocating.
        let (any_va, any_shared) = cache.output(&mut runs, Step::Triangles, from, words, |_| true, || panic!("extra"), true);
        assert!(any_shared && (any_va == bench_va + 256 || any_va == ib_cache_va));
        assert_eq!(runs.len(), 2);
    }
}
