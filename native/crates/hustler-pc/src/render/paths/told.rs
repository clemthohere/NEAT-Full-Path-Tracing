//! What the passes counted, now and then, for the log.
use std::sync::{LazyLock, Mutex, PoisonError};

use windows::Win32::Graphics::Direct3D12::*;

use super::{GONE, Size};
use crate::render::rays::own_buffer;
use crate::render::sheet;

/// What `notes` of `shaders/paths/trace.hlsl` writes, and after how many frames it is asked for again.
pub(super) const BYTES: u64 = THEIRS_AT as u64 + 256;
const THEIRS_AT: usize = WORST_AT + 96 + 128;
const WORST_AT: usize = SAID_AT + super::SAID as usize * 32;
const SAID_AT: usize = PARTS_END + super::GLOWN as usize * 16;
const PARTS_END: usize = 5120 + (super::COMPARED * super::COMPARED_SIZE) as usize;
fn every() -> u64 {
    if places().is_some() || super::referred() { 120 } else { 600 }
}

struct Notes {
    written: ID3D12Resource,
    va: u64,
    back: ID3D12Resource,
    /// The frame they were asked for in, until they are read.
    asked: Option<u64>,
    last: u64,
}

static NOTES: Mutex<Option<Notes>> = Mutex::new(None);

/// Where this frame's notes go; none: it is not their time.
pub(crate) fn due(device: &ID3D12Device, now: u64) -> Option<u64> {
    let mut notes = NOTES.lock().unwrap_or_else(PoisonError::into_inner);
    if notes.is_none() {
        let written = own_buffer(device, BYTES).ok()?;
        // SAFETY: a live buffer.
        let va = unsafe { written.GetGPUVirtualAddress() };
        // (The first come after a second: by then what the light remembers has filled.)
        *notes = Some(Notes { written, va, back: sheet::buffer(device, BYTES, D3D12_HEAP_TYPE_READBACK).ok()?, asked: None, last: now.saturating_sub(every() - 60) });
    }
    let n = notes.as_mut()?;
    (n.asked.is_none() && now >= n.last + every()).then(|| {
        (n.asked, n.last) = (Some(now), now);
        n.va
    })
}

/// They were written in this list: they are brought to where they can be read.
pub(crate) fn fetch(list: &ID3D12GraphicsCommandList7) {
    let notes = NOTES.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(n) = notes.as_ref() else { return };
    let turn = |before: bool| {
        let one = [D3D12_GLOBAL_BARRIER {
            SyncBefore: if before { D3D12_BARRIER_SYNC_COMPUTE_SHADING } else { D3D12_BARRIER_SYNC_COPY },
            SyncAfter: if before { D3D12_BARRIER_SYNC_COPY } else { D3D12_BARRIER_SYNC_COMPUTE_SHADING },
            AccessBefore: if before { D3D12_BARRIER_ACCESS_UNORDERED_ACCESS } else { D3D12_BARRIER_ACCESS_COPY_SOURCE },
            AccessAfter: if before { D3D12_BARRIER_ACCESS_COPY_SOURCE } else { D3D12_BARRIER_ACCESS_UNORDERED_ACCESS },
        }];
        let group = [D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: one.as_ptr() } }];
        // SAFETY: an open list; the barrier lives for the call.
        unsafe { list.Barrier(&group) };
    };
    turn(true);
    // SAFETY: two buffers of this size that are never freed.
    unsafe { list.CopyBufferRegion(&n.back, 0, &n.written, 0, BYTES) };
    turn(false);
}

/// A frame ended: what has come by now is said.
pub(super) fn frame(now: u64) {
    compare_frame(now);
    let mut notes = NOTES.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(n) = notes.as_mut().filter(|n| n.asked.is_some_and(|asked| now >= asked + GONE)) else { return };
    n.asked = None;
    let mut words = [0u32; BYTES as usize / 4];
    let mut place = std::ptr::null_mut();
    // SAFETY: a buffer for reading of this size, which the card is through with.
    unsafe {
        if n.back.Map(0, None, Some(&mut place)).is_err() {
            return;
        }
        std::ptr::copy_nonoverlapping(place.cast::<u32>(), words.as_mut_ptr(), words.len());
        n.back.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
    }
    say(&words);
}

