//! The card this renderer draws with (`docs/PC_RENDER.md`, "The card"): which one, what it has to be able to do, its device.
//!
//! A console has one chip, and the game was built for it. A PC has any card or several, so what the game takes for granted is asked here, once and
//! before anything is made: a card that is not enough is named together with all it lacks.
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCSTR};

use super::{crash, driver_profile, sampler_places, strayed};
use crate::d3d::err;

#[path = "astray.rs"]
mod astray;
#[path = "governor.rs"]
pub(super) mod governor;
#[path = "residency.rs"]
mod residency;

/// Whether an env-var toggle is enabled unless explicitly set to `0`/`off`/`false`/`no`.
pub(super) fn unless_off(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Whether the named environment variable is enabled (defaults to on unless set to `0`/`off`/`false`/`no`).
pub(super) fn says(name: &str) -> bool {
    unless_off(std::env::var(name).ok().as_deref())
}

/// Whether this process runs under Wine / Proton (`ntdll!wine_get_version`).
pub(super) fn on_wine() -> bool {
    static WINE: OnceLock<bool> = OnceLock::new();
    *WINE.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
        // SAFETY: static null-terminated module and export names; handle is not owned.
        unsafe {
            let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr().cast());
            !ntdll.is_null() && GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some()
        }
    })
}

/// What this renderer cannot do without, as far as a device says it can.
#[derive(Clone, Copy, Debug, Default)]
struct Can {
    /// Shader models, 0x66 and so on; the tiers of the rest.
    model: i32,
    binding: i32,
    tiles: i32,
    mesh: i32,
    rays: i32,
    barriers: bool,
    in_place: bool,
}

/// What the device says about one group of what it can; noughts if it does not know the group.
///
/// # Safety
/// `T` is the structure for `group`.
unsafe fn asked<T: Default>(device: &ID3D12Device, group: D3D12_FEATURE) -> T {
    let mut said = T::default();
    // SAFETY: the caller's: a structure of the size the query writes.
    let known = unsafe { device.CheckFeatureSupport(group, (&raw mut said).cast(), size_of::<T>() as u32) }.is_ok();
    if known { said } else { T::default() }
}

impl Can {
    fn of(device: &ID3D12Device) -> Can {
        // (This one says how much of what it is asked for there is.)
        let mut model = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL_6_6 };
        // SAFETY: plain queries, each with the structure it is for.
        unsafe {
            let known = device.CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, (&raw mut model).cast(), size_of_val(&model) as u32).is_ok();
            let plain: D3D12_FEATURE_DATA_D3D12_OPTIONS = asked(device, D3D12_FEATURE_D3D12_OPTIONS);
            Can {
                model: if known { model.HighestShaderModel.0 } else { 0 },
                binding: plain.ResourceBindingTier.0,
                tiles: plain.TiledResourcesTier.0,
                mesh: asked::<D3D12_FEATURE_DATA_D3D12_OPTIONS7>(device, D3D12_FEATURE_D3D12_OPTIONS7).MeshShaderTier.0,
                rays: asked::<D3D12_FEATURE_DATA_D3D12_OPTIONS5>(device, D3D12_FEATURE_D3D12_OPTIONS5).RaytracingTier.0,
                barriers: asked::<D3D12_FEATURE_DATA_D3D12_OPTIONS12>(device, D3D12_FEATURE_D3D12_OPTIONS12).EnhancedBarriersSupported.as_bool(),
                in_place: asked::<D3D12_FEATURE_DATA_D3D12_OPTIONS16>(device, D3D12_FEATURE_D3D12_OPTIONS16).GPUUploadHeapSupported.as_bool(),
            }
        }
    }

    fn lacks(&self) -> Vec<&'static str> {
        [
            (self.model >= D3D_SHADER_MODEL_6_6.0, "programs of shader model 6.6"),
            (self.binding >= D3D12_RESOURCE_BINDING_TIER_3.0, "room for a million views at once (resource binding tier 3)"),
            (self.tiles >= D3D12_TILED_RESOURCES_TIER_2.0, "memory filled in piece by piece (tiled resources tier 2)"),
            (self.mesh >= D3D12_MESH_SHADER_TIER_1.0, "mesh shaders"),
            (self.rays >= D3D12_RAYTRACING_TIER_1_1.0, "ray tracing out of ordinary programs (DXR 1.1)"),
            (self.barriers, "enhanced barriers"),
            (self.in_place, "memory the processor writes in place (is Resizable BAR on in the computer's firmware?)"),
        ]
        .into_iter()
        .filter(|(can, _)| !can)
        .map(|(_, what)| what)
        .collect()
    }
}

