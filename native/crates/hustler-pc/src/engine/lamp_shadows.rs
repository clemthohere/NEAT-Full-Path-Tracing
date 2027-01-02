//! Every lamp throws shadows, of walls too, where the lamps' shadows are ray traced.
//!
//! The engine leaves lamps out, for a console's sake, and those shine through walls and pillars. Its code has these ways, all closed here:
//!
//! - **Lamps never marked for shadows.** The map says of each lamp whether what stands still (0x80) and what moves (0x100) throws shadows in its
//!   light. One with neither is never asked, and one whose shadows have faded with the distance loses both marks.
//! - **Lamps with nothing counted near them.** Of the marked ones only those get a shadow near which the engine counted a thing of the marked kind
//!   in its own list. So a lamp marked for moving things alone has none beside a wall, and none in an empty street.
//! - **Lamps whose rays leave walls out.** With one mark alone the rays go through a structure of that kind of thing alone.
//! - **Shadows that fade.** The further the lamp, the less its shadows take away.
//!
//! The rays, the tiles, the light and the denoiser stay the engine's ("Shadows for Ray Reconstruction" in `docs/PC_RENDER.md` has our versions of its
//! programs): a lamp needs a number among those with shadows, its marks, and the structure that holds everything. That is decided where the engine puts
//! the lamps of a frame in order ([`plan`]), and done where it asks for each ([`asked`]) and has written its record ([`packed`]).
//!
//! **The room.** The engine lays the lamps' shadows beside each other in one picture that is 48 screens wide, each as wide as what the lamp lights,
//! and does not look whether they fit (`CS_ComputeShadowMaskVTableOffsets`): what lies past the end is read as black. So the widths are worked out
//! here before, at their most, and the lamps whose light is nearest come first. The others stay as the engine has them.
//!
//! **The lamp's own thing.** Where what stands still was in no ray's way, nobody had to say that the lamp's own fixture is not to be either. The map
//! says so of a lamp by a mark of its record (what is the lamp's own does not count for its rays) and by how near it its rays end. Lamps that get walls
//! or what moves from us get the mark: the engine has fixtures among both. And the rays of every lamp end 35 cm before it, also of those the map says
//! nothing of: the tube in a shop's window threw its own box on the wall beside it as a dark square, with the engine's marks and with ours.
//! `LARP_LAMP_HOUSING=0` leaves both as the map has them, `=any` gives the mark to every lamp, `=near` has only the rays end so, `=wide` does both for every
//! lamp, as our own light has it. In a scene `set lamp_housing own|map|any|near|wide`, and the log then says what lamps there are near the camera.
//!
//! The lamps of vehicles stay the engine's: their bodies stand around them. `LARP_LAMP_SHADOWS=cars` takes them too, `LARP_LAMP_SHADOWS=0` leaves
//! all to the engine. While our own light is the picture's (`path_tracing`) only the flat lamps are asked for, of which it leaves some to the engine.
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering::*};

/// In the engine's function that writes the records of a frame's lamps (+0x16c8260): its call that puts them in order, the one that asks for each
/// whether it throws shadows, and the one that writes its record.
const ORDER: (usize, [u8; 5]) = (0x16C_85A7, [0xE8, 0xB4, 0x50, 0xE9, 0x01]);
const ASK: (usize, [u8; 5]) = (0x16C_8A0F, [0xE8, 0x2C, 0x3D, 0xEF, 0x03]);
const PACK: (usize, [u8; 5]) = (0x16C_8C1D, [0xE8, 0xFE, 0xE9, 0xC1, 0xFE]);
/// What they call.
const ORDERED: usize = 0x355_D660;
const ASKED: usize = 0x55B_C740;
const PACKED: usize = 0x2E_7620;
/// How far a lamp's light goes, by the lamp.
const REACH: usize = 0x4E6_95B0;
/// Which structure a lamp's rays go through, by the lamp: of that it looks at the marks and the name alone. Without marks it is the one that holds
/// everything.
const THROUGH: usize = 0x4EA_B820;
/// How those functions begin, and the last one's look at the marks: `mov r9d, 180h; and r9d, [rsi+7Ch]`.
const SEEN: [(usize, &[u8]); 6] = [
    (ORDERED, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x38]),
    (ASKED, &[0x48, 0x63, 0x05, 0xCD, 0x45, 0xC5, 0x04, 0x41, 0x89, 0xC8]),
    (PACKED, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x18]),
    (REACH, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE]),
    (THROUGH, &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE]),
    (0x4EA_B921, &[0x41, 0xB9, 0x80, 0x01, 0x00, 0x00, 0x44, 0x23, 0x4E, 0x7C]),
];

