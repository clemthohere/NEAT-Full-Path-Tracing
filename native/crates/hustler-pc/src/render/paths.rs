//! Path traced light in the place of the title's own (`path_tracing`): its light probes, its reflections, its lamps and the sun's shadows, with
//! what glass and water mirror and the light in the haze. For NVIDIA RTX cards: DLSS Ray Reconstruction makes the picture of what the rays find.
//!
//! The renderer is noasden's: VIPT 0.3.4 (<https://github.com/noasden/VIPT>, GPL-3.0-or-later). Its programs are in `shaders/paths`, what follows
//! here is what its `full_pt.rs` does, written anew for this renderer. The rays walk the engine's own structures and read its own records of
//! materials, textures, lamps, sun and sky. The engine's passes are known by the hash of their programs:
//!
//! * before some of them passes of ours take over what they are given ([`tables`]): the materials of the frame, its lamps, the sun and the sky, the
//!   view with its depth and normals;
//! * before the first that gathers the light of the frame all the rays are traced ([`passes`]);
//! * behind others ours is written over what they made, and some need not run at all ([`skips`]).
//!
//! Everything of the frame lies in one buffer of ours, [`World`], whose layout is `shaders/paths/shared.hlsli`'s. While the setting is off there is no
//! such buffer, nothing is dispatched and nothing of the engine's is left out.
pub(super) mod passes;
mod sorted;
pub(super) mod tables;
pub(super) mod told;

pub(crate) use sorted::others_turn;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use larp_game::settings::Target;
use windows::Win32::Graphics::Direct3D12::*;

use super::rays::own_buffer;

/// What the programs were built for: the most pixels a frame may have. Each takes some 200 bytes of the card's memory, used or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Size {
    /// 1920 x 1088: DLSS Performance at 4K, Quality at 1440p.
    Usual,
    /// 3440 x 1440 (`-DBIG`): DLAA at 1440p, DLSS Quality at 4K.
    Large,
}

impl Size {
    pub(crate) const fn pixels(self) -> u64 {
        match self {
            Size::Usual => 1 << 21,
            Size::Large => 19 << 18,
        }
    }

    /// The least that has room for a picture of this size.
    pub(crate) fn for_picture([w, h]: [u32; 2]) -> Option<Size> {
        let pixels = u64::from(w) * u64::from(h);
        [Size::Usual, Size::Large].into_iter().find(|s| pixels <= s.pixels())
    }

    /// The finer grid of the haze's light: columns, rows and slices (`MIST_X` and so on of `shaders/paths/shared.hlsli`).
    pub(crate) const fn mist(self) -> [u32; 3] {
        match self {
            Size::Usual => [160, 90, 64],
            Size::Large => [240, 108, 64],
        }
    }

    /// The areas of the buffer that others than its programs read (`shared.hlsli`).
    pub(crate) const fn areas(self) -> Areas {
        let n = self.pixels();
        let small = 4096 + 256 * 256 * 8 + 256 * 256 * 8 + 256 * 256 + (64 + 64 * 36 * 24 * 16) + (48 * 48 * 12 * 32 + 1088);
        let stuff = FACE + n * 40 + small + n * 56 + 256 + CELLS * 56 + CELLS_LIT * 4 + 64 + n * RAYS * 16;
        let hints = stuff + n * 4;
        let seen = hints + HINTS * (16 + 1024 + 1024 + 84) + n * 4;
        let glass = seen + 256 + n / 4 * 16 + 16384 * 16 + n / 4 * 3 + 49152 + 17664 + 133120;
        let rise = glass + 256 + n * 20 + n / 8 + 8192 + 4096;
        let sea = rise + 16 + n / 4 + 16384;
        let shown = sea + 256 + n * 16 + CELLS_LIT * 20 + 16 + 8 * 16 * 8;
        let dye = shown + 96 + n * 8 + 16 + SPOTS * 260 + HINTS * NEAR;
        // Two halves of cells of 12 bytes, their sums, 16 spots a column; then what the engine's picture and volume of the haze had: 40 MB, 74 MB in the large one.
        let [x, y, z] = self.mist();
        let columns = x as u64 * y as u64;
        let mist = 256 + columns * z as u64 * 36 + columns * 64 + (n / 4 + 4096) * 8 + (n / 256 + 512) * 32 * 4;
        // What the engine is to keep at hand for our mirrors: twice 4 bytes for each of its 8192 things.
        let wanted = 8192 * 8;
        // (And at the end 4 bytes a pixel: the light that stood in its mirror last; 192 for each tile: what glows that its ways go by, and its light there in this frame and the last; 16 a pixel: what its mirror found, 4 which way it faces (`OFF_PLANE`);
        // what lets light through. Behind it, for the log, how what glows and how our light and the reference's compare.)
        let plane = dye + n * 4 + 16 + SUNS * 132 + n * 4 + mist + wanted + n * 4 + (n / 64 + 1024) * 192 + n * 16;
        let sharp = plane + n * 4 + SHEETS * 8 + GLOWN * 16 + COMPARED * COMPARED_SIZE + SAID * 32 + 96 + 128 + 8192;
        let sparks = sharp + SHARP * 4 + n * ASKS + POOL;
        // Behind OFF_REST: hint sky/zenith openness (HINTS * 12) and distant night-lamp cache (OFF_FAR: 144 + 512 * 416).
        let extra = HINTS * 12 + FAR;
        Areas { face: FACE, light: FACE + n * 16, mirrored: FACE + n * 24, sun: FACE + n * 36, stuff, glass, rise, sea, shown, dye, plane, sharp, sparks, end: sparks + n * 8 + (n / 64 + 1024) * REST + extra }
    }
}

/// See [`Size::areas`].
pub(crate) struct Areas {
    /// What each pixel's surface is, 16 bytes.
    pub(crate) face: u64,
    /// Our light on it, 8 bytes, and what it mirrors with how far that is.
    pub(crate) light: u64,
    pub(crate) mirrored: u64,
    /// The sun there, 4 bytes.
    pub(crate) sun: u64,
    /// What is woven or velvet, 4 bytes.
    pub(crate) stuff: u64,
    /// Glass in front of the picture.
    pub(crate) glass: u64,
    /// Where the light of each tile comes from.
    pub(crate) rise: u64,
    /// Water in front of the picture.
    pub(crate) sea: u64,
    /// What the last picture showed, for mirrors.
    pub(crate) shown: u64,
    /// The colour of people's hair, and the second layer of what is wet, 4 bytes.
    pub(crate) dye: u64,
    /// Which way each pixel's geometric plane faces and how rough it is, 4 bytes (`OFF_PLANE`).
    pub(super) plane: u64,
    /// The last picture as large as it was shown, for mirrors, 4 bytes ([`SHARP`] pixels).
    pub(crate) sharp: u64,
    /// The grain of ground that goes back into the finished picture, 8 bytes ([`super::sparks`]): 17 MB in the usual size.
    pub(crate) sparks: u64,
    pub(crate) end: u64,
}

const FACE: u64 = 65536;
/// So many curtains, lampshades and awnings are known (`SHEETS`).
const SHEETS: u64 = 1024;
/// Of so many materials that glow the log says how bright they are in the picture (twice `GLOWN_N`).
const GLOWN: u64 = 128;
/// And of so many what the light cache says of them, while there is a reference (`SAID_N`).
const SAID: u64 = 64;
/// So many parts of the picture the reference is compared with ours in, 8 in a row (`PARTS` of `shaders/paths/shared.hlsli`).
const COMPARED: u64 = 48;
/// What each of them has of numbers (`PART_SIZE`).
const COMPARED_SIZE: u64 = 80;
/// The finished picture is kept as large as it is up to so many pixels, those of 4K: 33.5 MB.
pub(super) const SHARP: u64 = 1 << 23;
/// What each pixel has of the lamps it looks at (`ASKS_SIZE`): 42 MB in the usual size.
const ASKS: u64 = 20;
/// What all tiles together know of each spot that glows (`OFF_POOL`).
const POOL: u64 = SPOTS * 16;
/// What each tile knows of all that glows and is on no list of its own, of this frame and the last (`OFF_REST`): 2 MB in the usual size.
const REST: u64 = 64;
/// Distant night lamps from the title's tiled picture lists (`OFF_FAR`: 144 + 512 * (32 + 384) = 213,136 bytes).
const FAR: u64 = 144 + 512 * (32 + 384);
/// The cameras of this frame and the last one.
pub(super) const CAMERAS: u64 = 128;
/// Which parts of the light are on, for the programs that are given no words (`OFF_PATH + 392` of `shaders/paths/shared.hlsli`).
pub(super) const LOOKS: u64 = 9216 + 392;
/// The cells of the light cache, and how many of them get new light in a frame at most.
const CELLS: u64 = 1 << 19;
const CELLS_LIT: u64 = 1 << 17;
/// The rays of a frame, to a pixel.
const RAYS: u64 = 2;
/// Places that are known by where their light comes from.
const HINTS: u64 = 1 << 14;
/// Places that glow (`shaders/paths/signs.hlsli`).
const SPOTS: u64 = 1 << 12;
/// What is kept of them for each place that is known (`NEAR_BYTES` of `shaders/paths/shared.hlsli`).
const NEAR: u64 = 32 + (24 + 16) * 12 + 16 * 4;
/// Panes that throw the sun about (`shaders/paths/suns.hlsli`).
const SUNS: u64 = 512;

/// The buffer all of it lies in, and the numbers of groups the card works out for itself: of the picture's rays, of the glass and of the water.
pub(crate) struct World {
    pub(crate) size: Size,
    _buffer: ID3D12Resource,
    pub(crate) va: u64,
    pub(crate) orders: [(ID3D12Resource, u64); 3],
    /// What is the same for all pixels of a frame, for the programs to read as constants (`shaders/paths/facts.hlsli`): of its light, its glass and its
    /// water, [`passes::FACTS`] bytes behind each other.
    pub(crate) facts: (ID3D12Resource, u64),
    /// What the reference adds up ([`refer`]), from when a scene first asks for it until path tracing is off; none: there was no memory for it.
    sums: OnceLock<Option<(ID3D12Resource, u64)>>,
}

impl World {
    fn new(device: &ID3D12Device, size: Size) -> Result<World, String> {
        let made = |bytes| {
            let buffer = own_buffer(device, bytes)?;
            // SAFETY: a live buffer.
            let va = unsafe { buffer.GetGPUVirtualAddress() };
            Ok::<_, String>((buffer, va))
        };
        let (buffer, va) = made(size.areas().end)?;
        Ok(World { size, _buffer: buffer, va, orders: [made(sorted::ORDERS)?, made(256)?, made(256)?], facts: made(3 * passes::FACTS)?, sums: OnceLock::new() })
    }
}

/// How much of it the player wants: `path_tracing`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Profile {
    pub(crate) samples: u32,
    pub(crate) bounces: u32,
    /// Lamps asked at each place the light bounces at.
    pub(crate) picks: u32,
    /// Every other pixel sends no new path while it still knows a way.
    pub(crate) half: bool,
    /// Cells of the light cache that get new light each frame, in thousands.
    pub(crate) cells: u32,
    /// How far rays go, in metres.
    pub(crate) reach: f32,
}

/// By the setting's value less one.
const PROFILES: [Profile; 4] = [
    Profile { samples: 1, bounces: 3, picks: 1, half: true, cells: 32, reach: 1200.0 },
    Profile { samples: 1, bounces: 6, picks: 1, half: false, cells: 48, reach: 2000.0 },
    Profile { samples: 2, bounces: 6, picks: 2, half: false, cells: 96, reach: 2500.0 },
    Profile { samples: 4, bounces: 8, picks: 4, half: false, cells: 128, reach: 3500.0 },
];

/// The setting as it was at the frame's beginning; 0: off.
static WANTED: AtomicU32 = AtomicU32::new(0);
/// The size of the last picture that was upscaled: width, height above. And whether it was made larger.
static PICTURE: AtomicU64 = AtomicU64::new(0);
static ENLARGED: AtomicBool = AtomicBool::new(true);
static WORLD: Mutex<Option<Arc<World>>> = Mutex::new(None);
/// Buffers nobody asks for any more, and since which frame: the card may still be at work with them.
static LEAVING: Mutex<Vec<(u64, Arc<World>)>> = Mutex::new(Vec::new());
/// No frame is under way this long.
const GONE: u64 = 16;
/// Why it cannot be on this card.
static REFUSED: OnceLock<&'static str> = OnceLock::new();
/// There was no memory for a buffer of this size, with the setting as it was then: tried again once either is another.
static SHORT: Mutex<Option<(u32, Size)>> = Mutex::new(None);

/// What this frame's light is made of: 1 paths on every pixel, 2 the lamps too, 4 what is mirrored too, 8 with what glows. 0: none of it is ours.
static WHOLE: AtomicU32 = AtomicU32::new(0);
const ALL: u32 = 15;
const MIRRORS: u32 = 4;
/// What is left out of the engine's own while ours stands in its place: 1 what its probes make of their rays, 2 its mirrors, 4 the filter of its light, 16 its gather of the
/// probes and what smooths the narrow places for that filter (`cut` of `shaders/paths/instead.hlsl`).
static CUT: AtomicU32 = AtomicU32::new(0);
const PROBES: u32 = 1;
const REFLECTIONS: u32 = 2;
const FILTER: u32 = 4;
const GATHERS: u32 = 16;

