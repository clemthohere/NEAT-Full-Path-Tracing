//! Every view the game's programs can ask for, by the number they ask with (`docs/PC_RENDER.md`, "Views").
//!
//! The engine keeps its persistent views in one heap and names a view by its place there; the finished programs index the card's heap
//! with the same number. So slot `n` here is record `n` there, written when the engine writes the record ([`Views::record`], from the one
//! function every creator ends in). Behind the title's slots lie ours: the arena as one raw view, the four views every signature has
//! (tables, shifts, a null, strides), and a ring for the views of one draw ([`Blocks`]).
//!
//! Two heaps hold the same slots: the one programs see and a plain one that runs of views are copied from (reading the seen one is slow).
//!
//! A program gets its views by a table of **words**, one for each entry: the slot's number, for a raw view with its shift, or the short
//! address of constants. The engine's ready tables are runs of its persistent records, so the words of all of those, in their order, are
//! those tables' words already ([`Views::table`]): nothing is copied for them, and a record written anew is right in every table.
//!
//! What the engine puts into a ready table is as a rule a copy of another persistent record, once a frame each. The place in the table has
//! no view of its own then: its words name the other's ([`Views::entry`], [`Places`]). A persistent view itself is always in the slot with its
//! place's number, for programs that find that number in the game's data.
//!
//! A texture of the game's files can take milliseconds to be there: its slot holds nothing until it is. All of them are ours ([`Files`], which
//! tells the slots when something has come, [`Shows`]): those the engine streams, those it loads with a resource, and those it writes itself into
//! memory of its own. A texture the game draws or computes is made when it first does ([`Textures::of`]): its slots hold nothing until then
//! ([`Views::born`]).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use super::decode::{self, BufferView, Form, Why};
#[cfg(test)]
use super::ends::FRAMES;
use super::ends::kept;
use super::fast::Map;
use super::files::{self, FileTexture, Files, Seen, Shows};
use super::micromaps_bake::RECORD;
use super::places::Places;
use super::records::{self, SHAPES, Says, Shapes, Words};
use super::resources::{self, Hears, Name, What};
use super::samplers::{self, Samplers};
use super::slow::{self, On};
use super::space::{Space, Wants};
use super::textures::{self, Shape, Tex, Textures, as_desc};
use crate::d3d::err;
use crate::system::pieces;
use crate::title::get;

#[path = "fade.rs"]
pub(super) mod fade;

/// Slots of the title's records (`view_heap_layout.hlsli`: the numbers are built into the programs).
pub(crate) const TITLE: u32 = 606_782;
/// Beside the length of a buffer view: it is one for writing.
const UNORDERED: u32 = 1 << 31;
/// A view of nothing.
pub(crate) const NULL: u32 = 606_782;
/// The first 2 GiB of the title's space as one raw view: the arena, whose pieces are named by their address in the table's word.
pub(crate) const ARENA: u32 = 606_783;
/// t252..t255 of every root signature.
pub(crate) const SYSTEM: u32 = 606_784;
/// Among them a buffer of nothing: [`NULL`] is a picture's, and the card finds an address in whatever is read as a buffer's bytes.
pub(crate) const NO_BYTES: u32 = SYSTEM + 2;
/// What path traced light tells the engine's rays to its lamps (`shaders/replace/raw/taken_lamps.hlsli`), raw; behind it the same for writing. The
/// buffer is there from the start, and full of nothing as long as the light is the engine's.
pub(super) const TOLD: u32 = SYSTEM + 4;
pub(super) const TOLD_OPEN: u32 = TOLD + 1;
pub(super) const TOLD_BYTES: u32 = 1 << 20;
const RING: u32 = SYSTEM + 6;
pub(crate) const SLOTS: u32 = 1_000_000;
/// Views a recorder takes at a time.
pub(crate) const BLOCK: u32 = 256;
/// Bytes the arena's view shows.
pub(crate) const ARENA_BYTES: u64 = 0x7fff_0000;
/// Entries of the shift and stride lists.
const LISTED: u32 = 1 << 21;
/// Samplers of the title's heap.
pub(crate) const SAMPLERS: u32 = 128;
/// Samplers of ours: programs name them by number too, some with a number of up to eleven bits.
const SAMPLER_SLOTS: u32 = 2048;
/// The same for a block of the ring. (The engine lets the card fall two frames behind at most: it has its ready tables twice.)
const RING_FRAMES: usize = 4;
/// Frames in which every persistent slot is looked at once ([`Views::look_through`]).
const ROUND: u32 = 1024;
/// How long after a buffer's views the engine has said that it made the buffer.
const ANNOUNCED: Duration = Duration::from_micros(200);
/// The bytes of the persistent records' words at the beginning of the tables' buffer: once plain, once with the shifts of raw views.
pub(crate) const WORDS: u64 = (2 * 4 * TITLE as u64).next_multiple_of(65536);
/// A word with this bit names bytes: the rest is a short address divided by 16.
pub(crate) const BYTES: u32 = 1 << 31;

/// The word that names constants or raw bytes at a short address.
#[inline]
pub(crate) fn short_word(short: u64) -> u32 {
    BYTES | (short / 16) as u32
}

/// The unsigned format with the layout of a 16-bit float or signed one.
fn unsigned_twin(format: u32) -> Option<u32> {
    match format {
        10 | 14 => Some(12),
        34 | 38 => Some(36),
        54 | 59 => Some(57),
        _ => None,
    }
}

/// A buffer of ours the processor writes in place.
pub(crate) struct Mapped {
    pub(crate) resource: ID3D12Resource,
    pub(crate) va: u64,
    pub(crate) cpu: usize,
    pub(crate) bytes: u64,
    /// Its address in the title's space, below [`super::space::SHORT`] (0: it has none).
    pub(crate) short: u64,
}

impl Mapped {
    #[track_caller]
    pub(crate) fn new(device: &ID3D12Device, bytes: u64) -> Result<Mapped, String> {
        let whose = std::panic::Location::caller();
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_GPU_UPLOAD, ..Default::default() };
        let mut r: Option<ID3D12Resource> = None;
        // SAFETY: a plain creation, mapped for good.
        unsafe {
            device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut r).map_err(err("a mapped buffer"))?;
            let resource = r.ok_or("no buffer")?;
            super::residency_priority::keep(device, &resource, desc.Width);
            let mut cpu = std::ptr::null_mut();
            resource.Map(0, None, Some(&mut cpu)).map_err(err("its mapping"))?;
            super::crash::lies(resource.GetGPUVirtualAddress(), bytes, whose);
            Ok(Mapped { va: resource.GetGPUVirtualAddress(), cpu: cpu as usize, resource, bytes, short: 0 })
        }
    }

    #[inline]
    pub(crate) fn put(&self, entry: u32, word: u32) {
        debug_assert!(u64::from(entry) * 4 < self.bytes);
        // SAFETY: inside the mapping, which lives as long as we do.
        unsafe { (self.cpu as *mut u32).add(entry as usize).write_volatile(word) }
    }
}

// SAFETY: the resource is free-threaded, the rest numbers.
unsafe impl Send for Mapped {}
// SAFETY: as above.
unsafe impl Sync for Mapped {}

/// A heap by its numbers.
struct Heap {
    heap: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: usize,
}

impl Heap {
    fn new(device: &ID3D12Device, kind: D3D12_DESCRIPTOR_HEAP_TYPE, count: u32, seen: bool) -> Result<Heap, String> {
        let flags = if seen { D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE } else { D3D12_DESCRIPTOR_HEAP_FLAG_NONE };
        // SAFETY: plain creations and queries.
        unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: count, Flags: flags, NodeMask: 0 })
                .map_err(err("a descriptor heap"))?;
            let gpu = if seen { heap.GetGPUDescriptorHandleForHeapStart().ptr } else { 0 };
            Ok(Heap { cpu: heap.GetCPUDescriptorHandleForHeapStart().ptr, gpu, step: device.GetDescriptorHandleIncrementSize(kind) as usize, heap })
        }
    }
    #[inline]
    fn at(&self, slot: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.cpu + slot as usize * self.step }
    }
    #[inline]
    fn card(&self, slot: u32) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.gpu + u64::from(slot) * self.step as u64 }
    }
}

// SAFETY: descriptor heaps are free-threaded; writes to one slot at a time are the caller's to order.
unsafe impl Send for Heap {}
// SAFETY: as above.
unsafe impl Sync for Heap {}

/// Blocks of something used round and round, each for some frames.
pub(crate) struct Blocks {
    count: u64,
    next: AtomicU64,
    /// Blocks before this one are free again.
    done: AtomicU64,
    /// Where each of the last frames ended.
    ends: Mutex<VecDeque<u64>>,
    /// Blocks handed out though a list may still read them.
    pub(crate) over: AtomicU64,
    pub(crate) most: AtomicU64,
}

impl Blocks {
    pub(crate) fn new(count: u64) -> Blocks {
        Blocks {
            count,
            next: AtomicU64::new(0),
            done: AtomicU64::new(0),
            ends: Mutex::new(VecDeque::new()),
            over: AtomicU64::new(0),
            most: AtomicU64::new(0),
        }
    }
    pub(crate) fn take(&self) -> u64 {
        let n = self.next.fetch_add(1, Relaxed);
        if n - self.done.load(Relaxed) >= self.count {
            self.over.fetch_add(1, Relaxed);
        }
        n % self.count
    }
    /// The block that is taken next, and how many from there on no list has any more.
    fn free(&self) -> (u64, u64) {
        let (next, done) = (self.next.load(Relaxed), self.done.load(Relaxed));
        (next, (done + self.count).saturating_sub(next))
    }
    pub(crate) fn frame(&self) {
        let mut ends = self.ends.lock().unwrap_or_else(|e| e.into_inner());
        let next = self.next.load(Relaxed);
        self.most.fetch_max(next - ends.back().copied().unwrap_or(0), Relaxed);
        ends.push_back(next);
        if ends.len() > RING_FRAMES {
            self.done.store(ends.pop_front().unwrap_or(0), Relaxed);
        }
    }
}

/// Copies of constants that lie where the programs cannot name them, each as long as a slot shows it.
struct Copies {
    memory: Mapped,
    /// Places that are free, by size (256 bytes and its doubles), and where nothing was ever put.
    free: [Vec<u64>; 9],
    next: u64,
    /// The copy a slot shows: its size and its place.
    of: HashMap<u32, (usize, u64)>,
    /// Copies no slot shows any more, and since when.
    old: VecDeque<(u64, usize, u64)>,
}

/// Bytes for all of them.
const COPIES: u64 = 32 << 20;

impl Copies {
    /// A place for `size` bytes that `slot` shows from now on.
    fn place(&mut self, slot: u32, size: u32, frame: u64) -> Option<u64> {
        let class = (size.next_power_of_two().max(256) / 256).trailing_zeros() as usize;
        let at = match self.free.get_mut(class)?.pop() {
            Some(at) => at,
            None if self.next + (256 << class) <= self.memory.bytes => {
                self.next += 256 << class;
                self.next - (256 << class)
            }
            None => return None,
        };
        if let Some((class, at)) = self.of.insert(slot, (class, at)) {
            self.old.push_back((frame, class, at));
        }
        Some(at)
    }

    /// The copy `slot` showed is no longer used, and its block returns to `free` once no list reads it.
    fn release(&mut self, slot: u32, frame: u64) {
        if let Some((class, at)) = self.of.remove(&slot) {
            self.old.push_back((frame, class, at));
        }
    }

    fn frame(&mut self, now: u64) {
        while self.old.front().is_some_and(|(since, ..)| since + kept() <= now) {
            let (_, class, at) = self.old.pop_front().expect("just seen");
            self.free[class].push(at);
        }
    }
}

/// What a slot's view shows, alive as long as the slot says so.
#[derive(Clone)]
enum Keep {
    Ours(Arc<Tex>),
    File(FileTexture, Option<fade::Levels>),
}

/// How long work that is done only once waits for a texture whose bytes are on their way ([`Views::bring`]).
const BRING: Duration = Duration::from_millis(50);

/// What a slot waits for ([`Views::waits`]): a texture of the files is on its way to it, that is worth waiting for (nobody has in vain), and it is one
/// the title writes itself. Above these the slot counts what came to it.
const COMING: u8 = 1;
const WORTH: u8 = 2;
const WRITTEN: u8 = 4;
const CAME: u8 = 8;
const COUNTED: u8 = u8::MAX / CAME + 1;

/// A slot that shows a texture of the files' kind.
/// A view of a texture of ours nothing was done with yet: the slot shows nothing, in its turn `turn`.
struct Unborn {
    slot: u32,
    turn: u32,
    /// What the view was asked for with ([`Views::own`]).
    shape: [u32; 14],
    words: Option<[u32; 10]>,
    unordered: bool,
}

struct Shown {
    /// Its object, or its address where the view has no object.
    what: u64,
    says: Says,
    turn: u32,
}

/// Beside a texture's address in [`Views::stands_in`] (an interface lies on 8 bytes at least): the slot was seen to keep that very texture. Whoever writes
/// the slot's view writes the address without it, and whoever changes what the slot keeps takes it away under the same lock it is set under.
/// Ported from Tequila v1.1.0 (`recompdev/tequila`, `149c990d`, GPL-3.0-or-later).
const SEEN_KEPT: usize = 1;

/// Whether a slot where this stands has to be looked at: it shows a texture, and its view or what it keeps has changed since it was found right.
#[inline]
fn unsure(stands: usize) -> bool {
    // (Not two branches: slots with a texture and without lie side by side in no order.)
    (stands != 0) & (stands & SEEN_KEPT == 0)
}

/// Per-thread cache-line-padded counters for hot persistent view writes (after EngineHook `enginehook-telemetry/src/counter.rs`
/// and Tequila v1.1.0 `149c990d`, GPL-3.0-or-later).
#[repr(align(64))]
#[derive(Default)]
struct ReadyWrites {
    entries: AtomicU64,
    same: AtomicU64,
    records: AtomicU64,
    buffers: AtomicU64,
    constants: AtomicU64,
}
const _: () = assert!(size_of::<ReadyWrites>() == 64);

const WRITERS: usize = 32;

/// The first [`WRITERS`] threads have one cache line each, all others share the second bank.
struct Lines([ReadyWrites; 2 * WRITERS]);

impl Default for Lines {
    fn default() -> Self {
        Self(std::array::from_fn(|_| ReadyWrites::default()))
    }
}

/// The line of [`Counts::ready`] that this thread counts in: below [`WRITERS`] it is the only writer.
#[inline]
fn own_line() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    thread_local!(static LINE: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) });
    LINE.with(|line| {
        if line.get() == usize::MAX {
            let n = NEXT.fetch_add(1, Relaxed);
            line.set(if n < WRITERS { n } else { WRITERS + n % WRITERS });
        }
        line.get()
    })
}

#[derive(Default)]
pub(crate) struct Counts {
    /// Slots with a texture that were emptied because their place borrows another's, and those found showing one they did not keep.
    vacated: AtomicU64,
    stale: AtomicU64,
    pub(crate) records: AtomicU64,
    buffers: AtomicU64,
    constants: AtomicU64,
    ours: AtomicU64,
    files: AtomicU64,
    files_shown: AtomicU64,
    /// Views of textures of the files that have no memory yet. (The engine writes them anew when they do.)
    empty: AtomicU64,
    /// Waited for, for work that may be done only once ([`Views::bring`]): came, did not, microseconds in all, the longest.
    brought: AtomicU64,
    without: AtomicU64,
    bringing: AtomicU64,
    bringing_most: AtomicU64,
    samplers: AtomicU64,
    /// Records past the title's slots, and the highest number seen.
    beyond: AtomicU64,
    highest: AtomicU64,
    /// Typed views that begin between two texels of the buffer they lie in.
    between: AtomicU64,
    /// Views of one draw, and those of memory nobody had said a buffer lies in.
    transient: AtomicU64,
    loose: AtomicU64,
    /// Views written again because their buffer got other memory ([`Views::moved`]).
    moved: AtomicU64,
    /// Constants without a short address: programs that take them for raw bytes read nothing.
    long: AtomicU64,
    /// Constants that begin between two multiples of 256 bytes.
    off: AtomicU64,
    /// Places of ready tables the engine wrote, and those of them that hold a copy of another place's record.
    entries: AtomicU64,
    same: AtomicU64,
    ready: Lines,
    /// Places that borrowed a view and got their own because the other place was written anew.
    given: AtomicU64,
    /// Textures of ours nobody held any more but a place that was given back, and their bytes.
    ended: AtomicU64,
    ended_bytes: AtomicU64,
    /// Records the emulation wrote because ours have no room for what the title said.
    no_room: AtomicU64,
    /// Constants copied to where programs can name them, and their bytes.
    copied: AtomicU64,
    copied_bytes: AtomicU64,
    /// How often a place began to show a structure for rays.
    structures: AtomicU64,
    /// Transient buffer SRV draws reused from the recorder's per-list 4-way cache (`DrawViews`).
    reused: AtomicU64,
}

impl Counts {
    /// Counts one more on this thread's own line. Where nobody else writes there, it takes no locked instruction: behind the writes to the heap the
    /// programs see, such a one waits until they are out. (After EngineHook `enginehook-telemetry/src/counter.rs`, GPL-3.0-or-later.)
    #[inline]
    fn one(&self, each: impl FnOnce(&ReadyWrites) -> &AtomicU64) {
        let line = own_line();
        let count = each(&self.ready.0[line]);
        if line < WRITERS {
            count.store(count.load(Relaxed) + 1, Relaxed);
        } else {
            count.fetch_add(1, Relaxed);
        }
    }

    /// What all writers counted of one kind, and what was counted for all of them at once.
    fn all(&self, together: &AtomicU64, each: impl Fn(&ReadyWrites) -> &AtomicU64) -> u64 {
        together.load(Relaxed) + self.ready.0.iter().map(|w| each(w).load(Relaxed)).sum::<u64>()
    }
}

/// `LARP_PC_VIEWS_V2=0` falls back to the 2-way cache layout (`ReadSet`).
fn views_v2_word(raw: Option<&str>) -> bool {
    !raw.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

fn sweep_opt_word(raw: Option<&str>) -> bool {
    views_v2_word(raw)
}

fn views_v2() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| views_v2_word(std::env::var("LARP_PC_VIEWS_V2").ok().as_deref()))
}

/// `LARP_PC_VIEWS_TEX_OPT=0`: restores checking every textured slot at frame end and shared atomic counters on persistent view writes.
/// Ported from Tequila v1.1.0 (`recompdev/tequila`, `149c990d`, GPL-3.0-or-later).
fn tex_opt() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| views_v2_word(std::env::var("LARP_PC_VIEWS_TEX_OPT").ok().as_deref()))
}

/// Key for a decoded transient buffer SRV within one command list (Tequila v1.0.0 @ 6c821b9,
/// adapted from VK v0.9.2 `FedTableSrvCache` and LarpSandwich Native by MochaMishu, GPL-3.0-or-later).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct ReadKey {
    address: u64,
    count: u32,
    stride: u32,
    shift: u32,
    format: u16,
    _pad: u16,
}

impl ReadKey {
    #[inline]
    fn of(v: &BufferView) -> Self {
        let format = match v.form {
            Form::Raw => 0,
            Form::Typed { format, .. } => format as u16,
        };
        Self { address: v.address, count: v.count, stride: v.stride, shift: v.shift, format, _pad: 0 }
    }

    #[inline]
    fn index(self, four_way: bool) -> usize {
        let start = if four_way { self.address ^ u64::from(self.shift) } else { self.address };
        let base = (start.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 58) as usize;
        base ^ (self.count.wrapping_mul(0x9e37_79b9) >> 26) as usize
    }
}

/// Both ways fit in a single cache line. A decoded view always has a nonzero count, so default cannot match.
#[repr(align(64))]
#[derive(Clone, Copy, Default)]
struct ReadSet([(ReadKey, u32); 2]);
const _: () = assert!(size_of::<ReadSet>() == 64);

/// Compact 16-byte entry so 4 ways fit in one 64-byte cache line.
/// Raw views start on 16 bytes so low 4 bits hold `shift`; bit 47 separates typed from raw.
#[derive(Clone, Copy, Default)]
struct ReadSlot {
    start: u64,
    count: u32,
    slot: u32,
}

impl ReadSlot {
    #[inline]
    fn start(key: ReadKey) -> u64 {
        const TYPED: u64 = super::space::SPAN;
        const _: () = assert!(TYPED == 1 << 47);
        debug_assert!(key.address < TYPED);
        if key.format == 0 {
            debug_assert!(key.address & 15 == 0 && key.shift < 16 && key.stride <= u32::from(u16::MAX));
            key.address | u64::from(key.shift) | u64::from(key.stride) << 48
        } else {
            key.address | TYPED | u64::from(key.format) << 48
        }
    }
}

#[repr(align(64))]
#[derive(Clone, Copy, Default)]
struct FourReads([ReadSlot; 4]);
const _: () = assert!(size_of::<FourReads>() == 64);

/// Both layouts use one 4 KiB allocation per recorder. `valid` invalidates all ways at a list boundary
/// without clearing the 4 KiB backing storage.
enum Recent {
    Two(Box<[ReadSet; 64]>),
    Four(Box<[FourReads; 64]>),
}

impl Recent {
    #[inline]
    fn find(&self, index: usize, key: ReadKey) -> Option<u32> {
        match self {
            Self::Two(sets) => sets[index].0.iter().find(|p| p.0 == key).map(|p| p.1),
            Self::Four(sets) => {
                let start = ReadSlot::start(key);
                sets[index].0.iter().find(|p| p.start == start && p.count == key.count).map(|p| p.slot)
            }
        }
    }

