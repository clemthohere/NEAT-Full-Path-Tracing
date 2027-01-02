//! Puts the renderer together and in the engine's place (`docs/PC_RENDER.md`, "Switches").
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

use super::ahead::{Drawn, OFTEN, Wanted, often};
use super::broken::Broken;
use super::card;
use super::compiled::{self, Compiled, HEAD};
use super::created;
use super::device::{self, Device, Parts};
use super::driver;
use super::engine::Engine;
use super::files::Files;
use super::frames;
use super::handles;
use super::hooks;
use super::met::Met;
use super::objects::Objects;
use super::pace::Pace;
use super::pack::Pack;
use super::pipelines::{Pipelines, kept_here};
use super::prepare;
use super::programs::Programs;
use super::queued;
use super::recorder::Renderer;
use super::sampler_places;
use super::screen::{Asked, Screen};
use super::space::Space;
use super::submit::Submission;
use super::textures::Textures;
use super::views::{Views, Writer};
use crate::system::window;

/// The buffer of the tables' words: one for every persistent view, twice, and what draws of [`super::space`]'s frames in flight need besides.
const TABLES: u64 = 64 << 20;
/// Threads that make pipelines.
const PIPELINE_THREADS: usize = 8;
/// With those that help while the picture stands still ([`Pipelines::helped`]), so many cores are left to everybody else.
const LEFT: usize = 2;
/// Threads that lay out textures which came whole with their resource.
const LOAD_THREADS: usize = 2;
/// How long a draw waits for its pipeline before it is left out.
const WAIT: Duration = Duration::from_secs(5);
/// A turn of the pipelines ([`Pipelines::turn`]).
const TURN: Duration = Duration::from_secs(1);

/// Where this renderer finds its things.
pub struct Places {
    /// The pack with the PC programs ([`super::pack`]). Beside it, with the ending `pipelines`, lies the list of the engine's pipelines.
    pub programs: PathBuf,
    /// The folder for what is kept of pipelines from run to run.
    pub pipelines: PathBuf,
}

/// The folder for what is kept of pipelines (`LARP_PC_RENDER_KEEP=0`: nothing is).
pub(super) fn folder(places: &Places) -> Option<PathBuf> {
    let kept = !std::env::var("LARP_PC_RENDER_KEEP").is_ok_and(|v| v.trim() == "0");
    kept.then(|| places.pipelines.join("pc"))
}

/// And for the programs of ours that Windows compiles ([`super::hlsl`]).
pub(super) fn own(places: &Places) -> Option<PathBuf> {
    folder(places).map(|_| places.pipelines.join("own"))
}

/// The lists of the engine's pipelines: what it was seen to create anywhere, a file beside the pack; what else it created on this PC ([`met`]), also
/// with the renderer before this one. (A few are created only where the game needs them, so no single run knows them all.)
pub(super) fn known(places: &Places) -> Vec<PathBuf> {
    vec![places.programs.with_extension("pipelines"), prepare::own_list(places), places.pipelines.join("created-pipelines.bin")]
}

