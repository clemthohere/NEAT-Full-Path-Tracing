//! A screen in HDR: whether there is one, how bright it is, and what the player wishes of the picture on it (`docs/PC_RENDER.md`, "Present").
//!
//! The engine asks once whether it may draw for such a screen ([`range`]). If it may, its picture comes in PQ and BT.2020, and the programs that
//! make it take the player's RenoDX.4 PhotopicDRT tone mapping and grading via `b13 space50` ([`layer_constants`]; PhotopicDRT by Musa Haji /
//! mqhaji, MIT; RenoDX by clshortfuse, MIT; ported from Tequila v1.0.0 `a579ef1`, GPL-3.0-or-later).
//!
//! Opt-in Windows Dolby Vision compatibility lives in [`dolby`] (Coroq v1.5.1 / Tequila v1.0.0 by albiiced, GPL-3.0-or-later): when engaged,
//! HDR10 static metadata is withheld (`DXGI_HDR_METADATA_TYPE_NONE`) so Windows' Dolby Vision pipeline processes PQ BT.2020 directly.
//!
//! Windows' own HDR is switched on for as long as the game runs (`LARP_HDR_AUTO=0`: it is left as it is), after RHI's HDR Auto-Toggle
//! (RankFTW/RHI, GPL-3.0). Swapchain colour-space latch & `ResizeBuffers` reset semantics from NEAT v0.17.3 are preserved.
pub(crate) mod dolby;

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_COLOR_SPACE_TYPE,
};
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{HRESULT, Interface};

use super::submit::lock;

/// `larp_shader::emit::USER_HDR` (kept for backward compatibility with pre-RenoDX.4 shader packs), and the last of them.
pub const FIRST: u32 = 0x140;
pub(super) const LAST: u32 = FIRST + WORDS as u32 - 1;
const WORDS: usize = 26;

// Legacy Sandwich-v1 word indices.
const MAPPER: usize = 0;
const PEAK: usize = 1;
const SCENE: usize = 2;
const FLAGS: usize = 15;

const NONE: u32 = u32::MAX;
static ON: AtomicBool = AtomicBool::new(false);
/// The frame shown last was made for such a screen.
static SHOWN: AtomicBool = AtomicBool::new(false);
/// What the screen can do, once the engine asked: its darkest, its brightest, and that all over (nits).
static RANGE: OnceLock<Option<[f32; 3]>> = OnceLock::new();
/// Display EDID gamut matrix (row-major RGB-to-XYZ, clamped to BT.2020), captured during the display probe.
static GAMUT: OnceLock<Option<[f32; 9]>> = OnceLock::new();
/// True when the loaded shader pack carries RenoDX.4 64^3 LUT baker hooks (`b13 space50`).
static LUT_PACK: AtomicBool = AtomicBool::new(false);
/// How bright NEAT's own F9/F10 panels are in HDR (`hdr_paper_white`, 80..=500 nits, default 150).
static PANEL_WHITE: AtomicU32 = AtomicU32::new(NONE);
/// How bright the game's HUD/UI is in HDR (`hdr_ui_nits`, 48..=500 nits, default 203), independent of scene & panels.
static UI_NITS: AtomicU32 = AtomicU32::new(203f32.to_bits());

pub(crate) fn ask(on: Option<f64>) {
    ON.store(matches!(on, Some(1.0) | Some(2.0)), Relaxed);
}

/// Sets NEAT's own overlay panel brightness (`hdr_paper_white`, 80..=500 nits; `None` restores 150).
pub(crate) fn set_white(nits: Option<f32>) {
    PANEL_WHITE.store(
        nits.filter(|n| n.is_finite()).map_or(NONE, |n| n.clamp(80.0, 500.0).to_bits()),
        Relaxed,
    );
}

/// Sets the game's HUD/UI brightness in HDR (`hdr_ui_nits`, 48..=500 nits; non-finite restores 203).
pub(crate) fn set_ui_nits(nits: f32) {
    let nits = if nits.is_finite() { nits.clamp(48.0, 500.0) } else { 203.0 };
    UI_NITS.store(nits.to_bits(), Relaxed);
}

fn number(name: &str) -> Option<f32> {
    std::env::var(name).ok()?.trim().parse().ok().filter(|v: &f32| v.is_finite() && *v > 0.0)
}

/// How bright the picture may get (nits).
fn peak(screens: f32) -> f32 {
    static MOST: OnceLock<Option<f32>> = OnceLock::new();
    let fallback = (*MOST.get_or_init(|| number("LARP_HDR_MAX_NITS"))).unwrap_or(screens);
    crate::reno4::effective_peak(fallback)
}

/// How bright white is for NEAT's own F9/F10 panels in HDR (nits, default 150).
pub(super) fn white() -> f32 {
    match PANEL_WHITE.load(Relaxed) {
        NONE => 150.0,
        bits => f32::from_bits(bits).clamp(80.0, 500.0),
    }
}

/// How bright white is for the game's own HUD/UI in HDR (nits, default 203), independent of scene white and panels.
pub(super) fn ui_white() -> f32 {
    f32::from_bits(UI_NITS.load(Relaxed)).clamp(48.0, 500.0)
}

/// Detected EDID display gamut matrix (RGB-to-XYZ, clamped into BT.2020), if available.
pub(crate) fn gamut() -> Option<[f32; 9]> {
    GAMUT.get().copied().flatten()
}