/// The card's device and the queue for graphics, once [`make`] has made them, and the bytes of memory it has.
pub(super) struct Card {
    pub(super) device: ID3D12Device,
    pub(super) graphics: ID3D12CommandQueue,
    pub(super) memory: u64,
    vendor: u32,
    /// (Kept, so that the samplers keep their places.)
    _samplers: Vec<ID3D12RootSignature>,
}

static CARD: OnceLock<Card> = OnceLock::new();
static NAME: OnceLock<String> = OnceLock::new();
static BLACKWELL: OnceLock<bool> = OnceLock::new();
static DRIVER: OnceLock<u64> = OnceLock::new();

/// The adapter's name as reported by DXGI, once [`make`] has chosen a card.
pub(super) fn name() -> Option<&'static str> {
    NAME.get().map(String::as_str)
}

pub(super) fn is_blackwell_name(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let mut words = name.split_ascii_whitespace();
    words.clone().any(|word| word == "BLACKWELL")
        || !words.clone().any(|word| matches!(word, "ADA" | "QUADRO"))
            && words.any(|word| word == "RTX")
            && words.next().is_some_and(|model| {
                let digits = model.strip_suffix("TI").or_else(|| model.strip_suffix('D')).unwrap_or(model);
                matches!(digits.as_bytes(), [b'5', b'0', b'1'..=b'9', b'0'..=b'9'])
            })
}

/// Whether the renderer's card is one of NVIDIA's RTX 50 / Blackwell series.
pub(super) fn is_blackwell() -> bool {
    BLACKWELL.get().copied().unwrap_or(false)
}

/// The driver's number as NVIDIA writes it, without the point (62147 for 621.47); 0: not known.
pub(super) fn nvidia_driver() -> u32 {
    DRIVER.get().map_or(0, |&d| nvidia_number(d))
}

/// Whether the card is one of NVIDIA's.
pub(super) fn is_nvidias() -> bool {
    get().is_some_and(|c| c.vendor == driver_profile::NVIDIA)
}

fn nvidia_number(driver: u64) -> u32 {
    ((driver >> 16 & 0xffff) % 10 * 10_000 + (driver & 0xffff)) as u32
}

pub(super) fn get() -> Option<&'static Card> {
    CARD.get()
}

/// What this process has of the card's own memory, and how much of it Windows gives it (beyond that, some of it is put away elsewhere).
pub(super) fn memory_used() -> Option<[u64; 2]> {
    memory_of(DXGI_MEMORY_SEGMENT_GROUP_LOCAL)
}

/// So much of what Windows gives us is left free, or the card's memory is short.
pub(super) const SHORT: u64 = 768 << 20;
static IS_SHORT: AtomicBool = AtomicBool::new(false);
static WAS_SHORT: AtomicBool = AtomicBool::new(false);
static HEADROOM: AtomicU64 = AtomicU64::new(u64::MAX);

/// Only frame-end polling shares a sample. Allocations and diagnostics still ask DXGI directly.
#[derive(Default)]
struct LookCache {
    sample: Mutex<Option<(Instant, u64, u64)>>,
    invalid: AtomicBool,
}

static LOOK_CACHE: LookCache = LookCache { sample: Mutex::new(None), invalid: AtomicBool::new(false) };

impl LookCache {
    fn poll(&self, now: Instant, enabled: bool, query: impl FnOnce() -> Option<[u64; 2]>) -> Option<[u64; 2]> {
        if !enabled {
            return query();
        }
        let mut sample = self.sample.lock().unwrap_or_else(PoisonError::into_inner);
        // Clear before querying so an invalidation racing DXGI still forces another poll next frame.
        if !self.invalid.swap(false, Relaxed)
            && let Some((at, used, budget)) = *sample
            && now.duration_since(at) < Duration::from_millis(50)
        {
            return Some([used, budget]);
        }
        let memory = query();
        *sample = memory.map(|[used, budget]| (now, used, budget));
        memory
    }

    fn invalidate(&self) {
        self.invalid.store(true, Relaxed);
    }
}