/// The lamps of the frame that is drawn (a pointer to them), and the size of one.
const LAMPS: usize = 0x6B4_D758;
const LAMP: usize = 0x3D0;
/// At most so many (the engine's lists have no room for more).
const MOST: usize = 384;
/// In a lamp: its place, its marks (two words), its kind, and the number it is known by over the frames.
const PLACE: usize = 0;
const MARKS: usize = 0x7C;
const KIND: usize = 0x84;
const NAME: usize = 0x340;
/// In the marks: what stands still and what moves throws shadows; a lamp of a vehicle. In the second word: it has a number among those with shadows
/// whatever else is so.
const STILL: u32 = 0x80;
const MOVING: u32 = 0x100;
const VEHICLE: u32 = 8;
const NUMBERED: u32 = 0x20_0002;
/// The kind of the flat lamps.
const FLAT: u32 = 32;
/// Two bytes, any of which says that the lamps' shadows are ray traced, and the setting `rt_dynamic_shadows`.
const RAYS: usize = 0x8D5_9C28;
const DYNAMIC: usize = 0x84C_E860;
/// The thread's pointer to the view that is drawn; in that the camera (rows: right, up, back, place), and near, far, angle (upright, degrees), aspect.
const VIEW: usize = 0x12B8;
const CAMERA: usize = 0xC0;
const PERSPECTIVE: usize = 0x6D0;

/// The room for shadows, in screens: 48, less one lost where the lamps go on in a second row, and one to spare.
const ROOM: f32 = 46.0;
/// What a lamp takes more than its light is wide, for the tiles at both ends.
const ENDS: f32 = 0.02;
/// How near a lamp things are its own housing (metres, as a half float): as for our own light (`LAMP_GAP` of `shaders/paths/trace.hlsl`).
const HOUSING: u32 = 0x359A;
/// In a record's word 108: what is the lamp's own does not count for its rays (`shadow_rays_body_at` of `shaders/replace/trace_shadow_rays.hlsli`).
const OWN: u32 = 1 << 23;
/// How far around the camera the log names lamps (metres).
const NAMED: f32 = 25.0;
/// The log says so often what there was, in frames.
const SAID: u32 = 1800;

static BASE: AtomicUsize = AtomicUsize::new(0);
static CARS: AtomicBool = AtomicBool::new(false);
/// The lamps of this frame that get shadows from us, a bit each. One thread writes the records.
static OURS: [AtomicU32; MOST / 32] = [const { AtomicU32::new(0) }; MOST / 32];
static FRAMES: AtomicU32 = AtomicU32::new(0);
/// Which lamps' own things are in no ray's way ([`Housing`]).
static HOUSINGS: AtomicU8 = AtomicU8::new(Housing::Own as u8);
/// The log is to name the lamps near the camera: asked for, and of the frame whose records are being written.
static ASKED_FOR: AtomicBool = AtomicBool::new(false);
static NAMING: AtomicBool = AtomicBool::new(false);
/// Where the camera of that frame is.
static CAMERA_AT: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];

/// For which lamps their own housing does not count.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
enum Housing {
    /// As the map has it, but for how near a lamp without walls in its way its rays end.
    Map,
    /// Also none of a lamp's own things, where it gets walls or what moves from us; and the rays of every lamp end before its housing.
    Own,
    /// None of any lamp's own things.
    Any,
    /// As the map has it, but the rays of every lamp end before its housing.
    Near,
    /// Both for every lamp, as for our own light.
    Wide,
}

impl Housing {
    fn of(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "0" | "map" => Some(Self::Map),
            "" | "1" | "own" => Some(Self::Own),
            "any" => Some(Self::Any),
            "near" => Some(Self::Near),
            "wide" => Some(Self::Wide),
            _ => None,
        }
    }

    fn now() -> Self {
        *[Self::Map, Self::Own, Self::Any, Self::Near].get(usize::from(HOUSINGS.load(Relaxed))).unwrap_or(&Self::Wide)
    }
}