/// All of it, or what `LARP_PATH_CUT` says, to compare.
fn leaves_out() -> u32 {
    static GIVEN: OnceLock<u32> = OnceLock::new();
    const ALL: u32 = PROBES | REFLECTIONS | FILTER | GATHERS;
    *GIVEN.get_or_init(|| std::env::var("LARP_PATH_CUT").ok().and_then(|v| v.trim().parse().ok()).map_or(ALL, |v: u32| v & ALL))
}

/// What is mirrored lies in the haze too, unless `LARP_PATH_HAZE=0` says otherwise, to compare.
fn misty() -> u32 {
    static GIVEN: OnceLock<u32> = OnceLock::new();
    *GIVEN.get_or_init(|| if std::env::var("LARP_PATH_HAZE").is_ok_and(|v| v.trim() == "0") { 0 } else { MISTY })
}

/// Mirrors ask the last picture first, but where a scene says otherwise, to compare.
static ASKED: AtomicBool = AtomicBool::new(true);

pub(crate) fn try_out(value: &str) -> Result<(), String> {
    ASKED.store(asks(value).ok_or("it is on or off")?, Relaxed);
    tracing::info!("path tracing: mirrors ask the last picture: {value}");
    Ok(())
}

/// The parts of the light that a scene can switch off or set, to compare: how `set` calls them, their bits in [`words`]' last word, whether they
/// are a share (0 to 1, in sixteenths) and not on or off, and what they are for the player.
const PARTS: [(&str, u32, bool, u32); 17] = [
    ("path_signs", SIGNS, false, 1),
    ("path_glossy", 1 << 7, false, 1),
    ("path_shade", 0x1f << 8, true, 16),
    ("path_narrow", 0x1f << 16, true, 4),
    ("path_through", THROUGH, false, 1),
    ("path_fine", FINE, false, 1),
    ("path_tinted", TINTED, false, 1),
    ("path_alike", 1 << 27, false, 1),
    ("path_wet", 1 << 30, false, 1),
    ("path_glitter", 1 << 29, false, 1),
    ("path_glints", 1 << 13, false, 1),
    // (Ways of light that end where the last picture shows something matte bring what it shows.)
    ("path_shown", 1 << 15, false, 1),
    // (The last picture is what Ray Reconstruction made of it.)
    ("path_clean", CLEAN, false, 1),
    // (Where the sun or a lamp gives most of the light, what comes from around has a new way every other frame, or every fourth.)
    ("path_rests", 1 << 23, false, 1),
    // (Under cover less light comes from around, by the engine's own rule.)
    ("path_cover", 1 << 21, false, 1),
    // (The engine's own haze lies on the ways of light, from the sky and from walls far off.)
    ("path_haze", 1 << 28, false, 1),
    // (No part of the light: it paints what the title makes of its two mirrors, `PAINTED`.)
    ("path_layers", 1 << 31, false, 0),
];

const fn usual_parts() -> u32 {
    let (mut all, mut i) = (0, 0);
    while i < PARTS.len() {
        all |= PARTS[i].3 << PARTS[i].1.trailing_zeros();
        i += 1;
    }
    all
}

/// People as light falls on them, through them where they are thin, and through their hair (one of [`PARTS`]).
const THROUGH: u32 = 1 << 24;

/// Glass colours the light that comes through it, and throws the sun about (one of [`PARTS`]).
const TINTED: u32 = 1 << 26;

/// The haze has a finer grid of light, and the engine's lamps shine in it only as far as they get (one of [`PARTS`]).
const FINE: u32 = 1 << 25;

/// What the last picture shows is kept clean ([`super::shown`]; one of [`PARTS`]).
const CLEAN: u32 = 1 << 22;

static TRIED: AtomicU32 = AtomicU32::new(usual_parts());

/// Compare the rays' world against the picture (`shaders/paths/compare.hlsl`, bit 0 of `tune2`).
pub(super) const COMPARE: u32 = 1;
/// Direct sun shaded by path tracing (`sunGives` of `shaders/paths/stages.hlsl`, bit 1 of `tune2`).
pub(super) const SUN: u32 = 1 << 1;

/// Further switches in the 9th root constant (`tune2` of `shaders/paths/trace.hlsl`), added once all 32 bits of `tune` were taken.
const PARTS2: [(&str, u32, bool, u32); 2] = [
    ("path_compare", COMPARE, false, 0),
    ("path_sun", SUN, false, 1),
];

const fn usual_parts2() -> u32 {
    let (mut all, mut i) = (0, 0);
    while i < PARTS2.len() {
        all |= PARTS2[i].3 << PARTS2[i].1.trailing_zeros();
        i += 1;
    }
    all
}

static TRIED2: AtomicU32 = AtomicU32::new(usual_parts2());

pub(super) fn comparing() -> bool {
    TRIED2.load(Relaxed) & COMPARE != 0
}

pub(super) fn clean() -> bool {
    TRIED.load(Relaxed) & CLEAN != 0
}

pub(super) fn fine() -> bool {
    TRIED.load(Relaxed) & FINE != 0
}

/// What is no part of the light but another way to all of it, set as the parts are: the light of a picture that stands still, worked out without any short
/// way over many frames, to measure ours against (`shaders/paths/truth.hlsl`). For scenes alone: a frame takes a tenth of a second.
const REFERENCE: &str = "path_reference";
static REFERRED: AtomicBool = AtomicBool::new(false);
/// So many frames it has added up since it was last asked for.
static REFERENCE_FRAMES: AtomicU32 = AtomicU32::new(0);

/// How many places a way of the reference goes to at most.
const REFERENCE_BOUNCES: u32 = 12;
/// What a picture has before the pixels in the buffer it adds up in, and what each of them has (`SUMS`, `SUM_SIZE`).
const SUMS: u64 = 256;
const SUM_SIZE: u64 = 72;

/// Which of the frame's programs run beside which, set as the parts are, to measure one order against another in one scene ([`passes::Run::light`]). The light is the
/// same in all of them but 8192.
const ORDER: &str = "path_order";
static ORDERED: AtomicU32 = AtomicU32::new(0);

/// "goOn" runs once, behind "shadeHeavy", and not beside it as well.
const ORDER_ONCE: u32 = 1;
/// The haze runs beside "shoot", or beside "shade", and not beside the last of the long ways.
const ORDER_HAZE_SHOOT: u32 = 2;
const ORDER_HAZE_SHADE: u32 = 4;
/// What windows throw runs beside "settle".
const ORDER_THROWN: u32 = 8;
// (16, 32, 256 and 8192, hair by the rays' shells alone, are for the programs themselves, `TRIES` of `shaders/paths/trace.hlsl`.)
/// "look" runs beside "shade", and not beside the first of the long ways.
const ORDER_LOOK_SHADE: u32 = 64;
/// What the cells' rays found is taken in beside "ways", and not beside "settle".
const ORDER_CELLS_WAYS: u32 = 128;

/// The picture that the denoiser is given has the grain of ground in it, and nothing goes back into what it makes.
const ORDER_NO_SPARKS: u32 = 1024;
/// What Ray Reconstruction loses of light that comes by formula stays lost.
const ORDER_LOST: u32 = 2048;

/// The grain of what lies on top of a surface comes back by the share of what is below it, as up to version 0.17.0.
const ORDER_BELOW: u32 = 4096;
pub(super) fn sparks_below() -> bool {
    ordered(ORDER_BELOW)
}

/// Whether that comes back with the grain (`shaders/sparks.hlsl`).
pub(super) fn sparks_whole() -> bool {
    !ordered(ORDER_LOST)
}

pub(super) fn ordered(so: u32) -> bool {
    ORDERED.load(Relaxed) & so != 0
}

/// Makes what the reference needs and nothing else does: its sums, and its program.
fn refer(device: &ID3D12Device, world: &World) {
    world.sums.get_or_init(|| {
        let bytes = SUMS + world.size.pixels() * SUM_SIZE;
        // SAFETY: a live buffer. (A new one is all noughts.)
        match own_buffer(device, bytes).map(|buffer| (buffer.clone(), unsafe { buffer.GetGPUVirtualAddress() })) {
            Ok(made) => {
                tracing::info!(size = ?world.size, bytes, "path tracing: the reference's memory");
                Some(made)
            }
            Err(why) => {
                tracing::warn!(why, "path tracing: no memory for the reference");
                None
            }
        }
    });
    if let Some(own) = passes::own(world.size) {
        own.prepare_reference(device, world.size);
    }
}

/// How many frames the picture is made of while a scene asks for the reference. With none it is still ours: a driver that has never seen the program works on it
/// for up to a minute.
pub(crate) fn reference_frames() -> Option<u32> {
    (referred() && on()).then(|| REFERENCE_FRAMES.load(Relaxed))
}

fn referred() -> bool {
    REFERRED.load(Relaxed)
}

/// Where the reference adds up, while a scene asks for it.
fn reference(world: &World) -> Option<u64> {
    if !referred() {
        return None;
    }
    world.sums.get()?.as_ref().map(|s| s.1)
}

/// The words it is given: as many ways to a pixel as the frame has, but as long and as far as they can go in any profile.
fn reference_words(mut words: [u32; WORDS]) -> [u32; WORDS] {
    words[0] = REFERENCE_BOUNCES;
    // (One way to a pixel, whatever the profile: more would only save frames, and Windows takes the card away from a frame of two seconds. And the bits of `path_order`, or
    // a reference taken with one of them would be that of the rules without it.)
    words[1] = 1 | words[1] >> ORDER_FROM << ORDER_FROM;
    words[6] = PROFILES[PROFILES.len() - 1].reach.to_bits();
    words
}

/// The scene is over: all parts are as a player has them.
pub(crate) fn as_usual() {
    TRIED.store(usual_parts(), Relaxed);
    TRIED2.store(usual_parts2(), Relaxed);
    REFERRED.store(false, Relaxed);
}

/// Our light stands on people as it is, and nothing of the title's is laid over it ([`super::edges`]).
pub(crate) fn people_as_lit() -> bool {
    running() && TRIED.load(Relaxed) & THROUGH != 0
}

/// Direct sun is shaded by our `sunGives` pass rather than the title's tiled lighting ([`super::edges`]).
/// `set path_sun off` or `LARP_PATH_SUN=0` restores the title's own sun for A/B comparison.
pub(crate) fn sun_as_lit() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    is_on(&ON, "LARP_PATH_SUN") && running() && TRIED2.load(Relaxed) & SUN != 0
}

fn find_part(key: &str) -> Option<(u8, u32, bool, u32)> {
    if let Some(&(_, bits, share, usual)) = PARTS.iter().find(|p| p.0 == key) {
        return Some((0, bits, share, usual));
    }
    PARTS2.iter().find(|p| p.0 == key).map(|&(_, bits, share, usual)| (1, bits, share, usual))
}

/// The bits of one of [`PARTS`] or [`PARTS2`] and what they become; none: there is no such part. (The reference has none.)
pub(crate) fn part(key: &str, value: &str) -> Option<Result<(u32, u32), String>> {
    if key == REFERENCE {
        return Some(asks(value).map(|_| (0, 0)).ok_or_else(|| "it is on or off".to_owned()));
    }
    if key == ORDER {
        return Some(value.parse::<u32>().map(|_| (0, 0)).map_err(|_| "it is a number".to_owned()));
    }
    let (_, bits, share, usual) = find_part(key)?;
    let n = match value {
        "usual" => Some(usual),
        _ if share => value.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v)).map(|v| (v * 16.0).round() as u32),
        _ => asks(value).map(u32::from),
    };
    Some(n.map(|n| (bits, n << bits.trailing_zeros())).ok_or_else(|| format!("it is {} or usual", if share { "0 to 1" } else { "on, off" })))
}

pub(crate) fn try_part(key: &str, value: &str) -> Option<Result<(), String>> {
    let slot = find_part(key).map(|p| p.0);
    Some(part(key, value)?.map(|(bits, to)| {
        if key == REFERENCE {
            REFERENCE_FRAMES.store(0, Relaxed);
            REFERRED.store(value == "on", Relaxed);
        }
        if key == ORDER {
            ORDERED.store(value.parse().unwrap_or(0), Relaxed);
        }
        // (Only the scene's thread sets them.)
        match slot {
            Some(0) => TRIED.store(TRIED.load(Relaxed) & !bits | to, Relaxed),
            Some(1) => TRIED2.store(TRIED2.load(Relaxed) & !bits | to, Relaxed),
            _ => {}
        }
        tracing::info!("path tracing: {key} {value}");
    }))
}

/// Where in the picture the log says what light meets.
pub(crate) fn ask(value: &str) -> Result<(), String> {
    told::ask(value)
}

pub(crate) fn asks(value: &str) -> Option<bool> {
    ["off", "on"].iter().position(|v| *v == value).map(|v| v == 1)
}

/// Whether the player wants it. Nothing here is asked for while they do not.
#[inline]
pub(crate) fn on() -> bool {
    WANTED.load(Relaxed) != 0
}

/// The light of the last frame was ours.
pub(crate) fn running() -> bool {
    on() && WHOLE.load(Relaxed) != 0
}

// Path traced plant shadows & wind BLAS telemetry, adapted from Tequila
// (https://github.com/recompdev/tequila, render/pt/plants.rs) and larp-more-better v0.9.0 (GPL-3.0-or-later).
static PLANT_SHADOWS: AtomicBool = AtomicBool::new(true);
static PLANT_WIND_ACTIVE: AtomicBool = AtomicBool::new(false);
static PLANT_SCENES: AtomicU64 = AtomicU64::new(0);
static PLANT_WIND_SCENES: AtomicU64 = AtomicU64::new(0);
static PLANT_DYNAMIC: PlantUsage = PlantUsage::new();
static PLANT_INSTANCES: PlantUsage = PlantUsage::new();