/// A frame ended: whether the card's memory is short is looked at anew.
pub(super) fn look() {
    static CACHE: OnceLock<bool> = OnceLock::new();
    let cache = *CACHE.get_or_init(|| says("LARP_PC_CARD_POLL_CACHE"));
    if cache && super::budget_news::came(adapter) {
        LOOK_CACHE.invalidate();
    }
    let now = Instant::now();
    let memory = LOOK_CACHE.poll(now, cache, || memory_of(DXGI_MEMORY_SEGMENT_GROUP_LOCAL));
    governor::frame(now, memory);
    HEADROOM.store(memory.map_or(u64::MAX, |[used, room]| room.saturating_sub(used)), Relaxed);
    let short = memory.is_some_and(|[used, room]| used + SHORT > room);
    if short || governor::tight() {
        WAS_SHORT.store(true, Relaxed);
    }
    IS_SHORT.store(short, Relaxed);
}

/// Bytes remaining below the DXGI local VRAM budget from the last frame's [`look`], if known.
pub(super) fn memory_headroom() -> Option<u64> {
    let bytes = HEADROOM.load(Relaxed);
    (bytes != u64::MAX).then_some(bytes)
}

/// Whether the card's memory is short: what is only kept for the next one who might want it goes back at once then.
pub(super) fn short() -> bool {
    IS_SHORT.load(Relaxed)
}

/// Whether the card's memory has been short (or under governor pressure) at any point since the renderer started.
pub(super) fn was_short() -> bool {
    WAS_SHORT.load(Relaxed)
}

/// Whether the card's memory is constrained (`(small, tight)`), without calling DXGI from streaming workers.
pub(super) fn memory_pressure() -> (bool, bool) {
    let tight = short() || governor::tight();
    let small = !tight && get().is_some_and(|c| c.memory > 0 && c.memory <= (10 << 30));
    (small, tight)
}

/// What is kept for so long with nothing in it is not wanted any more.
const KEPT: Duration = Duration::from_secs(5);

/// Whether memory nothing has been in since then goes back to the card. (By the clock and not by frames alone: those are longest when there is not
/// enough memory.)
pub(super) fn is_done_with(since: Instant) -> bool {
    short() || governor::urgent() || since.elapsed() >= KEPT
}

/// This memory of the card's is to stay there when there is not enough for everybody. Windows puts away what counts least, and what it put away lies
/// in ordinary memory then, which the card reads fifty times slower, long after there is room again. By itself it holds textures that are drawn to
/// above all the rest; what a frame cannot do without comes to them or above them (`above`), and the textures of the files are the first to go.
pub(super) fn stays(device: &ID3D12Device, heap: &ID3D12Heap, above: bool) {
    let how = if above { D3D12_RESIDENCY_PRIORITY_MAXIMUM } else { D3D12_RESIDENCY_PRIORITY_HIGH };
    // SAFETY: a live heap; both lists live for the call. (If it fails the heap counts as others do.)
    let _ = unsafe { device.cast::<ID3D12Device1>().and_then(|d| d.SetResidencyPriority(1, &heap.cast().ok(), &how)) };
}

/// The bytes in the card's memory, how many there is room for, and how many lie beside it: ordinary memory the card reads, slowly. Some are there on
/// purpose, and what was put away for want of room comes on top.
pub(super) fn memory() -> Option<[u64; 3]> {
    let ([used, room], [beside, _]) = (memory_used()?, memory_of(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?);
    Some([used, room, beside])
}

/// What Windows gives this process and what it has, of the card's own memory and of the PC's beside it (`[[room, used]; 2]`).
pub(super) fn groups() -> Option<[[u64; 2]; 2]> {
    let of = |kind| memory_of(kind).map(|[used, room]| [room, used]);
    Some([of(DXGI_MEMORY_SEGMENT_GROUP_LOCAL)?, of(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?])
}

/// Whether the card shares the processor's own memory (`UMA`, or DXGI exposes no separate non-local segment).
/// BIOS-carveout APUs report a non-zero dedicated carveout alongside `non_local_room == 0`.
pub(super) fn shares_memory(uma: bool, groups: Option<[[u64; 2]; 2]>) -> bool {
    uma || groups.is_some_and(|[_, [non_local_room, _]]| non_local_room == 0)
}

pub(super) fn is_uma() -> bool {
    let uma = get().is_some_and(|card| {
        let mut arch = D3D12_FEATURE_DATA_ARCHITECTURE1::default();
        // SAFETY: a plain query for node 0 into a structure of the size given.
        unsafe {
            card.device.CheckFeatureSupport(
                D3D12_FEATURE_ARCHITECTURE1,
                (&raw mut arch).cast(),
                size_of_val(&arch) as u32,
            )
        }
        .is_ok()
            && arch.UMA.as_bool()
    });
    shares_memory(uma, groups())
}

/// The same in a few words, for the log.
pub(super) fn memory_line([used, room, beside]: [u64; 3]) -> String {
    if let Some(line) = governor::line() {
        return format!("{} of {} MiB on the card, {} beside it (DXGI); {line}", used >> 20, room >> 20, beside >> 20);
    }
    let moved = strayed::bytes().map_or(String::new(), |bytes| format!(" ({} MiB of the card's are moved out by Windows)", bytes >> 20));
    format!("{} of {} MiB on the card, {} beside it{moved}", used >> 20, room >> 20, beside >> 20)
}

/// The card as Windows knows it, once there is one.
fn adapter() -> Option<&'static IDXGIAdapter3> {
    static ADAPTER: OnceLock<Option<IDXGIAdapter3>> = OnceLock::new();
    let device = &get()?.device;
    // SAFETY: plain creations and questions.
    let adapter = ADAPTER.get_or_init(|| unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
        factory.EnumAdapterByLuid(device.GetAdapterLuid()).ok()
    });
    adapter.as_ref()
}

