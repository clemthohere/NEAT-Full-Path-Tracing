//! Where the pads that are not Sony's come from: SDL3 if `SDL3.dll` is present
//! ([`crate::sdl`]), else Windows' Xbox pads ([`crate::xinput`]).
//!
//! Adapted from Tequila (`recompdev/tequila`, `tequila-input/src/pads.rs`,
//! originally Darner and VK v0.9.2 `gameinput/sdl.rs`, GPL-3.0-or-later).

use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use crate::feedback::Motors;
use crate::pad::{PADS, PadState};
use crate::{impulse, sdl, xinput};

fn asked(name: &str) -> AtomicBool {
    AtomicBool::new(std::env::var(name).map_or(true, |value| value.trim() != "0"))
}

static GENERIC: LazyLock<AtomicBool> = LazyLock::new(|| asked("LARP_GENERIC_PADS"));
static STADIA: LazyLock<AtomicBool> = LazyLock::new(|| asked("LARP_HID_PADS"));
/// Counts the changes of the two: who left a pad out looks at it again.
static CHANGES: AtomicU64 = AtomicU64::new(0);

/// Whether controllers of other makers are read.
pub fn generic() -> bool {
    GENERIC.load(Relaxed)
}

/// Whether a Stadia controller is read.
pub fn stadia() -> bool {
    STADIA.load(Relaxed)
}

#[allow(dead_code)]
pub fn set_generic(on: bool) {
    if GENERIC.swap(on, Relaxed) != on {
        CHANGES.fetch_add(1, Relaxed);
    }
}

#[allow(dead_code)]
pub fn set_stadia(on: bool) {
    if STADIA.swap(on, Relaxed) != on {
        CHANGES.fetch_add(1, Relaxed);
    }
}

pub(crate) fn generation() -> u64 {
    CHANGES.load(Relaxed)
}

/// Begins to look for pads. SDL takes a moment to start; until then there are the Xbox pads.
pub(crate) fn start() {
    xinput::start();
    let looking = std::thread::Builder::new().name("input: SDL".into()).spawn(|| {
        let why = sdl::run();
        tracing::info!("pads: read by Windows XInput: {why}");
    });
    if let Err(why) = looking {
        tracing::warn!(%why, "pads: only Xbox and PlayStation pads");
    }
}

/// How long a thread that reads pads sleeps while there is none: then it only looks for one that comes.
/// From VK v0.9.2 `gameinput/sdl.rs` (GPL-3.0-or-later).
const IDLE: Duration = Duration::from_millis(16);

/// How long such a thread sleeps: `busy` while a pad is there (`any`), else [`IDLE`]. `LARP_PAD_IDLE_POLL=0`: always `busy`.
pub(crate) fn period(busy: Duration, any: bool) -> Duration {
    static RESTS: LazyLock<bool> = LazyLock::new(|| rests(std::env::var("LARP_PAD_IDLE_POLL").ok().as_deref()));
    period_of(busy, any, *RESTS)
}

fn rests(value: Option<&str>) -> bool {
    value.is_none_or(|v| v.trim() != "0")
}

fn period_of(busy: Duration, any: bool, rests: bool) -> Duration {
    if any || !rests { busy } else { busy.max(IDLE) }
}

/// Whether there is a non-Sony pad (or one SDL reads).
pub(crate) fn connected() -> bool {
    xinput::connected() || sdl::active() && sdl::pads().iter().any(Option::is_some)
}

/// Whether the only pad is in the first place.
pub(crate) fn only_the_first() -> bool {
    let there = if sdl::active() { sdl::pads().map(|pad| pad.is_some()) } else { xinput::there() };
    there == [true, false, false, false]
}

/// What the pads read now, by their places; `xbox` is what the Xbox pads read before.
/// For the game's thread: nothing here waits for a pad.
pub(crate) fn read(xbox: &mut [Option<PadState>; PADS]) -> [Option<PadState>; PADS] {
    if sdl::active() {
        return sdl::pads();
    }
    xinput::read(xbox);
    *xbox
}

/// Clears any held SDL3/XInput rumble on `place`, bypassing `impulse::grip` so
/// SDL3's resend loop stops fighting `Windows.Gaming.Input` after takeover.
pub(crate) fn clear_host_rumble(place: usize) {
    if sdl::active() {
        sdl::rumble(place, Motors::NONE);
    } else {
        xinput::rumble(place, Motors::NONE);
    }
}

/// Turns the motors of the pad in a place. This can take a while.
pub(crate) fn rumble(place: usize, motors: Motors) {
    tell(motors, || impulse::grip(place, motors), |motors| {
        if sdl::active() {
            sdl::rumble(place, motors);
        } else {
            xinput::rumble(place, motors);
        }
    });
}

/// `host` turns the motors unless they are `taken` by [`impulse`], which turns all four of its pad.
/// Taken while the host was being told, it has to let go again: SDL repeats a level until it hears of another.
fn tell(motors: Motors, taken: impl Fn() -> bool, mut host: impl FnMut(Motors)) {
    if taken() {
        return;
    }
    host(motors);
    if motors != Motors::NONE && taken() {
        host(Motors::NONE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motors_taken_while_the_host_is_told_are_let_go_again() {
        let motors = crate::feedback::Feedback::FIRST.motors(1, 2);
        let told = |answers: [bool; 2]| {
            let (asked, mut told) = (std::cell::Cell::new(0), Vec::new());
            tell(motors, || answers[asked.replace(asked.get() + 1)], |motors| told.push(motors));
            told
        };
        assert_eq!(told([true, true]), []);
        assert_eq!(told([false, false]), [motors]);
        assert_eq!(told([false, true]), [motors, Motors::NONE]);
    }

    #[test]
    fn without_a_pad_the_threads_rest_unless_told_not_to() {
        for busy in [1, 4].map(Duration::from_millis) {
            assert_eq!(period_of(busy, true, true), busy, "a pad is read as often as before");
            assert_eq!(period_of(busy, false, true), Duration::from_millis(16));
            assert_eq!([period_of(busy, true, false), period_of(busy, false, false)], [busy; 2]);
        }
        assert_eq!([None, Some(""), Some("1"), Some("0"), Some(" 0 ")].map(rests), [true, true, true, false, false]);
    }

    #[test]
    fn a_change_is_counted_once() {
        let before = generation();
        let was = generic();
        set_generic(!was);
        set_generic(!was);
        assert_eq!((generic(), generation()), (!was, before + 1));
        set_generic(was);
    }
}