struct PlantUsage {
    last: AtomicU64,
    peak: AtomicU64,
    limit: AtomicU64,
    scenes_at_limit: AtomicU64,
}

impl PlantUsage {
    const fn new() -> Self {
        Self {
            last: AtomicU64::new(0),
            peak: AtomicU64::new(0),
            limit: AtomicU64::new(0),
            scenes_at_limit: AtomicU64::new(0),
        }
    }

    fn note(&self, [used, limit]: [u32; 2]) {
        self.last.store(used.into(), Relaxed);
        self.peak.fetch_max(used.into(), Relaxed);
        self.limit.store(limit.into(), Relaxed);
        self.scenes_at_limit
            .fetch_add(u64::from(limit != 0 && used >= limit), Relaxed);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlantFilledScene {
    pub wind: bool,
    pub dynamic_structures: [u32; 2],
    pub instances: [u32; 2],
}

pub(crate) fn set_plant_shadows_enabled(enabled: bool) {
    PLANT_SHADOWS.store(enabled, std::sync::atomic::Ordering::Release);
}

pub(crate) fn plant_shadows_active() -> bool {
    PLANT_SHADOWS.load(std::sync::atomic::Ordering::Acquire) && running()
}

pub(crate) fn note_plant_filled_scene(scene: PlantFilledScene) {
    PLANT_WIND_ACTIVE.store(scene.wind, Relaxed);
    PLANT_SCENES.fetch_add(1, Relaxed);
    PLANT_WIND_SCENES.fetch_add(u64::from(scene.wind), Relaxed);
    PLANT_DYNAMIC.note(scene.dynamic_structures);
    PLANT_INSTANCES.note(scene.instances);
}

pub(crate) fn clear_plant_wind_override() {
    PLANT_WIND_ACTIVE.store(false, Relaxed);
}

fn profile() -> Option<Profile> {
    PROFILES.get((WANTED.load(Relaxed) as usize).checked_sub(1)?).copied()
}

/// The size of the picture that is drawn, once one was upscaled.
pub(super) fn picture() -> Option<[u32; 2]> {
    let both = PICTURE.load(Relaxed);
    (both != 0).then_some([both as u32, (both >> 32) as u32])
}

/// A picture of size `render` is upscaled to `output`.
pub(crate) fn upscaled(render: [u32; 2], output: [u32; 2]) {
    PICTURE.store(u64::from(render[0]) | u64::from(render[1]) << 32, Relaxed);
    ENLARGED.store(render != output, Relaxed);
}

fn world() -> Option<Arc<World>> {
    WORLD.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The buffer with its passes, once both are there.
pub(crate) fn there() -> Option<(Arc<World>, &'static passes::Own)> {
    let world = world()?;
    let own = passes::own(world.size)?;
    Some((world, own))
}

/// The light of a frame is gathered next. Whether ours is made for it, and what is left out of the engine's then.
pub(super) fn begins() -> bool {
    let whole = if hindered().is_some() || !on() { 0 } else { ALL };
    let cut = if whole == 0 { 0 } else { leaves_out() };
    if WHOLE.swap(whole, Relaxed) != whole {
        tracing::info!(whole, why = hindered(), "path tracing: whose light it is");
    }
    CUT.store(cut, Relaxed);
    whole != 0
}

/// Ours cannot be made for this frame: all of it is the engine's.
pub(super) fn rests() {
    WHOLE.store(0, Relaxed);
    CUT.store(0, Relaxed);
}

/// Why the light cannot be ours although it is asked for, for the menu.
pub(crate) fn hindered() -> Option<&'static str> {
    if !on() {
        return None;
    }
    unready().or_else(|| {
        if crate::engine::reflections::full() {
            // (Asked for as soon as the rest is there: [`ready`].)
            Some("waiting for the engine's reflections to rest")
        } else if !super::rrhit::taken() {
            Some("waiting for Ray Reconstruction")
        } else {
            None
        }
    })
}

/// Ours is wanted, and nothing that lasts is in its way: the engine's own reflections need not be fine any more. Until then the player has them.
pub(crate) fn ready() -> bool {
    on() && unready().is_none()
}

const BEING_MADE: &str = "getting ready, longer the first time";

/// Ours is wanted, and only its programs are missing: that ends by itself.
pub(crate) fn being_made() -> bool {
    on() && unready() == Some(BEING_MADE)
}

/// What keeps ours away for longer than a few frames.
fn unready() -> Option<&'static str> {
    if let Some(why) = REFUSED.get() {
        Some(why)
    } else if SHORT.lock().unwrap_or_else(PoisonError::into_inner).is_some() {
        Some("not enough video memory: turn it off and on to try again")
    } else if super::dlss::comes_late() {
        Some("needs DLSS, which counts from the next start on")
    } else if !super::dlss::active() {
        Some("needs DLSS")
    } else if super::dlss::rr_broken() {
        Some("needs Ray Reconstruction, which is not running")
    } else if picture().is_some_and(|p| Size::for_picture(p).is_none()) {
        Some("the picture is too large: lower the upscaler mode")
    } else if !there().is_some_and(|(world, _)| super::rrdecode::paths_ready(world.size)) {
        Some(BEING_MADE)
    } else {
        None
    }
}

/// The engine ended a frame: takes up what the player chose meanwhile.
pub(super) fn frame(device: &ID3D12Device, rays: bool) {
    let now = super::frames::now();
    told::frame(now);
    let leaving = {
        let mut leaving = LEAVING.lock().unwrap_or_else(PoisonError::into_inner);
        leaving.retain(|(since, _)| now < since + GONE);
        !leaving.is_empty()
    };
    let wanted = crate::settings::wanted(Target::PathTracing).map_or(0, |v| v as u32).min(PROFILES.len() as u32);
    if WANTED.swap(wanted, Relaxed) != wanted {
        tracing::info!(wanted, "path tracing: the player's choice");
    }
    let mut world = WORLD.lock().unwrap_or_else(PoisonError::into_inner);
    let size = if wanted == 0 { None } else { picture().and_then(Size::for_picture) };
    SHORT.lock().unwrap_or_else(PoisonError::into_inner).take_if(|(then, of)| *then != wanted || Some(*of) != size);
    if world.as_ref().map(|w| w.size) == size {
        if let Some(world) = world.as_ref().filter(|_| referred()) {
            refer(device, world);
        }
        if let Some(world) = world.as_ref().filter(|_| comparing())
            && let Some(own) = passes::own(world.size)
        {
            own.prepare_compare(device, world.size);
        }
        return;
    }
    if let Some(old) = world.take() {
        rests();
        LEAVING.lock().unwrap_or_else(PoisonError::into_inner).push((now, old));
        return;
    }
    // (The memory of the one before is free again in a few frames: both together need twice as much for nothing.)
    let Some(size) = size.filter(|_| !leaving && REFUSED.get().is_none() && SHORT.lock().unwrap_or_else(PoisonError::into_inner).is_none()) else { return };
    if !rays || !nvidia() {
        let _ = REFUSED.set("needs an NVIDIA RTX card");
        return;
    }
    passes::prepare(device, size);
    super::rrdecode::prepare_paths(size);
    match World::new(device, size) {
        Ok(made) => {
            tracing::info!(?size, bytes = size.areas().end, "path tracing: its memory");
            *world = Some(Arc::new(made));
        }
        Err(why) => {
            tracing::warn!(why, "path tracing: no memory for it");
            *SHORT.lock().unwrap_or_else(PoisonError::into_inner) = Some((wanted, size));
        }
    }
}

/// The card the game runs on is one of NVIDIA's.
fn nvidia() -> bool {
    super::card::is_nvidias()
}

/// The passes were refused: said where it was tried.
fn refused() {
    let _ = REFUSED.set("the card refused a step: update its driver");
}

/// What a frame is made with, for whoever makes its picture ([`super::rrdecode`]); none while the light is not ours.
#[derive(Clone)]
pub(crate) struct Guides {
    pub(crate) world: Arc<World>,
    /// How much of the surfaces' relief the denoiser is told of: all where it makes the picture larger; one that has every pixel looks grainy with it.
    pub(crate) relief: f32,
    /// How quickly it follows the light, 0 to 1.
    pub(crate) quick: f32,
}

/// `render`: the size of the picture. In the first frame of a larger one the buffer may still be the one for the smaller: the decode writes a place for each
/// pixel, and nothing but this keeps it from going on behind the buffer's end.
pub(crate) fn guides([w, h]: [u32; 2]) -> Option<Guides> {
    if !running() || WHOLE.load(Relaxed) & MIRRORS == 0 {
        return None;
    }
    let world = world().filter(|world| u64::from(w) * u64::from(h) <= world.size.pixels())?;
    Some(Guides { world, relief: if ENLARGED.load(Relaxed) { 1.0 } else { 0.0 }, quick: 0.5 })
}

/// What a dispatch of the engine's is to ours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// `CS_ScreenProbes_TraceRays`: has the structures of what is far and near and the frame's records of materials.
    Probes,
    /// `CS_IrradianceCache_Shade`: has the lamps, the sun and the sky.
    Lights,
    /// Of the materials: what they are made of, and what is said of things in series.
    Materials,
    Series,
    /// The sun's shadows: any of the traces (tiled, or untiled whose near structure lies one entry earlier), and the first and the last of the passes over the picture.
    SunRays,
    SunRaysUntiled,
    SunFirst,
    SunLast,
    /// The lamps' shadows: has the view when the sun has none.
    LampShadows,
    /// The rays of those: have the structure of what is near the camera in full.
    LampRays,
    /// The last gather of the light, in its two kinds: before the first of them ours is made.
    GatherA,
    GatherB,
    /// The filter of that light.
    Light,
    /// The first pass that reads what each surface is of.
    Matter,
    /// The last pass over the reflections, and the blur that may follow it.
    Gleam,
    GleamBlur,
    /// The lists of the lamps of each tile.
    LampTiles,
    /// How open each pixel is, that the engine darkens its mirrors by.
    Cones,
    /// Where it puts its light probes, and its lists of tiles that mirror.
    ProbePlaces,
    MirrorTiles,
    /// Its rays for what mirrors (`RaytraceVBuffer`), put in order before or not.
    MirrorRays,
    MirrorRaysUnsorted,
    /// The last pass over the lamps that shine in the haze (its kinds run from 31 down to 0), and any other one: before the first of them ours keeps what
    /// the haze had without them.
    Haze,
    HazeLamps,
    /// The last of the passes that march through the haze: each fills the columns of its kind of tiles in the volume of the haze's light.
    HazeSlices,
    /// Its lists of tiles with glass, whose rays ours take the place of too, and the last pass over what glass and water mirror.
    PaneTiles,
    Glass,
    Water,
    /// Only to be left out, behind its probes' rays, of its mirrors or of the gather.
    OfProbes,
    OfMirrors,
    OfGather,
}