    #[inline]
    fn insert(&mut self, index: usize, key: ReadKey, slot: u32, keep: bool) {
        match self {
            Self::Two(sets) => {
                let bucket = &mut sets[index].0;
                bucket[1] = if keep { bucket[0] } else { Default::default() };
                bucket[0] = (key, slot);
            }
            Self::Four(sets) => {
                let bucket = &mut sets[index].0;
                if keep {
                    bucket.copy_within(..3, 1);
                } else {
                    bucket[1..].fill(ReadSlot::default());
                }
                bucket[0] = ReadSlot { start: ReadSlot::start(key), count: key.count, slot };
            }
        }
    }
}

/// Per-recorder transient ring cursor + 4-way cache-line buffer SRV cache.
/// Within a command list an ordinary buffer SRV in one of the recorder's ring blocks is immutable in both heaps.
pub(super) struct DrawViews {
    block: u64,
    used: u32,
    valid: u64,
    recent: Recent,
    written: u64,
    reused: u64,
}

impl DrawViews {
    pub(super) fn new() -> Self {
        Self::with_cache(views_v2())
    }

    fn with_cache(v2: bool) -> Self {
        let recent = if v2 {
            Recent::Four(Box::new([FourReads::default(); 64]))
        } else {
            Recent::Two(Box::new([ReadSet::default(); 64]))
        };
        Self { block: 0, used: BLOCK, valid: 0, recent, written: 0, reused: 0 }
    }

    pub(super) fn begin(&mut self, new_frame: bool) {
        self.valid = 0;
        if new_frame {
            self.used = BLOCK;
        }
    }

    #[inline]
    pub(super) fn take(&mut self, views: &Views, count: u32) -> u32 {
        debug_assert!(count <= BLOCK);
        if self.used + count > BLOCK {
            (self.block, self.used) = (views.blocks.take(), 0);
        }
        let slot = Views::ring_slot(self.block, self.used);
        self.used += count;
        slot
    }

    pub(super) fn report(&mut self, views: &Views) {
        if self.written != 0 {
            let count = std::mem::take(&mut self.written);
            views.counts.transient.fetch_add(count, Relaxed);
            views.counts.buffers.fetch_add(count, Relaxed);
        }
        if self.reused != 0 {
            views.counts.reused.fetch_add(std::mem::take(&mut self.reused), Relaxed);
        }
    }
}

/// What a slot shows, for programs of ours that ask before they read it (`kindOf` of `shaders/paths/trace.hlsl`): in the description of a picture the
/// card finds an address too when it is read as a buffer's bytes, one with nothing behind it, and is lost.
#[derive(Clone, Copy)]
enum Kind {
    /// Nothing, or what shaders write.
    Nothing,
    /// A buffer's bytes.
    Bytes,
    /// Its texels: the card describes those as it does a picture, and has no address there.
    Texels,
    Constants,
    /// A texture, by the dimension of its view (`D3D12_SRV_DIMENSION`: 2 to 10).
    Picture(u32),
}

impl Kind {
    /// The word for it in the list of the programs.
    const fn word(self) -> u32 {
        match self {
            Kind::Nothing => 0,
            Kind::Bytes => decode::BUFFER,
            Kind::Texels => 12,
            Kind::Constants => 13,
            Kind::Picture(dimension) => dimension,
        }
    }
}

/// See the module.
pub(crate) struct Views {
    device: ID3D12Device,
    seen: Heap,
    plain: Heap,
    samplers: Heap,
    /// Formats the card reads buffers in, and those shaders write them in: a bit for each. (A view in another takes the card down.)
    texels: [u128; 2],
    shifts: Mapped,
    strides: Mapped,
    /// The shifts of the persistent slots once more, for programs of ours that take numbers out of the engine's tables, and above 8 bits what is there
    /// ([`Kind`]): a number may be of the frame before, or read where another thing says something else.
    kinds: Mapped,
    /// What each slot shows or, showing nothing, showed last ([`Kind::word`]).
    kind_of: Box<[AtomicU8]>,
    /// The draws' tables (t252), the persistent records' words first.
    pub(crate) tables: Arc<Mapped>,
    /// The shift of each slot in dwords, for the processor.
    shift_of: Box<[AtomicU8]>,
    /// The word that stands for the slot's constants by a short address (0: there is none).
    short_of: Box<[AtomicU32]>,
    /// The card's address of the first byte of a slot's buffer view or constants (0: it shows none).
    va_of: Box<[AtomicU64]>,
    /// How many bytes a slot's buffer view shows (0: it shows none; constants do not count), and the number of the texture of ours it shows (0: none).
    /// For [`super::overlap`].
    len_of: Box<[AtomicU32]>,
    texture_of: Box<[AtomicU32]>,
    /// The texture whose view stands in a persistent slot, by its interface's address (0: none), whether the slot keeps it or not.
    stands_in: Box<[AtomicUsize]>,
    /// Places that borrow another's slot, whose own shows a texture yet, and since which frame.
    vacant: Mutex<VecDeque<(u64, u32)>>,
    /// The words tables have for a persistent place, as they were written last: plain, and packed above.
    told: Box<[AtomicU64]>,
    places: Places,
    shapes: Shapes,
    described: Samplers,
    /// The slots that show textures of the files' kind. Such a texture is ours as soon as something is copied into it.
    shows: Box<[Pad<Mutex<Map<u32, Shown>>>]>,
    /// Views of textures of ours nothing was done with so far, by the object: their slots show nothing.
    unborn: Mutex<Map<usize, Vec<Unborn>>>,
    /// Views for shaders' writes of depth textures, by the object, whether their twins are allocated or not (`Views::twins_turned`).
    beside: Mutex<Map<usize, Vec<Unborn>>>,
    /// Counts each slot's writes: what a thread brings for an older one is let go.
    turns: Box<[AtomicU32]>,
    /// Where the records of the materials rays hit are, as a view showed them last: the title's address, and above 48 bits how many (0: nowhere yet).
    records: AtomicU64,
    /// Which slots wait for a texture of the files ([`COMING`]). Whoever writes one has [`Places::making`] of the slot.
    waits: Box<[AtomicU8]>,
    /// File handle currently shown by each persistent slot (0: none), used by [`fade::Levels`].
    whose: Box<[AtomicU64]>,
    /// Smooth 250 ms streamed texture mip-fade state (`LARP_PC_TEXTURE_FADE`).
    fades: Option<fade::Fades>,
    keeps: Box<[Pad<Mutex<Map<u32, Keep>>>]>,
    /// What was written over, until no list reads it.
    old: Mutex<VecDeque<(u64, Keep)>>,
    /// Textures nobody keeps any more, and since which frame, until no slot of the ring shows them ([`Views::forget`]).
    left: Mutex<Vec<(u64, textures::Left)>>,
    frame: AtomicU64,
    /// [`Views::let_go_of`].
    went: AtomicU64,
    pub(crate) blocks: Blocks,
    copies: Mutex<Copies>,
    /// Per-slot bitset: whether `copies.of` currently holds a copy for the slot, avoiding the mutex on the common path.
    has_copy: Box<[AtomicU64]>,
    /// The card's address of their memory, and the short one.
    copies_at: (u64, u64),
    pub(crate) space: Arc<Space>,
    pub(crate) textures: Arc<Textures>,
    /// Who has the textures of the game's files.
    pub(crate) files: Arc<Files>,
    /// Buffer views of memory nothing stood behind when they were written: the slot, its turn, and what the record says.
    bare: Mutex<Vec<(Instant, u32, u32, Says)>>,
    any_bare: AtomicBool,
    /// Views of the title's own memory where that may be another soon ([`Space::may_go`]): the bytes, the slot, its turn, and what the record says.
    loose: Mutex<Vec<([u64; 2], u32, u32, Says)>>,
    /// The places that name a structure for rays.
    structures: Mutex<structures::Structures>,
    pub(crate) counts: Counts,
    nulls: Mutex<HashMap<String, u64>>,
    /// [`TOLD`].
    told_lamps: ID3D12Resource,
}

/// Keeps adjacent shard locks on separate cache lines (Tequila v2.0.0 `ffe4bf69`, Sebastiannnnnnnnnnnnnnnn).
#[repr(align(64))]
struct Pad<T>(pub(super) T);

const SHARDS: usize = 64;

impl Views {
    /// `tables`: the buffer the draws' tables are written to (t252), longer than [`WORDS`].
    pub(crate) fn new(
        device: &ID3D12Device,
        space: Arc<Space>,
        textures: Arc<Textures>,
        tables: Arc<Mapped>,
        files: Arc<Files>,
    ) -> Result<Arc<Views>, String> {
        let copies = space.near(COPIES)?;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let v = Arc::new(Views {
            device: device.clone(),
            seen: Heap::new(device, kind, SLOTS, true)?,
            plain: Heap::new(device, kind, SLOTS, false)?,
            samplers: Heap::new(device, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, SAMPLER_SLOTS, true)?,
            texels: texels(device),
            shifts: Mapped::new(device, u64::from(LISTED) * 4)?,
            strides: Mapped::new(device, u64::from(LISTED) * 4)?,
            kinds: Mapped::new(device, u64::from(TITLE + 1) * 4)?,
            kind_of: (0..SLOTS).map(|_| AtomicU8::new(0)).collect(),
            tables,
            shift_of: (0..SLOTS).map(|_| AtomicU8::new(0)).collect(),
            short_of: (0..SLOTS).map(|_| AtomicU32::new(0)).collect(),
            va_of: (0..SLOTS).map(|_| AtomicU64::new(0)).collect(),
            len_of: (0..SLOTS).map(|_| AtomicU32::new(0)).collect(),
            texture_of: (0..SLOTS).map(|_| AtomicU32::new(0)).collect(),
            stands_in: (0..TITLE).map(|_| AtomicUsize::new(0)).collect(),
            vacant: Mutex::default(),
            told: (0..TITLE).map(|_| AtomicU64::new(0)).collect(),
            places: Places::new(TITLE),
            shapes: Shapes::new(SHAPES),
            described: Samplers::new(),
            shows: (0..SHARDS).map(|_| Pad(Mutex::new(Map::default()))).collect(),
            unborn: Mutex::default(),
            beside: Mutex::default(),
            turns: (0..TITLE).map(|_| AtomicU32::new(0)).collect(),
            records: AtomicU64::new(0),
            waits: (0..TITLE).map(|_| AtomicU8::new(0)).collect(),
            whose: (0..TITLE).map(|_| AtomicU64::new(0)).collect(),
            fades: fade::Fades::new(),
            keeps: (0..SHARDS).map(|_| Pad(Mutex::new(Map::default()))).collect(),
            old: Mutex::new(VecDeque::new()),
            left: Mutex::new(textures::left(|_| true).into_iter().map(|l| (0, l)).collect()),
            frame: AtomicU64::new(0),
            went: AtomicU64::new(0),
            blocks: Blocks::new(u64::from((SLOTS - 1 - RING) / BLOCK)),
            copies_at: (copies.va, copies.short),
            copies: Mutex::new(Copies {
                memory: copies,
                free: Default::default(),
                next: 0,
                of: HashMap::new(),
                old: VecDeque::new(),
            }),
            has_copy: (0..(SLOTS as usize).div_ceil(64)).map(|_| AtomicU64::new(0)).collect(),
            space,
            textures,
            files,
            bare: Mutex::new(Vec::new()),
            any_bare: AtomicBool::new(false),
            loose: Mutex::new(Vec::new()),
            structures: Mutex::default(),
            counts: Counts::default(),
            nulls: Mutex::new(HashMap::new()),
            told_lamps: super::rays::own_buffer(device, u64::from(TOLD_BYTES))?,
        });
        let me: Weak<Self> = Arc::downgrade(&v);
        v.files.shown_by(me);
        for slot in 0..SLOTS {
            v.null(slot, 4);
        }
        for s in 0..SAMPLER_SLOTS {
            v.sampler(s, &[0x15, 1, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0x7f7f_ffff]);
        }
        let (window, at) = v.space.place_of_any(0).ok_or("the space has no first window")?;
        debug_assert_eq!(at, 0);
        v.raw(ARENA, window, 0, (ARENA_BYTES / 4) as u32);
        for (n, m) in [(0, &*v.tables), (1, &v.shifts), (3, &v.strides)] {
            v.raw(SYSTEM + n, &m.resource, 0, (m.bytes / 4) as u32);
        }
        v.null(NO_BYTES, decode::BUFFER);
        v.raw(TOLD, &v.told_lamps, 0, TOLD_BYTES / 4);
        v.raw_open(TOLD_OPEN, &v.told_lamps, TOLD_BYTES / 4);
        // (The last one, that nobody writes: programs that are given a word that names no slot read it, as bytes. `viewAt` of `shaders/paths/sun.hlsl`.)
        v.null(SLOTS - 1, decode::BUFFER);
        v.says(ARENA, Kind::Bytes, 0, 0, 0, 1);
        Ok(v)
    }

    /// Writes a slot into the shader-visible descriptor heap (and plain heap when needed by [`fade`]).
    fn write_pair(&self, _slot: u32, write: impl FnOnce(&Heap)) {
        write(&self.seen);
    }

    /// The whole texture of the files that the title has a handle of, for a list that is recorded now.
    pub(crate) fn whole_file(&self, handle: u64) -> Option<FileTexture> {
        let t = self.files.now(handle, None, BRING)?;
        self.past(Keep::File(t.clone(), None));
        Some(t)
    }

    /// The same of a texture the title fills itself, by its memory. `known`: only one that was asked for before.
    pub(crate) fn whole_in_memory(&self, address: u64, shape: &[u32; 14], known: bool) -> Option<FileTexture> {
        self.whole_file(if known { self.files.known(address, shape) } else { self.files.plain(address, shape) }?)
    }

    /// Keeps something until no list reads it.
    fn past(&self, k: Keep) {
        self.old.lock().unwrap_or_else(|e| e.into_inner()).push_back((self.frame.load(Relaxed), k));
    }

    /// A texture of a test's at a persistent place.
    #[cfg(test)]
    pub(crate) fn shows(&self, slot: u32, texture: &ID3D12Resource) {
        for h in [&self.plain, &self.seen] {
            // SAFETY: a view of the whole of it, in our own heap.
            unsafe { self.device.CreateShaderResourceView(texture, None, h.at(slot)) };
        }
    }

