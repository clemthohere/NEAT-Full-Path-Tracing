//! Skodar: NVIDIA DLSS frame generation through NVIDIA Streamline, after
//! the way Darner (a fork of the same base, GPL-3.0) drives it and the
//! Skodar porting package (`Skodar-FrameGen`) carries it into forks.
//!
//! The difference to a frame generator of our own is who shows the frames:
//! here Streamline's swap chain does, at the driver's pace, instead of
//! [`super::screen`] presenting as it always does. Everything else stays
//! the renderer's: DLSS Super Resolution (NGX, in [`super::dlss`]) gives the
//! frame's depth and motion vectors, whose copies are made at the present
//! (see [`next_set`]), and the screen presents as it always does, through
//! Streamline's proxy of its swap chain.
//!
//! Chosen at the start (`frame_generator = skodar` in the settings, or
//! `LARP_FRAME_GENERATOR=skodar`, then a restart; `dlss`, and no generator
//! named at all, are the same with `frame_generation` on): Streamline has to be in
//! before the card's device is made ([`super::card`]), the graphics queue is
//! made through its proxy of the device, and the swap chain through its
//! proxy of the factory. With anything missing (the folder, a signature,
//! the feature on this card, HAGS off, a proxy) the renderer runs as it does
//! without it, with a line in the log that says why. The folder is
//! `LARP_SKODAR_PATH`, else `LARP_STREAMLINE_PATH`, else
//! `LARP_STREAMLINE_DIR`, else `streamline` beside the program (where
//! `scripts/get-runtimes.ps1`'s Streamline component puts it):
//! `sl.interposer.dll`, `sl.common.dll`, `sl.dlss_g.dll`, `sl.reflex.dll`,
//! `sl.pcl.dll` and `nvngx_dlssg.dll`, NVIDIA's own files. Streamline sets
//! NGX up with its plugin folders as model folders, so beside its own folder
//! the folders that hold an NGX model beside the program (`dlss` first) and
//! the folder `LARP_DLSS_PATH` names are plugin folders too: without them
//! NGX, set up here first, does not find Super Resolution's model in `dlss`
//! and answers "feature not found" (0xBAD00004) when the renderer's own NGX
//! set-up asks, so DLSS Super Resolution stays off while frame generation
//! runs.
//! No NVIDIA binary is part of this program.
//!
//! Streamline is used with manual hooking: nothing of D3D12 or DXGI is hooked
//! globally; only the objects handed to `slUpgradeInterface` are proxies.
//!
//! Where this port stands to the package it came from: Hustler has no
//! `dlssfg` layer of its own, so the settings are read here directly
//! (`frame_generator`/`frame_generation`), the card takes the place of the
//! old host, and there is no second Streamline backend to stay off. Hustler
//! gives the title's camera ([`super::dlss::Captured`], from its viewport
//! record) and how it moved since the frame before, which is what DLSS-G
//! places by what a moving thing uncovers; where there is none the constants
//! are the projection-only ones. NVIDIA Reflex through
//! NVAPI is deferred while this is in ([`super::reflex`]), so the two never
//! fight; instead the tick path there drives this module's Reflex sleep and
//! markers ([`reflex_sleep`], [`reflex_marker`]) and gives it the mode
//! ([`reflex_mode`]) while this is in.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub(crate) mod abi;

use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_void};
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use larp_game::settings::Target;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::Win32::Graphics::Dxgi::IDXGIFactory2;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

use crate::d3d::err;

const INTERPOSER: &str = "sl.interposer.dll";
/// NGX's project id: the one [`super::ngx`] gives NGX, so that both of the
/// process's starts of NGX name the same project.
const PROJECT_ID: &CStr = c"6e0c1f52-5b0a-4c1e-9d63-2f1a7c9b4d10";
const ENGINE_VERSION: &CStr = c"1.0";
/// Frame generation's viewport.
const VIEWPORT: u32 = 0;

/// The state the copies of depth and motion vectors are in at the present
/// (non-pixel shader resource).
pub(crate) const INPUT_STATE: u32 = 0x40;

/// The value of the `skodar` choice of the `frame_generator` setting, in
/// `larp_game::settings`: `dlss` 1, `xess` 3, `skodar` 4 in this
/// fork (the package's own numbering had two more generators before it).
pub(crate) const GENERATOR_SKODAR: f64 = 4.0;
/// The value of `dlss`, which is this too.
pub(crate) const GENERATOR_DLSS: f64 = 1.0;

/// The most frames generated to one of the title's (6x, on an RTX 50).
const MOST_GENERATED: u32 = 5;
/// The value of `auto`: the driver picks the rate ([`abi::DLSSG_DYNAMIC`]).
const AUTO: f64 = 6.0;

/// How many frames are generated to each of the title's for a value of the
/// `frame_generation` setting (`off` 0, `2x` 1 to `6x` 5, `auto` 6): 0 off,
/// else the value itself. `auto` is 1 where nobody picks a rate.
fn count_from(value: Option<f64>) -> u32 {
    match value {
        Some(AUTO) => 1,
        Some(v) if v >= 0.5 => (v.round() as u32).min(MOST_GENERATED),
        _ => 0,
    }
}

/// Frames generated to each of the title's, as the settings ask now.
pub(crate) fn wanted_count() -> u32 {
    count_from(crate::settings::wanted(Target::FrameGeneration))
}

/// The driver is to pick the rate itself.
pub(crate) fn auto_wanted() -> bool {
    crate::settings::wanted(Target::FrameGeneration) == Some(AUTO)
}

/// Whether these frames are Streamline's to make: `skodar` always, `dlss`
/// (and nothing said, which is the best the card has) where there are any.
fn ours(generator: Option<f64>, count: u32) -> bool {
    match generator {
        Some(GENERATOR_SKODAR) => true,
        Some(GENERATOR_DLSS) | None => count > 0,
        _ => false,
    }
}

/// Skodar is the frame generator asked for now ([`ours`]; `frame_generator`
/// in the settings, or `LARP_FRAME_GENERATOR`).
pub(crate) fn asked() -> bool {
    ours(crate::settings::wanted(Target::FrameGenerator), wanted_count())
}

/// Whether Skodar was asked for when Streamline had to be loaded, before the
/// device was made. Read once, at [`init`]: a choice made while the game
/// runs cannot load Streamline any more, so it is kept in the file by the
/// settings and takes effect at the next start.
static AT_START: OnceLock<bool> = OnceLock::new();

/// The value [`AT_START`] was set to, or (before [`init`]) what is asked now.
fn at_start() -> bool {
    AT_START.get().copied().unwrap_or_else(asked)
}

/// Whether a DLSS dispatch's depth and motion vectors are to be captured
/// for a present: Skodar was asked for at the start. (Whether it can
/// generate is [`ready`]'s question, at the present.)
pub(crate) fn capturing() -> bool {
    at_start()
}

/// Pictures are asked for of another generator than this run can have: Streamline went in before the device, or did not
/// ([`AT_START`]). They come from the next start on.
pub(crate) fn comes_late() -> bool {
    late(crate::settings::wanted(Target::FrameGenerator), wanted_count(), at_start())
}

/// Why no pictures are made although the game started with NVIDIA's frame generation chosen, for the menu.
pub(crate) fn hindered() -> Option<&'static str> {
    MISSING.get().filter(|_| at_start() && asked() && wanted_count() > 0).map(String::as_str)
}

fn late(generator: Option<f64>, count: u32, at_start: bool) -> bool {
    let theirs = generator == Some(super::xess::GENERATOR_XESS);
    count > 0 && if at_start { theirs } else { ours(generator, count) }
}

/// The folder of Streamline's files.
fn folder() -> PathBuf {
    for name in ["LARP_SKODAR_PATH", "LARP_STREAMLINE_PATH", "LARP_STREAMLINE_DIR"] {
        if let Some(dir) = std::env::var_os(name).filter(|v| !v.is_empty()) {
            return PathBuf::from(dir);
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("streamline")))
        .unwrap_or_else(|| PathBuf::from("streamline"))
}

/// The library's exports.
struct Sl {
    init: abi::SlInit,
    is_feature_supported: abi::SlIsFeatureSupported,
    set_tag_for_frame: abi::SlSetTagForFrame,
    get_feature_requirements: abi::SlGetFeatureRequirements,
    get_feature_version: abi::SlGetFeatureVersion,
    upgrade_interface: abi::SlUpgradeInterface,
    set_constants: abi::SlSetConstants,
    get_native_interface: abi::SlGetNativeInterface,
    get_feature_function: abi::SlGetFeatureFunction,
    get_new_frame_token: abi::SlGetNewFrameToken,
    free_resources: abi::SlFreeResources,
    set_d3d_device: abi::SlSetD3DDevice,
}

static SL: OnceLock<Sl> = OnceLock::new();

/// The per-feature functions, once the device is set.
struct Functions {
    dlssg_set_options: abi::SlDlssgSetOptions,
    dlssg_get_state: abi::SlDlssgGetState,
    reflex_set_options: abi::SlReflexSetOptions,
    reflex_sleep: abi::SlReflexSleep,
    pcl_set_marker: abi::SlPclSetMarker,
    /// Reflex's latency reports (`slReflexGetState`): optional, for the log's latency line.
    reflex_get_state: Option<abi::SlReflexGetState>,
}

static FUNCTIONS: OnceLock<Functions> = OnceLock::new();

/// Streamline's proxies, kept for the run: the device the graphics queue
/// was made with, and that queue, which the swap chain is made on. (The
/// package's optional swap chain on a queue of its own is not ported: the
/// screen's queue is the graphics queue here, as the package's default.)
struct Proxies {
    _device: ID3D12Device,
    queue: ID3D12CommandQueue,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Proxies {}
// SAFETY: as above.
unsafe impl Sync for Proxies {}

static PROXIES: OnceLock<Proxies> = OnceLock::new();

/// Why Streamline's frame generation is not there (empty before the start
/// looked); set once.
static MISSING: OnceLock<String> = OnceLock::new();
/// The screen's swap chain is Streamline's proxy.
static SWAP_CHAIN_PROXIED: AtomicBool = AtomicBool::new(false);
/// The most frames the card generates to each of the title's, the highest the
/// driver has said (1 until it says: before frames are generated, and for a
/// moment after a pause, it can say 1 on a card that makes five).
static MOST: AtomicU32 = AtomicU32::new(1);
/// The most the driver takes, once it refused more.
static TAKEN: AtomicU32 = AtomicU32::new(u32::MAX);

/// Whether the driver picks a rate itself: [`UNSAID`] so far (as for
/// [`MOST`]), [`REFUSED`] when it was given, or it [`PICKS`].
static DYNAMIC: AtomicU32 = AtomicU32::new(UNSAID);
const UNSAID: u32 = 0;
const REFUSED: u32 = 1;
const PICKS: u32 = 2;

fn most() -> u32 {
    MOST.load(Relaxed).min(TAKEN.load(Relaxed)).max(1)
}

/// The most generated frames per title frame the card itself reports supporting
/// (1 on RTX 40, up to 5 on RTX 50), used by Reflex tick-hold pacing (`14cf6de`).
pub(crate) fn by_itself() -> u32 {
    MOST.load(Relaxed).max(1)
}

/// What the driver says the card can do.
fn heard(state: &abi::DlssgState) {
    MOST.fetch_max(state.num_frames_to_generate_max, Relaxed);
    if state.is_dynamic_mfg_supported != 0 {
        // (Refused stays refused.)
        let _ = DYNAMIC.compare_exchange(UNSAID, PICKS, Relaxed, Relaxed);
    }
}

/// The mode and the count of frames to give the driver for what is asked for.
fn mode_for(count: u32, auto: bool, most: u32, picks: bool) -> Given {
    match count {
        0 => OFF,
        _ if auto && picks => Given { mode: abi::DLSSG_DYNAMIC, count: 1 },
        _ => Given { mode: abi::DLSSG_ON, count: count.min(most.max(1)) },
    }
}

/// What to give next where the driver did not take `refused`; none: there is
/// nothing less than one frame.
fn less(refused: Given) -> Option<Given> {
    match refused {
        Given { mode: abi::DLSSG_DYNAMIC, .. } => Some(Given { mode: abi::DLSSG_ON, count: 1 }),
        Given { mode: abi::DLSSG_ON, count: 2.. } => Some(Given { count: refused.count - 1, ..refused }),
        _ => None,
    }
}

/// What the options last given say: the mode, and frames generated to each of
/// the title's (0 off). One caller at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Given {
    mode: u32,
    count: u32,
}

