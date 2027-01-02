//! The engine's pipelines as pipelines of the card.
//!
//! [`Pipelines::get`] answers at once: what to set for a draw (the plan, the root signature) follows from the programs' binding data and
//! takes microseconds. The driver's own compile takes milliseconds to seconds, so the pipeline state comes later, from a thread of ours;
//! the recorder asks [`Made::state`] and leaves the draw out, or waits, while there is none. What a draw wants is made before what is only
//! made ahead ([`Pipelines::prepare`]), also when it was asked for ahead first.
//!
//! The driver has a third of a megabyte and more for each state, so not all that was ever drawn with can stay: when there are too many
//! ([`KEPT`]), those nobody wanted for longest go ([`Pipelines::turn`]). The [`Made`] stays, and its state is made again when a draw wants it.
//!
//! The same description gives the same [`Made`], and pipelines with equal root signatures or plans share one object of each: a recorder
//! that compares pointers knows what it need not set again.
//!
//! What differs from the engine's description, and why:
//!
//! * A **quad** pipeline draws a part of each four pixels, which the engine says with a sample mask where one sample is a pixel. Here every
//!   sample is a pixel's only one, so the mask is all ones and the pixel program leaves the pixels out itself: the pack's form for that,
//!   or [`QUAD_MASK_SHADER`] where the pipeline has no pixel program.
//! * A **rectangle** list is three corners a rectangle, which D3D12 has no topology for ([`Rectangles`]).
//! * **Joined pairs** of a mesh and a pixel program ([`super::joined`]), and formats the card does not have ([`super::formats`]).
//! * **Blending into whole numbers** ([`blend`]).
//!
//! What the driver's compiler made of a pipeline is kept on disk ([`super::compiled`]) and given back to it the next time.
//!
//! While a picture stands still because draws wait for more pipelines than there are threads, others help with those ([`Pipelines::helped`]), as many
//! as the PC has memory for.
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::E_OUTOFMEMORY;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_BELOW_NORMAL};
use windows::core::{Interface, PCSTR};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;

use super::bindings::Bindings;
use super::broken::Broken;
use super::compiled::{self, Compiled, NAMELESS, Name};
use super::desc::{Graphics, Input, Pipeline, Stage, TOPOLOGY_QUADS, TOPOLOGY_RECTANGLES};
use super::filling::Memory;
use super::finished::Finished;
use super::formats::{Formats, plain};
use super::pack::{Code, Pack};
use super::plan::{Plan, Source};
use super::tape::List;
use super::{frames, joined, list_bias, meshtrim, micromaps, rectangles, rootsig, sampler_places, slow, values};

/// shaders/quad_mask.hlsl, as its header says how.
pub const QUAD_MASK_SHADER: &[u8] = include_bytes!("../../shaders/quad_mask.dxil");

/// What [`QUAD_MASK_SHADER`] reads: the mask and a nought.
static QUAD_MASK_BINDINGS: LazyLock<Bindings> = LazyLock::new(|| Bindings {
    stage: Stage::Pixel,
    words: vec![(0, Source::QuadMask), (1, Source::Zero)],
    static_samplers: Vec::new(),
    root_cbvs: Vec::new(),
    root_srvs: Vec::new(),
    root_uavs: Vec::new(),
    system: false,
    reno4: false,
    cbvs: Vec::new(),
    raw_srvs: Vec::new(),
    structures: Vec::new(),
    srvs: Vec::new(),
    bundle: 0,
    uavs: Vec::new(),
    samplers: Vec::new(),
    halves: Vec::new(),
    slot_entries: Vec::new(),
    named: true,
    only_reads: false,
});

/// How a pipeline draws a list of rectangles (three corners each, the fourth follows from them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rectangles {
    /// It draws none.
    No,
    /// A geometry stage makes two triangles of each: draw the engine's vertices as a triangle list.
    GeometryStage,
    /// The vertex program works out six corners from the vertex number: draw twice the engine's vertices as a triangle list. No program of
    /// the pack does so today: it has the engine's own form of all of them, the five known as written over to expand included.
    Itself,
}

/// A pipeline: what to set for it, and its state as soon as that is made.
pub struct Made {
    /// What to set. Equal ones of one root signature are one object.
    pub plan: Arc<Plan>,
    /// None only where [`Self::failed`] says why. Equal ones are one object. Every one opens both descriptor heaps to the programs, so a
    /// list has to have both set (`SetDescriptorHeaps`) before it sets a signature.
    pub signature: Option<ID3D12RootSignature>,
    pub rectangles: Rectangles,
    /// It has no depth bias of its own: the list has to be told one whenever it is set ([`list_bias`]).
    pub(super) listed: bool,
    /// The state, in a box of its own. Null: there is none (yet, or any more).
    state: AtomicPtr<State>,
    /// Why there is none and never will be.
    failed: OnceLock<String>,
    /// For [`Self::wait`]: whether there is the one or the other. Whoever takes the state away holds this meanwhile.
    done: Mutex<bool>,
    told: Condvar,
    /// How urgently it was asked for: [`NOT_ASKED`], [`AHEAD`], [`SOON`] or [`NOW`]; [`BEGUN`] from the time on that a thread makes it.
    asked: AtomicU8,
    /// What its state is made of. None: there will be none.
    recipe: Option<Recipe>,
    /// By what its description says ([`super::ahead::name_of`]).
    name: Name,
    /// The same for whoever writes down what was drawn with. Another one only where several of the engine's share this: then that of the first.
    said: Name,
    /// The last turn ([`Pipelines::turn`]) in which a draw wanted it. 0: none did.
    last: AtomicU32,
    /// How often in a row there was no memory for its state, and before which turn it is not asked for again because of that ([`Self::later`]).
    short: AtomicU8,
    from: AtomicU32,
    /// Since when a thread makes it, by [`clock`]. 0: none does. 1: [`STUCK`], and the log has it.
    since: AtomicU64,
}

/// What the driver is at for longer than this nobody waits for any more: every frame would, for as long as it takes.
const STUCK: Duration = Duration::from_secs(60);

/// Milliseconds, and never few.
fn clock() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_millis() as u64 + 3_600_000
}

/// When a thread last began to make a pipeline or was through with one, by [`clock`].
static LAST: AtomicU64 = AtomicU64::new(0);

/// Whether the driver has got on with them of late. If it hangs in all threads at once, those that are not begun are never made, and never [`STUCK`].
fn gets_on() -> bool {
    clock().saturating_sub(LAST.load(Ordering::Relaxed)) <= STUCK.as_millis() as u64
}

/// A pipeline state, and whether some list had it set before ([`Made::set`]).
struct State {
    state: ID3D12PipelineState,
    used: OnceLock<()>,
    born: Instant,
    /// How often lists had it set, while somebody wants to know ([`slow::begins`]).
    sets: AtomicU32,
}

impl State {
    /// Sets it in a list ([`Made::set`]).
    fn set_in(&self, list: &ID3D12GraphicsCommandList7) {
        // SAFETY: a live list. (It does not hold on to the state, which stays until the card is through with it.)
        let set = || unsafe { list.SetPipelineState(&self.state) };
        let mut first = false;
        self.used.get_or_init(|| {
            first = true;
            set();
        });
        if !first {
            set();
        }
    }
}

/// Bit 0 of [`Made::state`] while [`Made::take`] checks `last`: [`Made::want`] treats it as absent, while [`Made::there`] masks it off so draws that already won `want()` never see null during rollback.
const TAKING: usize = 1;
const _: () = assert!(align_of::<State>() >= 2);

const NOT_ASKED: u8 = 0;
const AHEAD: u8 = 1;
const SOON: u8 = 2;
const NOW: u8 = 3;
const BEGUN: u8 = 4;

/// So many states stay at the most, but for those wanted lately. (In the game the driver has 0.3 MB for each. A long trip through all of the map's
/// kinds of places draws with some 4,500, one place with 1,500.)
pub(crate) const KEPT: usize = 4096;
/// Whoever waits for a pipeline this long sees it.
const LONG: Duration = Duration::from_millis(20);
/// How many of those are told of.
const TOLD: u64 = 64;

/// How many states stay on a PC with so many bytes of memory. What is there already nobody waits for: made during play one takes 2 ms, but now and then
/// 90, when Windows is putting its file of them in order ([`super::finished`]).
pub(crate) fn kept_with(memory: u64) -> usize {
    match memory >> 30 {
        0..20 => KEPT,
        20..44 => 2 * KEPT,
        _ => 4 * KEPT,
    }
}

/// This PC's total physical memory in bytes; 0: Windows does not say.
pub(super) fn memory_here() -> u64 {
    // SAFETY: a plain question; the structure says how large it is.
    unsafe {
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut all) == 0 { 0 } else { all.ullTotalPhys }
    }
}

/// Bytes of the PC's physical memory that are free now. (0: Windows does not say.)
pub(super) fn memory_free() -> u64 {
    // SAFETY: a plain question; the structure says how large it is.
    unsafe {
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut all) == 0 { 0 } else { all.ullAvailPhys }
    }
}

/// As many as stay on this one.
pub(crate) fn kept_here() -> usize {
    kept_with(memory_here())
}

/// With less than half of this free, idle pipelines on small-RAM PCs are trimmed back toward [`KEPT`]
/// (from Tequila 3d4e930, GPL-3.0-or-later).
pub(super) const ROOMY: u64 = 2 << 30;

/// Tracks physical RAM shortages across [`Pipelines::turn`] calls.
#[derive(Default)]
struct Shortage {
    low: bool,
    times: u32,
    least: Option<u64>,
}

impl Shortage {
    fn look(&mut self, free: u64) -> bool {
        if free != 0 {
            self.least = Some(self.least.map_or(free, |least| least.min(free)));
        }
        let begins = !self.low && (1..ROOMY).contains(&free);
        self.low = begins || (self.low && free < ROOMY + (512 << 20));
        self.times += u32::from(begins);
        begins
    }
}

/// `LARP_KEEP_GRAPHICS_PIPELINES=1`: keep all warmed graphics pipelines resident (never evict them mid-session),
/// trading RAM for fewer cutscene and travel re-compile stalls on high-RAM PCs (64 GB+ recommended; off by default).
pub(super) fn keep_graphics_asked() -> bool {
    std::env::var("LARP_KEEP_GRAPHICS_PIPELINES")
        .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// `LARP_PC_SHORTAGE=0`: allow low-RAM trim down to [`KEPT`] even on PCs with > 20 GiB RAM.
fn all_stay_short() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| super::card::says("LARP_PC_SHORTAGE") && kept_with(memory_here()) > KEPT)
}

/// `LARP_PC_KEEP_COMPUTE=0`: compute pipelines go like any other while memory is short ([`Pipelines::compute_stays`]).
/// Default on (Tequila 3d4e930, GPL-3.0-or-later).
pub(super) fn compute_stays_asked() -> bool {
    super::card::says("LARP_PC_KEEP_COMPUTE")
}

/// So many turns a state stays at least after a draw wanted it.
pub(crate) const STAYS: u32 = 60;
/// One there was no memory for is tried so often in all, with so many turns between.
const TRIES: u8 = 5;
const PAUSE: u32 = 10;
/// A picture that stays this long stands still: nobody plays, and the PC's other processors are free to help ([`Pipelines::helped`]).
const STILL: Duration = Duration::from_millis(500);

impl Made {
    /// The pipeline state, once it is made. It stays for [`STAYS`] turns after a draw wanted it ([`Pipelines::want`]).
    pub fn state(&self) -> Option<&ID3D12PipelineState> {
        Some(&self.there()?.state)
    }

    pub(super) fn is_compute(&self) -> bool {
        self.recipe.as_ref().is_some_and(|r| r.graphics.is_none())
    }

    fn there(&self) -> Option<&State> {
        let state = self.state.load(Ordering::SeqCst).map_addr(|a| a & !TAKING);
        // SAFETY: a box of [`Self::finish`]'s, or null. Who takes it away lets nobody have it who may still use it ([`Pipelines::turn`]).
        unsafe { state.as_ref() }
    }

    /// Sets the pipeline state in `list`. False: there is none (yet).
    ///
    /// Lists recorded side by side should set it this way, and begin without one (`Reset` with none): the first of them goes alone. Two
    /// threads that set the same new state at the same moment have brought NVIDIA's driver down; it seems to finish a state when it is
    /// first set, and not to guard that.
    pub(crate) fn set<'a>(&self, list: impl Into<List<'a>>) -> bool {
        let Some(state) = self.there() else { return false };
        let began = slow::begins();
        // (By its address: it stays until the card is through with every list that may have it, and nobody else takes it away.)
        let place = std::ptr::from_ref(state);
        let set = move |list: &ID3D12GraphicsCommandList7| {
            // SAFETY: a live list, and a state that stays.
            unsafe { (*place).set_in(list) };
            true
        };
        // SAFETY: as above.
        unsafe { list.into().draws_from_now(set) };
        if began.is_some() {
            slow::is_over(began, || format!("to set {}", self.past()));
            state.sets.fetch_add(1, Ordering::Relaxed);
        }
        true
    }

    /// [`Self::set`] in a list on a tape, by whoever plays that, and as soon as there is a state: a draw wanted it and asked for it, but does not wait
    /// for it itself. If there never is one, what the list draws with it is left out. `is_over`: how long the player waited, and whether for
    /// something.
    ///
    /// # Safety
    /// This and what `is_over` points to live until the card is through with the list.
    pub(crate) unsafe fn set_when_there(&self, list: &List, is_over: impl FnOnce(Duration, bool)) {
        let place = std::ptr::from_ref(self);
        let set = move |list: &ID3D12GraphicsCommandList7| {
            let began = Instant::now();
            // SAFETY: the caller's.
            let made = unsafe { &*place };
            made.wait_until_over();
            let state = made.there();
            is_over(began.elapsed(), state.is_some());
            if let Some(state) = state {
                state.set_in(list);
            }
            state.is_some()
        };
        // SAFETY: the caller's. (The state stays, because a draw wanted it.)
        unsafe { list.draws_from_now(set) };
    }

    pub(super) fn name(&self) -> Name {
        self.name
    }

    /// There is no state of it, and nobody asked for one since it went.
    fn is_idle(&self) -> bool {
        self.failed().is_none() && self.asked.load(Ordering::Acquire) == NOT_ASKED
    }

    /// The programs, and what became of the state so far.
    pub(super) fn past(&self) -> String {
        let programs = self.recipe.as_ref().map(|r| r.programs.to_string()).unwrap_or_default();
        match self.there() {
            Some(s) => format!("{programs}, made {:.1} s ago and set {} times since", s.born.elapsed().as_secs_f64(), s.sets.load(Ordering::Relaxed)),
            None => format!("{programs}, which is gone"),
        }
    }

    /// Why there is no pipeline state and never will be.
    pub fn failed(&self) -> Option<&str> {
        self.failed.get().map(String::as_str)
    }

    /// [`Self::state`], after waiting for it up to `most`. None when it failed or takes longer.
    pub fn wait(&self, most: Duration) -> Option<&ID3D12PipelineState> {
        self.wait_for(Some(most));
        self.state()
    }

    /// [`Self::wait`] for a draw that may be made only once: while the driver is at it, it is not left out because `most` is over.
    /// Ends when the driver is done, refuses it, or is [`Self::is_stuck`] (Tequila v2.0.0 `2476f375`, thefrizzynero).
    pub(super) fn wait_once(&self, most: Duration) -> bool {
        self.wait(most).is_some() || {
            while self.is_begun() && !self.is_stuck() && self.failed().is_none() && self.wait(Duration::from_secs(1)).is_none() {}
            self.state().is_some()
        }
    }

    /// The driver is at it now.
    fn is_begun(&self) -> bool {
        self.since.load(Ordering::Acquire) != 0
    }

    /// Waits, however long it takes, until it is made or it is known that it never will be: whoever makes it comes to an end, or is [`STUCK`].
    pub(super) fn wait_until_over(&self) {
        self.wait_for(None);
    }

    /// From Darner by TrustNo1 (GPL-3.0-or-later), by way of Tequila 0.8: a wait ends where the driver may never be done.
    fn wait_for(&self, most: Option<Duration>) {
        let began = Instant::now();
        let mut done = lock(&self.done);
        while !*done && self.asked.load(Ordering::Acquire) != NOT_ASKED && !self.is_stuck() {
            if gets_on() {
                crate::engine::watchdog::goes_on();
            }
            // (Nobody says when it is stuck.)
            let left = most.map_or(Duration::MAX, |most| most.saturating_sub(began.elapsed())).min(Duration::from_secs(1));
            if left.is_zero() {
                return;
            }
            done = self.told.wait_timeout(done, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        // (Only while the lock is held: afterwards it may be made.)
        if !*done && self.is_stuck() && self.since.swap(1, Ordering::AcqRel) != 1 {
            let programs = self.recipe.as_ref().map(|r| r.programs.to_string()).unwrap_or_default();
            tracing::warn!("PC renderer: {programs}: the driver has been making it for {STUCK:?}; what it draws is left out until it is there");
        }
    }

    fn is_stuck(&self) -> bool {
        let since = self.since.load(Ordering::Acquire);
        since != 0 && clock().saturating_sub(since) > STUCK.as_millis() as u64
    }

    /// For whoever began to make it.
    fn finish(&self, result: Result<ID3D12PipelineState, String>) {
        let mut done = lock(&self.done);
        self.since.store(0, Ordering::Release);
        LAST.store(clock(), Ordering::Relaxed);
        match result {
            Ok(state) => {
                self.short.store(0, Ordering::Relaxed);
                let state = State { state, used: OnceLock::new(), born: Instant::now(), sets: AtomicU32::new(0) };
                self.state.store(Box::into_raw(Box::new(state)), Ordering::SeqCst);
            }
            Err(why) => drop(self.failed.set(why)),
        }
        *done = true;
        self.told.notify_all();
    }

    /// For whoever began to make it, when there was no memory for it in this turn: that may pass, so whoever draws with it asks once more a while later.
    /// False: it was so too often, and it ends like all that is refused.
    fn later(&self, turn: u32) -> bool {
        let mut done = lock(&self.done);
        self.since.store(0, Ordering::Release);
        LAST.store(clock(), Ordering::Relaxed);
        if self.short.fetch_add(1, Ordering::Relaxed) + 1 >= TRIES {
            return false;
        }
        self.from.store(turn + PAUSE, Ordering::Relaxed);
        self.asked.store(NOT_ASKED, Ordering::Release);
        // (Nobody waits for it meanwhile.)
        *done = true;
        self.told.notify_all();
        true
    }

    /// Somebody asks for it: how urgently others had before. None: not again yet ([`Self::later`]).
    fn ask(&self, urgency: u8, turn: u32) -> Option<u8> {
        // (Its state is being taken away now, perhaps: that is over, or not begun, with this.)
        let mut done = lock(&self.done);
        if turn < self.from.load(Ordering::Relaxed) {
            return None;
        }
        let before = self.asked.fetch_max(urgency, Ordering::AcqRel);
        if before == NOT_ASKED && self.failed().is_none() {
            *done = false;
        }
        Some(before)
    }

    /// For one thread alone: whether it is to make it now. (It stands in two queues when it was asked for ahead of its time first.)
    fn begin(&self) -> bool {
        let begins = self.asked.fetch_update(Ordering::AcqRel, Ordering::Acquire, |a| matches!(a, AHEAD | SOON | NOW).then_some(BEGUN)).is_ok();
        if begins {
            self.since.store(clock(), Ordering::Release);
            LAST.store(clock(), Ordering::Relaxed);
        }
        begins
    }

    /// A draw will use the state, if there is one: from here on it stays for [`STAYS`] turns. (A draw writes here first and looks for the state
    /// then; [`Self::take`] takes the state first and looks here then. So one of them sees the other.)
    fn want(&self, turn: u32) -> bool {
        if self.last.load(Ordering::Relaxed) != turn {
            self.last.swap(turn, Ordering::SeqCst);
        }
        let state = self.state.load(Ordering::SeqCst);
        !state.is_null() && (state.addr() & TAKING) == 0
    }

    /// Takes the state away, unless a draw wanted it after turn `until`. It can be asked for again then.
    fn take(&self, until: u32) -> Option<Box<State>> {
        meanwhile(0);
        // (A draw that finds none meanwhile comes to this lock too, in [`Shared::ask`].)
        let mut done = lock(&self.done);
        let state = self.state.load(Ordering::Acquire);
        if state.is_null() || (state.addr() & TAKING) != 0 {
            return None;
        }
        let taking = state.map_addr(|a| a | TAKING);
        if self.state.compare_exchange(state, taking, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return None;
        }
        if self.last.load(Ordering::SeqCst) > until {
            self.state.store(state, Ordering::SeqCst);
            return None;
        }
        meanwhile(1);
        self.state.store(std::ptr::null_mut(), Ordering::SeqCst);
        self.asked.store(NOT_ASKED, Ordering::Release);
        // (Nobody waits for it meanwhile: [`Self::ask`] resets this under the same lock when asked again.)
        *done = true;
        self.told.notify_all();
        // SAFETY: a box of [`Self::finish`]'s, and nobody else took it.
        Some(unsafe { Box::from_raw(state) })
    }

    /// A pipeline there will be no state of.
    fn refused(why: String, name: Name) -> Self {
        let made = Self::new(Arc::new(Plan { slot_entries: Vec::new(), slot_index: Default::default(), writes_any: false, named: false, system: None, reno4: None, stages: Vec::new(), dwords: 0 }), None, Rectangles::No, None, name);
        made.finish(Err(why));
        made
    }

    fn new(plan: Arc<Plan>, signature: Option<ID3D12RootSignature>, rectangles: Rectangles, recipe: Option<Recipe>, name: Name) -> Self {
        Self {
            plan,
            signature,
            rectangles,
            listed: false,
            state: AtomicPtr::default(),
            failed: OnceLock::new(),
            done: Mutex::new(false),
            told: Condvar::new(),
            asked: AtomicU8::new(NOT_ASKED),
            recipe,
            name,
            said: name,
            last: AtomicU32::new(0),
            short: AtomicU8::new(0),
            from: AtomicU32::new(0),
            since: AtomicU64::new(0),
        }
    }
}

/// Where a test does what another thread may do just then.
#[inline]
fn meanwhile(_place: usize) {
    #[cfg(test)]
    tests::MEANWHILE.with_borrow_mut(|m| m[_place].take()).into_iter().for_each(|f| f());
}

/// How far the pipelines asked for are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// Of those made, the ones the driver had only to be given back, and the time those took.
    pub from_disk: u64,
    pub from_disk_milliseconds: f64,
    pub made: u64,
    pub failed: u64,
    /// Asked for and not made yet.
    pub waiting: u64,
    /// What the threads spent on them, all together and for the slowest one.
    pub milliseconds: f64,
    pub longest_milliseconds: f64,
    /// States taken away again because nobody wanted them for long.
    pub gone: u64,
    pub signatures: usize,
    pub plans: usize,
    /// Those made by helpers ([`Pipelines::helped`]), and the most that were at it at a time.
    pub helped: u64,
    pub most_helpers: usize,
    /// How often there was no memory for another, and the MiB that were free the last time.
    pub no_room: u64,
    pub free_then: u64,
}