    /// The heaps every list of ours sets.
    pub(crate) fn heaps(&self) -> [Option<ID3D12DescriptorHeap>; 2] {
        [Some(self.seen.heap.clone()), Some(self.samplers.heap.clone())]
    }
    #[inline]
    pub(crate) fn card(&self, slot: u32) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        self.seen.card(slot)
    }
    #[inline]
    pub(crate) fn sampler_card(&self, slot: u32) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        self.samplers.card(slot)
    }
    /// Where the list lies that says of each persistent slot what it shows, for programs of ours that look it up.
    pub(crate) fn kinds_at(&self) -> u64 {
        self.kinds.va
    }
    /// A slot of the ring's block.
    #[inline]
    pub(crate) fn ring_slot(block: u64, n: u32) -> u32 {
        RING + block as u32 * BLOCK + n
    }

    /// A slot of ours that shows nothing (`unordered`: for shaders' writes).
    fn nothing(&self, slot: u32, unordered: bool, dimension: u32) {
        if !unordered {
            return self.null(slot, dimension.clamp(1, 10));
        }
        self.says(slot, Kind::Nothing, 0, 0, 0, 0);
        self.kind_of[slot as usize].store(dimension as u8, Relaxed);
        let mut w = [0u32; 10];
        (w[0], w[1]) = (28, dimension);
        match dimension {
            decode::BUFFER => (w[0], w[4], w[8]) = (39, 1, 1),
            3 | 5 | 8 => w[4] = 1,
            2 | 4 => {}
            _ => w[1] = 4,
        }
        let desc = as_desc::<D3D12_UNORDERED_ACCESS_VIEW_DESC, 10>(&w);
        for h in [&self.plain, &self.seen] {
            // SAFETY: a view of nothing in our own heap.
            unsafe { self.device.CreateUnorderedAccessView(None, None, Some(&desc), h.at(slot)) };
        }
    }

    /// A slot of ours that shows nothing.
    pub(crate) fn null(&self, slot: u32, dimension: u32) {
        self.says(slot, Kind::Nothing, 0, 0, 0, 0);
        self.kind_of[slot as usize].store(dimension as u8, Relaxed);
        let mut w = [0u32; 10];
        (w[0], w[1], w[2]) = (28, dimension, D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING);
        match dimension {
            decode::BUFFER => (w[0], w[8]) = (39, 1),
            3 | 5 => (w[5], w[7]) = (1, 1),
            7 => w[5] = 1,
            10 => (w[5], w[7]) = (1, 1),
            _ => w[5] = 1,
        }
        for h in [&self.plain, &self.seen] {
            // SAFETY: a view of nothing in our own heap.
            unsafe { self.device.CreateShaderResourceView(None, Some(&as_desc::<D3D12_SHADER_RESOURCE_VIEW_DESC, 10>(&w)), h.at(slot)) };
        }
    }

    /// The slot shows nothing from now on, as the kind of view it was: programs the card is still at work with read it as that, and would find the
    /// address of a buffer in the description of a picture of nothing.
    fn emptied(&self, slot: u32) {
        const TEXELS: u32 = Kind::Texels.word();
        const CONSTANTS: u32 = Kind::Constants.word();
        match u32::from(self.kind_of[slot as usize].load(Relaxed)) {
            CONSTANTS => self.constant(slot, &Default::default(), 0, 0),
            decode::BUFFER | TEXELS => self.null(slot, decode::BUFFER),
            dimension @ 2..=10 => self.null(slot, dimension),
            _ => self.null(slot, 4),
        }
    }

    fn raw(&self, slot: u32, buffer: &ID3D12Resource, first: u64, dwords: u32) {
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_TYPELESS,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV { FirstElement: first, NumElements: dwords, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAG_RAW },
            },
        };
        for h in [&self.plain, &self.seen] {
            // SAFETY: a view of a live buffer in our own heap.
            unsafe { self.device.CreateShaderResourceView(buffer, Some(&desc), h.at(slot)) };
        }
    }

    /// The whole of a buffer for programs that write it.
    fn raw_open(&self, slot: u32, buffer: &ID3D12Resource, dwords: u32) {
        let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_TYPELESS,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV { FirstElement: 0, NumElements: dwords, StructureByteStride: 0, CounterOffsetInBytes: 0, Flags: D3D12_BUFFER_UAV_FLAG_RAW },
            },
        };
        for h in [&self.plain, &self.seen] {
            // SAFETY: a view of a live buffer in our own heap.
            unsafe { self.device.CreateUnorderedAccessView(buffer, None, Some(&desc), h.at(slot)) };
        }
    }

    /// A picture of ours for programs that write it, two whole numbers in each pixel, which programs take for one of 64 bits. None: what is written goes nowhere.
    pub(crate) fn ours_open(&self, slot: u32, ours: Option<&ID3D12Resource>) {
        self.says(slot, Kind::Nothing, 0, 0, 0, 0);
        self.kind_of[slot as usize].store(D3D12_UAV_DIMENSION_TEXTURE2D.0 as u8, Relaxed);
        let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32G32_UINT,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
        };
        for h in [&self.plain, &self.seen] {
            // SAFETY: a view in our own heap, of a texture of that format or of nothing.
            unsafe { self.device.CreateUnorderedAccessView(ours, None::<&ID3D12Resource>, Some(&desc), h.at(slot)) };
        }
    }

    /// What programs and the recorder are told of the slot beside its view: the card's address of its bytes, the word with their short
    /// address, and its entries in the shift and stride lists.
    fn says(&self, slot: u32, kind: Kind, va: u64, short: u32, shift: u32, stride: u32) {
        if slot <= TITLE {
            self.kinds.put(slot, shift | kind.word() << 8);
        }
        self.kind_of[slot as usize].store(kind.word() as u8, Relaxed);
        self.shifts.put(slot, shift);
        self.strides.put(slot, stride);
        let at = slot as usize;
        if let Some(stands) = self.stands_in.get(at) {
            stands.store(0, Release);
        }
        self.va_of[at].store(va, Relaxed);
        self.len_of[at].store(0, Relaxed);
        self.short_of[at].store(short, Relaxed);
        self.shift_of[at].store((shift / 4) as u8, Release);
        if slot < TITLE {
            self.tell(slot);
        } else {
            self.texture_of[at].store(0, Relaxed);
        }
    }

    /// Writes the words with which tables name the view of persistent place `place`. (Whoever does so has [`Places::making`] of it.)
    fn tell(&self, place: u32) {
        let of = self.of(place);
        let (plain, packed) = (self.word(of, false), self.word(of, true));
        let both = u64::from(plain) | u64::from(packed) << 32;
        if self.told[place as usize].swap(both, Relaxed) != both {
            self.tables.put(place, plain);
            self.tables.put(place + TITLE, packed);
        }
    }

    /// The slot with the view of persistent place `place`: its own, or that of the record it holds a copy of.
    #[inline]
    pub(crate) fn of(&self, place: u32) -> u32 {
        self.places.of(place)
    }

    /// Slot `slot` has been written: whoever borrows it has the same words for it.
    fn tell_borrowers(&self, slot: u32) {
        for place in self.places.borrowers(slot) {
            let _making = self.places.making(place);
            self.tell(place);
        }
    }

    /// How many dwords behind a multiple of 16 bytes the bytes of a slot's raw view begin.
    #[inline]
    pub(crate) fn shift(&self, slot: u32) -> u32 {
        self.shift_of.get(slot as usize).map_or(0, |s| u32::from(s.load(Acquire)))
    }

    /// The word that names the slot itself; `packed`: the program takes a raw view's shift from it.
    #[inline]
    pub(crate) fn slot_word(&self, slot: u32, packed: bool) -> u32 {
        if packed { slot | u32::from(self.shift_of[slot as usize].load(Acquire)) << 28 } else { slot }
    }
    /// The word a table has for the slot: a short address where its constants have one.
    #[inline]
    pub(crate) fn word(&self, slot: u32, packed: bool) -> u32 {
        match self.short_of[slot as usize].load(Relaxed) {
            0 => self.slot_word(slot, packed),
            short => short,
        }
    }
    /// Whether the slot's constants are named by a short address in tables.
    #[inline]
    pub(crate) fn is_short(&self, slot: u32) -> bool {
        self.short_of[slot as usize].load(Relaxed) != 0
    }
    /// The card's address of the first byte the title's view shows (0: it is no view of bytes).
    #[inline]
    pub(crate) fn va(&self, slot: u32) -> u64 {
        self.va_of[slot as usize].load(Relaxed)
    }
    /// The number of the texture of ours the slot shows (0: none).
    #[inline]
    pub(super) fn texture_in(&self, slot: u32) -> u32 {
        self.texture_of[slot as usize].load(Relaxed)
    }
    /// Every slot that shows the texture with this number, those of the ring too, for [`super::crash`]: it goes through all of them.
    pub(super) fn slots_of(&self, texture: u32) -> Vec<u32> {
        (0..SLOTS).filter(|&slot| self.texture_in(slot) == texture).collect()
    }
    /// The bytes of the slot's buffer view: the card's address and how many (0: it is none, or shows constants); and whether it is one for writing.
    #[inline]
    pub(super) fn bytes_in(&self, slot: u32) -> (u64, u64, bool) {
        let len = self.len_of[slot as usize].load(Relaxed);
        (self.va(slot), u64::from(len & !UNORDERED), len & UNORDERED != 0)
    }
    /// Shows a copy of the texture `tex` in a slot of the ring the way the engine's record shows the texture: the view's words. `None`: that is not to
    /// be had.
    ///
    /// # Safety
    /// As [`Self::record`].
    pub(super) unsafe fn copy_shown(&self, slot: u32, record: u64, tex: &Tex, copy: &ID3D12Resource) -> Option<[u32; 10]> {
        // SAFETY: the caller's.
        let words = match unsafe { self.read(record) }? {
            Says::Shader { desc, .. } => desc,
            Says::Placed { unordered: false, desc, .. } => Some(desc[..10].try_into().expect("ten")),
            _ => return None,
        };
        let (words, _) = tex.view(words.as_ref(), false)?;
        self.texture(slot, copy, Some(&words), false);
        // (It may show the texture itself in the end: [`super::overlap::Instead`]. And the copy goes with that.)
        self.texture_of[slot as usize].store(tex.id, Relaxed);
        Some(words)
    }
    /// Where the card finds a slot's view, to be written until the lists that use it are sent.
    pub(super) fn place(&self, slot: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        self.seen.at(slot)
    }
    /// Where the words of a ready table of the engine's that begins at a persistent record lie in the tables' buffer, in bytes.
    #[inline]
    pub(crate) fn table(first: u32, packed: bool) -> u64 {
        4 * (u64::from(first) + if packed { u64::from(TITLE) } else { 0 })
    }

    /// Writes a buffer view into a slot of either region. `false`: the card has no such view, the slot holds none.
    pub(crate) fn buffer(&self, slot: u32, v: &BufferView) -> bool {
        let Some((mut window, mut at)) = self.space.place_of_any(v.address) else {
            self.why_of("a buffer outside the title's space", || format!("slot {slot}: {v:?}"));
            self.null(slot, decode::BUFFER);
            return false;
        };
        let (format, element, raw) = match v.form {
            Form::Raw => (DXGI_FORMAT_R32_TYPELESS, 4, true),
            Form::Typed { format, texel } => (DXGI_FORMAT(format as i32), u64::from(texel), false),
        };
        let mut room = self.space.room(v.address);
        if element == 12
            && at % 12 != 0
            && let Some(other) = self.space.on_twelve(v.address, 12 * u64::from(v.count))
        {
            (window, at, room) = other;
        }
        if at % element != 0 {
            self.counts.between.fetch_add(1, Relaxed);
            self.why(&format!("a view of format {} that begins {} bytes behind a texel of its window", format.0, at % element));
            self.null(slot, decode::BUFFER);
            return false;
        }
        if !raw && self.texels[usize::from(v.unordered)] >> format.0 & 1 == 0 {
            self.why_of("a buffer in a format the card does not have for them", || format!("slot {slot}: {v:?}"));
            self.null(slot, decode::BUFFER);
            return false;
        }
        let count = u64::from(v.count).min(room / element) as u32;
        for h in [&self.plain, &self.seen] {
            // SAFETY: a view inside a live window, in our own heap.
            unsafe {
                if v.unordered {
                    let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                        Format: format,
                        ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                            Buffer: D3D12_BUFFER_UAV {
                                FirstElement: at / element,
                                NumElements: count,
                                Flags: if raw { D3D12_BUFFER_UAV_FLAG_RAW } else { D3D12_BUFFER_UAV_FLAG_NONE },
                                ..Default::default()
                            },
                        },
                    };
                    self.device.CreateUnorderedAccessView(window, None, Some(&desc), h.at(slot));
                } else {
                    let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                        Format: format,
                        ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                            Buffer: D3D12_BUFFER_SRV {
                                FirstElement: at / element,
                                NumElements: count,
                                StructureByteStride: 0,
                                Flags: if raw { D3D12_BUFFER_SRV_FLAG_RAW } else { D3D12_BUFFER_SRV_FLAG_NONE },
                            },
                        },
                    };
                    self.device.CreateShaderResourceView(window, Some(&desc), h.at(slot));
                }
            }
        }
        let kind = match v.form {
            _ if v.unordered => Kind::Nothing,
            Form::Raw => Kind::Bytes,
            Form::Typed { .. } => Kind::Texels,
        };
        self.says(slot, kind, self.space.va(v.address) + u64::from(v.shift), 0, v.shift, v.stride);
        if u64::from(v.stride) == RECORD && !v.unordered && v.form == Form::Raw {
            self.records.store(v.address + u64::from(v.shift) | (v.bytes() / RECORD).min(0xffff) << 48, Relaxed);
        }
        // (Not what the view shows past its end: that is nobody's, or its neighbour's.)
        let len = v.own_bytes().min(u64::from(count) * element).min(u64::from(!UNORDERED)) as u32;
        self.len_of[slot as usize].store(len | if v.unordered { UNORDERED } else { 0 }, Relaxed);
        true
    }

    /// Where the records of the materials rays hit are ([`super::micromaps`]): the title's address, and how many. Those the engine wrote last, if it is
    /// known ([`super::written::rows`]): the numbers of the lists of instances that are recorded now are of these.
    pub(crate) fn records(&self) -> Option<(u64, u64)> {
        super::written::rows().or_else(|| self.shown_records())
    }

    /// The same as a view showed them last. (Nothing else the title has is read in entries as long as those.) In a frame whose view is written behind
    /// its lists of instances these are the ones of the frame before.
    pub(crate) fn shown_records(&self) -> Option<(u64, u64)> {
        let r = self.records.load(Relaxed);
        (r != 0).then_some((r & (1 << 48) - 1, r >> 48))
    }

    /// How often a persistent slot has been written.
    #[inline]
    pub(crate) fn times(&self, slot: u32) -> u32 {
        self.turns.get(slot as usize).map_or(0, |t| t.load(Relaxed))
    }

    fn constants(&self, slot: u32, address: u64, size: u32, says: &Says, last: bool) {
        let (mut va, mut short) = (0, 0);
        let mut desc = D3D12_CONSTANT_BUFFER_VIEW_DESC::default();
        let mut copied = false;
        // (The engine empties records of its pools with constants of nothing.)
        if address == 0 || size == 0 {
        } else if address % 16 == 0 && self.space.place_of_any(address).is_some() {
            self.stands(slot, address, u64::from(size), says, last);
            va = self.space.va(address);
            short = self.space.short(address, u64::from(size)).map_or(0, short_word);
            if short == 0 && self.space.backed(address, u64::from(size)) {
                match self.copy_constants(slot, address, size) {
                    Some(at) => {
                        (va, short) = (self.copies_at.0 + at, short_word(self.copies_at.1 + at));
                        copied = true;
                    }
                    None => {
                        self.counts.long.fetch_add(1, Relaxed);
                        self.why("constants the programs cannot name");
                    }
                }
            }
            // A card of a PC takes constants from multiples of 256 bytes only. For those between them (in the game's files they begin on 16) the
            // recorder makes copies, where a program wants more than their short address.
            if va % 256 == 0 {
                desc = D3D12_CONSTANT_BUFFER_VIEW_DESC { BufferLocation: va, SizeInBytes: size.min(65536).next_multiple_of(256) };
            } else {
                self.counts.off.fetch_add(1, Relaxed);
            }
        } else {
            self.why_of("constants where none can be", || format!("slot {slot}: {size} bytes at {address:#x}"));
        }
        if !copied {
            self.release_copy(slot);
        }
        self.constant(slot, &desc, va, short);
    }

    /// The view of constants itself, of nothing without an address.
    fn constant(&self, slot: u32, desc: &D3D12_CONSTANT_BUFFER_VIEW_DESC, va: u64, short: u32) {
        for h in [&self.plain, &self.seen] {
            // SAFETY: a view inside a live window (or of nothing), in our own heap.
            unsafe { self.device.CreateConstantBufferView(Some(desc), h.at(slot)) };
        }
        self.says(slot, Kind::Constants, va, short, 0, 0);
    }

    #[inline]
    fn has_copy(&self, slot: u32) -> bool {
        let idx = slot as usize;
        self.has_copy.get(idx / 64).is_some_and(|word| word.load(Acquire) & (1u64 << (idx % 64)) != 0)
    }

    #[inline]
    fn set_has_copy(&self, slot: u32, has: bool) {
        let idx = slot as usize;
        if let Some(word) = self.has_copy.get(idx / 64) {
            let bit = 1u64 << (idx % 64);
            if has {
                word.fetch_or(bit, Release);
            } else {
                word.fetch_and(!bit, Release);
            }
        }
    }

    /// Releases any copied constants held by `slot` so its upload block can be reused once no list reads it.
    fn release_copy(&self, slot: u32) {
        if !self.has_copy(slot) {
            return;
        }
        let mut c = self.copies.lock().unwrap_or_else(|e| e.into_inner());
        self.set_has_copy(slot, false);
        c.release(slot, self.frame.load(Relaxed));
    }

    /// Copies constants out of the title's own memory, for as long as `slot` shows them: where the copy lies.
    fn copy_constants(&self, slot: u32, address: u64, size: u32) -> Option<u64> {
        let size = size.min(65536);
        let mut c = self.copies.lock().unwrap_or_else(|e| e.into_inner());
        let at = c.place(slot, size, self.frame.load(Relaxed))?;
        // SAFETY: a place of its own for this many bytes; the title's bytes are there, as their record says.
        unsafe {
            if !self.space.read(address, (c.memory.cpu + at as usize) as *mut u8, u64::from(size)) {
                if let Some((class, at)) = c.of.remove(&slot) {
                    c.free[class].push(at);
                }
                self.set_has_copy(slot, false);
                return None;
            }
        }
        self.set_has_copy(slot, true);
        self.counts.copied.fetch_add(1, Relaxed);
        self.counts.copied_bytes.fetch_add(u64::from(size), Relaxed);
        Some(at)
    }

    /// Shows constants of ours in a slot of the ring.
    pub(crate) fn copied(&self, slot: u32, va: u64, size: u32) {
        self.release_copy(slot);
        let desc = D3D12_CONSTANT_BUFFER_VIEW_DESC { BufferLocation: va, SizeInBytes: size.min(65536).next_multiple_of(256) };
        self.constant(slot, &desc, va, 0);
    }

    /// Sees to it that memory stands behind bytes a slot shows: the title's own where nobody says that a buffer lies there.
    fn stands(&self, slot: u32, address: u64, len: u64, says: &Says, last: bool) {
        let ring = Self::of_ring(slot);
        if last && !ring && !self.space.backed(address, len) && pieces::around(address as usize).is_none() {
            // Not streamed memory: whoever puts a buffer there says so, if late, and the view shows its place already. (To be shown now, the page would
            // have to be opened by its address, while others write into it. See [`pieces`].)
            self.why_of("a view of streamed memory nobody has said anything about yet", || format!("slot {slot}: {len} bytes at {address:#x}"));
            return;
        }
        let missing = if ring { !self.space.known(address, len) } else { last && !self.space.backed(address, len) };
        if missing {
            // (What a draw names has no buffer, or nobody will say so any more.)
            let wants = if ring { Wants::Always("a draw's view") } else { Wants::Perhaps };
            if let Err(why) = self.space.show(address, len, wants) {
                self.why(&format!("memory that cannot be shown: {}", why.split(" at ").next().unwrap_or(&why)));
                return;
            }
        }
        if self.space.backed(address, len) {
            if !ring && self.space.may_go(address) {
                /// When there are so many, those that were written over since go.
                const MANY: usize = 1024;
                let mut loose = self.loose.lock().unwrap_or_else(|e| e.into_inner());
                if loose.len() >= MANY && loose.len().is_power_of_two() {
                    loose.retain(|(_, slot, turn, _)| self.turns[*slot as usize].load(Relaxed) == *turn);
                }
                loose.push(([address, len], slot, self.turns[slot as usize].load(Relaxed), says.clone()));
            }
        } else if !ring && !last {
            // (The engine writes a buffer's views before it says that it made it.)
            let turn = self.turns[slot as usize].load(Relaxed);
            self.bare.lock().unwrap_or_else(|e| e.into_inner()).push((Instant::now(), slot, turn, says.clone()));
            self.any_bare.store(true, Relaxed);
        }
    }

    fn texture(&self, slot: u32, resource: &ID3D12Resource, words: Option<&[u32; 10]>, unordered: bool) {
        for h in [&self.plain, &self.seen] {
            // SAFETY: a view of a live texture (the slot keeps it), in our own heap.
            unsafe {
                if unordered {
                    let d = words.map(as_desc::<D3D12_UNORDERED_ACCESS_VIEW_DESC, 10>);
                    self.device.CreateUnorderedAccessView(resource, None, d.as_ref().map(std::ptr::from_ref), h.at(slot));
                } else {
                    let d = words.map(as_desc::<D3D12_SHADER_RESOURCE_VIEW_DESC, 10>);
                    self.device.CreateShaderResourceView(resource, d.as_ref().map(std::ptr::from_ref), h.at(slot));
                }
            }
        }
        self.says(slot, words.filter(|_| !unordered).map_or(Kind::Nothing, |w| Kind::Picture(w[1])), 0, 0, 0, 0);
        if let Some(stands) = self.stands_in.get(slot as usize) {
            stands.store(resource.as_raw() as usize, Release);
        }
    }

    /// Writes the title's sampler into its slot.
    fn sampler(&self, slot: u32, words: &[u32; 13]) {
        if slot < SAMPLER_SLOTS {
            // SAFETY: a sampler in our own heap.
            unsafe { self.device.CreateSampler(&as_desc::<D3D12_SAMPLER_DESC, 13>(words), self.samplers.at(slot)) };
        }
    }

    /// Counts one more view of a kind: on this thread's own line, or (rollback) where all of them count.
    #[inline]
    fn one_more(&self, together: &AtomicU64, each: impl FnOnce(&ReadyWrites) -> &AtomicU64) {
        if tex_opt() {
            self.counts.one(each);
        } else {
            together.fetch_add(1, Relaxed);
        }
    }

    /// The slot shows something else from now on: what it showed goes when no list reads it. Its turn.
    fn turn(&self, slot: u32, keep: Option<Keep>) -> u32 {
        self.release_copy(slot);
        // (What a draw's view shows is kept by those who record it, and stays until the view is gone: [`Self::forget`].)
        if Self::of_ring(slot) {
            return 0;
        }
        let of = if let Some(Keep::Ours(t)) = &keep { t.id } else { 0 };
        if let Some(texture) = self.texture_of.get(slot as usize) {
            texture.store(of, Relaxed);
        }
        let mut shard = self.keeps[slot as usize % SHARDS].0.lock().unwrap_or_else(|e| e.into_inner());
        let turn = self.turns.get(slot as usize).map_or(0, |t| t.fetch_add(1, Relaxed) + 1);
        if let Some(w) = self.waits.get(slot as usize) {
            w.store(0, Release);
        }
        let before = match keep {
            Some(k) => shard.insert(slot, k),
            None => shard.remove(&slot),
        };
        // (SEEN_KEPT is set under the shard's lock only, which we hold.)
        if let Some(stands) = self.stands_in.get(slot as usize)
            && stands.load(Relaxed) & SEEN_KEPT != 0
        {
            stands.fetch_and(!SEEN_KEPT, Release);
        }
        drop(shard);
        if matches!(before, Some(Keep::File(_, Some(_)))) {
            self.cancel_fade(slot);
        }
        if let Some(k) = before {
            self.old.lock().unwrap_or_else(|e| e.into_inner()).push_back((self.frame.load(Relaxed), k));
        }
        turn
    }

    /// What the record at `record` says; `None`: nothing (one that was never written).
    ///
    /// # Safety
    /// `record` is a view record of the engine's, readable for 32 bytes, that nobody writes meanwhile.
    pub(crate) unsafe fn read(&self, record: u64) -> Option<Says> {
        // SAFETY: the caller's.
        records::read(&self.shapes, &unsafe { get::<Words>(record as usize) })
    }

    /// The address and size of the constants the record at `record` is of, if it is of constants.
    ///
    /// # Safety
    /// As [`Self::read`].
    #[inline]
    pub(crate) unsafe fn constants_at(record: u64) -> Option<(u64, u32)> {
        // SAFETY: the caller's.
        records::constants_of(&unsafe { get::<Words>(record as usize) })
    }

    /// The engine put a record into one of its ready tables: at `record`, which is its persistent place `place`.
    ///
    /// # Safety
    /// As [`Self::read`].
    pub(crate) unsafe fn entry(&self, place: u32, record: u64) {
        self.one_more(&self.counts.entries, |w| &w.entries);
        // SAFETY: the caller's.
        let w = unsafe { get::<Words>(record as usize) };
        // (Lamps name structures for rays by the place's own number.)
        if place < TITLE
            && records::structure_of(&w).is_none()
            && let Some(lender) = records::origin(&w)
        {
            let making = self.places.making(place);
            if let Some(anew) = self.places.borrow(place, lender, records::sum(&w)) {
                self.one_more(&self.counts.same, |w| &w.same);
                if anew {
                    self.tell(place);
                    drop(making);
                    // (Its own slot shows nothing any more: neither to those that borrowed that.)
                    // SAFETY: the caller's.
                    unsafe { self.give_views(place, 0, record) };
                    let _making = self.places.making(place);
                    // (Its lender may have been written meanwhile, and the place have a view of its own again: that stays, and what it shows.)
                    if self.of(place) != place {
                        if self.keeps[place as usize % SHARDS].0.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&place) {
                            // Programs find the slot by its number too. So it keeps its texture until it is emptied, when no list reads it ([`Self::vacate`]).
                            // (It may stand there from an earlier time it borrowed: lists have read it since.)
                            let mut vacant = self.vacant.lock().unwrap_or_else(|e| e.into_inner());
                            vacant.retain(|&(_, other)| other != place);
                            vacant.push_back((self.frame.load(Relaxed), place));
                        } else {
                            let structure = self.take_shown_structure(place);
                            let turn = self.turn(place, None);
                            if structure {
                                self.defer_structure_null(place, turn, 4);
                            }
                        }
                    }
                }
                return;
            }
        }
        // SAFETY: the caller's.
        unsafe { self.record(place, record) };
    }

    /// The own slots of places that have borrowed another's for [`kept`] frames show nothing from now on, and their textures go.
    fn vacate(&self, now: u64) {
        let mut done = Vec::new();
        {
            let mut vacant = self.vacant.lock().unwrap_or_else(|e| e.into_inner());
            while vacant.front().is_some_and(|(since, _)| since + kept() <= now) {
                done.extend(vacant.pop_front().map(|(_, place)| place));
            }
        }
        for place in done {
            let _making = self.places.making(place);
            if self.of(place) != place {
                self.turn(place, None);
                self.emptied(place);
                self.counts.vacated.fetch_add(1, Relaxed);
            }
        }
    }

    /// `LARP_PC_VIEW_SWEEP_OPT=0` restores per-slot shard locking in [`Self::look_through`]
    /// (Tequila v1.0.0 @ 1140273, MagdalenaBaie #392, GPL-3.0-or-later).
    fn sweep_opt() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| sweep_opt_word(std::env::var("LARP_PC_VIEW_SWEEP_OPT").ok().as_deref()))
    }

    fn keep_matches(keep: Option<&Keep>, stood: usize) -> bool {
        let is = |r: &ID3D12Resource| r.as_raw() as usize == stood;
        match keep {
            Some(Keep::Ours(t)) => is(&t.resource) || t.twins().is_some_and(|t| t.all().any(is)),
            Some(Keep::File(t, _)) => is(t.resource()),
            None => false,
        }
    }

    /// Whether the slot shows a texture that it does not keep alive.
    #[cfg(test)]
    fn is_stale(&self, slot: u32) -> bool {
        self.is_stale_with(slot, tex_opt())
    }

    fn is_stale_with(&self, slot: u32, opt: bool) -> bool {
        let stands = &self.stands_in[slot as usize];
        if !unsure(stands.load(Acquire)) {
            return false;
        }
        let shard = self.keeps[slot as usize % SHARDS].0.lock().unwrap_or_else(|e| e.into_inner());
        !self.found_kept(shard.get(&slot), stands, opt)
    }

    /// Whether what stands there is what the slot keeps, or nothing. If it is the texture itself, that is noted beside the address ([`SEEN_KEPT`]).
    /// `keep`: the slot's, whose shard the caller has locked.
    #[inline]
    fn found_kept(&self, keep: Option<&Keep>, stands: &AtomicUsize, opt: bool) -> bool {
        let stood = stands.load(Acquire) & !SEEN_KEPT;
        if stood == 0 {
            return true;
        }
        if !Self::keep_matches(keep, stood) {
            return false;
        }
        // (What is beside a texture comes and goes while the slot keeps the texture: looked at every time.)
        let itself = match keep {
            Some(Keep::Ours(t)) => t.resource.as_raw() as usize == stood,
            Some(Keep::File(..)) => true,
            None => false,
        };
        if opt && itself {
            // (Not if somebody has just written another view: that one is looked at next time.)
            let _ = stands.compare_exchange(stood, stood | SEEN_KEPT, Release, Relaxed);
        }
        true
    }

    fn evict_if_stale_with(&self, slot: u32, opt: bool) {
        // (Whoever writes it has this, and may have been between the two.)
        let _making = self.places.making(slot);
        if self.is_stale_with(slot, opt) {
            if self.counts.stale.fetch_add(1, Relaxed) < 32 {
                tracing::warn!("PC renderer: slot {slot} (of {}) showed a texture that it did not keep: {:?}", self.of(slot), self.shown(slot));
            }
            self.turn(slot, None);
            self.emptied(slot);
        }
    }

    /// Looks through some of the slots in each frame, through all in [`ROUND`]: one that shows a texture it does not keep would have the card read
    /// memory that is gone, and lose the device. It shows nothing instead, and the log hears of it.
    fn look_through(&self, now: u64) {
        self.look_through_with(now, Self::sweep_opt());
    }

    fn look_through_with(&self, now: u64, batched: bool) {
        self.look_through_with_opt(now, batched, tex_opt());
    }

    fn look_through_with_opt(&self, now: u64, batched: bool, opt: bool) {
        let each = TITLE.div_ceil(ROUND);
        let first = (now % u64::from(ROUND)) as u32 * each;
        let end = (first + each).min(TITLE);
        if first >= end {
            return;
        }
        if !batched {
            for slot in first..end {
                if self.is_stale_with(slot, opt) {
                    self.evict_if_stale_with(slot, opt);
                }
            }
            return;
        }
        thread_local! {
            static SWEEP: std::cell::RefCell<(Vec<u32>, Vec<u32>, Vec<u32>)> = const {
                std::cell::RefCell::new((Vec::new(), Vec::new(), Vec::new()))
            };
        }
        let candidates = SWEEP.with_borrow_mut(|(nonzero, grouped, stale)| {
            nonzero.clear();
            let mut counts = [0usize; SHARDS];
            for (i, atom) in self.stands_in[first as usize..end as usize].iter().enumerate() {
                if unsure(atom.load(Acquire)) {
                    let slot = first + i as u32;
                    nonzero.push(slot);
                    counts[slot as usize % SHARDS] += 1;
                }
            }
            if nonzero.is_empty() {
                return None;
            }
            let mut offsets = [0usize; SHARDS + 1];
            for s in 0..SHARDS {
                offsets[s + 1] = offsets[s] + counts[s];
            }
            let mut write = offsets;
            grouped.resize(nonzero.len(), 0);
            for &slot in nonzero.iter() {
                let s = slot as usize % SHARDS;
                grouped[write[s]] = slot;
                write[s] += 1;
            }
            stale.clear();
            for s in 0..SHARDS {
                let (from, to) = (offsets[s], offsets[s + 1]);
                if from == to {
                    continue;
                }
                let shard = self.keeps[s].0.lock().unwrap_or_else(|e| e.into_inner());
                for &slot in &grouped[from..to] {
                    if !self.found_kept(shard.get(&slot), &self.stands_in[slot as usize], opt) {
                        stale.push(slot);
                    }
                }
            }
            if stale.is_empty() {
                None
            } else {
                stale.sort_unstable();
                Some(stale.clone())
            }
        });
        if let Some(found) = candidates {
            for slot in found {
                self.evict_if_stale_with(slot, opt);
            }
        }
    }

    /// The engine wrote its persistent record `place`, at `record`.
    ///
    /// # Safety
    /// As [`Self::read`].
    pub(crate) unsafe fn record(&self, place: u32, record: u64) {
        self.one_more(&self.counts.records, |w| &w.records);
        self.counts.highest.fetch_max(u64::from(place), Relaxed);
        if place >= TITLE {
            self.counts.beyond.fetch_add(1, Relaxed);
            return;
        }
        // SAFETY: the caller's.
        unsafe {
            self.give_views(place, records::sum(&get::<Words>(record as usize)), record);
            self.own_view(place, record);
        }
    }

    /// The own view of `place`, at `record`, is made from words with this sum from now on: places that hold others and borrowed it get their own.
    ///
    /// # Safety
    /// As [`Self::read`], for every record of the heap.
    unsafe fn give_views(&self, place: u32, sum: u64, record: u64) {
        for borrower in self.places.written(place, sum) {
            self.counts.given.fetch_add(1, Relaxed);
            // SAFETY: the caller's. (If the engine writes it just now, it says so afterwards, and the view is made again.)
            unsafe { self.own_view(borrower, record - 32 * u64::from(place) + 32 * u64::from(borrower)) };
        }
    }

    /// The engine gave back `place`, with its record at `record`, and no list reads it any more: what it showed is kept alive for it no longer.
    ///
    /// # Safety
    /// As [`Self::read`], for every record of the heap.
    pub(crate) unsafe fn given_back(&self, place: u32, record: u64) {
        // (Most show buffers, or a file's texture that is gone already.)
        let has_keep = {
            let shard = self.keeps[place as usize % SHARDS].0.lock().unwrap_or_else(|e| e.into_inner());
            match shard.get(&place) {
                None => false,
                Some(Keep::Ours(t)) if Arc::strong_count(t) == 1 => {
                    self.counts.ended.fetch_add(1, Relaxed);
                    self.counts.ended_bytes.fetch_add(t.bytes(), Relaxed);
                    true
                }
                Some(_) => true,
            }
        };
        if !has_keep {
            if self.has_copy(place) {
                let _making = self.places.making(place);
                self.release_copy(place);
            }
            return;
        }
        // (A ready table with a copy of the record goes on showing what that says.)
        // SAFETY: the caller's.
        unsafe { self.give_views(place, 0, record) };
        let _making = self.places.making(place);
        self.turn(place, None);
        self.emptied(place);
    }

    /// These textures of ours (by their numbers) go now: what still shows one, a place whose record speaks of an object that is gone, shows nothing.
    /// (No list is begun that the card is not through with, and none begins until this returns.)
    pub(crate) fn let_go_of(&self, these: &HashSet<u32>) {
        // Copies of views that were made for a draw may show them too.
        self.went.fetch_add(1, Relaxed);
        let is = |k: &Keep| matches!(k, Keep::Ours(t) if these.contains(&t.id));
        let shard = |slot: u32| self.keeps[slot as usize % SHARDS].0.lock().unwrap_or_else(|e| e.into_inner());
        let slots: Vec<u32> = (0..SHARDS as u32).flat_map(|n| shard(n).iter().filter(|(_, k)| is(k)).map(|(&slot, _)| slot).collect::<Vec<_>>()).collect();
        for slot in slots {
            let _making = self.places.making(slot);
            // (Somebody may have written another view there meanwhile.)
            if shard(slot).get(&slot).is_some_and(is) {
                self.turn(slot, None);
                self.emptied(slot);
            }
        }
        let gone: VecDeque<_> = {
            let mut old = self.old.lock().unwrap_or_else(|e| e.into_inner());
            let (gone, others) = old.drain(..).partition(|(_, k)| is(k));
            *old = others;
            gone
        };
        // (Released outside the lock.)
        drop(gone);
        self.empty(&these.iter().copied().collect::<Vec<_>>(), true);
    }

    /// Writes the view the record of `place` speaks of, at `record`, into the place's own slot.
    ///
    /// # Safety
    /// As [`Self::read`].
    unsafe fn own_view(&self, place: u32, record: u64) {
        {
            let _making = self.places.making(place);
            self.places.own(place);
            // SAFETY: the caller's.
            match unsafe { self.read(record) } {
                Some(r) => self.describe(place, &r),
                None => {
                    self.turn(place, None);
                    self.emptied(place);
                }
            }
        }
        self.tell_borrowers(place);
    }

    /// Writes what `r` describes into the slot (a file texture later).
    pub(crate) fn describe(&self, slot: u32, r: &Says) {
        self.describe_with(slot, r, false);
    }

    fn describe_with(&self, slot: u32, r: &Says, last: bool) {
        match r {
            Says::Constant { address, size } => {
                self.one_more(&self.counts.constants, |w| &w.constants);
                self.turn(slot, None);
                self.constants(slot, self.space.title_address(*address), *size, r, last);
            }
            Says::Shader { desc: Some(desc), .. } if desc[1] == records::STRUCTURE => self.structure(slot, u64::from(desc[4]) | u64::from(desc[5]) << 32),
            Says::Placed { unordered: false, desc, .. } if desc[1] == records::STRUCTURE => self.structure(slot, u64::from(desc[4]) | u64::from(desc[5]) << 32),
            Says::Shader { resource, desc } | Says::Unordered { resource, desc } => {
                let unordered = matches!(r, Says::Unordered { .. });
                match resource.what() {
                    Some(What::Buffer { address, bytes }) => {
                        self.turn(slot, None);
                        // (No description: the whole buffer, raw.)
                        let words = desc.unwrap_or_else(|| whole_buffer(bytes, unordered));
                        self.described_buffer(slot, &words, unordered, address, r, last);
                    }
                    Some(What::Texture { desc: shape, .. }) if Shape::of(&shape).drawn() || unordered => {
                        self.own(slot, resource.object, &shape, desc.as_ref(), unordered);
                    }
                    Some(What::Texture { desc: shape, address }) => {
                        // (Said first: whoever makes the texture ours looks for it after that.)
                        self.note(slot, resource.object as u64, r);
                        if self.textures.get(resource.object).is_some() {
                            self.own(slot, resource.object, &shape, desc.as_ref(), false);
                        } else if files::is_handle(address) {
                            self.streamed(slot, address, desc.as_ref());
                        } else {
                            self.in_memory(slot, address, &shape, desc.as_ref());
                        }
                    }
                    None => {
                        self.turn(slot, None);
                        // (Without an object it is one of the engine's views of nothing.)
                        if resource.object != 0 {
                            self.why_of("a view of an object that is gone", || format!("slot {slot}: {:#x} as {desc:?}", resource.object));
                        }
                        self.emptied(slot);
                    }
                }
            }
            Says::Placed { unordered, resource, desc } => {
                let address = self.space.title_address(u64::from(desc[10]) | u64::from(desc[11]) << 32);
                let words: [u32; 10] = desc[..10].try_into().expect("ten");
                if resource[0] == D3D12_RESOURCE_DIMENSION_BUFFER.0 as u32 {
                    self.turn(slot, None);
                    self.described_buffer(slot, &words, *unordered, address, r, last);
                } else if let Some(object) = self.textures.target_at(address)
                    && let Some(What::Texture { desc: shape, .. }) = resources::what(object)
                {
                    self.own(slot, object, &shape, Some(&words), *unordered);
                } else if *unordered {
                    self.turn(slot, None);
                    self.why("a texture shaders write in memory without an object");
                    self.null(slot, 4);
                } else if address == 0 {
                    self.turn(slot, None);
                    self.counts.empty.fetch_add(1, Relaxed);
                    self.null(slot, words[1].clamp(2, 10));
                } else {
                    self.note(slot, address, r);
                    match self.textures.copied_at(address).map(|o| (o, resources::what(o))) {
                        Some((object, Some(What::Texture { desc: shape, .. }))) => self.own(slot, object, &shape, Some(&words), false),
                        _ if files::is_handle(address) => self.streamed(slot, address, Some(&words)),
                        _ => self.in_memory(slot, address, resource, Some(&words)),
                    }
                }
            }
        }
    }

    /// The slot's next turn shows `what`, a texture of the files' kind.
    fn note(&self, slot: u32, what: u64, says: &Says) {
        if !Self::of_ring(slot) {
            let turn = self.turns[slot as usize].load(Relaxed) + 1;
            let shown = Shown { what, says: says.clone(), turn };
            self.shows[slot as usize % SHARDS].0.lock().unwrap_or_else(|e| e.into_inner()).insert(slot, shown);
        }
    }

    /// A texture of the files' kind is ours from now on: the slots that show it are written anew. How many there were.
    pub(crate) fn became_ours(&self, object: usize, address: u64) -> usize {
        let mut n = 0;
        for shard in &self.shows {
            let slots: Vec<(u32, u32, Says)> = {
                let mut shard = shard.0.lock().unwrap_or_else(|e| e.into_inner());
                // (Slots that show something else by now are forgotten on the way.)
                shard.retain(|&slot, s| s.turn.wrapping_sub(self.turns[slot as usize].load(Relaxed)) < 1 << 31);
                let of = shard.iter().filter(|(_, s)| s.what != 0 && (s.what == object as u64 || s.what == address));
                of.map(|(&slot, s)| (slot, s.turn, s.says.clone())).collect()
            };
            for (slot, turn, r) in &slots {
                {
                    let _making = self.places.making(*slot);
                    // (The engine may have written another view into it since: that one stays. From Tequila 0.8, by Ememas07.)
                    if !self.there(*slot, *turn) {
                        continue;
                    }
                    self.describe(*slot, r);
                    n += 1;
                }
                self.tell_borrowers(*slot);
            }
        }
        n
    }

    /// Something is done with the texture of an object for the first time: the slots that were to show it do from now on.
    pub(crate) fn born(&self, object: usize) {
        let Some(all) = self.unborn().remove(&object) else { return };
        self.anew(object, all);
    }

    /// What shaders write in place of a depth texture came or went: the slots that are to show it do now, or show nothing until it comes again.
    pub(crate) fn twins_turned(&self, object: usize) {
        // (Each writes itself into the book again: [`Self::own_beside`].)
        let Some(mut all) = self.beside().remove(&object) else { return };
        // (One of another texture that had the address before is none of this one's: asked for by its shape, it would send this one away.)
        let tex = self.textures.get(object);
        all.retain(|v| tex.as_ref().is_some_and(|t| t.fits(&Shape::of(&v.shape))));
        self.anew(object, all);
        // Copies of them from before show what they did then.
        self.went.fetch_add(1, Release);
    }

    fn anew(&self, object: usize, all: Vec<Unborn>) {
        for v in all {
            {
                let _making = self.places.making(v.slot);
                if self.turns[v.slot as usize].load(Relaxed) != v.turn {
                    continue;
                }
                self.own(v.slot, object, &v.shape, v.words.as_ref(), v.unordered);
            }
            self.tell_borrowers(v.slot);
        }
    }

    fn unborn(&self) -> MutexGuard<'_, Map<usize, Vec<Unborn>>> {
        self.unborn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn beside(&self) -> MutexGuard<'_, Map<usize, Vec<Unborn>>> {
        self.beside.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The engine wrote a view for one draw at `record`: into `slot` of the ring. `false`: the slot shows nothing.
    ///
    /// # Safety
    /// As [`Self::record`].
    pub(crate) unsafe fn transient(&self, slot: u32, record: u64) -> bool {
        self.counts.transient.fetch_add(1, Relaxed);
        // SAFETY: the caller's.
        match unsafe { self.read(record) } {
            Some(r) => {
                self.describe(slot, &r);
                true
            }
            None => {
                self.null(slot, 4);
                false
            }
        }
    }

    /// Materialize a transient draw view using the recorder's per-list 4-way buffer SRV cache
    /// ([`DrawViews`]). Reuses an existing slot in this list when the decoded read-only buffer
    /// range and its current GPU VA and backing length still match.
    ///
    /// # Safety
    /// As [`Self::record`]. `ring` belongs to this open command list.
    pub(super) unsafe fn draw_slot(&self, ring: &mut DrawViews, record: u64) -> u32 {
        // SAFETY: the caller's.
        let says = unsafe { self.read(record) };
        if let Some(ref r) = says
            && let Some(v) = self.draw_buffer(r)
        {
            // Twelve-byte texels may require a second window; UAVs must never be deduplicated.
            let cache = !v.unordered
                && !matches!(v.form, Form::Typed { texel: 12, .. })
                && v.address < super::space::SPAN
                && v.count != 0
                && (v.form != Form::Raw || (v.address & 15 == 0 && v.shift < 16 && v.stride <= u32::from(u16::MAX)));
            let key = ReadKey::of(&v);
            let four_way = matches!(ring.recent, Recent::Four(_));
            let index = key.index(four_way);
            let bit = 1u64 << index;
            let valid = ring.valid & bit != 0;
            if cache
                && valid
                && let Some(slot) = ring.recent.find(index, key)
                && self.same_buffer(slot, &v)
            {
                if u64::from(v.stride) == RECORD && v.form == Form::Raw {
                    self.records.store(v.address + u64::from(v.shift) | (v.bytes() / RECORD).min(0xffff) << 48, Relaxed);
                }
                ring.reused += 1;
                return slot;
            }
            let slot = ring.take(self, 1);
            ring.written += 1;
            self.turn(slot, None);
            self.stands(slot, v.address, v.own_bytes(), r, false);
            if self.buffer(slot, &v) && cache {
                ring.recent.insert(index, key, slot, valid);
                ring.valid |= bit;
            }
            return slot;
        }
        let slot = ring.take(self, 1);
        self.counts.transient.fetch_add(1, Relaxed);
        match says {
            Some(r) => self.describe(slot, &r),
            None => self.null(slot, 4),
        }
        slot
    }

    fn draw_buffer(&self, says: &Says) -> Option<BufferView> {
        let (words, memory, unordered) = match says {
            Says::Shader { resource, desc } | Says::Unordered { resource, desc } => match resource.what()? {
                What::Buffer { address, bytes } => {
                    let unordered = matches!(says, Says::Unordered { .. });
                    (desc.unwrap_or_else(|| whole_buffer(bytes, unordered)), address, unordered)
                }
                What::Texture { .. } => return None,
            },
            Says::Placed { unordered, resource, desc } if resource[0] == D3D12_RESOURCE_DIMENSION_BUFFER.0 as u32 => {
                (desc[..10].try_into().expect("ten"), u64::from(desc[10]) | u64::from(desc[11]) << 32, *unordered)
            }
            _ => return None,
        };
        decode::buffer(&words, unordered, self.space.title_address(memory)).ok()
    }

    /// The view at `record` as a program that takes it for raw bytes is shown it: an unordered view of `R32_UINT` texels as one of raw
    /// dwords, in `slot` of the ring. It begins on 16 bytes; the program gets the rest from [`Self::shift`]. `false`: it is no such view
    /// or the card has no raw one of it, and its own slot serves (Tequila v2.0.0 `b1cdcd88`, albiiced).
    ///
    /// # Safety
    /// As [`Self::record`].
    pub(super) unsafe fn raw_twin(&self, slot: u32, record: u64) -> bool {
        // SAFETY: the caller's.
        let Some(says) = (unsafe { self.read(record) }) else { return false };
        let Some(raw) = self.draw_buffer(&says).as_ref().and_then(raw_twin_view) else { return false };
        self.turn(slot, None);
        self.stands(slot, raw.address, raw.own_bytes(), &says, false);
        self.buffer(slot, &raw)
    }

    /// Confirms the cached slot still points at the live GPU address and capped byte length of `v`.
    #[inline]
    fn same_buffer(&self, slot: u32, v: &BufferView) -> bool {
        let va = self.space.va(v.address);
        if va == 0 || self.va(slot) != va + u64::from(v.shift) {
            return false;
        }
        let element = match v.form {
            Form::Raw => 4u64,
            Form::Typed { texel, .. } => u64::from(texel),
        };
        let room = self.space.room(v.address);
        let count = u64::from(v.count).min(room / element);
        let expected = v.own_bytes().min(count * element).min(u64::from(!UNORDERED)) as u32;
        self.len_of[slot as usize].load(Relaxed) == expected
    }

    /// The bytes a view made for one draw shows, if it is one of raw bytes for shaders to read: their address and number.
    ///
    /// # Safety
    /// As [`Self::record`].
    pub(crate) unsafe fn raw_bytes(&self, record: u64) -> Option<(u64, u64)> {
        // SAFETY: the caller's.
        let (words, memory) = match unsafe { self.read(record) }? {
            Says::Shader { resource, desc } => match resource.what()? {
                What::Buffer { address, bytes } => (desc.unwrap_or_else(|| whole_buffer(bytes, false)), address),
                What::Texture { .. } => return None,
            },
            Says::Placed { unordered: false, resource, desc } if resource[0] == D3D12_RESOURCE_DIMENSION_BUFFER.0 as u32 => {
                (desc[..10].try_into().expect("ten"), u64::from(desc[10]) | u64::from(desc[11]) << 32)
            }
            _ => return None,
        };
        let v = decode::buffer(&words, false, self.space.title_address(memory)).ok()?;
        (v.form == Form::Raw).then(|| (v.address + u64::from(v.shift), v.bytes() - u64::from(v.shift)))
    }

    /// The bytes a view shows, whatever its kind and format: their address and number. None of a texture.
    ///
    /// # Safety
    /// As [`Self::record`].
    pub(crate) unsafe fn bytes_shown(&self, record: u64) -> Option<(u64, u64)> {
        // SAFETY: the caller's.
        unsafe { self.shown_from(record) }.map(|(address, bytes, _)| (address, bytes))
    }

    /// The same from the byte on that the title's view begins with: a card's raw view begins on 16 bytes.
    ///
    /// # Safety
    /// As [`Self::record`].
    pub(crate) unsafe fn bytes_meant(&self, record: u64) -> Option<(u64, u64)> {
        // SAFETY: the caller's.
        unsafe { self.shown_from(record) }.map(|(address, bytes, shift)| (address + shift, bytes.saturating_sub(shift)))
    }

    /// Address, bytes, and how many of those lie in front of the title's.
    ///
    /// # Safety
    /// As [`Self::record`].
    unsafe fn shown_from(&self, record: u64) -> Option<(u64, u64, u64)> {
        let of = |v: decode::BufferView| (v.address, v.own_bytes(), u64::from(v.shift));
        // SAFETY: the caller's.
        let (words, memory, unordered) = match unsafe { self.read(record) }? {
            Says::Constant { address, size } => return Some((self.space.title_address(address), size.into(), 0)),
            Says::Shader { resource, desc } => (desc, resource, false),
            Says::Unordered { resource, desc } => (desc, resource, true),
            Says::Placed { unordered, resource, desc } if resource[0] == D3D12_RESOURCE_DIMENSION_BUFFER.0 as u32 => {
                let memory = self.space.title_address(u64::from(desc[10]) | u64::from(desc[11]) << 32);
                return decode::buffer(&desc[..10].try_into().expect("ten"), unordered, memory).ok().map(of);
            }
            _ => return None,
        };
        let What::Buffer { address, bytes } = memory.what()? else { return None };
        decode::buffer(&words.unwrap_or_else(|| whole_buffer(bytes, unordered)), unordered, self.space.title_address(address)).ok().map(of)
    }

    /// The texture a slot's view really shows, for people. (A slot of the ring does not say.)
    pub(crate) fn shown(&self, slot: u32) -> Option<String> {
        if Self::of_ring(slot) {
            return None;
        }
        let shard = self.keeps[slot as usize % SHARDS].0.lock().unwrap_or_else(|e| e.into_inner());
        shard.get(&slot).map(|k| match k {
            Keep::Ours(t) => format!("tex{}", t.id),
            Keep::File(t, _) => super::listing::file(t),
        })
    }

    /// The view at `record` as a program that moves 16-bit halves of it is shown it: a buffer view in a 16-bit float or signed format in
    /// the unsigned one of the same layout, in `slot` of the ring. `false`: it is no such view, its own slot serves.
    ///
    /// # Safety
    /// As [`Self::record`].
    pub(crate) unsafe fn twin(&self, slot: u32, record: u64) -> bool {
        // SAFETY: the caller's.
        let Some(mut r) = (unsafe { self.read(record) }) else { return false };
        let words = match &mut r {
            Says::Shader { desc: Some(d), .. } | Says::Unordered { desc: Some(d), .. } => &mut d[..],
            Says::Placed { desc, .. } => &mut desc[..],
            _ => return false,
        };
        let Some(unsigned) = unsigned_twin(words[0]).filter(|_| words[1] == decode::BUFFER) else { return false };
        words[0] = unsigned;
        self.describe(slot, &r);
        true
    }

    /// Whether the slot is one of the ring's.
    #[inline]
    fn of_ring(slot: u32) -> bool {
        slot >= TITLE
    }

    /// Changes whenever textures went from under the views.
    pub(crate) fn went(&self) -> u64 {
        self.went.load(Relaxed)
    }

    /// The number of the frame.
    pub(crate) fn now(&self) -> u64 {
        self.frame.load(Relaxed)
    }

    /// Buffer views whose memory nobody has said anything about since they were written show the title's own memory from now on.
    pub(crate) fn settle(&self) {
        if !self.any_bare.swap(false, Relaxed) {
            return;
        }
        let bare = {
            let mut bare = self.bare.lock().unwrap_or_else(|e| e.into_inner());
            // (The buffer of the newest ones may be about to be announced.)
            let (old, new): (Vec<_>, Vec<_>) = bare.drain(..).partition(|b| b.0.elapsed() >= ANNOUNCED);
            if !new.is_empty() {
                self.any_bare.store(true, Relaxed);
            }
            *bare = new;
            old
        };
        for (_, slot, turn, says) in bare {
            {
                let _making = self.places.making(slot);
                if self.turns[slot as usize].load(Relaxed) != turn {
                    continue;
                }
                self.counts.loose.fetch_add(1, Relaxed);
                self.describe_with(slot, &says, true);
            }
            self.tell_borrowers(slot);
        }
    }

    /// A buffer has got memory of the card's where the title's own was shown ([`Space::hold`]): its views, which were written before the engine said
    /// that it made it, are written again.
    pub(crate) fn moved(&self, address: u64, len: u64) {
        let of: Vec<_> = {
            let mut loose = self.loose.lock().unwrap_or_else(|e| e.into_inner());
            loose.extract_if(.., |([at, bytes], ..)| *at < address + len && address < *at + (*bytes).max(1)).collect()
        };
        for (_, slot, turn, says) in of {
            {
                let _making = self.places.making(slot);
                if self.turns[slot as usize].load(Relaxed) != turn {
                    continue;
                }
                self.counts.moved.fetch_add(1, Relaxed);
                self.describe_with(slot, &says, false);
            }
            self.tell_borrowers(slot);
        }
    }

    fn described_buffer(&self, slot: u32, words: &[u32; 10], unordered: bool, memory: u64, says: &Says, last: bool) {
        self.one_more(&self.counts.buffers, |w| &w.buffers);
        match decode::buffer(words, unordered, memory) {
            Ok(v) => {
                self.stands(slot, v.address, v.own_bytes(), says, last);
                self.buffer(slot, &v);
            }
            Err(why) => {
                if why != Why::Empty {
                    self.why(&format!("a buffer view: {why:?}, format {}", words[0]));
                }
                self.null(slot, decode::BUFFER);
            }
        }
    }

    /// A view of a texture the game draws into.
    pub(super) fn own(&self, slot: u32, object: usize, shape: &[u32; 14], words: Option<&[u32; 10]>, unordered: bool) {
        self.counts.ours.fetch_add(1, Relaxed);
        let mut tex = self.textures.fitting(object, shape);
        if tex.is_none() {
            let nothing = || self.null(slot, words.map_or(4, |w| w[1].clamp(2, 10)));
            if !Self::of_ring(slot) {
                let turn = self.turn(slot, None);
                nothing();
                let mut unborn = self.unborn();
                // (Whoever makes it now puts it into the books first and looks here after that.)
                tex = self.textures.fitting(object, shape);
                if tex.is_none() {
                    let its = unborn.entry(object).or_default();
                    if its.len() > 64 {
                        its.retain(|v| self.turns[v.slot as usize].load(Relaxed) == v.turn);
                    }
                    its.push(Unborn { slot, turn, shape: *shape, words: words.copied(), unordered });
                    return;
                }
            } else if unordered {
                // (The draw this view is for writes it.)
                tex = self.textures.of(object, shape);
            } else {
                return nothing();
            }
        }
        let asked = words;
        match tex.as_ref().and_then(|t| t.view(words, unordered)) {
            Some((words, part)) => {
                let tex = tex.expect("it has a view");
                if unordered && tex.has_beside() {
                    return self.own_beside(slot, object, shape, asked, &tex, &words, part.plane);
                }
                self.turn(slot, Some(Keep::Ours(tex.clone())));
                self.texture(slot, &tex.resource, Some(&words), unordered);
                if Self::of_ring(slot) {
                    self.texture_of[slot as usize].store(tex.id, Relaxed);
                }
            }
            None => {
                self.turn(slot, None);
                self.why(&format!(
                    "a view the texture does not have: unordered {unordered}, words {:?} of {:?}",
                    words.map(|w| &w[..6]),
                    tex.map(|t| (t.title, t.format))
                ));
                self.null(slot, words.map_or(4, |w| w[1].clamp(2, 10)));
            }
        }
    }

    /// A view for shaders' writes of a depth texture (`words`: as the card takes them, of plane `plane`): it shows what they write in its place, if that
    /// is there. A draw's own view says that it is written now. One in a slot of the title's says nothing until a write barrier or ring view arrives.
    #[allow(clippy::too_many_arguments)]
    fn own_beside(&self, slot: u32, object: usize, shape: &[u32; 14], asked: Option<&[u32; 10]>, tex: &Arc<Tex>, words: &[u32; 10], plane: u32) {
        if Self::of_ring(slot) {
            self.textures.to_write(object, tex);
        }
        let turn = self.turn(slot, Some(Keep::Ours(tex.clone())));
        if !Self::of_ring(slot) {
            let mut all = self.beside();
            let its = all.entry(object).or_default();
            its.retain(|v| v.slot != slot && self.turns[v.slot as usize].load(Relaxed) == v.turn);
            its.push(Unborn { slot, turn, shape: *shape, words: asked.copied(), unordered: true });
        }
        // (In this order: whoever makes them or takes them away does that first and looks into the book then. They are held until the view is written.)
        let twins = tex.twins();
        match twins.as_ref().and_then(|t| t.plane(plane)) {
            Some(twin) => {
                self.texture(slot, twin, Some(words), true);
                if Self::of_ring(slot) {
                    self.texture_of[slot as usize].store(tex.id, Relaxed);
                }
            }
            None => self.nothing(slot, true, words[1].clamp(2, 10)),
        }
    }

    /// A view of a texture the title streams or loads, by its handle: what there is of it now, and what comes. (Whoever writes a persistent slot has
    /// [`Places::making`] of it, and whoever brings a texture waits for that.)
    fn streamed(&self, slot: u32, handle: u64, words: Option<&[u32; 10]>) {
        self.counts.files.fetch_add(1, Relaxed);
        self.release_copy(slot);
        let no_view = || self.why_of("a view the file's texture does not have", || format!("slot {slot}: {words:?} of {handle:#x}"));
        if Self::of_ring(slot) {
            match self.files.now(handle, words, BRING) {
                Some(t) => {
                    self.texture(slot, t.resource(), Some(&t.words), false);
                    self.past(Keep::File(t, None));
                }
                None => {
                    no_view();
                    self.null(slot, words.map_or(4, |w| w[1].clamp(2, 10)));
                }
            }
            return;
        }
        let turn = self.turns[slot as usize].fetch_add(1, Relaxed) + 1;
        self.whose[slot as usize].store(handle, Release);
        self.waits[slot as usize].fetch_and(!WRITTEN, Release);
        let now = self.files.view(handle, slot, turn, words);
        if matches!(now, Seen::Here { what: None, .. }) {
            no_view();
        }
        if !matches!(now, Seen::Here { what: Some(_), .. }) {
            // (A picture of the same kind stays until then. What else was in this place before, a buffer or constants, is no picture for a program.)
            let asked = words.map(|w| w[1].clamp(2, 10));
            let is = u32::from(self.kind_of[slot as usize].load(Relaxed));
            if asked.map_or(!(2..=10).contains(&is), |asked| asked != is) {
                self.null(slot, asked.unwrap_or(4));
            }
        }
        self.see(slot, now);
    }

    /// The slot shows what there is of its texture just now, or waits for it.
    fn see(&self, slot: u32, now: Seen) {
        match now {
            Seen::Here { what, coming } => self.show(slot, what, coming),
            // (Until then it shows what it did: as a rule the same texture with fewer levels, or nothing.)
            Seen::Coming => self.waits_for(slot, true),
            Seen::Nothing => self.show(slot, None, false),
        }
    }

    /// Something came to the slot: whether it waits for more.
    fn waits_for(&self, slot: u32, coming: bool) {
        let waits = &self.waits[slot as usize];
        let w = waits.load(Relaxed);
        let came = (w / CAME + 1) % COUNTED * CAME;
        waits.store(came | if coming { COMING | WORTH | w & WRITTEN } else { 0 }, Release);
    }

    /// A view of a texture the title fills itself, in memory of its own.
    fn in_memory(&self, slot: u32, address: u64, shape: &[u32; 14], words: Option<&[u32; 10]>) {
        match self.files.plain(address, shape) {
            Some(handle) => self.streamed(slot, handle, words),
            None => {
                self.turn(slot, None);
                self.why_of("a texture in the title's memory that nobody can lay out", || format!("slot {slot}: {address:#x}, {shape:x?}"));
                self.null(slot, words.map_or(4, |w| w[1].clamp(2, 10)));
            }
        }
    }

    /// A slot shows this texture of the files from now on (`None`: nothing). `coming`: one it waits for is on its way.
    fn show(&self, slot: u32, what: Option<FileTexture>, coming: bool) {
        let (levels, fading) = self.fades.as_ref().map_or((None, false), |f| f.show(self, slot, what.as_ref()));
        if !fading {
            match &what {
                Some(t) => self.texture(slot, t.resource(), Some(&t.words), false),
                None => self.emptied(slot),
            }
        }
        // (One of ours it showed until now is let go: no list that copies this slot holds that any more.)
        self.texture_of[slot as usize].store(0, Relaxed);
        let before = {
            let mut shard = self.keeps[slot as usize % SHARDS].0.lock().unwrap_or_else(|e| e.into_inner());
            match what {
                Some(t) => shard.insert(slot, Keep::File(t, levels)),
                None => shard.remove(&slot),
            }
        };
        self.waits_for(slot, coming);
        if let Some(k) = before {
            self.past(k);
        }
    }

    /// Whether the slot waits for a texture of the files that is worth waiting for ([`Self::bring`]),
    /// or has an active mip fade that a named read must finish immediately.
    #[inline]
    pub(crate) fn is_coming(&self, slot: u32) -> bool {
        self.waits.get(slot as usize).is_some_and(|w| w.load(Acquire) & WORTH != 0 || self.read_by_name(slot))
    }

    /// The view in `slot` is about to be read by work the engine may do only once: it copies a tile of a map out of a texture it has just loaded, and
    /// lets go of that one. (On the console the bytes are there by then; here they go to the card first.) So a texture whose bytes are on their way
    /// is waited for, up to [`BRING`] and by one alone; one that is not there at all is not.
    pub(crate) fn bring(&self, slot: u32) {
        let began = Instant::now();
        let waits = &self.waits[slot as usize];
        let now = waits.load(Acquire);
        if now & WORTH == 0 {
            return self.finish_fade(slot);
        }
        let first = now / CAME;
        // (One the title writes itself may be written faster than it is brought. The next to come may have been read before the last write, the one
        // behind it was not: nobody waits for a third.)
        let there = |w: u8| w & COMING == 0 || w & WRITTEN != 0 && (w / CAME + COUNTED - first) % COUNTED >= 2;
        let came = self.files.wait(BRING, || there(waits.load(Acquire)));
        let took = began.elapsed().as_micros() as u64;
        let c = &self.counts;
        let n = if came { &c.brought } else { &c.without }.fetch_add(1, Relaxed);
        c.bringing.fetch_add(took, Relaxed);
        c.bringing_most.fetch_max(took, Relaxed);
        slow::spent(On::Textures, began.elapsed());
        if !came {
            let w = waits.fetch_and(!WORTH, Release);
            if n < 12 {
                tracing::info!("PC renderer: slot {slot} ({w:#x}) was waited for in vain: {}", self.files.said_of(slot));
            }
        }
        self.finish_fade(slot);
    }

    /// The engine wrote sampler `slot`.
    ///
    /// # Safety
    /// `record` is a sampler record of the engine's heap, readable for 16 bytes.
    pub(crate) unsafe fn sampler_record(&self, slot: u32, record: u64) {
        self.counts.samplers.fetch_add(1, Relaxed);
        // SAFETY: the caller's.
        match self.described.read(&unsafe { get::<samplers::Record>(record as usize) }) {
            Some(words) if slot < SAMPLERS => {
                samplers::wrote(slot, words);
                self.sampler(slot, words);
            }
            _ => self.why("a sampler record that is none"),
        }
    }

    /// Copies views into a row of the ring that programs see.
    #[inline]
    pub(crate) fn copy(&self, to: u32, from: u32, count: u32) {
        // SAFETY: slots of our own heaps, the source the plain one.
        unsafe { self.device.CopyDescriptorsSimple(count, self.seen.at(to), self.plain.at(from), D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) };
        for n in 0..count as usize {
            self.texture_of[to as usize + n].store(self.texture_of[from as usize + n].load(Relaxed), Relaxed);
            self.kind_of[to as usize + n].store(self.kind_of[from as usize + n].load(Relaxed), Relaxed);
        }
    }

    /// Textures that nobody keeps any more (`came`: those since the last frame) go for good as soon as no slot of the ring shows them. A view made for a
    /// draw is written over some frames later, when its block comes round again, and only where something else needs room there: until then whoever has
    /// its number reads what was there, and the card is lost if that is gone. And not before [`kept`] frames: a list may name one itself, as a target or
    /// for a copy, and whoever let go of it last may have done so with that list just written.
    fn forget(&self, now: u64, came: Vec<textures::Left>) {
        let mut left = self.left.lock().unwrap_or_else(|e| e.into_inner());
        left.extend(came.into_iter().map(|l| (now, l)));
        let over = |since: u64| since + kept() <= now;
        let these: Vec<u32> = left.iter().filter(|(since, _)| over(*since)).map(|(_, l)| l.id).collect();
        if these.is_empty() {
            return;
        }
        let shown = self.empty(&these, false);
        let (stay, go): (Vec<_>, Vec<_>) = left.drain(..).partition(|(since, l)| !over(*since) || shown.contains(&l.id));
        *left = stay;
        // (Released outside the lock.)
        drop(left);
        drop(go);
    }

    /// Slots of the ring that show textures with these numbers show nothing from now on. Which are shown still: some of their slots are in blocks that
    /// lists have, or are about to take. `through`: no list is begun, and the card is through with all that were.
    fn empty(&self, these: &[u32], through: bool) -> HashSet<u32> {
        /// So many blocks ahead of the next one are not touched: somebody may take them while this goes through the others.
        const AHEAD: u64 = 64;
        let mut shown = HashSet::new();
        let mut is = vec![false; these.iter().max().map_or(0, |&most| most as usize + 1)];
        these.iter().for_each(|&id| is[id as usize] = true);
        let ((next, free), count) = (self.blocks.free(), self.blocks.count);
        for ahead in 0..count {
            for slot in (0..BLOCK).map(|n| Self::ring_slot((next + ahead) % count, n)) {
                let texture = self.texture_in(slot);
                if !is.get(texture as usize).is_some_and(|&is| is) {
                } else if through || ((AHEAD..free).contains(&ahead) && self.blocks.free().0 < next + AHEAD) {
                    self.emptied(slot);
                } else {
                    shown.insert(texture);
                }
            }
        }
        shown
    }

    pub(crate) fn frame(&self) {
        let now = self.frame.fetch_add(1, Relaxed) + 1;
        if let Some(fades) = &self.fades {
            fades.advance(self);
        }
        self.places.frame();
        self.vacate(now);
        self.look_through(now);
        self.blocks.frame();
        {
            let mut c = self.copies.lock().unwrap_or_else(|e| e.into_inner());
            c.frame(now);
        }
        let mut done = Vec::new();
        {
            let mut old = self.old.lock().unwrap_or_else(|e| e.into_inner());
            while old.front().is_some_and(|(since, _)| since + kept() <= now) {
                done.extend(old.pop_front());
            }
        }
        // (Released outside the lock: the last holder of a texture frees it.)
        drop(done);
        self.forget(now, textures::left(|_| true));
        self.files.frame();
    }

    /// Counts why something shows nothing, and says the first few whole.
    fn why_of(&self, why: &'static str, what: impl FnOnce() -> String) {
        let first = self.nulls.lock().unwrap_or_else(|e| e.into_inner()).get(why).is_none_or(|n| *n < 4);
        if first {
            tracing::info!(what = what(), why, "PC renderer: a view that shows nothing (counted from here on)");
        }
        self.why(why);
    }

    /// Counts why something shows nothing.
    pub(crate) fn why(&self, why: &str) {
        let mut n = self.nulls.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = n.get_mut(why) {
            *c += 1;
        } else if n.len() < 200 {
            n.insert(why.to_owned(), 1);
        }
    }

    pub(crate) fn line(&self) -> String {
        let c = &self.counts;
        let rays = self.structures_line();
        let mut n: Vec<(String, u64)> = self.nulls.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(k, v)| (k.clone(), *v)).collect();
        n.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
        n.truncate(12);
        let (unborn, its, written) = self.unborn().values().fold((0, 0, 0), |(n, all, uav), v| (n + 1, all + v.len(), uav + usize::from(v.iter().any(|v| v.unordered))));
        format!(
            "views: {} own slots of borrowers emptied, {} slots found with a texture they did not keep; {} textures ({} MiB) ended with a place that was given back; {unborn} textures nothing was done with yet have {its} ({written} have some for shaders to write); {} records written (highest number {}, {} past the title's slots; {} by the emulation, for want of room; {} kinds of placed textures), {} places of ready tables ({} of them another record's, {} given views of their own when that one changed): {} of buffers, {} of constants ({} off 256 bytes; {} copied, {} KiB), {} of our textures, {} of file textures without memory, {} of others ({} shown; {} waited for by the work that reads them, {} of them in vain, {:.1} ms in all, the longest {:.1}), {} samplers, {} for one draw, {} of memory without a buffer, {} constants without a short address; {rays}; ring: at most {} of {} blocks in a frame, {} too many; showing nothing: {n:?}",
            c.vacated.load(Relaxed),
            c.stale.load(Relaxed),
            c.ended.load(Relaxed),
            c.ended_bytes.load(Relaxed) >> 20,
            c.all(&c.records, |w| &w.records),
            c.highest.load(Relaxed),
            c.beyond.load(Relaxed),
            c.no_room.load(Relaxed),
            self.shapes.len(),
            c.all(&c.entries, |w| &w.entries),
            c.all(&c.same, |w| &w.same),
            c.given.load(Relaxed),
            c.all(&c.buffers, |w| &w.buffers),
            c.all(&c.constants, |w| &w.constants),
            c.off.load(Relaxed),
            c.copied.load(Relaxed),
            c.copied_bytes.load(Relaxed) >> 10,
            c.ours.load(Relaxed),
            c.empty.load(Relaxed),
            c.files.load(Relaxed),
            c.files_shown.load(Relaxed),
            c.brought.load(Relaxed) + c.without.load(Relaxed),
            c.without.load(Relaxed),
            c.bringing.load(Relaxed) as f64 / 1000.0,
            c.bringing_most.load(Relaxed) as f64 / 1000.0,
            c.samplers.load(Relaxed),
            c.transient.load(Relaxed),
            c.loose.load(Relaxed),
            c.long.load(Relaxed),
            self.blocks.most.load(Relaxed),
            self.blocks.count,
            self.blocks.over.load(Relaxed),
        )
    }
}