const OFF: Given = Given { mode: abi::DLSSG_OFF, count: 0 };

static GIVEN: Mutex<Given> = Mutex::new(OFF);

fn given() -> std::sync::MutexGuard<'static, Given> {
    GIVEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the driver last said after a present: the frames it showed for it
/// (the title's and the generated), and its status.
static SHOWN: AtomicU32 = AtomicU32::new(0);
static STATUS: AtomicU32 = AtomicU32::new(0);
/// Presents since the last state poll in [`presented`] (reset by [`resizing`]).
static PRESENTED_COUNT: AtomicU64 = AtomicU64::new(0);
/// Last frame number passed to [`present`], used to obtain a token when clearing
/// active Streamline resource tags in [`resizing`].
static LAST_FRAME: AtomicU64 = AtomicU64::new(0);
/// Set if `slDLSSGSetOptions(OFF)` failed in [`present`] so [`resizing`] retries it.
static OFF_FAILED: AtomicBool = AtomicBool::new(false);

macro_rules! once {
    ($level:ident, $($arg:tt)*) => {{
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::$level!($($arg)*));
    }};
}

/// Loads Streamline and asks for frame generation and Reflex, where it was
/// chosen; before the card's device is made ([`super::card::make`]). Fails
/// soft: what is not there (the folder, a signature, the feature on this
/// card, HAGS off) is logged once and left off, and the run goes on as it
/// would without Skodar. What was asked for at this moment is kept
/// ([`AT_START`]): changing the choice while the game runs is kept in the
/// settings file and takes effect at the next start, because Streamline can
/// no longer go in before the device.
pub(crate) fn init() {
    let _ = AT_START.set(asked());
    if !at_start() {
        let _ = MISSING.set("not chosen at the start (frame_generator = skodar in the settings, then a restart)".into());
        return;
    }
    if let Err(why) = load_and_init() {
        tracing::warn!(folder = %folder().display(), "Skodar (Streamline): {why}; its frame generation is off for this run, and the game runs as it would without it");
        let _ = MISSING.set(why);
    }
}

fn load_and_init() -> Result<(), String> {
    let dir = folder();
    let path = std::path::absolute(dir.join(INTERPOSER)).map_err(|e| e.to_string())?;
    if !path.is_file() {
        return Err(format!("no {INTERPOSER} in {} (LARP_SKODAR_PATH)", dir.display()));
    }
    verify_signature(&path)?;
    let sl = match SL.get() {
        Some(sl) => sl,
        None => {
            let loaded = load(&path)?;
            SL.get_or_init(|| loaded)
        }
    };
    // Its own folder first, then the folders beside the program that hold
    // an NGX model (`dlss`, then `streamline`: [`super::ngx::model_folders`]),
    // then the folder `LARP_DLSS_PATH` names, where it names one. Streamline
    // sets NGX up with these plugin folders as its model folders, and the
    // renderer's own NGX set-up then finds DLSS's model only there: with
    // Super Resolution's model in `dlss` alone NGX answers "feature not
    // found" (0xBAD00004) and Super Resolution stays off while frame
    // generation runs (the module's comment).
    let mut plugin_folders: Vec<PathBuf> = vec![dir.clone()];
    for model in super::ngx::model_folders() {
        if !plugin_folders.contains(&model) {
            plugin_folders.push(model);
        }
    }
    if let Some(dlss) = std::env::var_os("LARP_DLSS_PATH").filter(|p| !p.is_empty()).map(PathBuf::from)
        && !plugin_folders.contains(&dlss)
    {
        plugin_folders.push(dlss);
    }
    let wides: Vec<Vec<u16>> = plugin_folders.iter().map(|p| wide(p)).collect();
    let paths: Vec<*const u16> = wides.iter().map(|w| w.as_ptr()).collect();
    let log_dir = std::env::var_os("LARP_STREAMLINE_LOG").filter(|v| !v.is_empty() && v != "0").map(PathBuf::from);
    let log_wide = log_dir.as_deref().map(wide);
    let features = [abi::FEATURE_DLSS_G, abi::FEATURE_REFLEX, abi::FEATURE_PCL];
    let preferences = abi::Preferences {
        base: abi::BaseStructure::new(abi::PREFERENCES, 1),
        show_console: false,
        log_level: if log_dir.is_some() { abi::LOG_VERBOSE } else { abi::LOG_DEFAULT },
        paths_to_plugins: paths.as_ptr(),
        num_paths_to_plugins: paths.len() as u32,
        path_to_logs_and_data: log_wide.as_ref().map_or(std::ptr::null(), |w| w.as_ptr()),
        allocate_callback: std::ptr::null(),
        release_callback: std::ptr::null(),
        log_message_callback: Some(log_message),
        // No downloads: only what is in the folder runs.
        flags: abi::DISABLE_CL_STATE_TRACKING
            | abi::DISABLE_DEBUG_TEXT
            | abi::USE_MANUAL_HOOKING
            | abi::USE_DXGI_FACTORY_PROXY
            | abi::USE_FRAME_BASED_RESOURCE_TAGGING,
        features_to_load: features.as_ptr(),
        num_features_to_load: features.len() as u32,
        application_id: 0,
        engine: abi::ENGINE_CUSTOM,
        engine_version: ENGINE_VERSION.as_ptr(),
        project_id: PROJECT_ID.as_ptr(),
        render_api: abi::RENDER_API_D3D12,
    };
    // SAFETY: a filled preferences structure; the library copies what it keeps.
    let code = unsafe { (sl.init)(&preferences, abi::SDK_VERSION) };
    if code != abi::RESULT_OK {
        return Err(format!("slInit failed: {} ({code})", abi::result_name(code)));
    }
    // (The one the device is made on, which need not be the first that is plugged in.)
    let luid = super::card::cards()?.first().ok_or("no graphics adapter")?.1.AdapterLuid;
    let supported = |feature: u32, name: &str| -> Result<(), String> {
        let info = abi::AdapterInfo {
            base: abi::BaseStructure::new(abi::ADAPTER_INFO, 1),
            device_luid: std::ptr::from_ref(&luid).cast(),
            device_luid_size: size_of_val(&luid) as u32,
            vk_physical_device: std::ptr::null_mut(),
        };
        // SAFETY: an adapter description that lives through the call.
        let code = unsafe { (sl.is_feature_supported)(feature, &info) };
        let needs = requirements(sl, feature);
        if code == abi::RESULT_OK {
            tracing::info!(requirements = needs, "Streamline: {name} is supported on this card");
            Ok(())
        } else {
            let hint = match code {
                abi::RESULT_OS_DISABLED_HWS => " (turn on Hardware-accelerated GPU scheduling in Windows' graphics settings)",
                abi::RESULT_DRIVER_OUT_OF_DATE => " (update the NVIDIA driver)",
                _ => "",
            };
            Err(format!("{name} is not supported here: {} ({code}){hint}; {needs}", abi::result_name(code)))
        }
    };
    supported(abi::FEATURE_DLSS_G, "DLSS frame generation")?;
    supported(abi::FEATURE_REFLEX, "Reflex")?;
    tracing::info!(library = %path.display(), sdk = "2.14.16", "Streamline loaded (manual hooking, no downloads)");
    Ok(())
}

/// Checks the Authenticode signature of `path` (`WinVerifyTrust`, no
/// prompt, no revocation lookup), as the old renderer's Streamline module
/// did before loading the interposer: an unsigned or tampered library is
/// never loaded.
/// A GUID as the headers lay it out.
#[repr(C)]
#[derive(Clone, Copy)]
struct Guid(u32, u16, u16, [u8; 8]);

fn verify_signature(path: &Path) -> Result<(), String> {
    #[repr(C)]
    struct FileInfo {
        size: u32,
        path: *const u16,
        file: *mut c_void,
        subject: *const Guid,
    }
    #[repr(C)]
    struct TrustData {
        size: u32,
        policy_callback_data: *mut c_void,
        sip_client_data: *mut c_void,
        ui_choice: u32,
        revocation_checks: u32,
        union_choice: u32,
        file: *mut FileInfo,
        state_action: u32,
        state_data: *mut c_void,
        url_reference: *mut c_void,
        provider_flags: u32,
        ui_context: u32,
        signature_settings: *mut c_void,
    }
    #[link(name = "wintrust")]
    unsafe extern "system" {
        fn WinVerifyTrust(window: *mut c_void, action: *const Guid, data: *mut TrustData) -> i32;
    }
    /// `WINTRUST_ACTION_GENERIC_VERIFY_V2`.
    const GENERIC_VERIFY_V2: Guid = Guid(0x00aac56b, 0xcd44, 0x11d0, [0x8c, 0xc2, 0x00, 0xc0, 0x4f, 0xc2, 0x95, 0xee]);
    let name = wide(path);
    let mut file = FileInfo { size: size_of::<FileInfo>() as u32, path: name.as_ptr(), file: std::ptr::null_mut(), subject: std::ptr::null() };
    let mut data = TrustData {
        size: size_of::<TrustData>() as u32,
        policy_callback_data: std::ptr::null_mut(),
        sip_client_data: std::ptr::null_mut(),
        ui_choice: 2,
        revocation_checks: 0,
        union_choice: 1,
        file: &mut file,
        state_action: 1,
        state_data: std::ptr::null_mut(),
        url_reference: std::ptr::null_mut(),
        // NR verification must stay offline, including chain retrieval.
        provider_flags: 0x10,
        ui_context: 0,
        signature_settings: std::ptr::null_mut(),
    };
    // SAFETY: structures of the layouts `wintrust.h` gives, alive for the calls.
    let status = unsafe {
        let status = WinVerifyTrust(std::ptr::null_mut(), &GENERIC_VERIFY_V2, &mut data);
        data.state_action = 2;
        WinVerifyTrust(std::ptr::null_mut(), &GENERIC_VERIFY_V2, &mut data);
        status
    };
    if status != 0 {
        return Err(format!("{} is not validly signed (WinVerifyTrust {status:#010x})", path.display()));
    }
    Ok(())
}

