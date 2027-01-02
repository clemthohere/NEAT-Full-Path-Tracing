//! The guide decode pass of DLSS Ray Reconstruction, ported from the old
//! renderer's `larp_gpu::rrdecode` (its HLSL verbatim in
//! `shaders/rr_decode.hlsl`, less the `[RootSignature]` attribute: the root
//! signature is built here as data, as [`super::sheet`] builds its own).
//!
//! The title's G-buffer holds its albedo as sRGB, its normal as 24-bit
//! octahedral bytes beside smoothness, and its specular albedo encoded;
//! Ray Reconstruction takes linear albedo, world normals in `[-1, 1]` with
//! roughness in their alpha and linear specular albedo integrated with the
//! environment BRDF, plus a specular hit distance. This pass decodes the
//! three slots the recorder noted ([`super::dlss::guides_for`]) into
//! RGBA16F textures of ours at the render size, on the `aside` list
//! ([`super::dlss::run`]), just before the Ray Reconstruction evaluation.
//!
//! The shader also carries what LarpSandwich Native's `shaders/guides.hlsl`
//! carries beyond that decode (from the old renderer's `rrhit`, `rr_layers`
//! and `rr_raw`, GPL-3.0-or-later): the hit-distance fill from the snapshot
//! the recorder notes at the title's TemporalResolve passes
//! ([`super::rrhit`]), the water and glass in front of the G-buffer surface
//! with their own rays' distances, the specular motion vectors from the
//! last frame's camera, and the picture itself sanitised (no non-finite, no
//! negative, nothing past 65000) for the evaluation's colour. Every extra
//! input is optional: where [`super::rrhit::find`] has none, its slot is a
//! null view and its flag bit clear, and the evaluation binds null there —
//! the old renderer's own no-hit path, which still evaluates. Theirs also
//! computes the reflected thing's own motion from the trace's hit words;
//! here as there those words are not bound, so that term is none.
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Once, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface as _;

use super::clear_air::Rule;
use super::compiled::{self, NAMELESS};
use super::hlsl;
use super::ours::Ours;
use super::paths::{Guides, Size};
use crate::d3d::err;

/// A side of the square of pixels a thread group decodes.
const GROUP: u32 = 8;
/// Descriptor heaps in turn: one per evaluation, none rewritten while a
/// frame in flight may still read it (the old renderer's heap ring).
const HEAPS: usize = 16;
/// Views in a heap: the eighteen inputs (the three guides, the hit snapshot, the depth, the motion
/// vectors, the water and glass layers with their rays, the picture, what the haze lets through, what the reflections' rays brought, what they went by and what glows),
/// then the seven outputs, and last the two textures of [`Outputs::blocks`] and [`Outputs::glow`].
const VIEWS: u32 = 28;
const BLOCKS: usize = 25;
const BLOCKS_FORMATS: [DXGI_FORMAT; 2] = [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R32G32_UINT];
const GLOW_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
/// What the same place has while the light is path traced ([`super::sparks`]).
const SPARKS_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R32G32_UINT;
/// What glows is remembered for a round of the picture's shifts and so many pictures more, and at the most for as many as a byte counts.
const GLOW_BEYOND: u32 = 2;
/// The bit of the shader's `glow_stays` for what was remembered of another view.
const GLOW_ANEW: u32 = 1 << 8;
/// So many of the engine's pictures without this pass, and what it remembers is of another view.
const GLOW_GAP: u64 = 4;
/// The inputs among them, and the words of the shader's constants.
const INPUTS: usize = 18;
/// Which of them is a volume.
const HAZE: usize = 14;
const WORDS: usize = 47;
/// Sets of outputs kept, per render size: the current size and the one
/// before it ([`Kept`]).
const KEPT_SIZES: usize = 2;
/// Pictures after which the card is through with what was used for one.
const THROUGH: u64 = 16;

/// Textures of ours for the kinds (sizes) used last. (A list holds nothing it names: what a picture on its way has must stay until the card is through.)
pub(super) struct Kept<K, T> {
    /// With the picture each was last used for.
    all: Vec<(K, T, u64)>,
}

impl<K: Copy + PartialEq, T: Clone> Kept<K, T> {
    pub(super) const fn new() -> Kept<K, T> {
        Kept { all: Vec::new() }
    }

    /// The one of this kind, if there is one, for picture `now`.
    pub(super) fn of(&mut self, kind: K, now: u64) -> Option<T> {
        let it = self.all.iter_mut().find(|k| k.0 == kind)?;
        it.2 = now;
        let it = it.1.clone();
        self.trim(now);
        Some(it)
    }

    /// Keeps one that was made for picture `now`, or gives back the one that is there meanwhile.
    pub(super) fn keep(&mut self, kind: K, made: T, now: u64) -> T {
        if let Some(there) = self.of(kind, now) {
            return there;
        }
        self.all.push((kind, made.clone(), now));
        self.trim(now);
        made
    }

    /// All but the [`KEPT_SIZES`] used last go, each once the card is through with it.
    fn trim(&mut self, now: u64) {
        self.all.sort_by_key(|k| std::cmp::Reverse(k.2));
        let mut n = 0;
        self.all.retain(|k| {
            n += 1;
            n <= KEPT_SIZES || now < k.2 + THROUGH
        });
    }
}

/// The shader, verbatim from the old renderer's `rrdecode::SOURCE` (its
/// `[RootSignature]` line is the root signature built in [`make`]).
const SOURCE: &str = include_str!("../../shaders/rr_decode.hlsl");
/// Its entry point and target, as the old renderer compiles it.
const ENTRY: &str = "larp_rr_decode";
/// What goes before it where the reflections' light is calmed ([`calm_now`]): the light of blocks of pixels.
const BLOCKS_ENTRY: &str = "larp_rr_blocks";
const TARGET: &str = "cs_5_1";

/// Hit-distance filter mode (`LARP_RR_HIT_FILTER=bilateral3|nearest|legacy`),
/// as the old renderer reads it; its flag bits reach the shader, which
/// filters the snapshot [`super::rrhit`] noted where there is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HitFilter {
    Bilateral3 = 0,
    Nearest = 1,
    Legacy = 2,
}

fn parse_hit_filter(raw: Option<&str>) -> HitFilter {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("nearest" | "point" | "vodka") => HitFilter::Nearest,
        Some("legacy" | "harmonic" | "harmonic5") => HitFilter::Legacy,
        _ => HitFilter::Bilateral3,
    }
}

static HIT_FILTER_MODE: AtomicU8 = AtomicU8::new(HitFilter::Bilateral3 as u8);
static HIT_FILTER_INIT: Once = Once::new();

fn hit_filter() -> HitFilter {
    HIT_FILTER_INIT.call_once(|| {
        let mode = parse_hit_filter(std::env::var("LARP_RR_HIT_FILTER").ok().as_deref());
        tracing::info!(mode = ?mode, "DLSS Ray Reconstruction: specular hit distance filter (LARP_RR_HIT_FILTER)");
        HIT_FILTER_MODE.store(mode as u8, Relaxed);
    });
    match HIT_FILTER_MODE.load(Relaxed) {
        1 => HitFilter::Nearest,
        2 => HitFilter::Legacy,
        _ => HitFilter::Bilateral3,
    }
}

/// So many times as bright as those around it a single pixel of the ground (`without_dot` in the shader) or of a wall (`without_specks`, less up close)
/// may be, up to so many metres away, and how much of what a wall's clusters of them are held back the pixels around may get. Farther away a thing of
/// its own can be one pixel.
const DOTS: [f32; 3] = [4.0, 40.0, 1.0];
/// The same as a scene's `set dots` has it, in bits.
static TRIED: [AtomicU32; 3] = [AtomicU32::new(DOTS[0].to_bits()), AtomicU32::new(DOTS[1].to_bits()), AtomicU32::new(DOTS[2].to_bits())];

/// What `set dots` says: `off` as in play, `on` to leave them all, or numbers of its own: the first two, or all three.
pub(crate) fn dots(value: &str) -> Option<[f32; 3]> {
    match value {
        "off" => Some(DOTS),
        "on" => Some([0.0; 3]),
        _ => {
            let numbers = value.split_whitespace().map(str::parse).collect::<Result<Vec<f32>, _>>().ok()?;
            let (times, away, share) = match numbers[..] {
                [times, away] => (times, away, DOTS[2]),
                [times, away, share] => (times, away, share),
                _ => return None,
            };
            let right = times.is_finite() && away.is_finite() && times >= 1.0 && away >= 1.0 && (0.0..=1.0).contains(&share);
            right.then_some([times, away, share])
        }
    }
}