/// What this process has of one kind of memory, and what Windows gives it.
fn memory_of(kind: DXGI_MEMORY_SEGMENT_GROUP) -> Option<[u64; 2]> {
    let mut said = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: a plain question.
    unsafe { adapter()?.QueryVideoMemoryInfo(0, kind, &mut said) }.ok()?;
    Some([said.CurrentUsage, said.Budget])
}

/// The cards of this PC, the one Windows (or the player, in its settings) wants for a game first.
pub(super) fn cards() -> Result<Vec<(IDXGIAdapter1, DXGI_ADAPTER_DESC1)>, String> {
    // SAFETY: plain creations and queries.
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).map_err(err("the list of graphics cards"))?;
        let all = (0..).map_while(|i| factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE).ok());
        Ok(all
            .filter_map(|card| card.GetDesc1().ok().map(|said| (card, said)))
            // (Windows lists a program that draws on the processor among them.)
            .filter(|(_, said)| said.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            .collect())
    }
}

/// What is to watch over the device has to be there before it: the debug layer (`LARP_D3D12_DEBUG`) and the record of what the card was at when
/// it stopped (`LARP_D3D12_DRED`, [`crash`]). Both cost speed.
fn watched() {
    // SAFETY: plain calls, before there is a device.
    unsafe {
        if std::env::var_os("LARP_D3D12_DEBUG").is_some() {
            let mut layer: Option<ID3D12Debug> = None;
            match D3D12GetDebugInterface(&mut layer) {
                Ok(()) => layer.iter().for_each(|l| l.EnableDebugLayer()),
                Err(e) => tracing::warn!(error = %e, "PC renderer: there is no debug layer of Direct3D on this PC (LARP_D3D12_DEBUG)"),
            }
        }
        if crash::watched() {
            let mut record: Option<ID3D12DeviceRemovedExtendedDataSettings> = None;
            match D3D12GetDebugInterface(&mut record) {
                Ok(()) => record.iter().for_each(|r| {
                    if crash::on() {
                        r.SetAutoBreadcrumbsEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                    }
                    r.SetPageFaultEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                }),
                Err(e) => tracing::warn!(error = %e, "PC renderer: there is no record of what the card does (LARP_D3D12_DRED)"),
            }
        }
    }
}

/// A message of the debug layer's without its numbers: one says the same of many objects.
fn kind(text: &str) -> String {
    let number = |word: &str| word.starts_with("0x") || word.bytes().all(|c| c.is_ascii_digit());
    text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !number(word)).collect::<Vec<_>>().join(" ")
}