/// The pipelines of one device.
pub struct Pipelines {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
    /// Warmed graphics pipelines stay resident and are never evicted mid-session ([`Self::keep_graphics`]).
    keep_graphics: bool,
    /// Compute pipelines stay while memory is short ([`Self::compute_stays`]).
    compute_stays: bool,
    /// So many states stay ([`KEPT`]).
    most: usize,
    shortage: Mutex<Shortage>,
}

struct Shared {
    device: ID3D12Device2,
    pack: Arc<Pack>,
    compiled: Option<Compiled>,
    /// Set where pipelines are only finished for later ([`Pipelines::finishing`]).
    finished: OnceLock<Finished>,
    /// What the driver's compiler crashes on: never given to it ([`Pipelines::without`]).
    broken: OnceLock<Broken>,
    /// The most threads that make things ahead at a time: a draw that waits finds another.
    most_ahead: usize,
    /// Lists set the depth bias of shadows ([`list_bias`]).
    list_bias: bool,
    formats: Formats,
    /// By [`key`].
    all: Mutex<HashMap<Vec<u8>, Arc<Made>>>,
    /// By their bytes, with the plans over each.
    signatures: Mutex<HashMap<Vec<u8>, (ID3D12RootSignature, Vec<Arc<Plan>>)>>,
    queues: Mutex<Queues>,
    /// Something is in the queues, or it is over.
    work: Condvar,
    asked: AtomicU64,
    made: AtomicU64,
    failed: AtomicU64,
    micros: AtomicU64,
    longest_micros: AtomicU64,
    from_disk: AtomicU64,
    from_disk_micros: AtomicU64,
    /// The log has the first pipeline that cannot be kept.
    said: AtomicBool,
    /// Those a draw waited [`LONG`] for.
    long: AtomicU64,
    /// Goes up with [`Pipelines::turn`]. Begins with 1.
    turn: AtomicU32,
    /// Those that have a state.
    there: Mutex<Vec<Arc<Made>>>,
    /// States taken away, and when: lists begun before that may still have them.
    going: Mutex<VecDeque<(Instant, Vec<Box<State>>)>>,
    gone: AtomicU64,
    /// So many may help at the most ([`Pipelines::helped`]).
    helpers: OnceLock<usize>,
    helped: AtomicU64,
    no_room: AtomicU64,
    free_then: AtomicU64,
    /// `Missing::Rest` pipelines compiled anew in [`Recipe::keep`], so they still need a finishing pass.
    recompiled_rest: AtomicU32,
}

#[derive(Default)]
struct Queues {
    now: VecDeque<Arc<Made>>,
    soon: VecDeque<Arc<Made>>,
    ahead: VecDeque<Arc<Made>>,
    /// Threads that make something no draw waits for now.
    at_ahead: usize,
    /// The threads that help now, the most there were, and how many the PC had memory for when the first of these came.
    helpers: usize,
    most_helpers: usize,
    room: usize,
    picture: Picture,
    over: bool,
}

/// The picture the window shows, as far as whoever takes a pipeline from the queues has seen: its number, and when it was first seen.
#[derive(Default)]
struct Picture(Option<(u64, Instant)>);

impl Picture {
    /// Whether it has been the same for [`STILL`]. `shown`: how many there were so far.
    fn stands(&mut self, shown: u64, now: Instant) -> bool {
        match self.0 {
            Some((seen, since)) if seen == shown => now.saturating_duration_since(since) >= STILL,
            _ => {
                self.0 = Some((shown, now));
                false
            }
        }
    }
}

/// A lock whose holder panicked is as good as before: nothing here is left half changed.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Pipelines {
    /// `threads`: how many pipelines are made at a time. (With none they only wait.)
    pub fn new(device: &ID3D12Device, pack: Arc<Pack>, threads: usize) -> Result<Self, String> {
        Self::with(device, pack, threads, None)
    }

    /// The same, which keeps what the driver makes.
    pub(crate) fn with(device: &ID3D12Device, pack: Arc<Pack>, threads: usize, compiled: Option<Compiled>) -> Result<Self, String> {
        Self::biased(device, pack, threads, compiled, list_bias::on(device))
    }

    /// `list_bias`: lists set the depth bias of shadows ([`list_bias`]).
    pub(super) fn biased(device: &ID3D12Device, pack: Arc<Pack>, threads: usize, compiled: Option<Compiled>, list_bias: bool) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            device: device.cast().map_err(|e| format!("a device without pipeline streams: {e}"))?,
            pack,
            compiled,
            finished: OnceLock::new(),
            broken: OnceLock::new(),
            most_ahead: if threads > 2 { threads - 2 } else { usize::MAX },
            list_bias,
            formats: Formats::of(device),
            all: Mutex::default(),
            signatures: Mutex::default(),
            queues: Mutex::default(),
            work: Condvar::new(),
            asked: AtomicU64::new(0),
            made: AtomicU64::new(0),
            failed: AtomicU64::new(0),
            micros: AtomicU64::new(0),
            longest_micros: AtomicU64::new(0),
            from_disk: AtomicU64::new(0),
            from_disk_micros: AtomicU64::new(0),
            said: AtomicBool::new(false),
            long: AtomicU64::new(0),
            turn: AtomicU32::new(1),
            there: Mutex::default(),
            going: Mutex::default(),
            gone: AtomicU64::new(0),
            helpers: OnceLock::new(),
            helped: AtomicU64::new(0),
            no_room: AtomicU64::new(0),
            free_then: AtomicU64::new(0),
            recompiled_rest: AtomicU32::new(0),
        });
        let start = |n| {
            let shared = shared.clone();
            std::thread::Builder::new().name(format!("pipelines {n}")).spawn(move || shared.make_all()).map_err(|e| format!("a thread for pipelines: {e}"))
        };
        let threads = (0..threads).map(start).collect::<Result<_, _>>()?;
        Ok(Self {
            shared,
            threads,
            keep_graphics: false,
            compute_stays: false,
            most: KEPT,
            shortage: Mutex::default(),
        })
    }

    /// From now on what counts as kept ([`Self::keep`]) has its other half with Windows, too; what `finished` does not know is made for that.
    pub(super) fn finishing(self, finished: Option<Finished>) -> Self {
        if let Some(finished) = finished {
            let _ = self.shared.finished.set(finished);
        }
        self
    }

    /// Those on this list are not made: they fail, and what draws with them is left out.
    pub(super) fn without(self, broken: Option<Broken>) -> Self {
        if let Some(broken) = broken {
            let _ = self.shared.broken.set(broken);
        }
        self
    }

    /// The list of [`Self::without`].
    pub(super) fn broken(&self) -> Option<&Broken> {
        self.shared.broken.get()
    }

    /// While the picture stands still and more draws wait for a pipeline than there are threads, up to `most` others help, as many as the PC has memory
    /// for ([`Shared::calls_another`]). Each goes as soon as there is another picture, or nothing more that a draw waits for.
    pub(crate) fn helped(self, most: usize) -> Self {
        let _ = self.shared.helpers.set(most);
        self
    }

    /// Keeps so many states instead of [`KEPT`].
    pub(crate) fn at_most(mut self, most: usize) -> Self {
        self.most = most;
        self
    }

    /// Keep all warmed graphics pipelines resident (never evict them mid-session); compute pipelines still follow normal eviction.
    pub(crate) fn keep_graphics(mut self, keep: bool) -> Self {
        self.keep_graphics = keep;
        self
    }

    /// Retain compute pipelines when physical RAM is short so compute dispatches do not stall on recompilation (Tequila 3d4e930, GPL-3.0-or-later).
    pub(crate) fn compute_stays(mut self, stay: bool) -> Self {
        self.compute_stays = stay;
        self
    }

    pub(crate) fn most(&self) -> usize {
        self.most
    }

    /// The pipeline of description `of`, for a draw or dispatch that wants it now. `quad`: the form that leaves out pixels of each four by
    /// the quad mask; of a compute program its raw version, if it has one ([`super::raw_shadows`]). Keep what it returns: each search writes the whole description down as its key.
    pub fn get(&self, of: &Pipeline, quad: bool) -> Arc<Made> {
        self.shared.get(of, quad, NOW)
    }

    /// [`Self::get`] for a pipeline a later draw may want: made when nothing else is to do.
    pub fn prepare(&self, of: &Pipeline, quad: bool) -> Arc<Made> {
        self.shared.get(of, quad, AHEAD)
    }

    /// [`Self::get`] without having it made: everything about it but its state.
    pub(super) fn known(&self, of: &Pipeline, quad: bool) -> Arc<Made> {
        self.shared.known(of, quad)
    }

    /// Has one made that is likely to be wanted in this very frame: before all that is made ahead, behind all that a draw waits for. False: that is not
    /// needed, or somebody asked for it before.
    pub(super) fn soon(&self, made: &Arc<Made>) -> bool {
        made.is_idle() && self.shared.ask(made, SOON)
    }

    /// Whether compute program `hash` has a raw version.
    pub(crate) fn has_raw(&self, hash: u64) -> bool {
        self.shared.pack.raw(hash).is_some()
    }

    pub fn stats(&self) -> Stats {
        let s = &*self.shared;
        let [made, failed, asked, micros, longest] = [&s.made, &s.failed, &s.asked, &s.micros, &s.longest_micros].map(|n| n.load(Ordering::Acquire));
        let most_helpers = lock(&s.queues).most_helpers;
        let signatures = lock(&s.signatures);
        Stats {
            helped: s.helped.load(Ordering::Acquire),
            most_helpers,
            no_room: s.no_room.load(Ordering::Acquire),
            free_then: s.free_then.load(Ordering::Acquire),
            from_disk: s.from_disk.load(Ordering::Acquire),
            from_disk_milliseconds: s.from_disk_micros.load(Ordering::Acquire) as f64 / 1000.0,
            made,
            failed,
            waiting: asked.saturating_sub(made + failed),
            milliseconds: micros as f64 / 1000.0,
            longest_milliseconds: longest as f64 / 1000.0,
            gone: s.gone.load(Ordering::Acquire),
            signatures: signatures.len(),
            plans: signatures.values().map(|s| s.1.len()).sum(),
        }
    }
}

impl Pipelines {
    /// Sees to it that what the driver makes of a pipeline is kept on disk, and holds it nowhere else. `Ok(false)`: it was there.
    pub(crate) fn keep(&self, of: &Pipeline, quad: bool) -> Result<bool, String> {
        self.keep_told(of, quad, &mut |_, _| {})
    }

    /// The same. `begins` hears the pipeline's name and programs right before the driver gets it, if it does.
    pub(super) fn keep_told(&self, of: &Pipeline, quad: bool, begins: &mut dyn FnMut(Name, &dyn std::fmt::Display)) -> Result<bool, String> {
        let s = &*self.shared;
        let compiled = s.compiled.as_ref().ok_or("there is no place to keep pipelines")?;
        s.recipe(of, quad)?.1.keep(s, compiled, begins)
    }

    /// Whether what is compiled from nothing here is left for another process to finish ([`Recipe::keep`]).
    pub(super) fn finishes(&self) -> bool {
        self.shared.finished.get().is_some() && in_two()
    }

    /// How many `Missing::Rest` pipelines were compiled anew in [`Recipe::keep`] and still need a finishing pass.
    pub(super) fn recompiled_rest(&self) -> u32 {
        self.shared.recompiled_rest.load(Ordering::Relaxed)
    }

    /// What [`Self::keep_told`] has to do for a pipeline, and the name it is kept under.
    pub(super) fn missing(&self, of: &Pipeline, quad: bool) -> Result<(Missing, Name), String> {
        let s = &*self.shared;
        let compiled = s.compiled.as_ref().ok_or("there is no place to keep pipelines")?;
        let recipe = s.recipe(of, quad)?.1;
        let (first, pixel) = recipe.programs.code(&s.pack).map_err(|why| format!("{}: {why}", recipe.programs))?;
        let name = recipe.name_with(&first, pixel.as_deref());
        Ok((recipe.missing(name, compiled, s.finished.get(), s.broken.get()), name))
    }

    /// What the driver has to do for a pipeline whose programs are new to it, in milliseconds of a thread: by how long their code is. (From 1,500 of
    /// the engine's on a Ryzen 7800X3D, 12-23. What counts is how they compare.)
    pub(crate) fn work(&self, of: &Pipeline) -> u32 {
        let each = [(of.compute, Stage::Compute, 15), (of.mesh, Stage::Mesh, 11), (of.vertex, Stage::Vertex, 2), (of.pixel, Stage::Pixel, 8)];
        let long = |hash: Option<u64>, stage| hash.and_then(|h| self.shared.pack.find(h, stage)).map_or(0, |p| p.code.len());
        (each.into_iter().map(|(hash, stage, ms)| long(hash, stage) * ms).sum::<usize>() / 1024) as u32
    }

    /// One pipeline as a run makes it, at once: from what is kept, or from what `from` has of it ([`super::trial`]).
    pub(super) fn trial(&self, of: &Pipeline, quad: bool, from: Option<&HashMap<Name, Vec<u8>>>, library: Option<&ID3D12PipelineLibrary1>) -> Result<Trial, String> {
        let s = &*self.shared;
        let recipe = s.recipe(of, quad)?.1;
        let (first, pixel) = recipe.programs.code(&s.pack)?;
        let name = recipe.name_with(&first, pixel.as_deref());
        let given = match from {
            Some(from) => from.get(&name).cloned(),
            None => s.compiled.as_ref().and_then(|kept| kept.get(name)),
        };
        let began = Instant::now();
        let state = match library {
            None => recipe.make_of(&s.device, &first, pixel.as_deref(), given.as_deref())?,
            Some(library) => {
                let called = windows::core::HSTRING::from(format!("{name:032x}"));
                // SAFETY: a description that is whole while this is asked.
                recipe.described(&first, pixel.as_deref(), None, |desc| unsafe { library.LoadPipeline(&called, desc) })?
            }
        };
        Ok(Trial { name, programs: recipe.programs.to_string(), took: began.elapsed(), given, state: Some(state) })
    }

    /// Does what a thread does next, once there is something: makes it, or finds that it cannot be made. (For pipelines without threads.)
    #[cfg(test)]
    pub(super) fn make_next(&self, fails: bool) {
        let (made, _) = self.shared.next().expect("it is not over");
        if fails {
            assert!(made.begin());
            made.finish(Err("a test wants none".into()));
        } else {
            self.shared.make_one(&made);
        }
    }

    pub(super) fn device(&self) -> &ID3D12Device2 {
        &self.shared.device
    }

    /// How much of what was to be kept could not be written.
    /// Every pipeline somebody may want was looked for ([`Self::missing`]): what is kept besides goes from the disk at the end.
    pub(super) fn only_these(&self) {
        /// Bytes that are worth it.
        const WORTH: u64 = 64 << 20;
        if let Some(compiled) = &self.shared.compiled {
            compiled.only_asked(WORTH);
        }
    }

    pub(crate) fn not_kept(&self) -> u64 {
        self.shared.compiled.as_ref().map_or(0, Compiled::not_written)
    }

    /// A draw is about to use the state of `made`: true if there is one, and then it stays for [`STAYS`] turns. If not, [`Self::get`] asks for it.
    pub(crate) fn want(&self, made: &Made) -> bool {
        made.want(self.shared.turn.load(Ordering::Relaxed))
    }

    pub(super) fn shortage(&self) -> String {
        let s = lock(&self.shortage);
        format!("{} MiB of memory free, {} at the least, short {} times", memory_free() >> 20, s.least.unwrap_or(0) >> 20, s.times)
    }

    /// How many states may stay in this turn, `count` being there.
    fn stay_now(&self, count: usize, free: u64, all_stay: bool) -> usize {
        let mut s = lock(&self.shortage);
        if s.look(free) && s.times <= 20 {
            tracing::info!("PC renderer: memory gets short, {} MiB are free", free >> 20);
        }
        drop(s);
        if !all_stay && count > KEPT.min(self.most) && (1..ROOMY / 2).contains(&free) { KEPT.min(self.most) } else { self.most }
    }

    /// A turn is over (a second or so). When there are too many states, those nobody wanted for longest are taken away; and those taken away
    /// earlier are given back to the driver as soon as `through` says that the card is through with all lists begun before a time.
    ///
    /// # Safety
    /// Whoever wanted a state ([`Self::want`]) has it in a list, or is through with it, [`STAYS`] turns later.
    pub(crate) unsafe fn turn(&self, through: &dyn Fn(Instant) -> bool) -> u32 {
        // SAFETY: the caller's.
        unsafe { self.turn_with(through, memory_free(), all_stay_short()) }
    }

    /// [`Self::turn`] with so much memory free. `all_stay`: no state goes for that.
    ///
    /// # Safety
    /// As for [`Self::turn`].
    unsafe fn turn_with(&self, through: &dyn Fn(Instant) -> bool, free_now: u64, all_stay: bool) -> u32 {
        /// So many at a time: this goes on beside the game.
        const AT_A_TIME: usize = 256;
        let s = &*self.shared;
        let now = s.turn.fetch_add(1, Ordering::SeqCst) + 1;
        let free: Vec<_> = {
            let mut going = lock(&s.going);
            let count = going.iter().take_while(|(when, _)| through(*when)).count();
            going.drain(..count).collect()
        };
        drop(free);
        let count = lock(&s.there).len();
        let most = self.stay_now(count, free_now, all_stay);
        // (Only while memory is short: with enough of it the limit is for all of them, as ever.)
        let compute_stays = self.compute_stays && !all_stay && (1..ROOMY / 2).contains(&free_now);
        let count = if compute_stays { lock(&s.there).iter().filter(|m| !m.is_compute()).count() } else { count };
        if count <= most || now <= STAYS {
            return now;
        }
        // (Some more than need be, or every new one would bring the next look at all of them.)
        let over = (count - most + most / 16).min(AT_A_TIME);
        let until = now - STAYS;
        let mut there = std::mem::take(&mut *lock(&s.there));
        let mut idle: Vec<(u32, usize)> = there
            .iter()
            .enumerate()
            .map(|(i, m)| (m.last.load(Ordering::Relaxed), i))
            .filter(|&(last, i)| last <= until && !(self.keep_graphics && !there[i].is_compute()) && !(compute_stays && there[i].is_compute()))
            .collect();
        idle.sort_unstable();
        let (mut went, states): (Vec<usize>, Vec<_>) = idle.iter().take(over).filter_map(|&(_, i)| Some((i, there[i].take(until)?))).unzip();
        went.sort_unstable();
        went.iter().rev().for_each(|&i| drop(there.swap_remove(i)));
        lock(&s.there).append(&mut there);
        if !states.is_empty() {
            s.gone.fetch_add(states.len() as u64, Ordering::AcqRel);
            lock(&s.going).push_back((Instant::now(), states));
        }
        now
    }