impl Shows for Views {
    fn there(&self, slot: u32, turn: u32) -> bool {
        self.turns[slot as usize].load(Relaxed) == turn
    }

    fn arrived(&self, slot: u32, turn: u32, now: &dyn Fn() -> Seen) {
        {
            let _making = self.places.making(slot);
            if !self.there(slot, turn) {
                return;
            }
            let now = now();
            if matches!(now, Seen::Here { what: None, .. }) {
                self.why("a view the file's texture does not have, now that it is there");
            }
            self.see(slot, now);
        }
        self.counts.files_shown.fetch_add(1, Relaxed);
        self.tell_borrowers(slot);
    }

    fn left(&self, slot: u32, turn: u32) {
        {
            let _making = self.places.making(slot);
            if !self.there(slot, turn) {
                return;
            }
            self.turn(slot, None);
            self.emptied(slot);
        }
        self.tell_borrowers(slot);
    }

    fn awaited(&self, slot: u32, turn: u32, now: &dyn Fn() -> bool) {
        let _making = self.places.making(slot);
        if self.there(slot, turn) && now() {
            self.waits[slot as usize].fetch_or(COMING | WORTH | WRITTEN, Release);
        }
    }

    fn gave_up(&self, slot: u32, turn: u32, now: &dyn Fn() -> bool) {
        let _making = self.places.making(slot);
        if self.there(slot, turn) && now() {
            self.waits[slot as usize].fetch_and(!(COMING | WORTH), Release);
        }
    }
}

