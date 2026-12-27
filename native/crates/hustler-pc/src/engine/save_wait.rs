//! The game waits as long for the memory of a save as a console does. From larp-more-better v0.9.0 (GPL-3.0-or-later), by way of Tequila 0.7.2.
//!
//! What saves asks for a piece of memory and gives up if it has none after so many frames: a hundred, which are 3.3 seconds on a console with 30 of
//! them a second, 1.7 at 60. Then nothing is saved. Two functions of the engine's have to do with that: one asks and notes the frame to give up at, the
//! other looks whether it has come. Both count in milliseconds here, on the clock that stands still while the game is paused, a frame being a
//! thirtieth of a second.
//!
//! `LARP_BUFFER_DEADLINE=0` leaves it to the frames.
use std::sync::atomic::{AtomicUsize, Ordering::*};

const ASK: (usize, &[u8]) = (0x142_0E90, &[0x41, 0x57, 0x41, 0x56, 0x56]);
const TOO_LATE: (usize, &[u8]) = (0x259_67D0, &[0x56, 0x48, 0x83, 0xEC, 0x20]);
/// What the two call: giving a handle back, making a buffer, looking its object up, asking for that, and whether it is there.
const GIVE_BACK: usize = 0x6B_9940;
const MAKE: usize = 0x23D_5CD0;
const LOOK_UP: usize = 0x51D_0A60;
const REQUEST: usize = 0x4FE_FC40;
const IS_THERE: usize = 0x553_47E0;
/// The clock, and the module of buffers.
const CLOCK: usize = 0xA94_3768;
const MODULE: usize = 0x764_A92C;
/// Frames of a second on a console.
const FRAMES: u64 = 30;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// A handle of the engine's: the object, and when to give up (nought: never).
type Handle = [u32; 2];

fn engine(rva: usize) -> usize {
    BASE.load(Relaxed) + rva
}

fn read(rva: usize) -> u32 {
    // SAFETY: a variable of the engine's.
    unsafe { (engine(rva) as *const u32).read_volatile() }
}

/// When to give up that is to wait for `frames` from `now` on.
fn end_of(now: u32, frames: u32) -> u32 {
    let wait = (u64::from(frames) * 1000 / FRAMES).min(i32::MAX as u64) as u32;
    if frames == 0 { 0 } else { now.wrapping_add(wait).max(1) }
}

/// By how much `now` is past `end`, if it is. (The clock goes round.)
fn past(now: u32, end: u32) -> Option<u32> {
    (end != 0).then(|| now.wrapping_sub(end)).filter(|&by| by as i32 > 0)
}

extern "system" fn ask(handle: *mut Handle, bytes: u64, kind: u32, category: u32, frames: u32) {
    // SAFETY: the engine's functions with what it gives them, in its order, and its handle.
    unsafe {
        std::mem::transmute::<usize, extern "system" fn(*mut Handle)>(engine(GIVE_BACK))(handle);
        let (mut buffer, mut object) = (0u32, 0u32);
        std::mem::transmute::<usize, extern "system" fn(*mut u32, u64, u32)>(engine(MAKE))(&mut buffer, bytes, kind);
        std::mem::transmute::<usize, extern "system" fn(*mut u32, u32, u32)>(engine(LOOK_UP))(&mut object, buffer, read(MODULE));
        std::mem::transmute::<usize, extern "system" fn(*mut Handle, u32, u32)>(engine(REQUEST))(handle, object, category);
        (*handle)[1] = end_of(read(CLOCK), frames);
    }
}

extern "system" fn too_late(handle: *mut Handle) -> u8 {
    // SAFETY: as above.
    unsafe {
        let end = (*handle)[1];
        if end == 0 || std::mem::transmute::<usize, extern "system" fn(*mut Handle) -> u8>(engine(IS_THERE))(handle) != 0 {
            return 0;
        }
        let Some(by) = past(read(CLOCK), end) else { return 0 };
        std::mem::transmute::<usize, extern "system" fn(*mut Handle)>(engine(GIVE_BACK))(handle);
        tracing::warn!("the engine: no memory for what it wanted to save, {by} ms past its time");
        1
    }
}