    /// Whether this one's depth bias is the list's: others that differ in that alone are kept under the same name.
    pub(super) fn listed(&self, of: &Pipeline) -> bool {
        self.shared.listed(of)
    }

    /// The names of the pipelines draws wanted since a turn, the latest first.
    pub(crate) fn wanted_since(&self, turn: u32) -> Vec<Name> {
        let mut of: Vec<(u32, Name)> = lock(&self.shared.there).iter().map(|m| (m.last.load(Ordering::Relaxed), m.said)).filter(|(last, _)| *last >= turn.max(1)).collect();
        of.sort_by_key(|(last, _)| std::cmp::Reverse(*last));
        of.into_iter().map(|(_, name)| name).collect()
    }

    /// Whether the driver made a pipeline to keep, and did not only take back what was kept.
    pub(super) fn has_new(&self) -> bool {
        self.shared.compiled.as_ref().is_some_and(|compiled| compiled.new_ones() > 0)
    }

    /// What is kept on disk, in words.
    pub(crate) fn kept(&self) -> String {
        self.shared.compiled.as_ref().map_or("nothing is kept on disk".into(), Compiled::line)
    }
}

impl Drop for Pipelines {
    /// What is being made is waited for, what is not begun is given up.
    fn drop(&mut self) {
        let left: Vec<Arc<Made>> = {
            let mut q = lock(&self.shared.queues);
            q.over = true;
            let Queues { now, soon, ahead, .. } = &mut *q;
            now.drain(..).chain(soon.drain(..)).chain(ahead.drain(..)).collect()
        };
        self.shared.work.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        {
            let mut q = lock(&self.shared.queues);
            while q.helpers > 0 {
                q = self.shared.work.wait(q).unwrap_or_else(PoisonError::into_inner);
            }
        }
        for made in left {
            if made.begin() {
                made.finish(Err("given up: the renderer ends".to_owned()));
            }
        }
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        let state = (*self.state.get_mut()).map_addr(|a| a & !TAKING);
        if !state.is_null() {
            // SAFETY: a box of [`Self::finish`]'s that nobody took.
            drop(unsafe { Box::from_raw(state) });
        }
    }
}

impl Shared {
    fn listed(&self, of: &Pipeline) -> bool {
        self.list_bias && of.graphics.as_ref().is_some_and(|g| list_bias::of(g).is_some())
    }

    fn get(&self, of: &Pipeline, quad: bool, urgency: u8) -> Arc<Made> {
        let made = self.known(of, quad);
        self.ask(&made, urgency);
        made
    }

    fn known(&self, of: &Pipeline, quad: bool) -> Arc<Made> {
        let quad = quad && of.compute.is_none_or(|h| self.pack.raw(h).is_some());
        let key = key_of(of, quad, self.listed(of));
        let known = lock(&self.all).get(&key).cloned();
        known.unwrap_or_else(|| {
            let name = compiled::name(NAMELESS, &key);
            let fresh = Arc::new(self.describe(of, quad, name).unwrap_or_else(|why| Made::refused(why, name)));
            // (Outside the lock, so two threads may have made the same one: the first in stays.)
            lock(&self.all).entry(key).or_insert(fresh).clone()
        })
    }

    /// Whether nobody had asked for it.
    fn ask(&self, made: &Arc<Made>, urgency: u8) -> bool {
        let Some(before) = made.ask(urgency, self.turn.load(Ordering::Relaxed)) else { return false };
        if before < urgency {
            if before == NOT_ASKED {
                self.asked.fetch_add(1, Ordering::AcqRel);
                if made.failed().is_some() {
                    self.failed.fetch_add(1, Ordering::AcqRel);
                }
            }
            if made.failed().is_none() {
                // One that was less urgent so far stands in another queue too: whoever comes to it second finds it begun.
                let mut q = lock(&self.queues);
                match urgency {
                    NOW => &mut q.now,
                    SOON => &mut q.soon,
                    _ => &mut q.ahead,
                }
                .push_back(made.clone());
                drop(q);
                self.work.notify_one();
            }
        }
        before == NOT_ASKED
    }

    /// Everything but the pipeline state.
    fn describe(&self, of: &Pipeline, quad: bool, name: Name) -> Result<Made, String> {
        let (plan, recipe) = self.recipe(of, quad)?;
        let mut made = Made::new(plan, Some(recipe.signature.clone()), recipe.rectangles, Some(recipe), name);
        if self.listed(of) {
            (made.listed, made.said) = (true, super::ahead::name_of(of, quad));
        }
        Ok(made)
    }

    /// What a pipeline reads, and what it is made of.
    fn recipe(&self, of: &Pipeline, quad: bool) -> Result<(Arc<Plan>, Recipe), String> {
        if let Some(why) = super::guard::leaves_out([of.compute, of.mesh, of.vertex, of.pixel].into_iter().flatten()) {
            return Err(why.into());
        }
        let programs = Programs::of(&self.pack, of, quad)?;
        let inputs = programs.first.stage == Stage::Vertex && of.graphics.as_ref().is_some_and(|g| !g.inputs.is_empty());
        let mut stages = vec![(programs.first.stage, &*programs.first.bindings)];
        match &programs.pixel {
            Pixel::None => {}
            Pixel::Of(p) => stages.push((p.stage, &p.bindings)),
            Pixel::MaskAlone => stages.push((Stage::Quad, &QUAD_MASK_BINDINGS)),
        }
        let rootsig::Signature { bytes, plan } = rootsig::build(&stages, inputs).map_err(|e| format!("{programs}: {e}"))?;
        let listed = self.listed(of);
        let name = compiled::name(compiled::name(NAMELESS, &key_of(of, quad, listed)), &bytes);
        // (The places of its samplers are part of the name: what was kept under another assignment is not read, [`sampler_places::places`].)
        let samplers: Vec<_> = stages.iter().map(|&(_, b)| &b.static_samplers[..]).collect();
        let name = compiled::name(name, &sampler_places::places(&samplers));
        let (signature, plan) = self.signature(bytes, plan)?;
        let rectangles = if of.graphics.as_ref().is_some_and(|g| g.topology == TOPOLOGY_RECTANGLES) { Rectangles::GeometryStage } else { Rectangles::No };
        let lasting = stages.iter().all(|(_, b)| sampler_places::lasting(&b.static_samplers));
        if !lasting && !self.said.swap(true, Ordering::AcqRel) {
            tracing::warn!("PC renderer: {programs}: a sampler that is not in the list; such pipelines are compiled anew in every run");
        }
        // (Told to the driver, so part of the name as well.)
        let traces = plan.stages.iter().any(|s| !s.structures.is_empty()) && micromaps::usable(&self.device);
        let name = if traces { compiled::name(name, b"micromaps") } else { name };
        Ok((plan, Recipe { signature, programs, rectangles, graphics: of.graphics.as_ref().map(|g| self.state_of(g, quad, listed)), listed, name, lasting, traces }))
    }

    /// The one object of a root signature, and of a plan over it.
    fn signature(&self, bytes: Vec<u8>, plan: Plan) -> Result<(ID3D12RootSignature, Arc<Plan>), String> {
        let mut all = lock(&self.signatures);
        if !all.contains_key(&bytes) {
            // SAFETY: a root signature D3D12 wrote itself.
            let made = unsafe { self.device.CreateRootSignature(0, &bytes) }.map_err(|e| format!("the card refuses a root signature: {e}"))?;
            all.insert(bytes.clone(), (made, Vec::new()));
        }
        let (signature, plans) = all.get_mut(&bytes).expect("put in above");
        let plan = plans.iter().find(|p| ***p == plan).cloned().unwrap_or_else(|| {
            plans.push(Arc::new(plan));
            plans[plans.len() - 1].clone()
        });
        Ok((signature.clone(), plan))
    }

    /// The engine's state as the card takes it. `listed`: without the depth bias.
    fn state_of(&self, g: &Graphics, quad: bool, listed: bool) -> Graphics {
        let mut targets = g.targets;
        for f in &mut targets.RTFormats {
            *f = self.formats.target(*f);
        }
        Graphics {
            blend: blend(&g.blend, &g.targets),
            sample_mask: if quad { u32::MAX } else { g.sample_mask },
            rasterizer: if listed { list_bias::without(g.rasterizer) } else { g.rasterizer },
            inputs: g.inputs.iter().map(|i| Input { format: plain(i.format), ..i.clone() }).collect(),
            topology: if matches!(g.topology, TOPOLOGY_RECTANGLES | TOPOLOGY_QUADS) { D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE.0 } else { g.topology },
            targets,
            depth_format: plain(g.depth_format),
            ..g.clone()
        }
    }

    /// A thread's work, until it is over.
    fn make_all(self: &Arc<Self>) {
        let mut behind = None;
        while let Some((made, urgency)) = self.next() {
            let ahead = urgency == AHEAD;
            if behind != Some(ahead) {
                behind = Some(ahead);
                // The game's own threads go before work nobody waits for. What a frame stands still for goes before them.
                // SAFETY: this thread's own priority.
                let _ = unsafe { SetThreadPriority(GetCurrentThread(), if ahead { THREAD_PRIORITY_BELOW_NORMAL } else { THREAD_PRIORITY_ABOVE_NORMAL }) };
            }
            if urgency == NOW {
                self.calls_another();
            }
            self.make_one(&made);
            if urgency != NOW {
                lock(&self.queues).at_ahead -= 1;
                // (Whoever left the next one to others because too many were at it.)
                self.work.notify_one();
            }
        }
    }

    /// The first of what draws want, else the first of what they may want soon, else of what is made ahead, and how urgent it is. Waits for one; none
    /// when it is over.
    fn next(&self) -> Option<(Arc<Made>, u8)> {
        let mut q = lock(&self.queues);
        loop {
            if q.over {
                return None;
            }
            if let Some(made) = q.now.pop_front() {
                return Some((made, NOW));
            }
            if q.at_ahead < self.most_ahead {
                let soon = q.soon.pop_front().map(|made| (made, SOON));
                if let Some(found) = soon.or_else(|| q.ahead.pop_front().map(|made| (made, AHEAD))) {
                    q.at_ahead += 1;
                    return Some(found);
                }
            }
            q = self.work.wait(q).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Whoever took what a draw waits for, and leaves more of that behind while the picture stands still, calls another thread to help. That one does the
    /// same, so there are soon as many as there may be: [`Pipelines::helped`] says how many, and what the PC has free when the first one comes. (The
    /// compiler holds much for each, and only after a while: all that come at once would find room.)
    fn calls_another(self: &Arc<Self>) {
        let most = self.helpers.get().copied().unwrap_or(0);
        if most == 0 {
            return;
        }
        {
            let mut q = lock(&self.queues);
            if q.over || !q.picture.stands(frames::so_far(), Instant::now()) || q.now.is_empty() || q.helpers >= most {
                return;
            }
            let Some(memory) = Memory::now() else { return };
            if q.helpers == 0 {
                q.room = memory.hands();
            }
            if q.helpers >= q.room || memory.hands() == 0 {
                self.no_room.fetch_add(1, Ordering::AcqRel);
                self.free_then.store(memory.free >> 20, Ordering::Release);
                return;
            }
            q.helpers += 1;
            q.most_helpers = q.most_helpers.max(q.helpers);
        }
        let shared = self.clone();
        if let Err(why) = std::thread::Builder::new().name("pipelines, a helper".into()).spawn(move || shared.help()) {
            tracing::warn!("PC renderer: a thread that helps with pipelines: {why}");
            self.goes(lock(&self.queues));
        }
    }

    /// A helper's work: what draws wait for, as long as the picture stands still and there is memory for it.
    fn help(self: &Arc<Self>) {
        loop {
            let made = {
                let mut q = lock(&self.queues);
                let goes_on = !q.over && q.picture.stands(frames::so_far(), Instant::now()) && Memory::now().is_some_and(|memory| memory.hands() > 0);
                let Some(made) = goes_on.then(|| q.now.pop_front()).flatten() else { return self.goes(q) };
                made
            };
            self.calls_another();
            if self.make_one(&made) {
                self.helped.fetch_add(1, Ordering::AcqRel);
            }
        }
    }

    /// A helper goes. (The last one is waited for in the end.)
    fn goes(&self, mut q: MutexGuard<'_, Queues>) {
        q.helpers -= 1;
        drop(q);
        self.work.notify_all();
    }

    /// False: somebody else began with it before, or there is nothing to make.
    fn make_one(&self, made: &Arc<Made>) -> bool {
        let now = made.asked.load(Ordering::Acquire) == NOW;
        let Some(recipe) = made.recipe.as_ref().filter(|_| made.begin()) else { return false };
        let (began, at_work) = (Instant::now(), AtWork::now());
        // (A panic, whatever it were, must not leave a draw waiting for ever.)
        let make = || recipe.make(&self.device, &self.pack, self.compiled.as_ref(), self.broken.get());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(make)).unwrap_or_else(|_| Err("its making panicked".to_owned().into()));
        let micros = began.elapsed().as_micros() as u64;
        if now && began.elapsed() >= LONG && self.long.fetch_add(1, Ordering::AcqRel) < TOLD {
            let from = match &result {
                Ok((_, Some(_))) => "from disk",
                Ok(_) => "compiled",
                Err(_) => "refused",
            };
            tracing::info!("PC renderer: {}: a draw waited {:.0} ms for it ({from}); its thread was at work for {:.0} % of that", recipe.programs, micros as f64 / 1000.0, at_work.share());
        }
        // Only what a draw waited for: many threads at the driver at once are slower for other reasons.
        let work = if now && let Ok((_, Some(name))) = &result {
            Some((*name, worked(micros, at_work.share())))
        } else {
            None
        };
        let result = result.map(|(state, from_disk)| {
            if from_disk.is_some() {
                self.from_disk.fetch_add(1, Ordering::AcqRel);
                self.from_disk_micros.fetch_add(micros, Ordering::AcqRel);
            }
            state
        });
        self.micros.fetch_add(micros, Ordering::AcqRel);
        self.longest_micros.fetch_max(micros, Ordering::AcqRel);
        let there = result.is_ok();
        if there { &self.made } else { &self.failed }.fetch_add(1, Ordering::AcqRel);
        if let Err(Refusal { why, memory: true, .. }) = &result
            && made.later(self.turn.load(Ordering::Relaxed))
        {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!("PC renderer: {why}; there is too little memory for a pipeline, and such are tried again some seconds later (said once)"));
            return true;
        }
        // (Listed before `finish` wakes waiters, so `turn` and `wanted_since` already see it; `take` ignores a null state meanwhile.)
        if there {
            lock(&self.there).push(made.clone());
        }
        made.finish(result.map_err(|refusal| refusal.why));
        // (Behind the draw's back: this may write a file.)
        if let Some((name, work)) = work {
            super::finished::loaded(name, work);
        }
        true
    }
}

fn worked(micros: u64, share: f64) -> Duration {
    Duration::from_micros(((micros as f64) * (share.clamp(0.0, 100.0) / 100.0)).round() as u64)
}

/// How much of a time a thread has been running, by the processor's own count.
struct AtWork {
    thread: u64,
    clock: u64,
}

impl AtWork {
    fn now() -> AtWork {
        let mut thread = 0;
        // SAFETY: this thread's own count, and a counter every x64 processor has.
        unsafe {
            QueryThreadCycleTime(GetCurrentThread().0, &mut thread);
            AtWork { thread, clock: std::arch::x86_64::_rdtsc() }
        }
    }

    /// Of a hundred.
    fn share(&self) -> f64 {
        let now = AtWork::now();
        100.0 * now.thread.wrapping_sub(self.thread) as f64 / now.clock.wrapping_sub(self.clock).max(1) as f64
    }
}

/// `LARP_PC_RENDER_FINISH=0`: what was compiled from nothing counts as finished, as it did until 2026-12-27.
fn in_two() -> bool {
    static IS: LazyLock<bool> = LazyLock::new(|| std::env::var("LARP_PC_RENDER_FINISH").map_or(true, |v| v.trim() != "0"));
    *IS
}

/// What has to be done of a pipeline before a draw can have it in no time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Missing {
    Nothing,
    /// The first half is kept ([`Compiled`]), the other is not there for this program ([`Finished`]).
    Rest,
    Whole,
    /// The driver's compiler crashes on it ([`Broken`]): nobody makes it.
    Never,
}

/// A pipeline made for [`super::trial`]: how long that took, and what the driver was given for it, if anything.
pub(super) struct Trial {
    pub name: Name,
    pub programs: String,
    pub took: Duration,
    pub given: Option<Vec<u8>>,
    pub state: Option<ID3D12PipelineState>,
}

/// What the driver has to keep of a pipeline, as it is now.
pub(super) fn blob(state: &ID3D12PipelineState) -> Option<Vec<u8>> {
    // SAFETY: a plain question; the bytes are copied while the blob lives.
    unsafe {
        let blob = state.GetCachedBlob().ok()?;
        Some(std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()).to_vec())
    }
}

/// One program of a pipeline.
struct Shader {
    stage: Stage,
    hash: u64,
    code: Code,
    bindings: Arc<Bindings>,
}

enum Pixel {
    None,
    Of(Shader),
    /// [`QUAD_MASK_SHADER`].
    MaskAlone,
}

struct Programs {
    first: Shader,
    pixel: Pixel,
}

/// By name, for a message.
impl std::fmt::Display for Programs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {:016x}", super::pack::name(self.first.stage), self.first.hash)?;
        match &self.pixel {
            Pixel::None => Ok(()),
            Pixel::Of(p) => write!(f, " with {} {:016x}", super::pack::name(p.stage), p.hash),
            Pixel::MaskAlone => f.write_str(" with the quad mask alone"),
        }
    }
}

impl Programs {
    fn of(pack: &Pack, p: &Pipeline, quad: bool) -> Result<Self, String> {
        let (stage, hash) = match (p.compute, p.mesh, p.vertex) {
            (Some(h), None, None) if p.pixel.is_none() => (Stage::Compute, h),
            (None, Some(h), None) if p.graphics.is_some() => (Stage::Mesh, h),
            (None, None, Some(h)) if p.graphics.is_some() => (Stage::Vertex, h),
            _ => return Err("a description that is neither a compute program nor one first program with its graphics state".to_owned()),
        };
        // (A compute program has no pixels to leave out: there it is the raw version that is asked for.)
        let raw = quad && stage == Stage::Compute;
        let shader = |stage, hash| pack.program(hash, stage).map(|p| Shader { stage, hash, code: p.code, bindings: p.bindings });
        let pixel = match p.pixel {
            Some(h) => Pixel::Of(shader(if quad { Stage::Quad } else { Stage::Pixel }, h)?),
            None if quad && !raw => Pixel::MaskAlone,
            None => Pixel::None,
        };
        let mut first = shader(stage, hash)?;
        if raw {
            first.code = pack.raw(hash).ok_or("a compute program without a raw version")?;
        }
        Ok(Self { first, pixel })
    }

    /// The code of the first program and of the pixel program, in forms that fit each other: with their 16-bit values packed if the card then holds
    /// more groups of the mesh program at a time ([`meshtrim`]).
    fn code(&self, pack: &Pack) -> Result<(Code, Option<Taken>), String> {
        let (first, pixel) = self.unpacked(pack)?;
        let packed = || {
            let (Pixel::Of(of), Some(Taken::Of(pixel))) = (&self.pixel, &pixel) else { return None };
            if self.first.stage != Stage::Mesh || !meshtrim::packs(&first, pixel) {
                return None;
            }
            let (mesh, taken) = (pack.packed(self.first.hash, Stage::Mesh)?, pack.packed(of.hash, of.stage)?);
            let fits = values::misfit(&values::handed_on(&mesh).ok()?, &values::taken(&taken).ok()?, true).is_none();
            (fits && meshtrim::room(&mesh, &taken) > meshtrim::room(&first, pixel)).then_some((mesh, Some(Taken::Of(taken))))
        };
        Ok(packed().unwrap_or((first, pixel)))
    }

    /// The code of the first program and of the pixel program, in the forms that fit each other. An error says what does not.
    fn unpacked(&self, pack: &Pack) -> Result<(Code, Option<Taken>), String> {
        let first = &self.first;
        let mesh = first.stage == Stage::Mesh;
        let pixel = match &self.pixel {
            Pixel::None => return Ok((first.code.clone(), None)),
            Pixel::Of(p) => Taken::Of(p.code.clone()),
            Pixel::MaskAlone => Taken::MaskAlone,
        };
        let Some(why) = values::misfit(&values::handed_on(&first.code)?, &values::taken(&pixel)?, mesh) else {
            return Ok((first.code.clone(), Some(pixel)));
        };
        // A mesh program that hands on too much for its usual form: the one joined with this pixel program.
        let mut forms = joined::forms(first.hash).filter(|_| mesh).peekable();
        if forms.peek().is_none() {
            return Err(why);
        }
        let Pixel::Of(p) = &self.pixel else { return Err(why) };
        let pixel = pack.joined(p.hash, p.stage).unwrap_or_else(|| p.code.clone());
        let taken = values::taken(&pixel)?;
        // (One joined with another may fit it too, and hands on values nobody takes: its own has the fewest.)
        let mut own: Option<(usize, Code)> = None;
        for form in forms {
            let Some(code) = pack.joined(form, Stage::Mesh) else { continue };
            let handed = values::handed_on(&code)?;
            if values::misfit(&handed, &taken, true).is_none() && own.as_ref().is_none_or(|o| handed.len() < o.0) {
                own = Some((handed.len(), code));
            }
        }
        own.map(|(_, code)| (code, Some(Taken::Of(pixel)))).ok_or_else(|| format!("no joined form of the mesh program fits; its usual form: {why}"))
    }
}

