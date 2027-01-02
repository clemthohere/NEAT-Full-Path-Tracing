//! The recorder's part of the path traced light ([`super::super::paths`]): programs of ours before and behind dispatches of the engine's.
use std::sync::PoisonError;

use super::*;
use crate::render::paths::passes::{self, Own, Program, Scenes, groups};
use crate::render::paths::{self, Role, World, told};
use crate::render::rays;

/// What this recorder has done of ours since its segment began.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Done {
    /// The lamps, the sun and the sky were taken over; the light of the frame was asked for.
    lit: bool,
    gathered: bool,
    /// What the engine's own rays of the sun read of the materials was taken over.
    noted: bool,
    /// Where the engine's shadow of the sun is was taken over, and what its glass and its water read: ours is laid over these two.
    sunlit: bool,
    glass: bool,
    water: bool,
    /// Which of the engine's lamps are ours is known, and told to its own rays to them.
    told: bool,
    /// What the haze had without the engine's lamps is kept.
    hazed: bool,
    /// The engine was told what our mirrors show.
    wanted: bool,
}

impl Done {
    /// Nothing of ours runs beside this one: its first of a kind had it.
    pub(super) fn nothing_for(self, role: Role) -> bool {
        role == Role::HazeLamps && (self.hazed || !paths::fine())
    }
}

/// A program of ours, and its groups.
type Step = (Program, [u32; 3]);

const ONCE: [u32; 3] = [1; 3];
/// Of `tellWanted`: 128 each of the 32768 things that can stand somewhere.
const TELL: [u32; 3] = [256, 1, 1];

fn every([w, h]: [u32; 2]) -> [u32; 3] {
    [w, h, 1]
}

impl Recorder {
    /// Notes the engine's probe and sun shadow structures, even while path tracing is off.
    ///
    /// # Safety
    /// See [`Recorder::begin`].
    pub(super) unsafe fn note_scenes_for(&mut self, pipe: Pipe, role: Role) {
        // SAFETY: the caller's.
        unsafe {
            match role {
                Role::Probes => self.note_scenes(pipe),
                Role::SunRays => self.note_sun(pipe, 3),
                Role::SunRaysUntiled => self.note_sun(pipe, 2),
                _ => {}
            }
        }
    }