pub(crate) fn try_out(value: &str) -> Result<(), String> {
    let said = dots(value).ok_or("it is on, off, or how many times as bright and how many metres away, 1 or more each, and the share from 0 to 1 the pixels around get")?;
    TRIED.iter().zip(said).for_each(|(to, n)| to.store(n.to_bits(), Relaxed));
    tracing::info!("DLSS Ray Reconstruction: single bright pixels on the ground and on walls: {value}");
    Ok(())
}

/// What smooth things mirror from up to so many metres away gets its light from the picture (`with_near_light` in the shader).
const NEAR_MIRRORS: f32 = 1.5;
/// The same as a scene's `set near_mirrors` has it, in bits.
static NEAR: AtomicU32 = AtomicU32::new(NEAR_MIRRORS.to_bits());

/// `set near_mirrors full`: as many looks as before version 14, whatever the first ones say, for the difference in time and in the picture.
static NEAR_ALL: AtomicBool = AtomicBool::new(false);
const NEAR_FULL: u32 = 1 << 12;

/// What `set near_mirrors` says: `on` as in play, `full` the same with as many looks as before version 14, `off` for the title's own light, or metres.
pub(crate) fn near_mirrors(value: &str) -> Option<f32> {
    match value {
        "on" | "full" => Some(NEAR_MIRRORS),
        "off" => Some(0.0),
        _ => value.parse().ok().filter(|m| (0.1..=100.0).contains(m)),
    }
}

pub(crate) fn try_near_mirrors(value: &str) -> Result<(), String> {
    let metres = near_mirrors(value).ok_or("it is on, full, off, or up to how many metres away, from 0.1 to 100")?;
    NEAR.store(metres.to_bits(), Relaxed);
    NEAR_ALL.store(value == "full", Relaxed);
    tracing::info!("DLSS Ray Reconstruction: what is mirrored from near has the picture's light: {value}");
    Ok(())
}

fn near_now() -> u32 {
    static WANTED: OnceLock<bool> = OnceLock::new();
    let wanted = *WANTED.get_or_init(|| std::env::var("LARP_NEAR_MIRRORS").map_or(true, |v| v.trim() != "0"));
    if wanted { NEAR.load(Relaxed) } else { 0 }
}

/// What rough things mirror is what the rays of the pixels around brought, not one's own alone (`calm_mirrored` in the shader): the bits of its flags.
const CALM_WALLS: u32 = 1 << 8;
const CALM_GROUND: u32 = 1 << 9;
/// What mirrors is the film of water or the varnish on a surface, where the title's rays go by one (`mirrors_at`).
const FILMS: u32 = 1 << 10;
/// As many looks as before version 14, whatever the first ones say: for the difference in time and in the picture.
const CALM_FULL: u32 = 1 << 11;
static CALM: AtomicU32 = AtomicU32::new(CALM_WALLS | CALM_GROUND | FILMS);

/// What `set calm_mirrors` says: `on` as in play; `walls` on walls and ceilings, but not on the ground; `below` for what lies below water and varnish, as if
/// nothing were known of them; `full` with as many looks as before version 14; `off` for the rays as they are, and as `below`.
pub(crate) fn calm_mirrors(value: &str) -> Option<u32> {
    match value {
        "on" => Some(CALM_WALLS | CALM_GROUND | FILMS),
        "walls" => Some(CALM_WALLS | FILMS),
        "below" => Some(CALM_WALLS | CALM_GROUND),
        "full" => Some(CALM_WALLS | CALM_GROUND | FILMS | CALM_FULL),
        "off" => Some(0),
        _ => None,
    }
}

pub(crate) fn try_calm_mirrors(value: &str) -> Result<(), String> {
    CALM.store(calm_mirrors(value).ok_or("it is on, walls, below, full or off")?, Relaxed);
    tracing::info!("DLSS Ray Reconstruction: what rough things mirror comes from the pixels around too: {value}");
    Ok(())
}

fn calm_now() -> u32 {
    static WANTED: OnceLock<bool> = OnceLock::new();
    let wanted = *WANTED.get_or_init(|| std::env::var("LARP_CALM_MIRRORS").map_or(true, |v| v.trim() != "0"));
    if wanted { CALM.load(Relaxed) } else { 0 }
}

/// Keep characters' decoded G-buffer guides intact instead of overwriting them with second-layer film/velvet (`LARP_VIPT_CHARACTER_GUIDES=0` rollback, Tequila v2.0.0 `c74cb348`).
fn character_guides_for(raw: Option<&str>) -> bool {
    raw.map_or(true, |v| v.trim() != "0")
}

fn character_guides() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| character_guides_for(std::env::var("LARP_VIPT_CHARACTER_GUIDES").ok().as_deref()))
}

/// How quickly Ray Reconstruction is to follow the picture where the light is not path traced ([`Outputs::quick`]), from -1 to 1, in bits. No number: it is
/// not told.
const NOT_SAID: u32 = u32::MAX;
static QUICKNESS: AtomicU32 = AtomicU32::new(NOT_SAID);

pub(crate) fn quickness() -> Option<f32> {
    Some(QUICKNESS.load(Relaxed)).filter(|&q| q != NOT_SAID).map(f32::from_bits)
}

/// For a scene: `off` (as in play) or a number from -1 to 1.
pub(crate) fn try_quickness(value: &str) -> Result<(), String> {
    let bits = match value {
        "off" => NOT_SAID,
        _ => value.parse().ok().filter(|q: &f32| (-1.0..=1.0).contains(q)).ok_or("it is off or a number from -1 to 1")?.to_bits(),
    };
    QUICKNESS.store(bits, Relaxed);
    tracing::info!("DLSS Ray Reconstruction: how quickly it is to follow the picture: {value}");
    Ok(())
}

/// What a scene keeps from Ray Reconstruction, to find out what it goes by: how far the reflections' rays went, how what is mirrored moves, the water and
/// the glass in front of a surface, and all that is known of the surfaces.
pub(crate) const DISTANCES: u32 = 1;
pub(crate) const MOTION: u32 = 1 << 1;
pub(crate) const LAYERS: u32 = 1 << 2;
const GUIDES: u32 = 1 << 3;
/// Of what is known of the surfaces only one thing.
const ALBEDO: u32 = 1 << 4;
const SPECULAR: u32 = 1 << 5;
const NORMALS: u32 = 1 << 6;
const ROUGHNESS: u32 = 1 << 7;
/// What glows: its paint is told of as any other's then.
pub(crate) const GLOW: u32 = 1 << 8;
/// All that is known of the surfaces around what glows.
const BESIDE: u32 = 1 << 9;
/// That the light of narrow things that glow is the mean of a round of shifts: it is given as each picture has it.
const MEAN: u32 = 1 << 10;

/// The shader's words for these: `LAYER_NO_GUIDES` and those behind it.
fn not_told() -> u32 {
    [GUIDES, ALBEDO, SPECULAR, NORMALS, ROUGHNESS, BESIDE, MEAN].into_iter().enumerate().filter(|&(_, what)| left_out(what)).map(|(i, _)| 32 << i).sum()
}
static LEFT_OUT: AtomicU32 = AtomicU32::new(0);

pub(crate) fn left_out(what: u32) -> bool {
    LEFT_OUT.load(Relaxed) & what != 0
}

/// For a scene: `all` (as in play), or what is kept back: one or more of `distances`, `motion`, `layers`, `glow` and `guides`, or of the last only `albedo`, `specular`,
/// `normals` or `roughness`, or all of them around what glows (`beside`), or the mean of its light (`mean`), with commas.
pub(crate) fn try_inputs(value: &str) -> Result<(), String> {
    let mut without = 0;
    for word in value.split(',').map(str::trim) {
        without |= match word {
            "all" => 0,
            "distances" => DISTANCES,
            "motion" => MOTION,
            "layers" => LAYERS,
            "glow" => GLOW,
            "guides" => GUIDES,
            "beside" => BESIDE,
            "mean" => MEAN,
            "albedo" => ALBEDO,
            "specular" => SPECULAR,
            "normals" => NORMALS,
            "roughness" => ROUGHNESS,
            _ => return Err("it is all, or what is kept back: distances, motion, layers, glow, beside, mean, guides, albedo, specular, normals, roughness, with commas between".into()),
        };
    }
    LEFT_OUT.store(without, Relaxed);
    tracing::info!("DLSS Ray Reconstruction: what is kept from it: {value}");
    Ok(())
}