/// What the debug layer says goes into the log: what it says of many objects for the first two of them, and so many different things at the most.
fn hear(device: &ID3D12Device) {
    const TIMES: usize = 2;
    const KINDS: usize = 500;
    unsafe extern "system" fn said(_: D3D12_MESSAGE_CATEGORY, severity: D3D12_MESSAGE_SEVERITY, id: D3D12_MESSAGE_ID, text: PCSTR, _: *mut c_void) {
        static HEARD: Mutex<BTreeMap<(i32, String), usize>> = Mutex::new(BTreeMap::new());
        if severity.0 > D3D12_MESSAGE_SEVERITY_WARNING.0 {
            return;
        }
        // SAFETY: the layer's text, there until this returns.
        let text = unsafe { text.to_string() }.unwrap_or_default();
        let mut heard = HEARD.lock().unwrap_or_else(PoisonError::into_inner);
        let kinds = heard.len();
        let times = heard.entry((id.0, kind(&text))).or_default();
        *times += 1;
        if *times <= TIMES && kinds < KINDS {
            drop(heard);
            // (It also has something to say while a thread goes, which can write no log any more.)
            let _ = std::panic::catch_unwind(|| tracing::warn!("PC renderer: Direct3D's debug layer ({}): {text}", id.0));
        }
    }
    if std::env::var_os("LARP_D3D12_DEBUG").is_some()
        && let Ok(messages) = device.cast::<ID3D12InfoQueue1>()
    {
        let mut kept = 0;
        // SAFETY: a function that is always there.
        let heard = unsafe { messages.RegisterMessageCallback(Some(said), D3D12_MESSAGE_CALLBACK_FLAG_NONE, std::ptr::null_mut(), &mut kept) };
        tracing::info!("PC renderer: Direct3D's debug layer watches{}", if heard.is_ok() { "; what it says stands here" } else { "" });
    }
}

/// `D3D12_ERROR_INVALID_REDIST`: the runtime that the program names is not where it says.
const NO_RUNTIME: i32 = 0x887E_0003_u32 as i32;

fn device_of(card: &IDXGIAdapter1) -> Result<ID3D12Device, String> {
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: a plain creation.
    unsafe { D3D12CreateDevice(card, D3D_FEATURE_LEVEL_12_0, &mut device) }.map_err(|e| {
        let why = err("no Direct3D 12 device")(e.clone());
        // (The program names the runtime it wants: `system::program`.)
        if e.code().0 == NO_RUNTIME { format!("{why} (the folder D3D12 with Microsoft's D3D12Core.dll belongs beside the program)") } else { why }
    })?;
    device.ok_or_else(|| "no Direct3D 12 device".into())
}

/// Makes the device of the first card that can do all it takes. An error says what each card lacks. Call once.
pub(super) fn make() -> Result<(), String> {
    watched();
    // (Skodar, where it was asked for at the start: Streamline goes in before
    // any device is made, or it cannot hook the device and swap chain at
    // all. Failing soft, it leaves this run as it would be without it.)
    super::skodar::init();
    let mut refused = Vec::new();
    for (card, said) in cards()? {
        let name = String::from_utf16_lossy(&said.Description).trim_end_matches('\0').to_owned();
        if said.VendorId == driver_profile::NVIDIA {
            driver_profile::ask_for_room();
        }
        let device = match device_of(&card) {
            Ok(device) => device,
            Err(why) => {
                refused.push(format!("{name}: {why}"));
                continue;
            }
        };
        let can = Can::of(&device);
        let lacks = can.lacks();
        if !lacks.is_empty() {
            refused.push(format!("{name} does not have {}", lacks.join(", ")));
            continue;
        }
        hear(&device);
        // (What the game's heaps are made of is opened from here on, before the game has it.)
        crate::system::pieces::open_with(&device)?;
        // (Before anything else is made with the device.)
        let samplers = sampler_places::take(&device)?;
        // (With Skodar in, the graphics queue is made through Streamline's
        // proxy of the device and the native queue behind it is ours to
        // submit on; without it, or where a proxy was refused, as before.)
        let graphics = match super::skodar::device_made(&device) {
            Some(queue) => queue,
            None => {
                // SAFETY: a plain creation.
                unsafe { device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }) }
                    .map_err(err("the queue for graphics"))?
            }
        };
        // SAFETY: a plain query.
        let driver = unsafe { card.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or(0) } as u64;
        let _ = DRIVER.set(driver);
        let version: Vec<_> = (0..4).rev().map(|i| (driver >> (16 * i) & 0xffff).to_string()).collect();
        tracing::info!("PC renderer: the card: {name}, {} MiB, driver {}; {can:x?}", said.DedicatedVideoMemory >> 20, version.join("."));
        if *BLACKWELL.get_or_init(|| said.VendorId == driver_profile::NVIDIA && is_blackwell_name(&name)) {
            tracing::info!("PC renderer: RTX 50 detected; breaking-glass pass skipped: {} (LARP_BROKEN_GLASS)", super::guard::glass_stays_whole());
        }
        let _ = NAME.set(name);
        let _ = CARD.set(Card { device, graphics, memory: said.DedicatedVideoMemory as u64, vendor: said.VendorId, _samplers: samplers });
        // (NVIDIA Reflex, once the device it is given to is there: where the player wants it
        // and the driver has it, and quietly where it has not. With Skodar's Streamline in
        // it defers to Streamline instead: see `super::reflex`.)
        super::reflex::arm();
        return Ok(());
    }
    Err(if refused.is_empty() { "this PC has no graphics card".into() } else { refused.join("; ") })
}