/// The pixel program's code.
enum Taken {
    Of(Code),
    MaskAlone,
}

impl std::ops::Deref for Taken {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Of(code) => code,
            Self::MaskAlone => QUAD_MASK_SHADER,
        }
    }
}

/// Why the card did not make a pipeline's state.
#[derive(Debug)]
struct Refusal {
    why: String,
    /// There was no memory for it. Everything else will be the same whenever it is tried.
    memory: bool,
    /// The card is gone (`DXGI_ERROR_DEVICE_REMOVED` or `DXGI_ERROR_DEVICE_RESET`): compiling anew will not help.
    device_lost: bool,
}

impl Refusal {
    /// Whether the failure is not the cached blob's fault, so compiling from scratch would not help.
    fn not_blob(&self) -> bool {
        self.memory || self.device_lost
    }
}

impl From<windows::core::Error> for Refusal {
    fn from(e: windows::core::Error) -> Refusal {
        let code = e.code();
        Refusal {
            why: format!("the card refuses it: {e}"),
            memory: code == E_OUTOFMEMORY,
            device_lost: matches!(code, DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET),
        }
    }
}

impl From<String> for Refusal {
    fn from(why: String) -> Refusal {
        Refusal { why, memory: false, device_lost: false }
    }
}

impl From<Refusal> for String {
    fn from(refusal: Refusal) -> String {
        refusal.why
    }
}

/// What a pipeline state is made of.
struct Recipe {
    signature: ID3D12RootSignature,
    programs: Programs,
    rectangles: Rectangles,
    /// As the card takes it ([`Shared::state_of`]). None for a compute program.
    graphics: Option<Graphics>,
    /// The list sets its depth bias.
    listed: bool,
    /// A name for the description and the root signature; with those of the codes it is what the pipeline is kept under.
    name: Name,
    /// What is compiled in one run is of use in the next ([`sampler_places`]).
    lasting: bool,
    /// It traces rays, and may meet micromaps ([`micromaps::TRACES_THEM`]).
    traces: bool,
}

impl Recipe {
    /// The pipeline, and whether the driver had made it before and only had to be given that back.
    fn make(&self, device: &ID3D12Device2, pack: &Pack, compiled: Option<&Compiled>, broken: Option<&Broken>) -> Result<(ID3D12PipelineState, Option<Name>), Refusal> {
        let make = || {
            let (first, pixel) = self.programs.code(pack)?;
            let name = self.name_with(&first, pixel.as_deref());
            if broken.is_some_and(|broken| broken.has(name)) {
                return Err(format!("this driver's compiler crashes on it, so it is left out ({name:032x})").into());
            }
            let Some(compiled) = compiled.filter(|_| self.lasting) else { return Ok((self.make_of(device, &first, pixel.as_deref(), None)?, None)) };
            if let Some(blob) = compiled.get(name) {
                match self.make_of(device, &first, pixel.as_deref(), Some(&blob)) {
                    Ok(state) => return Ok((state, Some(name))),
                    Err(r) if r.not_blob() => return Err(r),
                    Err(_) => compiled.refused(),
                }
            }
            self.compile(device, &first, pixel.as_deref(), compiled, name).map(|state| (state, None))
        };
        make().map_err(|r| Refusal { why: format!("{}: {}", self.programs, r.why), ..r })
    }

    /// `finished`: none where nobody knows what Windows has; then what is kept is all there is.
    fn missing(&self, name: Name, compiled: &Compiled, finished: Option<&Finished>, broken: Option<&Broken>) -> Missing {
        compiled.ask(name);
        match (compiled.has(name), finished.is_none_or(|f| f.has(name))) {
            _ if !self.lasting => Missing::Nothing,
            _ if broken.is_some_and(|broken| broken.has(name)) => Missing::Never,
            (true, true) => Missing::Nothing,
            (true, false) => Missing::Rest,
            (false, _) => Missing::Whole,
        }
    }

    /// Has the driver do what is missing. `Ok(false)`: nothing was, or it never will be made.
    ///
    /// It is finished only when it was made of the half we keep. The driver gives Windows the card's code of those compiled from nothing, too, but for some
    /// not under the name it looks under when it gets that half: a game that drew with one of these had the same code compiled once more.
    fn keep(&self, s: &Shared, compiled: &Compiled, begins: &mut dyn FnMut(Name, &dyn std::fmt::Display)) -> Result<bool, String> {
        let (device, finished) = (&s.device, s.finished.get());
        let mut keep = || {
            let (first, pixel) = self.programs.code(&s.pack)?;
            let name = self.name_with(&first, pixel.as_deref());
            let missing = self.missing(name, compiled, finished, s.broken.get());
            if matches!(missing, Missing::Nothing | Missing::Never) {
                return Ok(false);
            }
            begins(name, &self.programs);
            // (One that waits to be written cannot be read yet: it has only just been compiled.)
            let half = if missing == Missing::Rest { compiled.get(name) } else { None };
            let anew = match half {
                Some(half) => match self.make_of(device, &first, pixel.as_deref(), Some(&half)) {
                    Ok(_) => false,
                    Err(r) if r.not_blob() => return Err(r.why),
                    Err(_) => {
                        compiled.refused();
                        true
                    }
                },
                None => true,
            };
            if anew {
                self.compile(device, &first, pixel.as_deref(), compiled, name)?;
            }
            if !(anew && in_two()) {
                finished.inspect(|f| f.add(name));
            } else if missing == Missing::Rest {
                s.recompiled_rest.fetch_add(1, Ordering::Relaxed);
            }
            Ok(true)
        };
        keep().map_err(|why: String| format!("{}: {why}", self.programs))
    }

    fn compile(&self, device: &ID3D12Device2, first: &[u8], pixel: Option<&[u8]>, compiled: &Compiled, name: Name) -> Result<ID3D12PipelineState, Refusal> {
        let state = self.make_of(device, first, pixel, None)?;
        if let Some(blob) = blob(&state) {
            compiled.put(name, blob);
        }
        Ok(state)
    }

    fn name_with(&self, first: &[u8], pixel: Option<&[u8]>) -> Name {
        let name = compiled::name(self.name, mark(first));
        let name = pixel.map_or(name, |p| compiled::name(name, mark(p)));
        // (What is left out of the two follows from them, and need not be worked out to know the name.)
        let name = if self.trims(first, pixel) { compiled::name(name, meshtrim::version()) } else { name };
        // (The stage between them is ours, and may change from one version of this program to the next.)
        let between = if self.rectangles == Rectangles::GeometryStage { rectangles::stage(first).ok() } else { None };
        between.map_or(name, |stage| compiled::name(name, mark(stage)))
    }

    /// Whether the mesh program hands on so much that is not read that the card would hold more of its groups without ([`meshtrim`]).
    fn trims(&self, first: &[u8], pixel: Option<&[u8]>) -> bool {
        self.programs.first.stage == Stage::Mesh && pixel.is_some_and(|pixel| meshtrim::may(first, pixel))
    }

    /// The pipeline state with these two codes for the programs, and what the driver made of it before, if that is known.
    fn make_of(&self, device: &ID3D12Device2, first: &[u8], pixel: Option<&[u8]>, before: Option<&[u8]>) -> Result<ID3D12PipelineState, Refusal> {
        #[cfg(test)]
        super::broken::tests::crash_on_purpose(&self.programs);
        // SAFETY: a description that is whole while this is asked.
        self.described(first, pixel, before, |desc| unsafe { device.CreatePipelineState(desc) })
    }

    /// Has `make` make it by its description.
    fn described<F>(&self, first: &[u8], pixel: Option<&[u8]>, before: Option<&[u8]>, make: F) -> Result<ID3D12PipelineState, Refusal>
    where
        F: FnOnce(&D3D12_PIPELINE_STATE_STREAM_DESC) -> windows::core::Result<ID3D12PipelineState>,
    {
        let trimmed = pixel.filter(|_| self.trims(first, pixel)).and_then(|pixel| meshtrim::trim(first, pixel));
        let (first, pixel) = trimmed.as_ref().map_or((first, pixel), |[first, pixel]| (first, Some(pixel)));
        let mut stream = Stream::default();
        stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, self.signature.as_raw());
        let mut flags = D3D12_PIPELINE_STATE_FLAG_NONE;
        if self.traces {
            flags |= micromaps::TRACES_THEM;
        }
        if self.listed {
            flags |= D3D12_PIPELINE_STATE_FLAG_DYNAMIC_DEPTH_BIAS;
        }
        if flags != D3D12_PIPELINE_STATE_FLAG_NONE {
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_FLAGS, flags);
        }
        if let Some(b) = before {
            let blob = D3D12_CACHED_PIPELINE_STATE { pCachedBlob: b.as_ptr().cast(), CachedBlobSizeInBytes: b.len() };
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_CACHED_PSO, blob);
        }
        let first_is = match self.programs.first.stage {
            Stage::Compute => D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_CS,
            Stage::Mesh => D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS,
            _ => D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_VS,
        };
        stream.add(first_is, bytecode(first));
        // (What the stream points at besides the codes lives until the pipeline is made.)
        let mut inputs = Vec::new();
        if let Some(g) = &self.graphics {
            if let Some(pixel) = pixel {
                stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, bytecode(pixel));
            }
            if self.rectangles == Rectangles::GeometryStage {
                stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_GS, bytecode(rectangles::stage(first)?));
            }
            if self.programs.first.stage == Stage::Vertex {
                inputs = g.inputs.iter().map(element).collect();
                stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_INPUT_LAYOUT, D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: inputs.as_ptr(), NumElements: inputs.len() as u32 });
                stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_IB_STRIP_CUT_VALUE, g.strip_cut);
            }
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, g.blend);
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, g.sample_mask);
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, g.rasterizer);
            // (The newer of the two forms: it alone has the test against depth bounds.)
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1, g.depth);
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY, D3D12_PRIMITIVE_TOPOLOGY_TYPE(g.topology));
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, g.targets);
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, g.depth_format);
            stream.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, g.samples);
        }
        let desc = D3D12_PIPELINE_STATE_STREAM_DESC { SizeInBytes: size_of_val(&stream.0[..]), pPipelineStateSubobjectStream: stream.0.as_mut_ptr().cast() };
        // (Whole parts in the layout the call asks for; what they point at, code, names, elements and the root signature, lives on until after it.)
        let made = make(&desc);
        drop(inputs);
        Ok(made?)
    }
}

/// What tells one program's code from every other: the sum a container has in it of all the rest. (One without is taken whole.)
pub(super) fn mark(code: &[u8]) -> &[u8] {
    match code.get(4..20) {
        Some(sum) if sum.iter().any(|&b| b != 0) => sum,
        _ => code,
    }
}

fn bytecode(code: &[u8]) -> D3D12_SHADER_BYTECODE {
    D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() }
}

fn element(i: &Input) -> D3D12_INPUT_ELEMENT_DESC {
    D3D12_INPUT_ELEMENT_DESC {
        SemanticName: PCSTR(i.name.as_ptr()),
        SemanticIndex: i.index,
        Format: i.format,
        InputSlot: i.slot,
        AlignedByteOffset: i.offset,
        InputSlotClass: if i.per_instance { D3D12_INPUT_CLASSIFICATION_PER_INSTANCE_DATA } else { D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA },
        InstanceDataStepRate: i.step,
    }
}

/// A pipeline state stream: one part after the other, each its type and then its value, each part at a multiple of eight bytes.
#[derive(Default)]
struct Stream(Vec<u64>);

impl Stream {
    fn add<T: Copy>(&mut self, kind: D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, value: T) {
        #[repr(C, align(8))]
        struct Part<T>(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, T);
        const { assert!(align_of::<Part<T>>() == 8) }
        let at = self.0.len();
        self.0.resize(at + size_of::<Part<T>>() / 8, 0);
        // SAFETY: the room just made, of the part's size (a multiple of its alignment) and aligned as it is. (Each on its own: what lies
        // between the two stays nought.)
        unsafe {
            let part = self.0.as_mut_ptr().add(at).cast::<Part<T>>();
            (&raw mut (*part).0).write(kind);
            (&raw mut (*part).1).write(value);
        }
    }
}

fn whole_numbers(f: DXGI_FORMAT) -> bool {
    matches!(
        f,
        DXGI_FORMAT_R32G32B32A32_UINT
            | DXGI_FORMAT_R32G32B32A32_SINT
            | DXGI_FORMAT_R32G32B32_UINT
            | DXGI_FORMAT_R32G32B32_SINT
            | DXGI_FORMAT_R16G16B16A16_UINT
            | DXGI_FORMAT_R16G16B16A16_SINT
            | DXGI_FORMAT_R32G32_UINT
            | DXGI_FORMAT_R32G32_SINT
            | DXGI_FORMAT_R10G10B10A2_UINT
            | DXGI_FORMAT_R8G8B8A8_UINT
            | DXGI_FORMAT_R8G8B8A8_SINT
            | DXGI_FORMAT_R16G16_UINT
            | DXGI_FORMAT_R16G16_SINT
            | DXGI_FORMAT_R32_UINT
            | DXGI_FORMAT_R32_SINT
            | DXGI_FORMAT_R8G8_UINT
            | DXGI_FORMAT_R8G8_SINT
            | DXGI_FORMAT_R16_UINT
            | DXGI_FORMAT_R16_SINT
            | DXGI_FORMAT_R8_UINT
            | DXGI_FORMAT_R8_SINT
    )
}

/// The engine's blend state as D3D12 takes it. It refuses two things the console passes over:
///
/// * blending enabled for a target of whole numbers. The console writes such a target as it is; so do we, and the others keep their state;
/// * the pixel program's second output as a blend factor (`SRC1`) while a target behind the only one has blending enabled.
fn blend(engine: &D3D12_BLEND_DESC, targets: &D3D12_RT_FORMAT_ARRAY) -> D3D12_BLEND_DESC {
    let mut out = *engine;
    if !out.IndependentBlendEnable.as_bool() {
        out.RenderTarget = [engine.RenderTarget[0]; 8];
    }
    let used = targets.NumRenderTargets.min(8) as usize;
    let whole = |i: &usize| whole_numbers(targets.RTFormats[*i]) && out.RenderTarget[*i].BlendEnable.as_bool();
    let unblended: Vec<usize> = (0..used).filter(whole).collect();
    let first = &out.RenderTarget[0];
    let second_output = |f| matches!(f, D3D12_BLEND_SRC1_COLOR | D3D12_BLEND_INV_SRC1_COLOR | D3D12_BLEND_SRC1_ALPHA | D3D12_BLEND_INV_SRC1_ALPHA);
    let two_outputs = first.BlendEnable.as_bool() && [first.SrcBlend, first.DestBlend, first.SrcBlendAlpha, first.DestBlendAlpha].into_iter().any(second_output);
    if !unblended.is_empty() {
        out.IndependentBlendEnable = true.into();
        for i in unblended {
            out.RenderTarget[i].BlendEnable = false.into();
        }
    } else if !engine.IndependentBlendEnable.as_bool() {
        return *engine;
    } else if used == 1 && two_outputs {
        for t in &mut out.RenderTarget[1..] {
            t.BlendEnable = false.into();
        }
    }
    out
}

/// Everything a pipeline is made of, in bytes: the same bytes are the same pipeline. The structures are taken apart without a rest, so
/// that a field added to one of them is missed here by the compiler and not by the game.
pub(super) fn key(p: &Pipeline, quad: bool) -> Vec<u8> {
    key_of(p, quad, false)
}

