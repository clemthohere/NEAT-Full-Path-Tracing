//! The title's warm yellow-green tint, as strong as asked (`yellow_filter` in the settings, `LARP_YELLOW_FILTER`): 1 is the title's own look, 0 has none
//! of it.
//!
//! Every frame the title mixes the weather's and the place's values into one array of floats ([`super::timecycle`]). One function takes the array's
//! color temperature, target and tint, for the picture. Ours runs right before it and, while less than all of the tint is asked for, leaves that share
//! of the two values; 0 is neutral for both. With all of it nothing is written, and the title's next frame has its own values again. The two are found
//! by name in the title's own table.
//!
//! From Beer 0.15.6, by Beer-XOF (GPL-3.0-or-later), by way of Tequila 0.8.
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};

use crate::title::{get, put};

/// The function that takes the color temperature, and the one call of it in the program. It has no arguments.
const READER: usize = 0x49_6BF0;
const READ_CALL: (usize, [u8; 5]) = (0x52A_9BF6, [0xE8, 0xF5, 0xCF, 0x1E, 0xFB]);
/// The array of the frame's values, and the floats from there to the end of the program's data.
const FRAME: usize = 0xAB4_8D40;
const CELLS: u32 = 0x2_1596;
/// The table of names, filled once as the title starts: a pointer to pairs of (hash, place), how many (u16), and whether it is whole (1; 0 while it is
/// being filled).
const NAMES: usize = 0x764_B2C8;
const NAME_COUNT: usize = 0x764_B2D0;
const NAMES_WHOLE: usize = 0x764_B2C0;
/// More names than this is no table.
const MOST_NAMES: usize = 8192;
/// `joaat` of `color_temperature_target` and `color_temperature_tint`.
const WANTED: [u32; 2] = [0x9130_F059, 0x9C27_E2F7];

/// The share that stays (a float).
static SHARE: AtomicU32 = AtomicU32::new(1f32.to_bits());
/// The two are not in the title's table: never again.
static MISSING: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Where the two values are, once found (0 until then). The first is stored last.
static FOUND: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// What was last written to them (at first no number).
static WROTE: [AtomicU32; 2] = [const { AtomicU32::new(f32::NAN.to_bits()) }; 2];

/// How much of the tint stays, 0 to 1; not chosen: all of it.
pub fn set(share: Option<f32>) {
    let share = share.filter(|s| s.is_finite()).map_or(1.0, |s| s.clamp(0.0, 1.0));
    SHARE.store(share.to_bits(), Relaxed);
}

/// What to write in place of `found` so that `share` of it stays. None if it is still what was written last (the title has not put its own there since,
/// and a share of a share would be too little), or no number.
fn toned(found: f32, share: f32, wrote: u32) -> Option<f32> {
    (found.is_finite() && found.to_bits() != wrote).then_some(found * share)
}

/// The places of [`WANTED`] in the array, by the title's table.
fn places(table: impl IntoIterator<Item = [u32; 2]>) -> Option<[u32; 2]> {
    let mut found = [None; 2];
    for [hash, place] in table {
        if let Some(n) = WANTED.iter().position(|w| *w == hash) {
            found[n].get_or_insert(place);
        }
    }
    let [Some(a), Some(b)] = found else { return None };
    (a < CELLS && b < CELLS).then_some([a, b])
}

/// The addresses of the two values. None while the title has not filled its table (the next frame looks again), and if they are not in it.
fn cells(base: usize) -> Option<[usize; 2]> {
    let first = FOUND[0].load(Acquire);
    if first != 0 {
        return Some([first, FOUND[1].load(Relaxed)]);
    }
    // SAFETY: data of the program at `base`, which is this build's; and once the title says so all of its table is there, for good.
    let table = unsafe {
        let (table, count) = (get::<usize>(base + NAMES), usize::from(get::<u16>(base + NAME_COUNT)));
        if get::<u8>(base + NAMES_WHOLE) != 1 || table == 0 || count == 0 {
            return None;
        }
        (0..count.min(MOST_NAMES)).map(move |n| get::<[u32; 2]>(table + n * 8))
    };
    let Some(places) = places(table) else {
        tracing::warn!("the engine: the warm tint stays as it is: its values are not in the title's table");
        MISSING.store(true, Relaxed);
        return None;
    };
    let at = places.map(|place| base + FRAME + place as usize * 4);
    FOUND[1].store(at[1], Relaxed);
    FOUND[0].store(at[0], Release);
    Some(at)
}

