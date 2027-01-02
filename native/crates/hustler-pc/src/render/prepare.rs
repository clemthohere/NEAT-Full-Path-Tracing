//! Everything compiled before play (`docs/PC_RENDER.md`, "Pipelines before play").
//!
//! What the driver makes of a pipeline is of use to that driver alone. So in a first start, with a new driver or with new programs, the game would
//! stand still at every first sight of something, for hours of play. As other games of the PC do, the start then has everything compiled that the
//! engine is known to create, and shows how far that is ([`waiting`]). The game does not begin until the other process says that everything is
//! compiled; whoever does not want to wait quits here, and the next start goes on where this one stopped.
//!
//! A process of its own does it ([`compile_everything`]), so that what the compiler takes and leaves behind is not the game's. It is this program once
//! more, from the same place: half of what is compiled Windows keeps for the program's path alone ([`driver`]), and says nowhere for what, so that is written
//! down here ([`Finished`]). The two processes share a [`Sheet`].
//!
//! Programs of ours that take the driver long are compiled with the engine's ([`ours`]).
//!
//! Not all that was compiled in one process is there for a game afterwards: of 17 pairs of programs 4 were not, although Windows had their code, under
//! another name. So a second process makes everything once more from our half, as a game does ([`Came::halves`]), which takes a fifth of the time at most.
//! It was so with programs of ours, too: a game had to compile one of the largest again, for 40 seconds, behind a step that had just done that. Those count
//! as finished when a process has them from disk ([`from_disk`]).
//!
//! What the driver keeps by itself is deleted behind such a process ([`driver::forget`]), and programs of ours lie nowhere else. So where many of the engine's
//! are missing, ours are left to a process of their own, behind which nothing is deleted ([`Sheet::ours_go`], [`one_after_another`]).
//!
//! A driver's compiler may crash on a pipeline, or take memory over it without end. Then another process goes on ([`Runs`]), and that pipeline is left out
//! ([`super::broken`], [`super::filling`]). Another one also goes on when nothing is wrong, but so much was compiled that the PC's memory gets short. A process that somebody started by hand, or the launcher, does as a game does here ([`compile_in_another`]).
//!
//! Whether something is missing takes two seconds to find out. So once nothing is, that is written down with all it depends on ([`Ready`]).
use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::ops::Deref;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
use windows::Win32::Graphics::Direct3D12::ID3D12Device;
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use super::ahead::{OFTEN, Wanted, in_order, often};
use super::broken::InHand;
use super::compiled::{self, NAMELESS, Name};
use super::desc::Pipeline;
use super::driver::Place;
use super::filling::{self, Memory};
use super::finished::{self, Finished};
use super::ours::Ours;
use super::pack::{self, Pack};
use super::paths::passes;
use super::pipelines::{Missing, Pipelines};
use super::start::{Places, broken, folder, kept, known, own};
use super::{card, created, driver, hlsl, ours, raw_shadows, trial};
use crate::panels::waiting::{self, Wish};
use crate::system::{gone, roomy};

/// So many threads do it (1: all of the processor's but two), and then the process ends.
const COMPILES: &str = "LARP_PC_RENDER_COMPILE";
/// `0`: the start does not look whether something is missing.
const LOOKS: &str = "LARP_PC_RENDER_PREPARE";
/// For the process that compiles: handles of the sheet and of the game's process.
const SHARED: &str = "HUSTLER_SHARED";

/// With less to do than this there is no window: it would be gone before anybody had read it. (See [`Far::work`]; here that is four seconds.)
const SEEN: u32 = 60_000;
/// Nor when it takes no longer than this. (On a slow drive it may take longer only to find out what is missing.)
const LONG: Duration = Duration::from_secs(6);
/// Until it says how much there is to do, the other process gives a sign of life within this time, or it is taken for one that hangs.
const SILENT: Duration = Duration::from_secs(120);
/// What a pipeline costs whose programs the driver has just had, as [`Pipelines::work`] counts.
const AGAIN: u32 = 3;
/// And one of which the first half is kept: so many times less than the whole.
const REST: u32 = 6;
/// How often each process looks at what the other says, and how often the log says how far it is.
const LOOK: Duration = Duration::from_millis(50);
const SAID: Duration = Duration::from_secs(10);
/// Without a game that waits for it, a line on the standard output says how far it is, behind so many pipelines.
const PART: u32 = 250;
/// How long the other process has to end what it has begun when the player has quit. (A few pipelines take the driver seconds.)
const PATIENCE: Duration = Duration::from_secs(12);
/// How long the driver's own threads are waited for at the end.
const BETTERED: Duration = Duration::from_secs(30);
/// The same behind a pipeline that is made alone because it may be the one the driver crashes on.
const CALM: Duration = Duration::from_secs(5);
/// So many processes that hand on are enough: they do not come to an end.
const HANDS_ON: u32 = 20;
/// With more than this of the engine's to compile ours are not compiled beside them. (The driver keeps some 40 KiB for each.)
const MANY: usize = 2000;
/// When so many could not be written, there is no room on the disk, and the rest would be compiled for nothing.
const LOST: u64 = 64;
/// When the driver has refused so many for want of memory, and made none, it makes none of the others either. (Where all is well it refuses ten at the
/// most, for whatever reason.)
const REFUSED: u32 = 128;
/// With this the process that compiles ends itself then: the driver's own answer (`E_OUTOFMEMORY`). It is not taken for a crash, for the next process
/// would hear the same.
const REFUSES: u32 = 0x8007_000e;

// ---- Whether there is anything to do -----------------------------------------------------------------------------------------------------

/// What says that nothing is missing: for which card, driver and Direct3D, programs and lists that was so.
struct Ready {
    folder: PathBuf,
    /// One for each path the program is started from ([`Place`]).
    file: PathBuf,
    of: Name,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadyState {
    Missing,
    WithoutWindowsCache,
    WithWindowsCache,
}

/// Below this pipeline cache size, Windows' cache file ratio is too noisy to judge.
const MIN_CODE_FOR_CACHE_RATIO: u64 = 512 << 20;
/// Windows' file has at least this part of `pipelines.bin`, if it is whole ([`windows_cache_healthy`]).
const WHOLE_CACHE_PART: u64 = 32;

/// Whether Windows' `D3DSCache` file is large enough relative to `pipelines.bin` to trust it instead of keeping the driver's own cache active.
/// Adapted from Tequila (https://github.com/recompdev/tequila, GPL-3.0-or-later).
fn windows_cache_healthy(place_bytes: u64, code_bytes: u64) -> bool {
    code_bytes < MIN_CODE_FOR_CACHE_RATIO || place_bytes >= code_bytes / WHOLE_CACHE_PART
}

/// `0`: a preparation counts as whole without checking whether Windows' file grew with it (`Ready::conclude`, Tequila v2.0.0 `2476f375`, thefrizzynero).
const GROWTH: &str = "LARP_PC_PREPARE_GROWTH";

impl Ready {
    // (3: the places of a pipeline's samplers are part of what it is kept under, [`super::sampler_places::places`]; what is kept is made anew. 4: what
    // was compiled is finished in another process, [`Came::halves`]. 5: what the driver keeps of ours stays. 6: Windows' file is verified to have grown
    // without a second probe device wiping it.)
    const TAG: &[u8; 8] = b"HPCDONE6";