/// The compiled pass: its root signature and pipeline state, made once on a
/// thread of its own (the old renderer's way), so a first dispatch is not
/// held by a compile. Until it is made the caller falls back to Super
/// Resolution; a failure to make stays absent.
struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    /// [`BLOCKS_ENTRY`], under the same signature.
    blocks: ID3D12PipelineState,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

static MADE: OnceLock<Option<Pass>> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);

/// The pass as it is while the light is path traced ([`super::paths`]), for both sizes of its buffer: that
/// says how far away each pixel's own mirrored rays ended, what mirrors there and how the relief lies.
static OF_PATHS: [OnceLock<Option<Pass>>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
/// Their entry points: what is compiled is kept by them.
const PATHS_ENTRIES: [&str; 3] = ["larp_rr_decode_paths", "larp_rr_decode_paths_large", "larp_rr_decode_paths_uhd"];

/// Starts making the pass for path traced light.
pub(crate) fn prepare_paths(size: Size) {
    static BEGUN: [AtomicBool; 3] = [AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false)];
    let n = size as usize;
    if BEGUN[n].swap(true, Relaxed) {
        return;
    }
    let make = move || {
        let _ = OF_PATHS[n].set(make(None, &paths_source(size), PATHS_ENTRIES[n], true));
    };
    if std::thread::Builder::new().name("pc-rr-decode".into()).spawn(make).is_err() {
        let _ = OF_PATHS[n].set(None);
    }
}

/// The passes for the step before play, that for path traced light in the sizes this card can run.
pub(super) fn ahead() -> Vec<Ours> {
    let sizes: &[_] = if super::paths::supports_uhd() { &[Size::Usual, Size::Large, Size::Uhd] } else { &[Size::Usual, Size::Large] };
    let of_paths = sizes.iter().map(|&size| (paths_source(size), PATHS_ENTRIES[size as usize], true));
    let all = [(SOURCE.to_owned(), ENTRY, false)].into_iter().chain(of_paths);
    all.filter_map(|(source, entry, paths)| {
        let root = root_bytes(paths).inspect_err(|why| tracing::warn!(why, "DLSS Ray Reconstruction: the guide decode pass is not made before play")).ok()?;
        let lacks = [(&*source, entry), (SOURCE, BLOCKS_ENTRY)].iter().any(|(source, entry)| !hlsl::is_kept(source, entry, TARGET));
        Some(Ours {
            what: format!("Ray Reconstruction: {entry}"),
            // (The other program of the pass is in the same source.)
            name: [entry.as_bytes(), source.as_bytes(), &root].into_iter().fold(NAMELESS, compiled::name),
            // (Windows' compiler takes 8 to 10 seconds.)
            work: if lacks { 10_000 } else { 1000 },
            lacks,
            make: Box::new(move || make(None, &source, entry, paths).map(drop).ok_or_else(|| "it was not made".into())),
        })
    })
    .collect()
}

/// Whether it is there.
pub(crate) fn paths_ready(size: Size) -> bool {
    matches!(OF_PATHS[size as usize].get(), Some(Some(_)))
}

/// The same source with what the light's buffer needs: where things lie in it.
fn paths_source(size: Size) -> String {
    let at = size.areas();
    let numbers = [
        ("FACE_AT", at.face),
        ("GLOW_AT", at.mirrored),
        ("STUFF_AT", at.stuff),
        ("LAYER_AT", at.dye),
        ("PATH_LOOKS", super::paths::LOOKS),
        ("RAISE_LIGHT", at.light),
        ("RAISE_SUN", at.sun),
        ("RAISE_FROM", at.rise),
        ("RAISE_PLANE", at.plane),
        ("SEA_AT", at.sea),
        ("SEA_PIXELS", size.pixels()),
        ("CAMERAS_AT", super::paths::CAMERAS),
        ("SHOWN_AT", at.shown),
        ("PANES_AT", at.glass),
        ("PANE_PIXELS", size.pixels()),
        ("SPARKS_AT", at.sparks),
    ];
    let mut source = format!("#define PATHS 1\n#define {ENTRY} {}\n", PATHS_ENTRIES[size as usize]);
    numbers.iter().for_each(|(name, at)| source += &format!("#define {name} {at}u\n"));
    source + &SOURCE.replace("#include \"paths/raise.hlsli\"", include_str!("../../shaders/paths/raise.hlsli"))
}

fn pass() -> Option<&'static Pass> {
    if let Some(made) = MADE.get() {
        return made.as_ref();
    }
    if !STARTED.swap(true, Relaxed) {
        let spawned = std::thread::Builder::new().name("pc-rr-decode".into()).spawn(|| {
            let _ = MADE.set(make(None, SOURCE, ENTRY, false));
            // The one for path traced light as well, so that nobody waits for it who turns that on.
            if super::card::is_nvidias() {
                prepare_paths(super::paths::picture().and_then(Size::for_picture).unwrap_or(Size::Usual));
            }
        });
        if spawned.is_err() {
            let _ = MADE.set(None);
        }
    }
    None
}

/// Starts making the pass (Ray Reconstruction was asked for at a dispatch).
pub(crate) fn prepare() {
    let _ = pass();
}

/// Whether the pass is made.
pub(crate) fn ready() -> bool {
    pass().is_some()
}

/// Whether making the pass failed for good (said where it was tried).
pub(crate) fn failed() -> bool {
    MADE.get().is_some_and(Option::is_none)
}

/// Why a decode could not be recorded: permanent (the pass could not be
/// made) latches Ray Reconstruction off in [`super::dlss`]; transient (not
/// made yet, or no texture could be made) falls back this dispatch only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecordError {
    Transient(&'static str),
    Permanent(&'static str),
}

impl RecordError {
    pub(crate) fn permanent(&self) -> bool {
        matches!(self, RecordError::Permanent(_))
    }
    pub(crate) fn why(&self) -> &'static str {
        match self {
            RecordError::Transient(w) | RecordError::Permanent(w) => w,
        }
    }
}

/// The root signature ([`ROOT`] in the old renderer, widened as
/// LarpSandwich Native's `guides.hlsl` widens it, and by four words and a view for the haze): [`WORDS`] root constants
/// at `b0`, one table of SRV `t0..t17`, UAV `u0..u6` and at [`BLOCKS`] `u8..u9`. `paths`: at `u7` the buffer of the
/// path traced light by its address.
fn root_signature(device: &ID3D12Device, paths: bool) -> Result<ID3D12RootSignature, String> {
    let bytes = root_bytes(paths)?;
    // SAFETY: the bytes were made for this.
    unsafe { device.CreateRootSignature(0, &bytes) }.map_err(err("the guide decode root signature"))
}

fn root_bytes(paths: bool) -> Result<Vec<u8>, String> {
    let ranges = [
        D3D12_DESCRIPTOR_RANGE1 {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: INPUTS as u32,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            Flags: D3D12_DESCRIPTOR_RANGE_FLAG_NONE,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
        },
        D3D12_DESCRIPTOR_RANGE1 {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
            NumDescriptors: 7,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            Flags: D3D12_DESCRIPTOR_RANGE_FLAG_NONE,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
        },
        D3D12_DESCRIPTOR_RANGE1 {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
            NumDescriptors: VIEWS - BLOCKS as u32,
            BaseShaderRegister: 8,
            RegisterSpace: 0,
            Flags: D3D12_DESCRIPTOR_RANGE_FLAG_NONE,
            OffsetInDescriptorsFromTableStart: BLOCKS as u32,
        },
    ];
    let parameters = [
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: WORDS as u32 },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: ranges.len() as u32, pDescriptorRanges: ranges.as_ptr() },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 7, RegisterSpace: 0, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    let parameters = &parameters[..if paths { 3 } else { 2 }];
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumParameters: parameters.len() as u32,
                pParameters: parameters.as_ptr(),
                Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
                ..Default::default()
            },
        },
    };
    // SAFETY: descriptions that live for the calls, programs of ours.
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        D3D12SerializeVersionedRootSignature(&desc, &mut blob, None).map_err(err("the guide decode root signature"))?;
        let blob = blob.ok_or("the guide decode root signature: no blob")?;
        Ok(std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()).to_vec())
    }
}