fn say(words: &[u32]) {
    let word = |at: usize| words[at / 4];
    let real = |at: usize| f32::from_bits(word(at));
    let three = |at: usize| [real(at), real(at + 4), real(at + 8)];
    /// OFF_LOOK of `shaders/paths/shared.hlsli`, 640 bytes behind OFF_PATH, which lies at 1024 here.
    const LOOK: usize = 1024 + 640;
    tracing::info!(
        tick = word(0),
        near = real(8),
        picture = ?[word(16), word(20)],
        exposure = real(28),
        level = real(124),
        records = ?[word(32), word(36), word(40), word(44)],
        sun = ?three(48),
        sun_on = word(60),
        sun_rgb = ?three(64),
        // (How wide its disc is, clear and behind clouds, and how much they let through at the camera.)
        sun_wide = ?[real(928).sqrt(), real(932).sqrt()],
        sun_through = real(380),
        lamps = word(76),
        // (Counted by "lampsCopy", OFF_LOOK: of the lamp's word at 24 the bits 0x20000 and 0x4000000.)
        lamps_for_people_alone = word(LOOK),
        lamps_not_for_people = word(LOOK + 4),
        // (Within 20 m, by why they throw no shadow without path tracing: those at 0 and 16 throw one.)
        lamps_near_by_shadow = ?&words[(LOOK + 16) / 4..(LOOK + 144) / 4],
        lamp_tick = word(92),
        sky_tick = word(96),
        camera = ?three(80),
        rays = word(384),
        sky = word(388),
        looks = word(392),
        // (What mirrors met, and how much of it the last picture showed.)
        mirrored = ?[word(400), word(404)],
        // (Ways of light that ended where it shows something matte: OFF_SHOWN.)
        lit_by_picture = word(2544),
        // (Spots of what glows and of what only the picture shows, and how many of the picture's ways went where one is: OFF_CNT.)
        glowing = ?[word(408) & 0xffff, word(408) >> 16, word(412)],
        // (Rays that came through glass; panes that throw the sun about, and how many pixels asked one: OFF_CNT.)
        through_glass = word(416),
        thrown = ?[word(424), word(420)],
        cells = ?[word(2176), word(2180)],
        // ("toDo" of `shaders/paths/stages.hlsl`: OFF_CNT.)
        go_on = format_args!("{} near, {} mirrors', {} by the day, {} unknown, {} mirror themselves, {} of cells", word(396), word(428), word(432), word(436), word(440), word(444)),
        "path tracing: a frame"
    );
    // The numbers of the engine's views it goes by, and since which tick (0: that is not said). Those from 606788 on were made for one draw and are
    // anybody's some frames later (`stands` of `shaders/paths/trace.hlsl`).
    tracing::info!(
        tick = word(0),
        records = ?[word(32), word(40)],
        records_of_the_sun = ?[word(776), word(1024 + 592)],
        materials = ?[word(976), word(944), word(952), word(960), word(968), word(1024 + 484), word(1024 + 568), word(2224)],
        worn = ?[word(2240), word(2244), word(2248), word(2252), word(2256), word(2260)],
        series = ?[word(2228), word(2232)],
        trees = ?[word(2264), word(2268), word(2236)],
        // (How thin the plants in the picture are on the whole: OFF_LEAVES.)
        leaves_thin = real(1024 + 584),
        // (Curtains and the like, by their material and what lets how much through: OFF_SHEETS.)
        sheets = ?sheets(&words[2448 / 4..2448 / 4 + 24]),
        of_the_sun_and_lamps = ?[word(868), word(872)],
        "path tracing: views of the engine's"
    );
    // (OFF_WRONG, by what each was to be: "looked" of `shaders/paths/trace.hlsl`; the kinds are those of `render/views.rs`.)
    let wrong = ["records", "corners", "vertices", "normals", "cut", "colour", "row", "lamp", "list"].iter().enumerate().map(|(i, what)| (what, word(2368 + 8 * i), word(2372 + 8 * i)));
    let wrong: Vec<String> = wrong.filter(|w| w.1 != 0).map(|(what, times, last)| format!("{times} as {what}, the last {} of kind {}", last & 0xff_ffff, last >> 24)).collect();
    if !wrong.is_empty() {
        tracing::info!(tick = word(0), wrong = ?wrong, "path tracing: views of another kind than they are read as");
    }
    if word(2368 + 72) != 0 {
        tracing::info!(tick = word(0), material = word(2368 + 72) >> 22, head = format_args!("{:#x}", word(2368 + 72)), triangle = word(2368 + 76), "path tracing: a thing with a picture, but without a list of corners");
    }
    let amiss = amiss(&words[2560 / 4..2560 / 4 + 48 * 4]);
    if !amiss.is_empty() {
        tracing::info!(tick = word(0), amiss = ?amiss, "path tracing: things whose pictures are none, since the last time");
    }
    let glows = glows(&words[PARTS_END / 4..PARTS_END / 4 + super::GLOWN as usize * 4]);
    if !glows.is_empty() {
        tracing::info!(tick = word(0), glows = ?glows, "path tracing: what glows, by its rule and in the picture, since the last time");
    }
    let bare = bare(&words[3648 / 4..3648 / 4 + 6 * 16]);
    if !bare.is_empty() {
        tracing::info!(tick = word(0), bare = ?bare, "path tracing: things without a list of pictures, since the last time");
    }
    of_blue_alone(words);
    // The passes' own counters, from here on ([`shaders/paths/shared.hlsli`], OFF_PATH).
    const PATH: usize = 1024;
    let mean = |at: usize| word(PATH + at) as f32 / (word(PATH + 472).max(1) as f32 * 4096.0);
    let numbers = |at: usize| (0..512).filter(|n| word(at + n / 32 * 4) >> (n % 32) & 1 != 0).collect::<Vec<usize>>();
    // Of a kilometre of air, red, green and blue ("airKnown").
    let air = |at: usize| [word(at) as u16, (word(at) >> 16) as u16, word(at + 4) as u16].map(half);
    let taken: u32 = (0..32).map(|i| word(PATH + 4 * i).count_ones()).sum();
    tracing::info!(
        whole = word(PATH + 392),
        lamps_theirs = word(PATH + 508),
        lamps_placed = word(PATH + 504),
        lamps_taken = taken,
        light_theirs = mean(464),
        light_ours = mean(468),
        mirrored_theirs = mean(476),
        mirrored_ours = mean(480),
        paint = word(PATH + 512),
        // (Of those: where water is the second layer, and where a varnish under water is.)
        wet = ?[word(PATH + 596) & 0xffff, word(PATH + 596) >> 16],
        woven = word(PATH + 548),
        velvet = word(PATH + 552),
        see_through = word(PATH + 564),
        glass = ?[word(PATH + 600), word(PATH + 612)],
        water = ?[word(PATH + 460), word(PATH + 500)],
        air_near = ?air(2196),
        air_far = ?air(2208),
        // ("airKnown": the haze itself; "skySeen": the sky just over the horizon and overhead, without the haze before it and as mirrors see it.)
        haze_light = real(2204),
        // (OFF_COVER, "cover": how much of the light from around the picture's places keep; where the rule turns to its second colour, how high it reaches and how strong it
        // is; that colour, how far above the ground it begins, the colour near by; the least and the greatest height of the ground.)
        cover = word(PATH + 904) as f32 / (word(PATH + 908).max(1) as f32 * 4096.0),
        cover_rule = ?[832, 836, 840, 844, 848, 852, 856, 860, 864, 868, 872].map(|at| real(PATH + at)),
        cover_ground = ?[real(PATH + 896), real(PATH + 900)],
        // (OFF_HAZY: of the engine's lamps in its haze, what of that is taken away for what stands before them, and what ours adds; with "path_fine" alone.)
        haze_lamps = ?[800, 804, 808].map(|at| word(PATH + at) as f32 / (word(PATH + 812).max(1) as f32 * 4096.0)),
        // (How much more light it sends on than to the sides.)
        haze_forward = real(2216),
        // (So many metres before the camera walls and streets shine in the haze by the engine's own rays, ours come behind that: "oursInHaze".)
        haze_theirs = real(2220),
        sky_low = ?[real(PATH + 620), real(PATH + 624)],
        sky_high = ?[real(PATH + 628), real(PATH + 632)],
        // (OFF_SIDES: how light the sky makes a white place that looks up, by all of it and by the middles of its parts; walls that look east, west, north and south.)
        sky_up = ?[real(PATH + 928), real(PATH + 932)],
        sky_walls = ?[944, 948, 952, 956].map(|at| real(PATH + at)),
        materials_without_a_rule = ?numbers(PATH + 1088),
        // (OFF_SHINES: in the last picture, where a mirror asked it.)
        materials_that_shone = ?numbers(2304),
        // (OFF_GLOSS: met in a mirror or by light, and taken for matte.)
        materials_taken_for_matte = ?numbers(3584),
        "path tracing: what it found"
    );
    // (OFF_THEIRS, "theirHaze": the engine's haze on the ways of light, by the rule's own numbers, and what it does to the sky's.)
    if word(THEIRS_AT + 4) == 1 {
        let four = |row: usize| [0, 4, 8, 12].map(|at| real(THEIRS_AT + 16 * row + at));
        tracing::info!(
            tick = word(0),
            since = word(THEIRS_AT),
            // (How high it reaches; the way of the first step; the ball it lies on; the farthest it is looked at.)
            ends = ?four(1),
            // (The ball's middle; how far it is to the sky; how high the water stands.)
            ball = ?four(2),
            // (How much of it counts: by the way's length, and by how far the place is from the camera; a factor and what is added.)
            counts = ?four(3),
            // (Of the sky at places near the camera, and up to where; of what a ray hits, by how far that is.)
            near = ?four(4),
            sky_times = real(THEIRS_AT + 16 * 5 + 12),
            // (Fog by its height: what it sends on, with how much of the sky shines in it; what it takes, with how much of the sun the clouds let through; the two layers.)
            fog_sends = ?four(6),
            fog_takes = ?four(7),
            layers = ?[four(8), four(9)],
            // (With what there is of fog in hollows, and of drifts.)
            sun = ?four(10),
            sky = ?four(11),
            // (For a place 10 m from the camera and one 60 m away, a level way north and one straight up: what is left of the sky's light, what the haze sends itself, that light, and how much of it counts there.)
            near_by = ?[four(12), four(13)],
            far_off = ?[four(14), four(15)],
            "path tracing: the haze on the ways of light"
        );
    }
    // (OFF_TRUTH: of this frame or, with the other tick, the last one.)
    let half = PATH + 1024 + 32 * (word(0) as usize & 1);
    if word(half + 16) == word(0) && word(half + 4) != 0 {
        tracing::info!(
            tick = word(0),
            frames = word(half + 12),
            // (To a pixel, of each kind of way it has; the lamps are asked twice a frame.)
            ways = word(half + 12) * word(half + 20),
            pixels = word(half + 4),
            rays = word(half + 8),
            // (What chance alone may still make of the mean pixel's light, one time in three more than that.)
            off_by = word(half) as f32 / (word(half + 4) as f32 * 256.0),
            "path tracing: the reference"
        );
        let parts = &words[5120 / 4..];
        let [light, mirrored, kept, lamps] = [[1, 2], [3, 4], [6, 5], [7, 3]].map(|[a, b]| compared(parts, |p| [p[a], p[b]]));
        tracing::info!(tick = word(0), ?light, ?mirrored, "path tracing: how much of the reference's light ours has (and how much that is), in 8 x 6 parts of the picture");
        tracing::info!(tick = word(0), ?kept, ?lamps, "path tracing: what the bound leaves of all that mirrors' rays bring, and how much of what ours mirror is lamps' highlights, in the same parts");
        // (What bounces is all of the reference's light but the lamps'.)
        let bounced = |p: &[f64]| (p[2] - p[16]).max(0.0);
        let [found, sky, bounded, shared] = [[8, 2], [9, 15], [10, 8], [11, 2]].map(|[a, b]| compared(parts, |p| [p[a], if b == 2 { bounced(p) } else { p[b] }]));
        let [back, narrow, lamps, cells] = [
            compared(parts, |p| [p[12], bounced(p)]),
            compared(parts, |p| [p[14], p[11] + p[12]]),
            compared(parts, |p| [p[13], p[16]]),
            compared(parts, |p| [p[17], p[18]]),
        ];
        tracing::info!(tick = word(0), ?found, ?sky, "path tracing: step by step in the same parts, all of the light that bounces: what our rays find of it, and of the sky that is met at once");
        tracing::info!(tick = word(0), ?bounded, ?shared, "path tracing: what the bound leaves of what they find; what is there of the reference's when the ways were shared");
        tracing::info!(tick = word(0), ?back, ?narrow, "path tracing: what is given back; what the measure of narrow places leaves of both");
        tracing::info!(tick = word(0), ?lamps, ?cells, "path tracing: the lamps; what the light cache says of the light its first ways meet");
        let shared = compared(parts, |p| [p[19], p[4]]);
        tracing::info!(tick = word(0), ?shared, "path tracing: how much of what the reference mirrors is there of rays once the pixels around have shared them");
        let said = said(&words[SAID_AT / 4..SAID_AT / 4 + super::SAID as usize * 8]);
        tracing::info!(tick = word(0), ?said, "path tracing: what the light cache says of what the reference's first ways meet, by material");
        if let Some(worst) = worst(&words[WORST_AT / 4..WORST_AT / 4 + 24]) {
            tracing::info!(tick = word(0), worst, "path tracing: where the light cache has most light that comes straight, and the reference finds none");
        }
        let why = why(&words[WORST_AT / 4 + 24..WORST_AT / 4 + 56]);
        tracing::info!(tick = word(0), ?why, "path tracing: why the light cache says something else than the reference finds, by whose place its cells are lit at");
    }
    met(words);
}