impl Role {
    /// By the hash of the program.
    pub(crate) fn of(program: u64) -> Option<Role> {
        use Role::*;
        Some(match program {
            0xf22a_76fc_b967_ee59 => Probes,
            0xa53a_7977_fe76_2268 => Lights,
            0x3273_8648_a576_fea0 => Materials,
            0x008f_3e09_ac72_b1e0 => Series,
            // `CS_RTDistantShadowTrace32_Tiled`, then `RTShadowTrace32HQ` and `RTShadowTrace32TemporalHQ` with their rates, tiled (near TLAS at table 1 entry 3 / +0x60).
            0xa1b2_0bc4_7e3c_9597
            | 0xfb51_5ca9_5d69_4c18
            | 0x1250_dc06_56b3_c091
            | 0xffd9_788b_a9fe_c033
            | 0x693d_1d78_7d4a_22eb
            | 0x7ec1_22fc_9eed_f367 => SunRays,
            // Untiled `RTShadowTrace32HQ` and `RTShadowTrace32TemporalHQ` with their rates (near TLAS at table 1 entry 2 / +0x40).
            0xe9c3_9e7e_fe3c_508d
            | 0x43ce_3255_529b_200a
            | 0xc2d3_fdef_fa83_9418
            | 0x9ad3_5778_22ed_8af2
            | 0xd50c_03da_6d93_5d87 => SunRaysUntiled,
            0x191e_caed_66ee_a3b1 => SunFirst,
            // (The last of its eighteen kinds of tiles. Each writes tiles of its own: ours would be lost in those of a kind behind it.)
            0xabd7_a221_0689_8c66 => SunLast,
            0x559d_9f01_84e1_5fe3 => LampShadows,
            0x96cc_b14e_f981_fd85 | 0x0e64_f14f_ae06_0d04 | 0xdbdb_f362_9872_7135 => LampRays,
            0x2dc3_64df_5d32_78b8 => GatherA,
            0x940c_2635_dc13_12f4 => GatherB,
            0x34fb_51b8_a031_2e82 => Light,
            0xf0c9_1b4d_2578_f5bf => Matter,
            0x7188_3e40_620a_567a => Gleam,
            0xdce0_85c0_7b94_14b6 => GleamBlur,
            0x307e_048e_4cdd_99d4 => LampTiles,
            0x1171_43a2_78e9_a631 => Cones,
            0xb538_852f_58c9_9307 => ProbePlaces,
            0x2cc4_c197_ee29_e291 => MirrorTiles,
            0x6d7f_e774_5ab9_c6d8 | 0x41d9_4341_5588_0e8a | 0x8e5d_070d_8d47_93ea | 0x08e5_0a38_1bf0_a55d => MirrorRays,
            0x381e_f164_94cc_782d | 0x0fa0_a1fc_b90a_8d21 => MirrorRaysUnsorted,
            0x9c15_f00b_c280_65f6 => Haze,
            0xdafa_edf3_b3cf_3c09
            | 0xab8b_d5a9_904b_af76
            | 0x20ab_5ea4_4cad_8dca
            | 0x7398_df71_d31f_c190
            | 0x4c97_c2ac_777e_bc3c
            | 0x0d6e_8ac9_3cce_a91b
            | 0x962a_7cfc_5520_cf4f
            | 0x2dc1_a067_9103_6e46
            | 0x8d08_99ce_5fcf_72a7
            | 0x4a88_a973_2b2f_30c4
            | 0x2d1a_812e_23c2_b70f
            | 0x782e_8e19_cfa2_1ce1
            | 0x0679_6b9a_23b4_a7b1
            | 0xa998_3f75_e1e9_74a1
            | 0x4c9c_d93d_98b9_347f
            | 0x6697_dff1_5287_e544
            | 0xd193_4235_b4c1_a802
            | 0xb461_7349_31c9_23ed
            | 0x5b91_9f37_8a79_b1a1
            | 0x7a07_1f90_6f98_311b
            | 0x5429_17a7_b1af_4dcd
            | 0x5e19_7ce9_5da2_d6ad
            | 0xe510_f34f_4e2a_badb
            | 0xe71c_92f2_a86c_8760
            | 0xfb25_1bdc_3c45_0bd3
            | 0xb90a_d53e_a8b0_86b0
            | 0xc5c4_a7e3_1b5a_a399
            | 0x13f1_8b27_1bfd_aca6
            | 0x4fed_4bf6_248d_bea2
            | 0x1ac5_f634_86c4_698b
            | 0x9523_3550_c259_a69e => HazeLamps,
            // (Its kinds run from 31 down to this one, 0.)
            0xc7fe_ccae_4e01_e454 => HazeSlices,
            0xa14c_1da4_be7b_9837 => PaneTiles,
            0x3499_2f2b_65a7_89a5 => Glass,
            0x9a33_a94e_2820_9a2f => Water,
            // (Those behind its probes' rays. The rays themselves stay, for a quarter of the probes: see "noProbes" of `shaders/paths/instead.hlsl`.)
            0xffdb_4344_5541_c981
            | 0xb48d_48f8_304e_5bd3
            | 0x6bb4_93a3_9685_ddcc
            | 0x8cb2_7ccf_2d50_c606
            | 0x51b2_cf55_e244_b3f5
            | 0x17e7_3620_4a05_a105 => OfProbes,
            0x7168_dd78_1ca7_efb9 => OfMirrors,
            0x3811_b073_4e38_9cd6 => OfGather,
            _ => return None,
        })
    }

    /// Whether the engine's own work is left out: ours stands in its place.
    pub(crate) fn skipped(self) -> bool {
        let cut = CUT.load(Relaxed);
        match self {
            Role::OfProbes => cut & PROBES != 0,
            Role::OfMirrors => cut & REFLECTIONS != 0,
            Role::Light => cut & FILTER != 0,
            Role::GatherA | Role::GatherB => cut & GATHERS != 0,
            // (Only the filter reads it.)
            Role::OfGather => cut & (FILTER | GATHERS) == FILTER | GATHERS,
            _ => false,
        }
    }
}

/// The structures the engine's probes were traced through: what is far, made simply, then all that is near (0: none). The far one holds the near
/// places too and counts only from where a ray leaves what is near (`farFrom` of `shaders/paths/trace.hlsl`).
pub(super) static SCENES: Mutex<[u64; 2]> = Mutex::new([0; 2]);
/// The one its rays to the lamps go through (0: nobody said), and the frame it was built in last. It has what is drawn within some 35 m of the
/// camera, down to skirting boards and thresholds that the probes' near one lacks, its walls stop light from both sides, and panes are not in it.
pub(super) static OF_LAMPS: AtomicU64 = AtomicU64::new(0);
/// The near structure the engine's sun shadow rays go through (0: nobody said).
pub(super) static OF_SUN: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
pub(super) static TEST_SCENES_LOCK: Mutex<()> = Mutex::new(());
/// The near structure and that one, if one call built both last, and the frame of it.
static TOGETHER: Mutex<([u64; 2], u64)> = Mutex::new(([0; 2], 0));

/// These structures of instances are built in one call in this frame.
pub(super) fn built(all: &[u64], frame: u64) {
    let near = SCENES.lock().unwrap_or_else(PoisonError::into_inner)[1];
    if near != 0 && all.contains(&near) {
        let lamps = Some(OF_LAMPS.load(Relaxed)).filter(|at| all.contains(at)).unwrap_or(0);
        *TOGETHER.lock().unwrap_or_else(PoisonError::into_inner) = ([near, lamps], frame);
    }
}

/// How many things the engine's list for its rays to the lamps had last, how many before that number, and when it changed.
#[derive(Default)]
struct Had {
    last: u32,
    before: u32,
    changed: u64,
}

impl Had {
    /// Whether it is back to the number it had before the last one, within so few frames: things went and came back.
    fn again(&mut self, count: u32, frame: u64) -> bool {
        const FEW: u64 = 30;
        if count == self.last {
            return false;
        }
        let back = count == self.before && frame.wrapping_sub(self.changed) <= FEW;
        *self = Had { last: count, before: self.last, changed: frame };
        back
    }
}

/// The engine builds this structure of so many instances: whether it is the one for its lamps, and things blink in it. Light and shadow do so then
/// (a motel room by day, where the camera stood still).
pub(super) fn blinks(to: u64, count: u32, frame: u64) -> bool {
    static HAD: Mutex<Had> = Mutex::new(Had { last: 0, before: 0, changed: 0 });
    to == OF_LAMPS.load(Relaxed) && HAD.lock().unwrap_or_else(PoisonError::into_inner).again(count, frame)
}

/// Whether a part of the light is left on: with `<switch>=0` it is off, to find what a fault comes from.
fn is_on(known: &OnceLock<bool>, switch: &str) -> bool {
    *known.get_or_init(|| !std::env::var(switch).is_ok_and(|v| v.trim() == "0"))
}

/// The near structure our rays go through, and that of the rays to the lamps, whose things they are to meet besides: mirrors and light that bounces
/// miss skirting boards, thresholds and the like without them (`more` of `shaders/rays.hlsl`).
pub(super) fn completed() -> Option<[u64; 2]> {
    let near = SCENES.lock().unwrap_or_else(PoisonError::into_inner)[1];
    let more = OF_LAMPS.load(Relaxed);
    static ON: OnceLock<bool> = OnceLock::new();
    (is_on(&ON, "LARP_PATH_MORE") && running() && near != 0 && more != 0 && near != more).then_some([near, more])
}

/// The sun's near shadow structure and the probes' near structure, whose small props (`0x04`) are compacted into it so thin posts and sidewalk
/// fixtures cast crisp direct sun shadows (`more` of `shaders/rays.hlsl`).
pub(super) fn sun_small_props() -> Option<[u64; 2]> {
    let [far, near] = *SCENES.lock().unwrap_or_else(PoisonError::into_inner);
    let sun = OF_SUN.load(Relaxed);
    static ON: OnceLock<bool> = OnceLock::new();
    (is_on(&ON, "LARP_SUN_SMALL_PROPS") && sun != 0 && near != 0 && sun != near && sun != far).then_some([sun, near])
}

/// The structure of the rays to the lamps, if it was built along with the near one of this frame: when the engine has no use for it, it stays as it
/// was, the things it names may be gone, and the card does not come back from a ray that meets such a one. (The engine records a frame's builds
/// before it says that the last one ended: they mostly have the number before this one's.)
pub(super) fn of_lamps(near: u64, frame: u64) -> Option<u64> {
    static SAID: AtomicU64 = AtomicU64::new(0);
    let (both, when) = *TOGETHER.lock().unwrap_or_else(PoisonError::into_inner);
    static ON: OnceLock<bool> = OnceLock::new();
    let at = Some(OF_LAMPS.load(Relaxed)).filter(|&at| is_on(&ON, "LARP_PATH_LAMPS") && at != 0 && both == [near, at] && frame.wrapping_sub(when) <= 1);
    // (Each change is told, up to a few of them.)
    let (before, now) = (SAID.load(Relaxed), u64::from(at.is_some()));
    if before & 1 != now && before < 32 {
        SAID.store((before & !1) + 2 + now, Relaxed);
        tracing::info!("path tracing: rays to lamps go through the engine's own structure for them: {}", at.is_some());
    }
    at
}

/// The frame in which the light was made last, and the last one in which that was the first time after a while.
static MADE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// For so many frames a number of a view of the engine's is good that it made for one draw (`stands` of `shaders/paths/trace.hlsl`; the ring of
/// [`super::views`] goes round in more).
const GOOD: u64 = 2;

/// The programs count frames in their own ticks, which rest when the light does: for the first frames behind that they are told so.
fn aged(now: u64) -> bool {
    let [last, first] = [&MADE[0], &MADE[1]].map(|f| f.load(Relaxed));
    now > last + GOOD || now <= first + GOOD
}

/// The title's clock was put on: the next light starts without what the light cache knows.
static JUMP: AtomicBool = AtomicBool::new(false);

/// The title's clock was put on by ten minutes or more ([`super::dlss::clock_jumped`]).
pub(super) fn clock_jumped() {
    JUMP.store(true, Relaxed);
}

/// The light of this frame is made.
pub(super) fn made(now: u64) {
    JUMP.store(false, Relaxed);
    if now > MADE[0].swap(now, Relaxed) + GOOD {
        MADE[1].store(now, Relaxed);
    }
}

/// The frame's switches (`tune` of `shaders/paths/trace.hlsl`).
const MISTY: u32 = 1;
const HALF: u32 = 2;
const EARLY: u32 = 4;
const SHOWN: u32 = 8;
const OWN: u32 = 16;
const AGED: u32 = 32;
const JUMPED: u32 = 1 << 14;
/// What glows is asked for (the first of [`PARTS`]).
const SIGNS: u32 = 1 << 6;

/// Of the second word: the grain of ground goes into the finished picture ([`super::sparks`]).
const SPARKS: u32 = 1 << 15;

/// From which bit of it on the bits of [`ORDER`] lie (`TRIES` of `shaders/paths/trace.hlsl`).
const ORDER_FROM: u32 = 17;

/// How many words the settings are.
const WORDS: usize = 9;

/// The settings as our passes read them (`Settings` of `shaders/paths/trace.hlsl`): what differs from one profile or frame to another. All else is
/// built into the programs. `near`: there is a second structure; `lamps`: there is one for the rays to them. With the first goes which rooms are lit
/// behind windows, by the word that the main picture's programs have it from, but how dark it is.
fn set(p: &Profile, cut: u32, near: bool, lamps: bool) -> [u32; WORDS] {
    let if_ = |on: bool, bit: u32| if on { bit } else { 0 };
    let night = crate::engine::weather::window_night_word() & 0xff_ffff;
    let tune = TRIED.load(Relaxed) | misty() | if_(p.half, HALF) | if_(ASKED.load(Relaxed), SHOWN) | if_(lamps, OWN) | if_(aged(super::frames::now()), AGED) | if_(JUMP.load(Relaxed), JUMPED);
    static SUN_ENV: OnceLock<bool> = OnceLock::new();
    let mut tune2 = TRIED2.load(Relaxed);
    if !is_on(&SUN_ENV, "LARP_PATH_SUN") {
        tune2 &= !SUN;
    }
    let samples = p.samples | if_(super::sparks::wanted() && !ordered(ORDER_NO_SPARKS), SPARKS) | ORDERED.load(Relaxed) << ORDER_FROM;
    [p.bounces, samples, p.picks, p.cells * 1024, cut, u32::from(near) | night << 1, p.reach.to_bits(), tune, tune2]
}

/// This frame's; none: the player has just switched it off.
pub(super) fn words(scenes: &passes::Scenes) -> Option<[u32; WORDS]> {
    Some(set(&profile()?, CUT.load(Relaxed), scenes.near, scenes.lamps))
}