/// On the game's device, or for a test on one of its own.
fn make(device: Option<&ID3D12Device>, source: &str, entry: &'static str, paths: bool) -> Option<Pass> {
    let device = device.or_else(|| Some(&super::card::get()?.device))?.clone();
    let codes = match hlsl::compile(source, entry, TARGET).and_then(|code| Ok([code, hlsl::compile(SOURCE, BLOCKS_ENTRY, TARGET)?])) {
        Ok(codes) => codes,
        Err(why) => {
            tracing::warn!(why, "DLSS Ray Reconstruction: the guide decode shader did not compile");
            return None;
        }
    };
    let program = |root: &ID3D12RootSignature, code: &[u8]| -> Result<ID3D12PipelineState, String> {
        let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        // SAFETY: the signature and code live for the call.
        let pso = unsafe { device.CreateComputePipelineState(&desc) }.map_err(err("the guide decode program"))?;
        // SAFETY: the pipeline took its own reference; ours is given back.
        unsafe { std::mem::ManuallyDrop::drop(&mut desc.pRootSignature) };
        Ok(pso)
    };
    let made = root_signature(&device, paths).and_then(|root| Ok(Pass { pso: program(&root, &codes[0])?, blocks: program(&root, &codes[1])?, root }));
    match made {
        Ok(pass) => {
            tracing::info!(entry, "DLSS Ray Reconstruction: the guide decode pass is made");
            Some(pass)
        }
        Err(why) => {
            tracing::warn!(why, "DLSS Ray Reconstruction: the guide decode pass was not made");
            None
        }
    }
}