/// What the engine does with its textures is told to the books of ours.
impl Hears for Views {
    fn made(&self, object: usize, address: u64, drawn: bool) {
        if drawn {
            self.textures.make_room();
            self.textures.made_at(address, object);
        }
        if !files::is_handle(address) {
            self.files.memory_written(address);
        }
    }

    fn written(&self, object: usize, address: u64) {
        if self.textures.get(object).is_some() {
            self.why_of("a texture of ours that the title writes itself", || format!("{object:#x}: {:?}", resources::what(object)));
        }
        self.files.memory_written(address);
    }

    fn asked(&self, object: usize) {
        self.textures.asked(object);
    }

    fn gone(&self, object: usize, address: u64, _: bool) {
        self.unborn().remove(&object);
        self.beside().remove(&object);
        self.textures.let_go(object, address);
        if files::is_handle(address) {
            self.files.object_gone(address);
        } else {
            self.files.memory_left(address);
        }
    }
}

/// Writes the engine's records of views and samplers for its device ([`super::device`]).
pub(crate) struct Writer {
    views: Arc<Views>,
    /// Where the engine keeps the address of its first persistent record.
    first: usize,
}

impl Writer {
    pub(crate) fn new(views: Arc<Views>, first: usize) -> Writer {
        Writer { views, first }
    }