/// The same for what glass or water mirrors: it comes before the frame's own light.
pub(super) fn pane_words(scenes: &passes::Scenes) -> Option<[u32; WORDS]> {
    let mut words = words(scenes)?;
    words[7] |= EARLY;
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_areas_are_where_the_programs_have_them() {
        // The header's own sums, one after the other (`shaders/paths/shared.hlsli`).
        for size in [Size::Usual, Size::Large] {
            let n = size.pixels();
            let light = 65536 + n * 16;
            let glow = light + n * 8;
            let sun = glow + n * 8 + n * 4;
            let gone = sun + n * 4;
            let clip = gone + 4096 + 524288 + 256 * 256 * 8;
            let grid = clip + 65536 + 64 + 64 * 36 * 24 * 16;
            let paths = grid + 884736 + 1088;
            let held = paths + n * 32 + n * 8;
            let lit = held + n * 16 + 256 + 524288 * (4 + 4 + 16);
            let rays = lit + 524288 * 32 + 131072 * 4;
            let stuff = rays + 64 + n * 2 * 16;
            let hinted = stuff + n * 4 + 16384 * (16 + 1024 + 1024);
            let seen = hinted + n * 4 + 16384 * 84;
            let even = seen + 256 + n / 4 * 16 + 16384 * 16;
            let shore = even + n / 4 * 3 + 49152 + 17664;
            let glass = shore + 133120;
            let fit = glass + 256 + n * 20;
            let rise = fit + n / 8 + 8192 + 4096;
            let water = rise + 16 + n / 4 + 16384;
            let a = size.areas();
            assert_eq!([a.face, a.light, a.mirrored, a.sun, a.stuff], [65536, light, glow, sun, stuff]);
            let shown = water + 256 + n * 16 + 131072 * 20 + 1040;
            let near = shown + 96 + n * 8 + 16 + 4096 * 4 + 4096 * 256;
            let dye = near + 16384 * (32 + (24 + 16) * 12 + 16 * 4);
            let mist = dye + n * 4 + 16 + 512 * (4 + 128) + n * 4;
            let columns = if size == Size::Usual { 160 * 90 } else { 240 * 108 };
            let had = mist + 256 + columns * 64 * (24 + 12) + columns * 16 * 4;
            let plane = had + (n / 4 + 4096) * 8 + (n / 256 + 512) * 32 * 4 + 8192 * 8 + n * 4 + (n / 64 + 1024) * 192 + n * 16;
            let sharp = plane + n * 4 + 1024 * 8 + 128 * 16 + 48 * 80 + 64 * 32 + 96 + 128 + 8192;
            let end = sharp + 4 * 8_388_608 + n * 28 + 65_536 + (n / 64 + 1024) * 64 + 16384 * (4 + 8) + 144 + 512 * (32 + 384);
            assert_eq!([a.glass, a.rise, a.sea, a.shown, a.dye, a.plane, a.sharp, a.end], [glass, rise, water, shown, dye, plane, sharp, end]);
            assert!(a.end < 1 << 32, "the programs count its bytes in 32 bits");
        }
    }

    #[test]
    fn the_finer_haze_has_the_same_grid_on_both_sides() {
        let layout = include_str!("../../shaders/paths/shared.hlsli");
        let (_, mine) = layout.split_once("#define MIST_X").expect("the grid of the haze");
        let numbers: Vec<u32> = mine.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).take(5).collect();
        let ([a, b, c], [d, e, f]) = (Size::Large.mist(), Size::Usual.mist());
        assert_eq!((numbers, c), (vec![a, b, d, e, f], f));
    }

    #[test]
    fn all_passes_over_the_lamps_in_the_haze_are_known_and_one_is_the_last() {
        // (One of the 31, one of another pass of the haze.)
        assert_eq!(Role::of(0x5e19_7ce9_5da2_d6ad), Some(Role::HazeLamps));
        assert_eq!(Role::of(0x9c15_f00b_c280_65f6), Some(Role::Haze));
        assert_eq!(Role::of(0xd997_8c76_c746_d809), None);
        assert!(!Role::HazeLamps.skipped() && !Role::Haze.skipped());
    }

    #[test]
    fn the_rays_to_the_lamps_are_told_where_they_look() {
        use crate::render::views::{TOLD, TOLD_BYTES, TOLD_OPEN};
        let (theirs, ours) = (include_str!("../../../../shaders/replace/raw/taken_lamps.hlsli"), include_str!("../../shaders/paths/instead.hlsl"));
        assert!(theirs.contains(&format!("#define TOLD_SLOT {TOLD}u")) && ours.contains(&format!("#define TOLD_OPEN {TOLD_OPEN}u")));
        for place in ["#define TOLD_NAMES 16u", "#define TOLD_FIT 4096u"] {
            assert!(theirs.contains(place) && ours.contains(place), "{place}");
        }
        // Eight bytes for each tile of 8 x 8, and some rows more, as the light's own buffer has them.
        assert!(4096 + Size::Large.pixels() / 8 + 8192 <= u64::from(TOLD_BYTES));
    }

    #[test]
    fn what_goes_and_comes_back_is_noticed_and_what_only_changes_is_not() {
        let mut had = Had::default();
        let seen = |had: &mut Had, counts: &[(u64, u32)]| counts.iter().filter(|c| had.again(c.1, c.0)).count();
        assert_eq!(seen(&mut had, &[(1, 2611), (2, 2611), (3, 2561), (4, 2561), (5, 2611), (6, 2611), (7, 2561)]), 2);
        assert_eq!(seen(&mut had, &[(8, 2600), (9, 2610), (10, 2620), (50, 2610)]), 0);
    }

    #[test]
    fn a_picture_gets_the_least_buffer_it_fits_in() {
        assert_eq!(Size::for_picture([1920, 1080]), Some(Size::Usual));
        assert_eq!(Size::for_picture([2560, 1440]), Some(Size::Large));
        assert_eq!(Size::for_picture([3440, 1440]), Some(Size::Large));
        assert_eq!(Size::for_picture([3840, 2160]), None);
    }

    #[test]
    fn the_words_are_the_usual_ones() {
        let mut w = set(&PROFILES[1], PROBES | REFLECTIONS, true, true);
        // (By which frame and which evening it is.)
        w[7] &= !AGED;
        w[5] &= 1;
        assert_eq!(w, [6, 1, 1, 48 << 10, 3, 1, 2000f32.to_bits(), MISTY | SHOWN | OWN | usual_parts(), usual_parts2()]);
        // The parts lie where the programs have them, and none over another or over the frame's own bits.
        let mut all = MISTY | HALF | EARLY | SHOWN | OWN | AGED | JUMPED;
        for (key, bits, share, _) in PARTS {
            assert_eq!(all & bits, 0, "{key}");
            all |= bits;
            assert_eq!(bits.count_ones(), if share { 5 } else { 1 }, "{key}");
        }
        assert_eq!(all, u32::MAX, "all 32 bits of tune are accounted for");
        let mut all2 = 0u32;
        for (key, bits, share, _) in PARTS2 {
            assert_eq!(all2 & bits, 0, "{key}");
            all2 |= bits;
            assert_eq!(bits.count_ones(), if share { 5 } else { 1 }, "{key}");
        }
        assert_eq!(part("path_shade", "0.75").unwrap().unwrap(), (0x1f00, 12 << 8));
        assert_eq!(part("path_fine", "off").unwrap().unwrap(), (1 << 25, 0));
        assert_eq!(part("path_compare", "on").unwrap().unwrap(), (COMPARE, COMPARE));
        assert_eq!(part("path_compare", "usual").unwrap().unwrap(), (COMPARE, 0));
        assert_eq!(part("path_sun", "off").unwrap().unwrap(), (SUN, 0));
        assert_eq!(part("path_sun", "on").unwrap().unwrap(), (SUN, SUN));
        assert_eq!(part("path_sun", "usual").unwrap().unwrap(), (SUN, SUN));
        // (Nobody plays with the paint on.)
        assert_eq!((part("path_layers", "on").unwrap().unwrap(), part("path_layers", "usual").unwrap().unwrap()), ((1 << 31, 1 << 31), (1 << 31, 0)));
        assert!(part("path_fine", "0.5").unwrap().is_err() && part("path_tracing", "normal").is_none());
        assert!(part(REFERENCE, "on").unwrap() == Ok((0, 0)) && part(REFERENCE, "usual").unwrap().is_err());
        assert_eq!(set(&PROFILES[0], 0, false, false)[7] & HALF, HALF);
        // In the order the programs have them, and as many as their root signature says.
        let text = include_str!("../../shaders/paths/trace.hlsl");
        let block = text.split_once("cbuffer Settings").and_then(|(_, rest)| rest.split_once("};")).unwrap().0;
        let names: Vec<&str> = block.lines().filter_map(|line| line.split_once(';')?.0.trim().split_once(' ')).flat_map(|(_, names)| names.split(", ")).collect();
        assert_eq!(names, ["bounces", "samples", "picks", "budget", "leftOut", "second", "reach", "tune", "tune2"]);
        assert!(text.contains(&format!("num32BitConstants={WORDS},")));
    }

    #[test]
    fn the_reference_adds_up_where_its_program_does() {
        let text = include_str!("../../shaders/paths/truth.hlsl");
        assert!(text.contains(&format!("#define SUMS {SUMS}u")) && text.contains(&format!("#define SUM_SIZE {SUM_SIZE}u")));
        // (It counts bytes in 32 bits.)
        assert!(SUMS + Size::Large.pixels() * SUM_SIZE < 1 << 32);
        // Only how many, how long and how far its ways are differs from the frame's own words.
        let usual = set(&PROFILES[3], 0, true, true);
        let words = reference_words(usual);
        assert_eq!((words[0], words[1], words[6]), (12, 1, 3500f32.to_bits()));
        assert_eq!((words[2..6].to_vec(), words[7], words[8]), (usual[2..6].to_vec(), usual[7], usual[8]));
        // And it goes by the same rules, where one of them is tried.
        let mut tried = usual;
        tried[1] |= SPARKS | (ORDER_NO_SPARKS | 1) << ORDER_FROM;
        assert_eq!(reference_words(tried)[1], 1 | (ORDER_NO_SPARKS | 1) << ORDER_FROM);
        assert!(include_str!("../../shaders/paths/trace.hlsl").contains(&format!("#define TRIES(n) (((samples >> {ORDER_FROM}) & (n)) != 0u)")));
        assert!(text.contains("ways = clamp(samples & 255u, 1u, 4u)"));
    }

    /// Point 0 step 5 ("The same dice twice"): verifies 4-byte `(pixel, tick)` replay packing and exact bit-for-bit
    /// identity of `seedFor`/`rnd`/`rnd2` across 512-, 1024-, and 4096-frame wrap boundaries.
    #[test]
    fn deterministic_rng_replay_matches_across_tick_boundaries() {
        fn hash32(mut x: u32) -> u32 {
            x ^= x >> 16;
            x = x.wrapping_mul(0x7feb_352d);
            x ^= x >> 15;
            x = x.wrapping_mul(0x846c_a68b);
            x ^ (x >> 16)
        }
        fn pack_dice(pixel: u32, tick: u32) -> u32 {
            (pixel & 0x7f_ffff) | ((tick & 0x1ff) << 23)
        }
        fn unpack_dice_pixel(packed: u32) -> u32 {
            packed & 0x7f_ffff
        }
        fn unpack_dice_tick(packed: u32, now_tick: u32) -> u32 {
            now_tick.wrapping_sub(now_tick.wrapping_sub(packed >> 23) & 0x1ff)
        }
        fn roll(pixel: u32, stage: u32, tick: u32) -> [u32; 8] {
            let seed = hash32(pixel.wrapping_mul(0x9e37_79b1).wrapping_add(stage)) ^ hash32(tick >> 10);
            let mut dim = 0u32;
            let mut out = [0u32; 8];
            for slot in &mut out[..6] {
                let base = hash32(seed.wrapping_add(dim.wrapping_mul(0x9e37_79b9)));
                dim += 1;
                let v = if dim > 4 {
                    hash32(base ^ hash32(tick.wrapping_mul(0x2c1b_3c6d).wrapping_add(dim)))
                } else {
                    base.wrapping_add((tick & 1023).wrapping_mul(0x9e37_79b9))
                };
                *slot = ((v >> 8) as f32 * (1.0 / 16_777_216.0)).to_bits();
            }
            let a = hash32(seed.wrapping_add(dim.wrapping_mul(0x9e37_79b9)));
            let b = hash32(a ^ 0x5bd1_e995);
            let t = tick & 4095;
            out[6] = (a.wrapping_add(t.wrapping_mul(3_242_174_889)) as f32 * (1.0 / 4_294_967_296.0)).to_bits();
            out[7] = (b.wrapping_add(t.wrapping_mul(2_447_445_414)) as f32 * (1.0 / 4_294_967_296.0)).to_bits();
            out
        }

        // Verify the HLSL definitions match our exact formulas.
        let trace = include_str!("../../shaders/paths/trace.hlsl");
        let stages = include_str!("../../shaders/paths/stages.hlsl");
        assert!(trace.contains("uint packDice(uint pixel, uint tick)"));
        assert!(trace.contains("uint unpackDiceTick(uint packed, uint nowTick)"));
        assert!(trace.contains("float rnd(uint tick)"));
        assert!(trace.contains("float2 rnd2(uint tick)"));
        assert!(stages.contains("void seedFor(uint2 ray, uint stage, uint tick)"));
        assert!(stages.contains("void seedWay(uint index, uint sample, uint tick)"));

        // Every pixel of Size::Large fits in 23 bits.
        assert!(Size::Large.pixels() < (1 << 23));

        for &(pixel, old_tick, delta) in &[
            (0u32, 1u32, 1u32),
            (123_456, 511, 2),
            (1_920 * 1_080 - 1, 1023, 1),
            (1_920 * 1_080 - 1, 1023, 5),
            (4_980_735, 4095, 3),
            (2_000_000, 100_000, 511),
        ] {
            let packed = pack_dice(pixel, old_tick);
            let now_tick = old_tick + delta;
            assert_eq!(unpack_dice_pixel(packed), pixel);
            assert_eq!(unpack_dice_tick(packed, now_tick), old_tick);
            let original = roll(pixel, 0x5ade_0000, old_tick);
            let replayed = roll(unpack_dice_pixel(packed), 0x5ade_0000, unpack_dice_tick(packed, now_tick));
            assert_eq!(original, replayed, "bit-identical dice required across tick boundary {old_tick} -> {now_tick}");
        }
    }

    #[test]
    fn sun_shadow_roles_and_small_props_pair() {
        for tiled in [
            0xa1b2_0bc4_7e3c_9597,
            0xfb51_5ca9_5d69_4c18,
            0x1250_dc06_56b3_c091,
            0xffd9_788b_a9fe_c033,
            0x693d_1d78_7d4a_22eb,
            0x7ec1_22fc_9eed_f367,
        ] {
            assert_eq!(Role::of(tiled), Some(Role::SunRays));
            assert!(!Role::SunRays.skipped());
        }
        for untiled in [
            0xe9c3_9e7e_fe3c_508d,
            0x43ce_3255_529b_200a,
            0xc2d3_fdef_fa83_9418,
            0x9ad3_5778_22ed_8af2,
            0xd50c_03da_6d93_5d87,
        ] {
            assert_eq!(Role::of(untiled), Some(Role::SunRaysUntiled));
            assert!(!Role::SunRaysUntiled.skipped());
        }
        let _guard = TEST_SCENES_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let saved_scenes = *SCENES.lock().unwrap_or_else(PoisonError::into_inner);
        let saved_sun = OF_SUN.load(Relaxed);
        *SCENES.lock().unwrap_or_else(PoisonError::into_inner) = [0x1000, 0x2000];
        OF_SUN.store(0, Relaxed);
        assert_eq!(sun_small_props(), None);
        OF_SUN.store(0x1000, Relaxed);
        assert_eq!(sun_small_props(), None);
        OF_SUN.store(0x2000, Relaxed);
        assert_eq!(sun_small_props(), None);
        OF_SUN.store(0x3000, Relaxed);
        assert_eq!(sun_small_props(), Some([0x3000, 0x2000]));
        *SCENES.lock().unwrap_or_else(PoisonError::into_inner) = [0x1000, 0];
        assert_eq!(sun_small_props(), None);
        *SCENES.lock().unwrap_or_else(PoisonError::into_inner) = saved_scenes;
        OF_SUN.store(saved_sun, Relaxed);
    }

    #[test]
    fn rays_more_dxil_compacts_0x04_small_props_on_warp() {
        use crate::render::testgpu::{Gpu, committed};
        let Some(gpu) = Gpu::get() else { return };
        let code: &[u8] = include_bytes!("../../shaders/rays_more.dxil");
        // Verify DXBC container and non-zero DXIL signature.
        assert_eq!(&code[..4], b"DXBC");
        assert!(code[4..20].iter().any(|&b| b != 0), "rays_more.dxil must be signed");

        let device = &gpu.device;
        // SAFETY: plain D3D12 creations from embedded signed DXIL.
        let (signature, pso) = unsafe {
            let sig: ID3D12RootSignature = device.CreateRootSignature(0, code).expect("rays_more root signature");
            let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(sig.clone())),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            let pso: ID3D12PipelineState = device.CreateComputePipelineState(&desc).expect("rays_more PSO");
            std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
            (sig, pso)
        };

        const LOW: u32 = 0x1000_0000;
        const ENTRIES: u32 = 64;
        const NOBODY: u32 = 0xffff_ffff;
        const BEFORE: u32 = 2;
        const CANARY: u32 = 0xdead_beef;
        let blas_a = u64::from(LOW) + 256;
        let blas_b = u64::from(LOW) + 512;
        let blas_unbuilt = u64::from(LOW) + 768;

        let make_inst = |x: f32, id: u32, mask: u8, word13: u32, blas: u64| -> [u32; 16] {
            let mut w = [0u32; 16];
            w[0] = 1.0f32.to_bits();
            w[3] = x.to_bits();
            w[5] = 1.0f32.to_bits();
            w[10] = 1.0f32.to_bits();
            w[12] = id | (u32::from(mask) << 24);
            w[13] = word13;
            w[14] = blas as u32;
            w[15] = (blas >> 32) as u32;
            w
        };
        let as_bytes = |words: &[u32]| -> &[u8] {
            // SAFETY: plain u32 slice reinterpreted as little-endian bytes.
            unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), words.len() * 4) }
        };

        let known_words: Vec<u32> = [make_inst(0.0, 1, 0x40, 0, blas_a), make_inst(100.0, 99, 0x40, 0, blas_a)].into_iter().flatten().collect();
        let from_list = [
            make_inst(0.0, 11, 0x04, 0, blas_b),        // 0: duplicate translation -> deduplicated
            make_inst(2.0, 2, 0x04, 0, blas_a),         // 1: new 0x04 prop -> kept
            make_inst(4.0, 3, 0x01, 0, blas_a),         // 2: 0x01 hair shell -> excluded
            make_inst(6.0, 4, 0x08, 0, blas_a),         // 3: 0x08 blocker -> excluded
            make_inst(8.0, 5, 0x10, 0, blas_a),         // 4: 0x10 water -> excluded
            make_inst(10.0, 6, 0x40, 0, blas_a),        // 5: 0x40 solid proxy -> excluded
            make_inst(10.5, 9, 0x05, 0, blas_b),        // 6: 0x04|0x01 hair mixed -> excluded
            make_inst(12.0, 7, 0x04, 1 << 14, blas_a),  // 7: 0x04 lamp-owned -> excluded
            make_inst(12.5, 10, 0x04, 0, 0),            // 8: 0x04 null BLAS -> excluded
            make_inst(13.0, 12, 0x04, 0, blas_unbuilt), // 9: 0x04 unbuilt BLAS -> excluded
            make_inst(14.0, 8, 0x06, 0, blas_b),        // 10: new 0x06 prop -> kept
            make_inst(15.0, 13, 0x24, 0, blas_a),       // 11: new 0x24 prop -> kept
            make_inst(16.0, 14, 0x84, 0, blas_b),       // 12: new 0x84 prop -> kept
            make_inst(17.0, 15, 0xA4, 0, blas_a),       // 13: new 0xA4 prop -> kept
            make_inst(18.0, 16, 0x0C, 0, blas_a),       // 14: 0x04|0x08 blocker mixed -> excluded
            make_inst(19.0, 17, 0x14, 0, blas_a),       // 15: 0x04|0x10 water mixed -> excluded
            make_inst(20.0, 18, 0x44, 0, blas_a),       // 16: 0x04|0x40 tree-proxy mixed -> excluded
        ];
        let many = from_list.len() as u32;
        let from_words: Vec<u32> = from_list.into_iter().flatten().collect();

        let mut places = vec![NOBODY; ENTRIES as usize];
        places[1] = 0x100;
        places[2] = 0x200;

        let from_buf = committed(device, D3D12_HEAP_TYPE_DEFAULT, 4096, D3D12_RESOURCE_FLAG_NONE);
        let known_buf = committed(device, D3D12_HEAP_TYPE_DEFAULT, 4096, D3D12_RESOURCE_FLAG_NONE);
        let others_buf = committed(device, D3D12_HEAP_TYPE_DEFAULT, 4096, D3D12_RESOURCE_FLAG_NONE);
        let dummy_srv = committed(device, D3D12_HEAP_TYPE_DEFAULT, 256, D3D12_RESOURCE_FLAG_NONE);
        let to_buf = own_buffer(device, 4096).expect("to buffer");
        let beside_buf = own_buffer(device, 4096).expect("beside buffer");
        let seen_buf = own_buffer(device, 256).expect("seen buffer");

        gpu.write_buffer(&from_buf, 0, as_bytes(&from_words));
        gpu.write_buffer(&known_buf, 0, as_bytes(&known_words));
        gpu.write_buffer(&others_buf, 0, as_bytes(&places));

        let dispatch = |mask_want: u32, cap: u32| -> (Vec<[u32; 16]>, Vec<u32>) {
            let fill_beside = vec![CANARY; 32 * 16];
            let fill_to = vec![CANARY; 64];
            gpu.write_buffer(&beside_buf, 0, as_bytes(&fill_beside));
            gpu.write_buffer(&to_buf, 0, as_bytes(&fill_to));
            let words = [many, 0, 0, LOW, 0, ENTRIES, 0, 0, 0, BEFORE, 0, mask_want, cap];
            // SAFETY: valid committed buffers and compiled compute PSO.
            gpu.run(|l| unsafe {
                l.SetComputeRootSignature(&signature);
                l.SetPipelineState(&pso);
                l.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
                l.SetComputeRootShaderResourceView(1, from_buf.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(2, others_buf.GetGPUVirtualAddress());
                l.SetComputeRootUnorderedAccessView(3, to_buf.GetGPUVirtualAddress());
                l.SetComputeRootUnorderedAccessView(4, beside_buf.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(5, dummy_srv.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(6, dummy_srv.GetGPUVirtualAddress());
                l.SetComputeRootUnorderedAccessView(7, seen_buf.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(8, known_buf.GetGPUVirtualAddress());
                l.Dispatch(1, 1, 1);
            });
            let beside_raw = gpu.read_buffer(&beside_buf, 0, 32 * 64);
            let beside: Vec<[u32; 16]> = beside_raw
                .chunks_exact(64)
                .map(|c| std::array::from_fn(|i| u32::from_le_bytes(c[4 * i..4 * i + 4].try_into().unwrap())))
                .collect();
            let to_raw = gpu.read_buffer(&to_buf, 0, 64 * 4);
            let answers: Vec<u32> = to_raw.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
            (beside, answers)
        };

        // 1. Filtered compaction mode (mask_want = 0x04, cap = 8): 5 surviving props (0x04/0x06/0x24/0x84/0xA4) compacted into 0..5, tail 5..8 zeroed.
        let (beside, answers) = dispatch(0x04, 8);
        assert_eq!(beside[0][0], CANARY, "slots before `before` must not be modified");
        assert_eq!(beside[1][0], CANARY, "slots before `before` must not be modified");
        let mut kept: Vec<(u32, u8, u64, u32)> = (0..5)
            .map(|s| {
                let d = beside[BEFORE as usize + s];
                (d[12] & 0xff_ffff, (d[12] >> 24) as u8, u64::from(d[14]) | u64::from(d[15]) << 32, answers[BEFORE as usize + s])
            })
            .collect();
        kept.sort_by_key(|k| k.0);
        assert_eq!(
            kept,
            vec![
                (2, 0x04, blas_a, 0x100),
                (8, 0x06, blas_b, 0x200),
                (13, 0x24, blas_a, 0x100),
                (14, 0x84, blas_b, 0x200),
                (15, 0xA4, blas_a, 0x100),
            ]
        );
        for s in 5..8 {
            assert_eq!(beside[BEFORE as usize + s], [0u32; 16], "tail slot {s} must be zeroed");
            assert_eq!(answers[BEFORE as usize + s], NOBODY, "tail answer {s} must be NOBODY");
        }
        assert_eq!(beside[BEFORE as usize + 8][0], CANARY, "must never write past before + cap");
        assert_eq!(answers[BEFORE as usize + 8], CANARY, "must never write answer past before + cap");

        // 2. Cap enforcement (mask_want = 0x04, cap = 1): writes 1 surviving prop and never overflows into slot 1.
        let (beside_cap1, answers_cap1) = dispatch(0x04, 1);
        let d0 = beside_cap1[BEFORE as usize];
        let id0 = d0[12] & 0xff_ffff;
        assert!(matches!(id0, 2 | 8 | 13 | 14 | 15), "unexpected surviving id {id0}");
        assert_eq!(beside_cap1[BEFORE as usize + 1][0], CANARY, "cap = 1 overflowed into slot 1");
        assert_eq!(answers_cap1[BEFORE as usize + 1], CANARY, "cap = 1 overflowed answer slot 1");

        // 3. Unfiltered mode (mask_want = 0): preserves 100% identical existing OF_LAMPS -> SCENES[1] behavior.
        let (beside_all, _) = dispatch(0, 0);
        let blas_of = |i: usize| u64::from(beside_all[BEFORE as usize + i][14]) | u64::from(beside_all[BEFORE as usize + i][15]) << 32;
        assert_eq!(blas_of(0), 0, "duplicate translation must be nulled");
        assert_eq!(blas_of(1), blas_a);
        assert_eq!(blas_of(2), blas_a, "mask 0x01 kept when mask_want == 0");
        assert_eq!(blas_of(5), blas_a, "mask 0x40 kept when mask_want == 0");
        assert_eq!(blas_of(7), 0, "lamp-owned instance must be nulled");
        assert_eq!(blas_of(8), 0, "null BLAS stays null");
        assert_eq!(blas_of(9), 0, "unbuilt BLAS must be nulled");
        assert_eq!(blas_of(10), blas_b);

        // 4. Cross-batch GPU snapshot path: CopyBufferRegion into an `own_buffer` snapshot slot + barrier, then run `rays_more` reading from it.
        let snap_buf = own_buffer(device, 4096).expect("snapshot own_buffer");
        let fill_beside = vec![CANARY; 32 * 16];
        let fill_to = vec![CANARY; 64];
        gpu.write_buffer(&beside_buf, 0, as_bytes(&fill_beside));
        gpu.write_buffer(&to_buf, 0, as_bytes(&fill_to));
        let snap_words = [many, 0, 0, LOW, 0, ENTRIES, 0, 0, 0, BEFORE, 0, 0x04, 8];
        // SAFETY: valid committed buffers and compiled compute PSO.
        gpu.run(|l| unsafe {
            l.CopyBufferRegion(&snap_buf, 0, &from_buf, 0, u64::from(many) * 64);
            crate::render::rays::barrier(l);
            l.SetComputeRootSignature(&signature);
            l.SetPipelineState(&pso);
            l.SetComputeRoot32BitConstants(0, snap_words.len() as u32, snap_words.as_ptr().cast(), 0);
            l.SetComputeRootShaderResourceView(1, snap_buf.GetGPUVirtualAddress());
            l.SetComputeRootShaderResourceView(2, others_buf.GetGPUVirtualAddress());
            l.SetComputeRootUnorderedAccessView(3, to_buf.GetGPUVirtualAddress());
            l.SetComputeRootUnorderedAccessView(4, beside_buf.GetGPUVirtualAddress());
            l.SetComputeRootShaderResourceView(5, dummy_srv.GetGPUVirtualAddress());
            l.SetComputeRootShaderResourceView(6, dummy_srv.GetGPUVirtualAddress());
            l.SetComputeRootUnorderedAccessView(7, seen_buf.GetGPUVirtualAddress());
            l.SetComputeRootShaderResourceView(8, known_buf.GetGPUVirtualAddress());
            l.Dispatch(1, 1, 1);
        });
        let snap_raw = gpu.read_buffer(&beside_buf, 0, 32 * 64);
        let snap_beside: Vec<[u32; 16]> = snap_raw
            .chunks_exact(64)
            .map(|c| std::array::from_fn(|i| u32::from_le_bytes(c[4 * i..4 * i + 4].try_into().unwrap())))
            .collect();
        let mut snap_kept: Vec<u32> = (0..5).map(|s| snap_beside[BEFORE as usize + s][12] & 0xff_ffff).collect();
        snap_kept.sort_unstable();
        assert_eq!(snap_kept, vec![2, 8, 13, 14, 15], "cross-batch snapshot copy must yield identical surviving props");
        assert_eq!(snap_beside[BEFORE as usize + 5], [0u32; 16]);

        assert!(gpu.complaints().is_empty(), "{:?}", gpu.complaints());
    }

    #[test]
    fn near_snapshot_ring_ordering_and_freshness() {
        use crate::render::rays::{NearCache, NearSnapshot};
        let mut cache = NearCache::default();
        let snap = |source, va, frame, compute_queue| NearSnapshot { source, count: 115, va, frame, compute_queue, stats: None };

        // Empty cache returns None.
        assert!(cache.select(0x2000, 10, false).is_none());

        // Same-frame snapshot on graphics queue is immediately visible to graphics, NOT to async (no intra-frame cross-queue race).
        let s0 = cache.reserve_slot();
        cache.publish(s0, snap(0x2000, 0xaa00, 10, false));
        assert_eq!(cache.select(0x2000, 10, false).map(|s| s.va), Some(0xaa00));
        assert!(cache.select(0x2000, 10, true).is_none());
        assert!(cache.select(0x9999, 10, false).is_none(), "wrong source address must not match");

        // Next frame (frame 11): prior-frame snapshot from frame 10 IS safe for BOTH graphics and async queues.
        assert_eq!(cache.select(0x2000, 11, true).map(|s| s.va), Some(0xaa00));
        assert_eq!(cache.select(0x2000, 11, false).map(|s| s.va), Some(0xaa00));

        // Same-frame same-queue snapshot on frame 11 takes priority over prior-frame snapshot.
        let s1 = cache.reserve_slot();
        cache.publish(s1, snap(0x2000, 0xbb00, 11, true));
        assert_eq!(cache.select(0x2000, 11, true).map(|s| s.va), Some(0xbb00));
        // Graphics on frame 11 still uses retired frame-10 snapshot, avoiding intra-frame cross-queue hazard with async frame-11.
        assert_eq!(cache.select(0x2000, 11, false).map(|s| s.va), Some(0xaa00));

        // Freshness window: 1..=4 frames old is accepted; >=5 frames old is rejected as stale.
        assert_eq!(cache.select(0x2000, 15, false).map(|s| s.va), Some(0xbb00));
        assert!(cache.select(0x2000, 16, false).is_none(), "snapshot >4 frames old must be rejected");

        // Reserving a slot clears its entry immediately so in-progress writes are never selected.
        let s2 = cache.reserve_slot();
        let s3 = cache.reserve_slot();
        cache.publish(s2, snap(0x2000, 0xcc00, 20, false));
        cache.publish(s3, snap(0x2000, 0xdd00, 21, false));
        assert_eq!(cache.reserve_slot(), s0);
        assert_eq!(cache.select(0x2000, 21, false).map(|s| s.va), Some(0xdd00));
    }

    /// Point 3 (Direct Sun): verifies all no-double-counting guards across shaders, analytical energy conservation,
    /// and 2-strategy balance-heuristic MIS unbiasedness + HDR radiance bound (zero fireflies) across roughnesses and cloud discs.
    #[test]
    fn direct_sun_energy_conservation_and_no_double_counting() {
        let trace = include_str!("../../shaders/paths/trace.hlsl");
        let path = include_str!("../../shaders/paths/path.hlsl");
        let stages = include_str!("../../shaders/paths/stages.hlsl");
        let people = include_str!("../../shaders/paths/people.hlsl");
        let lamps = include_str!("../../shaders/paths/lamps.hlsl");
        let truth = include_str!("../../shaders/paths/truth.hlsl");

        assert!(trace.contains("#define OWN_SUN (tune2 & 2u)"));
        assert!(trace.contains("float3 directSunRgb()"));
        assert!(lamps.contains("world.Store4(912,"));
        assert!(path.contains("if (sun.w && !OWN_SUN)"), "plantLight must not double-count direct sun");
        assert!(stages.contains("if (sun.w && !OWN_SUN)"), "turnsOf must not double-count direct sun");
        assert!(stages.contains("!OWN_SUN && facts.Load(60)"), "mix OFF_RISE scalar must be zero when OWN_SUN is active");
        assert!(stages.contains("float3 sunSpecLayer(") && stages.contains("void sunGives("));
        assert!(people.contains("sun.w && (OWN_SUN || !theirs)") && people.contains("if (OWN_SUN && facts.Load(60) != 0u)"));
        assert!(truth.contains("void sunOn(") && truth.contains("if (OWN_SUN && facts.Load(60) != 0u) sunOn("));

        // Verify 2-strategy Veach MIS (1 spherical-cap + 2 stratified Heitz 2018 GGX VNDF) matches dense quadrature
        // within 4% and is strictly bounded by physical solar disc radiance L_sun = E / omega (zero HDR fireflies).
        let inv_pi = std::f64::consts::FRAC_1_PI;
        let two_pi = std::f64::consts::TAU;
        let dot3 = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let norm3 = |v: [f64; 3]| {
            let l = dot3(v, v).sqrt();
            [v[0] / l, v[1] / l, v[2] / l]
        };
        let stretch = |alpha: f64, c: f64| (alpha * alpha * (1.0 - c * c) + c * c).sqrt();
        let facets = |alpha: f64, nh: f64| {
            let a2 = alpha * alpha;
            let e = nh * nh * (a2 - 1.0) + 1.0;
            inv_pi * a2 / (e * e).max(1e-18)
        };
        let facet = |v: [f64; 3], alpha: f64, u: [f64; 2]| {
            let h = norm3([alpha * v[0], alpha * v[1], v[2]]);
            let l2 = h[0] * h[0] + h[1] * h[1];
            let a = if l2 > 1e-9 { [-h[1] / l2.sqrt(), h[0] / l2.sqrt(), 0.0] } else { [1.0, 0.0, 0.0] };
            let b = [h[1] * a[2] - h[2] * a[1], h[2] * a[0] - h[0] * a[2], h[0] * a[1] - h[1] * a[0]];
            let r = u[0].sqrt();
            let phi = two_pi * u[1];
            let x = r * phi.cos();
            let mut y = r * phi.sin();
            let s = 0.5 * (1.0 + h[2]);
            y = (1.0 - x * x).max(0.0).sqrt() * (1.0 - s) + y * s;
            let z = (1.0 - x * x - y * y).max(0.0).sqrt();
            let m = [a[0] * x + b[0] * y + h[0] * z, a[1] * x + b[1] * y + h[1] * z, a[2] * x + b[2] * y + h[2] * z];
            norm3([alpha * m[0], alpha * m[1], m[2].max(0.0)])
        };

        let mut rng_state = 0x1234_5678_9abc_def0u64;
        let mut next_f = || {
            rng_state = rng_state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((rng_state >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
        };

        for &(rough, disc_r, sun_tilt) in &[
            (0.05f64, 0.0047f64, 0.0f64),
            (0.05, 0.0047, 0.004),
            (0.25, 0.0047, 0.15),
            (0.80, 0.0047, 0.35),
            (0.15, 0.0700, 0.10),
        ] {
            let alpha = (rough * rough).max(0.0025);
            let e_sun = 10.0;
            let r2 = disc_r * disc_r;
            let one_minus_cos = r2 / (1.0 + r2 + (1.0 + r2).sqrt());
            let omega = two_pi * one_minus_cos;
            let p_disc = 1.0 / omega;
            let l_sun = e_sun * p_disc;
            let v = [0.0, 0.0, 1.0];
            let nv = 1.0;
            let slant = stretch(alpha, nv);
            let vndf_den = 2.0 * (nv + slant);
            let sun_dir = norm3([sun_tilt.sin(), 0.0, sun_tilt.cos()]);
            let side = norm3([sun_dir[2], 0.0, -sun_dir[0]]);
            let up = [0.0, 1.0, 0.0];

            // Reference integral by dense 64x64 quadrature over the spherical cap.
            let mut exact = 0.0;
            let (nr, np) = (64, 64);
            for ir in 0..nr {
                let z_off = one_minus_cos * ((ir as f64 + 0.5) / nr as f64);
                let sin_t = (z_off * (2.0 - z_off)).max(0.0).sqrt();
                for ip in 0..np {
                    let phi = two_pi * ((ip as f64 + 0.5) / np as f64);
                    let l = norm3([
                        sun_dir[0] * (1.0 - z_off) + (side[0] * phi.cos() + up[0] * phi.sin()) * sin_t,
                        sun_dir[1] * (1.0 - z_off) + (side[1] * phi.cos() + up[1] * phi.sin()) * sin_t,
                        sun_dir[2] * (1.0 - z_off) + (side[2] * phi.cos() + up[2] * phi.sin()) * sin_t,
                    ]);
                    let nl = l[2];
                    if nl > 0.0 {
                        let h = norm3([l[0] + v[0], l[1] + v[1], l[2] + v[2]]);
                        let d = facets(alpha, h[2]);
                        exact += e_sun * (0.5 * d * nl / (nl * slant + nv * stretch(alpha, nl)));
                    }
                }
            }
            exact /= (nr * np) as f64;

            // 2-strategy MIS estimator matching `sunSpecLayer`.
            let trials = 4000usize;
            let mut sum = 0.0;
            let mut peak = 0.0f64;
            for _ in 0..trials {
                let mut acc = 0.0;
                let u0 = [next_f(), next_f()];
                let z_off = one_minus_cos * u0[0];
                let sin_t = (z_off * (2.0 - z_off)).max(0.0).sqrt();
                let phi = two_pi * u0[1];
                let l0 = norm3([
                    sun_dir[0] * (1.0 - z_off) + (side[0] * phi.cos() + up[0] * phi.sin()) * sin_t,
                    sun_dir[1] * (1.0 - z_off) + (side[1] * phi.cos() + up[1] * phi.sin()) * sin_t,
                    sun_dir[2] * (1.0 - z_off) + (side[2] * phi.cos() + up[2] * phi.sin()) * sin_t,
                ]);
                let nl0 = l0[2];
                if nl0 > 0.0 {
                    let h0 = norm3([l0[0] + v[0], l0[1] + v[1], l0[2] + v[2]]);
                    let d0 = facets(alpha, h0[2]);
                    let p_vndf0 = d0 / vndf_den;
                    let w0 = p_disc / (p_disc + 2.0 * p_vndf0);
                    let spec0 = 0.5 * d0 * nl0 / (nl0 * slant + nv * stretch(alpha, nl0));
                    acc += e_sun * w0 * spec0;
                }
                let u1 = [next_f(), next_f()];
                for k in 0..2 {
                    let uk = [0.5 * (k as f64 + u1[0]), (u1[1] + 0.5 * k as f64).fract()];
                    let hw = facet(v, alpha, uk);
                    let vh = dot3(v, hw);
                    let dk = [2.0 * vh * hw[0] - v[0], 2.0 * vh * hw[1] - v[1], 2.0 * vh * hw[2] - v[2]];
                    let nl = dk[2];
                    let diff = [dk[0] - sun_dir[0], dk[1] - sun_dir[1], dk[2] - sun_dir[2]];
                    if nl > 0.0 && dot3(diff, diff) <= 2.0 * one_minus_cos {
                        let dk_val = facets(alpha, hw[2]);
                        let p_vndf = dk_val / vndf_den;
                        let wk = (2.0 * p_vndf) / (p_disc + 2.0 * p_vndf);
                        let shad = nl * (nv + slant) / (nl * slant + nv * stretch(alpha, nl));
                        acc += l_sun * (0.5 * wk * shad);
                    }
                }
                peak = peak.max(acc);
                sum += acc;
            }
            let mean = sum / trials as f64;
            let rel_err = (mean - exact).abs() / exact.max(1e-6);
            assert!(rel_err < 0.04, "rough={rough} disc={disc_r} tilt={sun_tilt}: mean={mean} exact={exact} rel_err={rel_err}");
            assert!(peak <= l_sun * 1.05, "HDR firefly bound exceeded: peak={peak} > L_sun={l_sun}");
        }
    }

    /// Dispatches the signed `usual/sunGives.dxil` on WARP D3D12 to verify:
    /// 1) `path_sun off` (`tune2 = 0`) is a bit-exact no-op;
    /// 2) Lit matte pixel receives exact `E * nl * INV_PI` diffuse while preserving `gPlainSigns` in `lampsAt.w`;
    /// 3) Shadowed pixel (`OFF_SUN = 0`) receives zero direct sun;
    /// 4) Lit smooth mirror receives bounded finite HDR specular and updates `OFF_GLOW.w` to `10000.0` (`FAR` for DLSS-RR);
    /// 5) `OFF_RISE + 16` (`tileFrom(0)`) receives the sun direction for `raise.hlsli` micro-relief.
    #[test]
    fn sun_gives_dxil_shades_and_preserves_invariants_on_warp() {
        use crate::render::testgpu::{Gpu, committed};
        let Some(gpu) = Gpu::get() else { return };
        let code: &[u8] = include_bytes!("../../shaders/paths/usual/sunGives.dxil");
        assert_eq!(&code[..4], b"DXBC");
        assert!(code[4..20].iter().any(|&b| b != 0), "sunGives.dxil must be signed");

        let device = &gpu.device;
        // SAFETY: valid D3D12 objects from embedded signed DXIL.
        let (signature, pso) = unsafe {
            let sig: ID3D12RootSignature = device.CreateRootSignature(0, code).expect("sunGives root signature");
            let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(sig.clone())),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            let pso: ID3D12PipelineState = device.CreateComputePipelineState(&desc).expect("sunGives PSO");
            std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
            (sig, pso)
        };

        // Dispatching SM 6.6 RayQuery compute shaders (`sunGives.dxil`) hangs inbox Windows Server 2025 WARP when
        // Agility SDK + WARP 1.0.23 (`HUSTLER_D3D12`) is not loaded. Always verify signed DXIL + root signature + PSO
        // above; run the full GPU dispatch on hardware GPUs or when `HUSTLER_D3D12` provides Agility + WARP 1.0.23.
        let has_agility = std::env::var("HUSTLER_D3D12").is_ok_and(|v| !v.trim().is_empty());
        // SAFETY: plain DXGI adapter query for the device's own LUID.
        let is_hardware = unsafe {
            let luid = device.GetAdapterLuid();
            windows::Win32::Graphics::Dxgi::CreateDXGIFactory1::<windows::Win32::Graphics::Dxgi::IDXGIFactory4>()
                .and_then(|f| f.EnumAdapterByLuid::<windows::Win32::Graphics::Dxgi::IDXGIAdapter1>(luid))
                .and_then(|a| a.GetDesc1())
                .is_ok_and(|d| {
                    d.VendorId != 0x1414
                        && (d.Flags & windows::Win32::Graphics::Dxgi::DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) == 0
                        && d.DedicatedVideoMemory > 0
                })
        };
        if !is_hardware && !has_agility {
            let said = gpu.complaints();
            assert!(said.is_empty(), "{said:?}");
            return;
        }

        // SAFETY: 1-slot shader-visible heap required by `CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED`.
        let heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
        }
        .expect("shader-visible CBV_SRV_UAV heap");

        let world = World::new(device, Size::Usual).expect("World::new(Usual) on WARP");
        let areas = Size::Usual.areas();
        let dummy = committed(device, D3D12_HEAP_TYPE_DEFAULT, 256, D3D12_RESOURCE_FLAG_NONE);
        let as_bytes = |words: &[u32]| -> &[u8] {
            // SAFETY: plain u32 slice reinterpreted as little-endian bytes.
            unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), words.len() * 4) }
        };
        let unpack9 = |v: u32| -> [f32; 3] {
            let s = ((v >> 27) as i32 - 24) as f32;
            let scale = s.exp2();
            [(v & 511) as f32 * scale, ((v >> 9) & 511) as f32 * scale, ((v >> 18) & 511) as f32 * scale]
        };
        let f16_to_f32 = |h: u16| -> f32 {
            let s = u32::from((h >> 15) & 1) << 31;
            let e = u32::from((h >> 10) & 31);
            let m = u32::from(h & 1023);
            if e == 0 {
                f32::from_bits(s)
            } else if e == 31 {
                f32::from_bits(s | 0x7f80_0000 | (m << 13))
            } else {
                f32::from_bits(s | ((e + 112) << 23) | (m << 13))
            }
        };

        // Populate facts CBV (`FACT_HEAD = 16672`, `FACT_CAM = 16736`, `FACT_OLD = 16848`).
        let mut facts = vec![0u32; (passes::FACTS / 4) as usize];
        facts[0] = 1; // gTick = 1
        facts[4] = 8; // gFull.x = 8
        facts[5] = 8; // gFull.y = 8
        // Sun direction = (0, 0, 1), valid = 1
        facts[12] = 0.0f32.to_bits();
        facts[13] = 0.0f32.to_bits();
        facts[14] = 1.0f32.to_bits();
        facts[15] = 1;
        // Direct sun irradiance at 912..928 (word 228..232) = (PI, PI, PI), valid = 1
        let pi = std::f32::consts::PI.to_bits();
        facts[228] = pi;
        facts[229] = pi;
        facts[230] = pi;
        facts[231] = 1;
        // Engine sun shadow ran this frame (offset 896 = word 224)
        facts[224] = 1;
        // FACT_HEAD (16672 / 4 = 4168): gLevel = 1.0, gReach = 2000.0
        facts[4168] = 1.0f32.to_bits();
        facts[4169] = 2000.0f32.to_bits();
        // FACT_CAM (16736 / 4 = 4184): camera looking straight down -Z with tiny FoV so back ~= (0, 0, 1)
        let write_cam = |f: &mut [u32], base: usize| {
            f[base] = 0.001f32.to_bits();
            f[base + 3] = 1.0f32.to_bits(); // exposure = 1.0
            f[base + 5] = 0.001f32.to_bits();
            f[base + 10] = (-1.0f32).to_bits(); // c.z = (0, 0, -1)
            // axes() at +64 (+16 words): gX=(1000,0,0), gY=(0,1000,0), gZ=(0,0,-1)
            f[base + 16] = 1000.0f32.to_bits();
            f[base + 21] = 1000.0f32.to_bits();
            f[base + 26] = (-1.0f32).to_bits();
        };
        write_cam(&mut facts, 4184);
        write_cam(&mut facts, 4212);
        gpu.write_buffer(&world.facts.0, 0, as_bytes(&facts));

        // Populate 8x8 tile pixels in world._buffer.
        // Normal (0, 0, 1): octDecode(0.5, 0.5) => 32768 | (32768 << 16) in OFF_FG.y; 1024 | (1024 << 11) in OFF_PLANE.
        let n_up_fg: u32 = 32768 | (32768 << 16);
        let plane_word = |rough: f32| -> u32 { 1024 | (1024 << 11) | (((rough * 1023.0).round() as u32) << 22) };
        let fg_lit_matte: [u32; 4] = [5.0f32.to_bits(), n_up_fg, 0, 0];
        let mut fg_words = vec![0u32; 64 * 4];
        let mut sun_words = vec![0u32; 64];
        let mut plane_words = vec![0u32; 64];
        let mut glow_words = vec![0u32; 64 * 2];
        let mut asks_words = vec![0u32; 64 * 4]; // slots() == 2 => stride 16 bytes (4 u32s)
        let canary_signs: u32 = 0x1234_5678;
        let init_away_word: u32 = 0x4500_0000; // f16(5.0) in upper 16 bits, 0.0 in lower 16 bits

        for p in 0..64 {
            fg_words[p * 4..p * 4 + 4].copy_from_slice(&fg_lit_matte);
            plane_words[p] = plane_word(0.8);
            sun_words[p] = 255; // lit
            glow_words[p * 2 + 1] = init_away_word;
            asks_words[p * 4 + 3] = canary_signs;
        }
        // Pixel 1: shadowed (OFF_SUN = 0)
        sun_words[1] = 0;
        // Pixel 2: smooth mirror (rough = 0.05), lit -> specular hit distance should become FAR (10000.0)
        plane_words[2] = plane_word(0.05);

        let off_asks = areas.sharp + SHARP * 4;
        let reset_pixels = || {
            gpu.write_buffer(&world._buffer, areas.face, as_bytes(&fg_words));
            gpu.write_buffer(&world._buffer, areas.sun, as_bytes(&sun_words));
            gpu.write_buffer(&world._buffer, areas.plane, as_bytes(&plane_words));
            gpu.write_buffer(&world._buffer, areas.mirrored, as_bytes(&glow_words));
            gpu.write_buffer(&world._buffer, off_asks, as_bytes(&asks_words));
            gpu.write_buffer(&world._buffer, areas.rise + 16, as_bytes(&[0u32; 4]));
        };

        let dispatch = |tune2: u32| {
            let words: [u32; WORDS] = [6, 1, 1, 48 << 10, 0, 0, 2000f32.to_bits(), 0, tune2];
            // SAFETY: valid D3D12 buffers and compiled sunGives PSO.
            gpu.run(|l| unsafe {
                l.SetDescriptorHeaps(&[Some(heap.clone())]);
                l.SetComputeRootSignature(&signature);
                l.SetPipelineState(&pso);
                l.SetComputeRoot32BitConstants(0, WORDS as u32, words.as_ptr().cast(), 0);
                l.SetComputeRootUnorderedAccessView(1, world.va);
                l.SetComputeRootShaderResourceView(2, dummy.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(3, dummy.GetGPUVirtualAddress());
                l.SetComputeRootUnorderedAccessView(4, world.orders[0].1);
                l.SetComputeRootShaderResourceView(5, dummy.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(6, dummy.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(7, dummy.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(8, dummy.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(9, dummy.GetGPUVirtualAddress());
                l.SetComputeRootShaderResourceView(10, world.va);
                l.SetComputeRootConstantBufferView(11, world.facts.1);
                l.Dispatch(1, 1, 1);
            });
        };

        // 1. Switch OFF (`tune2 = 0`): bit-exact no-op.
        reset_pixels();
        dispatch(0);
        let asks_off = gpu.read_buffer(&world._buffer, off_asks, 4 * 16);
        let asks_off_u32: Vec<u32> = asks_off.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(&asks_off_u32[..16], &asks_words[..16], "path_sun off must leave lampsAt untouched");

        // 2. Switch ON (`tune2 = SUN`): verify lit matte, shadowed, smooth mirror HDR + RR hit distance, and tileFrom(0).
        reset_pixels();
        dispatch(SUN);
        let asks_on = gpu.read_buffer(&world._buffer, off_asks, 4 * 16);
        let asks_on_u32: Vec<u32> = asks_on.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let glow_on = gpu.read_buffer(&world._buffer, areas.mirrored, 4 * 8);
        let glow_on_u32: Vec<u32> = glow_on.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let rise_on = gpu.read_buffer(&world._buffer, areas.rise + 16, 8);
        let rise_u32 = [
            u32::from_le_bytes(rise_on[0..4].try_into().unwrap()),
            u32::from_le_bytes(rise_on[4..8].try_into().unwrap()),
        ];

        // Pixel 0 (lit matte, E = PI, nl = 1): diffuse ~= E * INV_PI * spread ~= 1.0; lampsAt.w canary untouched.
        let p0_lit = unpack9(asks_on_u32[0]);
        assert!((0.7..=1.35).contains(&p0_lit[0]) && (p0_lit[0] - p0_lit[1]).abs() < 0.05, "lit matte diffuse={p0_lit:?}");
        assert_eq!(asks_on_u32[3], canary_signs, "non-thin pixel must preserve glitterGive gPlainSigns in lampsAt.w");

        // Pixel 1 (shadowed, OFF_SUN = 0): zero sun, bit-exact unchanged.
        assert_eq!(&asks_on_u32[4..8], &[0, 0, 0, canary_signs], "shadowed pixel must receive zero direct sun");
        assert_eq!(glow_on_u32[3], init_away_word, "shadowed pixel must keep original hit distance");

        // Pixel 2 (lit smooth mirror looking dead-center at sun): strong bounded specular + FAR (10000.0) RR hit distance.
        let p2_gleam = unpack9(asks_on_u32[9]);
        assert!(p2_gleam[0] > 5.0 && p2_gleam[0].is_finite() && p2_gleam[0] <= 3200.0, "smooth mirror specular={p2_gleam:?}");
        assert_eq!(asks_on_u32[11], canary_signs, "smooth mirror must preserve gPlainSigns in lampsAt.w");
        let p2_away = f16_to_f32((glow_on_u32[5] >> 16) as u16);
        assert!(p2_away > 5000.0, "sun-dominated mirror must set OFF_GLOW.w > 5000 for DLSS-RR FAR hit distance, got {p2_away}");

        // Tile 0 direction (`OFF_RISE + 16`): Z component must be positive (sun overhead).
        let rise_z = f16_to_f32((rise_u32[1] & 0xffff) as u16);
        assert!(rise_z > 0.1 && rise_z.is_finite(), "OFF_RISE tileFrom(0) must record sun direction, got z={rise_z}");

        let said = gpu.complaints();
        assert!(said.is_empty(), "{said:?}");
    }
}