    /// Before a dispatch of the engine's that ours has to do with, its tables being bound already.
    ///
    /// # Safety
    /// See [`Recorder::begin`]; a list is open.
    pub(super) unsafe fn before(&mut self, list: &List, pipe: Pipe, role: Role) {
        use Program::*;
        if self.done.nothing_for(role) {
            return;
        }
        let Some((world, own)) = paths::there() else { return };
        let Some(picture) = paths::picture() else { return };
        self.ours();
        let full = every(groups(picture, 8));
        // SAFETY: the caller's, all the way down.
        unsafe {
            // (Only the second gather has what cloth is like at hand, and it may come behind our light: it is for the next frame's.)
            if role == Role::GatherB {
                self.beside_theirs(list, pipe, &world, own, &[(Cloth, ONCE)], false);
            }
            match role {
                Role::Probes => {
                    self.beside_theirs(list, pipe, &world, own, &[(Records, ONCE)], false);
                }
                Role::Lights if !std::mem::replace(&mut self.done.lit, true) => {
                    // LampsMask, Sky, SkyFine, Clouds and TheirHaze are mutually independent after LampsBegin; LampsCopy reads LampsMask.
                    let steps = [(LampsBegin, ONCE), (LampsMask, [64, 1, 1]), (Sky, [4, 4, 1]), (SkyFine, [32, 32, 1]), (Clouds, [32, 32, 1]), (TheirHaze, [1, 2, 1]), (LampsCopy, [4, 1, 1])];
                    self.beside_theirs(list, pipe, &world, own, &steps, false);
                }
                // (Each time: the tables may move from frame to frame.)
                Role::Materials => _ = self.beside_theirs(list, pipe, &world, own, &[(Materials, ONCE)], false),
                Role::Series => _ = self.beside_theirs(list, pipe, &world, own, &[(Series, ONCE)], false),
                Role::SunRays | Role::SunRaysUntiled if !std::mem::replace(&mut self.done.noted, true) => {
                    _ = self.beside_theirs(list, pipe, &world, own, &[(SunRecords, ONCE)], false);
                }
                Role::LampRays => {
                    self.note_lamps(pipe);
                    if paths::running() && !self.done.told {
                        let steps = [(LampsNoneYet, ONCE), (LampsKnownYet, [16, 1, 1]), (LampsTold, every(groups(picture, 64)))];
                        self.done.told = self.beside_theirs(list, pipe, &world, own, &steps, false);
                    }
                }
                Role::LampShadows => _ = self.beside_theirs(list, pipe, &world, own, &[(NightInputs, ONCE)], false),
                Role::HazeLamps | Role::Haze if paths::running() && paths::fine() && !std::mem::replace(&mut self.done.hazed, true) => {
                    self.beside_theirs(list, pipe, &world, own, &[(MistBefore, full)], false);
                }
                Role::SunFirst if paths::running() => self.done.sunlit = self.beside_theirs(list, pipe, &world, own, &[(SunInputs, ONCE)], false),
                Role::GatherA | Role::GatherB if !std::mem::replace(&mut self.done.gathered, true) => {
                    let Some(scenes) = self.scenes() else {
                        paths::rests();
                        return;
                    };
                    if !paths::begins() {
                        return;
                    }
                    // (The kinds of its last gather read the same things by other registers.)
                    let steps = if role == Role::GatherA {
                        [(PictureA, full), (LampsSameA, [4, 1, 1]), (BeginA, ONCE), (PaintA, full)]
                    } else {
                        [(PictureB, full), (LampsSameB, [4, 1, 1]), (BeginB, ONCE), (PaintB, full)]
                    };
                    if self.beside_theirs(list, pipe, &world, own, &steps, true) {
                        self.traced(list, &world, own, &scenes, picture, Frame::Light);
                    } else {
                        paths::rests();
                    }
                }
                Role::Glass if paths::running() => {
                    let Some(scenes) = self.scenes() else { return };
                    self.done.glass = self.beside_theirs(list, pipe, &world, own, &[(GlassInputs, full)], true);
                    if self.done.glass {
                        self.traced(list, &world, own, &scenes, picture, Frame::Glass);
                    }
                }
                Role::Water if paths::running() => {
                    let Some(scenes) = self.scenes() else { return };
                    self.done.water = self.beside_theirs(list, pipe, &world, own, &[(WaterBegin, ONCE), (WaterInputs, full)], true);
                    if self.done.water {
                        self.traced(list, &world, own, &scenes, picture, Frame::Water);
                    }
                }
                _ => {}
            }
        }
    }

    /// Behind one, or where it would have been.
    ///
    /// # Safety
    /// As [`Self::before`].
    pub(super) unsafe fn behind(&mut self, list: &List, pipe: Pipe, role: Role) {
        use Program::*;
        let done = self.done;
        match role {
            Role::SunLast => self.done.sunlit = false,
            Role::Glass => self.done.glass = false,
            Role::Water => self.done.water = false,
            Role::LampTiles => self.done.told = false,
            Role::Haze => self.done.hazed = false,
            Role::MirrorRays | Role::MirrorRaysUnsorted => self.done.wanted = true,
            Role::HazeLamps => return,
            _ => {}
        }
        if !paths::running() {
            return;
        }
        let Some((world, own)) = paths::there() else { return };
        let Some(picture) = paths::picture() else { return };
        self.ours();
        let full = every(groups(picture, 8));
        // (The volume has a column for 16 x 16 pixels: 120 x 68 for a picture of 1920 x 1088. Past its edges the programs return at once.)
        let volume = every(groups(picture, 128));
        let [x, y, _] = world.size.mist();
        let steps: &[Step] = match role {
            Role::SunLast if done.sunlit => {
                if let Some(scenes) = self.scenes() {
                    // SAFETY: the caller's.
                    unsafe { self.traced(list, &world, own, &scenes, picture, Frame::Sun) };
                }
                return;
            }
            Role::Haze if paths::fine() => &[(FarLamps, [16, 1, 1]), (FogLight, full), (MistLamps, volume), (AirKnown, ONCE)],
            Role::HazeSlices if paths::fine() => &[(MistSums, [x, y, 1]), (FogSlices, volume)],
            Role::Haze => &[(FarLamps, [16, 1, 1]), (FogLight, full), (AirKnown, ONCE)],
            Role::HazeSlices => &[(FogSlices, volume)],
            Role::Light => &[(PutLight, full), (PutWaves, every(groups(picture, 16)))],
            Role::Matter => &[(Matter, full)],
            Role::Gleam => &[(PutGleam, full)],
            Role::GleamBlur => &[(PutGleamBlur, full)],
            Role::Cones => &[(WideCone, full)],
            Role::ProbePlaces if Role::OfProbes.skipped() => &[(NoProbes, [64, 32, 1])],
            Role::Probes if Role::OfProbes.skipped() => &[(NoHits, [257, 1, 1])],
            Role::MirrorTiles if Role::OfMirrors.skipped() => &[(NoTiles, ONCE)],
            Role::PaneTiles if Role::OfMirrors.skipped() => &[(NoPanes, ONCE)],
            // (Once is enough: it has these rays for the glass and the water too.)
            Role::MirrorRays if !done.wanted => &[(TellWanted, TELL)],
            Role::MirrorRaysUnsorted if !done.wanted => &[(TellWantedUnsorted, TELL)],
            Role::Glass if done.glass => &[(GlassPut, full)],
            Role::Water if done.water => &[(WaterPut, full)],
            Role::LampTiles if done.told => &[(LampsTaken, every(groups(picture, 64)))],
            Role::LampTiles => &[(LampsNone, ONCE), (LampsKnown, [16, 1, 1]), (LampsTaken, every(groups(picture, 64)))],
            _ => return,
        };
        // SAFETY: the caller's.
        unsafe { self.beside_theirs(list, pipe, &world, own, steps, false) };
    }