/// What the driver made of pipelines in earlier runs, and what those drew with. Without a folder, or if somebody else is at its files, the renderer
/// does without: all is compiled at its first use.
pub(super) fn kept(device: &ID3D12Device, queue: &ID3D12CommandQueue, folder: Option<&Path>, windows_cache: bool) -> (Option<Compiled>, Option<Drawn>, Vec<Wanted>) {
    let Some(folder) = folder else { return (None, None, Vec::new()) };
    let say = |why: String| tracing::warn!(why, "PC renderer: pipelines are not kept");
    // The sampler check can already load a cached compute pipeline.
    let off = driver::configure_cache(device, windows_cache);
    let compiled = compiled::card(device).and_then(|head| {
        let mut all = Some(Compiled::open(folder, head).or_else(|why| {
            let read = Compiled::open_to_read(folder, head).map_err(|_| why.clone())?;
            tracing::warn!(
                why,
                "PC renderer: another program is at the compiled pipelines: the {} there are used, and new ones are not kept in this run",
                read.len()
            );
            Ok::<_, String>(read)
        })?);
        let mut anew = || {
            if !all.as_ref().is_some_and(Compiled::keeps) {
                return Err("the compiled pipelines are read-only because another program holds them".to_owned());
            }
            drop(all.take());
            all = Some(begun_anew(folder, head)?);
            Ok(())
        };
        // (A process that only compiles may have other company than the game, and it is the game that has to read right.)
        let anew: Option<&mut dyn FnMut() -> Result<(), String>> = if prepare::only_compiles().is_none() { Some(&mut anew) } else { None };
        sampler_places::hold(device, queue, folder, anew)?;
        all.ok_or_else(|| "they are open no more".to_owned())
    });
    let compiled = compiled.map_err(say).ok();
    if let Some(all) = &compiled {
        let are = if all.keeps() { "kept" } else { "read" };
        tracing::info!(off, "PC renderer: compiled pipelines are {are} in {}; the driver's own cache", folder.display());
    }
    match Drawn::open(folder) {
        Ok((drawn, before)) => (compiled, Some(drawn), before),
        Err(why) => {
            say(why);
            (compiled, None, Vec::new())
        }
    }
}

/// How many threads may help to make pipelines while the picture stands still: one for each core that is left. (Two on a core get little more done, and
/// each takes nearly twice as long for one, but nobody waits for a pipeline for ever.) `LARP_PC_RENDER_HELPERS` is another number.
fn helpers() -> usize {
    let asked = std::env::var("LARP_PC_RENDER_HELPERS").ok().and_then(|v| v.trim().parse().ok());
    asked.unwrap_or_else(|| crate::engine::turns::cores().unwrap_or(0).saturating_sub(PIPELINE_THREADS + LEFT))
}

/// The pipelines this driver's compiler crashes on, as far as that is known. The log names them.
pub(super) fn broken(device: &ID3D12Device, folder: Option<&Path>) -> Option<Broken> {
    let broken = Broken::open(folder?, &compiled::card(device).ok()?);
    broken.say();
    Some(broken)
}

/// The kept pipelines of a folder, without any. (They begin anew with another card, and nobody's looks like this.) So the next step before play finds
/// that everything is missing.
fn begun_anew(folder: &Path, head: [u8; HEAD]) -> Result<Compiled, String> {
    drop(Compiled::open(folder, [0; HEAD])?);
    Compiled::open(folder, head)
}