    /// `head`: names the card and what belongs to it ([`compiled::card`]). `files`: a file that is another one has another length or time.
    fn new(folder: &Path, program: &Path, head: &[u8], files: &[PathBuf]) -> Ready {
        let of = files.iter().fold(compiled::name(NAMELESS, head), |of, file| {
            let is = std::fs::metadata(file).ok();
            let time = is.as_ref().and_then(|m| m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_nanos());
            compiled::name(compiled::name(of, &is.map_or(u64::MAX, |m| m.len()).to_le_bytes()), &time.to_le_bytes())
        });
        Ready { folder: folder.to_owned(), file: Self::file(folder, program), of }
    }

    fn file(folder: &Path, program: &Path) -> PathBuf {
        folder.join(format!("ready-{:016x}.bin", number(program)))
    }

    /// How long the list of what is kept is now.
    fn kept(&self) -> u64 {
        std::fs::metadata(self.folder.join(compiled::LIST)).map_or(0, |m| m.len())
    }

    fn code_bytes(&self) -> u64 {
        std::fs::metadata(self.folder.join(compiled::CODE)).map_or(0, |m| m.len())
    }

    fn read_place(&self) -> Option<(u64, Place)> {
        let have = std::fs::read(&self.file).ok()?;
        let have = have.strip_prefix(Self::TAG).and_then(|have| have.strip_prefix(&self.of.to_le_bytes()))?;
        let (numbers, name) = have.split_first_chunk::<24>()?;
        let [len, made, bytes] = [0, 8, 16].map(|at| u64::from_le_bytes(numbers[at..at + 8].try_into().expect("eight bytes")));
        Some((len, Place { name: String::from_utf8_lossy(name).into_owned(), made, bytes }))
    }

    /// The Windows shader-cache `Place` recorded by this ready marker, if any.
    fn place(&self) -> Option<Place> {
        self.read_place().map(|(_, p)| p).filter(|p| !p.name.is_empty())
    }

    /// (Somebody may have deleted what is kept: then the list is shorter than it was, or Windows' file is another one.)
    fn state(&self) -> ReadyState {
        let Some((len, place)) = self.read_place() else {
            return ReadyState::Missing;
        };
        if len == 0 || self.kept() < len {
            return ReadyState::Missing;
        }
        if place.name.is_empty() {
            return ReadyState::WithoutWindowsCache;
        }
        match place.current_bytes() {
            None => ReadyState::Missing,
            Some(live_bytes) if !windows_cache_healthy(live_bytes, self.code_bytes()) => {
                tracing::warn!(
                    "PC renderer: Windows D3DSCache is only {} MiB for a {} MiB pipeline cache; keeping the driver's own shader cache active",
                    live_bytes >> 20,
                    self.code_bytes() >> 20
                );
                ReadyState::WithoutWindowsCache
            }
            Some(_) => ReadyState::WithWindowsCache,
        }
    }

    /// Whether Windows' file can have what was compiled.
    fn bears_out(&self, mark: &finished::Mark, place: &Place, whole: bool) -> bool {
        mark.bears_out(place.bytes).is_none_or(|has| has && (!whole || windows_cache_healthy(place.bytes, self.code_bytes())))
    }

    /// Behind a preparation: marks ready if `whole`, unless Windows' file did not grow with it.
    /// Returns whether Windows' file is to be relied on.
    fn conclude(&self, head: &[u8; compiled::HEAD], place: Option<&Place>, whole: bool) -> bool {
        let say = |place| {
            if whole && let Err(why) = self.say(place) {
                tracing::warn!("PC renderer: {}: {why}; the next start looks again", self.folder.display());
            }
        };
        let Some(place) = place else {
            say(None);
            return false;
        };
        let mark = finished::Mark::new(&self.folder, head, place);
        if self.bears_out(&mark, place, whole) {
            if whole {
                mark.grown();
            }
            say(Some(place));
            return true;
        }
        let kib = place.bytes >> 10;
        match mark.ungrown() {
            Ok(true) => tracing::warn!(
                "PC renderer: Windows' shader cache has only {kib} KiB after the pipelines were compiled: that does not count as finished, and the next start makes it once more ({GROWTH}=0: not looked at)"
            ),
            Ok(false) => {
                tracing::warn!(
                    "PC renderer: Windows' shader cache has only {kib} KiB, as after the last time the pipelines were compiled: Windows keeps nothing here, and the driver's own shader cache is used"
                );
                say(None);
            }
            Err(why) => tracing::warn!(
                %why,
                "PC renderer: Windows' shader cache has only {kib} KiB after the pipelines were compiled, and that could not be written down; the next start looks again"
            ),
        }
        false
    }

    #[cfg(test)]
    fn is(&self) -> bool {
        self.state() != ReadyState::Missing
    }

    /// `place`: where Windows keeps its half, if that is known.
    fn say(&self, place: Option<&Place>) -> std::io::Result<()> {
        let (name, made, bytes) = place.map_or(("", 0, 0), |p| (&*p.name, p.made, p.bytes));
        let numbers = [self.kept(), made, bytes].map(u64::to_le_bytes).concat();
        std::fs::write(&self.file, [&Self::TAG[..], &self.of.to_le_bytes(), &numbers, name.as_bytes()].concat())
    }

    fn no_longer(&self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

/// A number for the path a program is started from, for the names of files.
pub(super) fn number(program: &Path) -> u64 {
    compiled::name(NAMELESS, program.to_string_lossy().to_lowercase().as_bytes()) as u64
}

/// The name of the folder in which Windows kept its half for this program when nothing was missing last ([`Place`]).
pub(super) fn windows_folder(folder: &Path, program: &Path) -> Option<String> {
    let have = std::fs::read(Ready::file(folder, program)).ok()?;
    // (Behind what it is for and three numbers.)
    let name = have.strip_prefix(Ready::TAG)?.get(size_of::<Name>() + 24..)?;
    String::from_utf8(name.to_vec()).ok().filter(|name| !name.is_empty())
}

/// Nothing was missing, and Windows kept its half in the folder `windows`.
#[cfg(test)]
pub(super) fn say(folder: &Path, program: &Path, windows: &str) {
    Ready::new(folder, program, &[], &[]).say(Some(&Place { name: windows.into(), made: 0, bytes: 0 })).unwrap();
}

/// Whether a start looks for what is missing.
pub(super) fn looks() -> bool {
    !std::env::var(LOOKS).is_ok_and(|v| v.trim() == "0")
}

// ---- What the two processes tell each other ----------------------------------------------------------------------------------------------

/// How far it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Far {
    /// So many of those the engine creates have been looked at, to find out what is missing.
    looked: u32,
    /// So many pipelines have to be compiled, and so many of them are.
    missing: u32,
    made: u32,
    /// The same by what they cost ([`Pipelines::work`]): half of them take the driver a few seconds, and one alone may take it fifteen.
    work: u32,
    done: u32,
}

impl Far {
    /// How far it all is when this is a second process, and the first one came to its end with `first`: that had left the rest of its work to this one.
    fn behind(self, first: Far) -> Far {
        let left = first.work.saturating_sub(first.done);
        // (Until this one knows what there is to do, nothing of it is done.)
        let done = (u64::from(left) * u64::from(self.done)).checked_div(self.work.into()).unwrap_or(0) as u32;
        Far { done: first.done + done, ..first }
    }
}

/// (Noughts at first.)
#[repr(C)]
struct Sheet {
    /// [`Far`], in its order.
    far: [AtomicU32; 5],
    /// The player quit: what is begun is ended, and no more is begun.
    stop: AtomicU32,
    /// Everything is kept that can be.
    whole: AtomicU32,
    /// But some of it is not finished ([`Came::halves`]).
    halves: AtomicU32,
    /// It ended because the PC's memory got short ([`Memory::is_filling`]): the next one goes on.
    full: AtomicU32,
    /// What becomes of programs of ours ([`Sheet::ours_go`]): nothing is known yet at first.
    ours: AtomicU32,
    /// The files the driver and Windows keep something of it in: so many bytes, a line for each.
    len: AtomicU32,
    text: [AtomicU8; 16 << 10],
    /// So many pipelines were found that the driver's compiler crashes on, by all processes that had this sheet.
    listed: AtomicU32,
    /// What each thread compiles. The next process reads it when this one crashed.
    hand: InHand,
}

/// Ours are made here, or are there already, so what the driver keeps by itself stays.
const HERE: u32 = 1;
/// This card has none of ours.
const NONE: u32 = 2;
/// They are left to another process, for what the driver keeps by itself goes when this one has ended.
const LATER: u32 = 3;

impl Sheet {
    /// Where programs of ours go, if so many of the engine's are `missing`. The first process that knows says so for all that go on with this sheet: they find
    /// less missing, and the driver's file still has what the first one compiled.
    fn ours_go(&self, any: bool, missing: usize) -> u32 {
        let to = match (any, missing > MANY) {
            (false, _) => NONE,
            (true, false) => HERE,
            (true, true) => LATER,
        };
        self.ours.compare_exchange(0, to, AcqRel, Acquire).map_or_else(|said| said, |_| to)
    }