/// Builds the 36-dword RenoDX.4 `b13 space50` layer constant buffer.
/// When `active` is false (SDR or HDR disabled), returns all zeros so every RenoDX.4 shader takes the untouched vanilla path.
fn layer_words(active: bool, display_peak: f32, paper: f32, ui: f32) -> [u32; 36] {
    let mut words = crate::reno4::constants(active, display_peak, paper, ui);
    if active {
        words[3] = super::views::ARENA;
    }
    words
}

/// Live 36-dword RenoDX.4 layer constants for `b13 space50`.
pub(super) fn layer_constants() -> [u32; 36] {
    let there = RANGE.get().copied().flatten();
    let active = there.is_some();
    let display_peak = there.map_or(1000.0, |r| peak(r[1]));
    layer_words(active, display_peak, white(), ui_white())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiBlend {
    Encoded,
    Legacy,
    Linear,
}

impl UiBlend {
    fn select(light: Option<&str>, linear: Option<&str>) -> Self {
        if light.and_then(yes_or_no) == Some(false) {
            Self::Encoded
        } else if linear.and_then(yes_or_no) == Some(false) {
            Self::Legacy
        } else {
            Self::Linear
        }
    }
}

fn yes_or_no(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn ui_blend() -> UiBlend {
    static BLEND: OnceLock<UiBlend> = OnceLock::new();
    *BLEND.get_or_init(|| {
        UiBlend::select(
            std::env::var("LARP_HDR_UI_LIGHT").ok().as_deref(),
            std::env::var("LARP_PC_HDR_LINEAR_UI").ok().as_deref(),
        )
    })
}

/// Whether `screen.hlsl` blends translucent SDR HUD/text over an HDR10 scene in linear BT.2020 nits
/// (Gamerviciado / SavageCore/EngineHook `857db75`, via Tequila v2.0.0 `f00ce51d`).
/// On by default; `LARP_PC_HDR_LINEAR_UI=0` or `LARP_HDR_UI_LIGHT=0` restores legacy PQ-encoded blending.
pub(super) fn laid_linear_ui() -> bool {
    ui_blend() == UiBlend::Linear
}

/// `LARP_HDR_UI_LIGHT` (on by default across all resolutions; `0`/`off`/`false`: off, Tequila #487):
/// the interface is laid over the picture as light, using the HDR UI white level.
#[allow(dead_code)]
pub(super) fn laid_as_light(shows: bool) -> Option<f32> {
    if !shows || ui_blend() == UiBlend::Encoded {
        return None;
    }
    Some(ui_white())
}

/// Legacy `USER_HDR` word fallback for pre-RenoDX.4 packs (keeps older packs working cleanly without crashes).
pub(super) fn word(code: u32) -> u32 {
    let there = RANGE.get().copied().flatten();
    let words = layer_constants();
    let i = (code - FIRST) as usize;
    match i {
        FLAGS => f32::from(there.is_some()).to_bits(),
        MAPPER => words[0],
        PEAK => peak(there.map_or(1000.0, |r| r[1])).to_bits(),
        SCENE => if there.is_some() { words[2] } else { 203.0f32.to_bits() },
        4..=10 | 14 => words[i],
        11 => words[10],
        13 => words[11],
        16 => 100.0f32.to_bits(),
        _ => 0.0f32.to_bits(),
    }
}

pub(super) fn shows(bright: bool) {
    SHOWN.store(bright, Relaxed);
}

pub(super) fn shown() -> bool {
    SHOWN.load(Relaxed)
}

/// Whether the game is actively running in HDR10/RenoDX.4 mode.
pub(crate) fn on() -> bool {
    RANGE.get().copied().flatten().is_some()
}

/// Short human-readable HDR status line for the F10 settings menu.
pub(crate) fn status() -> Option<String> {
    if !ON.load(Relaxed) {
        return None;
    }
    match RANGE.get() {
        Some(Some([_, max, _])) => {
            let mapper = match crate::reno4::mapper() {
                0 => "Vanilla",
                1 => "Vanilla+",
                2 => "PhotopicDRT",
                3 => "PsychoV-37",
                4 => "SDR",
                _ => "RenoDX.4",
            };
            let dv = match dolby::mode() {
                dolby::Mode::Off => "",
                dolby::Mode::Auto => ", Dolby Vision: auto",
                dolby::Mode::On => ", Dolby Vision: on",
            };
            Some(format!("Active: RenoDX.4 {mapper} (peak {:.0} nits, HUD {:.0} nits{dv}).", peak(*max), ui_white()))
        }
        Some(None) => Some("Windows HDR is not active on this display (running SDR).".into()),
        None => None,
    }
}

/// What the screen can do, if the game is to draw for one in HDR. The first question settles it.
pub(crate) fn range() -> Option<[f32; 3]> {
    let screens = (*RANGE.get_or_init(|| {
        if !ON.load(Relaxed) {
            return None;
        }
        switch_on();
        let found = screen().and_then(|d| {
            let range = screens_range(&d)?;
            let _ = GAMUT.set(crate::reno4::matrix(d.primaries[0], d.primaries[1], d.primaries[2]));
            Some(range)
        });
        match found {
            Some([min, max, all]) => tracing::info!(
                "HDR: on (RenoDX.4); the screen goes from {min} to {max} nits, {all} all over; highlights go to {} nits",
                peak(max)
            ),
            None => tracing::warn!("HDR: Windows shows no screen in HDR, so the picture stays an ordinary one"),
        }
        found
    }))?;
    let most = peak(screens[1]);
    Some([screens[0], most, screens[2].min(most)])
}

/// Whether the game is never to draw for a screen in HDR in this run. If it was not asked for by now, that settles it ([`range`]).
pub(super) fn never() -> bool {
    let settled = if ON.load(Relaxed) { RANGE.get() } else { Some(RANGE.get_or_init(|| None)) };
    settled.is_some_and(Option::is_none)
}

/// Notes whether the loaded shader pack carries the RenoDX.4 64^3 LUT bakers (`b13 space50`).
pub(super) fn use_pack(pack: &super::pack::Pack) {
    let marked = super::hdr_hooks::LUT_BAKERS
        .iter()
        .any(|&hash| pack.find(hash, super::desc::Stage::Compute).is_some_and(|p| p.bindings.reno4));
    LUT_PACK.store(marked, Relaxed);
    if marked {
        tracing::info!("HDR: RenoDX.4 LUT pack loaded (b13 space50, 160 shader hooks active)");
    }
}

/// Whether the pack carries either RenoDX.4 (`b13 space50`) or legacy HDR-joined forms.
/// A pack built before HDR join support has plain forms instead: drawing those into a PQ swap chain is black,
/// so HDR stays off for the run and the log says to rebuild the pack.
pub(crate) fn pack_ready(pack: &super::pack::Pack) -> bool {
    let reno4_ready = LUT_PACK.load(Relaxed)
        || super::hdr_hooks::PROGRAMS
            .iter()
            .all(|&hash| pack.find(hash, super::desc::Stage::Pixel).is_some_and(|p| p.bindings.reno4));
    let legacy_ready = super::hdr_hooks::PROGRAMS
        .iter()
        .chain(std::iter::once(&super::hdr_hooks::BLITS[0]))
        .all(|&hash| {
            pack.find(hash, super::desc::Stage::Pixel)
                .is_some_and(|p| p.bindings.words.iter().any(|w| w.1 == super::plan::Source::Other(FIRST)))
        });
    let ready = reno4_ready || legacy_ready;
    if !ready && ON.load(Relaxed) {
        ON.store(false, Relaxed);
        tracing::warn!(
            "HDR: this shader pack predates the HDR join, so HDR stays off this run; rebuild the pack (configure.cmd) to use it"
        );
    }
    ready
}

/// `DXGI_OUTPUT_DESC1`. (The crate has it only with all of GDI.)
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ScreenDesc {
    name: [u16; 32],
    /// Left, top, right, bottom.
    place: [i32; 4],
    attached: i32,
    rotation: i32,
    monitor: usize,
    bits: u32,
    colours: DXGI_COLOR_SPACE_TYPE,
    /// Of red, green, blue and white.
    primaries: [[f32; 2]; 4],
    darkest: f32,
    brightest: f32,
    all_over: f32,
}
const _: () = assert!(size_of::<ScreenDesc>() == 152);

fn screens_range(d: &ScreenDesc) -> Option<[f32; 3]> {
    let or = |n: f32, least: f32, else_: f32| if n > least && n.is_finite() { n } else { else_ };
    let max = or(d.brightest, 100.0, 1000.0);
    (d.colours == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
        .then(|| [or(d.darkest, 0.0, 0.001), max, or(d.all_over, 100.0, max)])
}

/// Index of the screen with the largest overlap with `window` (`[left, top, right, bottom]`), falling back to the first if none overlap.
fn pick_screen(window: [i32; 4], screens: &[[i32; 4]]) -> Option<usize> {
    if screens.is_empty() {
        return None;
    }
    let overlap = |s: &[i32; 4]| {
        let w = (window[2].min(s[2]) - window[0].max(s[0])).max(0) as i64;
        let h = (window[3].min(s[3]) - window[1].max(s[1])).max(0) as i64;
        w * h
    };
    screens.iter().enumerate().max_by_key(|(_, s)| overlap(s)).map(|(i, _)| i)
}

/// The screen with most of the window; before there is one, the screen it will come on (`LARP_DISPLAY`, or else the primary one)
/// (Tequila v2.0.0 `270d07b7`, Giorgio Iacoboni). The engine asks for HDR before it makes its window.
fn screen() -> Option<ScreenDesc> {
    /// Its place among the functions of an `IDXGIOutput6`.
    const GET_DESC1: usize = 27;
    let its = crate::system::window::handle().and_then(|window| {
        let mut r = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a plain question; Windows takes any number for a window.
        (unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(window as _, &mut r) } != 0).then_some(r)
    });
    let at = its.unwrap_or_else(crate::system::window::coming_on);
    let target = [at.left, at.top, at.right, at.bottom];
    let mut all = Vec::new();
    // SAFETY: plain questions.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let cards = (0..).map_while(|i| factory.EnumAdapters1(i).ok());
        for o in cards.flat_map(|card| (0..).map_while(move |i| card.EnumOutputs(i).ok())) {
            let Ok(o) = o.cast::<IDXGIOutput6>() else { continue };
            let ask: unsafe extern "system" fn(*mut c_void, *mut ScreenDesc) -> HRESULT =
                std::mem::transmute(*(*o.as_raw().cast::<*const usize>()).add(GET_DESC1));
            let mut d = ScreenDesc::default();
            if ask(o.as_raw(), &mut d).is_ok() {
                all.push(d);
            }
        }
    }
    let places: Vec<[i32; 4]> = all.iter().map(|d| d.place).collect();
    let best = pick_screen(target, &places)?;
    all.into_iter().nth(best)
}

/// Tells Windows how the colours of a window's buffers are meant.
/// Preserves NEAT v0.17.3 latch semantics: returns `false` if `SetColorSpace1` fails so the caller retries.
pub(super) fn colours(swap: &IDXGISwapChain3, bright: bool) -> bool {
    let space = if bright { DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 } else { DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 };
    // SAFETY: a live chain; the notes are plain numbers.
    unsafe {
        let set = || swap.SetColorSpace1(space);
        if let Err(e) = set().or_else(|_| set()) {
            tracing::warn!("HDR: Windows does not take the colours of the picture: {e}");
            return false;
        }
    }
    send_metadata(swap, bright, true);
    if bright {
        let words = layer_constants();
        tracing::info!(
            "HDR: RenoDX.4 mapper {} (PQ BT.2020), scene white {} nits, peak {} nits, HUD {} nits, panels {} nits",
            crate::reno4::mapper(),
            f32::from_bits(words[2]),
            f32::from_bits(words[1]),
            ui_white(),
            white()
        );
    }
    true
}

/// Refreshes swapchain HDR10 / Dolby Vision metadata when live F10 settings (peak, gamut, Dolby Vision mode) change.
pub(super) fn refresh_metadata(swap: &IDXGISwapChain3, bright: bool) {
    if bright && on() {
        send_metadata(swap, true, false);
    }
}

fn send_metadata(swap: &IDXGISwapChain3, bright: bool, force: bool) {
    static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
    let Some(range) = RANGE.get().copied().flatten().filter(|_| bright) else {
        if force {
            LAST.store(u32::MAX, Relaxed);
            // SAFETY: live swap chain, clearing metadata to NONE.
            unsafe {
                if let Ok(swap) = swap.cast::<IDXGISwapChain4>() {
                    let _ = swap.SetHDRMetaData(DXGI_HDR_METADATA_TYPE_NONE, None);
                }
            }
        }
        return;
    };
    let most = peak(range[1]);
    let effective_range = [range[0], most, range[2].min(most)];
    let key = (most.round() as u32) << 4 | (crate::reno4::gamut_target() & 3) << 2 | (dolby::mode() as u32 & 3);
    if !force && LAST.load(Relaxed) == key {
        return;
    }
    LAST.store(key, Relaxed);
    let (kind, mut of) = told_of(dolby::engaged(|| screen().map(|d| d.name)), effective_range);
    if let Some(of) = &mut of {
        [of.RedPrimary, of.GreenPrimary, of.BluePrimary] =
            crate::reno4::primaries().map(|xy| xy.map(|v| (v.clamp(0.0, 1.0) * 50000.0).round() as u16));
    }
    // SAFETY: DXGI consumes the metadata synchronously while the value lives.
    unsafe {
        if let Ok(swap) = swap.cast::<IDXGISwapChain4>() {
            let bytes = of.as_ref().map(|n| std::slice::from_raw_parts(std::ptr::from_ref(n).cast::<u8>(), size_of_val(n)));
            // (Only a television looks at them; NONE clears stale static metadata for Dolby Vision.)
            if let Err(e) = swap.SetHDRMetaData(kind, bytes) {
                tracing::warn!("HDR: Windows is not told how bright the picture gets: {e}");
            }
        }
    }
}

/// What the buffers are told of the picture's light: nothing while Dolby Vision compatibility is engaged ([`dolby`]).
fn told_of(dolby: bool, range: [f32; 3]) -> (DXGI_HDR_METADATA_TYPE, Option<DXGI_HDR_METADATA_HDR10>) {
    if dolby {
        (DXGI_HDR_METADATA_TYPE_NONE, None)
    } else {
        (DXGI_HDR_METADATA_TYPE_HDR10, Some(notes(range)))
    }
}

/// What a television is told of the picture: its peak is the screen's own, so that it is not tone mapped once more.
fn notes([min, max, all]: [f32; 3]) -> DXGI_HDR_METADATA_HDR10 {
    let at = |x: f64, y: f64| [(x * 50000.0).round() as u16, (y * 50000.0).round() as u16];
    let max = peak(max);
    DXGI_HDR_METADATA_HDR10 {
        RedPrimary: at(0.708, 0.292),
        GreenPrimary: at(0.170, 0.797),
        BluePrimary: at(0.131, 0.046),
        WhitePoint: at(0.3127, 0.3290),
        MaxMasteringLuminance: max.round() as u32,
        MinMasteringLuminance: (min.clamp(0.0, 1.0) * 10000.0).round() as u32,
        MaxContentLightLevel: max.round() as u16,
        MaxFrameAverageLightLevel: all.min(max).round() as u16,
    }
}

// ---- Windows' switch ---------------------------------------------------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Luid {
    low: u32,
    high: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Header {
    kind: u32,
    size: u32,
    adapter: Luid,
    id: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PathInfo {
    source_adapter: Luid,
    source_id: u32,
    source_mode: u32,
    source_flags: u32,
    target_adapter: Luid,
    target_id: u32,
    target_rest: [u32; 9],
    flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ModeInfo {
    bytes: [u32; 16],
}

#[repr(C)]
struct ColorInfo {
    header: Header,
    value: u32,
    encoding: u32,
    bits: u32,
}

#[repr(C)]
struct ColorState {
    header: Header,
    value: u32,
}

#[repr(C)]
struct SourceName {
    header: Header,
    name: [u16; 32],
}

const QDC_ONLY_ACTIVE_PATHS: u32 = 2;
const GET_SOURCE_NAME: u32 = 1;
const GET_ADVANCED_COLOR_INFO: u32 = 9;
const SET_ADVANCED_COLOR_STATE: u32 = 10;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDisplayConfigBufferSizes(flags: u32, paths: *mut u32, modes: *mut u32) -> i32;
    fn QueryDisplayConfig(flags: u32, paths: *mut u32, path: *mut PathInfo, modes: *mut u32, mode: *mut ModeInfo, topology: *mut u32) -> i32;
    fn DisplayConfigGetDeviceInfo(packet: *mut Header) -> i32;
    fn DisplayConfigSetDeviceInfo(packet: *const Header) -> i32;
}

/// The target this run switched HDR on for (to switch it off at the end).
static TURNED_ON: Mutex<Option<(Luid, u32)>> = Mutex::new(None);

/// The active display path whose source is the GDI device `device` (`\\.\DISPLAY1`): its target.
fn target_of(device: &str) -> Option<(Luid, u32)> {
    let (mut np, mut nm) = (0u32, 0u32);
    // SAFETY: Windows' own calls with buffers of the sizes it gives.
    unsafe {
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != 0 {
            return None;
        }
        let mut paths = vec![
            PathInfo {
                source_adapter: Luid::default(),
                source_id: 0,
                source_mode: 0,
                source_flags: 0,
                target_adapter: Luid::default(),
                target_id: 0,
                target_rest: [0; 9],
                flags: 0,
            };
            np as usize
        ];
        let mut modes = vec![ModeInfo { bytes: [0; 16] }; nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), std::ptr::null_mut()) != 0 {
            return None;
        }
        for p in &paths[..np as usize] {
            let mut n = SourceName {
                header: Header { kind: GET_SOURCE_NAME, size: size_of::<SourceName>() as u32, adapter: p.source_adapter, id: p.source_id },
                name: [0; 32],
            };
            if DisplayConfigGetDeviceInfo(&mut n.header) != 0 {
                continue;
            }
            let end = n.name.iter().position(|&c| c == 0).unwrap_or(32);
            if String::from_utf16_lossy(&n.name[..end]).eq_ignore_ascii_case(device) {
                return Some((p.target_adapter, p.target_id));
            }
        }
    }
    None
}

/// Since Windows 11 24H2 (`DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2`).
#[repr(C)]
struct ColorInfo2 {
    header: Header,
    value: u32,
    encoding: u32,
    bits: u32,
    /// What is shown now: 0 ordinary, 1 more colours, 2 HDR.
    mode: u32,
}

/// (it can, it is on) of HDR on a target; and whether Windows has the calls for HDR alone. The older ones say "on" for a screen whose colours
/// Windows manages, too.
fn state_of(t: (Luid, u32)) -> Option<(bool, bool, bool)> {
    const GET_ADVANCED_COLOR_INFO_2: u32 = 15;
    const CAN: u32 = 1 << 4;
    let header = |kind, size: usize| Header { kind, size: size as u32, adapter: t.0, id: t.1 };
    let mut new = ColorInfo2 { header: header(GET_ADVANCED_COLOR_INFO_2, size_of::<ColorInfo2>()), value: 0, encoding: 0, bits: 0, mode: 0 };
    let mut old = ColorInfo { header: header(GET_ADVANCED_COLOR_INFO, size_of::<ColorInfo>()), value: 0, encoding: 0, bits: 0 };
    // SAFETY: packets of the size they say.
    unsafe {
        if DisplayConfigGetDeviceInfo(&mut new.header) == 0 {
            return Some((new.value & CAN != 0, new.mode == 2, true));
        }
        (DisplayConfigGetDeviceInfo(&mut old.header) == 0).then_some((old.value & 1 != 0, old.value & 2 != 0, false))
    }
}

fn switch(t: (Luid, u32), on: bool) -> bool {
    const SET_HDR_STATE: u32 = 16;
    let kind = if state_of(t).is_some_and(|s| s.2) { SET_HDR_STATE } else { SET_ADVANCED_COLOR_STATE };
    let s = ColorState { header: Header { kind, size: size_of::<ColorState>() as u32, adapter: t.0, id: t.1 }, value: u32::from(on) };
    // SAFETY: a packet of the size it says.
    unsafe { DisplayConfigSetDeviceInfo(&s.header) == 0 }
}

/// Windows' HDR goes on for the game's screen, if that can and it is off.
fn switch_on() {
    if std::env::var("LARP_HDR_AUTO").is_ok_and(|v| matches!(v.trim(), "0" | "off")) {
        return;
    }
    let Some(d) = screen() else { return };
    let end = d.name.iter().position(|&c| c == 0).unwrap_or(d.name.len());
    let Some(t) = target_of(&String::from_utf16_lossy(&d.name[..end])) else { return };
    match state_of(t) {
        Some((true, false, _)) if switch(t, true) => {
            *lock(&TURNED_ON) = Some(t);
            tracing::info!("HDR: Windows' HDR is switched on for the game; it goes off again with it");
            // (The screen takes a moment.)
            let began = Instant::now();
            while began.elapsed() < Duration::from_secs(5) && screen().is_none_or(|d| screens_range(&d).is_none()) {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        Some((true, false, _)) => tracing::warn!("HDR: Windows refuses to switch its HDR on"),
        Some((false, ..)) => tracing::warn!("HDR: this screen cannot show it"),
        _ => {}
    }
}

/// At the end of the game: Windows' HDR goes off again if it was switched on here.
pub(crate) fn switch_back() {
    if let Some(t) = lock(&TURNED_ON).take() {
        switch(t, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_takes_what_is_handed_over() {
        assert_eq!(
            [
                size_of::<Header>(),
                size_of::<PathInfo>(),
                size_of::<ModeInfo>(),
                size_of::<ColorInfo>(),
                size_of::<ColorState>(),
                size_of::<SourceName>(),
                size_of::<ColorInfo2>(),
            ],
            [20, 72, 64, 32, 24, 84, 36]
        );
    }

    #[test]
    fn reno4_lut_constants_match_reference() {
        assert_eq!(layer_words(false, 1000.0, 150.0, 203.0), [0; 36]);
        let words = layer_words(true, 446.0, 150.0, 178.0);
        assert_eq!(words[3], super::super::views::ARENA);
        assert_eq!(words[15], 1.0f32.to_bits());
        assert_eq!(words[13], 178.0f32.to_bits());
        assert_eq!(words[24], 0);
    }

    #[test]
    fn dolby_vision_compatibility_says_no_metadata_and_hdr10_stays_as_it_was() {
        let range = [0.005, 1000.0, 400.0];
        let (kind, of) = told_of(true, range);
        assert!(kind == DXGI_HDR_METADATA_TYPE_NONE && of.is_none());
        let (kind, of) = told_of(false, range);
        let of = of.expect("HDR10 metadata");
        assert_eq!(kind, DXGI_HDR_METADATA_TYPE_HDR10);
        assert_eq!(
            (of.MaxMasteringLuminance, of.MinMasteringLuminance, of.MaxContentLightLevel, of.MaxFrameAverageLightLevel),
            (1000, 50, 1000, 400)
        );
        assert_eq!((of.RedPrimary, of.WhitePoint), ([35400, 14600], [15635, 16450]));
    }

    #[test]
    fn without_a_screen_in_hdr_nothing_of_it_counts() {
        assert_eq!(layer_constants(), [0; 36]);
        assert_eq!(f32::from_bits(word(FIRST + FLAGS as u32)), 0.0);
        assert_eq!(white(), 150.0);
        assert_eq!(ui_white(), 203.0);
    }

    #[test]
    fn the_interface_is_laid_as_light_only_on_a_screen_in_hdr() {
        assert!(laid_as_light(true).is_some_and(|white| white >= 48.0));
        assert_eq!(laid_as_light(false), None);
    }

    #[test]
    fn only_a_screen_in_hdr_has_a_range() {
        let mut d = ScreenDesc { brightest: 800.0, ..Default::default() };
        assert_eq!(screens_range(&d), None);
        d.colours = DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
        assert_eq!(screens_range(&d), Some([0.001, 800.0, 800.0]));
    }

    /// What Windows says of this PC's screens; nothing is changed.
    #[test]
    #[ignore = "looks at the screen"]
    fn this_screen() {
        let d = screen().unwrap();
        let end = d.name.iter().position(|&c| c == 0).unwrap();
        let name = String::from_utf16_lossy(&d.name[..end]);
        println!(
            "{name}: colours {}, {} to {} nits, {} all over; HDR (can, is on, asked the new way): {:?}",
            d.colours.0,
            d.darkest,
            d.brightest,
            d.all_over,
            target_of(&name).and_then(state_of)
        );
    }

    #[test]
    fn a_pack_without_the_hdr_join_is_not_ready() {
        use super::super::bindings::tests::{COMPUTE, Data, PIXEL};
        use super::super::pack::tests::written;
        // Legacy Sandwich-v1 word at HDR base: from = FROM_US (6) + FIRST (0x140).
        let mut legacy = Data::of(PIXEL);
        legacy.words = vec![[0, 0, 6 + FIRST, 0]];
        // RenoDX.4 marked compute LUT baker (VSH5 bit 4 = RENO4).
        let mut reno4_lut = Data::of(COMPUTE);
        reno4_lut.flags = super::super::bindings::RENO4;
        let plain = Data::of(PIXEL);

        let with_legacy: Vec<(u64, u8, u8, Vec<u8>, Vec<u8>)> = super::super::hdr_hooks::PROGRAMS
            .iter()
            .chain(std::iter::once(&super::super::hdr_hooks::BLITS[0]))
            .map(|&hash| (hash, 2, 0, legacy.written(), b"code".to_vec()))
            .collect();
        let with_reno4: Vec<(u64, u8, u8, Vec<u8>, Vec<u8>)> = super::super::hdr_hooks::LUT_BAKERS
            .iter()
            .map(|&hash| (hash, 3, 0, reno4_lut.written(), b"code".to_vec()))
            .collect();
        let without_join: Vec<(u64, u8, u8, Vec<u8>, Vec<u8>)> = super::super::hdr_hooks::PROGRAMS
            .iter()
            .map(|&hash| (hash, 2, 0, plain.written(), b"code".to_vec()))
            .collect();
        let open = |name: &str, programs: &[(u64, u8, u8, Vec<u8>, Vec<u8>)]| {
            let path = std::env::temp_dir().join(format!("hustler_pc_hdr_test-{name}-{}.pack", std::process::id()));
            std::fs::write(&path, written(programs)).unwrap();
            let pack = super::super::pack::Pack::open(&path).unwrap();
            let _ = std::fs::remove_file(&path);
            pack
        };
        ask(Some(1.0));
        let reno4_pack = open("reno4", &with_reno4);
        use_pack(&reno4_pack);
        assert!(LUT_PACK.load(Relaxed));
        assert!(pack_ready(&reno4_pack));
        assert!(ON.load(Relaxed), "a RenoDX.4 pack leaves HDR as asked");

        let legacy_pack = open("legacy", &with_legacy);
        use_pack(&legacy_pack);
        assert!(!LUT_PACK.load(Relaxed));
        assert!(pack_ready(&legacy_pack));
        assert!(ON.load(Relaxed), "a legacy HDR-joined pack leaves HDR as asked");

        let plain_pack = open("plain", &without_join);
        use_pack(&plain_pack);
        assert!(!pack_ready(&plain_pack));
        assert!(!ON.load(Relaxed), "a pack without HDR join turns HDR off for the run");
        ask(None);
    }

    #[test]
    fn pick_screen_matches_window_and_larp_display() {
        const A: [i32; 4] = [0, 0, 1920, 1080];
        const B: [i32; 4] = [1920, 0, 3840, 1080];
        let on = |w| pick_screen(w, &[A, B]);
        assert_eq!([[100, 100, 1000, 900], [1500, 100, 2900, 900], [1500, 100, 2300, 900]].map(on), [Some(0), Some(1), Some(0)]);
        assert_eq!((pick_screen(A, &[B, A]), pick_screen(B, &[A, B]), pick_screen(A, &[])), (Some(1), Some(1), None));
    }

    #[test]
    fn linear_ui_defaults_on_and_respects_both_rollbacks() {
        for value in [None, Some("1"), Some("auto")] {
            assert_eq!(UiBlend::select(None, value), UiBlend::Linear);
        }
        for value in ["0", " off ", "false", "no"] {
            assert_eq!(UiBlend::select(Some("1"), Some(value)), UiBlend::Legacy);
            assert_eq!(UiBlend::select(Some(value), Some("1")), UiBlend::Encoded);
            assert_eq!(UiBlend::select(Some(value), Some("0")), UiBlend::Encoded);
        }
    }

    /// Run the shipped `screen_texel.dxil` pixel shader on WARP, verifying linear BT.2020 HUD blending vs legacy PQ blending.
    #[test]
    fn hdr10_glyph_coverage_matches_linear_bt2020() {
        use std::mem::ManuallyDrop;

        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_SAMPLE_DESC};

        use crate::d3d::tests::transition;
        use crate::render::testgpu::{Gpu, committed};

        let Some(gpu) = Gpu::get() else {
            eprintln!("skipped: no D3D12 WARP device");
            return;
        };
        const HDR: DXGI_FORMAT = DXGI_FORMAT_R10G10B10A2_UNORM;
        let compose = |scene: [u32; 3], ui: [u32; 8], white: f32, linear: bool| -> [[u32; 3]; 8] {
            let device = &gpu.device;
            let constants = D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER1_0 { Constants: D3D12_ROOT_CONSTANTS { Num32BitValues: 6, ..Default::default() } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            };
            let sampler = D3D12_STATIC_SAMPLER_DESC {
                Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
                AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
                AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
                MaxLOD: D3D12_FLOAT32_MAX,
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                ..Default::default()
            };
            let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
                Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
                Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
                    Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                        NumParameters: 1,
                        pParameters: &constants,
                        NumStaticSamplers: 1,
                        pStaticSamplers: &sampler,
                        Flags: D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED,
                    },
                },
            };
            // SAFETY: all views, textures and pipeline state outlive the synchronous draw and copies.
            unsafe {
                let mut blob = None;
                D3D12SerializeVersionedRootSignature(&desc, &mut blob, None).unwrap();
                let blob = blob.unwrap();
                let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize());
                let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes).unwrap();
                let code = |b: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr().cast(), BytecodeLength: b.len() };
                let mut pipeline = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                    pRootSignature: ManuallyDrop::new(Some(root.clone())),
                    VS: code(include_bytes!("../../shaders/screen_corner.dxil")),
                    PS: code(include_bytes!("../../shaders/screen_texel.dxil")),
                    SampleMask: u32::MAX,
                    RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, ..Default::default() },
                    PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                    NumRenderTargets: 1,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    ..Default::default()
                };
                pipeline.RTVFormats[0] = HDR;
                pipeline.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
                let state = device.CreateGraphicsPipelineState::<ID3D12PipelineState>(&pipeline);
                ManuallyDrop::drop(&mut pipeline.pRootSignature);
                let state = state.unwrap();
                let heap = |kind, count, flags| -> ID3D12DescriptorHeap {
                    device
                        .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: count, Flags: flags, NodeMask: 0 })
                        .unwrap()
                };
                let views = heap(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 2, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE);
                let targets = heap(D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1, D3D12_DESCRIPTOR_HEAP_FLAG_NONE);
                let target = targets.GetCPUDescriptorHandleForHeapStart();
                let texture = |format, initial| {
                    let desc = D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Width: 8,
                        Height: 1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: format,
                        SampleDesc: pipeline.SampleDesc,
                        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                        ..Default::default()
                    };
                    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
                    let mut resource: Option<ID3D12Resource> = None;
                    device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, initial, None, &mut resource).unwrap();
                    resource.unwrap()
                };
                let copy_rows = |tex: &ID3D12Resource, buf: &ID3D12Resource, format: DXGI_FORMAT, to_tex: bool| {
                    let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: 8, Height: 1, Depth: 1, RowPitch: 256 },
                    };
                    let tex_loc = D3D12_TEXTURE_COPY_LOCATION {
                        pResource: std::mem::transmute_copy(tex),
                        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                    };
                    let buf_loc = D3D12_TEXTURE_COPY_LOCATION {
                        pResource: std::mem::transmute_copy(buf),
                        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
                    };
                    gpu.run(|list| {
                        if to_tex {
                            list.CopyTextureRegion(&tex_loc, 0, 0, 0, &buf_loc, None);
                        } else {
                            list.CopyTextureRegion(&buf_loc, 0, 0, 0, &tex_loc, None);
                        }
                    });
                };
                let out = texture(HDR, D3D12_RESOURCE_STATE_RENDER_TARGET);
                device.CreateRenderTargetView(&out, None, target);
                let buffer = committed(device, D3D12_HEAP_TYPE_DEFAULT, 256, D3D12_RESOURCE_FLAG_NONE);
                let mut view = views.GetCPUDescriptorHandleForHeapStart();
                let mut plane = |format, pixels: [u32; 8]| {
                    let t = texture(format, D3D12_RESOURCE_STATE_COPY_DEST);
                    gpu.write_buffer(&buffer, 0, &pixels.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>());
                    copy_rows(&t, &buffer, format, true);
                    device.CreateShaderResourceView(&t, None, view);
                    view.ptr += device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
                    t
                };
                let base = plane(HDR, [scene[0] | scene[1] << 10 | scene[2] << 20 | 3 << 30; 8]);
                let over = plane(DXGI_FORMAT_R8G8B8A8_UNORM, ui);
                gpu.run(|list| {
                    list.ResourceBarrier(
                        &[&base, &over].map(|t| transition(t, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE)),
                    );
                    list.SetDescriptorHeaps(&[Some(views.clone())]);
                    list.SetGraphicsRootSignature(&root);
                    list.SetPipelineState(&state);
                    let what = 1u32 | 4u32 | if linear { 8u32 } else { 0u32 };
                    let words = [0u32, 1u32, what, white.to_bits(), 8.0f32.to_bits(), 1.0f32.to_bits()];
                    list.SetGraphicsRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
                    list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    list.RSSetViewports(&[D3D12_VIEWPORT { Width: 8.0, Height: 1.0, MaxDepth: 1.0, ..Default::default() }]);
                    list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: 8, bottom: 1 }]);
                    list.OMSetRenderTargets(1, Some(&target), false, None);
                    list.DrawInstanced(3, 1, 0, 0);
                    list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                });
                copy_rows(&out, &buffer, HDR, false);
                let bytes = gpu.read_buffer(&buffer, 0, 32);
                std::array::from_fn(|x| {
                    let pixel = u32::from_le_bytes(bytes[4 * x..4 * x + 4].try_into().unwrap());
                    [0, 10, 20].map(|shift| (pixel >> shift) & 1023u32)
                })
            }
        };
        let scene = [520, 0, 769];
        let ui = [0, 0x0000_00ff, 0x0101_0101, 0x4040_4040, 0x8040_4040, 0x8000_8000, 0x8000_0000, 0xffff_ffff];
        let decode = |code| {
            let p = (f64::from(code) / 1023.0).powf(1.0 / 78.84375);
            10000.0 * ((p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p)).powf(1.0 / 0.1593017578125)
        };
        let encode = |nits: f64| {
            let p = (nits / 10000.0).powf(0.1593017578125);
            (1023.0 * ((0.8359375 + 18.8515625 * p) / (1.0 + 18.6875 * p)).powf(78.84375)).round() as u32
        };
        let matrix = [[0.6274039, 0.3292830, 0.0433131], [0.0690973, 0.9195404, 0.0113623], [0.0163914, 0.0880133, 0.8955953]];
        for white in [80.0, 203.0, 240.0] {
            let pixels = compose(scene, ui, white, true);
            for (x, pixel) in ui.into_iter().enumerate() {
                let coverage = f64::from(pixel >> 24);
                if coverage == 0.0 {
                    assert_eq!(pixels[x], scene);
                    continue;
                }
                let a = coverage / 255.0;
                let rgb = [0, 8, 16].map(|shift| (f64::from((pixel >> shift) & 255u32) / coverage).powf(2.2));
                for (i, row) in matrix.iter().enumerate() {
                    let light = row.iter().zip(rgb).map(|(m, c)| m * c).sum::<f64>() * f64::from(white);
                    let want = encode(decode(scene[i]) * (1.0 - a) + light * a);
                    assert!(pixels[x][i].abs_diff(want) <= 1, "{white} nits, pixel {x}, channel {i}: {} vs {want}", pixels[x][i]);
                }
            }
        }
        // Legacy PQ-encoded blend stays distinct on partial coverage while matching clear and opaque pixels.
        let legacy = compose(scene, ui, 203.0, false);
        let linear = compose(scene, ui, 203.0, true);
        assert_eq!(linear[0], legacy[0]);
        assert_eq!(linear[7], legacy[7]);
        assert_ne!(linear[3], legacy[3]);
        let errors = gpu.complaints();
        assert!(errors.is_empty(), "{}", errors.join(" | "));
    }
}