/// Cards sold with 8 GB and less show less than this, and those with 12 GB less than the other
/// (adapted from Xiaohu v4.2.3–v4.3.0 via Tequila v2.0.0 `db0f9e19`, GPL-3.0-or-later).
const EIGHT_BELOW: u64 = 9 << 30;
const TWELVE_BELOW: u64 = 25 << 29;

fn explicit_switch(name: &str) -> Option<bool> {
    let value = std::env::var(name).ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(unless_off(Some(trimmed)))
}

fn pack_enabled(explicit: Option<bool>, pack: Option<bool>, vendor: u32, memory: u64, limit: u64) -> bool {
    if let Some(v) = explicit {
        return v;
    }
    match pack {
        Some(v) => v,
        None => vendor == driver_profile::NVIDIA && memory != 0 && memory < limit,
    }
}

/// How much of a card's memory Windows is asked to keep for us on 6–12 GB cards: what it offers, capped at budget. Nothing on 16+ GB cards.
fn to_reserve(budget: u64, offered: u64) -> u64 {
    if (2 << 30..TWELVE_BELOW).contains(&budget) { offered.min(budget) } else { 0 }
}

/// `LARP_PC_FIXED_ROOM_SMALL`: 40 MiB for the draws' tables in place of 64 MiB on NVIDIA cards below 9 GiB (saving 24 MiB VRAM).
pub(super) fn small_tables() -> bool {
    let Some(card) = get() else { return false };
    pack_enabled(explicit_switch("LARP_PC_FIXED_ROOM_SMALL"), explicit_switch("LARP_PC_VRAM_PACK"), card.vendor, card.memory, EIGHT_BELOW)
}