    fn is(&self, far: Far) {
        let Far { looked, missing, made, work, done } = far;
        self.far.iter().zip([looked, missing, made, work, done]).for_each(|(to, n)| to.store(n, Release));
    }

    fn far(&self) -> Far {
        let [looked, missing, made, work, done] = std::array::from_fn(|i| self.far[i].load(Acquire));
        Far { looked, missing, made, work, done }
    }

    /// (As many of them as there is room for.)
    fn write(&self, names: &[String]) {
        let mut len = 0;
        for name in names.iter().map(|n| format!("{n}\n")) {
            let Some(room) = self.text.get(len..len + name.len()) else { break };
            room.iter().zip(name.bytes()).for_each(|(to, byte)| to.store(byte, Relaxed));
            len += name.len();
        }
        self.len.store(len as u32, Release);
    }

    fn names(&self) -> Vec<String> {
        let len = (self.len.load(Acquire) as usize).min(self.text.len());
        let text: Vec<u8> = self.text[..len].iter().map(|b| b.load(Relaxed)).collect();
        String::from_utf8_lossy(&text).lines().map(str::to_owned).collect()
    }
}

/// A handle that goes with its owner.
struct Owned(HANDLE);
// SAFETY: a number for something of Windows' that any thread may use.
unsafe impl Send for Owned {}
// SAFETY: as above.
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: ours, once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Owned {
    /// Its number, for a process that inherits it.
    fn number(&self) -> usize {
        self.0.0 as usize
    }
}

/// The sheet in this process, for as long as this lives.
struct Shared {
    memory: Owned,
    at: *const Sheet,
}
// SAFETY: a view of memory that is all atomics.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

impl Shared {
    /// A new one. A process started from here on can have it, too.
    fn new() -> Result<Shared, String> {
        let inherited = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
        // SAFETY: a plain creation: memory without a file or a name.
        let memory = unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&inherited), PAGE_READWRITE, 0, size_of::<Sheet>() as u32, None) };
        Self::of(Owned(memory.map_err(|e| format!("memory for two processes: {e}"))?))
    }

    fn of(memory: Owned) -> Result<Shared, String> {
        // SAFETY: a view of all of it.
        let at = unsafe { MapViewOfFile(memory.0, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, size_of::<Sheet>()) }.Value;
        if at.is_null() {
            return Err(format!("memory of two processes: {}", windows::core::Error::from_thread()));
        }
        Ok(Shared { memory, at: at.cast() })
    }
}

impl Deref for Shared {
    type Target = Sheet;

    fn deref(&self) -> &Sheet {
        // SAFETY: a view as large as a sheet, there as long as this; whatever its bytes are, they are one.
        unsafe { &*self.at }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: the view made in `of`, once.
        let _ = unsafe { UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.at.cast_mut().cast() }) };
    }
}

// ---- The game's side ---------------------------------------------------------------------------------------------------------------------

/// Before the game begins: has everything compiled that is missing for this card, its driver and these programs. The game begins when the other
/// process says everything is compiled, or when that process fails, hangs or cannot write what it made; quitting in the window ends the game instead,
/// and what is not kept then is compiled when it is first drawn with. Returns whether Windows' `D3DSCache` is active and healthy for this program.
pub(super) fn before_play(device: &ID3D12Device, places: &Places) -> bool {
    let Some(folder) = folder(places) else { return false };
    // (Why there is no card to name is said where what is kept is opened.)
    let Ok(head) = compiled::card(device) else { return false };
    let Ok(program) = std::env::current_exe() else { return false };
    let ours: Vec<u8> = ours::all(device).iter().flat_map(|one| one.name.to_le_bytes()).collect();
    let hdr_join = larp_shader::emit::hdr_join::digest();
    let ready = Ready::new(&folder, &program, &[&head[..], OFTEN, &ours, &hdr_join[..]].concat(), &depends(places));
    if !looks() {
        return match ready.state() {
            ReadyState::WithWindowsCache => true,
            ReadyState::WithoutWindowsCache => false,
            ReadyState::Missing => driver::probe_cache(device),
        };
    }
    match ready.state() {
        ReadyState::WithWindowsCache => {
            let mark = ready.place().map(|place| finished::Mark::new(&folder, &head, &place));
            if mark.as_ref().is_none_or(|m| !m.is_stale()) {
                mark.into_iter().for_each(finished::watch);
                return true;
            }
            tracing::info!("PC renderer: the last run found that the driver shader cache had dropped precompiled entries: what is missing is rebuilt before play");
        }
        ReadyState::WithoutWindowsCache => return false,
        ReadyState::Missing => {}
    }
    if !roomy(&folder) {
        tracing::warn!("PC renderer: whether pipelines are missing is not looked at: there is too little room for them in {}", folder.display());
        return driver::probe_cache(device);
    }
    ready.no_longer();
    let (began, mut speed) = (Instant::now(), Speed::default());
    let (mut tried, mut shown, mut said) = (false, false, false);
    let (first, last) = (Cell::new(None::<Far>), Cell::new(Far::default()));
    let mut look = |far: Far| {
        let far = first.get().map_or(far, |first| far.behind(first));
        last.set(far);
        if !tried && (far.work >= SEEN || began.elapsed() >= LONG) {
            tried = true;
            shown = waiting::open();
        }
        if !said && far.missing > 0 {
            said = true;
            let n = far.missing;
            tracing::info!("PC renderer: {n} pipelines are not finished for this driver, these programs and this place: that is done before play");
        }
        if !shown {
            return true;
        }
        waiting::at(far.done as f32 / far.work.max(1) as f32, speed.left(Instant::now(), far));
        let wish = waiting::wish();
        // (There is no going on early: only quitting stops the other process, and that ends the game below. What it has begun may take some more
        // seconds to end.)
        match wish {
            Wish::Wait => {}
            Wish::End => waiting::over(),
        }
        wish == Wish::Wait
    };
    let gated = super::card::says(GROWTH);
    let relies = |place: &Place, whole: bool| !gated || ready.bears_out(&finished::Mark::new(&folder, &head, place), place, whole);
    let came = one_after_another(&mut |ours| {
        if last.get() != Far::default() {
            let minutes = began.elapsed().as_secs_f64() / 60.0;
            tracing::info!("PC renderer: {} pipelines are compiled after {minutes:.1} minutes; another process does the rest", last.get().made);
            first.set(Some(last.get()));
        }
        let mut other = Command::new(&program);
        other.env(COMPILES, "1");
        by_another_with(other, ours, &mut look, &relies)
    });
    let (Far { looked, missing, made, work, done }, minutes) = (last.get(), began.elapsed().as_secs_f64() / 60.0);
    let windows_cache = match came {
        Ok(Came { whole: true, names, .. }) => {
            tracing::info!("PC renderer: everything is compiled before play: {missing} pipelines, {minutes:.1} minutes");
            let place = Place::among(&names);
            let relied_on = if gated {
                ready.conclude(&head, place.as_ref(), true)
            } else {
                if let Err(why) = ready.say(place.as_ref()) {
                    tracing::warn!("PC renderer: {}: {why}; the next start looks again", folder.display());
                }
                place.is_some()
            };
            if relied_on && let Some(place) = &place {
                finished::watch(finished::Mark::new(&folder, &head, place));
            }
            relied_on
        }
        Ok(Came { names, .. }) if missing == 0 => {
            if gated {
                let place = Place::among(&names);
                if place.is_some() {
                    ready.conclude(&head, place.as_ref(), false);
                }
            }
            tracing::info!("PC renderer: {looked} pipelines were looked at in {minutes:.1} minutes, and it stopped before the rest; the next start looks again");
            driver::probe_cache(device)
        }
        Ok(Came { names, .. }) => {
            if gated {
                let place = Place::among(&names);
                if place.is_some() {
                    ready.conclude(&head, place.as_ref(), false);
                }
            }
            let part = f64::from(done) / f64::from(work.max(1)) * 100.0;
            tracing::info!(
                "PC renderer: {made} of {missing} pipelines ({part:.0} % of the work) are compiled before play, {minutes:.1} minutes; the next start goes \
                 on there"
            );
            driver::probe_cache(device)
        }
        Err(why) => {
            tracing::warn!(why, "PC renderer: pipelines are not compiled before play");
            driver::probe_cache(device)
        }
    };
    if shown && waiting::wish() == Wish::End {
        tracing::info!("the player quit before the game had begun");
        gone(0);
    }
    // (It goes when the game's own window is there.)
    waiting::begins();
    windows_cache
}