/// # Safety
/// As [`super::install`].
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    if !super::on_unless_off("LARP_BUFFER_DEADLINE") {
        return Ok(());
    }
    // SAFETY: by contract.
    unsafe {
        if let Err(why) = super::seen(base, &[ASK, TOO_LATE]) {
            tracing::warn!("the engine: how long it waits for the memory of a save goes by its frames: {why}");
            return Ok(());
        }
        BASE.store(base, Relaxed);
        super::instead(base, [(ASK, ask as *const () as usize), (TOO_LATE, too_late as *const () as usize)], "the wait for a save's memory")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_waits_as_long_as_on_a_console_at_every_rate() {
        for rate in [30u32, 47, 60, 240] {
            for begins in [0, 500, u32::MAX - 1000] {
                let end = end_of(begins, 100);
                let gave_up = (0..).map(|frame| frame * 1000 / rate).find(|&ms| past(begins.wrapping_add(ms), end).is_some()).unwrap();
                assert!((3333..=3335 + 1000 / rate).contains(&gave_up), "{rate} frames a second, from {begins}: {gave_up} ms");
            }
        }
    }

    #[test]
    fn who_gave_no_time_waits_for_ever_and_no_end_is_taken_for_that() {
        assert_eq!((end_of(77, 0), past(u32::MAX, 0)), (0, None));
        assert_eq!((end_of(0u32.wrapping_sub(3333), 100), end_of(0, u32::MAX)), (1, i32::MAX as u32));
    }

    /// The engine's functions, as they are called, in memory laid out as the engine's.
    #[test]
    fn it_asks_as_the_engine_does_and_gives_the_handle_back() {
        use std::sync::Mutex;
        static CALLS: Mutex<Vec<(&str, u64, u32)>> = Mutex::new(Vec::new());
        static THERE: AtomicUsize = AtomicUsize::new(0);
        fn note(what: &'static str, a: u64, b: u32) {
            CALLS.lock().unwrap().push((what, a, b));
        }
        extern "system" fn give_back(handle: *mut Handle) {
            note("give back", 0, 0);
            // SAFETY: the test's handle.
            unsafe { *handle = [0; 2] };
        }
        extern "system" fn make(buffer: *mut u32, bytes: u64, kind: u32) {
            note("make", bytes, kind);
            // SAFETY: the caller's word.
            unsafe { *buffer = 0x51 };
        }
        extern "system" fn look_up(object: *mut u32, buffer: u32, module: u32) {
            note("look up", buffer.into(), module);
            // SAFETY: the caller's word.
            unsafe { *object = 0x62 };
        }
        extern "system" fn request(handle: *mut Handle, object: u32, category: u32) {
            note("request", object.into(), category);
            // SAFETY: the test's handle.
            unsafe { (*handle)[0] = 0x1000_0062 };
        }
        extern "system" fn is_there(_: *mut Handle) -> u8 {
            THERE.load(Relaxed) as u8
        }
        let image = super::super::tests::Image::new(CLOCK + 0x1000);
        for (rva, stand_in) in [
            (GIVE_BACK, give_back as *const () as usize),
            (MAKE, make as *const () as usize),
            (LOOK_UP, look_up as *const () as usize),
            (REQUEST, request as *const () as usize),
            (IS_THERE, is_there as *const () as usize),
        ] {
            image.put(rva, &[&[0xFF, 0x25, 0, 0, 0, 0][..], &stand_in.to_le_bytes()].concat());
        }
        image.put(MODULE, &7u32.to_le_bytes());
        image.put(CLOCK, &1000u32.to_le_bytes());
        // Where one of the two is not as expected, neither is changed.
        image.put(ASK.0, ASK.1);
        image.put(TOO_LATE.0, &[0xCC; 5]);
        // SAFETY: memory of the test's own, of which nothing runs.
        unsafe { install(image.base) }.unwrap();
        assert_eq!((image.get(ASK.0, 5), image.get(TOO_LATE.0, 5)), (ASK.1, &[0xCC; 5][..]));
        image.put(TOO_LATE.0, TOO_LATE.1);
        // SAFETY: as above.
        unsafe { install(image.base) }.unwrap();
        // SAFETY: ours, in the places of the two.
        let (ask, too_late) = unsafe {
            (
                std::mem::transmute::<usize, extern "system" fn(*mut Handle, u64, u32, u32, u32)>(image.base + ASK.0),
                std::mem::transmute::<usize, extern "system" fn(*mut Handle) -> u8>(image.base + TOO_LATE.0),
            )
        };
        let mut handle = [9; 2];
        ask(&mut handle, 0x1_0000_0010, 3, 0x29, 100);
        assert_eq!(handle, [0x1000_0062, 4333]);
        assert_eq!(*CALLS.lock().unwrap(), [("give back", 0, 0), ("make", 0x1_0000_0010, 3), ("look up", 0x51, 7), ("request", 0x62, 0x29)]);
        let mut at = |ms: u32, there| {
            THERE.store(there, Relaxed);
            image.put(CLOCK, &ms.to_le_bytes());
            (too_late(&mut handle), handle[0])
        };
        assert_eq!([at(4333, 0), at(9999, 1), at(4334, 0), at(9999, 0)], [(0, 0x1000_0062), (0, 0x1000_0062), (1, 0), (0, 0)]);
    }
}
