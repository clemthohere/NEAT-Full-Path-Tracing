//! The picture of the phone's camera is not too bright. From larp-more-better v0.9.0 (GPL-3.0-or-later), by way of Tequila 0.7.2.
//!
//! The game's scripts set a colour look by name and take it away again, the phone's too. Each time the engine has the exposure begin anew for three
//! frames, which is right for a cut to another place and wrong for the phone: the eye that was used to the light is lost, and the picture jumps. Here
//! both functions do what they did, but for that where the look is the phone's.
//!
//! `LARP_PHONE_EXPOSURE=0` leaves it as the engine has it.
use std::sync::atomic::{AtomicUsize, Ordering::*};

/// The two functions, whole.
const SET: (usize, &[u8]) = (
    0x3C2_3680,
    &[
        0x48, 0x83, 0xEC, 0x28, 0x89, 0xCA, 0x48, 0x8D, 0x0D, 0x33, 0x32, 0xF2, 0x06, 0xE8, 0xAE, 0xE9, 0xA5, 0xFC, 0x89, 0x05, 0x6C, 0x84, 0xF2, 0x06,
        0xC7, 0x05, 0x6A, 0x84, 0xF2, 0x06, 0xFF, 0xFF, 0xFF, 0xFF, 0xB9, 0x03, 0x00, 0x00, 0x00, 0x48, 0x83, 0xC4, 0x28, 0xE9, 0x40, 0xA2, 0xF5, 0x01,
    ],
);
const CLEAR: (usize, &[u8]) = (
    0x3C3_5F40,
    &[
        0x48, 0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x80, 0x3F, 0xB9, 0x03, 0x00, 0x00, 0x00, 0x48, 0x89, 0x05, 0xAE, 0x5B, 0xF1, 0x06, 0xC7, 0x05,
        0xAC, 0x5B, 0xF1, 0x06, 0xFF, 0xFF, 0xFF, 0xFF, 0xC6, 0x05, 0xB1, 0x5B, 0xF1, 0x06, 0x00, 0xE9, 0x84, 0x79, 0xF4, 0x01,
    ],
);
/// The first instructions of both, which are ours to write over.
const SET_HEAD: usize = 6;
const CLEAR_HEAD: usize = 10;
/// What they call: a look's place by its name, and the exposure's new beginning.
const LOOK_UP: (usize, &[u8]) = (0x68_2040, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE, 0xE8, 0xD3, 0x2C, 0xE1, 0xFF]);
const BEGIN_ANEW: (usize, &[u8]) = (0x5B7_D8F0, &[0x89, 0x0D, 0x0A, 0xBF, 0xAD, 0x01, 0xC3]);

/// The looks; the one that is set, how strong it is, a second one, and whether one goes over into another.
const LOOKS: usize = 0xAB4_68C0;
const IS_SET: usize = 0xAB4_BB04;
const STRENGTH: usize = 0xAB4_BB08;
const SECOND: usize = 0xAB4_BB0C;
const GOES_OVER: usize = 0xAB4_BB18;
const NONE: i32 = -1;
/// The phone's look by name, and how many frames an exposure begins anew.
const PHONE: u32 = 0x89FC_4A95;
const FRAMES: u32 = 3;

static BASE: AtomicUsize = AtomicUsize::new(0);

fn put<T>(rva: usize, value: T) {
    // SAFETY: the engine's own variables, on the thread of its scripts, which has them.
    unsafe { ((BASE.load(Relaxed) + rva) as *mut T).write_volatile(value) }
}

fn place_of(name: u32) -> i32 {
    let base = BASE.load(Relaxed);
    // SAFETY: the engine's function, given what the engine gives it.
    unsafe { std::mem::transmute::<usize, extern "system" fn(usize, u32) -> i32>(base + LOOK_UP.0)(base + LOOKS, name) }
}

fn begin_anew() {
    // SAFETY: as above.
    unsafe { std::mem::transmute::<usize, extern "system" fn(u32)>(BASE.load(Relaxed) + BEGIN_ANEW.0)(FRAMES) }
}

/// Whether it is the phone's look that comes or goes: `place` is one, and the phone's.
fn is_phones(place: i32, phone: impl FnOnce() -> i32) -> bool {
    place != NONE && place == phone()
}

extern "system" fn set(name: u32) {
    let place = place_of(name);
    put(IS_SET, place);
    put(SECOND, NONE);
    if name != PHONE || place == NONE {
        begin_anew();
    }
}

extern "system" fn clear() {
    // SAFETY: as in [`put`].
    let was = unsafe { ((BASE.load(Relaxed) + IS_SET) as *const i32).read_volatile() };
    let phones = is_phones(was, || place_of(PHONE));
    put(IS_SET, NONE);
    put(STRENGTH, 1f32);
    put(SECOND, NONE);
    put(GOES_OVER, 0u8);
    if !phones {
        begin_anew();
    }
}

/// # Safety
/// As [`super::install`].
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    if !super::on_unless_off("LARP_PHONE_EXPOSURE") {
        return Ok(());
    }
    // SAFETY: by contract.
    unsafe {
        if let Err(why) = super::seen(base, &[SET, CLEAR, LOOK_UP, BEGIN_ANEW]) {
            tracing::warn!("the engine: the phone's camera stays as bright as it is: {why}");
            return Ok(());
        }
        BASE.store(base, Relaxed);
        let ours = [((SET.0, &SET.1[..SET_HEAD]), set as *const () as usize), ((CLEAR.0, &CLEAR.1[..CLEAR_HEAD]), clear as *const () as usize)];
        super::instead(base, ours, "the phone's exposure")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_phones_look_leaves_the_exposure_alone() {
        assert!(is_phones(42, || 42));
        assert!(!is_phones(2, || 42) && !is_phones(NONE, || NONE) && !is_phones(2, || NONE));
    }

    /// The addresses here are those in the code of the two functions.
    #[test]
    fn the_places_are_those_the_functions_name() {
        // An instruction's end, and the four bytes before it (or before the `after` bytes behind them).
        let names = |f: (usize, &[u8]), at: usize, after: usize| {
            let by = i32::from_le_bytes(f.1[at..at + 4].try_into().unwrap());
            (f.0 + at + 4 + after).wrapping_add_signed(by as isize)
        };
        assert_eq!([names(SET, 9, 0), names(SET, 14, 0), names(SET, 20, 0), names(SET, 26, 4)], [LOOKS, LOOK_UP.0, IS_SET, SECOND]);
        assert_eq!([names(SET, 44, 0), names(CLEAR, 40, 0)], [BEGIN_ANEW.0; 2]);
        assert_eq!([names(CLEAR, 18, 0), names(CLEAR, 24, 4), names(CLEAR, 34, 1)], [IS_SET, SECOND, GOES_OVER]);
    }
}