fn requirements(sl: &Sl, feature: u32) -> String {
    // SAFETY: plain data; pointers null, counts zero.
    let mut r: abi::FeatureRequirements = unsafe { std::mem::zeroed() };
    r.base = abi::BaseStructure::new(abi::FEATURE_REQUIREMENTS, 2);
    // SAFETY: a structure to fill.
    if unsafe { (sl.get_feature_requirements)(feature, &mut r) } != abi::RESULT_OK {
        return "requirements not known".into();
    }
    format!(
        "OS {} (needs {}), driver {} (needs {}){}{}",
        r.os_version_detected,
        r.os_version_required,
        r.driver_version_detected,
        r.driver_version_required,
        if r.flags & abi::REQUIRES_HARDWARE_SCHEDULING != 0 { ", hardware GPU scheduling" } else { "" },
        if r.flags & abi::REQUIRES_VSYNC_OFF != 0 { ", v-sync off" } else { "" },
    )
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn load(path: &Path) -> Result<Sl, String> {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    let file = wide(path);
    // Its own folder and System32 only, never the current folder.
    // SAFETY: a terminated full path.
    let module =
        unsafe { LoadLibraryExW(file.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() {
        return Err(format!("{INTERPOSER} did not load ({})", std::io::Error::last_os_error()));
    }
    let find = |name: &CStr| {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }
            .map(|f| f as *const c_void)
            .ok_or_else(|| format!("{INTERPOSER} has no {}", name.to_string_lossy()))
    };
    macro_rules! get {
        ($name:literal, $t:ty) => {
            // SAFETY: the export of that name has the header's signature.
            unsafe { std::mem::transmute::<*const c_void, $t>(find($name)?) }
        };
    }
    // The module stays loaded for the run.
    Ok(Sl {
        init: get!(c"slInit", abi::SlInit),
        is_feature_supported: get!(c"slIsFeatureSupported", abi::SlIsFeatureSupported),
        set_tag_for_frame: get!(c"slSetTagForFrame", abi::SlSetTagForFrame),
        get_feature_requirements: get!(c"slGetFeatureRequirements", abi::SlGetFeatureRequirements),
        get_feature_version: get!(c"slGetFeatureVersion", abi::SlGetFeatureVersion),
        upgrade_interface: get!(c"slUpgradeInterface", abi::SlUpgradeInterface),
        set_constants: get!(c"slSetConstants", abi::SlSetConstants),
        get_native_interface: get!(c"slGetNativeInterface", abi::SlGetNativeInterface),
        get_feature_function: get!(c"slGetFeatureFunction", abi::SlGetFeatureFunction),
        get_new_frame_token: get!(c"slGetNewFrameToken", abi::SlGetNewFrameToken),
        free_resources: get!(c"slFreeResources", abi::SlFreeResources),
        set_d3d_device: get!(c"slSetD3DDevice", abi::SlSetD3DDevice),
    })
}

/// Streamline's own log lines: errors and warnings in the log (each the
/// first time and then every thousandth), the rest at debug.
unsafe extern "C" fn log_message(kind: u32, message: *const c_char) {
    if message.is_null() {
        return;
    }
    // SAFETY: a terminated message for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    let text = text.trim_end();
    if text.contains("was not requested by the host") {
        return;
    }
    match kind {
        abi::LOG_ERROR | abi::LOG_WARN => {
            static SEEN: Mutex<Option<std::collections::HashMap<String, u64>>> = Mutex::new(None);
            // Without its leading `[time][thread]` marks, which change.
            let key = text.rsplit(']').next().unwrap_or(text).trim().to_owned();
            let times = {
                let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
                let seen = seen.get_or_insert_with(Default::default);
                if seen.len() >= 4096 && !seen.contains_key(&key) {
                    1
                } else {
                    let n = seen.entry(key).or_insert(0);
                    *n += 1;
                    *n
                }
            };
            if times == 1 || times.is_multiple_of(1000) {
                if kind == abi::LOG_ERROR {
                    tracing::error!(target: "skodar", times, "{text}");
                } else {
                    tracing::warn!(target: "skodar", times, "{text}");
                }
            }
        }
        _ => tracing::debug!(target: "skodar", "{text}"),
    }
}

/// The card's device is made: Streamline is given it, its feature functions
/// are fetched, and the graphics queue is made through its proxy of the
/// device. The native queue behind that proxy, for all the renderer's
/// graphics work; `None` to make the queue as before.
pub(crate) fn device_made(device: &ID3D12Device) -> Option<ID3D12CommandQueue> {
    let sl = SL.get()?;
    if MISSING.get().is_some() {
        return None;
    }
    let fail = |why: String| {
        tracing::warn!("Streamline: {why}; its frame generation is off for this run");
        let _ = MISSING.set(why);
        None
    };
    // SAFETY: the native device.
    let code = unsafe { (sl.set_d3d_device)(device.as_raw()) };
    if code != abi::RESULT_OK {
        return fail(format!("slSetD3DDevice failed: {} ({code})", abi::result_name(code)));
    }
    let function = |feature: u32, name: &CStr| -> Result<*mut c_void, String> {
        let mut f = std::ptr::null_mut();
        // SAFETY: a terminated name and an out pointer.
        let code = unsafe { (sl.get_feature_function)(feature, name.as_ptr(), &mut f) };
        if code != abi::RESULT_OK || f.is_null() {
            return Err(format!("no {} ({}, {code})", name.to_string_lossy(), abi::result_name(code)));
        }
        Ok(f)
    };
    macro_rules! f {
        ($feature:expr, $name:literal, $t:ty) => {
            // SAFETY: the function of that name has the header's signature.
            match function($feature, $name) {
                Ok(f) => unsafe { std::mem::transmute::<*mut c_void, $t>(f) },
                Err(why) => return fail(why),
            }
        };
    }
    let functions = Functions {
        dlssg_set_options: f!(abi::FEATURE_DLSS_G, c"slDLSSGSetOptions", abi::SlDlssgSetOptions),
        dlssg_get_state: f!(abi::FEATURE_DLSS_G, c"slDLSSGGetState", abi::SlDlssgGetState),
        reflex_set_options: f!(abi::FEATURE_REFLEX, c"slReflexSetOptions", abi::SlReflexSetOptions),
        reflex_sleep: f!(abi::FEATURE_REFLEX, c"slReflexSleep", abi::SlReflexSleep),
        pcl_set_marker: f!(abi::FEATURE_PCL, c"slPCLSetMarker", abi::SlPclSetMarker),
        // SAFETY: the function of that name has the header's signature.
        reflex_get_state: function(abi::FEATURE_REFLEX, c"slReflexGetState")
            .ok()
            .map(|f| unsafe { std::mem::transmute::<*mut c_void, abi::SlReflexGetState>(f) }),
    };
    for (feature, name) in [(abi::FEATURE_DLSS_G, "DLSS frame generation"), (abi::FEATURE_REFLEX, "Reflex")] {
        let mut version = abi::FeatureVersion {
            base: abi::BaseStructure::new(abi::FEATURE_VERSION, 1),
            version_sl: abi::Version::default(),
            version_ngx: abi::Version::default(),
        };
        // SAFETY: a structure to fill.
        if unsafe { (sl.get_feature_version)(feature, &mut version) } == abi::RESULT_OK {
            tracing::info!(streamline = %version.version_sl, ngx = %version.version_ngx, "Streamline: {name} loaded");
        }
    }
    // The graphics queue through the device's proxy.
    let mut raw = device.as_raw();
    // SAFETY: an owned reference of ours; on success `raw` is a new proxy
    // that holds its own reference to the device.
    let code = unsafe { (sl.upgrade_interface)(&mut raw) };
    if code != abi::RESULT_OK || raw.is_null() || raw == device.as_raw() {
        return fail(format!("the device was not upgraded: {} ({code})", abi::result_name(code)));
    }
    // SAFETY: the proxy's one reference, now ours.
    let proxy_device = unsafe { ID3D12Device::from_raw(raw) };
    let desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() };
    // SAFETY: plain queue creation through the proxy.
    let proxy_queue: ID3D12CommandQueue = match unsafe { proxy_device.CreateCommandQueue(&desc) } {
        Ok(q) => q,
        Err(e) => return fail(format!("no queue from the device's proxy ({e})")),
    };
    let mut native = std::ptr::null_mut();
    // SAFETY: a proxy queue; the native one comes back with a reference.
    let code = unsafe { (sl.get_native_interface)(proxy_queue.as_raw(), &mut native) };
    if code != abi::RESULT_OK || native.is_null() {
        return fail(format!("no native queue behind the proxy: {} ({code})", abi::result_name(code)));
    }
    // SAFETY: the reference slGetNativeInterface added.
    let native = unsafe { ID3D12CommandQueue::from_raw(native) };
    let _ = FUNCTIONS.set(functions);
    let _ = PROXIES.set(Proxies { _device: proxy_device, queue: proxy_queue });
    tracing::info!("Streamline: the graphics queue was made through its proxy of the device");
    Some(native)
}

/// For the swap chain: Streamline's proxy of `factory` and the queue proxy
/// to make it on; `None` to make it as before.
pub(crate) fn swap_chain_factory(factory: &IDXGIFactory2) -> Option<(IDXGIFactory2, ID3D12CommandQueue)> {
    let sl = SL.get()?;
    FUNCTIONS.get()?;
    let queue = PROXIES.get()?.queue.clone();
    let mut raw = factory.as_raw();
    // SAFETY: as for the device: a new proxy with its own reference.
    let code = unsafe { (sl.upgrade_interface)(&mut raw) };
    if code != abi::RESULT_OK || raw.is_null() || raw == factory.as_raw() {
        let why = format!("the DXGI factory was not upgraded: {} ({code})", abi::result_name(code));
        tracing::warn!("Streamline: {why}; its frame generation is off");
        let _ = MISSING.set(why);
        return None;
    }
    // SAFETY: the proxy's reference, now ours.
    Some((unsafe { IDXGIFactory2::from_raw(raw) }, queue))
}

/// The swap chain was made through the proxy, or could not be (`error`):
/// then it was made as before and Streamline's frame generation stays off.
pub(crate) fn swap_chain_made(proxied: bool, error: Option<&windows::core::Error>) {
    SWAP_CHAIN_PROXIED.store(proxied, Release);
    if proxied {
        tracing::info!("Streamline: the swap chain is Streamline's proxy; its frame generation can run on the screen's presents");
    } else {
        let why = format!("the swap chain could not be made through the proxy ({})", error.map(|e| e.to_string()).unwrap_or_default());
        tracing::warn!("Streamline: {why}; made as before, its frame generation off");
        let _ = MISSING.set(why);
    }
}

/// Streamline's frame generation can run: loaded, the device handed over,
/// and the swap chain its proxy.
pub(crate) fn ready() -> bool {
    FUNCTIONS.get().is_some() && SWAP_CHAIN_PROXIED.load(Acquire)
}

/// The most frames Streamline's frame generation makes to each of the
/// title's, or why it is not there. Before the swap chain is made, what the
/// start found.
#[allow(dead_code)]
pub(crate) fn offered() -> Result<u32, String> {
    if let Some(why) = MISSING.get() {
        return Err(why.clone());
    }
    if FUNCTIONS.get().is_none() {
        return Err("Streamline did not start".into());
    }
    Ok(most())
}

// Reflex, for `super::reflex` while Streamline is in. The package routed
// sleep, mode and markers through here, and so does Hustler: the NVAPI side
// is deferred while Skodar is in (see `super::reflex`), and the tick,
// submission and present there drive these instead. `reflex_ready` is the
// one the deferral stands on.

/// Streamline's Reflex can take the renderer's sleep and markers.
pub(crate) fn reflex_ready() -> bool {
    FUNCTIONS.get().is_some()
}

/// The driver's low latency mode through Streamline: 0 off, 1 on, 2 on with
/// boost. Streamline's result.
pub(crate) fn reflex_mode(mode: u32) -> i32 {
    let Some(f) = FUNCTIONS.get() else { return -1 };
    let options = abi::ReflexOptions {
        base: abi::BaseStructure::new(abi::REFLEX_OPTIONS, 1),
        mode,
        frame_limit_us: 0,
        use_markers_to_optimize: false,
        virtual_key: 0,
        id_thread: 0,
    };
    // SAFETY: filled options.
    unsafe { (f.reflex_set_options)(&options) }
}

fn token(frame: u64) -> Option<*mut abi::FrameToken> {
    let sl = SL.get()?;
    let index = (frame as u32).max(1);
    let mut token = std::ptr::null_mut();
    // SAFETY: an out pointer and an index.
    let code = unsafe { (sl.get_new_frame_token)(&mut token, &index) };
    (code == abi::RESULT_OK && !token.is_null()).then_some(token)
}

/// Reflex's sleep before the simulation of `frame`.
pub(crate) fn reflex_sleep(frame: u64) -> i32 {
    let (Some(f), Some(token)) = (FUNCTIONS.get(), token(frame)) else { return -1 };
    // SAFETY: thread-safe per `sl_reflex.h` for a live frame token.
    unsafe { (f.reflex_sleep)(token) }
}

/// A latency marker (`NV_LATENCY_MARKER_TYPE`, the same numbers as
/// Streamline's `PCLMarker`) for `frame`.
pub(crate) fn reflex_marker(kind: u32, frame: u64) -> i32 {
    let (Some(f), Some(token)) = (FUNCTIONS.get(), token(frame)) else { return -1 };
    // SAFETY: thread-safe per `sl_pcl.h` for a live frame token.
    unsafe { (f.pcl_set_marker)(kind, token) }
}

/// Reflex's last 64 frame reports (times in microseconds), when Streamline has them.
#[allow(dead_code)]
pub(crate) fn reflex_reports() -> Option<Box<abi::ReflexState>> {
    let get = FUNCTIONS.get()?.reflex_get_state?;
    let mut state = Box::<abi::ReflexState>::default();
    // SAFETY: a versioned structure to fill.
    let code = unsafe { get(&mut *state) };
    (code == abi::RESULT_OK && state.latency_report_available).then_some(state)
}

/// What a frame gives frame generation: our copies of its depth and motion
/// vectors (in [`INPUT_STATE`]) and what its upscaler dispatch said.
pub(crate) struct Frame<'a> {
    pub depth: &'a ID3D12Resource,
    pub vectors: &'a ID3D12Resource,
    pub render: [u32; 2],
    pub vectors_size: [u32; 2],
    /// FidelityFX's: multiplies the motion vectors into render pixels.
    pub vectors_scale: [f32; 2],
    /// In render pixels.
    pub jitter: [f32; 2],
    pub reset: bool,
    pub planes: [f32; 2],
    /// Vertical, radians.
    pub fov: f32,
    pub depth_inverted: bool,
    pub vectors_jittered: bool,
    /// The title's camera for this frame; without it, one at the origin that
    /// never moves (the larp-framegen build's constants).
    pub camera: Option<Eye>,
    /// The frame's colour without the interface, at the back buffer's size,
    /// in the state given; tagged where there is one.
    pub hudless: Option<(&'a ID3D12Resource, u32)>,
}

/// The title's camera: from the world into its view, and from there into the
/// picture, without jitter ([`super::dlss::camera_matrices`]; row vectors,
/// left-handed, as Streamline has them).
pub(crate) type Eye = [abi::Float4x4; 2];

/// The title's camera as Streamline takes it: camera space to clip space and
/// back; this frame's clip space to the frame before's and back; the camera's
/// place and axes in the world; and its projection.
#[derive(Clone, Copy)]
struct Camera {
    view_to_clip: abi::Float4x4,
    clip_to_view: abi::Float4x4,
    clip_to_prev_clip: abi::Float4x4,
    prev_clip_to_clip: abi::Float4x4,
    position: [f32; 3],
    up: [f32; 3],
    right: [f32; 3],
    forward: [f32; 3],
    near: f32,
    far: f32,
    /// Vertical, radians.
    fov: f32,
    aspect: f32,
}

/// A camera's place in the world and its axes: right, up, forward.
fn stands([to_view, _]: &Eye) -> ([f64; 3], [[f64; 3]; 3]) {
    let axes = [0, 1, 2].map(|i| [0, 1, 2].map(|j| f64::from(to_view[j][i])));
    let back = [0, 1, 2].map(|i| f64::from(to_view[3][i]));
    ([0, 1, 2].map(|j| -(0..3).map(|i| back[i] * axes[i][j]).sum::<f64>()), axes)
}

/// The picture of one camera to the picture of another. (The way between the
/// two places is taken before anything is multiplied: they are kilometres from
/// the world's middle, and a step apart.)
pub(super) fn picture_to_picture(from: &Eye, to: &Eye) -> abi::Float4x4 {
    let ((here, axes), (there, others)) = (stands(from), stands(to));
    let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
    let way = [0, 1, 2].map(|i| here[i] - there[i]);
    let turned = |a: [f64; 3], w: f64| [dot(a, others[0]), dot(a, others[1]), dot(a, others[2]), w];
    let view_to_view = [turned(axes[0], 0.0), turned(axes[1], 0.0), turned(axes[2], 0.0), turned(way, 1.0)];
    let wide = |m: &abi::Float4x4| m.map(|row| row.map(f64::from));
    let times = |a: [[f64; 4]; 4], b: [[f64; 4]; 4]| a.map(|row| [0, 1, 2, 3].map(|j| (0..4).map(|k| row[k] * b[k][j]).sum::<f64>()));
    times(times(wide(&unprojection(&from[1])), view_to_view), wide(&to[1])).map(|row| row.map(|v| v as f32))
}

impl Camera {
    /// From this frame's, and the frame's before (none: it stood still).
    fn of(eye: &Eye, before: Option<&Eye>, inverted: bool) -> Camera {
        let to_clip = &eye[1];
        let (position, [right, up, forward]) = stands(eye);
        let single = |v: [f64; 3]| v.map(|v| v as f32);
        let (sx, sy, a, b) = (f64::from(to_clip[0][0]), f64::from(to_clip[1][1]), f64::from(to_clip[2][2]), f64::from(to_clip[3][2]));
        // Depth is `a + b / z`: where it is 1 and where it is 0.
        let (one, none) = (b / (1.0 - a), if a == 0.0 { f64::INFINITY } else { -b / a });
        let (near, far) = if inverted { (one, none) } else { (none, if a == 1.0 { f64::INFINITY } else { one }) };
        let (clip_to_prev_clip, prev_clip_to_clip) = match before {
            Some(before) => (picture_to_picture(eye, before), picture_to_picture(before, eye)),
            None => (IDENTITY, IDENTITY),
        };
        Camera {
            view_to_clip: *to_clip,
            clip_to_view: unprojection(to_clip),
            clip_to_prev_clip,
            prev_clip_to_clip,
            position: single(position),
            up: single(up),
            right: single(right),
            forward: single(forward),
            near: near as f32,
            far: far as f32,
            fov: (2.0 * (1.0 / sy).atan()) as f32,
            aspect: (sy / sx) as f32,
        }
    }
}

const IDENTITY: abi::Float4x4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

/// A left-handed perspective projection in Streamline's layout (row
/// vectors): depth 0 at `near` and 1 at `far`, or reversed (Darner's).
fn projection(near: f32, far: f32, fov_y: f32, aspect: f32, inverted: bool) -> abi::Float4x4 {
    // A plane that is not a number (or a near plane at infinity) gives no
    // projection.
    if far.is_nan() || !(near > 0.0 && near.is_finite() && fov_y > 0.0 && fov_y < std::f32::consts::PI && aspect > 0.0) {
        return IDENTITY;
    }
    let y = 1.0 / (fov_y * 0.5).tan();
    let x = y / aspect;
    let infinite = !far.is_finite() || far > 1e30 || far <= near;
    let (a, b) = match (infinite, inverted) {
        (false, false) => (far / (far - near), -near * far / (far - near)),
        (false, true) => (near / (near - far), far * near / (far - near)),
        (true, false) => (1.0, -near),
        (true, true) => (0.0, near),
    };
    [[x, 0.0, 0.0, 0.0], [0.0, y, 0.0, 0.0], [0.0, 0.0, a, 1.0], [0.0, 0.0, b, 0.0]]
}

/// The inverse of [`projection`]'s form.
fn unprojection(m: &abi::Float4x4) -> abi::Float4x4 {
    let (x, y, a, b) = (m[0][0], m[1][1], m[2][2], m[3][2]);
    if x == 0.0 || y == 0.0 || b == 0.0 {
        return IDENTITY;
    }
    [[1.0 / x, 0.0, 0.0, 0.0], [0.0, 1.0 / y, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0 / b], [0.0, 0.0, 1.0, -a / b]]
}

/// Whether the title's camera is given to Streamline where there is one
/// (the default); `LARP_SKODAR_CAMERA=0` gives the projection only, as
/// Darner does, camera motion left to the motion vectors. Read once.
fn title_camera() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_SKODAR_CAMERA").is_none_or(|v| v != "0");
        if !on {
            tracing::info!("Skodar: LARP_SKODAR_CAMERA=0: the projection only, not the title's camera");
        }
        on
    })
}