/// What the names of kept pipelines come from: the programs, and the lists that do not grow while the game runs. (This PC's own is looked at beside
/// the game: [`Programs::keep`](super::programs::Programs::keep).)
fn depends(places: &Places) -> Vec<PathBuf> {
    let own = own_list(places);
    std::iter::once(places.programs.clone()).chain(known(places).into_iter().filter(|list| *list != own)).collect()
}

/// This PC's own list ([`super::met`]).
pub(super) fn own_list(places: &Places) -> PathBuf {
    places.pipelines.join("pc").join(super::met::PIPELINES)
}

/// What came of another process.
#[derive(Debug)]
struct Came {
    far: Far,
    /// It came to its end.
    whole: bool,
    /// Some were compiled in it from nothing. They are finished by the next process, which has them from disk, as a game has.
    halves: bool,
    /// It left programs of ours to the next one ([`LATER`]).
    later: bool,
    /// The files the driver and Windows have of it.
    names: Vec<String>,
}

/// The processes that compile, one after another: when one crashes, the next goes on, and how far they are counts for all of them together. From Darner by
/// TrustNo1 (GPL-3.0-or-later), by way of Tequila 0.8.1.
#[derive(Default)]
struct Runs {
    crashes: u32,
    /// So many ended for another to go on, and nothing was wrong.
    handed_on: u32,
    /// So many of them one after another that made nothing and found nothing out.
    idle: u32,
    listed: u32,
    /// What those before this one had made, and the same by what it costs.
    made: u32,
    done: u32,
    shown: Far,
}

impl Runs {
    /// With more crashes than this it is the driver or the PC, and not some pipelines.
    const MOST: u32 = 30;
    const IDLE: u32 = 3;

    /// How far all of them are, when this one is so far. `over`: it has ended, and not because somebody wanted that.
    fn far(&mut self, now: Far, over: bool) -> Far {
        let Far { looked, missing, made, work, done } = now;
        // (While another one looks for what is missing, it stays as it was.)
        if self.crashes + self.handed_on == 0 || missing > 0 || over && looked > 0 {
            self.shown = Far { looked, missing: self.made + missing, made: self.made + made, work: self.done + work, done: self.done + done };
        }
        self.shown
    }

    /// One crashed that was so far; `listed` pipelines were found to be the cause by now. Whether to start another.
    fn again(&mut self, now: Far, listed: u32) -> bool {
        self.crashes += 1;
        self.idle = if now.made > 0 || listed > self.listed { 0 } else { self.idle + 1 };
        self.listed = listed;
        self.behind(now);
        self.crashes < Self::MOST && self.idle < Self::IDLE
    }

    /// One that was so far ended for another to go on. (It has made something: [`all`].) Whether to start that.
    fn hands_on(&mut self, now: Far) -> bool {
        (self.handed_on, self.idle) = (self.handed_on + 1, 0);
        self.behind(now);
        self.handed_on < HANDS_ON
    }

    fn behind(&mut self, now: Far) {
        (self.made, self.done) = (self.made + now.made, self.done + now.done);
    }
}

/// Whether a process that ended so crashed: Windows ended it for an error (0xc...). One that was ended from outside, or ended itself, has another code;
/// a console that was closed and a session that ends have these three.
fn crashed(ended: ExitStatus) -> bool {
    const FROM_OUTSIDE: [u32; 3] = [0xc000_013a, 0xc000_0142, 0xc000_026b];
    ended.code().is_some_and(|code| code as u32 >> 30 == 3 && !FROM_OUTSIDE.contains(&(code as u32)))
}

/// Has one process compile after another (`run`), as long as one leaves something to the next: ours, which are made by the third at the latest (`run` gets
/// whether they have to be), and what was made from nothing. That is made once more by one process and not by two: where it does not stay, it never will.
fn one_after_another(run: &mut dyn FnMut(bool) -> Result<Came, String>) -> Result<Came, String> {
    let (mut later, mut last) = (0, false);
    loop {
        let came = run(later >= 2)?;
        if last || !came.whole || !came.halves && !came.later {
            return Ok(came);
        }
        if came.later { later += 1 } else { last = true }
    }
}

/// Has another process compile ([`compile_everything`]), and one more when that crashes ([`Runs`]). `ours`: programs of ours are made however much of the
/// engine's is missing. `look` gets how far it is, again and again, and says whether to go on.
fn by_another(other: Command, ours: bool, look: &mut dyn FnMut(Far) -> bool) -> Result<Came, String> {
    by_another_with(other, ours, look, &|_, _| true)
}