/// Two parts of the picture, each from its left and upper edge to its right and lower one, as two words of two numbers of 16 bits: what light meets on
/// its way to eight places in each is said with the rest, every other time to the brightest of some places around each. `LARP_PATH_ASK=0.79,0.5,0.88,0.55;0.8,0.9,0.95,0.97`, in parts of the picture's width and height.
/// A scene names others with `set ask_light`.
pub(super) fn places() -> Option<[[u32; 2]; 2]> {
    *ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether anybody may ask that while this runs: only then is there a program for it.
pub(super) fn may_be_asked() -> bool {
    ["LARP_SCENE", "LARP_PATH_ASK"].iter().any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

/// The sizes the reference's program is made for with all others, before play as well (`LARP_PATH_REFERENCE=usual`, `large` or `usual,large`). It takes the driver
/// a minute and more; without that a scene that asks for the reference waits for it in each start that ends before it is there.
pub(super) fn reference_is_ready_for(size: Size) -> bool {
    std::env::var("LARP_PATH_REFERENCE").is_ok_and(|said| said.split(',').any(|word| word.trim().eq_ignore_ascii_case(&format!("{size:?}"))))
}

static ASKED: LazyLock<Mutex<Option<[[u32; 2]; 2]>>> = LazyLock::new(|| Mutex::new(std::env::var("LARP_PATH_ASK").ok().and_then(|said| parts(&said))));

pub(crate) fn ask(value: &str) -> Result<(), String> {
    let asked = if value == "off" { None } else { Some(parts(value).ok_or("it is `off` or LEFT,TOP,RIGHT,BOTTOM;LEFT,TOP,RIGHT,BOTTOM in parts of the picture")?) };
    *ASKED.lock().unwrap_or_else(PoisonError::into_inner) = asked;
    Ok(())
}

fn parts(said: &str) -> Option<[[u32; 2]; 2]> {
    let one = |part: &str| {
        let edges: Vec<u32> = part.split(',').map_while(|v| v.trim().parse::<f32>().ok()).map(|v| (v.clamp(0.0, 1.0) * 65535.0) as u32).collect();
        let &[left, top, right, bottom] = edges.as_slice() else { return None };
        Some([left | top << 16, right | bottom << 16])
    };
    let mut parts = said.split(';');
    let first = one(parts.next()?)?;
    Some([first, parts.next().map_or(Some(first), one)?])
}

/// The strongest light of nearly nothing but blue since the last time: of the lamps, of the light cache and of the haze (`OFF_PURE` of
/// `shaders/paths/shared.hlsli`, which lies at 3328 here).
fn of_blue_alone(words: &[u32]) {
    let word = |at: usize| words[(3328 + at) / 4];
    let real = |at: usize| f32::from_bits(word(at));
    let three = |at: usize| [real(at), real(at + 4), real(at + 8)];
    // (Many write at a time, and what one said may lie beside what another did.)
    let whole = |key: usize, again: usize| word(key) == word(again);
    if word(0) != 0 {
        tracing::info!(
            tick = word(4),
            strength = real(0),
            number = word(12),
            kind = word(8) >> 30,
            of_a_vehicle = word(8) & 0xC2_0000 != 0,
            word = format_args!("{:#x}", word(8)),
            light = ?three(16),
            size = real(28).max(0.0).sqrt(),
            at = ?three(32),
            bounces = real(44),
            "path tracing: the strongest lamp of blue alone, since the last time"
        );
    }
    if word(48) != 0 {
        tracing::info!(
            tick = word(52),
            strength = real(48),
            // (As the picture shows it, by its usual light.)
            of_the_usual = real(48) * real(76) / std::f32::consts::PI,
            sure = half(word(56) as u16),
            // (Where the brightest way from there ended: 1023 the sky.)
            material = word(60),
            away = half((word(56) >> 16) as u16),
            way = format_args!("{:#x}", word(92)),
            straight = ?three(64),
            else_ = ?three(80),
            at = ?three(96),
            whole = whole(48, 108),
            "path tracing: the strongest light of blue alone on a place, since the last time"
        );
    }
    if word(112) != 0 {
        let from = ["nothing", "what glows", "what the cache has there", "the sun or a lamp"];
        tracing::info!(
            tick = word(120),
            // (Of the most one way may bring.)
            of_the_bound = real(112),
            // (Cells, each time they got light.)
            above_half = word(116),
            light = ?three(128),
            age = real(140),
            usual = real(156),
            exposure = real(172),
            at = ?three(160),
            way_brought = ?three(144),
            from = from[(word(124) & 3) as usize],
            material = word(124) >> 8,
            ended = ?three(176),
            whole = whole(112, 188),
            cache_straight = real(192),
            cache_else = real(196),
            "path tracing: the strongest light of blue alone in the haze, since the last time"
        );
    }
}

/// Row by row how much one sum is of another in each part of the picture, and in brackets a pixel's part of that other, exposed (`OFF_PARTS` of
/// `shaders/paths/shared.hlsli`: which sum is which).
fn compared(words: &[u32], of: impl Fn(&[f64]) -> [f64; 2]) -> Vec<String> {
    const EACH: usize = super::COMPARED_SIZE as usize / 4;
    let one = |p: &[u32]| {
        if p[0] == 0 {
            return "-".to_owned();
        }
        let p: Vec<f64> = p.iter().map(|&n| f64::from(n)).collect();
        let [ours, all] = of(&p);
        format!("{:.2} ({:.3})", ours / all.max(1.0), all / 32.0 / p[0])
    };
    words[..super::COMPARED as usize * EACH].chunks_exact(8 * EACH).map(|row| row.chunks_exact(EACH).map(one).collect::<Vec<_>>().join(", ")).collect()
}

/// What glows, those that most rays met first: how bright by its rule (0 if none gives it light) and in the picture (`OFF_GLOWN` of `shaders/paths/shared.hlsli`).
fn glows(rows: &[u32]) -> Vec<String> {
    let half = rows.len() / 8;
    let mut rows: Vec<_> = rows.chunks_exact(4).enumerate().filter(|(_, r)| r[1] != 0).collect();
    rows.sort_by_key(|(_, r)| std::cmp::Reverse(r[1]));
    let one = |(i, r): &(usize, &[u32])| {
        let mean = |sum: u32| f64::from(sum) / 16.0 / f64::from(r[1]);
        format!("{}{}: {:.2} by its rule, {:.2} in the picture, {} rays", r[0].wrapping_sub(1), if *i >= half { " far away" } else { "" }, mean(r[2]), mean(r[3]), r[1])
    };
    rows.iter().take(24).map(one).collect()
}

/// Of the materials the reference's ways meet first, those that send most light on: how much of that comes straight and how much from around, as the light cache says and
/// as the reference finds (`OFF_SAID` of `shaders/paths/shared.hlsli`).
fn said(rows: &[u32]) -> Vec<String> {
    let mut rows: Vec<_> = rows.chunks_exact(8).filter(|r| r[1] != 0).collect();
    rows.sort_by_key(|r| std::cmp::Reverse(u64::from(r[2]) + u64::from(r[3])));
    let one = |r: &&[u32]| {
        let mean = |sum: u32| f64::from(sum) / 256.0 / f64::from(r[1]);
        format!("{}: {:.3} + {:.3} said, {:.3} + {:.3} found, {} ways", r[0].wrapping_sub(1), mean(r[2]), mean(r[3]), mean(r[4]), mean(r[5]), r[1])
    };
    rows.iter().take(24).map(one).collect()
}

/// The place where what the light cache says of the sun and the lamps is most above what the reference finds there, and why it says so (`OFF_WORST` of
/// `shaders/paths/shared.hlsli`). All light is exposed.
fn worst(r: &[u32]) -> Option<String> {
    if r[0] == 0 || r[1] == 0 {
        return None;
    }
    let f = |i: usize| f32::from_bits(r[i]);
    let bit = |i: usize| r[i] & 1;
    let stands = |i: usize| match f(i) {
        far if far >= 0.0 => format!("material {} {far:.3} m away, met from {}", r[i + 2] & 0xffff, if r[i + 2] >> 16 != 0 { "its front" } else { "behind" }),
        _ => "nothing".to_owned(),
    };
    // ("OFF_PLACE": the lowest bits of a place say whose it is.)
    let whose = format!("{}{}{}", if bit(6) != 0 { "of the other side, " } else { "" }, if bit(7) != 0 { "inner, " } else { "" }, if bit(8) != 0 { "asked by the picture" } else { "asked by other ways" });
    Some(format!(
        "{:.3} too much on material {} at [{:.3}, {:.3}, {:.3}] that faces {:.2?}; its cell is lit at [{:.3}, {:.3}, {:.3}] that faces {:.2?} ({whose}): {:.3} straight + {:.3} around, after {:.0} turns; \
         now there is {:.3}, of it {:.3} thrown, and the sun {}; towards the sun {}, over it {}; {:.1} mm before it are free, {:.1} before the end, which faces the sun by {:.2} as shaded and {:.2} as it lies",
        f(0), r[1] - 1, f(2), f(3), f(4), way(r[5]), f(6), f(7), f(8), way(r[9]), f(10), f(11), half(r[15] as u16), f(13), f(14), if r[12] != 0 { "gets there" } else { "does not" },
        stands(16), stands(17), f(20) * 1000.0, f(21) * 1000.0, f(22), f(23)
    ))
}

/// What the cells of some ways' ends have of the light that comes straight, what their places have now, what the ends have by the same rule, and what the reference
/// finds: where two of these part is what is wrong with the cache (`OFF_WHY` of `shaders/paths/shared.hlsli`). In brackets what of it windows and mirrors throw.
fn why(rows: &[u32]) -> Vec<String> {
    let one = |(r, whose): (&[u32], &str)| {
        let mean = |i: usize, unit: f64| f64::from(r[i]) / unit / f64::from(r[0]);
        let m = |i: usize| mean(i, 256.0);
        format!(
            "{whose}: straight {:.3} kept, {:.3} ({:.3}) there now, {:.3} ({:.3}) here, {:.3} ({:.3}) found; around {:.3} kept, {:.3} found; the sun gets to {:.4} of the places and {:.4} of the ends, which are shaded as they lie by {:.3} ({:.3} before flat things were told from round ones); {} ways",
            m(1), m(2), m(3), m(4), m(5), m(6), m(7), m(8), m(9), mean(10, 1.0), mean(11, 1.0), m(13), m(12), r[0]
        )
    };
    rows.chunks_exact(16).zip(["other ways' places", "the picture's places"]).filter(|(r, _)| r[0] != 0).map(one).collect()
}

/// A way as `packNormal` of `shaders/paths/shared.hlsli` packs it.
fn way(v: u32) -> [f32; 3] {
    let [x, y] = [v & 0xffff, v >> 16].map(|n| n as f32 / 32767.5 - 1.0);
    let z = 1.0 - x.abs() - y.abs();
    let t = (-z).clamp(0.0, 1.0);
    let n = [if x >= 0.0 { x - t } else { x + t }, if y >= 0.0 { y - t } else { y + t }, z];
    let long = n.iter().map(|c| c * c).sum::<f32>().sqrt();
    n.map(|c| c / long)
}

/// What lets light through, as `notes` of `shaders/paths/trace.hlsl` packs it: the material, how thin it is, whether it is the engine's cloth (that says how much
/// comes through, and not how thin it is). "free": how often it hangs in the air, or it is a wall.
fn sheets(rows: &[u32]) -> Vec<String> {
    let one = |v: &u32| {
        let part = (v >> 1 & 127) as f32 / 127.0;
        let number = v >> 16 & 1023;
        let free = (v >> 8 & 255) as f32 / 255.0;
        if v & 1 != 0 { format!("{number}: cloth {:.2}, free {free:.2}", 3.0 * part) } else { format!("{number}: {part:.2}, free {free:.2}") }
    };
    rows.iter().filter(|v| **v != 0).map(one).collect()
}

/// Things a picture of which was no picture, those that most rays came to first (`OFF_AMISS` of `shaders/paths/shared.hlsli`).
fn amiss(rows: &[u32]) -> Vec<String> {
    let mut rows: Vec<_> = rows.chunks_exact(4).filter(|r| r[0] != 0).collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r[0]));
    let one = |r: &&[u32]| {
        let (slot, kind) = (r[2] & 0xff_ffff, r[2] >> 24);
        let shows = if kind == 255 { "that cannot be".to_owned() } else { format!("of kind {kind}") };
        // ("gReads" of `shaders/paths/trace.hlsl`: the first four are what a vehicle has.)
        let which = ["its own", "the coats", "the wear", "a mark", "one of its pictures"].iter().enumerate().filter(|(bit, _)| r[3] >> bit & 1 != 0);
        let which: Vec<&str> = which.map(|w| *w.1).chain((r[3] & 32 != 0).then_some("some had no list")).collect();
        format!("{} rays to material {} (family {}, {:#x}), the last read {slot} {shows}: {}", r[0], r[1] >> 22, r[1] & 7, r[1], which.join(", "))
    };
    rows.iter().take(8).map(one).collect()
}