/// The frame's camera as given to Streamline: none with
/// `LARP_SKODAR_CAMERA=0`.
fn camera_of<'a>(f: &'a Frame) -> Option<&'a Eye> {
    f.camera.as_ref().filter(|_| title_camera())
}

/// The last tagged frame's render, motion vector and back buffer sizes, and
/// its camera; a frame tagged at other sizes starts anew (reset). None after a
/// resize, and after a present without a tagged frame.
static LAST: Mutex<Option<Last>> = Mutex::new(None);

struct Last {
    sizes: [[u32; 2]; 3],
    eye: Option<Eye>,
}

/// Whether a frame's numbers are fit to give Streamline: its jitter, motion
/// vector scale and planes are numbers (the far plane may be infinite: an
/// endless projection), and its render and motion vector sizes are not 0
/// and fit in the copies (`copies`: depth's and the motion vectors' width
/// and height).
fn fit(jitter: [f32; 2], vectors_scale: [f32; 2], planes: [f32; 2], sizes: [[u32; 2]; 2], copies: [(u64, u32); 2]) -> bool {
    let finite = jitter.iter().chain(&vectors_scale).all(|v| v.is_finite());
    let planes = !planes.iter().any(|p| p.is_nan()) && planes[0].min(planes[1]).is_finite();
    let sizes = sizes
        .into_iter()
        .zip(copies)
        .all(|(size, (width, height))| !size.contains(&0) && u64::from(size[0]) <= width && size[1] <= height);
    finite && planes && sizes
}

/// A frame's constants. With the title's camera ([`Frame::camera`]) its
/// matrices, place and axes, so DLSS-G knows how the camera moved between
/// the frames (what a moving object uncovers is placed by it). Without, as
/// Darner makes them: the projection made of the field of view, the aspect
/// and the depth range; camera motion only in the motion vectors, the camera
/// at the origin and clip-to-previous-clip the identity. With
/// `LARP_SKODAR_CAMERA=0` ([`title_camera`]) always the latter.
fn constants(f: &Frame, before: Option<&Eye>, reset: bool) -> abi::Constants {
    let scale = |i: usize| {
        let s = if f.vectors_scale[i] == 0.0 { f.vectors_size[i] as f32 } else { f.vectors_scale[i] };
        s / f.vectors_size[i].max(1) as f32
    };
    let reset = reset || f.reset;
    if let Some(eye) = camera_of(f) {
        let c = Camera::of(eye, before.filter(|_| !reset), f.depth_inverted);
        return abi::Constants {
            base: abi::BaseStructure::new(abi::CONSTANTS, 2),
            camera_view_to_clip: c.view_to_clip,
            clip_to_camera_view: c.clip_to_view,
            clip_to_lens_clip: IDENTITY,
            clip_to_prev_clip: c.clip_to_prev_clip,
            prev_clip_to_clip: c.prev_clip_to_clip,
            jitter_offset: f.jitter,
            mvec_scale: [scale(0), scale(1)],
            camera_pinhole_offset: [0.0, 0.0],
            camera_pos: c.position,
            camera_up: c.up,
            camera_right: c.right,
            camera_fwd: c.forward,
            camera_near: c.near,
            camera_far: c.far,
            camera_fov: c.fov,
            camera_aspect_ratio: c.aspect,
            motion_vectors_invalid_value: 0.0,
            depth_inverted: abi::boolean(f.depth_inverted),
            camera_motion_included: abi::TRUE,
            motion_vectors_3d: abi::FALSE,
            reset: abi::boolean(reset),
            orthographic_projection: abi::FALSE,
            motion_vectors_dilated: abi::FALSE,
            motion_vectors_jittered: abi::boolean(f.vectors_jittered),
            min_relative_linear_depth_object_separation: 40.0,
        };
    }
    let (near, far) = (f.planes[0].min(f.planes[1]), f.planes[0].max(f.planes[1]));
    let aspect = f.render[0].max(1) as f32 / f.render[1].max(1) as f32;
    let to_clip = projection(near, far, f.fov, aspect, f.depth_inverted);
    abi::Constants {
        base: abi::BaseStructure::new(abi::CONSTANTS, 2),
        camera_view_to_clip: to_clip,
        clip_to_camera_view: unprojection(&to_clip),
        clip_to_lens_clip: IDENTITY,
        clip_to_prev_clip: IDENTITY,
        prev_clip_to_clip: IDENTITY,
        jitter_offset: f.jitter,
        mvec_scale: [scale(0), scale(1)],
        camera_pinhole_offset: [0.0, 0.0],
        camera_pos: [0.0, 0.0, 0.0],
        camera_up: [0.0, 1.0, 0.0],
        camera_right: [1.0, 0.0, 0.0],
        camera_fwd: [0.0, 0.0, 1.0],
        camera_near: near,
        camera_far: far,
        camera_fov: f.fov,
        camera_aspect_ratio: aspect,
        motion_vectors_invalid_value: 0.0,
        depth_inverted: abi::boolean(f.depth_inverted),
        camera_motion_included: abi::TRUE,
        motion_vectors_3d: abi::FALSE,
        reset: abi::boolean(reset),
        orthographic_projection: abi::FALSE,
        motion_vectors_dilated: abi::FALSE,
        motion_vectors_jittered: abi::boolean(f.vectors_jittered),
        min_relative_linear_depth_object_separation: 40.0,
    }
}