/// `listed`: the key of all that differ in their depth bias alone, which is no other pipeline's.
fn key_of(p: &Pipeline, quad: bool, listed: bool) -> Vec<u8> {
    /// Beside the number of forced samples, which is 16 at the most.
    const LISTED: u32 = 1 << 31;
    let mut out = Vec::with_capacity(1024);
    let Pipeline { compute, mesh, vertex, pixel, graphics } = p;
    out.push(u8::from(quad));
    for program in [compute, mesh, vertex, pixel] {
        out.push(u8::from(program.is_some()));
        out.extend(program.unwrap_or(0).to_le_bytes());
    }
    let Some(g) = graphics else { return out };
    let Graphics { blend, sample_mask, rasterizer, depth, inputs, strip_cut, topology, targets, depth_format, samples } = g;
    let mut w = |words: &[u32]| words.iter().for_each(|w| out.extend(w.to_le_bytes()));

    let D3D12_BLEND_DESC { AlphaToCoverageEnable, IndependentBlendEnable, RenderTarget } = blend;
    w(&[AlphaToCoverageEnable.0 as u32, IndependentBlendEnable.0 as u32]);
    for t in RenderTarget {
        let D3D12_RENDER_TARGET_BLEND_DESC { BlendEnable, LogicOpEnable, SrcBlend, DestBlend, BlendOp, SrcBlendAlpha, DestBlendAlpha, BlendOpAlpha, LogicOp, RenderTargetWriteMask } = *t;
        w(&[BlendEnable.0, LogicOpEnable.0, SrcBlend.0, DestBlend.0, BlendOp.0, SrcBlendAlpha.0, DestBlendAlpha.0, BlendOpAlpha.0, LogicOp.0, i32::from(RenderTargetWriteMask)].map(|v| v as u32));
    }
    // (All ones for a quad pipeline, whatever the engine's says: see the module's notes.)
    w(&[if quad { u32::MAX } else { *sample_mask }]);
    let D3D12_RASTERIZER_DESC {
        FillMode,
        CullMode,
        FrontCounterClockwise,
        DepthBias,
        DepthBiasClamp,
        SlopeScaledDepthBias,
        DepthClipEnable,
        MultisampleEnable,
        AntialiasedLineEnable,
        ForcedSampleCount,
        ConservativeRaster,
    } = if listed { list_bias::without(*rasterizer) } else { *rasterizer };
    w(&[FillMode.0, CullMode.0, FrontCounterClockwise.0, DepthBias, DepthClipEnable.0, MultisampleEnable.0, AntialiasedLineEnable.0, ConservativeRaster.0].map(|v| v as u32));
    w(&[DepthBiasClamp.to_bits(), SlopeScaledDepthBias.to_bits(), if listed { ForcedSampleCount | LISTED } else { ForcedSampleCount }]);
    let D3D12_DEPTH_STENCIL_DESC1 { DepthEnable, DepthWriteMask, DepthFunc, StencilEnable, StencilReadMask, StencilWriteMask, FrontFace, BackFace, DepthBoundsTestEnable } = *depth;
    w(&[DepthEnable.0, DepthWriteMask.0, DepthFunc.0, StencilEnable.0, i32::from(StencilReadMask), i32::from(StencilWriteMask), DepthBoundsTestEnable.0].map(|v| v as u32));
    for face in [FrontFace, BackFace] {
        let D3D12_DEPTH_STENCILOP_DESC { StencilFailOp, StencilDepthFailOp, StencilPassOp, StencilFunc } = face;
        w(&[StencilFailOp.0, StencilDepthFailOp.0, StencilPassOp.0, StencilFunc.0].map(|v| v as u32));
    }
    let D3D12_RT_FORMAT_ARRAY { RTFormats, NumRenderTargets } = *targets;
    w(&RTFormats.map(|f| f.0 as u32));
    let DXGI_SAMPLE_DESC { Count, Quality } = *samples;
    w(&[NumRenderTargets, depth_format.0 as u32, strip_cut.0 as u32, *topology as u32, Count, Quality]);
    for i in inputs {
        let Input { name, index, format, slot, offset, per_instance, step } = i;
        w(&[name.len() as u32, *index, format.0 as u32, *slot, *offset, u32::from(*per_instance), *step]);
        name.chunks(4).for_each(|c| w(&[c.iter().fold(0, |n, &b| n << 8 | u32::from(b))]));
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::super::bindings::tests::{COMPUTE, Data, MESH, PIXEL, VERTEX};
    use super::super::created::{self, plain as state};
    use super::super::pack::tests::{pack, real};
    use super::super::plan::WordsAt;
    use super::*;
    use crate::d3d::tests::{complaints, device};
    use crate::d3d::tests::{buffer, mapped, transition};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter1, IDXGIFactory4};

    // -------------------------------------------------------------------
    // Without a card.
    // -------------------------------------------------------------------

    fn described(vertex: u64, pixel: Option<u64>, graphics: Graphics) -> Pipeline {
        Pipeline { compute: None, mesh: None, vertex: Some(vertex), pixel, graphics: Some(graphics) }
    }

    fn drawing_to(formats: &[DXGI_FORMAT]) -> D3D12_RT_FORMAT_ARRAY {
        let mut a = D3D12_RT_FORMAT_ARRAY { NumRenderTargets: formats.len() as u32, ..Default::default() };
        a.RTFormats[..formats.len()].copy_from_slice(formats);
        a
    }

    #[test]
    fn the_engines_blending_becomes_what_the_card_takes() {
        const COLOUR: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
        let enabled = |b: &D3D12_BLEND_DESC| b.RenderTarget.map(|t| t.BlendEnable.as_bool());
        let mut b = state().blend;
        // Nothing to change: left as it is, to the last field.
        assert_eq!(blend(&b, &drawing_to(&[COLOUR, DXGI_FORMAT_R8_UINT])), b);
        b.RenderTarget[0].BlendEnable = true.into();
        b.RenderTarget[0].DestBlend = D3D12_BLEND_INV_SRC_ALPHA;
        assert_eq!(blend(&b, &drawing_to(&[COLOUR, COLOUR])), b);
        // One state for all targets, of which the second has whole numbers: each gets its own, blended as before but for that one.
        let out = blend(&b, &drawing_to(&[COLOUR, DXGI_FORMAT_R8_UINT, COLOUR]));
        assert!(out.IndependentBlendEnable.as_bool());
        assert_eq!(enabled(&out)[..3], [true, false, true]);
        assert_eq!(out.RenderTarget[2], b.RenderTarget[0]);
        // Only the targets there are count.
        assert_eq!(blend(&b, &D3D12_RT_FORMAT_ARRAY { NumRenderTargets: 1, ..drawing_to(&[COLOUR, DXGI_FORMAT_R8_UINT]) }), b);
        // A state each: only the one blended into whole numbers changes.
        let mut each = D3D12_BLEND_DESC { IndependentBlendEnable: true.into(), RenderTarget: [b.RenderTarget[0]; 8], ..b };
        assert_eq!(enabled(&blend(&each, &drawing_to(&[DXGI_FORMAT_R32_UINT, COLOUR])))[..3], [false, true, true]);
        // A second output of the pixel program: nothing behind the only target may blend.
        assert_eq!(blend(&each, &drawing_to(&[COLOUR])), each);
        each.RenderTarget[0].DestBlendAlpha = D3D12_BLEND_INV_SRC1_ALPHA;
        assert_eq!(enabled(&blend(&each, &drawing_to(&[COLOUR]))), [true, false, false, false, false, false, false, false]);
        assert_eq!(blend(&each, &drawing_to(&[COLOUR, COLOUR])), each);
    }

    /// Whatever is changed in a description, another pipeline comes of it.
    #[test]
    fn every_part_of_a_description_counts() {
        type Change = fn(&mut Pipeline);
        fn g(p: &mut Pipeline) -> &mut Graphics {
            p.graphics.as_mut().unwrap()
        }
        let changes: &[Change] = &[
            |_| {},
            |p| p.vertex = Some(2),
            |p| (p.mesh, p.vertex) = (p.vertex, None),
            |p| (p.compute, p.vertex) = (p.vertex, None),
            |p| p.pixel = Some(3),
            |p| p.pixel = None,
            |p| p.graphics = None,
            |p| g(p).blend.AlphaToCoverageEnable = true.into(),
            |p| g(p).blend.IndependentBlendEnable = true.into(),
            |p| g(p).blend.RenderTarget[0].BlendEnable = true.into(),
            |p| g(p).blend.RenderTarget[1].BlendEnable = true.into(),
            |p| g(p).blend.RenderTarget[0].LogicOpEnable = true.into(),
            |p| g(p).blend.RenderTarget[0].SrcBlend = D3D12_BLEND_ZERO,
            |p| g(p).blend.RenderTarget[0].DestBlend = D3D12_BLEND_ONE,
            |p| g(p).blend.RenderTarget[0].BlendOp = D3D12_BLEND_OP_MAX,
            |p| g(p).blend.RenderTarget[0].SrcBlendAlpha = D3D12_BLEND_ZERO,
            |p| g(p).blend.RenderTarget[0].DestBlendAlpha = D3D12_BLEND_ONE,
            |p| g(p).blend.RenderTarget[0].BlendOpAlpha = D3D12_BLEND_OP_MAX,
            |p| g(p).blend.RenderTarget[0].LogicOp = D3D12_LOGIC_OP_AND,
            |p| g(p).blend.RenderTarget[0].RenderTargetWriteMask = 7,
            |p| g(p).blend.RenderTarget[7].RenderTargetWriteMask = 7,
            |p| g(p).sample_mask = 1,
            |p| g(p).rasterizer.FillMode = D3D12_FILL_MODE_WIREFRAME,
            |p| g(p).rasterizer.CullMode = D3D12_CULL_MODE_FRONT,
            |p| g(p).rasterizer.FrontCounterClockwise = true.into(),
            |p| g(p).rasterizer.DepthBias = 1,
            |p| g(p).rasterizer.DepthBiasClamp = 1.0,
            |p| g(p).rasterizer.SlopeScaledDepthBias = 1.0,
            |p| g(p).rasterizer.DepthClipEnable = false.into(),
            |p| g(p).rasterizer.MultisampleEnable = true.into(),
            |p| g(p).rasterizer.AntialiasedLineEnable = true.into(),
            |p| g(p).rasterizer.ForcedSampleCount = 1,
            |p| g(p).rasterizer.ConservativeRaster = D3D12_CONSERVATIVE_RASTERIZATION_MODE_ON,
            |p| g(p).depth.DepthEnable = false.into(),
            |p| g(p).depth.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO,
            |p| g(p).depth.DepthFunc = D3D12_COMPARISON_FUNC_GREATER,
            |p| g(p).depth.StencilEnable = true.into(),
            |p| g(p).depth.StencilReadMask = 1,
            |p| g(p).depth.StencilWriteMask = 1,
            |p| g(p).depth.FrontFace.StencilFailOp = D3D12_STENCIL_OP_ZERO,
            |p| g(p).depth.FrontFace.StencilDepthFailOp = D3D12_STENCIL_OP_ZERO,
            |p| g(p).depth.FrontFace.StencilPassOp = D3D12_STENCIL_OP_ZERO,
            |p| g(p).depth.FrontFace.StencilFunc = D3D12_COMPARISON_FUNC_LESS,
            |p| g(p).depth.BackFace.StencilFailOp = D3D12_STENCIL_OP_ZERO,
            |p| g(p).depth.DepthBoundsTestEnable = true.into(),
            |p| g(p).inputs.clear(),
            |p| g(p).inputs[0].name = b"COLOR\0".to_vec(),
            |p| g(p).inputs[0].index = 1,
            |p| g(p).inputs[0].format = DXGI_FORMAT_R32_FLOAT,
            |p| g(p).inputs[0].slot = 1,
            |p| g(p).inputs[0].offset = 4,
            |p| g(p).inputs[0].per_instance = true,
            |p| g(p).inputs[0].step = 1,
            |p| g(p).strip_cut = D3D12_INDEX_BUFFER_STRIP_CUT_VALUE_0xFFFF,
            |p| g(p).topology = TOPOLOGY_RECTANGLES,
            |p| g(p).targets.NumRenderTargets = 1,
            |p| g(p).targets.RTFormats[0] = DXGI_FORMAT_R8_UNORM,
            |p| g(p).depth_format = DXGI_FORMAT_D32_FLOAT,
            |p| g(p).samples.Count = 4,
            |p| g(p).samples.Quality = 1,
        ];
        let base = || {
            let input = Input { name: b"POSITION\0".to_vec(), index: 0, format: DXGI_FORMAT_R32G32_FLOAT, slot: 0, offset: 0, per_instance: false, step: 0 };
            described(1, Some(1), Graphics { inputs: vec![input], ..state() })
        };
        let mut keys: Vec<Vec<u8>> = changes.iter().map(|change| { let mut p = base(); change(&mut p); key(&p, false) }).collect();
        keys.push(key(&base(), true));
        let all = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all);
        assert_eq!(key(&base(), false), key(&base(), false));
        // With the quad mask the sample mask is not the engine's any more.
        let mut other = base();
        g(&mut other).sample_mask = 0b0110;
        assert_eq!(key(&other, true), key(&base(), true));
    }

    /// It runs as the program it stands in for: the same bindings, other code, and no pixel program.
    #[test]
    fn a_raw_version_is_a_compute_program_alone() {
        let own = Data::of(COMPUTE).with_words(3).written();
        let pack = pack("raw", &[(7, 3, 0, own, b"its own".to_vec()), (7, 3, 3, vec![], b"raw".to_vec()), (8, 3, 0, Data::of(COMPUTE).written(), b"alone".to_vec())]);
        let of = |hash| Pipeline { compute: Some(hash), mesh: None, vertex: None, pixel: None, graphics: None };
        for (raw, code) in [(false, &b"its own"[..]), (true, b"raw")] {
            let programs = Programs::of(&pack, &of(7), raw).unwrap();
            assert!(matches!(programs.pixel, Pixel::None) && programs.first.bindings.word_count() == 4);
            let (first, pixel) = programs.code(&pack).unwrap();
            assert!(&first[..] == code && pixel.is_none());
        }
        assert_eq!(Programs::of(&pack, &of(8), true).err().unwrap(), "a compute program without a raw version");
    }

    #[test]
    fn a_stream_is_laid_out_as_d3d12_reads_it() {
        let mut s = Stream::default();
        s.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, 0xabcd_u32);
        s.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_VS, D3D12_SHADER_BYTECODE { pShaderBytecode: 0x1234 as *const _, BytecodeLength: 5 });
        s.add(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, drawing_to(&[DXGI_FORMAT_R8_UINT]));
        // A word right behind the type; a pointer at the next multiple of eight; nine words and the type are 40 bytes.
        assert_eq!(s.0[..4], [9 | 0xabcd << 32, 1, 0x1234, 5]);
        assert_eq!((s.0[4], s.0[8] >> 32, s.0.len()), (15 | 62 << 32, 1, 9));
    }

    // -------------------------------------------------------------------
    // On this machine's card (skipped where there is none, or no compiler for the small programs).
    // -------------------------------------------------------------------

    /// A program of the finished programs' registers, compiled here.
    pub(crate) fn compiled(profile: &str, source: &str) -> Option<Vec<u8>> {
        const DXC: &str = r"C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\dxc.exe";
        if !Path::new(DXC).exists() {
            eprintln!("skipped: no dxc at {DXC}");
            return None;
        }
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join("hustler_pc_render_test");
        std::fs::create_dir_all(&dir).unwrap();
        let name = format!("{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let (hlsl, dxil) = (dir.join(format!("{name}.hlsl")), dir.join(format!("{name}.dxil")));
        std::fs::write(&hlsl, source).unwrap();
        let run = std::process::Command::new(DXC).args(["-T", profile, "-E", "main", "-Fo"]).arg(&dxil).arg(&hlsl).output().unwrap();
        assert!(run.status.success(), "dxc: {}", String::from_utf8_lossy(&run.stderr));
        let code = std::fs::read(&dxil).unwrap();
        let _ = (std::fs::remove_file(hlsl), std::fs::remove_file(dxil));
        Some(code)
    }

    /// Three corners of the whole picture (as a triangle: half of it), or one triangle over all of it, at a depth from word 1.
    const CORNERS: &str = "cbuffer W : register(b0) { uint4 w[1]; };
        float4 main(uint n : SV_VertexID) : SV_Position { return float4(n == 2 ? 1 : -1, n == 1 ? -1 : 1, asfloat(w[0].y), 1); }";
    const TRIANGLE: &str = "cbuffer W : register(b0) { uint4 w[1]; };
        float4 main(uint n : SV_VertexID) : SV_Position { return float4(n == 2 ? 3 : -1, n == 1 ? -3 : 1, asfloat(w[0].y), 1); }";
    const MESH_TRIANGLE: &str = "cbuffer W : register(b0) { uint4 w[1]; }; struct V { float4 at : SV_Position; };
        [outputtopology(\"triangle\")] [numthreads(1, 1, 1)] void main(out vertices V v[3], out indices uint3 t[1]) {
            SetMeshOutputCounts(3, 1); t[0] = uint3(0, 1, 2);
            for (uint n = 0; n < 3; ++n) v[n].at = float4(n == 2 ? 3 : -1, n == 1 ? -3 : 1, asfloat(w[0].y), 1); }";
    const TAKES_A_VALUE: &str = "float4 main(float4 at : SV_Position, float2 uv : TEXCOORD0) : SV_Target { return uv.xyxy; }";

    /// Hashes in [`small_pack`].
    const V_CORNERS: u64 = 1;
    const V_TRIANGLE: u64 = 2;
    const M_TRIANGLE: u64 = 3;
    const P_TAKING: u64 = 4;
    /// [`V_TRIANGLE`] with binding data that does not name the words it reads.
    const V_FORGOTTEN: u64 = 5;

    fn small_pack(name: &str) -> Option<Arc<Pack>> {
        // Word 1 from the fourth of the engine's constants at its root parameter 1.
        let depth_word = |stage| Data { words: vec![[1, 1, 0, 3]], ..Data::of(stage) }.written();
        Some(Arc::new(pack(
            name,
            &[
                (V_CORNERS, 1, 0, depth_word(VERTEX), compiled("vs_6_0", CORNERS)?),
                (V_TRIANGLE, 1, 0, depth_word(VERTEX), compiled("vs_6_0", TRIANGLE)?),
                (V_FORGOTTEN, 1, 0, Data::of(VERTEX).written(), compiled("vs_6_0", TRIANGLE)?),
                (M_TRIANGLE, 4, 0, depth_word(MESH), compiled("ms_6_5", MESH_TRIANGLE)?),
                (P_TAKING, 2, 0, Data::of(PIXEL).written(), compiled("ps_6_0", TAKES_A_VALUE)?),
            ],
        )))
    }

    /// Writes depth, whatever is there, with no pixel program and no target.
    fn depth_alone() -> Graphics {
        let mut g = state();
        g.depth.DepthFunc = D3D12_COMPARISON_FUNC_ALWAYS;
        g.rasterizer.CullMode = D3D12_CULL_MODE_NONE;
        g.topology = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE.0;
        g.depth_format = DXGI_FORMAT_D32_FLOAT;
        g
    }

    #[test]
    fn equal_descriptions_are_one_pipeline() {
        let (Some(device), Some(pack)) = (device(), small_pack("equal")) else { return };
        let pipelines = Pipelines::new(&device, pack, 0).unwrap();
        let mut g = depth_alone();
        let a = pipelines.get(&described(V_TRIANGLE, None, g.clone()), false);
        assert!(Arc::ptr_eq(&a, &pipelines.get(&described(V_TRIANGLE, None, g.clone()), false)));
        // Another state is another pipeline over the same signature and plan; the quad mask adds words of its own.
        g.depth.DepthFunc = D3D12_COMPARISON_FUNC_LESS;
        let b = pipelines.prepare(&described(V_TRIANGLE, None, g.clone()), false);
        assert!(!Arc::ptr_eq(&a, &b) && Arc::ptr_eq(&a.plan, &b.plan) && a.signature == b.signature);
        let quad = pipelines.get(&described(V_TRIANGLE, None, g.clone()), true);
        assert!(quad.signature != a.signature);
        assert_eq!(quad.plan.stages[1].words.as_ref().unwrap().from, [(0, Source::QuadMask), (1, Source::Zero)]);
        // The corners are read alike: the same signature, and the same plan.
        let c = pipelines.get(&described(V_CORNERS, None, Graphics { topology: TOPOLOGY_RECTANGLES, ..g }), false);
        assert!(Arc::ptr_eq(&a.plan, &c.plan) && !Arc::ptr_eq(&a, &c));
        assert_eq!((a.rectangles, c.rectangles), (Rectangles::No, Rectangles::GeometryStage));
        assert_eq!(pipelines.stats(), Stats { waiting: 4, signatures: 2, plans: 2, ..Stats::default() });
    }

    #[test]
    fn what_a_draw_wants_is_made_first() {
        let (Some(device), Some(pack)) = (device(), small_pack("order")) else { return };
        let pipelines = Pipelines::new(&device, pack, 0).unwrap();
        let with_mask = |sample_mask| described(V_TRIANGLE, None, Graphics { sample_mask, ..depth_alone() });
        let ahead = [1, 2, 3].map(|n| pipelines.prepare(&with_mask(n), false));
        let wanted = pipelines.get(&with_mask(9), false);
        // One of those asked for ahead is wanted now: it goes behind the other, before the rest, and stands in one queue more.
        assert!(Arc::ptr_eq(&pipelines.get(&with_mask(3), false), &ahead[2]));
        pipelines.get(&with_mask(3), false);
        pipelines.prepare(&with_mask(9), false);
        let order: Vec<(Arc<Made>, u8)> = (0..5).map(|_| pipelines.shared.next().unwrap()).collect();
        for ((made, how), (want, urgency)) in order.iter().zip([(&wanted, NOW), (&ahead[2], NOW), (&ahead[0], AHEAD), (&ahead[1], AHEAD), (&ahead[2], AHEAD)]) {
            assert!(Arc::ptr_eq(made, want) && *how == urgency);
            pipelines.shared.make_one(made);
        }
        // Made once though it came twice.
        let stats = pipelines.stats();
        assert_eq!((stats.made, stats.failed, stats.waiting), (4, 0, 0));
        assert!(ahead.iter().all(|m| m.state().is_some()) && lock(&pipelines.shared.queues).now.is_empty());
    }

    #[test]
    fn a_pc_with_more_memory_keeps_more_of_them() {
        // Windows says a little less than there is.
        assert_eq!([8, 16, 32, 64].map(|gb: u64| kept_with((gb << 30) - (900 << 20))), [KEPT, KEPT, 2 * KEPT, 4 * KEPT]);
        assert!(kept_here() >= KEPT);
        // A thread that sleeps is not at work.
        let at_work = AtWork::now();
        std::thread::sleep(Duration::from_millis(30));
        assert!(at_work.share() < 20.0, "{}", at_work.share());
        let at_work = AtWork::now();
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(30) {
            std::hint::spin_loop();
        }
        assert!((20.0..120.0).contains(&at_work.share()), "{}", at_work.share());
    }

    /// Somebody who draws finds a thread, however much is made ahead.
    #[test]
    fn not_all_threads_make_things_ahead() {
        let (Some(device), Some(pack)) = (device(), small_pack("ahead")) else { return };
        let pipelines = Pipelines::new(&device, pack, 3).unwrap();
        let with_mask = |sample_mask| described(V_TRIANGLE, None, Graphics { sample_mask, ..depth_alone() });
        assert_eq!(pipelines.shared.most_ahead, 1);
        let all: Vec<_> = (0..200).map(|n| pipelines.prepare(&with_mask(n), false)).collect();
        assert!(pipelines.get(&with_mask(1000), false).wait(Duration::from_secs(20)).is_some());
        assert!(all.iter().all(|m| m.wait(Duration::from_secs(20)).is_some()));
        assert_eq!(pipelines.stats().made, 201);
    }

    #[test]
    fn a_picture_stands_still_only_after_a_while() {
        let (mut picture, began) = (Picture::default(), Instant::now());
        let mut stands = |shown, after: u32| picture.stands(shown, began + STILL * after / 4);
        assert_eq!([(7, 0), (7, 3), (7, 4), (7, 9)].map(|(shown, after)| stands(shown, after)), [false, false, true, true]);
        // Another one, and that has to stay as long.
        assert_eq!([(8, 10), (8, 13), (9, 14), (9, 17), (9, 18)].map(|(shown, after)| stands(shown, after)), [false, false, false, false, true]);
    }

    /// Draws wait for more than one thread can make: others come, no more than may, and go when nothing is left.
    #[test]
    fn others_help_while_the_picture_stands_still() {
        let (Some(device), Some(pack)) = (device(), small_pack("helped")) else { return };
        if Memory::now().is_none_or(|memory| memory.hands() < 4) {
            return;
        }
        let with_mask = |sample_mask| described(V_TRIANGLE, None, Graphics { sample_mask, ..depth_alone() });
        let long = Duration::from_secs(20);
        let work = |most: usize| {
            let pipelines = Pipelines::new(&device, pack.clone(), 1).unwrap().helped(most);
            assert!(pipelines.get(&with_mask(1000), false).wait(long).is_some());
            let quick: Vec<_> = (0..20).map(|n| pipelines.get(&with_mask(2000 + n), false)).collect();
            assert!(quick.iter().all(|m| m.wait(long).is_some()));
            let before = pipelines.stats().helped;
            std::thread::sleep(STILL + Duration::from_millis(50));
            let all: Vec<_> = (0..400).map(|n| pipelines.get(&with_mask(n), false)).collect();
            assert!(all.iter().all(|m| m.wait(long).is_some()));
            let end = Instant::now() + long;
            while lock(&pipelines.shared.queues).helpers > 0 && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(1));
            }
            let stats = pipelines.stats();
            assert_eq!((stats.made, stats.waiting, lock(&pipelines.shared.queues).helpers), (421, 0, 0));
            (before, stats.helped, stats.most_helpers)
        };
        assert_eq!(work(0), (0, 0, 0));
        // (Another test may show pictures meanwhile, and then nobody comes.)
        let came = (0..10).map(|_| work(3)).find(|&(_, helped, _)| helped > 0);
        assert!(came.is_some_and(|(before, _, most)| before == 0 && (1..=3).contains(&most)), "{came:?}");
    }

    #[test]
    fn what_nobody_wanted_for_long_goes_and_comes_again() {
        let (Some(device), Some(pack)) = (device(), small_pack("idle")) else { return };
        // (One thread makes them in their order. Of those wanted at the same time the first made goes first.)
        let pipelines = Pipelines::new(&device, pack, 1).unwrap().at_most(3);
        let with_mask = |sample_mask| described(V_TRIANGLE, None, Graphics { sample_mask, ..depth_alone() });
        let long = Duration::from_secs(20);
        let all: Vec<_> = (0..6).map(|n| pipelines.prepare(&with_mask(n), false)).collect();
        assert!(all.iter().all(|m| m.wait(long).is_some()));
        let there = || all.iter().map(|m| u32::from(m.state().is_some())).collect::<Vec<_>>();
        let going = || lock(&pipelines.shared.going).iter().map(|g| g.1.len()).sum::<usize>();
        // SAFETY: nothing here has a state in a list.
        let turns = |n: u32, through: bool| (0..n).for_each(|_| _ = unsafe { pipelines.turn(&|_| through) });
        // All but the last were drawn with, some again later. There are too many, but nobody's time is over yet.
        assert!(all[..5].iter().all(|m| pipelines.want(m)));
        turns(STAYS - 2, true);
        assert!(pipelines.want(&all[1]) && pipelines.want(&all[4]));
        turns(1, true);
        assert_eq!(there(), [1; 6]);
        // Now it is: the one nobody ever drew with goes first, then the others in turn, until there are no more than may stay.
        turns(1, false);
        assert_eq!((there(), going()), (vec![0, 1, 0, 1, 1, 0], 3));
        turns(5, false);
        assert_eq!((there(), going(), pipelines.stats().gone), (vec![0, 1, 0, 1, 1, 0], 3, 3));
        let (mut lately, mut want) = (pipelines.wanted_since(2), [all[1].name, all[4].name]);
        lately.sort_unstable();
        want.sort_unstable();
        assert_eq!(lately, want);
        assert_eq!((pipelines.wanted_since(1).len(), pipelines.wanted_since(1).last()), (3, Some(&all[3].name)));
        // They are the driver's again as soon as the card is through with the lists of that time.
        turns(1, true);
        assert_eq!(going(), 0);
        // A draw wants one of them: it is the same pipeline, made again.
        assert!(!pipelines.want(&all[2]) && all[2].failed().is_none());
        all[2].wait_until_over();
        assert!(!all[2].is_stuck());
        assert!(all[2].wait(Duration::from_millis(5)).is_none());
        assert!(Arc::ptr_eq(&pipelines.get(&with_mask(2), false), &all[2]));
        assert!(all[2].wait(long).is_some() && pipelines.want(&all[2]));
        let s = pipelines.stats();
        assert_eq!((s.made, s.waiting, s.gone, there()), (7, 0, 3, vec![0, 1, 1, 1, 1, 0]));
        // Four are too many, and three of them nobody's any more. The new one stays.
        turns(STAYS - 1, true);
        assert_eq!(there(), [0, 1, 1, 0, 1, 0]);
    }

    #[test]
    fn one_there_was_no_memory_for_is_asked_for_again_a_few_times_and_with_time_between() {
        // What else the card says stays so.
        let of = |code: windows::core::HRESULT| Refusal::from(windows::core::Error::from(code)).memory;
        assert_eq!([E_OUTOFMEMORY, windows::Win32::Foundation::E_INVALIDARG, DXGI_ERROR_DEVICE_REMOVED].map(of), [true, false, false]);
        let not_blob = |code: windows::core::HRESULT| Refusal::from(windows::core::Error::from(code)).not_blob();
        assert_eq!([E_OUTOFMEMORY, windows::Win32::Foundation::E_INVALIDARG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET].map(not_blob), [true, false, true, true]);
        assert!(!Refusal::from("it does not fit".to_owned()).memory && !Refusal::from("it does not fit".to_owned()).not_blob());
        let plan = Plan { slot_entries: Vec::new(), slot_index: Default::default(), writes_any: false, named: false, system: None, reno4: None, stages: Vec::new(), dwords: 0 };
        let made = Made::new(Arc::new(plan), None, Rectangles::No, None, 7);
        made.wait_until_over();
        assert!(!made.is_stuck());
        let mut turn = 1;
        for _ in 1..TRIES {
            assert_eq!(made.ask(AHEAD, turn), Some(NOT_ASKED));
            assert!(made.begin() && !*lock(&made.done));
            assert!(made.later(turn));
            // Whoever waited goes on without it, and so does whoever comes before its time.
            made.wait_until_over();
            assert!(made.failed().is_none() && made.state().is_none() && !made.begin());
            assert_eq!([turn, turn + PAUSE - 1].map(|turn| made.ask(NOW, turn)), [None; 2]);
            turn += PAUSE;
        }
        // Now that is enough. Nobody has it made any more.
        assert_eq!(made.ask(NOW, turn), Some(NOT_ASKED));
        assert!(made.begin() && !made.later(turn));
        made.finish(Err("no memory".to_owned()));
        assert_eq!((made.failed(), made.ask(NOW, turn + 1000), made.begin()), (Some("no memory"), Some(BEGUN), false));
        made.wait_until_over();
    }

    thread_local! {
        /// What this thread does once at each place of [`meanwhile`].
        pub(super) static MEANWHILE: std::cell::RefCell<[Option<Box<dyn FnOnce()>>; 2]> = const { std::cell::RefCell::new([None, None]) };
    }

    #[test]
    fn nobody_waits_for_what_the_driver_is_never_done_with() {
        let (Some(device), Some(pack)) = (device(), small_pack("stuck")) else { return };
        let pipelines = Pipelines::new(&device, pack, 0).unwrap();
        let made = pipelines.get(&described(V_TRIANGLE, None, depth_alone()), false);
        assert!(!made.is_stuck(), "nobody is at it");
        assert!(made.begin() && !made.is_stuck(), "it has only just begun");
        // One goes on waiting that began before it was stuck, and no longer.
        let long = STUCK.as_millis() as u64 + 1000;
        made.since.store(clock() - long + 2000, Ordering::Release);
        let began = Instant::now();
        made.wait_until_over();
        assert!(made.is_stuck() && made.state().is_none() && (1..20).contains(&began.elapsed().as_secs()));
        // The next does not wait at all, and when it is there after all it is as ever.
        let began = Instant::now();
        assert!(made.wait(Duration::from_secs(20)).is_none() && began.elapsed() < Duration::from_secs(1));
        made.finish(Err("at last".into()));
        assert!(!made.is_stuck() && made.failed().is_some());
    }

    #[test]
    fn keep_graphics_retains_warmed_graphics_and_still_evicts_compute() {
        let Some(device) = device() else { return };
        let depth_word = |stage| Data { words: vec![[1, 1, 0, 3]], ..Data::of(stage) }.written();
        let (Some(vs), Some(cs)) = (compiled("vs_6_0", TRIANGLE), compiled("cs_6_0", "[numthreads(1,1,1)] void main() {}")) else { return };
        let pack = Arc::new(pack(
            "keep-graphics",
            &[
                (V_TRIANGLE, 1, 0, depth_word(VERTEX), vs),
                (99, 3, 0, Data::of(super::super::bindings::tests::COMPUTE).written(), cs),
            ],
        ));
        let pipelines = Pipelines::new(&device, pack, 1).unwrap().at_most(0).keep_graphics(true);
        let gfx = [0, 1].map(|sample_mask| pipelines.prepare(&described(V_TRIANGLE, None, Graphics { sample_mask, ..depth_alone() }), false));
        let compute = pipelines.prepare(&Pipeline { compute: Some(99), mesh: None, vertex: None, pixel: None, graphics: None }, false);
        assert!(gfx.iter().all(|m| m.wait(Duration::from_secs(20)).is_some()), "gfx failed: {:?}", gfx.iter().map(|m| m.failed()).collect::<Vec<_>>());
        assert!(compute.wait(Duration::from_secs(20)).is_some(), "compute failed: {:?}", compute.failed());
        // SAFETY: nothing here has a state in a list.
        (0..2 * STAYS).for_each(|_| _ = unsafe { pipelines.turn(&|_| true) });
        assert!(gfx.iter().all(|m| m.state().is_some()), "warmed graphics pipelines stay resident even with last == 0");
        assert!(compute.state().is_none(), "compute pipelines still follow normal eviction when idle");
    }

    /// Three that draw and two that compute, none ever wanted, with room for one: which are there after a while with so much memory free.
    fn left_with(name: &str, compute_stays: bool, free: u64) -> Option<(usize, usize)> {
        let device = device()?;
        let depth_word = |stage| Data { words: vec![[1, 1, 0, 3]], ..Data::of(stage) }.written();
        let (vs, cs) = (compiled("vs_6_0", TRIANGLE)?, compiled("cs_6_0", "[numthreads(1,1,1)] void main() {}")?);
        let compute = || Data::of(super::super::bindings::tests::COMPUTE).written();
        let pack = Arc::new(pack(name, &[(V_TRIANGLE, 1, 0, depth_word(VERTEX), vs), (98, 3, 0, compute(), cs.clone()), (99, 3, 0, compute(), cs)]));
        let pipelines = Pipelines::new(&device, pack, 1).unwrap().at_most(1).compute_stays(compute_stays);
        let draws = [0, 1, 2].map(|sample_mask| pipelines.prepare(&described(V_TRIANGLE, None, Graphics { sample_mask, ..depth_alone() }), false));
        let computes = [98, 99].map(|hash| pipelines.prepare(&Pipeline { compute: Some(hash), mesh: None, vertex: None, pixel: None, graphics: None }, false));
        assert!(draws.iter().chain(&computes).all(|m| m.wait(Duration::from_secs(20)).is_some()));
        // SAFETY: nothing here has a state in a list.
        (0..3 * STAYS).for_each(|_| _ = unsafe { pipelines.turn_with(&|_| true, free, false) });
        let there = |of: &[Arc<Made>]| of.iter().filter(|m| m.state().is_some()).count();
        Some((there(&draws), there(&computes)))
    }

    #[test]
    fn compute_stays_while_memory_is_short() {
        let Some(left) = left_with("compute-short", true, 512 << 20) else { return };
        assert_eq!(left, (1, 2), "a frame cannot do without a compute pipeline, so those stay beside the one there is room for");
    }

    #[test]
    fn compute_goes_as_before_with_the_switch_off_or_memory_enough() {
        let Some(off) = left_with("compute-off", false, 512 << 20) else { return };
        assert_eq!(off.0 + off.1, 1, "LARP_PC_KEEP_COMPUTE=0: {off:?}");
        let enough = left_with("compute-enough", true, 8 << 30).unwrap();
        assert_eq!(enough.0 + enough.1, 1, "the limit of a PC with memory free is what it was: {enough:?}");
    }

    #[test]
    fn a_draw_that_comes_while_a_state_goes_has_one() {
        let (Some(device), Some(pack)) = (device(), small_pack("meanwhile")) else { return };
        let pipelines = Arc::new(Pipelines::new(&device, pack, 2).unwrap().at_most(0));
        let of = described(V_TRIANGLE, None, depth_alone());
        let made = pipelines.get(&of, false);
        let long = Duration::from_secs(5);
        assert!(made.wait(long).is_some() && pipelines.want(&made));
        // SAFETY: nothing here has a state in a list.
        let turns = |n: u32| (0..n).for_each(|_| _ = unsafe { pipelines.turn(&|_| false) });
        let going = || lock(&pipelines.shared.going).iter().map(|g| g.1.len()).sum::<usize>();
        turns(STAYS - 1);
        // It was found idle, and a draw takes it before it is taken away: it stays, for as long as after any draw.
        let had = Arc::new(Mutex::new(0));
        let draw = {
            let (pipelines, made, had) = (pipelines.clone(), made.clone(), had.clone());
            move || {
                assert!(pipelines.want(&made));
                *lock(&had) = made.state().unwrap().as_raw() as usize;
            }
        };
        MEANWHILE.set([Some(Box::new(draw)), None]);
        turns(1);
        assert!(MEANWHILE.with_borrow(|m| m[0].is_none()), "nobody looked for idle ones");
        assert_eq!((made.state().map_or(0, |s| s.as_raw() as usize), going(), pipelines.stats().gone), (*lock(&had), 0, 0));
        turns(STAYS - 1);
        assert!(made.state().is_some() && going() == 0);
        // A draw comes when nobody can keep it any more: it asks for it, and does not miss that it has to be made again.
        let (drew, how) = std::sync::mpsc::channel();
        let draw = {
            let (pipelines, made) = (pipelines.clone(), made.clone());
            move || {
                std::thread::spawn(move || {
                    let there = pipelines.want(&made);
                    pipelines.get(&of, false);
                    drew.send((there, made.wait(long).is_some())).unwrap();
                });
                // (Until it stands at the lock, or has gone past where that should be.)
                std::thread::sleep(Duration::from_millis(100));
            }
        };
        MEANWHILE.set([None, Some(Box::new(draw))]);
        turns(1);
        assert_eq!(how.recv().unwrap(), (false, true));
        let s = pipelines.stats();
        assert_eq!((s.made, s.gone, s.waiting, going()), (2, 1, 0, 1));
    }

    /// What a draw waits for comes first, then what the draws behind it may want, then what is made ahead; and one that a draw comes to meanwhile goes to
    /// the front.
    #[test]
    fn what_may_be_wanted_soon_stands_between() {
        let (Some(device), Some(pack)) = (device(), small_pack("soon")) else { return };
        let pipelines = Pipelines::new(&device, pack, 0).unwrap();
        let of = |sample_mask| described(V_TRIANGLE, None, Graphics { sample_mask, ..depth_alone() });
        let ahead = pipelines.prepare(&of(1), false);
        let soon = [2, 3].map(|m| pipelines.known(&of(m), false));
        assert_eq!(pipelines.stats().waiting, 1);
        assert_eq!([&soon[0], &soon[1], &soon[0], &ahead].map(|m| pipelines.soon(m)), [true, true, false, false]);
        let now = pipelines.get(&of(4), false);
        assert!(Arc::ptr_eq(&pipelines.get(&of(3), false), &soon[1]));
        let mut order = Vec::new();
        for _ in 0..5 {
            // (One that stands in two queues is begun once.)
            let (made, urgency) = pipelines.shared.next().unwrap();
            order.extend(made.begin().then_some((made.name(), urgency)));
        }
        assert_eq!(order, [(now.name(), NOW), (soon[1].name(), NOW), (soon[0].name(), SOON), (ahead.name(), AHEAD)]);
    }

    /// Who misses one asks for those that were drawn with beside it in earlier runs, each once, and for no others.
    #[test]
    fn what_was_drawn_with_beside_a_missed_one_is_asked_for_with_it() {
        use super::super::ahead::{BESIDE, Beside};
        let (Some(device), Some(pack)) = (device(), small_pack("beside")) else { return };
        let pipelines = Pipelines::new(&device, pack, 0).unwrap();
        let of = |sample_mask| described(V_TRIANGLE, None, Graphics { sample_mask, ..depth_alone() });
        let all: Vec<_> = (1..=4 * BESIDE as u32).map(|m| (of(m), false)).collect();
        let beside = Beside::new(all.iter(), &pipelines);
        assert_eq!(pipelines.stats().waiting, 0);
        let missed = |mask: usize| beside.ask(&pipelines.get(&of(mask as u32), false), &pipelines) as usize;
        assert_eq!([2 * BESIDE, 2 * BESIDE, 2 * BESIDE + 1].map(missed), [2 * BESIDE, 0, 1]);
        // The last has neighbours on one side, and the first two of them were asked for; one that is not in the list has none.
        assert_eq!([4 * BESIDE, 4 * BESIDE + 1].map(missed), [BESIDE - 2, 0]);
    }

    /// Draws on several threads want pipelines while others go: none is left out, and none has a state that is gone.
    #[test]
    fn a_state_somebody_draws_with_does_not_go() {
        use std::collections::HashSet;
        use std::sync::atomic::Ordering::{Relaxed, SeqCst};

        use super::super::programs::Programs;
        /// So many pipelines, and threads that draw with eight of them for a while and then with others.
        const OF: usize = 64;
        const THREADS: usize = 4;
        let (Some(device), Some(pack)) = (device(), small_pack("race")) else { return };
        let words = |mask: u32| -> Arc<[u8]> {
            let part = |kind: D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, value: u32| [kind.0 as u32, 4, value].map(u32::to_le_bytes).concat();
            let of = [
                part(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, mask),
                part(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, DXGI_FORMAT_D32_FLOAT.0 as u32),
                part(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY, D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE.0 as u32),
            ];
            [&[1, 0][..], &V_TRIANGLE.to_le_bytes(), &[1], &of.concat()].concat().into()
        };
        let all: Vec<Arc<[u8]>> = (1..=OF as u32).map(words).collect();
        let describe = Box::new(move |object: usize| Some(all[object - 1].clone()));
        let programs = Programs::new(Pipelines::new(&device, pack, 3).unwrap().at_most(8), describe, Duration::from_secs(20));
        /// How often a thread came round, and the state it draws with now.
        #[derive(Default)]
        struct At(AtomicU64, AtomicPtr<std::ffi::c_void>);
        let (at, over): ([At; THREADS], _) = (Default::default(), AtomicBool::new(false));
        let mut caught = 0;
        std::thread::scope(|s| {
            for (t, me) in at.iter().enumerate() {
                let (programs, over) = (&programs, &over);
                s.spawn(move || {
                    let mut n = t as u64;
                    for round in 0.. {
                        me.0.store(round, SeqCst);
                        if over.load(Relaxed) {
                            return me.0.store(u64::MAX, SeqCst);
                        }
                        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                        let which = (t * 16 + round as usize / 2000 * 8 + (n >> 33) as usize % 8) % OF;
                        let program = programs.of(which + 1).expect("described");
                        let made = programs.ready(&program, false, || false).expect("nothing is left out");
                        let state = made.state().expect("a state").clone();
                        me.1.store(state.as_raw(), SeqCst);
                        (0..50).for_each(|_| std::hint::spin_loop());
                        me.1.store(std::ptr::null_mut(), SeqCst);
                    }
                });
            }
            let began = Instant::now();
            while began.elapsed() < Duration::from_secs(3) {
                // (A turn is long: every thread came round meanwhile. So sixty of them are longer than anybody needs a state.)
                let before: Vec<u64> = at.iter().map(|a| a.0.load(SeqCst)).collect();
                while at.iter().zip(&before).any(|(a, b)| a.0.load(SeqCst) <= *b) && began.elapsed() < Duration::from_secs(30) {
                    std::hint::spin_loop();
                }
                // SAFETY: as above.
                unsafe { programs.turn(&|_| false) };
                let mut going = lock(&programs.pipelines.shared.going);
                let gone: HashSet<usize> = going.iter().flat_map(|g| &g.1).map(|s| s.state.as_raw() as usize).collect();
                caught += at.iter().filter(|a| gone.contains(&(a.1.load(SeqCst) as usize))).count();
                going.clear();
            }
            over.store(true, SeqCst);
        });
        let s = programs.pipelines.stats();
        println!("{s:?}");
        assert_eq!((caught, programs.counts.late.load(Relaxed), s.failed, s.waiting), (0, 0, 0, 0));
        assert!(s.gone > 200, "too few went for this to say anything");
    }

    #[test]
    fn what_the_driver_made_once_it_is_given_back() {
        use super::super::compiled::{Compiled, card, tests::folder};
        let (Some(device), Some(pack)) = (device(), small_pack("kept")) else { return };
        let at = folder("kept");
        let open = || Compiled::open(&at, card(&device).expect("the card")).expect("the files");
        let with_mask = |sample_mask| described(V_TRIANGLE, None, Graphics { sample_mask, ..depth_alone() });
        let run = |masks: &[u32]| {
            let pipelines = Pipelines::with(&device, pack.clone(), 2, Some(open())).unwrap();
            for &m in masks {
                assert!(pipelines.get(&with_mask(m), false).wait(Duration::from_secs(20)).is_some(), "with mask {m}");
            }
            println!("{:?}; {}", pipelines.stats(), pipelines.kept());
            (pipelines.stats().made, pipelines.stats().from_disk)
        };
        assert_eq!(run(&[1, 2, 3]), (3, 0));
        assert_eq!(run(&[1, 2, 3, 4]), (4, 3));
        // Compiled without being drawn with, and only once.
        let pipelines = Pipelines::with(&device, pack.clone(), 1, Some(open())).unwrap();
        assert_eq!([5, 5, 4].map(|m| pipelines.keep(&with_mask(m), false).expect("kept")), [true, false, false]);
        assert!(pipelines.keep(&described(77, None, depth_alone()), false).unwrap_err().contains("no finished vertex program"));
        assert_eq!((pipelines.stats().made, lock(&pipelines.shared.all).len()), (0, 0));
        drop(pipelines);
        // Under a name stands what belongs to another: the driver, or the API in front of it, refuses it, and it is made anew.
        let files = open();
        let names: Vec<Name> = [1, 2].map(|m| {
            let idle = Pipelines::new(&device, pack.clone(), 0).unwrap();
            let recipe = idle.shared.recipe(&with_mask(m), false).unwrap().1;
            recipe.name_with(&pack.find(V_TRIANGLE, Stage::Vertex).unwrap().code, None)
        }).to_vec();
        let (first, second) = (files.get(names[0]).expect("the first"), files.get(names[1]).expect("the second"));
        files.put(names[0], second);
        files.put(names[1], vec![1; 100]);
        drop(files);
        let (made, from_disk) = run(&[1, 2, 5]);
        assert!(made == 3 && from_disk <= 2, "{from_disk} of {made} from what was not theirs");
        assert_eq!(run(&[2]), (1, 1));
        println!("{} bytes a pipeline", first.len());
        let _ = std::fs::remove_dir_all(&at);
    }

    /// D3D12's own checks work on the software device as on the card: what the runs over the game's pipelines there are worth.
    #[test]
    fn the_software_device_refuses_what_is_wrong_too() {
        let (Some(card), Some(pack)) = (device(), small_pack("software")) else { return };
        for device in [card, software_device()] {
            let pipelines = Pipelines::new(&device, pack.clone(), 1).unwrap();
            let long = Duration::from_secs(20);
            assert!(pipelines.get(&described(V_TRIANGLE, None, depth_alone()), false).wait(long).is_some());
            // A program that reads what its binding data does not name.
            let forgotten = pipelines.get(&described(V_FORGOTTEN, None, depth_alone()), false);
            assert!(forgotten.wait(long).is_none() && forgotten.failed().unwrap().contains("refuses it"));
            // A state that cannot be: a sample of none.
            let no_sample = pipelines.get(&described(V_TRIANGLE, None, Graphics { samples: DXGI_SAMPLE_DESC { Count: 0, Quality: 0 }, ..depth_alone() }), false);
            assert!(no_sample.wait(long).is_none() && no_sample.failed().unwrap().contains("refuses it"));
            // Two programs that do not fit, past our own look at them.
            let idle = Pipelines::new(&device, pack.clone(), 0).unwrap();
            let target = Graphics { targets: drawing_to(&[DXGI_FORMAT_R8G8B8A8_UNORM]), ..depth_alone() };
            let made = idle.get(&described(V_TRIANGLE, Some(P_TAKING), target), false);
            let recipe = made.recipe.as_ref().unwrap();
            let [first, pixel] = [(V_TRIANGLE, Stage::Vertex), (P_TAKING, Stage::Pixel)].map(|(h, stage)| pack.find(h, stage).unwrap().code);
            assert!(recipe.make_of(&idle.shared.device, &first, Some(&pixel), None).unwrap_err().why.contains("refuses it"));
        }
    }

    #[test]
    fn what_cannot_be_made_says_why() {
        let (Some(device), Some(pack)) = (device(), small_pack("why")) else { return };
        let pipelines = Pipelines::new(&device, pack.clone(), 2).unwrap();
        let why = |p: &Pipeline, quad| {
            let made = pipelines.get(p, quad);
            assert!(made.wait(Duration::from_secs(20)).is_none());
            made.failed().expect("a reason").to_owned()
        };
        let target = Graphics { targets: drawing_to(&[DXGI_FORMAT_R8G8B8A8_UNORM]), ..depth_alone() };
        assert_eq!(why(&described(77, None, depth_alone()), false), "no finished vertex program 000000000000004d in the pack");
        assert_eq!(why(&described(V_TRIANGLE, Some(P_TAKING), target.clone()), true), "no finished quad mask pixel program 0000000000000004 in the pack");
        assert_eq!(
            why(&described(V_TRIANGLE, Some(P_TAKING), target.clone()), false),
            "vertex 0000000000000002 with pixel 0000000000000004: the pixel program takes texcoord0 (row 1, xy), which nobody hands on"
        );
        assert!(why(&described(V_FORGOTTEN, None, depth_alone()), false).starts_with("vertex 0000000000000005: the card refuses it: "));
        let two_firsts = Pipeline { mesh: Some(M_TRIANGLE), ..described(V_TRIANGLE, None, depth_alone()) };
        assert!(why(&two_firsts, false).contains("neither a compute program nor"));
        assert!(why(&Pipeline { graphics: None, ..described(V_TRIANGLE, None, target) }, false).contains("neither a compute program nor"));
        let stats = pipelines.stats();
        assert_eq!((stats.made, stats.failed, stats.waiting), (0, 6, 0));
        // A refusal is an answer like any other: asked for again it is the same.
        assert_eq!(why(&two_firsts, false), why(&two_firsts, false));
        assert_eq!(pipelines.stats().failed, 6);

        // Nobody makes these: a wait ends by itself, and with the renderer.
        let idle = Pipelines::new(&device, pack, 0).unwrap();
        let never = idle.get(&described(V_TRIANGLE, None, depth_alone()), false);
        assert!(never.wait(Duration::from_millis(5)).is_none() && never.failed().is_none());
        assert!(!never.set(&Card::new(device).list));
        drop(idle);
        assert_eq!(never.failed(), Some("given up: the renderer ends"));
        assert!(never.wait(Duration::from_secs(20)).is_none());
    }

    const SIZE: u32 = 4;

    /// A depth target of four by four pixels and a queue to draw to it.
    struct Card {
        device: ID3D12Device,
        queue: ID3D12CommandQueue,
        allocator: ID3D12CommandAllocator,
        list: ID3D12GraphicsCommandList7,
        fence: ID3D12Fence,
        depth: ID3D12Resource,
        view: ID3D12DescriptorHeap,
        /// Those the programs see: empty, but every root signature of ours wants them set.
        heaps: [Option<ID3D12DescriptorHeap>; 2],
        back: ID3D12Resource,
        place: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    }

    impl Card {
        fn new(device: ID3D12Device) -> Self {
            // SAFETY: plain creations on a live device; the descriptions live through their calls.
            unsafe {
                let queue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
                let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                let list: ID3D12GraphicsCommandList7 = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
                list.Close().unwrap();
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: u64::from(SIZE),
                    Height: SIZE,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: DXGI_FORMAT_D32_FLOAT,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
                    ..Default::default()
                };
                let clear = D3D12_CLEAR_VALUE { Format: desc.Format, Anonymous: D3D12_CLEAR_VALUE_0 { DepthStencil: D3D12_DEPTH_STENCIL_VALUE { Depth: 1.0, Stencil: 0 } } };
                let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
                let mut depth: Option<ID3D12Resource> = None;
                device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_DEPTH_WRITE, Some(&clear), &mut depth).unwrap();
                let depth = depth.unwrap();
                let heap = |kind, flags| device.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: 1, Flags: flags, NodeMask: 0 }).unwrap();
                let view = heap(D3D12_DESCRIPTOR_HEAP_TYPE_DSV, D3D12_DESCRIPTOR_HEAP_FLAG_NONE);
                let heaps = [D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER].map(|kind| Some(heap(kind, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE)));
                device.CreateDepthStencilView(&depth, None, view.GetCPUDescriptorHandleForHeapStart());
                let (mut place, mut total) = (D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(), 0);
                device.GetCopyableFootprints(&desc, 0, 1, 0, Some(&mut place), None, None, Some(&mut total));
                let back = buffer(&device, D3D12_HEAP_TYPE_READBACK, total, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST).unwrap();
                let fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
                Self { device, queue, allocator, list, fence, depth, view, heaps, back, place }
            }
        }

        /// The depths of the picture after a clear to 1 and one draw of three vertices (or one mesh), with the words set by the plan.
        fn draw(&self, made: &Made, mesh: bool, word: impl Fn(Source) -> u32) -> [[f32; SIZE as usize]; SIZE as usize] {
            assert!(made.wait(Duration::from_secs(20)).is_some(), "{:?}", made.failed());
            // SAFETY: a list of ours, run and waited for before anything it uses goes.
            unsafe {
                self.allocator.Reset().unwrap();
                self.list.Reset(&self.allocator, None).unwrap();
                assert!(made.set(&self.list));
                self.list.SetDescriptorHeaps(&self.heaps);
                self.list.SetGraphicsRootSignature(made.signature.as_ref());
                for stage in &made.plan.stages {
                    let Some(words) = &stage.words else { continue };
                    let WordsAt::Constants { param } = words.at else { panic!("no room for a few words?") };
                    // (What no program asks for is nonsense, so that one that reads it is seen.)
                    let mut values = vec![0xdead_beef_u32; words.count as usize];
                    words.from.iter().for_each(|&(at, from)| values[at as usize] = word(from));
                    self.list.SetGraphicsRoot32BitConstants(param, words.count, values.as_ptr().cast(), 0);
                }
                let view = self.view.GetCPUDescriptorHandleForHeapStart();
                self.list.ClearDepthStencilView(view, D3D12_CLEAR_FLAG_DEPTH, 1.0, 0, None);
                self.list.OMSetRenderTargets(0, None, false, Some(&view));
                self.list.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: SIZE as f32, Height: SIZE as f32, MinDepth: 0.0, MaxDepth: 1.0 }]);
                self.list.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: SIZE as i32, bottom: SIZE as i32 }]);
                if mesh {
                    self.list.DispatchMesh(1, 1, 1);
                } else {
                    self.list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    self.list.DrawInstanced(3, 1, 0, 0);
                }
                self.list.ResourceBarrier(&[transition(&self.depth, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                let to = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&self.back),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: self.place },
                };
                let from = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&self.depth),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                self.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
                self.list.ResourceBarrier(&[transition(&self.depth, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE)]);
                self.list.Close().unwrap();
                self.queue.ExecuteCommandLists(&[Some(self.list.cast().unwrap())]);
                let value = self.fence.GetCompletedValue() + 1;
                self.queue.Signal(&self.fence, value).unwrap();
                // (Without an event the call itself waits.)
                self.fence.SetEventOnCompletion(value, windows::Win32::Foundation::HANDLE::default()).unwrap();
                self.device.GetDeviceRemovedReason().unwrap();
                let at = mapped(&self.back).unwrap() as *const f32;
                let picture = std::array::from_fn(|y| std::array::from_fn(|x| at.add(y * self.place.Footprint.RowPitch as usize / 4 + x).read()));
                self.back.Unmap(0, None);
                picture
            }
        }
    }

    /// Drawn on the card: the words go where the plan says, a rectangle of three corners is drawn whole, and the quad mask leaves out the
    /// pixels it should, behind each kind of first stage.
    #[test]
    fn rectangles_are_whole_and_the_quad_mask_leaves_pixels_out() {
        let (Some(device), Some(pack)) = (device(), small_pack("drawn")) else { return };
        complaints(&device);
        let pipelines = Pipelines::new(&device, pack, 2).unwrap();
        let card = Card::new(device.clone());
        let word = |mask: u32| move |from| match from {
            Source::Constant { slot: 1, dword: 3 } => 0.25f32.to_bits(),
            Source::QuadMask => mask,
            Source::Zero => 0,
            other => panic!("{other:?}"),
        };
        let rectangle = |vertex| described(vertex, None, Graphics { topology: TOPOLOGY_RECTANGLES, ..depth_alone() });
        let mesh = Pipeline { compute: None, mesh: Some(M_TRIANGLE), vertex: None, pixel: None, graphics: Some(depth_alone()) };
        let kinds = [(described(V_TRIANGLE, None, depth_alone()), false), (rectangle(V_CORNERS), false), (mesh, true)];
        // As a triangle the three corners leave a part of the picture empty: what the geometry stage is for.
        let half = card.draw(&pipelines.get(&described(V_CORNERS, None, depth_alone()), false), false, word(0));
        assert!(half.iter().flatten().filter(|&&d| d == 1.0).count() >= 6, "{half:?}");
        for (p, is_mesh) in &kinds {
            assert_eq!(card.draw(&pipelines.get(p, false), *is_mesh, word(0)), [[0.25; 4]; 4]);
            for mask in 0..16u32 {
                let want: [[f32; 4]; 4] = std::array::from_fn(|y| std::array::from_fn(|x| if mask >> (x & 1 | (y & 1) << 1) & 1 != 0 { 0.25 } else { 1.0 }));
                assert_eq!(card.draw(&pipelines.get(p, true), *is_mesh, word(mask)), want, "mask {mask:04b}");
            }
        }
        assert_eq!(complaints(&device), Vec::<String>::new());
    }

    /// Whichever three of a rectangle's corners the engine gives, and in whatever order: all of it is drawn, with the right values at every pixel, and
    /// it faces as the three do. Three that are no such corners, or lie at different distances, stay the triangle they are.
    #[test]
    fn a_rectangles_fourth_corner_follows_from_any_three() {
        // The word: which corner each vertex is, two bits a vertex; 256: the third lies further in; 512: it lies further away.
        const BOTH: &str = "cbuffer W : register(b0) { uint4 w[1]; };
            struct V { float4 at : SV_Position;
            #ifdef COLOUR
                COLOUR colour : COLOR0;
            #endif
            #ifdef FIRST
                FIRST first : TEXCOORD0;
            #endif
            #ifdef SECOND
                SECOND second : TEXCOORD1;
            #endif
            };
            void spread(float2 c, out float2 v) { v = c; }
            void spread(float2 c, out float4 v) { v = float4(c, 1 - c); }
            float2 back(float2 v) { return v; }
            float2 back(float4 v) { return (v.xy + 1 - v.zw) / 2; }
            float depth(float2 c) { return 0.1 + 0.5 * c.x + 0.25 * c.y; }
            V corner(uint n : SV_VertexID) {
                const uint which = w[0].y >> 2 * n & 3;
                float2 c = float2(which & 1, which >> 1);
                if (n == 2 && (w[0].y & 256) != 0) c = c / 2 + 0.25;
                const float far = n == 2 && (w[0].y & 512) != 0 ? 2 : 1;
                V v;
                v.at = far * float4(2 * c.x - 1, 1 - 2 * c.y, depth(c), 1);
            #ifdef COLOUR
                spread(c, v.colour);
            #endif
            #ifdef FIRST
                spread(c, v.first);
            #endif
            #ifdef SECOND
                spread(c, v.second);
            #endif
                return v;
            }
            float pixel(V v) : SV_Depth {
                float2 c = 0; float n = 0;
            #ifdef COLOUR
                c += back(v.colour); ++n;
            #endif
            #ifdef FIRST
                c += back(v.first); ++n;
            #endif
            #ifdef SECOND
                c += back(v.second); ++n;
            #endif
                return depth(c / n);
            }";
        // What the vertex programs of the game's hand on. (The first of them nothing but the place, so the depth is that one's.)
        const KINDS: [&str; 5] = [
            "",
            "#define FIRST float2",
            "#define FIRST float4",
            "#define FIRST float4\n#define SECOND float4",
            "#define COLOUR float4\n#define FIRST float2",
        ];
        let Some(device) = device() else { return };
        let mut programs = Vec::new();
        for (values, hash) in KINDS.iter().zip((10..).step_by(2)) {
            // (One of the two is the program, by its name.)
            let source = |entry: &str| format!("{values}\n{}", BOTH.replace(entry, "main("));
            let Some(vertex) = compiled("vs_6_0", &source("corner(")) else { return };
            programs.push((hash, 1, 0, Data { words: vec![[1, 1, 0, 3]], ..Data::of(VERTEX) }.written(), vertex));
            if !values.is_empty() {
                programs.push((hash + 1, 2, 0, Data::of(PIXEL).written(), compiled("ps_6_0", &source("pixel(")).unwrap()));
            }
        }
        complaints(&device);
        let pipelines = Pipelines::new(&device, Arc::new(pack("corners", &programs)), 2).unwrap();
        let card = Card::new(device.clone());
        let near = |a: [[f32; 4]; 4], b: [[f32; 4]; 4]| a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-5);
        let orders: Vec<[u32; 3]> = (0..64).map(|n| [n & 3, n >> 2 & 3, n >> 4]).filter(|[a, b, c]| a != b && b != c && a != c).collect();
        assert_eq!(orders.len(), 24);
        for (values, hash) in KINDS.iter().zip((10..).step_by(2)) {
            let of = |topology| {
                let mut g = Graphics { topology, ..depth_alone() };
                g.rasterizer.CullMode = D3D12_CULL_MODE_BACK;
                pipelines.get(&described(hash, (!values.is_empty()).then_some(hash + 1), g), false)
            };
            let (rectangles, triangles) = (of(TOPOLOGY_RECTANGLES), of(D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE.0));
            for order in &orders {
                let draw = |with: &Arc<Made>, more: u32| {
                    let word = order[0] | order[1] << 2 | order[2] << 4 | more;
                    card.draw(with, false, |from| match from {
                        Source::Constant { slot: 1, dword: 3 } => word,
                        Source::QuadMask | Source::Zero => 0,
                        other => panic!("{other:?}"),
                    })
                };
                // (Its rows go down, so it turns to the right if this is more than nothing.)
                let [a, b, c] = order.map(|n| [n & 1, n >> 1].map(|n| n as i32));
                let front = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0;
                let at = |n: usize| (n as f32 + 0.5) / 4.0;
                let want = std::array::from_fn(|y| std::array::from_fn(|x| if front { 0.1 + 0.5 * at(x) + 0.25 * at(y) } else { 1.0 }));
                let got = draw(&rectangles, 0);
                assert!(near(got, want), "{values:?}, corners {order:?}: {got:?}, not {want:?}");
                for more in [256, 512] {
                    let (got, want) = (draw(&rectangles, more), draw(&triangles, more));
                    assert!(near(got, want), "{values:?}, corners {order:?} and {more}: {got:?}, not {want:?}");
                    assert_eq!(got.iter().flatten().any(|&d| d != 1.0), front, "{values:?}, corners {order:?} and {more}: {got:?}");
                }
            }
        }
        assert_eq!(complaints(&device), Vec::<String>::new());
    }

    /// What [`values::misfit`] says is what D3D12 says, on the card and in software; and what it takes gets the values it asks for, also
    /// where they lie in other places than they are taken from.
    #[test]
    fn values_are_matched_as_d3d12_matches_them() {
        // Handed on: A in row 1, B and C side by side in row 2, a whole number in row 3.
        const CORNER: &str = "struct V { float4 at : SV_Position; float4 a : A; float2 b : B; float2 c : C; nointerpolation uint id : ID; };
            V corner(uint n) { V v; v.at = float4(n == 2 ? 3 : -1, n == 1 ? -3 : 1, 0.5, 1); v.a = float4(0.1, 0.2, 0.3, 0.4); v.b = float2(0.5, 0.55); v.c = float2(0.6, 0.65); v.id = 7; return v; }";
        let vertex = format!("{CORNER} V main(uint n : SV_VertexID) {{ return corner(n); }}");
        let mesh = format!(
            "{CORNER} [outputtopology(\"triangle\")] [numthreads(1, 1, 1)] void main(out vertices V v[3], out indices uint3 t[1]) {{
                SetMeshOutputCounts(3, 1); t[0] = uint3(0, 1, 2); for (uint n = 0; n < 3; ++n) v[n] = corner(n); }}"
        );
        // What a pixel program takes, what it writes as the depth, and that depth behind the vertex and behind the mesh program. None: they
        // do not go together.
        const REFUSED: Option<f32> = None;
        let pixels = [
            ("float4 a : A", "a.y", Some(0.2), Some(0.2)),
            ("float4 a : A, float2 b : B, float2 c : C, nointerpolation uint id : ID", "c.y", Some(0.65), Some(0.65)),
            // Fewer components than are handed on.
            ("float2 a : A", "a.y", Some(0.2), REFUSED),
            ("float c : C", "c", REFUSED, REFUSED),
            // More.
            ("float4 a : A, float4 b : B", "b.y", REFUSED, REFUSED),
            // In another row; in another row and other columns.
            ("float2 b : B", "b.y", REFUSED, Some(0.55)),
            ("float2 c : C", "c.y", REFUSED, Some(0.65)),
            ("nointerpolation uint id : ID, float2 b : B", "id / 16.0 + b.x / 2", REFUSED, Some(0.6875)),
            // Of another kind: signed, or not as exact.
            ("float4 a : A, float2 b : B, float2 c : C, nointerpolation int id : ID", "id / 16.0", REFUSED, REFUSED),
            ("float4 a : A, min16float2 b : B", "b.y", REFUSED, REFUSED),
            // Not handed on, or only behind one of the two.
            ("float d : D", "d", REFUSED, REFUSED),
            ("uint layer : SV_RenderTargetArrayIndex", "layer + 0.5", REFUSED, REFUSED),
            ("uint triangle_ : SV_PrimitiveID", "triangle_ + 0.75", Some(0.75), REFUSED),
            ("bool front : SV_IsFrontFace", "front ? 0.25 : 0.75", Some(0.75), Some(0.75)),
            ("float3 place : SV_Barycentrics", "(place.x + place.y + place.z) / 2", Some(0.5), Some(0.5)),
        ];
        let sources = pixels.map(|(takes, value, ..)| format!("float main(float4 at : SV_Position, {takes}) : SV_Depth {{ return {value}; }}"));
        let (Some(card), Some(vertex), Some(mesh)) = (device(), compiled("vs_6_0", &vertex), compiled("ms_6_5", &mesh)) else { return };
        let mut programs = vec![(1, 1, 0, Data::of(VERTEX).written(), vertex), (2, 4, 0, Data::of(MESH).written(), mesh)];
        programs.extend(sources.iter().zip(10..).map(|(source, hash)| (hash, 2, 0, Data::of(PIXEL).written(), compiled("ps_6_1", source).unwrap())));
        let pack = Arc::new(pack("matched", &programs));
        for device in [card, software_device()] {
            let card = Card::new(device.clone());
            let idle = Pipelines::new(&device, pack.clone(), 0).unwrap();
            for (&(takes, _, behind_vertex, behind_mesh), hash) in pixels.iter().zip(10..) {
                let after = |vertex, mesh| Pipeline { compute: None, mesh, vertex, pixel: Some(hash), graphics: Some(depth_alone()) };
                for (p, want) in [(after(Some(1), None), behind_vertex), (after(None, Some(2)), behind_mesh)] {
                    let is_mesh = p.mesh.is_some();
                    let made = idle.get(&p, false);
                    let recipe = made.recipe.as_ref().unwrap();
                    let (Pixel::Of(pixel), first) = (&recipe.programs.pixel, &recipe.programs.first) else { panic!() };
                    let ours = values::misfit(&values::handed_on(&first.code).unwrap(), &values::taken(&pixel.code).unwrap(), is_mesh);
                    made.finish(recipe.make_of(&idle.shared.device, &first.code, Some(&pixel.code), None).map_err(String::from));
                    let it = format!("{takes}, behind {}: we say {ours:?}, D3D12 {:?}", if is_mesh { "a mesh program" } else { "a vertex program" }, made.failed());
                    assert_eq!((ours.is_none(), made.state().is_some()), (want.is_some(), want.is_some()), "{it}");
                    if let Some(want) = want {
                        let drawn = card.draw(&made, is_mesh, |from| panic!("{from:?}"));
                        assert!(drawn.iter().flatten().all(|d| (d - want).abs() < 1e-4), "{it}: {drawn:?}");
                    }
                }
            }
        }
    }

    /// The program we embed is signed, takes the position alone and at the row the finished programs hand it on.
    #[test]
    fn the_quad_masks_program_is_its_sources_signed_and_takes_the_position_alone() {
        assert!(QUAD_MASK_SHADER.starts_with(b"DXBC") && QUAD_MASK_SHADER[4..20].iter().any(|&b| b != 0), "compiled with dxil.dll beside dxc.exe");
        let taken = values::taken(QUAD_MASK_SHADER).unwrap();
        assert_eq!(taken.iter().map(ToString::to_string).collect::<Vec<_>>(), ["sv_position0 (row 0, xyzw)"]);
        assert_eq!(QUAD_MASK_BINDINGS.word_count(), 4);
        let Some(again) = compiled("ps_6_0", include_str!("../../shaders/quad_mask.hlsl")) else { return };
        // (Not its bytes: they differ from one release of the SDK's dxc to the next.)
        let again = values::taken(&again).unwrap();
        assert!(again == taken, "shaders/quad_mask.dxil is not this source's compile: make it again as its header says");
    }

    // -------------------------------------------------------------------
    // With the game's files and on the card.
    // -------------------------------------------------------------------

    fn kind(p: &Pipeline, quad: bool) -> String {
        let Some(g) = &p.graphics else { return "compute".to_owned() };
        let first = if p.mesh.is_some() { "mesh" } else { "vertex" };
        let shape = match g.topology {
            TOPOLOGY_RECTANGLES => ", rectangles",
            TOPOLOGY_QUADS => ", quads",
            _ => "",
        };
        format!("{first}{}{shape}{}", if p.pixel.is_some() { " with pixel" } else { " alone" }, if quad { ", quad mask" } else { "" })
    }

    /// Whether the programs fit each other only in joined forms.
    fn joined_only(pack: &Pack, p: &Pipeline) -> bool {
        let (Some(first), Some(pixel)) = (p.mesh.and_then(|h| pack.find(h, Stage::Mesh)), p.pixel.and_then(|h| pack.find(h, Stage::Pixel))) else { return false };
        values::misfit(&values::handed_on(&first.code).unwrap(), &values::taken(&pixel.code).unwrap(), true).is_some()
    }

    /// `why` without what differs from pipeline to pipeline: its hashes.
    fn class(why: &str) -> String {
        why.split(' ').map(|w| if w.trim_end_matches([':', ',']).len() == 16 && w.bytes().take(16).all(|b| b.is_ascii_hexdigit()) { "*" } else { w }).collect::<Vec<_>>().join(" ")
    }

    /// How a run over some of the game's pipelines went.
    #[derive(Default)]
    struct Went {
        /// By kind: made, not made.
        kinds: BTreeMap<String, [usize; 2]>,
        /// By reason: how many, and the first few as they were told.
        failed: BTreeMap<String, (usize, Vec<String>)>,
        /// What the debug layer said of those that were made.
        said: BTreeMap<String, usize>,
        /// Those made, each counted once.
        made: u64,
        milliseconds: f64,
        longest: f64,
    }

    impl Went {
        fn print(&self, began: Instant) {
            let [made, not] = [0, 1].map(|i| self.kinds.values().map(|k| k[i]).sum::<usize>());
            println!("{made} made and {not} not in {:.1?}; the threads were at it for {:.0} ms, {:.1} ms each, the slowest {:.0} ms", began.elapsed(), self.milliseconds, self.milliseconds / self.made.max(1) as f64, self.longest);
            self.kinds.iter().for_each(|(k, [made, not])| println!("  {k}: {made} made, {not} not"));
            for (class, (n, some)) in &self.failed {
                println!("not made, {n}: {class}\n    such as {}", some.join("\n    or      "));
            }
            self.said.iter().for_each(|(what, n)| println!("the debug layer on those made, {n}: {}", what.chars().take(260).collect::<String>()));
        }
    }

    fn watched() -> bool {
        std::env::var_os("HUSTLER_D3D_DEBUG").is_some()
    }

    /// Makes `these` on eight threads and adds how it went.
    fn make(device: &ID3D12Device, pack: &Arc<Pack>, these: &[(&Pipeline, bool)], went: &mut Went) {
        let most = Duration::from_secs(120);
        let pipelines = Pipelines::new(device, pack.clone(), 8).unwrap();
        let made: Vec<Arc<Made>> = these.iter().map(|(p, quad)| pipelines.prepare(p, *quad)).collect();
        for ((p, quad), made) in these.iter().zip(&made) {
            let is_made = made.wait(most).is_some();
            went.kinds.entry(kind(p, *quad)).or_default()[usize::from(!is_made)] += 1;
        }
        let stats = pipelines.stats();
        went.made += stats.made;
        went.milliseconds += stats.milliseconds;
        went.longest = went.longest.max(stats.longest_milliseconds);
        complaints(device).into_iter().for_each(|s| *went.said.entry(s).or_default() += 1);
        // (The debug layer does not say of whom it speaks: what the card refused is made once more, each alone.)
        let again = Pipelines::new(device, pack.clone(), 1).unwrap();
        for ((p, quad), made) in these.iter().zip(&made).filter(|m| m.1.state().is_none()) {
            let mut why = made.failed().unwrap_or("not made in two minutes").to_owned();
            if watched() && why.contains("the card refuses it") {
                again.get(p, *quad).wait(most);
                complaints(device).iter().for_each(|s| why = format!("{why} | {s}"));
            }
            let e = went.failed.entry(class(&why)).or_default();
            e.0 += 1;
            if e.1.len() < 4 {
                e.1.push(why);
            }
        }
    }

    /// The device a run is on: the card, or Windows' own in software (`HUSTLER_WARP`, 1 or 0, against what the run takes by itself).
    ///
    /// What makes a pipeline right or wrong (its root signature, its programs, how they fit, its state) D3D12 checks by itself before the
    /// driver sees it, so the software device tells it as well, in a twentieth of the time. And it leaves nothing on the disk: the driver
    /// keeps every pipeline it makes, some 80 KB each, which for all of the game's are many gigabytes nobody reads again. What it cannot
    /// make are the 1,230 compute programs that want waves of 32: it has waves of 4.
    fn chosen_device(software: bool) -> ID3D12Device {
        // (Also for the software device: it turns the debug layer on where that is asked for.)
        let device = device().expect("a D3D12 device");
        let software = std::env::var("HUSTLER_WARP").map_or(software, |v| v != "0");
        let device = if software { software_device() } else { device };
        // SAFETY: plain questions.
        let on = unsafe { factory().EnumAdapterByLuid::<IDXGIAdapter1>(device.GetAdapterLuid()).unwrap().GetDesc1().unwrap() };
        println!("on {}", String::from_utf16_lossy(&on.Description).trim_end_matches('\0'));
        device
    }

    fn factory() -> IDXGIFactory4 {
        // SAFETY: a plain creation.
        unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }.unwrap()
    }

    fn software_device() -> ID3D12Device {
        let mut made: Option<ID3D12Device> = None;
        // SAFETY: plain creations.
        unsafe { D3D12CreateDevice(&factory().EnumWarpAdapter::<IDXGIAdapter1>().unwrap(), windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0, &mut made) }.unwrap();
        made.unwrap()
    }

    /// The pairs that do not fit as they are, given to D3D12 all the same: it takes none of them. So our own look at the values refuses
    /// nothing that would have worked, and the software device does tell a wrong pipeline from a right one.
    #[test]
    #[ignore = "needs the pack and the list of the game's pipelines"]
    fn what_does_not_fit_d3d12_refuses_too() {
        let device = chosen_device(true);
        let pack = Arc::new(Pack::open(&real()).unwrap());
        let pipelines = Pipelines::new(&device, pack.clone(), 0).unwrap();
        let (mut asked, mut taken) = (std::collections::BTreeSet::new(), Vec::new());
        for p in created::pipelines(Path::new(created::REAL)).unwrap() {
            if asked.contains(&(p.mesh, p.pixel)) || !joined_only(&pack, &p) {
                continue;
            }
            asked.insert((p.mesh, p.pixel));
            for (quad, stage) in [(false, Stage::Pixel), (true, Stage::Quad)] {
                let made = pipelines.get(&p, quad);
                let recipe = made.recipe.as_ref().unwrap();
                let (first, pixel) = (pack.find(p.mesh.unwrap(), Stage::Mesh).unwrap(), pack.find(p.pixel.unwrap(), stage).unwrap());
                if recipe.make_of(&pipelines.shared.device, &first.code, Some(&pixel.code), None).is_ok() {
                    taken.push(recipe.programs.to_string());
                }
            }
        }
        println!("{} pairs, of which D3D12 takes {}: {taken:?}", asked.len(), taken.len());
        assert!(!asked.is_empty() && taken.is_empty());
    }

    /// (c) Some of each kind of the game's pipelines, one of each set of targets and blending, and every pair of programs that is joined.
    #[test]
    #[ignore = "needs the pack and the list of the game's pipelines; about a minute of the card"]
    fn a_sample_of_the_games_pipelines_is_made() {
        const OF_EACH_KIND: usize = 24;
        let device = chosen_device(false);
        let pack = Arc::new(Pack::open(&real()).unwrap());
        let all = created::pipelines(Path::new(created::REAL)).unwrap();
        let has = |p: &&Pipeline| Programs::of(&pack, p, false).is_ok();
        let mut kinds: BTreeMap<String, Vec<(&Pipeline, bool)>> = BTreeMap::new();
        let mut sample: Vec<(&Pipeline, bool)> = Vec::new();
        let (mut states, mut pairs) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
        for p in all.iter().filter(has) {
            for quad in [false, true] {
                if !(quad && p.compute.is_some()) {
                    kinds.entry(kind(p, quad)).or_default().push((p, quad));
                }
            }
            let Some(g) = &p.graphics else { continue };
            // (Words of a key: with the programs and what is not looked at here taken out of it.)
            let mut state = state();
            (state.blend, state.targets, state.depth_format, state.depth.DepthBoundsTestEnable) = (g.blend, g.targets, g.depth_format, g.depth.DepthBoundsTestEnable);
            if states.insert(key(&described(0, None, state), false)) {
                sample.push((p, false));
            }
            if !pairs.contains(&(p.mesh, p.pixel)) && joined_only(&pack, p) {
                pairs.insert((p.mesh, p.pixel));
                sample.extend([(p, false), (p, true)]);
            }
        }
        println!("{} sets of targets and blending, {} pairs that do not fit as they are", states.len(), pairs.len());
        for of in kinds.values() {
            sample.extend((0..OF_EACH_KIND.min(of.len())).map(|n| of[n * of.len() / OF_EACH_KIND.min(of.len())]));
        }
        let (began, mut went) = (Instant::now(), Went::default());
        make(&device, &pack, &sample, &mut went);
        went.print(began);
    }

    /// Every program of the pack that traces rays, on the card (the software device traces none).
    #[test]
    #[ignore = "needs a pack with programs that trace rays (`HUSTLER_TEST_PACK`)"]
    fn the_programs_that_trace_rays_are_made() {
        let device = chosen_device(false);
        let pack = Arc::new(Pack::open(&real()).unwrap());
        let of = |hash| Pipeline { compute: Some(hash), mesh: None, vertex: None, pixel: None, graphics: None };
        let all: Vec<Pipeline> = pack.programs().filter(|&(hash, stage)| stage == Stage::Compute && pack.find(hash, stage).is_some_and(|p| !p.bindings.structures.is_empty())).map(|(hash, _)| of(hash)).collect();
        let these: Vec<(&Pipeline, bool)> = all.iter().map(|p| (p, false)).collect();
        println!("{} programs trace rays", these.len());
        let (began, mut went) = (Instant::now(), Went::default());
        make(&device, &pack, &these, &mut went);
        went.print(began);
        assert!(!these.is_empty());
    }

    /// Every pipeline whose pixel program takes the player's HDR settings, on the card
    /// (Sandwich 165078c). Adapted: this tree's `Programs` has no `code()` stage check, so a
    /// vertex program "fits" the blit by `Programs::of` alone.
    #[test]
    #[ignore = "needs a pack (`HUSTLER_TEST_PACK`), with its list of pipelines beside it"]
    fn the_programs_that_make_the_hdr_picture_are_made() {
        let device = chosen_device(false);
        let pack = Arc::new(Pack::open(&real()).unwrap());
        let takes = |hash: u64| {
            pack.find(hash, Stage::Pixel)
                .is_some_and(|p| p.bindings.reno4 || p.bindings.words.iter().any(|w| w.1 == Source::Other(super::super::hdr::FIRST)))
        };
        let all = created::pipelines(&real().with_extension("pipelines")).unwrap();
        let of: Vec<_> = all.iter().filter(|p| p.pixel.is_some_and(takes)).collect();
        let programs: std::collections::BTreeSet<_> = of.iter().filter_map(|p| p.pixel).collect();
        println!("{} pipelines of {} programs", of.len(), programs.len());
        // What brings the picture to the screen's curve: the game only makes it in HDR, so no list has it yet.
        const LAST: u64 = 0x76cf_2130_6691_cd0c;
        assert!(takes(LAST));
        let with = |p: &Pipeline| Pipeline { pixel: Some(LAST), ..p.clone() };
        let fits = |p: &Pipeline| Programs::of(&pack, p, false).is_ok();
        let last = all.iter().filter(|p| p.vertex.is_some() && p.pixel.is_some()).map(with).find(fits).expect("a vertex program for the last one");
        let these: Vec<(&Pipeline, bool)> = of.iter().copied().chain([&last]).map(|p| (p, false)).collect();
        let (began, mut went) = (Instant::now(), Went::default());
        make(&device, &pack, &these, &mut went);
        went.print(began);
        assert!(!these.is_empty());
    }

    /// (d) All of the game's pipelines, on the software device. `HUSTLER_PART=2/10`: the second tenth; `HUSTLER_QUAD=1`: with the quad
    /// mask; `HUSTLER_KIND=compute`: those of kinds that begin so; `HUSTLER_EACH=programs`: one of each set of programs, `=states`: one of
    /// each graphics state with each set of targets a pixel program writes.
    ///
    /// The software device is not for everything. For some programs it needs half a minute and seven gigabytes, most of those mesh programs, and
    /// it goes on with its work behind the pipelines' making, so that a long run fills the memory: run it in parts. For the mesh programs the
    /// card is the better one (`HUSTLER_WARP=0`), first each set of programs and then each state: what D3D12 looks at is how the programs fit
    /// their signature and each other, the state in itself, and the state against what the pixel program writes. (The driver keeps some
    /// 130 KB on the disk for each new set of programs.)
    #[test]
    #[ignore = "needs the pack and the list of the game's pipelines; minutes of all processors"]
    fn every_pipeline_of_the_game_is_made() {
        // (So many at a time: a state takes memory for as long as it is kept.)
        const AT_A_TIME: usize = 500;
        let asked = |name: &str| std::env::var(name).unwrap_or_default();
        let (quad, wanted, each) = (!asked("HUSTLER_QUAD").is_empty(), asked("HUSTLER_KIND"), asked("HUSTLER_EACH"));
        let (part, of) = asked("HUSTLER_PART").split_once('/').map_or((1, 1), |(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap()));
        let device = chosen_device(true);
        let pack = Arc::new(Pack::open(&real()).unwrap());
        let all = created::pipelines(Path::new(created::REAL)).unwrap();
        let mut alike: BTreeMap<Vec<u8>, Vec<&Pipeline>> = BTreeMap::new();
        for (n, p) in all.iter().enumerate().filter(|(_, p)| !(quad && p.compute.is_some()) && kind(p, quad).starts_with(&wanted)) {
            let by = match &*each {
                "programs" => key(&Pipeline { graphics: None, ..p.clone() }, quad),
                "states" => {
                    let written = p.pixel.and_then(|h| pack.find(h, Stage::Pixel)).map(|p| values::handed_on(&p.code).unwrap());
                    let state = key(&Pipeline { compute: None, mesh: None, vertex: None, pixel: None, graphics: p.graphics.clone() }, quad);
                    [state, format!("{written:?} {}", p.mesh.is_some()).into_bytes()].concat()
                }
                _ => n.to_be_bytes().to_vec(),
            };
            alike.entry(by).or_default().push(p);
        }
        // Of those alike another one each time, so that of the rest (their states, their programs) all kinds get their turn.
        let chosen: Vec<(&Pipeline, bool)> = alike.values().enumerate().map(|(n, of)| (of[n % of.len()], quad)).collect();
        let these: Vec<(&Pipeline, bool)> = chosen.iter().skip(part - 1).step_by(of).copied().collect();
        println!("part {part} of {of}: {} of {} pipelines", these.len(), chosen.len());
        let (began, mut went) = (Instant::now(), Went::default());
        for some in these.chunks(AT_A_TIME) {
            make(&device, &pack, some, &mut went);
        }
        went.print(began);
    }

    #[test]
    fn what_is_made_once_outwaits_a_slow_driver_and_no_dead_one() {
        let ms = Duration::from_millis;
        let plan = || {
            Arc::new(Plan {
                slot_entries: Vec::new(),
                slot_index: Default::default(),
                writes_any: false,
                named: true,
                system: None,
                reno4: None,
                stages: Vec::new(),
                dwords: 0,
            })
        };
        let made = || Made::new(plan(), None, Rectangles::No, None, 0);
        let took = |of: &Made| {
            let began = Instant::now();
            assert!(!of.wait_once(ms(20)));
            began.elapsed()
        };
        assert!(took(&made()) < ms(900), "nobody has begun it");
        let begun = || {
            let of = made();
            of.asked.store(NOW, Ordering::Release);
            assert!(of.begin());
            of
        };
        let slow = begun();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(ms(400));
                slow.finish(Err("refused".into()));
            });
            assert!(slow.wait(ms(20)).is_none() && slow.failed().is_none(), "any other draw is left out by now");
            assert!(took(&slow) >= ms(200), "it waits for the driver's answer");
        });
        assert_eq!(slow.failed(), Some("refused"));
        let long = STUCK.as_millis() as u64 + 1000;
        let stuck = begun();
        stuck.since.store(clock().saturating_sub(long), Ordering::Release);
        assert!(took(&stuck) < ms(900));
    }
}