    /// `record`: the 32 bytes the engine has for the view (0: none).
    fn write(&self, record: u64, words: impl FnOnce(u32) -> Option<Words>) {
        if record == 0 {
            return;
        }
        // SAFETY: a variable of the engine's.
        let first = unsafe { get::<u64>(self.first) };
        let place = record.wrapping_sub(first) / 32;
        let origin = if first != 0 && place < u64::from(TITLE) { place as u32 } else { records::NOWHERE };
        // (There is no room for what it says: then it says nothing, and not what stood there before.)
        let words = words(origin).unwrap_or_else(|| {
            self.views.counts.no_room.fetch_add(1, Relaxed);
            [0; 8]
        });
        // SAFETY: as said above.
        unsafe { (record as *mut Words).write_unaligned(words) };
    }

    pub(super) fn constants(&self, record: u64, address: u64, size: u32) {
        self.write(record, |origin| Some(records::constants(address, size, origin)));
    }

    /// A view of the object at `resource` (0: of nothing).
    pub(super) fn of_object(&self, record: u64, unordered: bool, resource: usize, desc: Option<&[u32; 10]>) {
        self.write(record, |origin| records::of_object(unordered, Name::of(resource), desc, origin));
    }

    /// A view of memory without an object: `resource` describes what lies there, its address stands behind the ten words of `desc`.
    pub(super) fn placed(&self, record: u64, unordered: bool, resource: &[u32; 14], desc: &[u32; 16]) {
        self.write(record, |origin| records::placed(&self.views.shapes, unordered, resource, desc, origin));
    }

    /// A sampler, for which the engine has 16 bytes.
    pub(super) fn sampler(&self, record: u64, desc: &[u32; 27]) {
        if record == 0 {
            return;
        }
        let words = self.views.described.record(desc).unwrap_or_else(|| {
            self.views.why("a sampler for which there is no room");
            [0; 4]
        });
        // SAFETY: the engine's place for it.
        unsafe { (record as *mut samplers::Record).write_unaligned(words) };
    }

    pub(super) fn copied(&self, to: u64, from: u64, count: u32) {
        // SAFETY: records of the engine's, as many as it says; what lies in its persistent heap is told as if it had been written there.
        unsafe {
            std::ptr::copy(from as *const Words, to as *mut Words, count as usize);
            let first = get::<u64>(self.first);
            for record in (0..u64::from(count)).map(|i| to + 32 * i) {
                let place = record.wrapping_sub(first) / 32;
                if first != 0 && place < u64::from(TITLE) {
                    self.views.entry(place as u32, record);
                }
            }
        }
    }
}

/// See [`Views::texels`].
fn texels(device: &ID3D12Device) -> [u128; 2] {
    let read = D3D12_FORMAT_SUPPORT1_BUFFER;
    let mut can = [0; 2];
    for format in 1..128 {
        let mut s = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: DXGI_FORMAT(format), ..Default::default() };
        let size = size_of_val(&s) as u32;
        // SAFETY: a plain question, with room for the answer. (It is refused for numbers that are no formats.)
        if unsafe { device.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT, (&raw mut s).cast(), size) }.is_ok() {
            for (can, needs) in can.iter_mut().zip([read, read | D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW]) {
                *can |= u128::from(s.Support1.0 & needs.0 == needs.0) << format;
            }
        }
    }
    can
}

/// A whole buffer as raw bytes, in a view's words.
fn whole_buffer(bytes: u64, unordered: bool) -> [u32; 10] {
    let mut w = [0u32; 10];
    (w[0], w[1], w[8]) = (39, decode::BUFFER, 1);
    w[if unordered { 4 } else { 6 }] = (bytes / 4).min(u64::from(u32::MAX)) as u32;
    w
}

pub(crate) mod structures;
mod whole;