/// Whether a camera cut (`Frame::reset`) keeps DLSS-G active with a history
/// reset (`reset = 1` and identity prev/curr matrices) instead of dropping
/// DLSS-G off for the cut frame. Adapted from jorjanion (Ememas07/tequila #18,
/// GPL-3.0-or-later). `LARP_PC_SL_KEEP_ON_CUT=0` restores drop-on-cut.
fn keep_on_cut_value(raw: Option<&str>) -> bool {
    !raw.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

fn keep_on_cut() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| keep_on_cut_value(std::env::var("LARP_PC_SL_KEEP_ON_CUT").ok().as_deref()))
}

/// Camera-cut continuity policy: returns `(tag_frame, reset_history)`.
/// - On a non-cut frame: tags normally without resetting history.
/// - On a camera cut while DLSS-G is running with `keep = true` (default):
///   keeps DLSS-G active and resets camera/optical-flow history (`reset = 1`,
///   identity prev/curr matrices) to avoid Streamline sync-present stalls.
/// - With `keep = false` (`LARP_PC_SL_KEEP_ON_CUT=0`) while DLSS-G is running:
///   drops generation for the cut frame and clears history.
fn cut_action(cut: bool, was_on: bool, keep: bool) -> (bool, bool) {
    if !cut {
        (true, false)
    } else if keep || !was_on {
        (true, true)
    } else {
        (false, true)
    }
}

/// Before the screen presents a title frame of `size` through Streamline's
/// swap chain: the frame's constants and tags (with `frame`, the inputs of
/// its upscaler dispatch; without, tags emptied: a menu or a load), and the
/// options for `count` frames generated to it (0 off; `auto`: as many as the
/// driver picks, where it does), given when they change. `number` is the frame's number in Reflex's markers. True if
/// frames are generated to it.
/// One present goes without where it is to be switched off and on again ([`Stuck`]).
pub(crate) fn present(number: u64, frame: Option<&Frame>, size: [u32; 2], buffers: u32, count: u32, auto: bool) -> bool {
    if !ready() {
        return false;
    }
    let (Some(sl), Some(functions)) = (SL.get(), FUNCTIONS.get()) else { return false };
    let Some(token) = token(number) else {
        once!(warn, number, "Streamline: no frame token; frames are presented as they are");
        return false;
    };
    LAST_FRAME.store(number, Relaxed);
    let viewport = abi::ViewportHandle::new(VIEWPORT);
    let mut given = given();
    // A frame whose numbers are not fit ([`fit`]) is not tagged: frame
    // generation is off for it, as in a menu.
    let frame = frame.filter(|f| {
        let copies = [f.depth, f.vectors].map(|t| {
            // SAFETY: the description of a live texture.
            let desc = unsafe { t.GetDesc() };
            (desc.Width, desc.Height)
        });
        let fit = fit(f.jitter, f.vectors_scale, f.planes, [f.render, f.vectors_size], copies);
        if !fit {
            once!(
                warn,
                render = ?f.render,
                motion_vectors = ?f.vectors_size,
                copies = ?copies,
                jitter = ?f.jitter,
                mvec_scale = ?f.vectors_scale,
                planes = ?f.planes,
                "Skodar: a frame not tagged: its numbers are not finite or its sizes do not fit the copies (the first is logged)"
            );
        }
        fit
    });
    let rests = RESTS.swap(false, Relaxed);
    let cut = frame.is_some_and(|f| f.reset);
    let (tag_on_cut, cut_reset) = cut_action(cut, *given != OFF, keep_on_cut());
    let tagged = match frame {
        Some(f) if count > 0 && !rests && tag_on_cut => {
            let sizes = [f.render, f.vectors_size, size];
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            // No frame before it, a camera cut, or one of other sizes: start anew.
            let before = last.as_ref().filter(|l| l.sizes == sizes && !cut_reset);
            let constants = constants(f, before.and_then(|l| l.eye.as_ref()), before.is_none() || cut_reset);
            // SAFETY: constants for this frame and viewport.
            let code = unsafe { (sl.set_constants)(&constants, token, &viewport) };
            if code != abi::RESULT_OK {
                once!(warn, "Streamline frame generation: slSetConstants: {} ({code})", abi::result_name(code));
            }
            let mut depth = abi::Resource::texture(f.depth.as_raw(), INPUT_STATE);
            let mut vectors = abi::Resource::texture(f.vectors.as_raw(), INPUT_STATE);
            // The colour without the interface where there is one; else the
            // tag emptied, so none of an earlier frame's is taken.
            let mut hudless = f.hudless.map(|(t, state)| abi::Resource::texture(t.as_raw(), state));
            let hudless_tag = match hudless.as_mut() {
                Some(r) => abi::ResourceTag::new(r, abi::BUFFER_HUDLESS_COLOR, abi::VALID_UNTIL_PRESENT, abi::Extent::sized(size)),
                None => abi::ResourceTag::new(std::ptr::null_mut(), abi::BUFFER_HUDLESS_COLOR, abi::VALID_UNTIL_PRESENT, abi::Extent::sized(size)),
            };
            let tags = [
                abi::ResourceTag::new(&mut depth, abi::BUFFER_DEPTH, abi::VALID_UNTIL_PRESENT, abi::Extent::sized(f.render)),
                abi::ResourceTag::new(&mut vectors, abi::BUFFER_MOTION_VECTORS, abi::VALID_UNTIL_PRESENT, abi::Extent::sized(f.vectors_size)),
                hudless_tag,
            ];
            // SAFETY: tags of live textures in the state they are in at the
            // present, which follows the lists that wrote them on the queue.
            let tagged = unsafe { (sl.set_tag_for_frame)(token, &viewport, tags.as_ptr(), tags.len() as u32, std::ptr::null_mut()) };
            if tagged != abi::RESULT_OK {
                once!(warn, "Streamline frame generation: slSetTagForFrame: {} ({tagged})", abi::result_name(tagged));
            }
            once!(
                info,
                render = ?f.render,
                motion_vectors = ?f.vectors_size,
                picture = ?size,
                near = constants.camera_near,
                far = constants.camera_far,
                fov = constants.camera_fov,
                depth_inverted = f.depth_inverted,
                jitter = ?constants.jitter_offset,
                mvec_scale = ?constants.mvec_scale,
                camera = camera_of(f).is_some(),
                hudless = f.hudless.is_some(),
                "Streamline frame generation: the first frame with depth and motion vectors tagged"
            );
            // Said once each, when the title's camera or the colour without
            // the interface comes or goes.
            static HAD: AtomicU32 = AtomicU32::new(u32::MAX);
            let has = u32::from(camera_of(f).is_some()) | (u32::from(f.hudless.is_some()) << 1);
            if HAD.swap(has, Relaxed) != has {
                tracing::info!(
                    camera = camera_of(f).is_some(),
                    hudless = f.hudless.is_some(),
                    "Skodar: the title's camera (else a still one at the origin) and the colour without the interface, as given now"
                );
            }
            let done = code == abi::RESULT_OK && tagged == abi::RESULT_OK;
            *last = done.then_some(Last { sizes, eye: f.camera });
            done
        }
        _ => {
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
            if *given != OFF {
                // What was tagged may no longer hold what it did.
                let tags = [abi::BUFFER_DEPTH, abi::BUFFER_MOTION_VECTORS, abi::BUFFER_HUDLESS_COLOR]
                    .map(|kind| abi::ResourceTag::new(std::ptr::null_mut(), kind, abi::VALID_UNTIL_PRESENT, abi::Extent::sized(size)));
                // SAFETY: null tags.
                unsafe { (sl.set_tag_for_frame)(token, &viewport, tags.as_ptr(), tags.len() as u32, std::ptr::null_mut()) };
            }
            false
        }
    };
    let next = || mode_for(if tagged { count } else { 0 }, auto, most(), DYNAMIC.load(Relaxed) == PICKS);
    let mut wanted = next();
    if wanted != *given {
        let options = |of: Given| {
            let mut options = abi::DlssgOptions::new(of.mode);
            options.flags = abi::DLSSG_RETAIN_RESOURCES_WHEN_OFF;
            options.num_back_buffers = buffers;
            options.color_width = size[0];
            options.color_height = size[1];
            options.on_error_callback = Some(present_error);
            options.num_frames_to_generate = of.count.max(1);
            options
        };
        if *given == OFF {
            // The most the driver makes for these back buffers and size. (What it says later, with frames generated, counts too: [`presented`].)
            let mut state = abi::DlssgState::default();
            // SAFETY: a structure to fill, with the options it reads.
            let code = unsafe { (functions.dlssg_get_state)(&viewport, &mut state, &options(Given { mode: abi::DLSSG_ON, count: 1 })) };
            if code == abi::RESULT_OK {
                heard(&state);
                wanted = next();
            }
        }
        loop {
            // SAFETY: filled options for the viewport, on the presenting thread.
            let code = unsafe { (functions.dlssg_set_options)(&viewport, &options(wanted)) };
            if code == abi::RESULT_OK || code == abi::RESULT_WARN_OUT_OF_VRAM {
                tracing::info!(
                    on = wanted != OFF,
                    picked_by_the_driver = wanted.mode == abi::DLSSG_DYNAMIC,
                    generated_each = wanted.count,
                    asked = count,
                    most = most(),
                    code,
                    result = abi::result_name(code),
                    "Streamline frame generation switched"
                );
                OFF_FAILED.store(false, Relaxed);
                *given = wanted;
                if wanted == OFF {
                    SHOWN.store(0, Relaxed);
                    UNASKED.store(0, Relaxed);
                }
                break;
            }
            if wanted == OFF {
                tracing::warn!(
                    code,
                    result = abi::result_name(code),
                    "Streamline frame generation: slDLSSGSetOptions(OFF) failed; marking OFF so resources can be freed"
                );
                OFF_FAILED.store(true, Relaxed);
                *given = OFF;
                SHOWN.store(0, Relaxed);
                UNASKED.store(0, Relaxed);
                break;
            }
            once!(warn, ?wanted, "Streamline frame generation: slDLSSGSetOptions: {} ({code}); less is asked for", abi::result_name(code));
            let Some(rest) = less(wanted) else { break };
            match wanted.mode {
                abi::DLSSG_DYNAMIC => DYNAMIC.store(REFUSED, Relaxed),
                _ => TAKEN.store(rest.count, Relaxed),
            }
            wanted = rest;
        }
    }
    *given != OFF
}

unsafe extern "C" fn present_error(error: *const i32) {
    // SAFETY: the error for the call.
    let code = unsafe { error.as_ref() }.copied().unwrap_or(0);
    once!(warn, hresult = format_args!("{:#x}", code as u32), "Streamline frame generation: a present failed");
}

/// How often [`presented`] asks Streamline for its state, in presents.
const STATE_POLL_EVERY: u64 = 30;

/// Frames are asked for at a fixed rate, and the driver shows the title's alone: DLSS-G can stay like that after Alt+Tab, until it is switched off
/// and on again. The old renderer met it and had this remedy.
struct Stuck {
    /// So often in a row it said so.
    polls: u32,
    tried: Option<Instant>,
}

impl Stuck {
    /// Of 30 presents each ([`STATE_POLL_EVERY`]).
    const POLLS: u32 = 3;
    const AGAIN: Duration = Duration::from_secs(15);