fn by_another_with(mut other: Command, ours: bool, look: &mut dyn FnMut(Far) -> bool, relies: &dyn Fn(&Place, bool) -> bool) -> Result<Came, String> {
    let sheet = Shared::new()?;
    if ours {
        sheet.ours.store(HERE, Release);
    }
    // SAFETY: a handle of this process that says no more than whether it still runs; one started from here on can have it.
    let own = Owned(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, true, std::process::id()) }.map_err(|e| format!("a handle of this process: {e}"))?);
    other.env(SHARED, format!("{},{}", sheet.memory.number(), own.number())).creation_flags(BELOW_NORMAL_PRIORITY_CLASS.0);
    let mut start = move || other.spawn().map_err(|e| format!("another process: {e}"));
    let mut other = start()?;
    let ((mut heard, mut last), mut stopped) = ((Instant::now(), Far::default()), None::<Instant>);
    let (mut runs, mut hung, mut gave_up) = (Runs::default(), false, false);
    let ended = loop {
        match other.try_wait() {
            Ok(None) => {}
            Ok(Some(ended)) if stopped.is_none() && !hung && crashed(ended) => {
                let far = sheet.far();
                if !runs.again(far, sheet.listed.load(Acquire)) {
                    gave_up = true;
                    tracing::warn!("PC renderer: the process that compiles crashed {} times, now with {ended}; it is not started again", runs.crashes);
                    break ended;
                }
                tracing::warn!("PC renderer: the process that compiles crashed ({ended}) when it had made {} of {}; another one goes on", far.made, far.missing);
                sheet.is(Far::default());
                (heard, last) = (Instant::now(), Far::default());
                other = start()?;
            }
            Ok(Some(ended)) if stopped.is_none() && !hung && ended.success() && sheet.full.swap(0, AcqRel) != 0 => {
                let far = sheet.far();
                if !runs.hands_on(far) {
                    gave_up = true;
                    tracing::warn!("PC renderer: {HANDS_ON} processes that compile ended because the PC's memory got short; the next start goes on");
                    break ended;
                }
                tracing::info!("PC renderer: the process that compiles made {} of {}, and another one goes on with memory of its own", far.made, far.missing);
                sheet.is(Far::default());
                (heard, last) = (Instant::now(), Far::default());
                other = start()?;
            }
            Ok(Some(ended)) => break ended,
            Err(e) => {
                let _ = other.kill();
                return Err(format!("the process that compiles: {e}"));
            }
        }
        let far = sheet.far();
        if far != last {
            (heard, last) = (Instant::now(), far);
        }
        if !look(runs.far(far, false)) && stopped.is_none() {
            sheet.stop.store(1, Release);
            stopped = Some(Instant::now());
        }
        // (Later on one pipeline alone may take a slow processor longer than that, and there is a window to say so.)
        hung |= far.missing == 0 && heard.elapsed() > SILENT;
        if hung || stopped.is_some_and(|since| since.elapsed() > PATIENCE) {
            let _ = other.kill();
        }
        std::thread::sleep(LOOK);
    };
    let far = if gave_up { runs.shown } else { runs.far(sheet.far(), stopped.is_none()) };
    look(far);
    let (names, ours) = (sheet.names(), sheet.ours.load(Acquire));
    let whole = sheet.whole.load(Acquire) != 0;
    let has_place = Place::among(&names).is_some_and(|place| relies(&place, whole));
    let freed = if [NONE, LATER].contains(&ours) && driver::should_forget(driver::cache_policy(), has_place) { driver::forget(&names) } else { 0 };
    if freed > 0 {
        tracing::info!("PC renderer: {} MiB that the driver had kept of the same are deleted", freed >> 20);
    }
    match (sheet.whole.load(Acquire) != 0, ended.success() || stopped.is_some()) {
        (whole, true) => Ok(Came { far, whole, halves: sheet.halves.load(Acquire) != 0, later: ours == LATER, names }),
        (_, false) if ended.code() == Some(REFUSES as i32) => {
            Err("the driver refuses every new pipeline for want of memory, and Windows has enough of it: a clean installation of the driver and an empty shader cache have helped".into())
        }
        (_, false) => Err(format!("the process that compiles ended with {ended}")),
    }
}

/// How fast it goes, by the last half minute.
#[derive(Default)]
struct Speed(VecDeque<(Instant, u32)>);

impl Speed {
    /// How long the rest takes; nothing: that is not known yet.
    fn left(&mut self, now: Instant, Far { done, work, .. }: Far) -> Option<Duration> {
        const BACK: Duration = Duration::from_secs(30);
        const FIRST: Duration = Duration::from_secs(5);
        if self.0.back().is_none_or(|(then, _)| now - *then >= Duration::from_secs(1)) {
            self.0.push_back((now, done));
        }
        while self.0.get(1).is_some_and(|(then, _)| now - *then >= BACK) {
            self.0.pop_front();
        }
        let &(then, was) = self.0.front()?;
        let (time, made) = (now - then, done.saturating_sub(was));
        (time >= FIRST && made > 0).then(|| time.mul_f64(f64::from(work.saturating_sub(done)) / f64::from(made)))
    }
}

// ---- The other process -------------------------------------------------------------------------------------------------------------------

/// Whether this process only compiles, and on how many threads. The
/// environment variable asks for it, and so does a `--compile-all` word on
/// the command line (how launchers run warming), on every core but two.
pub fn only_compiles() -> Option<usize> {
    let every_core = || std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(2)).max(1);
    if std::env::args().any(|arg| arg == "--compile-all" || arg == "compile-all") {
        return Some(every_core());
    }
    match std::env::var(COMPILES).ok()?.trim().parse().ok()? {
        0 => None,
        1 => Some(every_core()),
        n => Some(n),
    }
}

/// The game that started this process.
struct ByGame {
    sheet: Shared,
    process: Owned,
}

impl ByGame {
    /// (Without one somebody started the step by hand.)
    fn handed() -> Option<ByGame> {
        let of = std::env::var(SHARED).ok()?;
        let (sheet, process) = of.split_once(',')?;
        let [sheet, process] = [sheet, process].map(|n| n.parse::<usize>().ok().map(|n| Owned(HANDLE(n as *mut _))));
        Some(ByGame { sheet: Shared::of(sheet?).inspect_err(|why| tracing::warn!(why, "nobody hears how far it is")).ok()?, process: process? })
    }

    /// Tells it how far it is. Whether it wants more. (If it is gone, so is this process.)
    fn goes_on(&self, far: Far) -> bool {
        self.sheet.is(far);
        // SAFETY: a handle that is ours.
        if unsafe { WaitForSingleObject(self.process.0, 0) } != WAIT_TIMEOUT {
            tracing::info!("the game that wanted this is gone");
            gone(0);
        }
        self.sheet.stop.load(Acquire) == 0
    }
}

/// What a process does that only compiles and that no game started: it has another one do it, as a game does, and goes on when that crashes. Its lines on
/// the standard output say how far that is, for the launcher. Nothing: a game started this one, or it is there for a [`trial`], so it compiles itself.
pub fn compile_in_another(threads: usize) -> Option<Result<(), String>> {
    if std::env::var_os(SHARED).is_some() || trial::is_asked() {
        return None;
    }
    let mut last = Far::default();
    let mut look = |far: Far| {
        // (A process that finishes what the one before it made counts from the beginning.)
        if far.made < last.made {
            last = Far::default();
        }
        if far.missing > 0 && (far.made >= last.made + PART || (far.made == far.missing && far != last)) {
            last = far;
            // (Nobody may be there to read them any more.)
            let _ = writeln!(std::io::stdout(), "PROGRESS {}/{} pipelines", far.made, far.missing);
        }
        true
    };
    let program = std::env::current_exe().map_err(|e| format!("this program: {e}"));
    Some(program.and_then(|program| {
        // (And what was made from nothing is finished here, so that the first game has nothing to wait for.)
        one_after_another(&mut |ours| {
            let mut other = Command::new(&program);
            other.env(COMPILES, threads.to_string());
            by_another(other, ours, &mut look)
        })
        .map(drop)
    }))
}