/// The raw view of the same bytes as an unordered view of `R32_UINT` texels on four bytes: from the multiple of 16 at or before it,
/// as `decode::buffer` lays out the title's own raw views (Tequila v2.0.0 `b1cdcd88`, albiiced).
fn raw_twin_view(v: &BufferView) -> Option<BufferView> {
    if !v.unordered || v.form != (Form::Typed { format: DXGI_FORMAT_R32_UINT.0 as u32, texel: 4 }) || v.address % 4 != 0 {
        return None;
    }
    let shift = (v.address % 16) as u32;
    Some(BufferView { unordered: true, form: Form::Raw, address: v.address - u64::from(shift), count: v.count + shift / 4, shift, stride: 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::testgpu::Gpu;
    use crate::render::testpaper::Paper;

    const NOTHING: Says = Says::Constant { address: 0, size: 0 };

    /// The views and all they need, on a card of paper.
    fn on_paper() -> (Arc<Space>, Arc<Textures>, Arc<Files>, Arc<Views>) {
        let device = Paper::new().device;
        let space = Arc::new(Space::new(&device).expect("space"));
        let textures = Arc::new(Textures::new(&device).expect("textures"));
        let tables = Arc::new(Mapped::new(&device, WORDS + 65536).expect("tables"));
        let files = Files::new(&device).expect("the books");
        let v = Views::new(&device, space.clone(), textures.clone(), tables, files.clone()).expect("views");
        (space, textures, files, v)
    }

    #[test]
    fn blocks_go_round_and_say_when_they_are_too_few() {
        let b = Blocks::new(4);
        assert_eq!((b.take(), b.take(), b.take(), b.take()), (0, 1, 2, 3));
        assert_eq!(b.over.load(Relaxed), 0);
        assert_eq!((b.take(), b.over.load(Relaxed)), (0, 1));
        // A frame's blocks are free again when the frames after it have passed.
        (0..RING_FRAMES).for_each(|_| b.frame());
        assert_eq!((b.take(), b.over.load(Relaxed), b.most.load(Relaxed)), (1, 2, 5));
        b.frame();
        assert_eq!((b.take(), b.over.load(Relaxed)), (2, 2));
    }

    /// The heaps, the views every signature has, and buffer views of every kind, with the debug layer's agreement.
    #[test]
    fn the_heap_holds_views_the_card_accepts() {
        let Some(gpu) = Gpu::get() else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("space"));
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
        let began = Instant::now();
        let v = Views::new(&gpu.device, space.clone(), textures, tables.clone(), Files::new(&gpu.device).expect("the books")).expect("views");
        println!("the heaps stand after {:?}", began.elapsed());
        let address = (9u64 << 30) + 0x1_2340;
        space.hold(address, 65536).expect("held");
        for (slot, words, unordered) in [
            (3, [0, 1, 0x1688, 0, 3, 0, 10, 20, 0, 0], false),
            (4, [39, 1, 1, 0, 100, 0, 0, 0, 1, 0], true),
            (5, [10, 1, 0x1688, 0, 2, 0, 100, 0, 0, 0], false),
            (6, [42, 1, 2, 0, 100, 0, 0, 0, 0, 0], true),
            (7, whole_buffer(65536, false), false),
        ] {
            v.described_buffer(slot, &words, unordered, address, &NOTHING, false);
        }
        v.constants(8, address & !255, 300, &NOTHING, false);
        v.constants(9, address + 4, 300, &NOTHING, false);
        v.described_buffer(10, &[71, 1, 0, 0, 0, 0, 5, 0, 0, 0], false, address, &NOTHING, false);
        assert_eq!((v.word(3, true), v.word(3, false), v.word(5, true)), (3 | 3 << 28, 3, 5));
        assert_eq!((v.va(3), v.va(9), v.va(10)), (space.va(address) + 3 * 20, 0, 0));
        // Constants up high are named by an address the short form has room for, and can still be named by their slot.
        let short = space.short(address & !255, 300).expect("a short address");
        assert!(v.is_short(8) && !v.is_short(9) && !v.is_short(3));
        assert_eq!((v.word(8, false), v.word(8, true), v.slot_word(8, true), v.va(8)), (short_word(short), short_word(short), 8, space.va(address & !255)));
        // The words of a ready table that begins at record 3, as programs read them.
        for packed in [false, true] {
            let read = gpu.read_buffer(&tables.resource, Views::table(3, packed), 6 * 4);
            let words: Vec<u32> = read.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
            assert_eq!(words, (3..9).map(|n| v.word(n, packed)).collect::<Vec<_>>());
        }
        v.copy(Views::ring_slot(2, 7), 3, 5);
        v.sampler(127, &[0x55, 1, 2, 3, 0, 16, 1, 0, 0, 0, 0, 0, 0x4480_0000]);
        gpu.run(|l| {
            // SAFETY: heaps of ours on a list of ours.
            unsafe { l.SetDescriptorHeaps(&v.heaps()) };
        });
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
        println!("{}", v.line());
    }

    /// The engine keeps copies of a view's record for longer than what it is a view of, and the object's place has another one by then: a buffer in
    /// place of a depth texture's stencil took the card down, a buffer in place of a buffer would be shown as it.
    #[test]
    fn a_record_shows_nothing_of_what_came_after_its_object() {
        use crate::render::resources::tests::{another_at, buffer, plain};
        let Some(gpu) = Gpu::get() else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("space"));
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
        let v = Views::new(&gpu.device, space.clone(), textures.clone(), tables, Files::new(&gpu.device).expect("the books")).expect("views");
        let memory = 9u64 << 30;
        space.hold(memory, 65536).expect("held");
        let depth = [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 20, 1, 0, 0, 2, 0];
        let (stencil, texels) = ([22, 4, 0x1688, 0, 0, 1, 0, 0, 0, 0], [41, 1, 0x1688, 0, 0, 0, 16, 0, 0, 0]);
        for (object, words) in [(plain(depth, 0x5000_0000), stencil), (buffer(memory, 4096), texels)] {
            let record = records::of_object(false, Name::of(object), Some(&words), 60).expect("room");
            let at = record.as_ptr() as u64;
            textures.of(object, &depth).expect("a texture").depth();
            // SAFETY: a record of the test's.
            unsafe { v.record(60, at) };
            let shown = (v.shown(60).is_some(), v.va(60));
            assert_eq!(shown, if words == stencil { (true, 0) } else { (false, space.va(memory)) });
            textures.let_go(object, 0x5000_0000);
            assert_eq!(crate::render::objects::tests::call!(object, 0x10), 0);
            // Gone, and then with a buffer in its place.
            for next in [false, true] {
                if next {
                    another_at(object, memory, 4096);
                    assert!(resources::what(object).is_some());
                }
                // SAFETY: as above.
                unsafe {
                    v.record(60, at);
                    assert_eq!((v.shown(60), v.va(60), v.raw_bytes(at), v.bytes_shown(at)), (None, 0, None, None));
                }
            }
        }
        assert_eq!(gpu.complaints(), Vec::<String>::new());
        // SAFETY: a plain question.
        unsafe { gpu.device.GetDeviceRemovedReason() }.expect("the card is there");
    }

    /// A texture whose last holder lets go of it with a list just written that names it: no slot shows it, and it stays for the frames all the same. After
    /// them it stays as long as a slot of the ring shows it.
    #[test]
    fn what_nobody_keeps_any_more_stays_for_its_frames() {
        let (_, _, _, v) = on_paper();
        let there = |id: u32| v.left.lock().unwrap().iter().any(|(_, l)| l.id == id);
        // (Numbers no texture of another test has.)
        let [one, other] = [70_001, 70_002];
        let slot = Views::ring_slot(1, 0);
        v.texture_of[slot as usize].store(other, Relaxed);
        v.forget(100, vec![textures::Left::of(one), textures::Left::of(other)]);
        for now in 101..100 + FRAMES {
            v.forget(now, vec![]);
            assert!(there(one) && there(other), "gone in frame {now}");
        }
        v.forget(100 + FRAMES, vec![]);
        assert!(!there(one) && there(other));
        v.texture_of[slot as usize].store(0, Relaxed);
        v.forget(101 + FRAMES, vec![]);
        assert!(!there(other));
    }

    /// The engine gives up all its pictures and makes others in one frame: the old ones go first, though places still show them and frames would
    /// have to pass, if the card is through with the lists that may use them.
    #[test]
    fn what_was_given_up_makes_room_for_what_is_made() {
        let Some(gpu) = Gpu::get() else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("space"));
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
        let v = Views::new(&gpu.device, space, textures.clone(), tables, Files::new(&gpu.device).expect("the books")).expect("views");
        // Whether the lists are through, and how many were to go each time that was asked.
        let asked = Arc::new(Mutex::new((false, Vec::new())));
        let (of, who) = (Arc::downgrade(&v), asked.clone());
        textures.on_want_of_room(Box::new(move |these| {
            let mut asked = who.lock().unwrap();
            asked.1.push(these.len());
            if !asked.0 {
                return Err([0, 1]);
            }
            of.upgrade().expect("the views").let_go_of(these);
            Ok(())
        }));
        let times = || asked.lock().unwrap().1.clone();
        // The engine makes an object for another one.
        let another = || v.made(0xf000, 0x5000_0000, true);
        let shape = [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 28, 1, 0, 0, 1, 0];
        let make = |object: usize| Arc::downgrade(&textures.of(object, &shape).expect("a texture"));
        let there = |all: &[&std::sync::Weak<Tex>]| all.iter().map(|t| t.strong_count() > 0).collect::<Vec<_>>();
        let (first, second, had, stays) = (make(0x7000), make(0x8000), make(0xa000), make(0x9000));
        // One is shown in two places, one in a place that showed the other before, and one goes on being used.
        for (slot, object) in [(101, 0x7000), (102, 0x7000), (103, 0x7000), (103, 0x8000), (104, 0x9000)] {
            v.own(slot, object, &shape, None, false);
        }
        textures.let_go(0x7000, 0);
        textures.let_go(0x8000, 0);
        // It is not much, so frames may pass.
        another();
        assert_eq!((times(), there(&[&first, &second])), (vec![], vec![true; 2]));
        // It is, but the card is not through: they stay, and in this frame nobody waits again.
        textures.enough.store(1, Relaxed);
        another();
        another();
        assert_eq!((times(), there(&[&first, &second])), (vec![2], vec![true; 2]));
        assert!(v.shown(101).is_some());
        // In the next one it is, and one more was given up, which somebody else has: the others are gone before anything is made, what showed them
        // shows nothing, and copies of views from before are none any more.
        textures.frame();
        let has = had.upgrade();
        textures.let_go(0xa000, 0);
        asked.lock().unwrap().0 = true;
        let went = v.went();
        another();
        assert_eq!((times(), there(&[&first, &second, &had, &stays])), (vec![2, 3], vec![false, false, true, true]));
        assert_eq!([101, 102, 103, 104].map(|slot| v.shown(slot).is_some()), [false, false, false, true]);
        assert_ne!(v.went(), went);
        // That one waits for its frames, whether it is had until then or not.
        assert_eq!(textures.waiting.load(Relaxed), 0);
        drop(has);
        another();
        assert_eq!((times().len(), there(&[&had]), textures.given_up() > 0), (2, vec![true], true));
        (0..=FRAMES).for_each(|_| textures.frame());
        assert_eq!((times().len(), textures.waiting.load(Relaxed), there(&[&had]), textures.given_up()), (2, 0, vec![false], 0));
        // By frames alone it goes as before.
        textures.enough.store(u64::MAX, Relaxed);
        textures.let_go(0x9000, 0);
        (0..=FRAMES).for_each(|_| textures.frame());
        assert_eq!((there(&[&stays]), textures.waiting.load(Relaxed)), (vec![true], 0));
        v.turn(104, None);
        (0..=FRAMES).for_each(|_| v.frame());
        assert_eq!(there(&[&stays]), [false]);
        assert_eq!(gpu.complaints(), Vec::<String>::new());
    }

    /// What is said to be a format for buffers is one, and what is none is refused before the card hears of it.
    #[test]
    fn a_buffer_is_shown_in_the_formats_there_are_for_it() {
        let Some(gpu) = Gpu::get() else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("space"));
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
        let v = Views::new(&gpu.device, space.clone(), textures, tables, Files::new(&gpu.device).expect("the books")).expect("views");
        let address = (9u64 << 30) + 0x1_0000;
        space.hold(address, 65536).expect("held");
        let shown = |format: u32, unordered: bool| {
            let mut words = [0; 10];
            (words[0], words[1], words[if unordered { 4 } else { 6 }]) = (format, 1, 16);
            v.described_buffer(70, &words, unordered, address, &NOTHING, false);
            v.va(70) != 0
        };
        // Plain numbers and decimals, as the game's programs read and write them; a depth, a stencil, a compressed one.
        for format in [2, 6, 10, 16, 24, 26, 28, 34, 36, 41, 42, 54, 56, 57, 61, 62] {
            assert!(shown(format, false) && (format == 6 || shown(format, true)), "{format}");
        }
        for format in [19, 20, 21, 22, 40, 44, 45, 46, 47, 55, 71] {
            assert!(!shown(format, false) && !shown(format, true), "{format}");
        }
        (0..128).for_each(|format| _ = (shown(format, false), shown(format, true)));
        assert_eq!(gpu.complaints(), Vec::<String>::new());
        // SAFETY: a plain question.
        unsafe { gpu.device.GetDeviceRemovedReason() }.expect("the card is there");
    }

    /// A slot whose texture the engine streams shows what there is of it, then what comes, and nothing when the engine has given it up. The card
    /// reads the texels through the slot.
    #[test]
    fn a_slot_shows_what_its_handle_has() {
        use crate::render::files_tiles::{self as tiles, tests as painted};
        use crate::render::files::Landing;
        use crate::render::handles::{Kind, Range};
        const READS: &str = "Texture2D<float4> of : register(t0); RWByteAddressBuffer o : register(u0);
            [RootSignature(\"DescriptorTable(SRV(t0)), UAV(u0)\")] [numthreads(4, 1, 1)] void main(uint i : SV_DispatchThreadID) {
                uint4 c = uint4(of.Load(int3(i, 3, 0)) * 255.0 + 0.5); o.Store(4 * i, c.x | c.y << 8 | c.z << 16 | c.w << 24); }";
        let (Some(gpu), Some(code)) = (Gpu::get(), crate::render::pipelines::tests::compiled("cs_6_6", READS)) else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("space"));
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
        let files = Files::new(&gpu.device).expect("the books");
        let v = Views::new(&gpu.device, space.clone(), textures, tables, files.clone()).expect("views");
        let port = files.clone();
        let key = painted::described(3, 256, 256, 1, 9, 28);
        let layout = tiles::layout(&key).expect("a layout");
        let (tiled, pieces) = painted::painted(&layout, 3);
        let brought = |first: u32| {
            let size = layout.bytes_from(first);
            let of = Range { kind: Kind::Whole, desc: key, first, cpu_read: false, shifted: false, content: None };
            let handle = port.hand_out(&of);
            let at = port.read_into(handle, 0, size) as usize;
            // SAFETY: memory of the read.
            unsafe { std::ptr::copy_nonoverlapping(tiled.as_ptr(), at as *mut u8, size as usize) };
            let Landing::Texture(memory, 0) = port.landing(at, size as usize) else { panic!("no place") };
            port.bytes_landed(&memory, 0, size as usize, true);
            port.issued(handle);
            handle
        };
        let record = |handle: u64, first: u32| {
            let mut desc = [0; 16];
            (desc[0], desc[1], desc[2], desc[4], desc[5]) = (28, 4, 0x1688, first, u32::MAX);
            (desc[10], desc[11]) = (handle as u32, (handle >> 32) as u32);
            Says::Placed { unordered: false, resource: key, desc }
        };
        let out = 20u64 << 30;
        space.hold(out, 4096).expect("held");
        let signature: ID3D12RootSignature = unsafe { gpu.device.CreateRootSignature(0, &code) }.expect("a signature");
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(signature.clone())),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        // SAFETY: a program of ours with its own signature.
        let state: ID3D12PipelineState = unsafe { gpu.device.CreateComputePipelineState(&desc) }.expect("a pipeline");
        // The fourth row of the first level a slot shows.
        let reads = |slot: u32| -> Vec<u8> {
            // SAFETY: heaps, views and memory that live until the list has run.
            gpu.run(|l| unsafe {
                l.SetDescriptorHeaps(&v.heaps());
                l.SetComputeRootSignature(&signature);
                l.SetPipelineState(&state);
                l.SetComputeRootDescriptorTable(0, v.card(slot));
                l.SetComputeRootUnorderedAccessView(1, space.va(out));
                l.Dispatch(1, 1, 1);
            });
            let (buffer, at) = space.place(out).expect("memory");
            gpu.read_buffer(buffer, at, 16)
        };
        let row = |level: u32| pieces[&(level, 0)][3 * 4 * (256 >> level) as usize..][..16].to_vec();
        let counts = || [&v.counts.brought, &v.counts.without].map(|c| c.load(Relaxed));

        // On its way: whoever needs it waits.
        let coarse = brought(3);
        v.describe(50, &record(coarse, 3));
        assert!(v.is_coming(50));
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(5));
                files.settle();
            });
            v.bring(50);
        });
        assert_eq!((v.is_coming(50), counts(), reads(50)), (false, [1, 0], row(3)));
        // A finer one is on its way: until it is there the slot shows what it did.
        let fine = brought(0);
        v.describe(50, &record(fine, 0));
        assert_eq!((v.is_coming(50), reads(50)), (true, row(3)));
        files.settle();
        assert_eq!((v.is_coming(50), reads(50)), (false, row(0)));
        // It is there: seen at once, by a draw's own view as well, from the level each asks for.
        v.describe(51, &record(fine, 2));
        v.describe(Views::ring_slot(0, 0), &record(fine, 1));
        assert_eq!((v.is_coming(51), reads(51), reads(Views::ring_slot(0, 0))), (false, row(2), row(1)));
        // One that is not there, nor on its way, and one without memory.
        port.release(coarse);
        v.describe(52, &record(coarse, 3));
        v.describe(53, &record(0, 0));
        assert_eq!((v.is_coming(52), v.is_coming(53), reads(52), reads(53)), (false, false, vec![0; 16], vec![0; 16]));
        // Given up: the frames that may still read it have it.
        port.release(fine);
        (0..FRAMES - 1).for_each(|_| v.frame());
        assert_eq!(reads(50), row(0));
        v.frame();
        assert_eq!((v.shown(50), reads(50), counts()), (None, vec![0; 16], [1, 0]));
        // One the title writes itself, and faster than it is brought: whoever needs it waits for what was written before he came, and no longer.
        let at = tiled.as_ptr() as u64;
        v.describe(54, &record(at, 0));
        assert!(v.is_coming(54));
        files.settle();
        assert_eq!((v.is_coming(54), reads(54)), (false, row(0)));
        files.memory_written(at);
        assert!(v.is_coming(54));
        std::thread::scope(|s| {
            let waits = s.spawn(|| v.bring(54));
            std::thread::sleep(Duration::from_millis(2));
            for _ in 0..2 {
                files.memory_written(at);
                files.once();
            }
            waits.join().expect("he goes on");
        });
        assert_eq!((v.is_coming(54), counts()), (true, [2, 0]));
        files.settle();
        assert_eq!((v.is_coming(54), reads(54)), (false, row(0)));
        // It becomes ours while the engine writes another view into a slot that shows it: the engine's stays.
        let other = brought(2);
        files.settle();
        v.describe(55, &record(at, 0));
        let ours = std::thread::scope(|s| {
            let making = v.places.making(55);
            let ours = s.spawn(|| v.became_ours(0, at));
            std::thread::sleep(Duration::from_millis(50));
            v.describe(55, &record(other, 2));
            drop(making);
            ours.join().expect("he goes on")
        });
        assert_eq!((ours, reads(55)), (1, row(2)), "the other slot that showed it, and not this one");
        assert_eq!(gpu.complaints(), Vec::<String>::new());
    }

    /// The engine takes the place that was given back last, whatever that was. (The slot went on showing the buffer or the constants until the texture was
    /// there, to programs that read a picture.)
    #[test]
    fn a_texture_on_its_way_to_a_place_of_another_kind_is_a_picture_of_nothing() {
        use crate::render::files_tiles::{self as tiles, tests as painted};
        let (space, _, files, v) = on_paper();
        let address = 20u64 << 30;
        space.hold(address, 4096).expect("held");
        let key = painted::described(3, 256, 256, 1, 9, 28);
        let (tiled, _) = painted::painted(&tiles::layout(&key).expect("a layout"), 9);
        let mut desc = [0; 16];
        (desc[0], desc[1], desc[2], desc[5], desc[10], desc[11]) = (28, 4, 0x1688, u32::MAX, tiled.as_ptr() as u32, (tiled.as_ptr() as u64 >> 32) as u32);
        let texture = Says::Placed { unordered: false, resource: key, desc };
        let mut desc = [0; 16];
        (desc[0], desc[1], desc[2], desc[6], desc[8]) = (39, 1, 0x1688, 16, 1);
        (desc[10], desc[11]) = (address as u32, (address >> 32) as u32);
        let buffer = Says::Placed { unordered: false, resource: [1; 14], desc };
        let is = |slot: u32| (v.kind_of[slot as usize].load(Relaxed), v.va(slot) != 0, v.stands_in[slot as usize].load(Relaxed) != 0);
        v.describe(60, &buffer);
        v.describe(61, &Says::Constant { address, size: 256 });
        assert_eq!([60, 61].map(is), [(1, true, false), (13, true, false)]);
        for slot in [60, 61] {
            v.describe(slot, &texture);
            assert_eq!((v.is_coming(slot), is(slot)), (true, (4, false, false)));
        }
        files.settle();
        assert_eq!([60, 61].map(is), [(4, false, true); 2]);
        // A slot that has a picture keeps it while another one is on its way.
        files.memory_written(tiled.as_ptr() as u64);
        v.describe(60, &texture);
        assert_eq!((v.is_coming(60), is(60)), (true, (4, false, true)));
    }

    /// A screen shows a picture that is drawn, and then one of the game's files. (The slot kept the number of the first: every list with a copy of it held
    /// that one's memory for good.)
    #[test]
    fn a_slot_that_shows_a_files_texture_is_no_reader_of_the_one_before() {
        use crate::render::files_tiles::{self as tiles, tests as painted};
        let (_, textures, files, v) = on_paper();
        let shape = [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 28, 1, 0, 0, 1, 0];
        let ours = textures.of(0x7000, &shape).expect("a texture");
        v.own(60, 0x7000, &shape, None, false);
        assert_eq!(v.texture_in(60), ours.id);
        let key = painted::described(3, 256, 256, 1, 9, 28);
        let (tiled, _) = painted::painted(&tiles::layout(&key).expect("a layout"), 9);
        let mut desc = [0; 16];
        (desc[0], desc[1], desc[2], desc[5], desc[10], desc[11]) = (28, 4, 0x1688, u32::MAX, tiled.as_ptr() as u32, (tiled.as_ptr() as u64 >> 32) as u32);
        v.describe(60, &Says::Placed { unordered: false, resource: key, desc });
        // (Until it is there the slot shows the other.)
        assert_eq!((v.is_coming(60), v.texture_in(60)), (true, ours.id));
        files.settle();
        assert_eq!((v.is_coming(60), v.texture_in(60)), (false, 0));
    }

    /// Corners' positions begin on any four bytes of the game's buffers. A program reads two of them through each view.
    #[test]
    fn three_floats_are_read_wherever_they_begin() {
        const READS: &str = "Buffer<float3> of : register(t0); RWByteAddressBuffer o : register(u0);
            [RootSignature(\"DescriptorTable(SRV(t0)), UAV(u0)\")] [numthreads(1, 1, 1)] void main() { o.Store3(0, asuint(of[0])); o.Store3(12, asuint(of[1])); }";
        let (Some(gpu), Some(code)) = (Gpu::get(), crate::render::pipelines::tests::compiled("cs_6_6", READS)) else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("space"));
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
        let v = Views::new(&gpu.device, space.clone(), textures, tables, Files::new(&gpu.device).expect("the books")).expect("views");
        let out = (20u64 << 30) + 0x4000;
        space.hold(out, 4096).expect("held");
        let base = (160u64 << 30) + 0x55_0010;
        space.hold(base, 4096).expect("held");
        let all: Vec<f32> = (0..64).map(|n| n as f32 + 0.5).collect();
        // SAFETY: our own numbers.
        unsafe { space.write(base, all.as_ptr().cast(), 256) }.expect("written");
        let begins = [0u32, 1, 2, 3, 7, 20];
        for (slot, first) in (30..).zip(begins) {
            let view = BufferView { unordered: false, form: Form::Typed { format: 6, texel: 12 }, address: base + 4 * u64::from(first), count: 2, shift: 0, stride: 12 };
            assert!(v.buffer(slot, &view), "a view of floats from number {first} on");
        }
        // SAFETY: a program of ours with its own signature; heaps, views and memory that live until the list has run.
        unsafe {
            let signature: ID3D12RootSignature = gpu.device.CreateRootSignature(0, &code).expect("a signature");
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(signature.clone())),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            let state: ID3D12PipelineState = gpu.device.CreateComputePipelineState(&desc).expect("a pipeline");
            gpu.run(|l| {
                l.SetDescriptorHeaps(&v.heaps());
                l.SetComputeRootSignature(&signature);
                l.SetPipelineState(&state);
                for (n, slot) in (0..begins.len() as u32).map(|n| (n, 30 + n)) {
                    l.SetComputeRootDescriptorTable(0, v.card(slot));
                    l.SetComputeRootUnorderedAccessView(1, space.va(out) + 32 * u64::from(n));
                    l.Dispatch(1, 1, 1);
                }
            });
        }
        let (buffer, at) = space.place(out).expect("memory");
        for (n, first) in begins.into_iter().enumerate() {
            let read: Vec<f32> = gpu.read_buffer(buffer, at + 32 * n as u64, 24).as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
            assert_eq!(read, all[first as usize..][..6], "from number {first} on");
        }
        assert_eq!((v.counts.between.load(Relaxed), gpu.complaints()), (0, Vec::new()));
    }

    /// Two buffers in one 64 KiB, and views of the second that show the title's memory because nobody has said yet that it is there. The first one takes
    /// the memory along: when the second is announced its views follow. (They stayed where they were, and the card had it twice.)
    #[test]
    fn a_view_follows_its_buffer_that_a_neighbour_was_announced_before() {
        let (space, _, _, v) = on_paper();
        let piece = pieces::new(1 << 20, 0).expect("a piece") as u64;
        let memory = vec![0u64; 4 * TITLE as usize];
        let heap = memory.as_ptr() as u64;
        let device = Writer::new(v.clone(), (&raw const heap) as usize);
        let (a, b) = (piece + 256, piece + 4096);
        for (slot, address) in [(100, a), (101, b)] {
            let mut desc = [0u32; 16];
            (desc[0], desc[1], desc[2], desc[4], desc[6], desc[8]) = (39, 1, 0x1688, 0, 16, 1);
            (desc[10], desc[11]) = (address as u32, (address >> 32) as u32);
            device.placed(heap + 32 * u64::from(slot), false, &[1; 14], &desc);
            // SAFETY: a record in memory of this test's.
            unsafe { v.record(slot, heap + 32 * u64::from(slot)) };
        }
        std::thread::sleep(2 * ANNOUNCED);
        v.settle();
        assert_eq!([(100, a), (101, b)].map(|(slot, at)| (space.is_shown(at), v.va(slot) == space.va(at))), [(true, true); 2]);
        // (As `Buffers::created` does it.)
        for (slot, at) in [(100, a), (101, b)] {
            if space.hold(at, 1024).expect("memory") {
                v.moved(at, 1024);
            }
            assert_eq!((space.is_shown(at), v.va(slot) == space.va(at)), (false, true), "slot {slot}");
        }
        // Nobody has anything of such a place when it is dealt out again.
        space.let_go(a, 1024);
        space.let_go(b, 1024);
        (0..10).for_each(|_| space.frame());
        assert_eq!(space.hold(b, 1024), Ok(false));
    }

    /// The engine writes a buffer's views before it says that it made it. When it takes its time they show the title's memory until then.
    #[test]
    fn a_view_follows_its_buffer_to_the_cards_memory() {
        use windows::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        let Some(gpu) = Gpu::get() else { return };
        pieces::open_with(&gpu.device).expect("a device that opens memory");
        let piece = pieces::new(16 << 20, 0).expect("a piece") as u64;
        let space = Arc::new(Space::new(&gpu.device).expect("space"));
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
        let v = Views::new(&gpu.device, space.clone(), textures, tables.clone(), Files::new(&gpu.device).expect("the books")).expect("views");
        let memory = vec![0u64; 4 * TITLE as usize];
        let heap = memory.as_ptr() as u64;
        let device = Writer::new(v.clone(), (&raw const heap) as usize);
        let at = |slot: u32| heap + 32 * u64::from(slot);
        let write = |slot: u32, address: u64| {
            let mut desc = [0u32; 16];
            (desc[0], desc[1], desc[2], desc[4], desc[6], desc[8]) = (39, 1, 0x1688, 0, 16, 1);
            (desc[10], desc[11]) = (address as u32, (address >> 32) as u32);
            device.placed(at(slot), false, &[1; 14], &desc);
            // SAFETY: a record in memory of this test's.
            unsafe { v.record(slot, at(slot)) };
        };
        let words = |slot: u32| gpu.read_buffer(&tables.resource, Views::table(slot, true), 4);
        // Two buffers in different 64 KiB, and somebody has a copy of the first one's record.
        let (a, b) = (piece + 5 * 65536 + 256, piece + 9 * 65536 + 4);
        write(100, a);
        write(101, b);
        // SAFETY: as above.
        unsafe {
            std::ptr::copy_nonoverlapping(at(100) as *const Words, at(5000) as *mut Words, 1);
            v.entry(5000, at(5000));
        }
        assert_eq!(v.of(5000), 100);
        std::thread::sleep(2 * ANNOUNCED);
        v.settle();
        let shown = [a, b].map(|a| space.va(a));
        assert_eq!((space.may_go(a), space.may_go(b), [100, 101].map(|s| v.va(s))), (true, true, shown));
        // The first is announced: its view shows the card's memory now. Nothing happens to the other's, which has another view by then.
        assert_eq!(space.hold(a, 1024), Ok(true));
        v.moved(a, 1024);
        assert_eq!((v.va(100), v.va(100) != shown[0], v.of(5000)), (space.va(a), true, 100));
        assert!(words(5000) == words(100));
        // (Not either where the title's memory was shown before, to somebody who had an address alone. The view is written, and then comes the buffer.)
        let c = piece + 20 * 65536;
        assert_eq!(space.show(c + 512, 8, Wants::Always("a test")), Ok(true));
        write(102, c);
        let before = space.va(c);
        assert_eq!((v.va(102), space.hold(c, 4096)), (before, Ok(true)));
        v.moved(c, 4096);
        assert!(v.va(102) != before && v.va(102) == space.va(c));
        write(101, a + 16);
        assert_eq!(space.hold(b, 1024), Ok(true));
        v.moved(b, 1024);
        v.moved(a, 1024);
        assert_eq!((v.va(101), v.counts.moved.load(Relaxed), v.loose.lock().unwrap().len()), (space.va(a + 16), 2, 0));
        // Streamed memory is never shown for such a view. It names the buffer's place on the card from the beginning, however late that is announced.
        // SAFETY: a plain reservation of this test's.
        let streamed = unsafe { VirtualAlloc(None, 1 << 20, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as u64 + 3 * 65536;
        write(103, streamed);
        std::thread::sleep(2 * ANNOUNCED);
        v.settle();
        assert_eq!((space.is_shown(streamed), space.opened_by_address(), space.hold(streamed, 1024)), (false, 0, Ok(false)));
        assert_eq!(v.va(103), space.va(streamed));
        assert_eq!(gpu.complaints(), Vec::<String>::new());
    }

    /// The engine's persistent heap as its device and its tables' writers leave it: a copy of a record needs no view, unless its original
    /// is another by now.
    #[test]
    fn a_ready_tables_place_names_the_view_it_has_a_copy_of() {
        let Some(gpu) = Gpu::get() else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("space"));
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
        let v = Views::new(&gpu.device, space.clone(), textures, tables.clone(), Files::new(&gpu.device).expect("the books")).expect("views");
        let memory = vec![0u64; 4 * TITLE as usize];
        let heap = memory.as_ptr() as u64;
        let device = Writer::new(v.clone(), (&raw const heap) as usize);
        let at = |slot: u32| heap + 32 * u64::from(slot);
        let address = 9u64 << 30;
        space.hold(address, 65536).expect("held");
        let buffer = |slot: u32, first: u32| {
            let mut desc = [0u32; 16];
            (desc[0], desc[1], desc[2], desc[4], desc[6], desc[8]) = (39, 1, 0x1688, first, 16, 1);
            (desc[10], desc[11]) = (address as u32, (address >> 32) as u32);
            device.placed(at(slot), false, &[1; 14], &desc);
        };
        let words = |slot: u32| {
            let read = |packed| gpu.read_buffer(&tables.resource, Views::table(slot, packed), 4);
            [false, true].map(|packed| u32::from_le_bytes(read(packed).try_into().unwrap()))
        };
        // SAFETY: records in memory of this test's.
        unsafe {
            buffer(100, 5);
            v.record(100, at(100));
            let copy = |from: u32, to: u32| std::ptr::copy_nonoverlapping(at(from) as *const Words, at(to) as *mut Words, 1);
            copy(100, 5000);
            for n in 1..3 {
                v.entry(5000, at(5000));
                assert_eq!((v.of(5000), v.of(100), v.counts.all(&v.counts.same, |w| &w.same)), (100, 100, n));
                assert_eq!((words(5000), words(100)), ([100, 100 | 1 << 28], [100, 100 | 1 << 28]));
            }
            assert_eq!(v.counts.all(&v.counts.buffers, |w| &w.buffers), 1, "one view for all of them");
            // The original is another view now: the copy goes on showing what it showed, in its own slot, and nobody has to say so.
            buffer(100, 6);
            v.record(100, at(100));
            assert_eq!((v.of(5000), v.va(5000), v.va(100)), (5000, space.va(address + 20), space.va(address + 24)));
            assert_eq!((words(5000), words(100)), ([5000, 5000 | 1 << 28], [100, 100 | 2 << 28]));
            assert_eq!(v.counts.given.load(Relaxed), 1);
            // Copied again, by the device this time, it is the new one: of its own for a while, then the original's.
            device.copied(at(5000), at(100), 1);
            assert_eq!((v.of(5000), v.va(5000)), (5000, space.va(address + 24)));
            (0..200).for_each(|_| v.frame());
            v.entry(5000, at(5000));
            assert_eq!((v.of(5000), words(5000)), (100, [100, 100 | 2 << 28]));
            // A place the engine writes one view after the other into, to copy each away, and tells nobody of.
            for (n, to) in (7..).zip(5010..5014) {
                buffer(101, n);
                copy(101, to);
                v.entry(to, at(to));
            }
            assert_eq!((5010..5014).map(|to| (v.of(to), v.va(to))).collect::<Vec<_>>(), (0..4).map(|n| (5010 + n, space.va(address + 28 + 4 * u64::from(n)))).collect::<Vec<_>>());
            assert_eq!(v.va(101), 0, "it was never spoken of");
            // What the engine makes right in the table.
            device.constants(at(5001), address + 256, 256);
            v.entry(5001, at(5001));
            let short = short_word(space.short(address + 256, 256).expect("a short address"));
            assert_eq!((v.of(5001), v.va(5001), words(5001)), (5001, space.va(address + 256), [short; 2]));
            // A place that held a copy, written as a view of its own.
            buffer(5000, 8);
            v.record(5000, at(5000));
            assert_eq!((v.of(5000), words(5000)), (5000, [5000; 2]));
            // An original that is given back, once no list reads it: it keeps nothing alive, and the copy shows what it did.
            let shape = [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 28, 1, 0, 0, 1, 0];
            let object = 0x7000usize;
            let texture = v.textures.of(object, &shape).expect("a texture");
            let holders = || Arc::strong_count(&texture);
            let before = holders();
            buffer(102, 20);
            v.record(102, at(102));
            copy(102, 5020);
            v.entry(5020, at(5020));
            assert_eq!(v.of(5020), 102);
            v.own(102, object, &shape, None, false);
            assert_eq!(holders(), before + 1);
            v.given_back(102, at(102));
            assert_eq!((v.of(5020), v.va(5020), v.va(102)), (5020, space.va(address + 80), 0));
            (0..FRAMES).for_each(|_| v.frame());
            assert_eq!((holders(), v.counts.ended.load(Relaxed)), (before, 0));
            // A place with a texture of its own begins to borrow: programs may find its slot by the number, so it shows the texture and keeps it until
            // no list reads it, and nothing after that. (It showed a texture nobody kept, and the card read memory that was gone.)
            buffer(5030, 30);
            v.record(5030, at(5030));
            v.own(5030, object, &shape, None, false);
            copy(103, 5030);
            buffer(103, 21);
            v.record(103, at(103));
            (0..200).for_each(|_| v.frame());
            copy(103, 5030);
            v.entry(5030, at(5030));
            assert!(!v.is_stale(5030), "its slot shows a texture that nobody keeps");
            assert_eq!((v.of(5030), holders()), (103, before + 1));
            (0..=2 * FRAMES).for_each(|_| v.frame());
            assert_eq!((holders(), v.stands_in[5030].load(Relaxed), v.counts.vacated.load(Relaxed)), (before, 0, 1));
            // Were one to lose its texture any other way, it is found.
            v.own(5031, object, &shape, None, false);
            assert!(!v.is_stale(5031));
            v.turn(5031, None);
            assert!(v.is_stale(5031));
            (0..ROUND).for_each(|_| v.frame());
            assert_eq!((v.is_stale(5031), v.counts.stale.load(Relaxed), v.stands_in[5031].load(Relaxed)), (false, 1, 0));
            // (One that shows a buffer is left as it is.)
            v.given_back(100, at(100));
            assert_eq!(v.va(100), space.va(address + 24));
            // One made for a draw, somewhere else, copied into a table: it has no original.
            let mine = [0u64; 4];
            device.constants(mine.as_ptr() as u64, address + 512, 48);
            assert_eq!(Views::constants_at(mine.as_ptr() as u64), Some((address + 512, 48)));
            device.copied(at(5002), mine.as_ptr() as u64, 1);
            assert_eq!((v.of(5002), v.va(5002)), (5002, space.va(address + 512)));
        }
        let c = &v.counts;
        assert_eq!((c.all(&c.entries, |w| &w.entries), c.all(&c.same, |w| &w.same), c.no_room.load(Relaxed)), (12, 5, 0));
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }

    #[test]
    fn copies_release_reclaims_blocks_after_kept_frames() {
        let (_, _, _, v) = on_paper();
        // Direct Copies::place / release / frame recycling.
        let first = {
            let mut c = v.copies.lock().unwrap();
            let at = c.place(42, 256, 0).expect("placed");
            assert!(c.of.contains_key(&42));
            c.release(42, 0);
            assert!(!c.of.contains_key(&42));
            assert_eq!(c.old.len(), 1);
            c.frame(kept() - 1);
            assert!(c.free[0].is_empty());
            c.frame(kept());
            assert_eq!(c.free[0], vec![at]);
            let reused = c.place(43, 256, kept()).expect("reused");
            assert_eq!(reused, at);
            v.set_has_copy(43, true);
            at
        };
        assert!(v.has_copy(43));
        // Releasing via Views::turn clears has_copy and moves the block to old.
        v.turn(43, None);
        assert!(!v.has_copy(43));
        {
            let c = v.copies.lock().unwrap();
            assert!(!c.of.contains_key(&43));
            assert_eq!(c.old.len(), 1);
        }
        // Releasing via Views::given_back even when keeps has no entry for the slot.
        {
            let mut c = v.copies.lock().unwrap();
            c.frame(v.now() + kept());
            let at = c.place(44, 256, v.now()).expect("placed again");
            assert_eq!(at, first);
            v.set_has_copy(44, true);
        }
        // SAFETY: slot 44 has no texture in keeps, so record is not dereferenced.
        unsafe { v.given_back(44, 0) };
        assert!(!v.has_copy(44));
        assert!(!v.copies.lock().unwrap().of.contains_key(&44));
    }

    #[test]
    fn shift_out_of_bounds_returns_zero() {
        let (_, _, _, v) = on_paper();
        assert_eq!(v.shift(SLOTS), 0);
        assert_eq!(v.shift(u32::MAX), 0);
    }

    #[test]
    fn copied_clears_stale_ring_slot_metadata() {
        let (_, _, _, v) = on_paper();
        let slot = Views::ring_slot(0, 5);
        v.short_of[slot as usize].store(short_word(0x100), Relaxed);
        v.shift_of[slot as usize].store(3, Release);
        v.len_of[slot as usize].store(64, Relaxed);
        v.texture_of[slot as usize].store(99, Relaxed);
        v.kind_of[slot as usize].store(4, Relaxed);
        v.va_of[slot as usize].store(0xdead_beef, Relaxed);

        v.copied(slot, 0x2000, 256);

        assert_eq!(v.va(slot), 0x2000);
        assert!(!v.is_short(slot));
        assert_eq!(v.shift(slot), 0);
        assert_eq!(v.word(slot, true), slot);
        assert_eq!(v.texture_in(slot), 0);
        assert_eq!(v.bytes_in(slot), (0x2000, 0, false));
        assert_eq!(v.kind_of[slot as usize].load(Relaxed), Kind::Constants.word() as u8);
    }

    #[test]
    fn rtas_descriptor_nulling_is_deferred_and_skips_rebound_slots() {
        let (_, _, _, v) = on_paper();
        let (p1, p2) = (120, 121);
        let addr = 0x1_0000_0000u64;
        v.structures_built([(addr, true)].into_iter());
        for p in [p1, p2] {
            let _making = v.places.making(p);
            v.structure(p, addr);
        }
        assert!(v.shows_structure(p1) && v.shows_structure(p2));

        // Hide both structures: shifts and shown clear immediately, descriptor nulling is deferred.
        v.structures_built([(addr, false)].into_iter());
        assert!(!v.shows_structure(p1) && !v.shows_structure(p2));
        // SAFETY: shifts is a live Mapped buffer of LISTED u32s.
        let shift_word = |slot: u32| unsafe { *(v.shifts.cpu as *const u32).add(slot as usize) };
        assert_eq!((shift_word(p1), shift_word(p2)), (0, 0));
        assert_eq!(v.structures.lock().unwrap().pending_null.len(), 2);

        // Re-bind p2 before ready_frame: its turn increments and its new view must survive the stale deferred null.
        {
            let _m2 = v.places.making(p2);
            v.turn(p2, None);
            v.constant(p2, &D3D12_CONSTANT_BUFFER_VIEW_DESC { BufferLocation: 0x3000, SizeInBytes: 256 }, 0x3000, 0);
        }
        for _ in 0..kept() - 1 {
            v.frame();
            v.structures_frame(|_| false);
            assert_eq!(v.structures.lock().unwrap().pending_null.len(), 2);
        }
        v.frame();
        v.structures_frame(|_| false);
        assert!(v.structures.lock().unwrap().pending_null.is_empty());
        assert_eq!(v.va(p2), 0x3000, "re-bound slot must not be overwritten by stale deferred null");
    }

    #[test]
    fn failed_first_file_job_clears_coming_without_emptying_and_zero_read_is_noop() {
        use crate::render::files::Landing;
        use crate::render::files_tiles::{self as tiles, tests as painted};
        use crate::render::handles::{Kind, Range};
        let (_, textures, files, v) = on_paper();
        let shape = [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 28, 1, 0, 0, 1, 0];
        let ours = textures.of(0x7100, &shape).expect("a texture");
        v.own(62, 0x7100, &shape, None, false);
        assert_eq!(v.texture_in(62), ours.id);

        let key = painted::described(3, 256, 256, 1, 9, 28);
        let layout = tiles::layout(&key).expect("a layout");
        let (tiled, _) = painted::painted(&layout, 11);
        let size = layout.bytes_from(0);
        let handle = files.hand_out(&Range { kind: Kind::Whole, desc: key, first: 0, cpu_read: false, shifted: false, content: None });

        // Zero-byte read_into must return a non-null pointer without registering a pending read or 0-byte landing.
        let zero = files.read_into(handle, 0, 0);
        assert!(!zero.is_null());
        assert!(!files.reads_pending(handle));
        assert!(matches!(files.landing(zero as usize, 0), Landing::There));

        // Queue one real job in flight (r.flying == 1, r.shown == None, r.own == None).
        let at = files.read_into(handle, 0, size) as usize;
        // SAFETY: memory of the read.
        unsafe { std::ptr::copy_nonoverlapping(tiled.as_ptr(), at as *mut u8, size as usize) };
        let Landing::Texture(memory, 0) = files.landing(at, size as usize) else { panic!("no place") };
        files.bytes_landed(&memory, 0, size as usize, true);
        files.issued(handle);

        let mut desc = [0; 16];
        (desc[0], desc[1], desc[2], desc[4], desc[5]) = (28, 4, 0x1688, 0, u32::MAX);
        (desc[10], desc[11]) = (handle as u32, (handle >> 32) as u32);
        v.describe(62, &Says::Placed { unordered: false, resource: key, desc });
        assert_eq!((v.is_coming(62), v.texture_in(62)), (true, ours.id));

        // First job fails: COMING | WORTH must clear while preserving the old texture in slot 62.
        files.arrive_nothing(handle);
        assert_eq!((v.is_coming(62), v.waits[62].load(Relaxed) & (COMING | WORTH), v.texture_in(62)), (false, 0, ours.id));
        v.bring(62);
        assert_eq!(v.counts.without.load(Relaxed), 0);
    }

    #[test]
    fn batched_look_through_matches_per_slot_stale_eviction_across_shards() {
        assert!(sweep_opt_word(None));
        for on in ["1", "on", "TRUE", "yes", "auto"] {
            assert!(sweep_opt_word(Some(on)));
            assert!(views_v2_word(Some(on)));
        }
        for off in ["0", "off", "FALSE", "no", " 0 "] {
            assert!(!sweep_opt_word(Some(off)));
            assert!(!views_v2_word(Some(off)));
        }

        let Some(gpu) = Gpu::get() else { return };
        let run_case = |batched: bool| {
            let space = Arc::new(Space::new(&gpu.device).expect("space"));
            let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
            let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
            let v = Views::new(&gpu.device, space, textures, tables, Files::new(&gpu.device).expect("books")).expect("views");
            let shape_color = [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 28, 1, 0, 0, 1, 0];
            let shape_depth = [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 118, 1, 0, 0, 6, 0];
            let _t1 = v.textures.of(0x9100, &shape_color).expect("color 1");
            let _t2 = v.textures.of(0x9101, &shape_color).expect("color 2");
            let _depth = v.textures.of(0x9102, &shape_depth).expect("depth");

            let each = TITLE.div_ceil(ROUND);
            let live_slots = [17u32, 17 + SHARDS as u32, 42, each * 3 + 9];
            let stale_unkept = [19u32, 19 + SHARDS as u32, 19 + 2 * SHARDS as u32, 88, each * 3 + 15];
            let stale_mismatch = [33u32, 33 + SHARDS as u32];

            for &slot in &live_slots {
                v.own(slot, 0x9100, &shape_color, None, false);
            }
            let twin_slot = 55u32;
            v.own(twin_slot, 0x9102, &shape_depth, Some(&[56, 4, 0, 0, 0, 0, 0, 0, 0, 0]), true);
            assert!(!v.is_stale(twin_slot));

            for &slot in &stale_unkept {
                v.own(slot, 0x9100, &shape_color, None, false);
                v.turn(slot, None);
                assert!(v.is_stale(slot));
            }
            for &slot in &stale_mismatch {
                v.own(slot, 0x9101, &shape_color, None, false);
                v.stands_in[slot as usize].store(0xdead_bee8, Release);
                assert!(v.is_stale(slot));
            }

            v.look_through_with(0, batched);
            let after_round0 = (
                v.counts.stale.load(Relaxed),
                live_slots.map(|s| v.stands_in[s as usize].load(Acquire) != 0),
                v.stands_in[twin_slot as usize].load(Acquire) != 0,
                stale_unkept.map(|s| v.stands_in[s as usize].load(Acquire) != 0),
                stale_mismatch.map(|s| v.stands_in[s as usize].load(Acquire) != 0),
            );
            v.look_through_with(3, batched);
            let after_round3 = (
                v.counts.stale.load(Relaxed),
                live_slots.map(|s| v.stands_in[s as usize].load(Acquire) != 0),
                v.stands_in[twin_slot as usize].load(Acquire) != 0,
                stale_unkept.map(|s| v.stands_in[s as usize].load(Acquire) != 0),
                stale_mismatch.map(|s| v.stands_in[s as usize].load(Acquire) != 0),
            );
            (after_round0, after_round3)
        };

        let per_slot = run_case(false);
        let batched = run_case(true);
        assert_eq!(batched, per_slot);
        assert_eq!(batched.0, (6, [true; 4], true, [false, false, false, false, true], [false, false]));
        assert_eq!(batched.1, (7, [true; 4], true, [false; 5], [false, false]));
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }

    #[test]
    fn four_way_read_cache_holds_four_colliding_keys_and_resets_between_lists() {
        let mut ring = DrawViews::with_cache(true);
        let keys: Vec<ReadKey> = (0..4u32)
            .map(|i| ReadKey { address: 0x1000_0000, count: 64 + i, stride: 16, format: 0, shift: 4, _pad: 0 })
            .collect();
        let idx = 7usize;
        for (i, &k) in keys.iter().enumerate() {
            ring.recent.insert(idx, k, 100 + i as u32, i > 0);
        }
        ring.valid |= 1u64 << idx;
        for (i, &k) in keys.iter().enumerate() {
            assert_eq!(ring.recent.find(idx, k), Some(100 + i as u32));
        }
        // Typed vs raw at the same address and count must never alias.
        let typed = ReadKey { format: 28, shift: 0, stride: 0, ..keys[0] };
        assert_eq!(ring.recent.find(idx, typed), None);
        // Starting a new list clears the valid mask without zeroing the 4 KiB array.
        ring.begin(false);
        assert_eq!(ring.valid, 0);
    }

    #[test]
    fn unsure_matches_zero_and_seen_kept_bit() {
        assert!(!unsure(0));
        assert!(unsure(0x1000));
        assert!(!unsure(0x1000 | SEEN_KEPT));
        assert!(unsure(0xdead_bee8));
        assert!(!unsure(0xdead_bee8 | SEEN_KEPT));
    }

    #[test]
    fn every_threads_views_are_counted_once() {
        let counts = Counts::default();
        const THREADS: usize = WRITERS + 12;
        const EACH: usize = 500;
        std::thread::scope(|s| {
            for _ in 0..THREADS {
                let c = &counts;
                s.spawn(move || {
                    for _ in 0..EACH {
                        c.one(|w| &w.entries);
                        c.one(|w| &w.same);
                        c.one(|w| &w.records);
                        c.one(|w| &w.buffers);
                        c.one(|w| &w.constants);
                    }
                });
            }
        });
        let want = (THREADS * EACH) as u64;
        assert_eq!(counts.all(&counts.entries, |w| &w.entries), want);
        assert_eq!(counts.all(&counts.same, |w| &w.same), want);
        assert_eq!(counts.all(&counts.records, |w| &w.records), want);
        assert_eq!(counts.all(&counts.buffers, |w| &w.buffers), want);
        assert_eq!(counts.all(&counts.constants, |w| &w.constants), want);
    }

    #[test]
    fn a_slot_found_right_is_looked_at_again_after_every_change() {
        let Some(gpu) = Gpu::get() else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("space"));
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(Mapped::new(&gpu.device, WORDS + 65536).expect("tables"));
        let v = Views::new(&gpu.device, space, textures, tables, Files::new(&gpu.device).expect("books")).expect("views");
        let shape_color = [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 28, 1, 0, 0, 1, 0];
        let shape_depth = [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 118, 1, 0, 0, 6, 0];
        let _t1 = v.textures.of(0x9200, &shape_color).expect("color 1");
        let _depth = v.textures.of(0x9201, &shape_depth).expect("depth");

        let slot = 41u32;
        let twin_slot = 42u32;
        v.own(slot, 0x9200, &shape_color, None, false);
        v.own(twin_slot, 0x9201, &shape_depth, Some(&[56, 4, 0, 0, 0, 0, 0, 0, 0, 0]), true);

        // Before first sweep, both are unsure (bit 0 clear).
        assert!(unsure(v.stands_in[slot as usize].load(Acquire)));
        assert!(unsure(v.stands_in[twin_slot as usize].load(Acquire)));

        // Sweep with opt=true marks the direct texture slot SEEN_KEPT, leaving the depth twin unsure.
        v.look_through_with_opt(0, true, true);
        assert_ne!(v.stands_in[slot as usize].load(Acquire) & SEEN_KEPT, 0);
        assert!(!unsure(v.stands_in[slot as usize].load(Acquire)));
        assert_eq!(v.stands_in[twin_slot as usize].load(Acquire) & SEEN_KEPT, 0);
        assert!(unsure(v.stands_in[twin_slot as usize].load(Acquire)));

        // Changing what the slot keeps clears SEEN_KEPT under the shard lock, so the next sweep catches staleness.
        v.turn(slot, None);
        assert_eq!(v.stands_in[slot as usize].load(Acquire) & SEEN_KEPT, 0);
        assert!(unsure(v.stands_in[slot as usize].load(Acquire)));
        v.look_through_with_opt(0, true, true);
        assert_eq!(v.stands_in[slot as usize].load(Acquire), 0);
        assert_eq!(v.counts.stale.load(Relaxed), 1);

        // Re-populating and overwriting with a non-texture clears stands_in cleanly.
        v.own(slot, 0x9200, &shape_color, None, false);
        v.look_through_with_opt(0, true, true);
        assert_ne!(v.stands_in[slot as usize].load(Acquire) & SEEN_KEPT, 0);
        v.emptied(slot);
        assert_eq!(v.stands_in[slot as usize].load(Acquire), 0);

        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }

    #[test]
    fn a_typed_uint_view_has_a_raw_twin_from_16_bytes() {
        let typed_uint = |address| BufferView { unordered: true, form: Form::Typed { format: 42, texel: 4 }, address, count: 8, shift: 0, stride: 4 | 1 << 31 };
        for shift in [0, 4, 8, 12] {
            let v = typed_uint(0x1000 + u64::from(shift));
            let raw = raw_twin_view(&v).expect("a raw twin");
            assert_eq!(raw, BufferView { unordered: true, form: Form::Raw, address: 0x1000, count: 8 + shift / 4, shift, stride: 1 });
            assert_eq!(raw.address + raw.own_bytes(), v.address + v.own_bytes());
        }
        let v = typed_uint(0x1000);
        for other in [
            BufferView { form: Form::Typed { format: 41, texel: 4 }, ..v },
            BufferView { form: Form::Typed { format: 43, texel: 4 }, ..v },
            BufferView { form: Form::Raw, ..v },
            BufferView { unordered: false, ..v },
            typed_uint(0x1001),
            typed_uint(0x1002),
        ] {
            assert_eq!(raw_twin_view(&other), None, "{other:?}");
        }
        assert!(align_of::<Pad<Mutex<Map<u32, Keep>>>>() >= 64);
        assert!(align_of::<Pad<Mutex<Map<u32, Shown>>>>() >= 64);
    }
}

#[cfg(test)]
#[path = "views_fade_tests.rs"]
mod fade_tests;