/// `LARP_PC_VRAM_RESERVE`: tells Windows once how much local VRAM the game needs on 6–12 GB NVIDIA cards so other apps are trimmed first.
/// Leaves 16+ GB cards untouched (`LARP_PC_VRAM_RESERVE=0` disables; `=1` enables on any card within budget bounds).
pub(super) fn reserve_vram() {
    let Some(card) = get() else { return };
    if !pack_enabled(explicit_switch("LARP_PC_VRAM_RESERVE"), explicit_switch("LARP_PC_VRAM_PACK"), card.vendor, card.memory, TWELVE_BELOW) {
        return;
    }
    // SAFETY: plain creations and queries on a live device; output goes into our own struct.
    let done = unsafe {
        CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))
            .and_then(|all| all.EnumAdapterByLuid::<IDXGIAdapter3>(card.device.GetAdapterLuid()))
            .and_then(|adapter| {
                let mut said = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut said)?;
                let bytes = to_reserve(said.Budget, said.AvailableForReservation);
                if bytes != 0 {
                    adapter.SetVideoMemoryReservation(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, bytes)?;
                }
                Ok(bytes)
            })
    };
    match done {
        Ok(0) => {}
        Ok(bytes) => tracing::info!("PC renderer: Windows keeps {} MiB of the card for the game first (LARP_PC_VRAM_RESERVE=0: not asked)", bytes >> 20),
        Err(why) => tracing::info!(%why, "PC renderer: Windows keeps nothing of the card for the game"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blackwell_names_match_rtx_50_and_blackwell_only() {
        for name in ["NVIDIA GeForce RTX 5090", "NVIDIA GeForce RTX 5070TI", "NVIDIA GeForce RTX 5060 Ti", "NVIDIA RTX PRO 6000 Blackwell"] {
            assert!(is_blackwell_name(name), "{name}");
        }
        for name in ["NVIDIA GeForce RTX 4090", "NVIDIA GeForce RTX 3080", "NVIDIA RTX 5000 Ada Generation", "Quadro RTX 5000", "AMD Radeon RX 9070 XT"] {
            assert!(!is_blackwell_name(name), "{name}");
        }
    }

    #[test]
    fn a_card_that_is_not_enough_is_told_all_it_lacks() {
        assert_eq!(Can::default().lacks().len(), 7);
        let enough = Can { model: 0x66, binding: 3, tiles: 2, mesh: 10, rays: 11, barriers: true, in_place: true };
        assert_eq!(enough.lacks(), Vec::<&str>::new());
        assert_eq!(Can { rays: 10, in_place: false, ..enough }.lacks().iter().map(|l| &l[..6]).collect::<Vec<_>>(), ["ray tr", "memory"]);
    }

    #[test]
    fn what_is_said_of_many_objects_is_one_kind() {
        let said = |object, slot| kind(&format!("ID3D12Device::CreateView: Resource (0x{object:016X}:'window {object:#x}') in slot {slot} is no 2D texture"));
        assert_eq!(said(0x255_B8B8_5D10_u64, 7), said(0x9, 341_573));
        assert_ne!(said(9, 7), kind("ID3D12Device::CreateView: Resource (0x9:'window 0x9') in slot 7 is no 3D texture"));
    }

    #[test]
    fn the_card_the_tests_draw_with_is_enough() {
        if crate::render::testgpu::Gpu::get().is_none() {
            return;
        }
        let all = cards().unwrap();
        let enough = all.iter().any(|(card, _)| device_of(card).is_ok_and(|device| Can::of(&device).lacks().is_empty()));
        assert!(enough, "{:?}", all.iter().map(|(card, _)| device_of(card).map(|d| Can::of(&d))).collect::<Vec<_>>());
    }

    #[test]
    fn unified_memory_cards_are_detected_with_or_without_a_bios_carveout() {
        assert!(!shares_memory(false, Some([[7 << 30, 2 << 30], [15 << 30, 1 << 30]])));
        assert!(!shares_memory(false, None));
        assert!(shares_memory(true, None));
        assert!(shares_memory(true, Some([[2 << 30, 1 << 30], [14 << 30, 0]])));
        // A 2 GiB BIOS UMA carveout where DXGI places all unified memory in LOCAL (`non_local_room == 0`).
        assert!(shares_memory(false, Some([[8 << 30, 5 << 30], [0, 0]])));
    }

    #[test]
    fn news_of_the_room_reaches_the_next_frame_and_costs_one_question() {
        let start = Instant::now();
        let run = |news: bool| {
            let (cache, mut asked, mut knew) = (LookCache::default(), 0, None);
            for ms in (0..100u64).step_by(10) {
                if news && ms == 10 {
                    cache.invalidate();
                }
                let room = if ms == 0 { 8 } else { 5 };
                let said = cache.poll(start + Duration::from_millis(ms), true, || {
                    asked += 1;
                    Some([4, room])
                });
                if said == Some([4, 5]) {
                    knew.get_or_insert(ms);
                }
            }
            (knew, asked)
        };
        assert_eq!(run(true), (Some(10), 3)); // at 0, 10 and 60 ms
        assert_eq!(run(false), (Some(50), 2)); // at 0 and 50 ms
    }

    #[test]
    fn vram_reserve_and_small_tables_apply_to_6_to_12_gb_nvidia_only() {
        const NV: u32 = driver_profile::NVIDIA;
        const MIB: u64 = 1 << 20;
        assert!(pack_enabled(None, None, NV, 8_192 * MIB, EIGHT_BELOW));
        assert!(!pack_enabled(None, None, NV, 12_288 * MIB, EIGHT_BELOW));
        assert!(pack_enabled(None, None, NV, 12_288 * MIB, TWELVE_BELOW));
        assert!(!pack_enabled(None, None, NV, 16_048 * MIB, TWELVE_BELOW));
        assert!(!pack_enabled(None, None, 0x1002, 8_192 * MIB, TWELVE_BELOW));
        assert!(pack_enabled(Some(true), Some(false), 0x1002, 16_048 * MIB, TWELVE_BELOW));
        assert!(!pack_enabled(Some(false), Some(true), NV, 8_192 * MIB, EIGHT_BELOW));
        assert_eq!(to_reserve(7_073 * MIB, 3_900 * MIB) / MIB, 3_900);
        assert_eq!(to_reserve(15_200 * MIB, 7_900 * MIB), 0);
        assert_eq!(to_reserve(1_500 * MIB, 900 * MIB), 0);
    }
}