/// Compiles everything that is missing. This is all such a process does; behind [`super::card`].
pub fn compile_everything(places: &Places, threads: usize) -> Result<(), String> {
    filling::watch(Memory::is_too_much);
    // SAFETY: a plain call. (A crash of the driver's compiler is expected here, and whoever started this goes on from it: a window about it would keep this
    // process from ending, and a report takes seconds and is written to the disk.)
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
    let card::Card { device, graphics, .. } = card::get().ok_or("PC renderer: there is no device")?;
    hlsl::keep_in(own(places));
    let windows_cache = driver::probe_cache(device);
    let (compiled, _, drawn) = kept(device, graphics, folder(places).as_deref(), windows_cache);
    let compiled = compiled.ok_or("PC renderer: pipelines cannot be kept")?;
    let (finished, of_ours) = finished(device, folder(places).as_deref()).map_or((None, None), |[engines, ours]| (Some(engines), Some(ours)));
    let broken = broken(device, folder(places).as_deref());
    let pack = Pack::open(&places.programs)?.with_others(std::env::var_os("LARP_PC_RENDER_SWAP").map(Into::into));
    pack.read_ahead();
    let pipelines = Pipelines::with(device, Arc::new(pack), 0, Some(compiled))?.finishing(finished).without(broken);
    if let Some(over) = trial::asked(&pipelines, &drawn, &known(places), threads) {
        return over;
    }
    let drawn = [drawn, raw_shadows::pipelines(&pipelines)].concat();
    work(pipelines, &known(places), drawn, &OfOurs { all: ours::all(device), finished: of_ours }, threads, ByGame::handed())
}

/// Programs of ours.
struct OfOurs {
    all: Vec<Ours>,
    /// Which of them the driver has.
    finished: Option<Finished>,
}

/// What Windows has finished of what is kept in `folder`, for this program, and what the driver has of ours.
fn finished(device: &ID3D12Device, folder: Option<&Path>) -> Option<[Finished; 2]> {
    let folder = folder?;
    // (It is opened when something is compiled.)
    driver::wake(device).inspect_err(|why| tracing::warn!(why, "PC renderer: the driver's compiler")).ok()?;
    let Some(place) = Place::among(&driver::files()) else {
        tracing::info!("PC renderer: Windows keeps nothing for this driver");
        return None;
    };
    let opened = compiled::card(device).and_then(|head| {
        finished::Mark::new(folder, &head, &place).settle();
        let open = |kind| Finished::open(folder, kind, &head, &place).map_err(|e| e.to_string());
        Ok([open(finished::ENGINES)?, open(finished::OURS)?])
    });
    opened.inspect_err(|why| tracing::warn!(why, "PC renderer: what is finished cannot be written down")).ok()
}

/// How [`all`] ended: in words, whether it came to its end, whether something is left for the next process ([`Came::halves`]), and whether that one is to go
/// on because the PC's memory got short.
struct Ended {
    said: String,
    whole: bool,
    halves: bool,
    full: bool,
}

fn work(pipelines: Pipelines, lists: &[PathBuf], drawn: Vec<Wanted>, ours: &OfOurs, threads: usize, game: Option<ByGame>) -> Result<(), String> {
    let sheet = game.as_ref().map(|game| &*game.sheet);
    let suspects = game.as_ref().map_or_else(HashMap::new, |game| after_a_crash(&pipelines, &game.sheet));
    let look = |far| game.as_ref().is_none_or(|game| game.goes_on(far));
    let Ended { said, whole, halves, full } = all(&pipelines, lists, drawn, ours, threads, sheet, &suspects, &look)?;
    // (While they are open.)
    let files = driver::files();
    // Behind this all of it is on disk.
    drop(pipelines);
    if let Some(game) = &game {
        game.sheet.write(&files);
        game.sheet.halves.store(halves.into(), Release);
        game.sheet.whole.store(whole.into(), Release);
        game.sheet.full.store(full.into(), Release);
    }
    tracing::info!("PC renderer: the driver and Windows have something of it in: {}", files.join("; "));
    let end = match (whole, halves) {
        (true, false) => "every pipeline is compiled and there is nothing else to do",
        (true, true) => "every pipeline that is this one's to compile is, and the next one does the rest",
        (false, _) if full => "the PC's memory gets short, so another process goes on",
        (false, _) => "not every pipeline is compiled",
    };
    tracing::info!("PC renderer: {end}: {said}; at most {} MiB of memory", most_memory() >> 20);
    Ok(())
}

/// The most this process had of what Windows can give out, memory and page file.
fn most_memory() -> usize {
    let mut of = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: a plain question into our own structure. (It stays empty if there is no answer.)
    let _ = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut of, of.cb) };
    of.PeakPagefileUsage
}

/// What the process before this one left when it crashed: the pipeline it crashed on alone goes on the list, those it had in hand are to be made alone.
fn after_a_crash(pipelines: &Pipelines, sheet: &Sheet) -> HashMap<Name, usize> {
    let suspects = sheet.hand.left(&mut |name, of| {
        tracing::warn!("PC renderer: the driver's compiler crashed on this again, or took too much memory, when it was made alone, so it is left out from now on: {name:032x} {of}");
        if let Some(broken) = pipelines.broken() {
            broken.add(name, of);
        }
        sheet.listed.fetch_add(1, Release);
    });
    if !suspects.is_empty() {
        tracing::warn!("PC renderer: the process that compiled before crashed; {} that were in hand then are made first, one at a time:", suspects.len());
        suspects.iter().for_each(|(name, &at)| tracing::warn!("PC renderer: was in hand: {name:032x} {}", sheet.hand.called(at)));
    }
    suspects
}