/// What stands in the records of things that had no list of pictures when a ray met them (`OFF_BARE` of `shaders/paths/shared.hlsli`): one of each sort.
fn bare(rows: &[u32]) -> Vec<String> {
    let one = |r: &[u32]| {
        let kinds = (r[14] & 255, r[14] >> 8 & 255);
        let colour = [0, 8, 16].map(|by| (r[15] >> by & 255) as f32 / 255.0);
        if r[1] & 7 != 1 {
            return format!(
                "{} times material {} (family {}, {:#x}): picture {:#x} of kind {}, palette {:#x} of kind {}, 4 {:#x}, 24 {:#x}, 56 {:#x}, 68 {:08x?}, 88 {:#x}, 100 {:#x}, 104 {:#x}; \
                 colour {colour:.2?}",
                r[0], r[1] >> 22, r[1] & 7, r[1], r[2], kinds.0, r[3], kinds.1, r[4], r[5], r[13], &r[8..12], r[6], r[7], r[12]
            );
        }
        if r[14] >> 16 & 1 != 0 {
            let place = [half(r[4] as u16), half((r[4] >> 16) as u16)];
            return format!(
                "{} times material {} (family {}, {:#x}): picture {:#x} of kind {}, palette {:#x} of kind {}; at {place:.4?} of the picture stands {:08x}, its corner says {:08x} and {:08x}; \
                 instance {:#x}, said {:#x}, rows {:#x} and next {:#x} of {}, its own {:#x}",
                r[0], r[1] >> 22, r[1] & 7, r[1], r[2], kinds.0, r[3], kinds.1, r[8], r[6], r[7], r[9], r[10], r[11], r[5], f32::from_bits(r[13]), r[12]
            );
        }
        format!(
            "{} times material {} (family {}, {:#x}): picture {:#x} of kind {}, palette {:#x} of kind {}, 56 {:#x}, 92 {:#x}, 96 {:#x}, 108 {:#x}, 112 {:#x}; instance {:#x}, said {:#x}, \
             rows {:#x}, cloth {:#x} by {:#x}; colour {colour:.2?}",
            r[0], r[1] >> 22, r[1] & 7, r[1], r[2], kinds.0, r[3], kinds.1, r[4], r[5], r[6], r[7], r[8], r[9], r[10], r[11], r[12], r[13]
        )
    };
    rows.chunks_exact(16).filter(|r| r[0] != 0).map(one).collect()
}