    /// It showed `shown` for a present. (Windows shows no more than that of a window that is not in `front`.) Whether to switch it off and on now.
    fn heard(&mut self, shown: u32, given: Given, front: bool, now: Instant) -> bool {
        self.polls = if shown <= 1 && given.mode == abi::DLSSG_ON && front { self.polls + 1 } else { 0 };
        let now = (self.polls >= Self::POLLS && self.tried.is_none_or(|t| now - t >= Self::AGAIN)).then_some(now);
        if now.is_some() {
            *self = Stuck { polls: 0, tried: now };
        }
        now.is_some()
    }
}

static STUCK: Mutex<Stuck> = Mutex::new(Stuck { polls: 0, tried: None });
/// The next present is to go without generated frames.
static RESTS: AtomicBool = AtomicBool::new(false);

/// Presents since the driver was last asked what it showed.
static UNASKED: AtomicU32 = AtomicU32::new(0);

/// How many frames it showed for a present, where it says `said` after `presents` of them. NVIDIA's guide has it say the count of the last present, its
/// header the count since the last question: one present never has more than the title's frame and [`MOST_GENERATED`].
fn each(said: u32, presents: u32) -> u32 {
    let presents = presents.max(1);
    if said <= MOST_GENERATED + 1 { said } else { ((said + presents / 2) / presents).min(MOST_GENERATED + 1) }
}

/// After the screen's present through Streamline's swap chain: what the
/// driver showed for it, and a change of its status, for the log. Asked for
/// only every [`STATE_POLL_EVERY`]th present (the first, and the first after
/// a resize, included): this runs under the screen's lock
/// ([`super::screen`]'s `show`), where a Streamline call every present stalls it.
pub(crate) fn presented() {
    let given = *given();
    if !ready() || given == OFF {
        return;
    }
    let unasked = UNASKED.fetch_add(1, Relaxed) + 1;
    let Some(functions) = FUNCTIONS.get() else { return };
    if PRESENTED_COUNT.fetch_add(1, Relaxed) % STATE_POLL_EVERY != 0 {
        return;
    }
    let mut state = abi::DlssgState::default();
    let viewport = abi::ViewportHandle::new(VIEWPORT);
    // SAFETY: a structure to fill, no options.
    let code = unsafe { (functions.dlssg_get_state)(&viewport, &mut state, std::ptr::null()) };
    if code != abi::RESULT_OK {
        return;
    }
    UNASKED.store(0, Relaxed);
    let shown = each(state.num_frames_actually_presented, unasked);
    SHOWN.store(shown, Relaxed);
    // (More than it said before counts at the next present.)
    heard(&state);
    let front = crate::system::window::in_front();
    if STUCK.lock().unwrap_or_else(PoisonError::into_inner).heard(shown, given, front, Instant::now()) {
        RESTS.store(true, Relaxed);
        tracing::warn!(status = format_args!("{:#x}", state.status), "Streamline frame generation: only the title's own frames are shown; it is switched off and on again");
    }
    let before = STATUS.swap(state.status, Relaxed);
    if state.status != before {
        tracing::warn!(
            status = format_args!("{:#x}", state.status),
            "Streamline frame generation: status changed (0 fine, 1 picture too small, 2 Reflex not seen, 4 HDR format, \
             8 constants not valid, 16 back buffer index not asked)"
        );
    }
}

/// Upper bound on waiting for Streamline's DLSS-G inputs completion fence
/// during swapchain resize, so a stalled or removed device cannot hang forever.
const RESIZE_FENCE_TIMEOUT_MS: u32 = 2_000;

/// Waits on Streamline's `inputs_processing_completion_fence` until it reaches
/// `target` (bounded by [`RESIZE_FENCE_TIMEOUT_MS`]).
fn wait_inputs_fence(raw_fence: *mut c_void, target: u64) {
    if raw_fence.is_null() {
        return;
    }
    // SAFETY: Streamline returns a live `ID3D12Fence` owned by DLSS-G for the
    // lifetime of the feature on this thread; `from_raw_borrowed` borrows it
    // without taking ownership or calling `Release`.
    let Some(fence) = (unsafe { ID3D12Fence::from_raw_borrowed(&raw_fence) }) else {
        return;
    };
    // SAFETY: valid borrowed `ID3D12Fence`.
    let completed = unsafe { fence.GetCompletedValue() };
    // `u64::MAX` indicates device removal; waiting on it would only time out.
    if completed >= target || completed == u64::MAX {
        return;
    }
    // SAFETY: unnamed auto-reset Win32 event, initially non-signaled.
    match unsafe { CreateEventW(None, false, false, None) } {
        Ok(event) => {
            // SAFETY: valid borrowed fence and live event handle.
            match unsafe { fence.SetEventOnCompletion(target, event) } {
                Ok(()) => {
                    // SAFETY: live event handle; bounded timeout avoids an infinite wait.
                    let waited = unsafe { WaitForSingleObject(event, RESIZE_FENCE_TIMEOUT_MS) };
                    if waited != WAIT_OBJECT_0 {
                        // SAFETY: valid borrowed `ID3D12Fence`.
                        let now = unsafe { fence.GetCompletedValue() };
                        tracing::warn!(
                            target,
                            completed = now,
                            waited = waited.0,
                            "Streamline frame generation: timed out waiting for DLSS-G inputs completion fence on resize"
                        );
                    }
                }
                Err(e) => {
                    tracing::warn!(
                        error = %e,
                        target,
                        "Streamline frame generation: SetEventOnCompletion failed while draining DLSS-G inputs on resize"
                    );
                }
            }
            // SAFETY: `event` was created by `CreateEventW` above and is no longer awaited.
            let _ = unsafe { CloseHandle(event) };
        }
        Err(e) => {
            tracing::warn!(
                error = %e,
                target,
                "Streamline frame generation: CreateEventW failed while draining DLSS-G inputs on resize"
            );
        }
    }
}

/// The screen's swap chain buffers are about to be made again: frame
/// generation is off until the next present that tags a frame (Streamline
/// asks so).
pub(crate) fn resizing() {
    // The next tagged frame starts anew.
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    // The next present asks Streamline for its state again ([`presented`]).
    PRESENTED_COUNT.store(0, Relaxed);
    UNASKED.store(0, Relaxed);
    if ready()
        && let Some(functions) = FUNCTIONS.get()
    {
        let viewport = abi::ViewportHandle::new(VIEWPORT);
        let mut given = given();
        // 1. Switch DLSS-G off first so Streamline stops scheduling new work.
        if *given != OFF || OFF_FAILED.swap(false, Relaxed) {
            let options = abi::DlssgOptions::new(abi::DLSSG_OFF);
            // SAFETY: filled options for our viewport on the presenting thread.
            let code = unsafe { (functions.dlssg_set_options)(&viewport, &options) };
            if code != abi::RESULT_OK {
                tracing::warn!(
                    code,
                    result = abi::result_name(code),
                    "Streamline frame generation: slDLSSGSetOptions(OFF) failed on resize"
                );
            }
            *given = OFF;
            SHOWN.store(0, Relaxed);
        }
        // 2. Drain Streamline's async input-processing fence before releasing copies.
        let mut state = abi::DlssgState::default();
        // SAFETY: a versioned structure to fill; null options queries current state.
        let state_code = unsafe { (functions.dlssg_get_state)(&viewport, &mut state, std::ptr::null()) };
        if state_code == abi::RESULT_OK {
            if !state.inputs_processing_completion_fence.is_null() {
                wait_inputs_fence(
                    state.inputs_processing_completion_fence,
                    state.last_present_inputs_processing_completion_fence_value,
                );
            }
        } else {
            tracing::warn!(
                code = state_code,
                result = abi::result_name(state_code),
                "Streamline frame generation: slDLSSGGetState failed on resize"
            );
        }
        // 3. Clear active resource tags (depth, motion vectors, HUD-less) to null.
        if let (Some(sl), Some(tok)) = (SL.get(), token(LAST_FRAME.load(Relaxed))) {
            let tags = [abi::BUFFER_DEPTH, abi::BUFFER_MOTION_VECTORS, abi::BUFFER_HUDLESS_COLOR]
                .map(|kind| abi::ResourceTag::new(std::ptr::null_mut(), kind, abi::VALID_UNTIL_PRESENT, abi::Extent::default()));
            // SAFETY: null tags with a live frame token and viewport.
            let tag_code = unsafe { (sl.set_tag_for_frame)(tok, &viewport, tags.as_ptr(), tags.len() as u32, std::ptr::null_mut()) };
            if tag_code != abi::RESULT_OK {
                tracing::warn!(
                    code = tag_code,
                    result = abi::result_name(tag_code),
                    "Streamline frame generation: slSetTagForFrame(null) failed on resize"
                );
            }
        }
        drop(given);
    }
    // 4. Only after Streamline is off, its input fence has completed, and its
    // tags are cleared is it safe to drop the old copy textures.
    let _ = COPIES.lock().unwrap_or_else(PoisonError::into_inner).drain();
    LEFT.lock().unwrap_or_else(PoisonError::into_inner).clear();
    KEPT.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

/// Frames the driver showed for the title's last presented one (its own and
/// the generated), 0 while Streamline's frame generation is off.
pub(crate) fn shown_each() -> u32 {
    SHOWN.load(Relaxed)
}

/// Frames generated to each of the title's as last given (0 off; 1 where the
/// driver picks, which [`shown_each`] has).
pub(crate) fn generating() -> u32 {
    given().count
}

// ---- Copies of a frame's depth, motion vectors and HUD-less colour -------
//
// Streamline reads its tags on the card after the present, in work of its
// own no list of ours waits for. The title's depth and motion-vector
// textures are written again by the next frame, so what is tagged is a copy
// of each, made at the present on the screen's list ([`record_copies_begin`]
// / [`record_copies_end`]), and the colour without the interface is drawn
// into a copy of the back buffer by the screen. Copies rotate across a
// 4-slot ring ([`COPIES_RING`], adapted from Rum via Tequila `c925f15`,
// GPL-3.0-or-later) matching [`KEPT_PRESENT_COUNT`] = 4: slots fill lazily
// on cold start, in-flight frames never overwrite depth or motion vectors
// while frame generation reads an earlier frame's tagged resources, and a
// shape/format/mip-count change retires populated slots into [`LEFT`]
// without holding both locks at once.

/// Rotating `(depth, vectors, hudless)` copy slots, matching Streamline's `KEPT = 4`.
const COPIES_RING: usize = 4;
/// Presents a copy set is kept for after it was given to Streamline ([`keep`]).
const KEPT_PRESENT_COUNT: usize = COPIES_RING;
/// Retired copy sets stay alive at least this long so queued GPU work finishes.
const LEFT_GRACE: Duration = Duration::from_secs(2);

struct Ring<const N: usize, T> {
    slots: [Option<T>; N],
    next: usize,
}

impl<const N: usize, T: Clone> Ring<N, T> {
    const fn new() -> Self {
        Self { slots: [const { None }; N], next: 0 }
    }

    fn take_slot<K: PartialEq>(&mut self, of: &K, key: impl Fn(&T) -> &K) -> (usize, Option<T>, Vec<T>) {
        let idx = self.next % N;
        self.next = self.next.wrapping_add(1);
        let prev = self.slots[idx].take();
        if let Some(item) = prev.as_ref().filter(|item| key(item) == of) {
            return (idx, Some(item.clone()), Vec::new());
        }
        // Only retire already-filled slots when the shape/format changes, never during cold fill.
        let mut retired = Vec::new();
        if prev.as_ref().is_some_and(|item| key(item) != of)
            || self.slots.iter().any(|s| s.as_ref().is_some_and(|item| key(item) != of))
        {
            retired.extend(prev);
            for s in &mut self.slots {
                retired.extend(s.take());
            }
        }
        (idx, None, retired)
    }

    fn drain(&mut self) -> Vec<T> {
        self.next = 0;
        self.slots.iter_mut().filter_map(Option::take).collect()
    }

    fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }
}

/// One present's copies: depth and motion vectors as the sources are, and
/// the HUD-less colour at the back buffer's size and format, with its
/// render target view in the heap kept with it.
#[derive(Clone)]
#[allow(dead_code)]
pub(crate) struct CopySet {
    pub(crate) depth: ID3D12Resource,
    pub(crate) vectors: ID3D12Resource,
    pub(crate) hudless: ID3D12Resource,
    pub(crate) hudless_heap: ID3D12DescriptorHeap,
    pub(crate) hudless_view: D3D12_CPU_DESCRIPTOR_HANDLE,
}