/// Compiles every pipeline the engine is known to create (`lists`: [`created`]; one that is not there is passed over) that is not kept on disk yet, and what
/// of `ours` is not finished. It can be broken off at any time: what is written stays. `look` gets how far it is, again and again, and says whether to go on.
/// `sheet`: where it says what each thread compiles; `suspects`: what goes first, one at a time, with its places there ([`after_a_crash`]).
#[allow(clippy::too_many_arguments)]
fn all(
    pipelines: &Pipelines,
    lists: &[PathBuf],
    drawn: Vec<Wanted>,
    ours: &OfOurs,
    threads: usize,
    sheet: Option<&Sheet>,
    suspects: &HashMap<Name, usize>,
    look: &dyn Fn(Far) -> bool,
) -> Result<Ended, String> {
    let hand = sheet.map(|sheet| &sheet.hand);
    let mut listed = Vec::new();
    for list in lists.iter().filter(|l| l.exists()) {
        match created::pipelines(list) {
            Ok(some) => listed.extend(some),
            Err(why) => tracing::warn!(why, "PC renderer: a list of pipelines is passed over"),
        }
    }
    if listed.is_empty() {
        return Err(format!("no list of the engine's pipelines is there: {lists:?}"));
    }
    // (Behind this PC's own. What fades elsewhere has its form for that compiled here, too.)
    let others = often(OFTEN, &listed, &drawn);
    let mut wanted = in_order(listed, [drawn, others].concat());
    let base = wanted.len();
    let (failed, missing) = (Mutex::new(Vec::<String>::new()), Mutex::new(Vec::<(usize, Missing)>::new()));
    let (suspected, never) = (Mutex::new(HashMap::<usize, usize>::new()), AtomicUsize::new(0));
    let (listed_names, alike) = (Mutex::new(std::collections::HashSet::<Name>::new()), AtomicUsize::new(0));
    let hdr_variants = Mutex::new(Vec::<(usize, Result<(Missing, Name), String>)>::new());
    let mut looks = |n: usize| look(Far { looked: n as u32, ..Far::default() });
    let looked = each(base, threads, &mut looks, &|i| {
        let (of, quad) = &wanted[i].1;
        let sdr_name = match pack::with_hdr(false, || pipelines.missing(of, *quad)) {
            Ok((Missing::Nothing, name)) => Some(name),
            Ok((Missing::Never, name)) => {
                never.fetch_add(1, Relaxed);
                Some(name)
            }
            // (Of those that differ in their depth bias alone one is enough.)
            Ok((_, name)) if pipelines.listed(of) && !lock(&listed_names).insert(name) => {
                alike.fetch_add(1, Relaxed);
                Some(name)
            }
            Ok((what, name)) => {
                lock(&missing).push((i, what));
                if let Some(&at) = suspects.get(&name) {
                    lock(&suspected).insert(i, at);
                }
                Some(name)
            }
            Err(why) => {
                lock(&failed).push(why);
                None
            }
        };
        if of.pixel.is_some_and(Pack::is_hdr_join) || of.compute.is_some_and(Pack::is_hdr_join) {
            let hdr = pack::with_hdr(true, || pipelines.missing(of, *quad));
            if !matches!(&hdr, Ok((_, name)) if Some(*name) == sdr_name) {
                lock(&hdr_variants).push((i, hdr));
            }
        }
    });
    let mut hdr_variants = hdr_variants.into_inner().unwrap_or_else(PoisonError::into_inner);
    hdr_variants.sort_unstable_by_key(|(i, _)| *i);
    for (src, result) in hdr_variants {
        let j = wanted.len();
        wanted.push(wanted[src].clone());
        match result {
            Ok((Missing::Nothing, _)) => {}
            Ok((Missing::Never, _)) => drop(never.fetch_add(1, Relaxed)),
            Ok((_, name)) if pipelines.listed(&wanted[j].1.0) && !lock(&listed_names).insert(name) => {
                alike.fetch_add(1, Relaxed);
            }
            Ok((what, name)) => {
                lock(&missing).push((j, what));
                if let Some(&at) = suspects.get(&name) {
                    lock(&suspected).insert(j, at);
                }
            }
            Err(why) => lock(&failed).push(why),
        }
    }
    // (With other programs in the place of some, those that stay away are wanted still. One that cannot be described has nothing that is kept; many of them
    // say that something is wrong with the programs.)
    if looked && few(lock(&failed).len(), wanted.len()) && std::env::var_os("LARP_PC_RENDER_SWAP").is_none() {
        pipelines.only_these();
    }
    let mut missing = missing.into_inner().unwrap_or_else(PoisonError::into_inner);
    missing.sort_unstable_by_key(|(i, _)| *i);
    let (suspected, never) = (suspected.into_inner().unwrap_or_else(PoisonError::into_inner), never.into_inner());
    let many = wanted.len().saturating_sub(alike.into_inner());
    let there = many.saturating_sub(missing.len() + lock(&failed).len() + never);
    let mut turn = in_turn(&wanted, &missing, &|of| pipelines.work(of));
    let OfOurs { all: ours, finished } = ours;
    let mut ours: Vec<_> = ours.iter().filter(|one| !pipelines.broken().is_some_and(|broken| broken.has(one.name))).collect();
    let mut left = 0;
    if looked && sheet.is_some_and(|sheet| sheet.ours_go(!ours.is_empty(), missing.len()) == LATER) {
        // (Also those that are there go with what the driver keeps.)
        if let Some(Err(why)) = finished.as_ref().map(Finished::none_is) {
            tracing::warn!("PC renderer: programs of ours that are finished: {why}");
        }
        left = ours.drain(..).map(|one| one.work).sum();
    }
    ours_in_turn(&mut ours, &|name| finished.as_ref().is_some_and(|finished| finished.has(name)));
    // (In front of their row, where they are made alone.)
    ours.sort_by_key(|one| !suspects.contains_key(&one.name));
    turn.sort_by_key(|(i, _)| !suspected.contains_key(i));
    let alone = [ours.iter().filter(|one| suspects.contains_key(&one.name)).count(), suspected.len()];
    if let Some(hand) = hand.filter(|_| looked) {
        // (Made after all, before the crash, or not wanted any more.)
        let left = |at: &&usize| !suspected.values().any(|a| a == *at) && !ours.iter().any(|one| suspects.get(&one.name) == Some(*at));
        suspects.values().filter(left).for_each(|&at| hand.ends(at));
    }
    let total = ours.len() + turn.len();
    let recompiled_before = pipelines.recompiled_rest();
    let halves = pipelines.finishes() && missing.iter().any(|(_, what)| *what == Missing::Whole);
    // (What the next process does of it is work, too.)
    let later: HashSet<usize> = missing.iter().filter(|(_, what)| halves && *what == Missing::Whole).map(|(i, _)| *i).collect();
    let engines = turn.iter().map(|(i, work)| if later.contains(i) { work + work.div_ceil(REST) } else { *work });
    let work: u32 = ours.iter().map(|one| one.work).chain(engines).chain([left]).sum();
    let (done, took, began) = (AtomicU32::new(0), AtomicU32::new(0), Instant::now());
    let said = |made: usize| {
        let (done, took, minutes, failed) = (done.load(Relaxed), took.load(Relaxed), began.elapsed().as_secs_f64() / 60.0, lock(&failed));
        format!(
            "{made} of {} compiled in {minutes:.1} minutes, {:.0} % of the work ({done} ms expected, {took} on {threads} threads), {there} of {} were \
             there, {} cannot be{}; {} are programs of ours; {}{}",
            total,
            f64::from(done) / f64::from(work.max(1)) * 100.0,
            wanted.len(),
            failed.len(),
            if never > 0 { format!(", {never} the driver's compiler crashes on") } else { String::new() },
            ours.len(),
            pipelines.kept(),
            failed.first().map_or(String::new(), |f| format!("; the first that cannot be: {f}"))
        )
    };
    let (mut last, mut at, full) = (Instant::now(), 0, Cell::new(false));
    let own = only_compiles().is_some();
    let refused = AtomicU32::new(0);
    let mut looks = |made: usize| {
        at = made;
        if own && refuses(refused.load(Relaxed), pipelines.has_new(), || Memory::now().is_some_and(|now| now.is_there())) {
            tracing::warn!(
                "PC renderer: compiling before play: the driver has refused {} pipelines for want of memory and made none, and Windows has enough of it: this process ends. \
                 A clean installation of the driver and an empty shader cache have helped: {}",
                refused.load(Relaxed),
                said(made)
            );
            gone(REFUSES);
        }
        // (Somebody has to be there to start the next one, which would come no further than this one if nothing is made yet.)
        if hand.is_some() && made > 0 && !full.get() {
            full.set(Memory::now().is_some_and(|now| now.is_filling()));
        }
        if last.elapsed() >= SAID {
            last = Instant::now();
            tracing::info!("PC renderer: compiling before play: {}", said(made));
        }
        let far = Far { looked: wanted.len() as u32, missing: total as u32, made: made as u32, work, done: done.load(Relaxed) };
        look(far) && !full.get() && pipelines.not_kept() < LOST
    };
    let (longest, fresh) = (Mutex::new((0, "")), AtomicU32::new(0));
    // Tells where the next process can read it what is made now, before the driver gets it.
    let begins = |suspect: Option<usize>, place: &mut Option<usize>, name: Name, of: &dyn std::fmt::Display| {
        if let Some(hand) = hand {
            suspect.inspect(|&at| hand.alone(at));
            *place = suspect.or_else(|| hand.begins(name, of));
        }
    };
    let make = |k: usize| {
        let (began, mut place) = (Instant::now(), None);
        let suspect = match ours.get(k) {
            Some(one) => suspects.get(&one.name).copied(),
            None => suspected.get(&turn[k - ours.len()].0).copied(),
        };
        let (came, work) = if let Some(one) = ours.get(k) {
            begins(suspect, &mut place, one.name, &one.what);
            let came = (one.make)().map_err(|why| format!("{}: {why}", one.what));
            let ms = began.elapsed().as_millis() as u32;
            match finished {
                Some(finished) if came.is_ok() && from_disk(ms, one.work) => finished.add(one.name),
                Some(_) if came.is_ok() => drop(fresh.fetch_add(1, Relaxed)),
                _ => {}
            }
            let mut longest = lock(&longest);
            *longest = (*longest).max((ms, &one.what));
            (came, one.work)
        } else {
            let (i, work) = turn[k - ours.len()];
            let (_, (of, quad)) = &wanted[i];
            (pack::with_hdr(i >= base, || pipelines.keep_told(of, *quad, &mut |name, of| begins(suspect, &mut place, name, of))).map(drop), work)
        };
        if let Err(why) = came {
            refused.fetch_add(for_memory(&why).into(), Relaxed);
            lock(&failed).push(why);
        }
        took.fetch_add(began.elapsed().as_millis() as u32, Relaxed);
        if suspect.is_some() {
            // (The driver's own threads may be the ones that crash on it.)
            let since = Instant::now();
            driver::quiet(&mut |_| since.elapsed() < CALM);
        }
        if let Some((hand, at)) = hand.zip(place) {
            hand.ends(at);
        }
        done.fetch_add(work, Relaxed);
    };
    // (Suspects first. Then ours: the longest of all are among them.)
    let [first, behind] = alone;
    let whole = looked
        && each_of(&[(first, 1), (behind, 1)], 1, &mut looks, &|k| make(if k < first { k } else { ours.len() + k - first }))
        && each_of(&[(ours.len() - first, passes::AT_ONCE), (turn.len() - behind, usize::MAX)], threads, &mut |made| looks(first + behind + made), &|k| {
            make(if k < ours.len() - first { first + k } else { behind + first + k })
        });
    let (ms, what) = *lock(&longest);
    if ms > 0 {
        tracing::info!(ms, what, "PC renderer: {} programs of ours were to be compiled, and this one took longest", ours.len());
    }
    let full = full.get() && !whole;
    if whole && total > 0 || full {
        // (What it gives Windows it betters behind everybody's back.)
        let since = Instant::now();
        driver::quiet(&mut |_| since.elapsed() < BETTERED && (full || looks(total)));
    }
    if pipelines.not_kept() >= LOST {
        tracing::warn!("PC renderer: what is compiled cannot be written: is the disk full?");
    }
    let anew = pipelines.recompiled_rest().saturating_sub(recompiled_before);
    let halves = halves || fresh.into_inner() > 0 || left > 0 || anew > 0;
    Ok(Ended { said: said(at), whole, halves, full })
}