/// What `ask` of `shaders/paths/stages.hlsl` found, a line for each place.
fn met(words: &[u32]) {
    if places().is_none() {
        return;
    }
    // (OFF_MET of `shaders/paths/shared.hlsli` lies at 4096 here.)
    for row in words[1024..1024 + 16 * 16].chunks_exact(16) {
        let two = |i: usize| [half(row[i] as u16), half((row[i] >> 16) as u16)];
        let all = row[0] >> 28 & 3;
        if all != 0 {
            let things = row[7..13].iter().filter(|t| *t >> 30 & 1 != 0).map(|t| {
                let sees = |bit: u32, whom| if t >> bit & 1 != 0 { whom } else { "" };
                let side = if t >> 29 & 1 != 0 { "front" } else { "back" };
                format!("{:.3} m: {} {side} for{}{}{}", half(*t as u16), t >> 16 & 1023, sees(26, " mirrors"), sees(27, " light"), sees(28, " lamps"))
            });
            let ([away, far], [before, off], [share, _]) = (two(3), two(4), two(5));
            tracing::info!(
                at = ?[row[1] & 0xffff, row[1] >> 16],
                from = ["all around", "where it mirrors", "a lamp"][all as usize - 1],
                lamp = row[0] >> 8 & 255,
                lamp_type = row[0] >> 4 & 15,
                behind = row[0] >> 16 & 1,
                gap = (row[0] >> 17 & 127) as f32 / 100.0,
                shadowless = row[0] >> 24 & 15,
                found = row[0] >> 2 & 3,
                gives = f32::from_bits(row[2]),
                of_the_brightest = ?(all != 3).then_some(share),
                ways_to_the_sky = ?(all != 3).then_some(row[5] >> 16),
                // (Which lamp would give the most if nothing were in its way, and how much; 256 more: one behind something thin.)
                brightest = ?(all == 3).then_some((row[5] >> 16, share)),
                away,
                far,
                before,
                off,
                way = format_args!("{:#x}", row[6]),
                light = ?colour(row[13]),
                mirrored = ?(all == 2).then(|| colour(row[14])),
                bounced = ?(all != 2).then(|| colour(row[14])),
                picture = ?colour(row[15]),
                meets = %things.collect::<Vec<_>>().join("; "),
                "path tracing: what light bounces there"
            );
            continue;
        }
        let ([away, far], [glass, solid]) = (two(3), two(4));
        let things = row[7..].chunks_exact(3).filter(|t| t[1] != 0).map(|t| {
            let side = if t[1] >> 30 & 1 != 0 { "far" } else if t[1] >> 31 != 0 { "front" } else { "back" };
            format!("{:.3} m: {} of material {} kind {} ({side}, {:#x})", f32::from_bits(t[0]), t[1] & 0xff_ffff, t[2] >> 22, t[2] & 7, t[2])
        });
        tracing::info!(
            at = ?[row[1] & 0xffff, row[1] >> 16],
            from = match row[0] { 0 => "nothing there", v if v & 2 != 0 => "the sun", v if v >> 8 & 255 == 255 => "no lamp", _ => "a lamp" },
            lamp = row[0] >> 8 & 255,
            gap = (row[0] >> 17 & 127) as f32 / 100.0,
            shadowless = row[0] >> 24 & 15,
            lamp_type = row[0] >> 4 & 15,
            found = row[0] >> 2 & 3,
            would_give = f32::from_bits(row[2]),
            away,
            far,
            glass,
            first_solid = solid,
            of = row[5],
            way = format_args!("{:#x}", row[6]),
            meets = %things.collect::<Vec<_>>().join("; "),
            "path tracing: what light meets"
        );
    }
}