/// Our outputs at a size: albedo, normals with roughness, specular albedo
/// (RGBA16F), the specular hit distance (R16F), the specular motion vectors
/// (RG16F) and the sanitised picture (RGBA16F), at home in COMMON between
/// lists, as every texture of the aside list is between its turns.
pub(crate) struct Outputs {
    pub(crate) albedo: ID3D12Resource,
    pub(crate) normal_roughness: ID3D12Resource,
    pub(crate) specular: ID3D12Resource,
    pub(crate) hit_distance: ID3D12Resource,
    pub(crate) specular_mv: ID3D12Resource,
    pub(crate) colour: ID3D12Resource,
    /// How quickly the denoiser is to follow the picture: R8 while the light is path traced, else R16F, for it may be less than nothing.
    pub(crate) quick: ID3D12Resource,
    /// What the reflections' rays brought to blocks of 4 x 4 and of 8 x 8 pixels side by side, and where those are (`keep_block` in the shader). Only
    /// this pass writes and reads them: they stay in unordered access for good.
    blocks: [ID3D12Resource; 2],
    /// Where something narrow glowed in the last pictures (`glow_kept` in the shader). What was told there is in the outputs themselves until the next picture. In
    /// unordered access for good, too. Path traced light has no use for it: there this is the grain of ground that goes back into the finished picture (`sparks_out`).
    pub(crate) glow: ID3D12Resource,
    /// The engine's picture this pass was last recorded for.
    last: AtomicU64,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Outputs {}
// SAFETY: as above.
unsafe impl Sync for Outputs {}

/// By their size, and whether path traced light has its own among them.
static OUTPUTS: Mutex<Kept<([u32; 2], bool), Arc<Outputs>>> = Mutex::new(Kept::new());

fn quick_format(paths: bool) -> DXGI_FORMAT {
    if paths { DXGI_FORMAT_R8_UNORM } else { DXGI_FORMAT_R16_FLOAT }
}

fn glow_format(paths: bool) -> DXGI_FORMAT {
    if paths { SPARKS_FORMAT } else { GLOW_FORMAT }
}

fn output(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT) -> Result<ID3D12Resource, RecordError> {
    texture(device, size, format, D3D12_BARRIER_LAYOUT_COMMON)
}

pub(super) fn texture(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT, home: D3D12_BARRIER_LAYOUT) -> Result<ID3D12Resource, RecordError> {
    let desc = D3D12_RESOURCE_DESC1 {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0]),
        Height: size[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let device10 = device.cast::<ID3D12Device10>().map_err(|_| RecordError::Transient("the device is no ID3D12Device10"))?;
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation into our own out value; outputs are COMMON at
    // home, as the caller's turns expect.
    let result = unsafe {
        device10.CreateCommittedResource3(
            &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            D3D12_HEAP_FLAG_NONE,
            &desc,
            home,
            None,
            None,
            None,
            &mut made,
        )
    };
    result.map_err(|_| RecordError::Transient("no texture for the decoded guides"))?;
    made.ok_or(RecordError::Transient("no texture for the decoded guides"))
}

/// The outputs for a scene of `size`, made if they are not kept yet (`paths`: with those of path traced light). The
/// caller puts them in unordered access around [`record`] and in shader
/// resource for the evaluation ([`super::dlss`]'s turns).
pub(crate) fn outputs_for(device: &ID3D12Device, size: [u32; 2], paths: bool) -> Result<Arc<Outputs>, RecordError> {
    let (kind, now) = ((size, paths), super::frames::now());
    if let Some(outs) = OUTPUTS.lock().unwrap_or_else(PoisonError::into_inner).of(kind, now) {
        return Ok(outs);
    }
    // (Blocks of 4 x 4 pixels, an even number of them each way, and right of them half as many of 8 x 8.)
    let blocks = [3 * size[0].div_ceil(8), 2 * size[1].div_ceil(8)];
    let outs = Arc::new(Outputs {
        albedo: output(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
        normal_roughness: output(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
        specular: output(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
        hit_distance: output(device, size, DXGI_FORMAT_R16_FLOAT)?,
        specular_mv: output(device, size, DXGI_FORMAT_R16G16_FLOAT)?,
        colour: output(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
        quick: output(device, size, quick_format(paths))?,
        blocks: [
            texture(device, blocks, BLOCKS_FORMATS[0], D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS)?,
            texture(device, blocks, BLOCKS_FORMATS[1], D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS)?,
        ],
        glow: texture(device, size, glow_format(paths), D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS)?,
        last: AtomicU64::new(0),
    });
    tracing::info!(size = format_args!("{}x{}", size[0], size[1]), "DLSS Ray Reconstruction: decoded guide textures made");
    Ok(OUTPUTS.lock().unwrap_or_else(PoisonError::into_inner).keep(kind, outs, now))
}

/// Descriptor heaps in turn, made lazily (see [`HEAPS`]).
static HEAP_LIST: Mutex<Vec<ID3D12DescriptorHeap>> = Mutex::new(Vec::new());
static NEXT_HEAP: AtomicUsize = AtomicUsize::new(0);

fn heap_for(device: &ID3D12Device) -> Result<ID3D12DescriptorHeap, RecordError> {
    let mut heaps = HEAP_LIST.lock().unwrap_or_else(PoisonError::into_inner);
    while heaps.len() < HEAPS {
        // SAFETY: a plain creation.
        let made = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: VIEWS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
        };
        heaps.push(made.map_err(|_| RecordError::Transient("no descriptor heap for the guide decode"))?);
    }
    Ok(heaps[NEXT_HEAP.fetch_add(1, Relaxed) % HEAPS].clone())
}

/// A G-buffer target's format as the pass views it: its bytes as they are,
/// or decoded from sRGB where the albedo was bound so (the old renderer's
/// `view_format`, on the PC formats of [`super::textures::Tex`]).
pub(crate) fn view_format(format: u32, srgb: bool, casts: &[u32]) -> u32 {
    let want = if srgb { 29 } else { 28 }; // RGBA8_UNORM_SRGB / RGBA8_UNORM
    if format == want || casts.contains(&want) { want } else { format }
}

/// The near plane, then the far one, as the shader takes them. (Where its depth is inverted the title names the far one first. Taken as it says
/// them, everything was 0.15 m away: no reflection had its distance, and nothing here that goes by distance did what it was made for.)
fn near_then_far(said: [f32; 2]) -> [f32; 2] {
    super::rrhit::planes(said).unwrap_or(said)
}

/// What the pass goes by in a frame, for the log.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Has {
    flags: u32,
    layers: u32,
    /// As the title says them.
    planes: [f32; 2],
    near_mirrors: f32,
    /// The reflections' distances or mirror depths: their format and size.
    hit: Option<(u32, [u32; 2])>,
    /// What the reflections' rays brought: its format.
    light: Option<u32>,
}

/// Says it when it changes, so many times at the most.
fn say_what_it_has(has: Has) {
    const TIMES: u32 = 40;
    static SAID: Mutex<(Option<Has>, u32)> = Mutex::new((None, 0));
    let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    // (Bit 5, the specular motion vectors, goes and comes with every cut of the camera.)
    let same = |h: Has| Has { flags: h.flags & !32, layers: 0, ..h };
    if said.1 < TIMES && said.0.map(same) != Some(same(has)) {
        *said = (Some(has), said.1 + 1);
        let Has { flags, layers, planes, near_mirrors, hit, light } = has;
        tracing::info!(flags = format_args!("{flags:#x}"), layers, ?planes, near_mirrors, ?hit, ?light, "DLSS Ray Reconstruction: what its guides are made from");
    }
}

/// The rotation of the row-vector world-to-view matrix is orthonormal; its
/// columns are the camera's right, up and forward vectors in world space
/// (the old renderer's `camera_constants`).
fn camera_constants([to_view, to_clip]: &[[[f32; 4]; 4]; 2]) -> [u32; 12] {
    [
        to_view[0][0], to_view[1][0], to_view[2][0], to_clip[0][0],
        to_view[0][1], to_view[1][1], to_view[2][1], to_clip[1][1],
        to_view[0][2], to_view[1][2], to_view[2][2], 0.0,
    ]
    .map(f32::to_bits)
}

/// One guide input as the pass views it: its resource and the format to
/// view it in.
#[derive(Clone, Copy)]
pub(crate) struct Input<'a> {
    pub resource: &'a ID3D12Resource,
    pub format: u32,
}

/// What [`super::rrhit::find`] left of this frame's reflections, as the
/// pass views it: the hit snapshot (or mirror depth) with its size, the
/// motion vectors, the water and the glass with their rays, and the
/// water's roughness bias. Anything absent is a null view there.
#[derive(Clone, Copy)]
pub(crate) struct Extra<'a> {
    pub hit: Option<Input<'a>>,
    pub hit_size: [u32; 2],
    pub mirror: bool,
    /// What the reflections' rays brought, a pixel each.
    pub light: Option<Input<'a>>,
    /// What the title sends those rays by: the normal and the roughness of what mirrors.
    pub films: Option<Input<'a>>,
    /// What glows by itself: the title's sixth picture of the surfaces.
    pub glow: Option<Input<'a>>,
    pub vectors: Option<Input<'a>>,
    pub water: Option<(Input<'a>, Input<'a>, Input<'a>)>,
    pub water_rays: Option<Input<'a>>,
    pub glass: Option<(Input<'a>, Input<'a>)>,
    pub glass_rays: Option<Input<'a>>,
    pub bias: f32,
    /// How much the haze lets through, and where in it a distance lies.
    pub haze: Option<(Input<'a>, Rule)>,
}

/// What programs of ours wrote so far is there for the next one, and it writes only once they have read.
///
/// # Safety
/// `list` is open and ours.
pub(super) unsafe fn wait_for_blocks(list: &ID3D12GraphicsCommandList7) {
    let wait = D3D12_GLOBAL_BARRIER {
        SyncBefore: D3D12_BARRIER_SYNC_COMPUTE_SHADING,
        SyncAfter: D3D12_BARRIER_SYNC_COMPUTE_SHADING,
        AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        AccessAfter: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
    };
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &wait } };
    // SAFETY: the caller's; the barrier lives for the call.
    unsafe { list.Barrier(&[group]) };
}

/// The shader's `glow_stays`.
fn glow_stays(round: u32, anew: bool) -> u32 {
    round.saturating_add(GLOW_BEYOND).min(255) | if anew { GLOW_ANEW } else { 0 }
}

/// Records the decode dispatch on `list`: the three guides bound, `depth`
/// (where the shader reads it as a float) bound or a null view, and what
/// [`extra`] has of the reflections (see the module's), with `colour` the
/// picture to sanitise and `spec_mv` the specular motion vectors' words
/// ([`super::rrhit::spec_mv_words`]). `round`: after so many pictures their shifts begin again; `anew`: the view is another one than in the last. `paths`: the light is path traced, and `outputs` are of that kind. The caller has the inputs in shader
/// resource and the outputs in unordered access, and puts the outputs in
/// shader resource after ([`super::dlss::run`]'s turns); this leaves the
/// list's heaps, root signature and pipeline changed, as the caller resets
/// them for what follows.
#[allow(clippy::too_many_arguments, reason = "one dispatch's inputs")]
pub(crate) fn record(
    list: &ID3D12GraphicsCommandList7,
    device: &ID3D12Device,
    inputs: [Input<'_>; 3],
    outputs: &Outputs,
    depth: Option<(&ID3D12Resource, u32)>,
    extra: Extra<'_>,
    colour: Input<'_>,
    spec_mv: Option<[f32; 16]>,
    round: u32,
    anew: bool,
    planes: [f32; 2],
    depth_inverted: bool,
    camera: &[[[f32; 4]; 4]; 2],
    paths: Option<&Guides>,
) -> Result<(), RecordError> {
    let of_paths = paths.is_some();
    let (paths, pass) = match paths {
        Some(p) => match OF_PATHS[p.world.size as usize].get() {
            Some(Some(pass)) => (Some((p, pass)), pass),
            Some(None) => return Err(RecordError::Permanent("the path-traced guide decode pass failed to compile")),
            None => {
                prepare_paths(p.world.size);
                return Err(RecordError::Transient("the path-traced guide decode pass is not made (yet)"));
            }
        },
        None => (
            None,
            pass().ok_or_else(|| {
                if failed() {
                    RecordError::Permanent("the guide decode pass failed to compile")
                } else {
                    RecordError::Transient("the guide decode pass is not made (yet)")
                }
            })?,
        ),
    };
    let size = {
        // SAFETY: a live output's description.
        let desc = unsafe { outputs.albedo.GetDesc() };
        [desc.Width as u32, desc.Height]
    };
    let heap = heap_for(device)?;
    let hit_bound = extra.hit.is_some();
    let flags = (u32::from(hit_bound))
        | (u32::from(depth_inverted) << 1)
        | (u32::from(depth.is_some()) << 2)
        | ((hit_filter() as u32) << 3)
        | (u32::from(spec_mv.is_some()) << 5)
        | (u32::from(extra.mirror && hit_bound) << 6)
        | (u32::from(extra.light.is_some()) << 7)
        | if NEAR_ALL.load(Relaxed) { NEAR_FULL } else { 0 }
        // (Path traced light has a way of its own.)
        | if paths.is_some() { 0 } else { calm_now() & if extra.films.is_some() { !0 } else { !FILMS } };
    // What the shader asks for before it calms anything: distances, a depth and the light. The blocks are for that alone.
    let calms = flags & (CALM_WALLS | CALM_GROUND) != 0 && flags & 0xc4 == 0xc4;
    // (A layer is given whole or not at all, and only against a depth: as [`super::rrhit::find`] left it.)
    let layers = if depth.is_some() {
        (u32::from(extra.water.is_some()))
            | (u32::from(extra.water.is_some() && extra.water_rays.is_some()) << 1)
            | (u32::from(extra.glass.is_some()) << 2)
            | (u32::from(extra.glass.is_some() && extra.glass_rays.is_some()) << 3)
    } else {
        0
    };
    let hit_size = if hit_bound { extra.hit_size } else { [0; 2] };
    let mut words = [0u32; WORDS];
    let [near, far] = near_then_far(planes);
    words[..7].copy_from_slice(&[size[0], size[1], flags, near.to_bits(), far.to_bits(), hit_size[0], hit_size[1]]);
    words[8..20].copy_from_slice(&camera_constants(camera));
    if let Some(spec_mv) = spec_mv {
        words[20..36].copy_from_slice(&spec_mv.map(f32::to_bits));
    }
    (words[36], words[37]) = (layers | not_told(), extra.bias.to_bits());
    (words[38], words[39], words[19]) = (TRIED[0].load(Relaxed), TRIED[1].load(Relaxed), TRIED[2].load(Relaxed));
    if let Some((_, rule)) = &extra.haze {
        words[40..43].copy_from_slice(&[rule.slices[0], rule.slices[1], rule.reach].map(f32::to_bits));
    }
    words[43] = near_now();
    words[44] = quickness().unwrap_or(0.0).to_bits();
    words[45] = super::clear_air::least();
    let now = super::frames::now();
    let gap = now.saturating_sub(outputs.last.swap(now, Relaxed));
    words[46] = glow_stays(round, anew || gap > GLOW_GAP);
    say_what_it_has(Has { flags, layers, planes, near_mirrors: f32::from_bits(words[43]), hit: extra.hit.map(|h| (h.format, hit_size)), light: extra.light.map(|l| l.format) });
    if let Some((guides, ..)) = &paths {
        let part = |v: f32| (v * 255.0).round() as u32 & 255;
        words[7] = part(guides.relief) << 8 | part(guides.quick) << 16 | u32::from(super::paths::sparks_below()) << 24 | u32::from(character_guides()) << 25;
    }
    let srv = |i: usize, format: u32| {
        let (dimension, whole) = if i == HAZE {
            (D3D12_SRV_DIMENSION_TEXTURE3D, D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture3D: D3D12_TEX3D_SRV { MipLevels: 1, ..Default::default() } })
        } else {
            (D3D12_SRV_DIMENSION_TEXTURE2D, D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } })
        };
        D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT(format as i32),
            ViewDimension: dimension,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: whole,
        }
    };
    // (What is not there reads as nought, in a format of the kind the program declares.)
    const NONE: [u32; INPUTS] = [28, 28, 28, 10, 41, 34, 28, 41, 34, 42, 17, 34, 42, 10, 10, 26, 87, 28];
    let depth_input = depth.map(|(resource, format)| Input { resource, format });
    let slots: [Option<Input<'_>>; INPUTS] = [
        Some(inputs[0]),
        Some(inputs[1]),
        Some(inputs[2]),
        extra.hit,
        depth_input,
        extra.vectors,
        extra.water.map(|w| w.0),
        extra.water.map(|w| w.1),
        extra.water.map(|w| w.2),
        extra.water_rays,
        extra.glass.map(|g| g.0),
        extra.glass.map(|g| g.1),
        extra.glass_rays,
        Some(colour),
        extra.haze.map(|h| h.0),
        extra.light,
        extra.films,
        extra.glow,
    ];
    // SAFETY: an open list of ours; views of live textures in a heap no
    // frame in flight reads (taken in turn); the inputs are in shader
    // resource and the outputs in unordered access by the caller's turns.
    unsafe {
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let cpu = heap.GetCPUDescriptorHandleForHeapStart();
        let at = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + i * step };
        for (i, slot) in slots.iter().enumerate() {
            match slot {
                Some(input) => device.CreateShaderResourceView(Some(input.resource), Some(&srv(i, input.format)), at(i)),
                None => device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv(i, NONE[i])), at(i)),
            }
        }
        let outs = [
            (&outputs.albedo, DXGI_FORMAT_R16G16B16A16_FLOAT),
            (&outputs.normal_roughness, DXGI_FORMAT_R16G16B16A16_FLOAT),
            (&outputs.specular, DXGI_FORMAT_R16G16B16A16_FLOAT),
            (&outputs.hit_distance, DXGI_FORMAT_R16_FLOAT),
            (&outputs.specular_mv, DXGI_FORMAT_R16G16_FLOAT),
            (&outputs.colour, DXGI_FORMAT_R16G16B16A16_FLOAT),
            (&outputs.quick, quick_format(of_paths)),
        ];
        let blocks = outputs.blocks.iter().zip(BLOCKS_FORMATS).chain([(&outputs.glow, glow_format(of_paths))]);
        for (i, (out, format)) in outs.iter().copied().enumerate().chain(blocks.enumerate().map(|(i, b)| (BLOCKS - INPUTS + i, b))) {
            let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 },
                },
            };
            device.CreateUnorderedAccessView(Some(out), None::<&ID3D12Resource>, Some(&desc), at(INPUTS + i));
        }
        list.SetDescriptorHeaps(&[Some(heap.clone())]);
        list.SetComputeRootSignature(&pass.root);
        list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
        list.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
        if let Some((guides, ..)) = &paths {
            list.SetComputeRootUnorderedAccessView(2, guides.world.va);
        }
        // (The last picture may still read and write what stays from one to the next.)
        wait_for_blocks(list);
        if calms {
            list.SetPipelineState(&pass.blocks);
            list.Dispatch(size[0].div_ceil(8 * GROUP), size[1].div_ceil(8 * GROUP), 1);
            wait_for_blocks(list);
        }
        list.SetPipelineState(&pass.pso);
        list.Dispatch(size[0].div_ceil(GROUP), size[1].div_ceil(GROUP), 1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::dlss::{turn, uav_turn};
    use super::super::testgpu::{Gpu, committed};
    use super::*;

    /// Held by who goes by what a scene keeps from Ray Reconstruction, and by who sets it.
    static TOLD: Mutex<()> = Mutex::new(());

    #[test]
    fn what_glows_is_remembered_for_a_round_of_shifts() {
        assert_eq!([(32, false), (32, true), (72, false), (400, false), (u32::MAX, true)].map(|(round, anew)| glow_stays(round, anew)), [34, 0x122, 74, 255, 0x1ff]);
    }

    /// A side of the drawn sign's picture, and after so many of them the shifts begin again.
    const SIDE: usize = 64;
    const ROUND: usize = 32;

    /// A number as the card has it in sixteen bits (none so small that it lacks the leading one).
    fn half(bits: u16) -> f32 {
        let size = if bits & 0x7c00 == 0 { 0.0 } else { f32::from_bits(((u32::from(bits) & 0x7fff) << 13) + ((127 - 15) << 23)) };
        if bits >> 15 == 0 { size } else { -size }
    }

    fn halton(mut i: usize, base: usize) -> f32 {
        let (mut f, mut r) = (1.0, 0.0);
        while i > 0 {
            f /= base as f32;
            r += f * (i % base) as f32;
            i /= base;
        }
        r
    }

    /// Whether the pixel is of a letter in picture `n`: four pieces one below another, less than half a pixel wide.
    fn of_a_letter(n: usize, x: usize, y: usize) -> bool {
        let [x, y] = [(x, 2), (y, 3)].map(|(at, base)| at as f32 + halton(n % ROUND + 1, base));
        [(8.0, 26.0, 34.2), (29.0, 32.0, 33.0), (35.0, 38.0, 33.4), (42.0, 46.0, 33.0)]
            .iter()
            .any(|&(top, end, middle)| y > top && y < end && (x - middle - 0.02 * (y - top)).abs() < 0.225)
    }

    /// The far red sign: a house far behind it, the sky over that, the sign's grey body, and letters thinner than a pixel, of which each picture has other
    /// parts. By the inputs of the pass: albedo with the kind, normals, specular, depth, the picture, what glows. `lit`: whether the letters shine.
    fn sign(n: usize, lit: bool) -> [Vec<u8>; 6] {
        let mut all = [const { Vec::new() }; 6];
        for i in 0..SIDE * SIDE {
            let [x, y] = [i % SIDE, i / SIDE];
            let (letter, body, sky) = (of_a_letter(n, x, y), (30..36).contains(&x) && (4..56).contains(&y), y < 2);
            // (0.15 m away is nearest: the sign is 60 m away, the house 300.)
            let (paint, normal, shine, depth, light, glow): ([u8; 4], [u8; 4], [u8; 4], f32, [u16; 4], [u8; 4]) = if letter {
                // (0.09 of red, or next to nothing.)
                ([153, 5, 5, 4], [153, 204, 128, 128], [26, 26, 26, 0], 0.15 / 59.95, if lit { [0x2dc3, 0x1000, 0x1000, 0] } else { [0x1000; 4] }, [255, 5, 5, if lit { 128 } else { 0 }])
            } else if body {
                ([8, 8, 9, 5], [153, 204, 128, 128], [51, 51, 51, 0], 0.15 / 60.0, [0x1600; 4], [0; 4])
            } else if sky {
                ([0; 4], [0; 4], [0; 4], 0.0, [0x1000; 4], [0; 4])
            } else {
                ([158, 153, 140, 0], [51, 77, 128, 128], [51, 51, 51, 0], 0.15 / 300.0, [0x1800; 4], [0; 4])
            };
            let light: Vec<u8> = light.iter().flat_map(|v| v.to_le_bytes()).collect();
            let of = [&paint[..], &normal[..], &shine[..], &depth.to_le_bytes()[..], &light[..], &glow[..]];
            all.iter_mut().zip(of).for_each(|(to, bytes)| to.extend_from_slice(bytes));
        }
        all
    }

    /// Copies between a texture of [`SIDE`] and a buffer whose rows are 256 bytes apart, or 512 for texels of eight.
    fn copy(gpu: &Gpu, image: &ID3D12Resource, format: DXGI_FORMAT, buffer: &ID3D12Resource, texel: usize, up: bool) {
        let place = |r: &ID3D12Resource, kind, what| D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer nobody releases.
            pResource: unsafe { std::mem::transmute_copy(r) },
            Type: kind,
            Anonymous: what,
        };
        let side = SIDE as u32;
        let rows = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: side, Height: side, Depth: 1, RowPitch: pitch(texel) as u32 },
        };
        let image = place(image, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 });
        let buffer = place(buffer, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: rows });
        let (to, from) = if up { (&image, &buffer) } else { (&buffer, &image) };
        // SAFETY: rows inside the buffer, a copy of all of them; both are there until it has run.
        gpu.run(|l| unsafe { l.CopyTextureRegion(to, 0, 0, 0, from, None) });
    }

    fn pitch(texel: usize) -> usize {
        (SIDE * texel).next_multiple_of(256)
    }

    fn put(gpu: &Gpu, into: &ID3D12Resource, format: DXGI_FORMAT, bytes: &[u8]) {
        let texel = bytes.len() / (SIDE * SIDE);
        let buffer = committed(&gpu.device, D3D12_HEAP_TYPE_UPLOAD, (pitch(texel) * SIDE) as u64, D3D12_RESOURCE_FLAG_NONE);
        // SAFETY: rows inside the buffer, written before the card reads them.
        unsafe {
            let mut p = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut p)).unwrap();
            for (y, row) in bytes.chunks(SIDE * texel).enumerate() {
                std::ptr::copy_nonoverlapping(row.as_ptr(), p.cast::<u8>().add(y * pitch(texel)), row.len());
            }
        }
        copy(gpu, into, format, &buffer, texel, true);
    }

    /// The numbers of `each` channels a pixel.
    fn read(gpu: &Gpu, from: &ID3D12Resource, format: DXGI_FORMAT, each: usize) -> Vec<f32> {
        let bytes = pitch(2 * each) * SIDE;
        let buffer = committed(&gpu.device, D3D12_HEAP_TYPE_READBACK, bytes as u64, D3D12_RESOURCE_FLAG_NONE);
        copy(gpu, from, format, &buffer, 2 * each, false);
        // SAFETY: the copy has run; read inside the buffer.
        unsafe {
            let mut p = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut p)).unwrap();
            let rows = std::slice::from_raw_parts(p.cast::<u8>(), bytes).chunks(pitch(2 * each));
            rows.flat_map(|row| row[..2 * each * SIDE].chunks(2).map(|v| half(u16::from_le_bytes([v[0], v[1]])))).collect()
        }
    }

    /// The far red sign broke up again in some spells: its letters are thinner than a pixel, and each picture that missed one told of the place as it is.
    #[test]
    fn letters_thinner_than_a_pixel_are_held_through_every_shift_and_let_go_when_they_go_out() {
        let Some(gpu) = Gpu::get() else { return };
        let _alone = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(_) = MADE.get_or_init(|| make(Some(&gpu.device), SOURCE, ENTRY, false)) else { panic!("the pass was not made") };
        const FORMATS: [DXGI_FORMAT; 6] =
            [DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM];
        let size = [SIDE as u32; 2];
        let made = |format| texture(&gpu.device, size, format, D3D12_BARRIER_LAYOUT_COMMON).unwrap_or_else(|e| panic!("{}", e.why()));
        let inputs = FORMATS.map(made);
        // (Nothing moves, and the reflections' rays bring nothing: new textures are nought.)
        let nothing = made(DXGI_FORMAT_R16G16B16A16_FLOAT);
        let outputs = outputs_for(&gpu.device, size, false).unwrap_or_else(|e| panic!("{}", e.why()));
        let input = |i: usize| Input { resource: &inputs[i], format: FORMATS[i].0 as u32 };
        let still = Input { resource: &nothing, format: DXGI_FORMAT_R16G16B16A16_FLOAT.0 as u32 };
        let extra = Extra {
            hit: Some(still), hit_size: size, mirror: true, light: Some(still), films: None, glow: Some(input(5)), vectors: Some(still), water: None, water_rays: None, glass: None,
            glass_rays: None, bias: 0.0, haze: None,
        };
        let camera = [
            [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0; 4]],
            [[1.2, 0.0, 0.0, 0.0], [0.0, 1.2, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [0.0; 4]],
        ];
        // (Where a white light of 90 stands in the picture, as sixteen bits have it.)
        let drop_at = std::cell::Cell::new(None::<usize>);
        // How quickly the denoiser is to follow the picture, a pixel each, the paint it is told of, and the light it gets.
        let picture = |n: usize, lit: bool, anew: bool| -> [Vec<f32>; 3] {
            let mut all = sign(n, lit);
            if let Some(at) = drop_at.get() {
                all[4][8 * at..8 * at + 6].copy_from_slice(&[0x55a0_u16; 3].map(u16::to_le_bytes).concat());
            }
            for ((into, format), bytes) in inputs.iter().zip(FORMATS).zip(all) {
                put(&gpu, into, format, &bytes);
            }
            gpu.run(|list| {
                let turns = |there: bool| {
                    let all = [&outputs.albedo, &outputs.normal_roughness, &outputs.specular, &outputs.hit_distance, &outputs.specular_mv, &outputs.colour, &outputs.quick];
                    turn(list, &all.map(|r| uav_turn(r.as_raw(), there)));
                };
                turns(true);
                let depth = Some((&inputs[3], FORMATS[3].0 as u32));
                record(list, &gpu.device, [input(0), input(1), input(2)], &outputs, depth, extra, input(4), None, ROUND as u32, anew, [10000.0, 0.15], true, &camera, None).unwrap();
                turns(false);
            });
            let four = |of| read(&gpu, of, DXGI_FORMAT_R16G16B16A16_FLOAT, 4);
            [read(&gpu, &outputs.quick, DXGI_FORMAT_R16_FLOAT, 1), four(&outputs.albedo), four(&outputs.colour)]
        };
        let ever: Vec<usize> = (0..SIDE * SIDE).filter(|i| (0..ROUND).any(|n| of_a_letter(n, i % SIDE, i / SIDE))).collect();
        let rarely = ever.iter().filter(|&&i| (0..ROUND).filter(|&n| of_a_letter(n, i % SIDE, i / SIDE)).count() < ROUND / 4);
        assert!(ever.len() > 20 && rarely.count() > 5);
        // For a round it gets to know them; from then on nothing changes where they are, whether a picture has them or not.
        let mut last: Option<Vec<f32>> = None;
        // (How red the letters are in all of a picture: 0.09 where one is.)
        let red = |light: &[f32]| ever.iter().map(|&i| light[4 * i]).sum::<f32>();
        let mut reds = Vec::new();
        for n in 0..5 * ROUND / 2 {
            let [quick, paint, light] = picture(n, true, n == 0);
            assert!(quick.iter().chain(&paint).chain(&light).all(|v| v.is_finite()));
            reds.push(red(&light));
            if n > ROUND {
                let follows: Vec<_> = ever.iter().filter(|&&i| quick[i] > -0.99).map(|i| (i % SIDE, i / SIDE, quick[*i])).collect();
                assert!(follows.is_empty(), "picture {n}: the denoiser is to follow the picture at {follows:?}");
            }
            if let Some(last) = last.filter(|_| n > 3 * ROUND / 2) {
                let jumps = ever.iter().flat_map(|&i| 4 * i..4 * i + 3).map(|c| (paint[c] - last[c]).abs()).fold(0.0, f32::max);
                assert!(jumps < 0.01, "picture {n}: what is told of the place jumps by {jumps}");
            }
            assert!(quick[SIDE * SIDE - 1] == 0.0, "nothing glows in the corner");
            last = Some(paint);
        }
        // Each picture has as much of the letters as the others by then, and that is what they have on average.
        let had: Vec<f32> = (0..ROUND).map(|n| red(&sign(n, true)[4].chunks(2).map(|v| half(u16::from_le_bytes([v[0], v[1]]))).collect::<Vec<_>>())).collect();
        let (mean, settled) = (had.iter().sum::<f32>() / ROUND as f32, &reds[2 * ROUND..]);
        let given = settled.iter().sum::<f32>() / settled.len() as f32;
        let spread = |of: &[f32], mean: f32| of.iter().fold(0.0, |most: f32, v| most.max((v / mean - 1.0).abs()));
        println!("red of the letters: {mean} on average and off by {} at the most, given: {given} and {}", spread(&had, mean), spread(settled, given));
        assert!(spread(settled, given) < 0.05 && spread(&had, mean) > 0.5 && (0.7..1.15).contains(&(given / mean)), "{settled:?} of {mean}");
        // A drop of rain in front of a letter that shines a thousand times as bright, in one picture: some pictures later nobody can tell.
        let place = ever.iter().copied().find(|&i| i / SIDE == 17).unwrap();
        drop_at.set(Some(place));
        picture(5 * ROUND / 2, true, false);
        drop_at.set(None);
        let [_, _, light] = picture(5 * ROUND / 2 + 1, true, false);
        println!("behind a drop of 90 the place has {} of red, one letter {}", light[4 * place], 0.09);
        assert!(light[4 * place] < 0.12 && light[4 * place + 1] < 0.12, "{:?}", &light[4 * place..4 * place + 3]);
        (2..8).for_each(|n| drop(picture(5 * ROUND / 2 + n, true, false)));
        // Out: most is let go with the first picture that has a dark letter there, and the last of it a round later. And of another view nothing is
        // remembered from its first picture on.
        let held = |[quick, ..]: &[Vec<f32>; 3]| quick.iter().filter(|&&q| q != 0.0).count();
        let whole = held(&picture(5 * ROUND / 2, true, false));
        let out: Vec<usize> = (0..ROUND + 3).map(|n| held(&picture(5 * ROUND / 2 + 1 + n, false, false))).collect();
        assert!(out[7] < whole / 4 && out[ROUND + 2] == 0, "{out:?} of {whole}");
        let dark = red(&picture(7, false, false)[2]);
        assert!(dark < 0.1 * mean, "{dark} of {mean} is still there");
        picture(0, true, false);
        assert!(picture(1, false, true)[0].iter().all(|&q| q == 0.0));
    }

    #[test]
    fn textures_stay_until_the_card_is_through_and_those_used_last_for_good() {
        let mut kept = Kept::new();
        let there = |kept: &Kept<u32, char>| {
            let mut all: Vec<char> = kept.all.iter().map(|k| k.1).collect();
            all.sort_unstable();
            String::from_iter(all)
        };
        // Two kinds, back to the first, and a third one: what the pictures before it have is there until they are over, though it was made first.
        assert_eq!((kept.keep(1, 'a', 10), kept.keep(2, 'b', 11), kept.of(1, 12), kept.keep(3, 'c', 13)), ('a', 'b', Some('a'), 'c'));
        assert_eq!(there(&kept), "abc");
        assert_eq!((kept.of(3, 11 + THROUGH - 1), there(&kept)), (Some('c'), "abc".into()));
        assert_eq!((kept.of(3, 11 + THROUGH), there(&kept)), (Some('c'), "ac".into()));
        // The one used before it stays, for who goes to and fro; and what was made twice is there once.
        assert_eq!((kept.of(3, 900), there(&kept)), (Some('c'), "ac".into()));
        assert_eq!((kept.keep(1, 'x', 901), kept.of(2, 901), there(&kept)), ('a', None, "ac".into()));
    }

    #[test]
    fn decode_camera_constants_use_world_axes_and_clip_scale() {
        let to_view = [
            [0.0, 0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [12.0, 34.0, 56.0, 1.0],
        ];
        let mut to_clip = [[0.0; 4]; 4];
        to_clip[0][0] = 1.25;
        to_clip[1][1] = 2.5;
        assert_eq!(
            camera_constants(&[to_view, to_clip]).map(f32::from_bits),
            [0.0, -1.0, 0.0, 1.25, 0.0, 0.0, 1.0, 2.5, 1.0, 0.0, 0.0, 0.0],
        );
    }

    #[test]
    fn the_shader_is_told_the_near_plane_first() {
        // (The title's own order with inverted depth, the other one, and an endless far plane.)
        assert_eq!([[10000.0, 0.15], [0.15, 10000.0]].map(near_then_far), [[0.15, 10000.0]; 2]);
        assert_eq!(near_then_far([f32::INFINITY, 0.15]), [0.15, f32::INFINITY]);
    }

    #[test]
    fn a_guide_format_is_viewed_as_it_was_bound() {
        // sRGB albedo is decoded from sRGB; plain formats pass through; a
        // format the texture cannot show is not asked for.
        assert_eq!(view_format(29, true, &[28]), 29);
        assert_eq!(view_format(28, true, &[29]), 29);
        assert_eq!(view_format(28, true, &[]), 28);
        assert_eq!(view_format(28, false, &[29]), 28);
        assert_eq!(view_format(10, false, &[]), 10);
    }

    #[test]
    fn a_scene_says_which_dots_stay() {
        assert_eq!([dots("off"), dots("on"), dots("2.5 80"), dots("4 40 0")], [Some(DOTS), Some([0.0; 3]), Some([2.5, 80.0, 1.0]), Some([4.0, 40.0, 0.0])]);
        assert!(["", "4", "0 40", "4 x", "nan 40", "4 40 2", "4 40 1 1"].iter().all(|v| dots(v).is_none()));
    }

    #[test]
    fn a_scene_says_how_near_a_mirrored_place_is() {
        assert_eq!(["on", "full", "off", "0.5"].map(near_mirrors), [Some(NEAR_MIRRORS), Some(NEAR_MIRRORS), Some(0.0), Some(0.5)]);
        assert!(["", "0", "-1", "nan", "1000", "1 2"].iter().all(|v| near_mirrors(v).is_none()));
        assert_eq!(["on", "walls", "below", "full", "off", "1"].map(calm_mirrors), [Some(0x700), Some(0x500), Some(0x300), Some(0xf00), Some(0), None]);
    }

    #[test]
    fn a_scene_says_what_ray_reconstruction_is_told() {
        let _alone = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(quickness().is_none() && !left_out(!0));
        assert!(try_quickness("-0.5").is_ok() && quickness() == Some(-0.5));
        assert!(["", "2", "nan", "on"].iter().all(|v| try_quickness(v).is_err()) && quickness() == Some(-0.5));
        assert!(try_quickness("off").is_ok() && quickness().is_none());
        assert!(try_inputs("motion, layers").is_ok() && left_out(MOTION) && left_out(LAYERS) && !left_out(DISTANCES | GUIDES));
        assert!(try_inputs("albedo,roughness").is_ok() && not_told() == 0x240 && try_inputs("guides").is_ok() && not_told() == 32);
        assert!(try_inputs("glow").is_ok() && not_told() == 0 && left_out(GLOW));
        assert!(try_inputs("beside").is_ok() && not_told() == 1024 && !left_out(GLOW));
        assert!(try_inputs("mean").is_ok() && not_told() == 2048 && !left_out(GLOW));
        assert!(try_inputs("some").is_err() && try_inputs("all").is_ok() && !left_out(!0));
    }

    #[test]
    fn the_hit_filter_words_are_the_old_renderers() {
        assert_eq!(parse_hit_filter(None), HitFilter::Bilateral3);
        assert_eq!(parse_hit_filter(Some(" Nearest ")), HitFilter::Nearest);
        assert_eq!(parse_hit_filter(Some("legacy")), HitFilter::Legacy);
        assert_eq!(parse_hit_filter(Some("nonsense")), HitFilter::Bilateral3);
    }

    #[test]
    fn character_guides_flag_respects_rollback() {
        assert!(character_guides_for(None));
        assert!(character_guides_for(Some("1")));
        assert!(!character_guides_for(Some("0")));
        assert!(!character_guides_for(Some(" 0 ")));
    }

    #[test]
    fn the_decode_shader_compiles_when_the_platform_compiler_is_there() {
        #[cfg(windows)]
        {
            let of_paths = [Size::Usual, Size::Large, Size::Uhd].map(|s| (paths_source(s), PATHS_ENTRIES[s as usize]));
            for (source, entry) in [(SOURCE, ENTRY), (SOURCE, BLOCKS_ENTRY)].into_iter().chain(of_paths.iter().map(|(s, e)| (&**s, *e))) {
                if let Err(why) = hlsl::compile(source, entry, TARGET) {
                    assert!(why.contains("d3dcompiler_47"), "{entry} failed for another reason: {why}");
                }
            }
        }
    }
}