/// Replaces the engine's graphics functions. On an error the title must not be started: it would draw with half of each.
///
/// # Safety
/// `base` is where the build all of this is for is mapped, for good, and none of its code has run. Behind [`super::card`].
pub unsafe fn install(base: usize, places: &Places) -> Result<(), String> {
    let card::Card { device, graphics, .. } = card::get().ok_or("PC renderer: there is no device")?;
    let device = device.clone();
    let folder = folder(places);
    super::hlsl::keep_in(own(places));
    let windows_cache = prepare::before_play(&device, places);
    let (compiled, drawn, before) = kept(&device, graphics, folder.as_deref(), windows_cache);
    let pack = Arc::new(Pack::open(&places.programs)?.with_others(std::env::var_os("LARP_PC_RENDER_SWAP").map(Into::into)));
    super::hdr::use_pack(&pack);
    super::hdr::pack_ready(&pack);
    let most = std::env::var("LARP_PC_RENDER_PIPELINES").ok().and_then(|v| v.trim().parse().ok()).unwrap_or_else(kept_here);
    let keep_graphics = super::pipelines::keep_graphics_asked();
    if keep_graphics {
        let ram_gb = super::pipelines::memory_here() >> 30;
        if ram_gb > 0 && ram_gb < 48 {
            tracing::warn!(ram_gb, "PC renderer: LARP_KEEP_GRAPHICS_PIPELINES=1 enabled on <48 GB RAM; graphics pipelines will not be evicted mid-session");
        } else {
            tracing::info!(ram_gb, "PC renderer: LARP_KEEP_GRAPHICS_PIPELINES=1 enabled — warmed graphics pipelines stay resident");
        }
    }
    let compute_stays = super::pipelines::compute_stays_asked();
    let pipelines = Pipelines::with(&device, pack.clone(), PIPELINE_THREADS, compiled)?
        .at_most(most)
        .keep_graphics(keep_graphics)
        .compute_stays(compute_stays)
        .without(broken(&device, folder.as_deref()))
        .helped(helpers());
    let space = Arc::new(Space::new(&device)?);
    card::reserve_vram();
    let textures = Arc::new(Textures::new(&device)?);
    const SMALL_TABLES: u64 = 40 << 20;
    let tables = Arc::new(space.near(if card::small_tables() { SMALL_TABLES } else { TABLES })?);
    let files = Files::new(&device)?;
    let views = Views::new(&device, space.clone(), textures.clone(), tables, files.clone())?;
    // A draw waits for its pipeline. What is left out may never come again: the engine fills tables its lighting divides by once, while it
    // starts, and draws into atlases when something appears. Once in-world, graphics draws share a bounded per-frame wait budget (`LARP_PIPELINE_WAIT_MS`).
    let wait = if std::env::var("LARP_PC_RENDER_WAIT").is_ok_and(|v| v.trim() == "0") { Duration::ZERO } else { WAIT };
    let wait_budget = super::programs::pipeline_wait_budget();
    if let Some(budget) = wait_budget {
        tracing::info!(budget_ms = budget.as_millis() as u64, "PC renderer: in-world graphics pipeline wait budget enabled (LARP_PIPELINE_WAIT_MS)");
    } else {
        tracing::info!("PC renderer: in-world graphics pipeline wait budget disabled (LARP_PIPELINE_WAIT_MS=0)");
    }
    let programs = Programs::new(pipelines, Box::new(device::described), wait).with_wait_budget(wait_budget).noted_in(drawn);
    super::clock::start(&device);
    {
        let space = space.clone();
        super::crash::ask(Box::new(move |va| space.what_is(va)));
    }
    let lists = Arc::new(Submission::new(&device, graphics.clone(), space.mapper().clone())?);
    let screen = Arc::new(Screen::new(&device, lists.queue(0).clone(), textures.clone(), Box::new(Asked), |_| window::handle(), crate::panels::over)?);
    // SAFETY: the caller's.
    let engine = unsafe { Engine::at(base) };
    let met = Arc::new(Met::new(pack));
    let made: &'static Device = Box::leak(Device::new(Parts {
        objects: Objects::new(lists.clone(), screen.clone(), base),
        writer: Writer::new(views.clone(), engine.views),
        files: files.clone(),
        hears: views.clone(),
        met: met.clone(),
        // SAFETY: as above.
        memory: unsafe { crate::system::allocator(base) },
        pace: Pace::new(frames::most, frames::begins),
    }));
    super::libraries::device_is(made.address());
    let r = Arc::new(Renderer::new(&device, engine, space, textures, views.clone(), programs, lists.clone())?);
    let thread = |name: String, f: Box<dyn FnOnce() + Send>| {
        std::thread::Builder::new().name(name).spawn(f).map(drop).map_err(|e| format!("PC renderer: a thread: {e}"))
    };
    {
        let f = files.clone();
        thread("pc-files".into(), Box::new(move || f.work()))?;
    }
    for i in 0..LOAD_THREADS {
        let f = files.clone();
        thread(format!("pc-loads-{i}"), Box::new(move || f.work_loads()))?;
    }
    // (The functions in place of its streaming name textures by handles, and write views of them without the device.)
    if !handles::answer(files, Writer::new(views, r.engine.views)) {
        return Err("PC renderer: it is there already".into());
    }
    if let Some(folder) = folder {
        let known = known(places);
        thread("pc-met".into(), Box::new(move || met.work(&folder, &known)))?;
    }
    {
        let l = lists.clone();
        thread("pc-landed".into(), Box::new(move || l.work()))?;
        let l = lists.clone();
        thread("pc-lists".into(), Box::new(move || l.make_ready()))?;
        queued::start(&device)?;
        super::tape::start().and_then(|()| super::copies::start()).map_err(|e| format!("PC renderer: a thread: {e}"))?;
    }
    {
        let (r, mapper) = (r.clone(), r.space.mapper().clone());
        thread("pc-memory".into(), Box::new(move || r.space.work()))?;
        thread("pc-mapping".into(), Box::new(move || mapper.work()))?;
    }
    {
        let (r, lists) = (r.clone(), lists.clone());
        let mut tell = std::env::var("LARP_PC_RENDER_LEARN").is_ok_and(|v| v.trim() == "0").then(|| device.clone());
        let turns = move || {
            loop {
                std::thread::sleep(TURN);
                if let Some(Err(why)) = tell.as_ref().map(driver::learnt_nothing) {
                    tracing::warn!(why, "PC renderer: the driver goes on learning");
                    tell = None;
                }
                // SAFETY: a draw has a pipeline in its list, or is through with it, within microseconds; or the title stands still for good.
                unsafe { r.programs.turn(&|when| lists.through(when)) };
            }
        };
        thread("pc-pipelines".into(), Box::new(turns))?;
    }
    if super::kin::wanted() {
        let (r, lists, before) = (r.clone(), known(places), before.clone());
        let follow = move || {
            // SAFETY: a plain call on the thread itself.
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            r.programs.follow(|| {
                let began = Instant::now();
                let kin = super::kin::Listed::of(lists.iter().map(|l| l.as_path()), &before);
                drop((lists, before));
                tracing::info!(ms = began.elapsed().as_millis() as u64, "pc-kin: what stands beside what is known (LARP_SHADER_KIN=0: no guesses in play)");
                kin
            });
        };
        thread("pc-kin".into(), Box::new(follow))?;
    }
    {
        let (r, own, lists) = (r.clone(), prepare::own_list(places), known(places));
        let ahead = move || {
            let there = r.programs.ahead(&before, 0);
            match driver::wake(&device) {
                Ok(took) => tracing::info!("PC renderer: the driver's compiler is awake after {:.0} ms", took.as_secs_f64() * 1000.0),
                Err(why) => tracing::warn!(why, "PC renderer: the driver's compiler was not woken"),
            }
            // What others drew with and this PC has not yet: from disk now, not in the middle of a drive.
            let all: Vec<_> = lists.iter().filter_map(|l| created::pipelines(l).ok()).flatten().collect();
            let others = often(OFTEN, &all, &before);
            drop(all);
            let now = r.programs.ahead(&others, there);
            tracing::info!("PC renderer: {there} pipelines of earlier runs are made ahead, and {} of {} that others drew with", now - there, others.len());
            if !std::env::var("LARP_PC_RENDER_BESIDE").is_ok_and(|v| v.trim() == "0") {
                r.programs.were_beside(before.iter().chain(&others));
            }
            let new = r.programs.keep(&own);
            if new > 0 {
                tracing::info!("PC renderer: {new} pipelines the last runs met are compiled and kept");
            }
        };
        thread("pc-ahead".into(), Box::new(ahead))?;
    }
    super::looks::start().map_err(|e| format!("PC renderer: a thread: {e}"))?;
    // SAFETY: as above, and no code of the title runs yet.
    unsafe { super::dlss::install_glass_rays(base) };
    // SAFETY: as above, and no code of the title runs yet.
    unsafe { hooks::install(base, r, lists, screen, made) }.map_err(|e| format!("PC renderer: {e}"))?;
    tracing::info!("PC renderer: it is in the engine's place");
    Ok(())
}

#[test]
fn what_is_kept_begins_anew_for_the_same_card() {
    let at = compiled::tests::folder("begun-anew");
    let head = [7; HEAD];
    let kept = Compiled::open(&at, head).unwrap();
    kept.put(1, vec![1; 1000]);
    drop(kept);
    assert_eq!(Compiled::open(&at, head).unwrap().len(), 1);
    let kept = begun_anew(&at, head).unwrap();
    assert_eq!(kept.len(), 0);
    kept.put(2, vec![2; 500]);
    drop(kept);
    let kept = Compiled::open(&at, head).unwrap();
    assert_eq!((kept.get(1), kept.get(2)), (None, Some(vec![2; 500])));
    drop(kept);
    let _ = std::fs::remove_dir_all(&at);
}