/// A colour as `pack9` of `shaders/paths/path.hlsl` packs it.
fn colour(v: u32) -> [f32; 3] {
    let scale = 2f32.powi((v >> 27) as i32 - 24);
    [0, 9, 18].map(|by| (v >> by & 511) as f32 * scale)
}

/// A number of 16 bits as the programs pack it, none below nothing.
fn half(v: u16) -> f32 {
    let (e, m) = (i32::from(v >> 10 & 31), f32::from(v & 1023) / 1024.0);
    if e == 0 { m * 2f32.powi(-14) } else { (1.0 + m) * 2f32.powi(e - 15) }
}

// ------------------------------------------------------------ compare (Point 0 step 2)
/// 512 material numbers (0..511) plus slot 512 for rays that hit nothing at all (`shaders/paths/compare.hlsl`).
pub(super) const COMPARE_BUCKETS: usize = 513;
const COMPARE_STRIDE_WORDS: usize = 8;
pub(super) const COMPARE_BYTES: u64 = (COMPARE_BUCKETS * COMPARE_STRIDE_WORDS * 4) as u64;
const COMPARE_EVERY: u64 = 60;

struct CompareBuffers {
    gpu: ID3D12Resource,
    va: u64,
    zero: ID3D12Resource,
    back: ID3D12Resource,
    asked: Option<u64>,
    last: u64,
}

static COMPARE_STATE: Mutex<Option<CompareBuffers>> = Mutex::new(None);

/// Handle handed to `passes::Run::light` for one frame's `compare` pass (lazy; 0 bytes VRAM unless `set path_compare on`).
pub(crate) struct CompareJob {
    gpu: ID3D12Resource,
    zero: ID3D12Resource,
    back: ID3D12Resource,
    pub(crate) va: u64,
}