/// Whether the driver found no memory for this one.
fn for_memory(why: &str) -> bool {
    why.contains("(0x8007000E)")
}

/// Whether the driver refuses whatever it is given: `refused` for want of memory, not one made anew (`new`), and `there` is memory. Seen with NVIDIA's
/// 621.47 on two PCs; on one a clean installation of the driver and an empty shader cache ended it. Each that is refused leaves some 10 MiB behind for
/// good, so the process would fill the PC and end for that ([`filling`]), and one more after it, thirty times.
fn refuses(refused: u32, new: bool, there: impl FnOnce() -> bool) -> bool {
    refused >= REFUSED && !new && there()
}

/// Whether one of ours that takes the driver `work` ms to compile was there already, when it came after `ms`.
fn from_disk(ms: u32, work: u32) -> bool {
    ms <= (work / 10).max(100)
}

/// Whether so many of `all` are no reason to wonder: this PC's own list may have a pipeline of a program the pack does not have.
fn few(some: usize, all: usize) -> bool {
    some * 100 <= all
}

/// Leaves those of ours that are not `finished`, the longest first.
fn ours_in_turn(ours: &mut Vec<&Ours>, finished: &dyn Fn(Name) -> bool) {
    ours.retain(|one| one.lacks || !finished(one.name));
    ours.sort_by_key(|one| Reverse(one.work));
}

/// The order to compile `missing` in (places in `wanted`: [`in_order`]), each with what it costs.
///
/// When the driver has just had the programs of a pipeline it is through with it in no time; but two threads with the same programs at the same time do
/// all of it twice. So of what is wanted alike, one with each pair of programs goes first, and of these the largest: the game would stand still for
/// longest because of them, and at the end the last of them would keep everybody waiting for one thread.
fn in_turn(wanted: &[(u8, Wanted)], missing: &[(usize, Missing)], work: &dyn Fn(&Pipeline) -> u32) -> Vec<(usize, u32)> {
    let mut known = HashSet::new();
    let costs = |&(i, what): &(usize, Missing)| {
        let (of, quad) = &wanted[i].1;
        let new = known.insert(([of.compute, of.mesh, of.vertex, of.pixel], *quad));
        let whole = if new { work(of).max(AGAIN) } else { AGAIN };
        (i, if what == Missing::Rest { whole.div_ceil(REST) } else { whole })
    };
    let mut turn: Vec<_> = missing.iter().map(costs).collect();
    turn.sort_by_key(|&(i, work)| (wanted[i].0, Reverse(work)));
    turn
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Does something for every number below `n`, on so many threads. Meanwhile `look` gets how many are done and says whether to go on; if not, what
/// is begun is brought to its end. Whether all were done.
fn each(n: usize, threads: usize, look: &mut dyn FnMut(usize) -> bool, does: &(dyn Fn(usize) + Sync)) -> bool {
    each_of(&[(n, usize::MAX)], threads, look, does)
}

/// [`each`] for several rows of numbers, one behind the other: how many each has, and how many threads may be at it at a time (at least one). The others are at
/// the next row meanwhile.
fn each_of(rows: &[(usize, usize)], threads: usize, look: &mut dyn FnMut(usize) -> bool, does: &(dyn Fn(usize) + Sync)) -> bool {
    let (done, goes_on) = (AtomicUsize::new(0), AtomicBool::new(true));
    let mut n = 0;
    let rows: Vec<_> = rows
        .iter()
        .map(|&(many, most)| {
            let first = n;
            n += many;
            (AtomicUsize::new(first), n, most)
        })
        .collect();
    let work = |thread: usize| {
        for (next, end, _) in rows.iter().filter(|(_, _, most)| thread < *most) {
            while goes_on.load(Relaxed) {
                let i = next.fetch_add(1, Relaxed);
                if i >= *end {
                    break;
                }
                does(i);
                done.fetch_add(1, Relaxed);
            }
        }
    };
    let work = &work;
    std::thread::scope(|s| {
        let all: Vec<_> = (0..threads.max(1)).map(|thread| s.spawn(move || work(thread))).collect();
        while all.iter().any(|t| !t.is_finished()) {
            if !look(done.load(Relaxed)) {
                goes_on.store(false, Relaxed);
            }
            std::thread::sleep(LOOK);
        }
    });
    look(done.load(Relaxed));
    done.load(Relaxed) == n
}

#[cfg(test)]
#[path = "prepare_tests.rs"]
mod tests;