    /// Runs programs of ours with the tables of the engine's dispatch. `false`: there are none.
    /// `then_ours`: our own traced pass runs right next (which emits its own barrier before starting, Tequila v2.0.0 `4f18400f`).
    unsafe fn beside_theirs(&mut self, list: &List, pipe: Pipe, world: &World, own: &Own, steps: &[Step], then_ours: bool) -> bool {
        let fast = paths::fast_barriers();
        // SAFETY: the caller's; every program runs with the root signature and the plan it was made with.
        unsafe {
            let Some(roots) = self.tables_now(pipe) else { return false };
            self.world = world.va;
            // (What the engine said waits says nothing of ours: they wait for everything, and what comes behind them does.)
            self.tracker.memory();
            self.tracker.emit(list);
            for (i, &(program, [x, y, z])) in steps.iter().enumerate() {
                if fast && i > 0 && !beside_the_last(program) {
                    passes::done(list);
                }
                let Some(given) = own.given(program) else { return false };
                self.mark(kind_of(program.name()), || format!("paths: {}", program.name()));
                let state = own.state(program);
                self.state = state.as_raw() as usize;
                list.SetPipelineState(state);
                self.inputs(list, pipe, &roots, &given.signature, &given.plan, 0);
                list.Dispatch(x, y, z);
                if !fast {
                    passes::seen(list);
                }
            }
            if fast && !then_ours {
                passes::seen(list);
            }
        }
        self.tracker.memory();
        self.worked = true;
        true
    }