impl CompareJob {
    /// Zeroes the 16 KiB compare accumulator buffer before dispatching `compare.hlsl`.
    ///
    /// # Safety
    /// `list` is open and no prior work is reading or writing `gpu`.
    pub(crate) unsafe fn zero(&self, list: &crate::render::tape::List) {
        let before = D3D12_GLOBAL_BARRIER {
            SyncBefore: super::passes::OURS,
            SyncAfter: D3D12_BARRIER_SYNC_COPY,
            AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
            AccessAfter: D3D12_BARRIER_ACCESS_COPY_DEST,
        };
        let after = D3D12_GLOBAL_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_COPY,
            SyncAfter: super::passes::OURS,
            AccessBefore: D3D12_BARRIER_ACCESS_COPY_DEST,
            AccessAfter: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        };
        super::passes::put(list, &[before]);
        // SAFETY: both buffers are `COMPARE_BYTES` long and live for the frame.
        unsafe { list.CopyBufferRegion(&self.gpu, 0, &self.zero, 0, COMPARE_BYTES) };
        super::passes::put(list, &[after]);
    }

    /// Copies the finished compare accumulators to readback memory.
    ///
    /// # Safety
    /// `list` is open and `compare.hlsl` has finished writing `gpu`.
    pub(crate) unsafe fn fetch(&self, list: &crate::render::tape::List) {
        let before = D3D12_GLOBAL_BARRIER {
            SyncBefore: super::passes::OURS,
            SyncAfter: D3D12_BARRIER_SYNC_COPY,
            AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
            AccessAfter: D3D12_BARRIER_ACCESS_COPY_SOURCE,
        };
        let after = D3D12_GLOBAL_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_COPY,
            SyncAfter: super::passes::OURS,
            AccessBefore: D3D12_BARRIER_ACCESS_COPY_SOURCE,
            AccessAfter: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        };
        super::passes::put(list, &[before]);
        // SAFETY: both buffers are `COMPARE_BYTES` long and live for the frame.
        unsafe { list.CopyBufferRegion(&self.back, 0, &self.gpu, 0, COMPARE_BYTES) };
        super::passes::put(list, &[after]);
    }
}

fn upload_zero(device: &ID3D12Device, bytes: u64) -> Option<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
    let desc = crate::render::space::buffer_desc(bytes, D3D12_RESOURCE_FLAG_NONE);
    let mut r: Option<ID3D12Resource> = None;
    // SAFETY: plain committed upload buffer creation and zero-fill.
    unsafe {
        device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut r).ok()?;
        let r = r?;
        let mut p = std::ptr::null_mut();
        r.Map(0, None, Some(&mut p)).ok()?;
        std::ptr::write_bytes(p.cast::<u8>(), 0, bytes as usize);
        r.Unmap(0, None);
        Some(r)
    }
}

/// Allocates compare buffers on first use and returns a job when a compare sample is due.
pub(crate) fn compare_due(device: &ID3D12Device, now: u64) -> Option<CompareJob> {
    let mut state = COMPARE_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if state.is_none() {
        let gpu = own_buffer(device, COMPARE_BYTES).ok()?;
        // SAFETY: a live buffer.
        let va = unsafe { gpu.GetGPUVirtualAddress() };
        let zero = upload_zero(device, COMPARE_BYTES)?;
        let back = sheet::buffer(device, COMPARE_BYTES, D3D12_HEAP_TYPE_READBACK).ok()?;
        // Run promptly once enabled (2 frames to let `matter.hlsl` populate OFF_THRU after `settings` sets bit 64).
        *state = Some(CompareBuffers { gpu, va, zero, back, asked: None, last: now.saturating_sub(COMPARE_EVERY - 2) });
    }
    let c = state.as_mut()?;
    (c.asked.is_none() && now >= c.last + COMPARE_EVERY).then(|| {
        (c.asked, c.last) = (Some(now), now);
        CompareJob { gpu: c.gpu.clone(), zero: c.zero.clone(), back: c.back.clone(), va: c.va }
    })
}

fn compare_frame(now: u64) {
    let mut state = COMPARE_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(c) = state.as_mut().filter(|c| c.asked.is_some_and(|asked| now >= asked + GONE)) else { return };
    c.asked = None;
    let mut words = vec![0u32; COMPARE_BUCKETS * COMPARE_STRIDE_WORDS];
    let mut place = std::ptr::null_mut();
    // SAFETY: readback buffer of COMPARE_BYTES that the GPU finished `GONE` frames ago.
    unsafe {
        if c.back.Map(0, None, Some(&mut place)).is_err() {
            return;
        }
        std::ptr::copy_nonoverlapping(place.cast::<u32>(), words.as_mut_ptr(), words.len());
        c.back.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
    }
    drop(state);
    report_compare(now, &words, compare_json_path().as_deref());
}

fn compare_json_path() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("LARP_COMPARE_JSON").filter(|v| !v.is_empty()) {
        return Some(std::path::PathBuf::from(p));
    }
    if let Some(dir) = std::env::var_os("LARP_SCENE_SHOTS").filter(|v| !v.is_empty()) {
        return Some(std::path::PathBuf::from(dir).join("compare.json"));
    }
    if let Some(log) = std::env::var_os("LARP_LOG_FILE").filter(|v| !v.is_empty()) {
        let path = std::path::PathBuf::from(log);
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            return Some(parent.join("compare.json"));
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
struct CompareRow {
    material: Option<u32>,
    pixels: u32,
    missing: u32,
    matched: u32,
    colour_off: f64,
    normal_off: f64,
    metal_off: f64,
    rough_off: f64,
    has_rule: bool,
    has_finish: bool,
    score: f64,
}

#[derive(Debug, Clone)]
struct CompareReport {
    frame: u64,
    total_pixels: u64,
    missing_pixels: u64,
    matched_pixels: u64,
    rows: Vec<CompareRow>,
}

fn decode_compare(frame: u64, words: &[u32]) -> CompareReport {
    let mut rows = Vec::new();
    let (mut total_pixels, mut missing_pixels, mut matched_pixels) = (0u64, 0u64, 0u64);
    for (idx, chunk) in words.chunks_exact(COMPARE_STRIDE_WORDS).take(COMPARE_BUCKETS).enumerate() {
        let pixels = chunk[0];
        if pixels == 0 {
            continue;
        }
        let (missing, matched) = (chunk[1], chunk[2]);
        let denom = f64::from(matched.max(1)) * 256.0;
        let colour_off = if matched > 0 { f64::from(chunk[3]) / denom } else { 0.0 };
        let normal_off = if matched > 0 { f64::from(chunk[4]) / denom } else { 0.0 };
        let metal_off = if matched > 0 { f64::from(chunk[5]) / denom } else { 0.0 };
        let rough_off = if matched > 0 { f64::from(chunk[6]) / denom } else { 0.0 };
        let flags = chunk[7];
        let score = f64::from(missing) + f64::from(matched) * (colour_off + 0.5 * (normal_off + metal_off + rough_off));
        total_pixels += u64::from(pixels);
        missing_pixels += u64::from(missing);
        matched_pixels += u64::from(matched);
        rows.push(CompareRow {
            material: (idx < 512).then_some(idx as u32),
            pixels,
            missing,
            matched,
            colour_off,
            normal_off,
            metal_off,
            rough_off,
            has_rule: flags & 1 != 0,
            has_finish: flags & 2 != 0,
            score,
        });
    }
    rows.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| b.pixels.cmp(&a.pixels)).then_with(|| a.material.cmp(&b.material)));
    CompareReport { frame, total_pixels, missing_pixels, matched_pixels, rows }
}