type CopyKey = ((u64, u32, u16, i32), (u64, u32, u16, i32), ([u32; 2], i32));

#[derive(Clone)]
struct CopySlot {
    key: CopyKey,
    set: CopySet,
}

static COPIES: Mutex<Ring<COPIES_RING, CopySlot>> = Mutex::new(Ring::new());
/// Copies retired by a shape/format/mip change, which in-flight lists may still use.
static LEFT: Mutex<Vec<(Instant, CopySet)>> = Mutex::new(Vec::new());

/// The copy sets given to Streamline by the last [`KEPT_PRESENT_COUNT`]
/// presents, newest last (none where a present gave none).
static KEPT: Mutex<VecDeque<Option<CopySet>>> = Mutex::new(VecDeque::new());

/// Keeps `set` (or the lack of one) for [`KEPT_PRESENT_COUNT`] presents.
/// Called at every present that Streamline's proxy or Intel's shows.
pub(crate) fn keep(set: Option<&CopySet>) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.push_back(set.cloned());
    while kept.len() > KEPT_PRESENT_COUNT {
        kept.pop_front();
    }
    let all_none = kept.iter().all(Option::is_none);
    drop(kept);
    {
        let mut left = LEFT.lock().unwrap_or_else(PoisonError::into_inner);
        left.retain(|(at, _)| at.elapsed() < LEFT_GRACE);
    }
    if all_none {
        free_unwanted();
    }
}

/// Nothing Streamline was given is on its way any more. If the player switched frame generation off, what it took goes: the copies, and DLSS-G's own
/// pictures, which it keeps while it is off ([`present`] asks for that: in a menu it is only off for a while).
fn free_unwanted() {
    let drained = {
        let mut copies = COPIES.lock().unwrap_or_else(PoisonError::into_inner);
        if copies.is_empty() || wanted_count() > 0 {
            return;
        }
        copies.drain()
    };
    drop(drained);
    LEFT.lock().unwrap_or_else(PoisonError::into_inner).clear();
    if let Some(sl) = SL.get().filter(|_| ready() && *given() == OFF) {
        // SAFETY: a viewport of ours, on the presenting thread, which has no work of Streamline's left.
        let code = unsafe { (sl.free_resources)(abi::FEATURE_DLSS_G, &abi::ViewportHandle::new(VIEWPORT)) };
        tracing::info!(result = abi::result_name(code), "Streamline frame generation: switched off, and what it had on the card is free");
    }
}

/// A texture like `desc` in state `state`, or none (said once).
fn made_texture(device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES) -> Option<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a texture.
    match unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made) } {
        Ok(()) => made,
        Err(e) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(error = %e, "Skodar: a copy texture could not be made; that frame is presented as it is (said once)");
            }
            None
        }
    }
}

/// The next copy set for a present of `size` in `format`, from the depth
/// and motion-vector textures `depth` and `vectors`: made lazily per slot in
/// the 4-slot ring and replaced when any of their shapes, formats or mip
/// counts changes (retired slots stay held in [`LEFT`] and [`KEPT`]). `None`:
/// a copy could not be made.
pub(crate) fn next_set(
    device: &ID3D12Device,
    depth: &ID3D12Resource,
    vectors: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
) -> Option<CopySet> {
    // SAFETY: the descriptions of live textures.
    let (depth_desc, vectors_desc) = unsafe { (depth.GetDesc(), vectors.GetDesc()) };
    let key_of = |d: &D3D12_RESOURCE_DESC| (d.Width, d.Height, d.MipLevels, d.Format.0);
    let key = (key_of(&depth_desc), key_of(&vectors_desc), (size, format.0));
    let (idx, existing, retired) = COPIES.lock().unwrap_or_else(PoisonError::into_inner).take_slot(&key, |s| &s.key);
    if !retired.is_empty() {
        let now = Instant::now();
        LEFT.lock().unwrap_or_else(PoisonError::into_inner).extend(retired.into_iter().map(|old| (now, old.set)));
    }
    if let Some(slot) = existing {
        let set = slot.set.clone();
        COPIES.lock().unwrap_or_else(PoisonError::into_inner).slots[idx] = Some(slot);
        return Some(set);
    }
    // As the sources are, less what only their own use needs: a copy is
    // written by copies and read by Streamline.
    let like = |mut desc: D3D12_RESOURCE_DESC| {
        desc.Alignment = 0;
        desc.Flags &= D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
        desc
    };
    let hudless_desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0]),
        Height: size[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ..Default::default()
    };
    let depth_copy = made_texture(device, &like(depth_desc), D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)?;
    let vectors_copy = made_texture(device, &like(vectors_desc), D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)?;
    let hudless = made_texture(device, &hudless_desc, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)?;
    // SAFETY: plain creation of one view, in a heap of one.
    let (heap, hudless_view) = unsafe {
        let heap_desc = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default() };
        let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&heap_desc).map_err(err("a view of Skodar's HUD-less colour")).ok()?;
        let view = heap.GetCPUDescriptorHandleForHeapStart();
        device.CreateRenderTargetView(&hudless, None, view);
        (heap, view)
    };
    if idx == 0 {
        tracing::info!("Skodar: copies of a frame's depth, movement and HUD-less colour ({COPIES_RING}-slot ring): {key:?}");
    }
    let set = CopySet { depth: depth_copy, vectors: vectors_copy, hudless, hudless_heap: heap, hudless_view };
    let replaced = COPIES.lock().unwrap_or_else(PoisonError::into_inner).slots[idx].replace(CopySlot { key, set: set.clone() });
    if let Some(old) = replaced {
        LEFT.lock().unwrap_or_else(PoisonError::into_inner).push((Instant::now(), old.set));
    }
    Some(set)
}

/// One texture's change of layout, for [`turn`].
#[derive(Clone, Copy)]
struct Turn {
    from_layout: D3D12_BARRIER_LAYOUT,
    to_layout: D3D12_BARRIER_LAYOUT,
    before: D3D12_BARRIER_ACCESS,
    after: D3D12_BARRIER_ACCESS,
    sync_before: D3D12_BARRIER_SYNC,
    sync_after: D3D12_BARRIER_SYNC,
}

const COMMON_TURN: Turn = Turn {
    from_layout: D3D12_BARRIER_LAYOUT_COMMON,
    to_layout: D3D12_BARRIER_LAYOUT_COMMON,
    before: D3D12_BARRIER_ACCESS_COMMON,
    after: D3D12_BARRIER_ACCESS_COMMON,
    sync_before: D3D12_BARRIER_SYNC_ALL,
    sync_after: D3D12_BARRIER_SYNC_ALL,
};

/// Puts one barrier call of a layout change into `list`. The resources
/// whole: the copies are read and written whole.
///
/// # Safety
/// An open list; the resources live until it has run (kept by the caller).
unsafe fn turn(list: &ID3D12GraphicsCommandList7, resource: &ID3D12Resource, to: Turn) {
    let one = [D3D12_TEXTURE_BARRIER {
        SyncBefore: to.sync_before,
        SyncAfter: to.sync_after,
        AccessBefore: to.before,
        AccessAfter: to.after,
        LayoutBefore: to.from_layout,
        LayoutAfter: to.to_layout,
        // SAFETY: a borrowed pointer the barrier never releases.
        pResource: unsafe { std::mem::transmute_copy(resource) },
        Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE { IndexOrFirstMipLevel: u32::MAX, ..Default::default() },
        Flags: D3D12_TEXTURE_BARRIER_FLAG_NONE,
    }];
    let group = [D3D12_BARRIER_GROUP {
        Type: D3D12_BARRIER_TYPE_TEXTURE,
        NumBarriers: 1,
        Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: one.as_ptr() },
    }];
    // SAFETY: the caller's.
    unsafe { list.Barrier(&group) };
}