/// For a scene: `own` (as in play), `map`, `any`, `near` or `wide`, from the next frame on. The log then says what lamps are near the camera.
pub(crate) fn try_out(value: &str) -> Result<(), String> {
    let housing = Housing::of(value).filter(|_| !value.trim().is_empty()).ok_or("it is own, map, any, near or wide")?;
    HOUSINGS.store(housing as u8, Relaxed);
    ASKED_FOR.store(true, Relaxed);
    Ok(())
}

/// What the camera sees from side to side.
struct View {
    place: [f32; 3],
    right: [f32; 3],
    back: [f32; 3],
    /// The tangent of half the angle.
    half: f32,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl View {
    /// How much of the screen's width a ball takes at most, 0 to 1.
    fn width(&self, centre: [f32; 3], radius: f32) -> f32 {
        let to = [centre[0] - self.place[0], centre[1] - self.place[1], centre[2] - self.place[2]];
        let (x, ahead) = (dot(to, self.right), -dot(to, self.back));
        let far = x.hypot(ahead);
        // (Also what is no number.)
        if !(far > radius && self.half > 0.0 && self.half.is_finite()) {
            return 1.0;
        }
        let (at, wide, edge) = (x.atan2(ahead), (radius / far).asin(), self.half.atan());
        let (from, to) = ((at - wide).max(-edge), (at + wide).min(edge));
        if from < to { ((to.tan() - from.tan()) / (2.0 * self.half)).min(1.0) } else { 0.0 }
    }
}

/// A lamp of the frame, as far as its shadow goes.
#[derive(Clone, Copy)]
struct Lamp {
    index: usize,
    /// How much of the screen's width its light may take, and how far away its light begins (less than 0: around the camera).
    width: f32,
    begins: f32,
    /// It has room for a shadow without us.
    has: bool,
    /// It is to get one from us.
    wants: bool,
}

/// Which lamps get a shadow from us, a bit each; how many of those that light something in sight find no room; the room taken by all.
fn given(lamps: &mut [Lamp]) -> ([u32; MOST / 32], usize, f32) {
    let mut taken: f32 = lamps.iter().filter(|l| l.has).map(|l| l.width + ENDS).sum();
    lamps.sort_unstable_by(|a, b| a.begins.total_cmp(&b.begins));
    let (mut bits, mut none) = ([0; MOST / 32], 0);
    for lamp in lamps.iter().filter(|l| l.wants && l.width > 0.0) {
        let more = if lamp.has { 0.0 } else { lamp.width + ENDS };
        if taken + more <= ROOM || lamp.has {
            taken += more;
            bits[lamp.index / 32] |= 1 << (lamp.index % 32);
        } else {
            none += 1;
        }
    }
    (bits, none, taken)
}

/// What a lamp is, for its record.
#[derive(Clone, Copy)]
struct Is {
    /// It has its shadows from us.
    ours: bool,
    marks: u32,
    named: bool,
}

/// What of the record of a lamp that throws shadows changes: the words at 52 (above: the number its shadow had in the last frame), 96 (above: how dark
/// its shadows are; below: the structure for its rays, `whole` the one that holds everything, if there is one), 104 (below: how near it its rays end)
/// and 108 (bit 21: its shadows are traced; [`OWN`]).
fn mended([before, dark, near, traced]: [u32; 4], is: Is, whole: u32, housing: Housing) -> [u32; 4] {
    // (A car's own body/bumper/housing is in `whole`, millimeters from the bulb; leave engine vehicle lamps untouched.)
    if is.marks & VEHICLE != 0 && !is.ours {
        return [before, dark, near, traced];
    }
    let through = if whole == 0 { dark & 0xFF_FFFF } else { whole };
    // Where what stands still was not in the rays' way, the lamp's housing now is, and most lamps do not say how far that goes: also not those whose own
    // fixture is no thing of theirs by name.
    let ends = is.marks & STILL == 0 || matches!(housing, Housing::Own | Housing::Near | Housing::Wide);
    let near = if ends { (near & 0xFFFF_0000) | (near & 0xFFFF).max(HOUSING) } else { near };
    // Nor that it does not count: also where what moves was not in their way.
    let own = match housing {
        Housing::Map | Housing::Near => false,
        Housing::Own => is.marks & (STILL | MOVING) != STILL | MOVING,
        Housing::Any | Housing::Wide => true,
    };
    let own = if own { OWN } else { 0 };
    // Lamps without a name share the last one's shadow of the last frame.
    let before = if is.ours && !is.named { before | 0x1FF << 16 } else { before };
    [before, 0xFF00_0000 | through, near, traced | own | u32::from(is.ours) << 21]
}

fn rays(base: usize) -> bool {
    // SAFETY: three bytes of the program's data.
    unsafe { get::<u8>(base + RAYS) | get::<u8>(base + RAYS + 1) != 0 && get::<u8>(base + DYNAMIC) == 1 }
}

unsafe fn get<T: Copy>(at: usize) -> T {
    // SAFETY: by contract: a value of this type is there.
    unsafe { (at as *const T).read_unaligned() }
}

/// The view of the calling thread.
fn view() -> Option<View> {
    let block = super::thread_block();
    if block == 0 {
        return None;
    }
    // SAFETY: the engine's own way to it, in the function that calls [`plan`].
    unsafe {
        let at: usize = get(block + VIEW);
        if at == 0 {
            return None;
        }
        let row = |n: usize| get::<[f32; 3]>(at + CAMERA + n * 16);
        let [angle, aspect] = get::<[f32; 2]>(at + PERSPECTIVE + 8);
        Some(View { place: row(3), right: row(0), back: row(2), half: (angle.to_radians() * 0.5).tan() * aspect })
    }
}

/// Behind the engine's order of the frame's lamps: which get a shadow from us.
extern "system" fn plan(list: usize, end: usize, count: i64, by: usize) {
    let base = BASE.load(Relaxed);
    // SAFETY: the function whose place this took (or `lamp_sort`'s SIMD equivalent), with what it was given.
    unsafe { super::lamp_sort::sort_or_engine(base, list, end, count, by) };
    let mut bits = [0; MOST / 32];
    NAMING.store(false, Relaxed);
    // SAFETY: the list has an entry of 32 bytes for each lamp: which it is, the number of its shadow map (-1: none). The functions are the engine's
    // own for a lamp of this frame, called where it calls them.
    if let (true, Some(view), Ok(count @ 1..=MOST)) = (rays(base), view(), usize::try_from(count)) {
        if ASKED_FOR.swap(false, Relaxed) {
            CAMERA_AT.iter().zip(view.place).for_each(|(kept, now)| kept.store(now.to_bits(), Relaxed));
            NAMING.store(true, Relaxed);
            tracing::info!("lamp shadows: {:?}, the camera at {:.2?}, {count} lamps; those within {NAMED} m:", Housing::now(), view.place);
        }
        let (all, cars, flat) = (unsafe { get::<usize>(base + LAMPS) }, CARS.load(Relaxed), crate::render::paths::running());
        let mut lamps = [Lamp { index: 0, width: 0.0, begins: 0.0, has: false, wants: false }; MOST];
        // Those the engine gives a shadow; those it does not, by their marks (none, what stands still, what moves, both), and those of vehicles.
        let (mut its, mut not) = (0, [0u32; 5]);
        for (n, lamp) in lamps[..count].iter_mut().enumerate() {
            unsafe {
                let [index, map] = get::<[i32; 2]>(list + n * 32);
                let at = all + index as usize * LAMP;
                let [marks, more] = get::<[u32; 2]>(at + MARKS);
                let throws = std::mem::transmute::<usize, Ask>(base + ASKED)(index as u32, &mut 0) != 0;
                let place = get::<[f32; 3]>(at + PLACE);
                let reach = std::mem::transmute::<usize, extern "system" fn(usize) -> f32>(base + REACH)(at);
                let vehicle = marks & VEHICLE != 0;
                match throws {
                    true => its += 1,
                    false if vehicle => not[4] += 1,
                    false => not[((marks & (STILL | MOVING)) >> 7) as usize] += 1,
                }
                let to = [place[0] - view.place[0], place[1] - view.place[1], place[2] - view.place[2]];
                *lamp = Lamp {
                    index: index as usize,
                    width: view.width(place, reach * 1.02),
                    begins: dot(to, to).sqrt() - reach,
                    has: throws || map != -1 || more & NUMBERED != 0,
                    wants: !throws && (cars || !vehicle) && (!flat || get::<u32>(at + KIND) == FLAT),
                };
            }
        }
        let (ours, none, taken) = given(&mut lamps[..count]);
        bits = ours;
        if FRAMES.fetch_add(1, Relaxed).is_multiple_of(SAID) {
            let [no, still, moving, both, cars] = not;
            let ours: u32 = ours.iter().map(|b| b.count_ones()).sum();
            tracing::info!(
                "lamp shadows: {count} lamps, {its} with the engine's; without: {no} never marked, {still} for what stands still, {moving} for what \
                 moves, {both} for both, {cars} of vehicles; {ours} in sight get ours, {none} find no room; {taken:.1} of {ROOM} screens"
            );
        }
    }
    for (kept, now) in OURS.iter().zip(bits) {
        kept.store(now, Relaxed);
    }
}

type Ask = extern "system" fn(u32, *mut u8) -> u8;

fn ours(index: usize) -> bool {
    OURS.get(index / 32).is_some_and(|b| b.load(Relaxed) & 1 << (index % 32) != 0)
}

/// Whether a lamp throws shadows, and whether they are whole (with rays they are).
extern "system" fn asked(index: u32, whole: *mut u8) -> u8 {
    // SAFETY: the function whose place this took, with what it was given; it writes the byte, and so may we.
    unsafe {
        let its = std::mem::transmute::<usize, Ask>(BASE.load(Relaxed) + ASKED)(index, whole);
        if its == 0 && ours(index as usize) {
            whole.write(1);
            return 1;
        }
        its
    }
}

/// Writes a lamp's record, and what of it is ours.
extern "system" fn packed(record: usize, lamp: usize, camera: usize, by: usize) {
    let base = BASE.load(Relaxed);
    // SAFETY: the function whose place this took, with what it was given; then the record it wrote (512 bytes, on the caller's stack), the lamp, and
    // the byte of `by` that says whether the lamp throws shadows.
    unsafe {
        std::mem::transmute::<usize, extern "system" fn(usize, usize, usize, usize)>(base + PACKED)(record, lamp, camera, by);
        if get::<u8>(by + 0x28) == 0 || !rays(base) {
            return;
        }
        // A lamp of this name without marks, for the structure alone.
        let mut plain = [0u64; NAME / 8 + 1];
        plain[NAME / 8] = get(lamp + NAME);
        let whole = std::mem::transmute::<usize, extern "system" fn(*const u64) -> u32>(base + THROUGH)(plain.as_ptr()) & 0xFF_FFFF;
        let ours = ours(lamp.wrapping_sub(get::<usize>(base + LAMPS)) / LAMP);
        let is = Is { ours, marks: get(lamp + MARKS), named: plain[NAME / 8] != 0 };
        let words = [52, 96, 104, 108].map(|at| (record + at) as *mut u32);
        let was = words.map(|w| w.read());
        for (at, new) in words.into_iter().zip(mended(was, is, whole, Housing::now())) {
            at.write(new);
        }
        if NAMING.load(Relaxed) {
            named(lamp, is, was, &get(record));
        }
    }
}

/// Says of a lamp near the camera where it is, what the map has of it, and its record: 44 words, and what the four that change were before.
///
/// # Safety
/// `lamp` is one of the engine's lamps.
unsafe fn named(lamp: usize, is: Is, was: [u32; 4], record: &[u32; 44]) {
    // SAFETY: by contract.
    let (place, [marks, more], kind) = unsafe { (get::<[f32; 3]>(lamp + PLACE), get::<[u32; 2]>(lamp + MARKS), get::<u32>(lamp + KIND)) };
    let away = CAMERA_AT.iter().zip(place).map(|(a, b)| (f32::from_bits(a.load(Relaxed)) - b).powi(2)).sum::<f32>().sqrt();
    if away < NAMED && (is.ours || marks & VEHICLE == 0) {
        let words: Vec<String> = record.iter().map(|w| format!("{w:x}")).collect();
        tracing::info!(
            "lamp shadows: lamp at {place:.3?}, {away:.1} m, kind {kind}, marks {marks:x} {more:x}, {}, was {was:x?}: {}",
            if is.ours { "a shadow from us" } else { "the engine's shadow" },
            words.join(" ")
        );
    }
}

/// # Safety
/// As [`super::install`]. Returns whether the hook at `ORDER` (`+0x16C_85A7`) was installed.
pub(super) unsafe fn install(base: usize) -> bool {
    if !super::on_unless_off("LARP_LAMP_SHADOWS") {
        return false;
    }
    let housing = std::env::var("LARP_LAMP_HOUSING").ok().and_then(|v| Housing::of(&v)).unwrap_or(Housing::Own);
    HOUSINGS.store(housing as u8, Relaxed);
    CARS.store(std::env::var("LARP_LAMP_SHADOWS").is_ok_and(|v| v.trim().eq_ignore_ascii_case("cars")), Relaxed);
    BASE.store(base, Relaxed);
    // SAFETY: by contract; all that is changed was compared before the first change.
    let done = unsafe {
        super::seen(base, &SEEN)
            .and_then(|()| super::seen(base, &[(ORDER.0, &ORDER.1), (ASK.0, &ASK.1), (PACK.0, &PACK.1)]))
            .and_then(|()| {
                let hooks = [(ORDER, plan as *const () as usize), (ASK, asked as *const () as usize), (PACK, packed as *const () as usize)];
                hooks.iter().try_for_each(|((at, old), ours)| larp_loader::call_site(base + at, old, *ours).map_err(|e| e.to_string()))
            })
    };
    match done {
        Ok(()) => {
            tracing::info!("the engine: every lamp throws shadows, of walls too (LARP_LAMP_SHADOWS)");
            true
        }
        Err(why) => {
            tracing::warn!("the engine: lamps go on shining through walls: {why}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calls_are_of_the_functions_that_are_called_from_here() {
        for ((at, code), to) in [(ORDER, ORDERED), (ASK, ASKED), (PACK, PACKED)] {
            let by = i32::from_le_bytes(code[1..].try_into().unwrap());
            assert_eq!((code[0], (at + 5).wrapping_add_signed(by as isize)), (0xE8, to));
        }
        // What the choice of the structure reads of a lamp: both kinds of marks, and where they are.
        let marks = SEEN[5].1;
        assert_eq!((u32::from_le_bytes(marks[2..6].try_into().unwrap()), usize::from(marks[9])), (STILL | MOVING, MARKS));
    }

    /// Looks along +y with 90 degrees from side to side.
    const VIEWED: View = View { place: [10.0, 0.0, 0.0], right: [1.0, 0.0, 0.0], back: [0.0, -1.0, 0.0], half: 1.0 };

    #[test]
    fn a_ball_takes_what_it_covers_of_the_screen() {
        let width = |at: [f32; 3], r| VIEWED.width(at, r);
        // Around the camera, also above it: all of it. Behind and beside: nothing.
        assert_eq!(width([11.0, -1.0, 0.5], 3.0), 1.0);
        assert_eq!(width([10.0, 2.0, 40.0], 3.0), 1.0);
        assert_eq!(width([10.0, -20.0, 0.0], 3.0), 0.0);
        assert_eq!(width([60.0, 5.0, 0.0], 3.0), 0.0);
        // Ahead: its two edges on the screen.
        let edge = (0.1f32).asin().tan();
        assert!((width([10.0, 50.0, 0.0], 5.0) - edge).abs() < 1e-5);
        // Half behind the screen's edge it takes about half; higher up as much as below.
        let side = width([60.0, 50.0, 0.0], 5.0);
        assert!(side > 0.4 * edge && side < edge, "{side}");
        assert_eq!(side, width([60.0, 50.0, 30.0], 5.0));
        // What cannot be worked out counts as all.
        assert_eq!(width([f32::NAN, 0.0, 0.0], 5.0), 1.0);
        assert_eq!(View { half: 0.0, ..VIEWED }.width([10.0, 50.0, 0.0], 5.0), 1.0);
    }

    #[test]
    fn the_word_for_the_housing_is_one_of_five() {
        use Housing::*;
        assert_eq!(["0", " Map", "1", "own", "", "x"].map(Housing::of), [Some(Map), Some(Map), Some(Own), Some(Own), Some(Own), None]);
        assert_eq!(["any", "near", "wide"].map(Housing::of), [Some(Any), Some(Near), Some(Wide)]);
        // It comes back from its number as it went.
        let kept = HOUSINGS.load(Relaxed);
        for housing in [Map, Own, Any, Near, Wide] {
            HOUSINGS.store(housing as u8, Relaxed);
            assert_eq!(Housing::now(), housing);
        }
        HOUSINGS.store(kept, Relaxed);
        // The mark is the one the rays' program reads.
        let theirs = include_str!("../../../../shaders/replace/raw/lamp_trace.hlsli");
        assert!(theirs.contains("(((r96.w >> 23u) & 1u) != 0u) ? 2147483648u") && OWN == 1 << 23);
        assert!(try_out("").is_err());
    }

    fn lamp(index: usize, width: f32, begins: f32) -> Lamp {
        Lamp { index, width, begins, has: false, wants: true }
    }

    #[test]
    fn the_nearest_lamps_come_first_and_all_fit() {
        // The engine's own take 20 screens; of the 30 others, each a screen wide, the nearest go in.
        let mut lamps: Vec<Lamp> = (0..50).map(|n| Lamp { has: n < 20, wants: n >= 20, ..lamp(n, 1.0, 100.0 - n as f32) }).collect();
        let (bits, none, taken) = given(&mut lamps);
        let got: Vec<usize> = (0..MOST).filter(|n| bits[n / 32] & 1 << (n % 32) != 0).collect();
        assert_eq!(got, (25..50).collect::<Vec<_>>());
        assert_eq!(none, 5);
        assert!(taken <= ROOM);
        // One that lights nothing in sight takes no room and is not missed.
        assert_eq!(given(&mut [lamp(3, 0.0, 5.0)]), ([0; MOST / 32], 0, 0.0));
        // One that has room already takes no more.
        let mut full: Vec<Lamp> = (0..60).map(|n| Lamp { has: true, wants: n == 59, ..lamp(n, 1.0, 0.0) }).collect();
        assert_eq!(given(&mut full).0[1], 1 << 27);
    }

    #[test]
    fn a_record_says_that_its_lamp_throws_whole_shadows() {
        let engine = [0x0207_1234, 0x4000_0123, 0x7777_2E66, 0x0800_5678];
        let is = |ours, marks, named| Is { ours, marks, named };
        let own = |words, is, whole| mended(words, is, whole, Housing::Own);
        // One of ours, never marked and without a name.
        assert_eq!(own(engine, is(true, 0, false), 0x456), [0x03FF_1234, 0xFF00_0456, 0x7777_359A, 0x08A0_5678]);
        // The engine's own, for what stands still and moves: its shadows do not fade, and its rays end before its housing.
        assert_eq!(own(engine, is(false, STILL | MOVING, true), 0x123), [engine[0], 0xFF00_0123, 0x7777_359A, engine[3]]);
        // The engine's own for what moves alone: the walls are new to it as well.
        assert_eq!(own(engine, is(false, MOVING, true), 0x456), [engine[0], 0xFF00_0456, 0x7777_359A, 0x0880_5678]);
        // The engine's own for what stands still alone: what moves is new to it, its own fixture with it.
        assert_eq!(own(engine, is(false, STILL, true), 0x456), [engine[0], 0xFF00_0456, 0x7777_359A, 0x0880_5678]);
        // That of a car: left untouched so headlights do not self-shadow against their own bumper/housing. A car's from us is like the others.
        for housing in [Housing::Map, Housing::Own, Housing::Any, Housing::Near, Housing::Wide] {
            assert_eq!(mended(engine, is(false, VEHICLE | MOVING, true), 0x456, housing), engine);
            assert_eq!(mended(engine, is(false, VEHICLE, true), 0x456, housing), engine);
        }
        assert_eq!(own(engine, is(true, VEHICLE, true), 0x456), [engine[0], 0xFF00_0456, 0x7777_359A, 0x08A0_5678]);
        // A housing the lamp knows of and that is larger stays, and so does the structure where there is no other.
        assert_eq!(own([0, 7, 0x3C00, 0], is(true, MOVING, true), 0), [0, 0xFF00_0007, 0x3C00, 1 << 21 | OWN]);
        // As the map has it: the lamp's own things count as before. As our own light has it: for no lamp.
        assert_eq!(mended(engine, is(true, 0, true), 0x456, Housing::Map), [engine[0], 0xFF00_0456, 0x7777_359A, 0x0820_5678]);
        let both = |housing| mended(engine, is(false, STILL | MOVING, true), 0x123, housing);
        assert_eq!(both(Housing::Map), [engine[0], 0xFF00_0123, engine[2], engine[3]]);
        assert_eq!(both(Housing::Any), [engine[0], 0xFF00_0123, engine[2], 0x0880_5678]);
        assert_eq!(both(Housing::Near), [engine[0], 0xFF00_0123, 0x7777_359A, engine[3]]);
        assert_eq!(both(Housing::Wide), [engine[0], 0xFF00_0123, 0x7777_359A, 0x0880_5678]);
        // The half float is 0.35.
        let (e, m) = (HOUSING >> 10, HOUSING & 1023);
        assert!(((1.0 + m as f32 / 1024.0) * 2f32.powi(e as i32 - 15) - 0.35).abs() < 1e-3);
    }
}