    /// Runs the programs that trace, on their own root signature.
    unsafe fn traced(&mut self, list: &List, world: &World, own: &Own, scenes: &Scenes, picture: [u32; 2], what: Frame) {
        let r = self.shared();
        let words = match what {
            Frame::Light | Frame::Sun => paths::words(scenes),
            Frame::Glass | Frame::Water => paths::pane_words(scenes),
        };
        let Some(words) = words else { return };
        self.tracker.emit(list);
        rays::barrier(list);
        // SAFETY: the caller's; the buffers of a frame outlive it ([`paths::frame`]), and what the programs read was taken over just before.
        unsafe {
            let unsorted = matches!(what, Frame::Light) && paths::others_turn();
            let mut mark = |name: &'static str| {
                self.mark(kind_of(name) | u64::from(unsorted) << 61, || if unsorted { format!("{name} (unsorted)") } else { name.to_owned() });
            };
            let run = passes::Run::new(list, own, world, &r.signatures[2], scenes, r.views.kinds_at(), &words, picture, unsorted, &mut mark);
            match what {
                Frame::Light => {
                    paths::made(crate::render::frames::now());
                    let mut run = run.light();
                    if let Some(to) = told::due(&r.device, crate::render::frames::now()) {
                        run.notes(to);
                        told::fetch(list);
                    }
                }
                Frame::Sun => run.sun(),
                Frame::Glass => run.panes(false),
                Frame::Water => run.panes(true),
            }
        }
        rays::barrier(list);
        // The list has another root signature and pipeline now than this recorder set.
        self.state = 0;
        self.sets[1] = Set::default();
        self.worked = true;
    }

    /// The engine's probes are traced next: through these structures.
    unsafe fn note_scenes(&mut self, pipe: Pipe) {
        // What is far at entry 1 of the second table, all that is near at 3.
        // SAFETY: the caller's.
        let at = unsafe {
            let Some(roots) = self.tables_now(pipe) else { return };
            let Some(i) = roots.table_at(1) else { return };
            [1, 3].map(|entry| self.structure_named(1, i, entry).unwrap_or(0))
        };
        *paths::SCENES.lock().unwrap_or_else(PoisonError::into_inner) = at;
    }

    /// The engine's rays to its lamps are traced next: through the structure at entry 3 of the second table.
    unsafe fn note_lamps(&mut self, pipe: Pipe) {
        // SAFETY: the caller's.
        let at = unsafe { self.tables_now(pipe).and_then(|roots| roots.table_at(1)).and_then(|i| self.structure_named(1, i, 3)) };
        if let Some(at) = at {
            paths::OF_LAMPS.store(at, Relaxed);
        }
    }

    /// The engine's sun shadow rays are traced next: through the near structure at `entry` of the second table (3 tiled, 2 untiled).
    unsafe fn note_sun(&mut self, pipe: Pipe, entry: u32) {
        // SAFETY: the caller's.
        let at = unsafe { self.tables_now(pipe).and_then(|roots| roots.table_at(1)).and_then(|i| self.structure_named(1, i, entry)) };
        if let Some(at) = at {
            paths::OF_SUN.store(at, Relaxed);
            static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !LOGGED.swap(true, Relaxed) {
                let [far, near] = *paths::SCENES.lock().unwrap_or_else(PoisonError::into_inner);
                let lamps = paths::OF_LAMPS.load(Relaxed);
                tracing::info!(
                    sun = format_args!("{at:#x}"),
                    entry,
                    same_as_lamps = at == lamps,
                    distinct_from_near = at != near,
                    distinct_from_far = at != far,
                    "sun shadows: resolved near shadow TLAS"
                );
            }
        }
    }

    /// A structure of instances and where in the pool their triangles are, if it is built.
    fn scene_at(&self, at: u64) -> Option<(u64, u64)> {
        let r = self.shared();
        let there = at != 0 && r.rays.at(at).is_some_and(|(_, built)| built.is_some());
        there.then(|| (at, r.rays.beside(at).map_or(r.nothing.va, |place| r.rays.pool() + place)))
    }

    fn scenes(&self) -> Option<Scenes> {
        let r = self.shared();
        let [first, second] = *paths::SCENES.lock().unwrap_or_else(PoisonError::into_inner);
        let far = self.scene_at(first)?;
        let near = self.scene_at(second);
        let other = near.unwrap_or(far);
        let lamps = near.and_then(|(at, _)| paths::of_lamps(at, r.rays.now())).and_then(|at| self.scene_at(at)).map(|l| l.0);
        Some(Scenes { scenes: [far.0, other.0, lamps.unwrap_or(other.0)], places: [far.1, other.1], pool: r.rays.pool(), near: near.is_some(), lamps: lamps.is_some() })
    }
}

/// What the programs that trace are asked for.
#[derive(Clone, Copy)]
enum Frame {
    Light,
    Sun,
    Glass,
    Water,
}

/// A kind of work for the card's clock, by its name (one of ours is always the same string).
fn kind_of(name: &'static str) -> u64 {
    name.as_ptr() as u64 | 1 << 62
}

/// Programs beside the engine's that touch disjoint memory from the step immediately before them (`4f18400f`),
/// so they can overlap without a global barrier between them.
fn beside_the_last(program: Program) -> bool {
    use Program::*;
    matches!(program, Sky | SkyFine | Clouds | TheirHaze | LampsSameA | LampsSameB | PutWaves | FogLight | MistLamps | AirKnown)
}