/// Builds a legacy D3D12 transition barrier for a whole `CopySet` texture
/// (created in legacy `D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE` and
/// handed to Streamline/XeSS with legacy `INPUT_STATE`).
fn legacy_transition(resource: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: borrowed COM pointer; `ResourceBarrier` does not take
                // ownership and `ManuallyDrop` ensures `pResource` is not released.
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

/// Before copying: the sources (at home in `COMMON` between lists, as
/// every texture of the renderer is) to copy sources via Enhanced Barriers,
/// and the legacy `CopySet` textures to copy destinations / render target via
/// legacy `ResourceBarrier` transitions.
///
/// # Safety
/// An open list of the screen's; the sources and `set` live until it runs.
pub(crate) unsafe fn record_copies_begin(list: &ID3D12GraphicsCommandList7, set: &CopySet, depth: &ID3D12Resource, vectors: &ID3D12Resource) {
    // SAFETY: the caller's.
    unsafe {
        turn(list, depth, Turn { to_layout: D3D12_BARRIER_LAYOUT_COPY_SOURCE, after: D3D12_BARRIER_ACCESS_COPY_SOURCE, sync_after: D3D12_BARRIER_SYNC_COPY, ..COMMON_TURN });
        turn(list, vectors, Turn { to_layout: D3D12_BARRIER_LAYOUT_COPY_SOURCE, after: D3D12_BARRIER_ACCESS_COPY_SOURCE, sync_after: D3D12_BARRIER_SYNC_COPY, ..COMMON_TURN });
        let barriers = [
            legacy_transition(&set.depth, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST),
            legacy_transition(&set.vectors, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST),
            legacy_transition(&set.hudless, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET),
        ];
        list.ResourceBarrier(&barriers);
    }
}

/// After copying and drawing the HUD-less colour: the sources home to
/// `COMMON` via Enhanced Barriers, and the legacy `CopySet` textures back to
/// where Streamline/XeSS reads them ([`INPUT_STATE`],
/// `D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE`) via legacy
/// `ResourceBarrier` transitions.
///
/// # Safety
/// As [`record_copies_begin`].
pub(crate) unsafe fn record_copies_end(list: &ID3D12GraphicsCommandList7, set: &CopySet, depth: &ID3D12Resource, vectors: &ID3D12Resource) {
    // SAFETY: the caller's.
    unsafe {
        let from_copy = Turn {
            from_layout: D3D12_BARRIER_LAYOUT_COPY_SOURCE,
            to_layout: D3D12_BARRIER_LAYOUT_COMMON,
            before: D3D12_BARRIER_ACCESS_COPY_SOURCE,
            after: D3D12_BARRIER_ACCESS_COMMON,
            sync_before: D3D12_BARRIER_SYNC_COPY,
            sync_after: D3D12_BARRIER_SYNC_ALL,
        };
        turn(list, depth, from_copy);
        turn(list, vectors, from_copy);
        let barriers = [
            legacy_transition(&set.depth, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
            legacy_transition(&set.vectors, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
            legacy_transition(&set.hudless, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
        ];
        list.ResourceBarrier(&barriers);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_with_unfit_numbers_are_not_tagged() {
        let copies = [(1920, 1080), (1920, 1080)];
        let sizes = [[1280, 720], [1280, 720]];
        assert!(fit([0.25, -0.25], [1.0, 1.0], [0.1, 1000.0], sizes, copies));
        // An endless far plane is a projection still.
        assert!(fit([0.0; 2], [1.0, 1.0], [f32::INFINITY, 0.1], sizes, copies));
        assert!(!fit([f32::NAN, 0.0], [1.0, 1.0], [0.1, 1000.0], sizes, copies));
        assert!(!fit([0.0; 2], [f32::INFINITY, 1.0], [0.1, 1000.0], sizes, copies));
        assert!(!fit([0.0; 2], [1.0, 1.0], [f32::NAN, 1000.0], sizes, copies));
        assert!(!fit([0.0; 2], [1.0, 1.0], [f32::INFINITY; 2], sizes, copies));
        assert!(!fit([0.0; 2], [1.0, 1.0], [0.1, 1000.0], [[1921, 720], [1280, 720]], copies));
        assert!(!fit([0.0; 2], [1.0, 1.0], [0.1, 1000.0], [[1280, 720], [1280, 1081]], copies));
        assert!(!fit([0.0; 2], [1.0, 1.0], [0.1, 1000.0], [[0, 720], [1280, 720]], copies));
    }

    #[test]
    fn frame_generation_values_become_generated_counts() {
        assert_eq!(count_from(None), 0);
        assert_eq!(count_from(Some(0.0)), 0);
        assert_eq!(count_from(Some(1.0)), 1);
        assert_eq!(count_from(Some(2.0)), 2);
        assert_eq!(count_from(Some(3.0)), 3);
        assert_eq!(count_from(Some(9.0)), 5);
        // The menu's choices are these values.
        let of = |key: &str, text: &str| {
            let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == key).unwrap();
            def.choices.iter().find(|c| c.text == text).unwrap_or_else(|| panic!("{key} = {text}")).value
        };
        for (text, count) in [("off", 0), ("2x", 1), ("3x", 2), ("4x", 3), ("5x", 4), ("6x", 5), ("auto", 1)] {
            assert_eq!(count_from(Some(of("frame_generation", text))), count, "{text}");
        }
        assert_eq!(of("frame_generation", "auto"), AUTO);
        assert_eq!((of("frame_generator", "dlss"), of("frame_generator", "skodar")), (GENERATOR_DLSS, GENERATOR_SKODAR));
    }

    #[test]
    fn dlss_is_streamlines_wherever_frames_are_asked_for() {
        for count in [0, 1, 5] {
            assert!(ours(Some(GENERATOR_SKODAR), count));
            assert_eq!(ours(Some(GENERATOR_DLSS), count), count > 0);
            assert_eq!(ours(None, count), count > 0);
            assert!(!ours(Some(crate::render::xess::GENERATOR_XESS), count) && !ours(Some(2.0), count));
        }
    }

    #[test]
    fn a_generator_that_was_not_there_at_the_start_comes_with_the_next_one() {
        let xess = Some(crate::render::xess::GENERATOR_XESS);
        for dlss in [None, Some(GENERATOR_DLSS), Some(GENERATOR_SKODAR)] {
            assert!(late(dlss, 1, false) && !late(dlss, 1, true) && !late(dlss, 0, false), "{dlss:?}");
        }
        assert!(late(xess, 1, true) && !late(xess, 1, false) && !late(xess, 0, true));
    }

    #[test]
    fn the_driver_gets_what_it_can_do_of_what_is_asked_for() {
        let on = |count| Given { mode: abi::DLSSG_ON, count };
        let picked = Given { mode: abi::DLSSG_DYNAMIC, count: 1 };
        assert_eq!(mode_for(0, true, 5, true), OFF);
        assert_eq!(mode_for(5, false, 5, true), on(5));
        assert_eq!(mode_for(5, false, 3, true), on(3));
        // (Before it says anything: one. And then what was asked for.)
        assert_eq!(mode_for(5, false, 0, false), on(1));
        assert_eq!(mode_for(1, true, 5, true), picked);
        assert_eq!(mode_for(1, true, 5, false), on(1));
        // Refused: one less at a time, a picked rate a fixed one, and an end.
        assert_eq!(less(on(5)), Some(on(4)));
        assert_eq!(less(picked), Some(on(1)));
        assert_eq!((less(on(1)), less(OFF)), (None, None));
    }

    #[test]
    fn frame_generation_that_shows_nothing_more_is_switched_on_again() {
        let start = Instant::now();
        let on = Given { mode: abi::DLSSG_ON, count: 1 };
        let mut stuck = Stuck { polls: 0, tried: None };
        let mut heard = |seconds, shown, given, front| stuck.heard(shown, given, front, start + Duration::from_secs(seconds));
        // Behind another window, or where the driver picks the rate, one frame is no fault; nor is it once.
        assert!((0..9).all(|n| !heard(n, 1, on, false) && !heard(n, 1, Given { mode: abi::DLSSG_DYNAMIC, count: 1 }, true)));
        assert_eq!([1, 1, 2, 1, 1, 1].map(|shown| heard(10, shown, on, true)), [false, false, false, false, false, true]);
        // If that was of no use, not at once again.
        assert_eq!([11, 12, 13, 24, 25, 26].map(|at| heard(at, 1, on, true)), [false, false, false, false, true, false]);
    }

    #[test]
    fn what_is_shown_for_a_present_is_known_whatever_the_driver_counts() {
        // Of the last present alone.
        assert_eq!([(0, 30), (1, 30), (2, 30), (6, 30), (2, 1)].map(|(said, presents)| each(said, presents)), [0, 1, 2, 6, 2]);
        // Since the last question. (One of the presents went without, or there were many while it was off.)
        assert_eq!([(30, 30), (60, 30), (59, 30), (180, 30), (24, 12), (905, 900), (900, 0)].map(|(said, presents)| each(said, presents)), [1, 2, 2, 6, 2, 1, 6]);
    }

    /// A camera at `at`, turned by `yaw` about the world's third axis, from level.
    fn eye(at: [f64; 3], yaw: f64, fov: f64) -> Eye {
        let (s, c) = yaw.sin_cos();
        let matrix = [[c, s, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [s, -c, 0.0, 0.0], [at[0], at[1], at[2], 1.0]].map(|row| row.map(|v| v as f32));
        let perspective = [0.1, 7000.0, fov.to_degrees() as f32, 1.6];
        crate::render::dlss::camera_matrices(matrix, perspective, [7000.0, 0.1], fov as f32, true).expect("a camera")
    }

    fn through(p: [f64; 4], m: &abi::Float4x4) -> [f64; 4] {
        [0, 1, 2, 3].map(|j| (0..4).map(|k| p[k] * f64::from(m[k][j])).sum())
    }

    #[test]
    fn a_thing_that_stands_still_is_found_in_the_picture_before() {
        let (before, now) = (eye([4000.0, -2500.0, 30.0], 0.30, 0.9), eye([4000.5, -2499.75, 30.1], 0.32, 0.8));
        let camera = Camera::of(&now, Some(&before), true);
        for thing in [[3990.0, -2480.0, 31.0, 1.0], [3995.0, -2390.0, 20.0, 1.0], [3800.0, -1500.0, 90.0, 1.0]] {
            let seen = |e: &Eye| {
                let p = through(through(thing, &e[0]), &e[1]);
                [p[0] / p[3], p[1] / p[3], p[2] / p[3]]
            };
            let (here, there) = (seen(&now), seen(&before));
            assert!(here[0].abs() < 1.0 && here[1].abs() < 1.0, "it is in the picture: {here:?}");
            for (from, to, by) in [(here, there, &camera.clip_to_prev_clip), (there, here, &camera.prev_clip_to_clip)] {
                let p = through([from[0], from[1], from[2], 1.0], by);
                for i in 0..2 {
                    // (A tenth of a pixel of 2560.)
                    assert!((p[i] / p[3] - to[i]).abs() < 8e-5, "{thing:?}: {p:?} is not {to:?}");
                }
            }
        }
        // Its place, axes and projection are the ones it was made of.
        let near = |a: f32, b: f64, by: f64| assert!((f64::from(a) - b).abs() < by, "{a} is not {b}");
        for (a, b) in camera.position.into_iter().zip([4000.5, -2499.75, 30.1]) {
            near(a, b, 2e-3);
        }
        for (a, b) in camera.forward.into_iter().chain(camera.up).zip([-0.32f64.sin(), 0.32f64.cos(), 0.0, 0.0, 0.0, 1.0]) {
            near(a, b, 1e-5);
        }
        near(camera.near, 0.1, 1e-5);
        near(camera.far, 7000.0, 10.0);
        near(camera.fov, 0.8, 1e-5);
        near(camera.aspect, 1.6, 1e-5);
    }

    #[test]
    fn a_camera_without_a_frame_before_stands_still() {
        let now = eye([4000.5, -2499.75, 30.1], 0.32, 0.8);
        let camera = Camera::of(&now, None, true);
        for (row, same) in camera.clip_to_prev_clip.iter().zip(IDENTITY) {
            for (a, b) in row.iter().zip(same) {
                assert!((a - b).abs() < 1e-5, "{:?}", camera.clip_to_prev_clip);
            }
        }
        // An endless picture, either way round.
        for inverted in [false, true] {
            let endless = [now[0], projection(0.25, f32::INFINITY, 0.8, 1.6, inverted)];
            let camera = Camera::of(&endless, None, inverted);
            assert_eq!((camera.near, camera.far), (0.25, f32::INFINITY));
        }
    }

    #[test]
    fn planes_not_numbers_give_no_projection() {
        assert_eq!(projection(0.1, f32::NAN, 1.0, 1.5, true), IDENTITY);
        assert_eq!(projection(f32::NAN, 1000.0, 1.0, 1.5, true), IDENTITY);
        assert_ne!(projection(0.1, f32::INFINITY, 1.0, 1.5, true), IDENTITY);
    }

    #[test]
    fn camera_cut_keeps_dlssg_on_with_history_reset_unless_opted_out() {
        assert!(keep_on_cut_value(None));
        assert!(keep_on_cut_value(Some("1")));
        assert!(keep_on_cut_value(Some("true")));
        for off in ["0", "off", "false", "no", " OFF "] {
            assert!(!keep_on_cut_value(Some(off)), "{off}");
        }
        // Normal frame: keep on, keep history.
        assert_eq!(cut_action(false, true, true), (true, false));
        assert_eq!(cut_action(false, true, false), (true, false));
        // Camera cut while running with LARP_PC_SL_KEEP_ON_CUT=1 (default): stay on, reset history.
        assert_eq!(cut_action(true, true, true), (true, true));
        // Consecutive cut while running with opt-out LARP_PC_SL_KEEP_ON_CUT=0: drop frame, reset history.
        assert_eq!(cut_action(true, true, false), (false, true));
        // First frame (was_on = false) with cut: tag fresh with reset.
        assert_eq!(cut_action(true, false, false), (true, true));

        // Verify reset = true produces reset flag and identity prev/curr matrices even when `before` is passed.
        let before = eye([4000.5, -2499.75, 30.1], 0.32, 0.8);
        let after = eye([4120.0, -2300.0, 45.0], 1.45, 0.8);
        let cut_cam = Camera::of(&after, None, true);
        assert_eq!(cut_cam.clip_to_prev_clip, IDENTITY);
        assert_eq!(cut_cam.prev_clip_to_clip, IDENTITY);
        // Subsequent frame resumes normal motion history from `after`.
        let next = eye([4121.0, -2299.0, 45.0], 1.47, 0.8);
        let normal_cam = Camera::of(&next, Some(&after), true);
        assert_ne!(normal_cam.clip_to_prev_clip, IDENTITY);
        let _ = before;
    }

    #[test]
    fn ring_fills_four_slots_before_reusing_and_retires_on_shape_change() {
        let mut ring: Ring<4, (u32, u32)> = Ring::new();
        let shape_a = 10u32;
        let shape_b = 20u32;
        // Cold fill allocates 4 distinct slots without retiring earlier matching entries.
        for id in 0..4u32 {
            let (idx, existing, retired) = ring.take_slot(&shape_a, |item| &item.0);
            assert_eq!((idx, existing, retired.is_empty()), (id as usize, None, true));
            ring.slots[idx] = Some((shape_a, id));
        }
        // Next rotation reuses slot 0, then 1, with no retirements.
        for expected in [0u32, 1] {
            let (idx, existing, retired) = ring.take_slot(&shape_a, |item| &item.0);
            assert_eq!((idx, existing, retired.is_empty()), (expected as usize, Some((shape_a, expected)), true));
            ring.slots[idx] = Some((shape_a, expected));
        }
        // Shape change retires all 4 populated slots at once.
        let (idx, existing, retired) = ring.take_slot(&shape_b, |item| &item.0);
        assert_eq!((idx, existing, retired.len()), (2, None, 4));
        ring.slots[idx] = Some((shape_b, 99));
        // Drain returns remaining entries and resets the cursor.
        let drained = ring.drain();
        assert_eq!(drained, vec![(shape_b, 99)]);
        assert_eq!(ring.next, 0);
        assert!(ring.is_empty());
    }
}