/// Leaves `share` of the values at `cells`.
///
/// # Safety
/// Two floats that no other thread writes now.
unsafe fn hold(cells: [usize; 2], share: f32) {
    for (at, wrote) in cells.into_iter().zip(&WROTE) {
        // SAFETY: by contract.
        if let Some(toned) = toned(unsafe { get(at) }, share, wrote.load(Relaxed)) {
            wrote.store(toned.to_bits(), Relaxed);
            // SAFETY: by contract.
            unsafe { put(at, toned) };
        }
    }
}

/// In place of the title's call of [`READER`], on the thread that has just filled the array.
extern "system" fn before_reader() -> u64 {
    let (base, share) = (BASE.load(Relaxed), f32::from_bits(SHARE.load(Relaxed)));
    if share < 1.0
        && !MISSING.load(Relaxed)
        && let Some(cells) = cells(base)
    {
        // SAFETY: floats in the title's array (their places are checked), which this thread fills.
        unsafe { hold(cells, share) };
    }
    // SAFETY: the function the call named, which takes nothing.
    unsafe { std::mem::transmute::<usize, extern "system" fn() -> u64>(base + READER)() }
}

/// Where the code is not as expected the tint stays as it is, and the log says so.
///
/// # Safety
/// As [`super::install`].
pub(super) unsafe fn install(base: usize) {
    BASE.store(base, Relaxed);
    let (rva, is) = READ_CALL;
    // SAFETY: by contract; the bytes are compared, and ours goes on to the function the call named.
    if let Err(why) = unsafe { larp_loader::call_site(base + rva, &is, before_reader as *const () as usize) } {
        tracing::warn!("the engine: the warm tint stays as it is: a call at +{rva:#x}: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joaat(name: &str) -> u32 {
        let mut h = 0u32;
        for b in name.bytes() {
            h = h.wrapping_add(u32::from(b));
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h.wrapping_add(h << 15)
    }

    #[test]
    fn the_places_belong_together() {
        assert_eq!(WANTED, ["color_temperature_target", "color_temperature_tint"].map(joaat));
        let (rva, [call, to @ ..]) = READ_CALL;
        assert_eq!((call, (rva + 5).wrapping_add_signed(i32::from_le_bytes(to) as isize)), (0xE8, READER));
        // The program's `.data`.
        let data = 0x67E_2000..0x67E_2000 + 0x43E_C398;
        assert_eq!(FRAME + CELLS as usize * 4, data.end);
        assert!([FRAME, NAMES, NAME_COUNT, NAMES_WHOLE].iter().all(|at| data.contains(at)));
    }

    #[test]
    fn both_values_are_found_by_name_and_inside_the_array() {
        let [target, tint] = WANTED;
        assert_eq!(places([[1, 0], [tint, 7], [2, 8], [target, 3], [target, 9]]), Some([3, 7]));
        assert_eq!(places([[target, 3]]), None);
        assert_eq!(places([[target, 3], [tint, CELLS]]), None);
        assert_eq!(places([]), None);
    }

    #[test]
    fn a_share_is_taken_once_of_each_value_the_title_writes() {
        let mut array = [-8.0f32, 5.0];
        let at = [0, 1].map(|n| &raw mut array[n] as usize);
        // SAFETY: the array above, here and below.
        let now = || at.map(|a| unsafe { get::<f32>(a) });
        let hold = |share| unsafe { hold(at, share) };
        hold(0.5);
        assert_eq!(now(), [-4.0, 2.5]);
        // (The title has not written since.)
        hold(0.5);
        assert_eq!(now(), [-4.0, 2.5]);
        for (n, v) in [-8.0f32, f32::NAN].into_iter().enumerate() {
            unsafe { put(at[n], v) };
        }
        hold(0.0);
        assert!(now()[0] == 0.0 && now()[1].is_nan());

        for (asked, want) in [(None, 1.0), (Some(0.0), 0.0), (Some(0.35), 0.35), (Some(7.0), 1.0), (Some(f32::NAN), 1.0)] {
            set(asked);
            assert_eq!(f32::from_bits(SHARE.load(Relaxed)), want, "{asked:?}");
        }
        set(None);
    }
}