fn format_compare_row(r: &CompareRow) -> String {
    let label = r.material.map_or_else(|| "miss".to_owned(), |m| format!("mat {m}"));
    let miss_pct = 100.0 * f64::from(r.missing) / f64::from(r.pixels.max(1));
    format!(
        "{label}: {} px ({:.1}% miss, col {:.3}, nrm {:.3}, met {:.3}, rgh {:.3}, rule={}, fin={})",
        r.pixels, miss_pct, r.colour_off, r.normal_off, r.metal_off, r.rough_off, u8::from(r.has_rule), u8::from(r.has_finish)
    )
}

fn format_compare_json(report: &CompareReport) -> String {
    use std::fmt::Write;
    let miss_pct = if report.total_pixels > 0 { 100.0 * report.missing_pixels as f64 / report.total_pixels as f64 } else { 0.0 };
    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"frame\": {},", report.frame);
    let _ = writeln!(out, "  \"total_pixels\": {},", report.total_pixels);
    let _ = writeln!(out, "  \"missing_pixels\": {},", report.missing_pixels);
    let _ = writeln!(out, "  \"matched_pixels\": {},", report.matched_pixels);
    let _ = writeln!(out, "  \"missing_pct\": {:.4},", miss_pct);
    let write_list = |out: &mut String, name: &str, items: &[CompareRow], trailing_comma: bool| {
        let _ = writeln!(out, "  \"{name}\": [");
        for (i, r) in items.iter().enumerate() {
            let mat = r.material.map_or_else(|| "null".to_owned(), |m| m.to_string());
            let mp = 100.0 * f64::from(r.missing) / f64::from(r.pixels.max(1));
            let comma = if i + 1 < items.len() { "," } else { "" };
            let _ = writeln!(
                out,
                "    {{\"material\": {mat}, \"pixels\": {}, \"missing\": {}, \"missing_pct\": {:.4}, \"matched\": {}, \"colour_off\": {:.5}, \"normal_off\": {:.5}, \"metal_off\": {:.5}, \"rough_off\": {:.5}, \"has_rule\": {}, \"has_finish\": {}, \"score\": {:.2}}}{comma}",
                r.pixels, r.missing, mp, r.matched, r.colour_off, r.normal_off, r.metal_off, r.rough_off, r.has_rule, r.has_finish, r.score
            );
        }
        let _ = writeln!(out, "  ]{}", if trailing_comma { "," } else { "" });
    };
    let top_n = report.rows.len().min(16);
    write_list(&mut out, "worst_16", &report.rows[..top_n], true);
    write_list(&mut out, "materials", &report.rows, false);
    let _ = writeln!(out, "}}");
    out
}

fn report_compare(frame: u64, words: &[u32], json_path: Option<&std::path::Path>) {
    let report = decode_compare(frame, words);
    if report.total_pixels == 0 {
        return;
    }
    let miss_pct = 100.0 * report.missing_pixels as f64 / report.total_pixels as f64;
    let worst: Vec<String> = report.rows.iter().take(16).map(format_compare_row).collect();
    tracing::info!(
        frame,
        total_pixels = report.total_pixels,
        missing_pixels = report.missing_pixels,
        missing_pct = format_args!("{miss_pct:.2}%"),
        worst = ?worst,
        "path tracing: compared"
    );
    if let Some(path) = json_path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let json = format_compare_json(&report);
        if let Err(why) = std::fs::write(path, json) {
            tracing::warn!(?path, %why, "path tracing: could not write compare.json");
        }
    }
}

#[cfg(test)]
mod compare_tests {
    use super::*;

    #[test]
    fn compare_decodes_ranks_top16_and_formats_json() {
        let mut words = vec![0u32; COMPARE_BUCKETS * COMPARE_STRIDE_WORDS];
        // Populate 20 materials + misses (slot 512) to verify top-16 truncation and exact averages.
        for m in 0..20u32 {
            let base = m as usize * COMPARE_STRIDE_WORDS;
            words[base] = 100 + m * 10; // pixels
            words[base + 1] = m * 5;    // missing
            words[base + 2] = 100 + m * 5; // matched
            words[base + 3] = (100 + m * 5) * 64;  // colour_off = 0.25
            words[base + 4] = (100 + m * 5) * 32;  // normal_off = 0.125
            words[base + 5] = (100 + m * 5) * 16;  // metal_off = 0.0625
            words[base + 6] = (100 + m * 5) * 128; // rough_off = 0.5
            words[base + 7] = if m % 2 == 0 { 3 } else { 1 };
        }
        // Miss bucket (512): 500 missed pixels -> should rank #1!
        let miss = 512 * COMPARE_STRIDE_WORDS;
        words[miss] = 500;
        words[miss + 1] = 500;

        let report = decode_compare(42, &words);
        assert_eq!(report.rows.len(), 21);
        assert_eq!(report.rows[0].material, None, "500-px miss bucket must rank #1");
        assert_eq!(report.rows[1].material, Some(19));
        assert!((report.rows[1].colour_off - 0.25).abs() < 1e-6);
        assert!((report.rows[1].normal_off - 0.125).abs() < 1e-6);
        assert!((report.rows[1].metal_off - 0.0625).abs() < 1e-6);
        assert!((report.rows[1].rough_off - 0.5).abs() < 1e-6);
        assert!(!report.rows[1].has_finish && report.rows[1].has_rule);
        assert!(report.rows[2].has_finish && report.rows[2].has_rule);

        let json = format_compare_json(&report);
        assert!(json.contains("\"frame\": 42"));
        assert!(json.contains("\"worst_16\": ["));
        assert!(json.contains("\"material\": null, \"pixels\": 500"));
        assert_eq!(json.split("\"worst_16\": [").nth(1).unwrap().split("],").next().unwrap().matches("\"material\":").count(), 16);
    }
}
