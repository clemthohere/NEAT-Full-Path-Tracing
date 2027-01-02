//! What the engine lays over the whole picture and the player can leave out: darker corners, darker edges, the shimmer over hot ground, and the blur
//! of what is out of focus.
//!
//! The engine has a way without each of them, for frames that want none. It takes that way whenever the player wants it to; a change counts from
//! the next frame on. (The corners that go dark when the player aims or moves fast are another matter: `small.rs`.)
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};

use larp_game::hooks::Function;
use larp_game::settings::ScreenEffect;

const CORNERS: usize = 0;
const EDGES: usize = 1;
const HAZE: usize = 2;
const FOCUS: usize = 3;
/// Which of them are left out.
static WITHOUT: [AtomicBool; 4] = [const { AtomicBool::new(false) }; 4];

fn left_out(effect: usize) -> bool {
    WITHOUT[effect].load(Relaxed)
}

/// Whether the player wants an effect.
pub fn keep(effect: ScreenEffect, kept: bool) {
    let effect = match effect {
        ScreenEffect::Vignette => CORNERS,
        ScreenEffect::DarkEdges => EDGES,
        ScreenEffect::HeatHaze => HAZE,
        ScreenEffect::DepthOfField => FOCUS,
        ScreenEffect::AimVignette => return,
    };
    WITHOUT[effect].store(!kept, Relaxed);
}

/// Depth of field stays off in gameplay and turns back on during cutscenes.
static FOCUS_IN_CUTSCENES_ONLY: AtomicBool = AtomicBool::new(false);
/// Whether we currently forced depth of field off (`focus` restores `MADE_FOR` only when turning back on).
static TAKEN: AtomicBool = AtomicBool::new(false);

pub fn focus_in_cutscenes_only(only: bool) {
    FOCUS_IN_CUTSCENES_ONLY.store(only, Relaxed);
}

fn focus_left_out(cutscene_plays: impl FnOnce() -> bool) -> bool {
    left_out(FOCUS) || (FOCUS_IN_CUTSCENES_ONLY.load(Relaxed) && !cutscene_plays())
}

/// Cutscene polling on the title's script thread (`scripthook::each_update`), ported from Tequila v1.1.0
/// (`recompdev/tequila`, `e08ac30a` / `156812b6`, GPL-3.0-or-later).
mod cutscenes {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use crate::scripthook::{self, Native};

    const IS_CUTSCENE_PLAYING: Native = Native { rva: 0x04bf_56c0, hash: 0x5729_0336_25ed_a6f2 };
    /// `IsCutscenePlaying` checks the cutscene state table before reading it; calling before the table exists faults at +0x248.
    const CUTSCENE_STATES: usize = 0x01d7_b380;
    const CUTSCENE_STATES_BEGINS: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x68];

    static WATCHED: AtomicBool = AtomicBool::new(false);
    static PLAYING: AtomicBool = AtomicBool::new(false);
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    static MATCHED: OnceLock<bool> = OnceLock::new();

    pub(super) fn cutscene_states_at(code: &[u8], rva: usize) -> Option<usize> {
        let rest = code.strip_prefix(&CUTSCENE_STATES_BEGINS)?.strip_prefix(&[0x48, 0x83, 0x3d])?;
        let far = i32::from_le_bytes(rest.get(..4)?.try_into().ok()?);
        if rest.get(4..7)? != [0, 0xb0, 1] {
            return None;
        }
        (rva + CUTSCENE_STATES_BEGINS.len() + 8).checked_add_signed(far as isize)
    }

    fn set_up() -> bool {
        static AT: OnceLock<Option<usize>> = OnceLock::new();
        let base = scripthook::base();
        if base == 0 {
            return false;
        }
        let at = AT.get_or_init(|| {
            let size = scripthook::image_size(base);
            let there = |rva: usize, len: usize| rva.checked_add(len).is_some_and(|end| end <= size);
            if !there(CUTSCENE_STATES, 32) {
                return None;
            }
            // SAFETY: inside the mapped image.
            let code = unsafe { std::slice::from_raw_parts((base + CUTSCENE_STATES) as *const u8, 32) };
            let at = cutscene_states_at(code, CUTSCENE_STATES).filter(|&at| at % 8 == 0 && there(at, 8));
            if at.is_none() {
                tracing::warn!("depth of field (cutscenes only): cutscene state table code did not match");
            }
            at
        });
        // SAFETY: aligned pointer in the mapped image's data, written by the title.
        at.is_some_and(|at| unsafe { &*((base + at) as *const AtomicUsize) }.load(Ordering::Acquire) != 0)
    }

    fn poll() {
        if !WATCHED.load(Ordering::Relaxed) {
            return;
        }
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        let now = Instant::now();
        {
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            if last.is_some_and(|at| now.duration_since(at) < Duration::from_millis(250)) {
                return;
            }
            *last = Some(now);
        }
        if !*MATCHED.get_or_init(|| scripthook::check(&[IS_CUTSCENE_PLAYING])) || !set_up() {
            PLAYING.store(false, Ordering::Relaxed);
            return;
        }
        // SAFETY: called on the title's script thread after `scripthook::check` and `set_up` verified the native and state table.
        let result = unsafe { scripthook::call(IS_CUTSCENE_PLAYING, &[]) };
        PLAYING.store((result[0] as u32) != 0, Ordering::Relaxed);
    }

    pub(super) fn register() {
        if !REGISTERED.swap(true, Ordering::Relaxed) {
            scripthook::each_update(poll);
        }
    }

    pub(super) fn plays() -> bool {
        WATCHED.store(true, Ordering::Relaxed);
        PLAYING.load(Ordering::Relaxed)
    }
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static ENGINES_EDGES: AtomicUsize = AtomicUsize::new(0);
static ENGINES_CORNERS: AtomicUsize = AtomicUsize::new(0);
static ENGINES_HAZE: AtomicUsize = AtomicUsize::new(0);

/// What the picture is multiplied with, for the programs that do it: a colour each for the top, the middle and the bottom, and for the left, the
/// middle and the right. Of colours that follow what is in the picture some goes on top of each. The rest says where they run into each other.
type Edges = [f32; 40];
const COLOURS: [usize; 6] = [0, 4, 8, 17, 21, 25];
const MORE: [usize; 6] = [14, 15, 16, 31, 32, 33];

/// The engine works that out for a frame. Both the program that adapts the brightness of parts of the picture and the last one over it get this.
extern "system" fn edges(settings: usize, out: *mut Edges) {
    // SAFETY: the engine's function, with its own arguments; it gives room for all of it.
    let out = unsafe {
        let engine: extern "system" fn(usize, *mut Edges) = std::mem::transmute(ENGINES_EDGES.load(Acquire));
        engine(settings, out);
        &mut *out
    };
    if left_out(EDGES) {
        COLOURS.iter().for_each(|&c| out[c..c + 3].fill(1.0));
        MORE.iter().for_each(|&m| out[m] = 0.0);
    }
}

/// Where darker corners lie, how they run out, their colour, and how much there is of them: at nought the engine's programs leave them out.
type Corners = [f32; 16];
const HOW_MUCH: usize = 7;
/// The engine has two of them. This is what it knows of the one that is always there.
const ALWAYS: usize = 0x765_9A80;

extern "system" fn corners(which: usize, out: *mut Corners, settings: usize) {
    // SAFETY: the engine's function, with its own arguments; it gives room for all of it.
    unsafe {
        let engine: extern "system" fn(usize, *mut Corners, usize) = std::mem::transmute(ENGINES_CORNERS.load(Acquire));
        engine(which, out, settings);
        if left_out(CORNERS) && which == BASE.load(Relaxed) + ALWAYS {
            (*out)[HOW_MUCH] = 0.0;
        }
    }
}

/// Whether a frame has shimmering air. The engine asks this before it draws anything of a frame, and leaves out all that has to do with it if not.
extern "system" fn haze(settings: usize) -> u8 {
    // SAFETY: the engine's own object, on a thread of its that is not at it yet.
    unsafe { focus(BASE.load(Relaxed) + focus::OBJECT, cutscenes::plays) };
    if left_out(HAZE) {
        return 0;
    }
    // SAFETY: the engine's function, with its own argument.
    unsafe {
        let engine: extern "system" fn(usize) -> u8 = std::mem::transmute(ENGINES_HAZE.load(Acquire));
        engine(settings)
    }
}

/// What blurs that which is out of focus.
mod focus {
    /// Where the engine keeps it.
    pub(super) const OBJECT: usize = 0x9E2_4E70;
    /// In which of its ways it works. Nought: not at all, as when it could not be set up.
    pub(super) const WAY: usize = 0x1B8;
    /// The way it was set up for.
    pub(super) const MADE_FOR: usize = 0xA4;
}

/// # Safety
/// The engine keeps its object, or nothing, at `kept`; nobody else is at it.
unsafe fn focus(kept: usize, cutscene_plays: impl FnOnce() -> bool) {
    // SAFETY: by contract.
    unsafe {
        let object = (kept as *const usize).read();
        if object == 0 {
            return;
        }
        let way = (object + focus::WAY) as *mut u32;
        let out = focus_left_out(cutscene_plays);
        let wanted = match out {
            true => 0,
            false if TAKEN.load(Relaxed) => ((object + focus::MADE_FOR) as *const u32).read(),
            false => return,
        };
        TAKEN.store(out, Relaxed);
        if way.read() != wanted {
            way.write(wanted);
        }
    }
}

/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    let at = |rva, entry| Function { rva, entry, rip_relative: &[] };
    BASE.store(base, Relaxed);
    cutscenes::register();
    // SAFETY: by contract; the signatures are read in the engine's code.
    unsafe {
        super::before(base, &at(0x25F_2A60, &[0x48, 0x81, 0xEC, 0xD8, 0, 0, 0]), edges as *const () as usize, &ENGINES_EDGES, "the darker edges")?;
        let entry = &[0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xA0, 0, 0, 0];
        super::before(base, &at(0x67_E110, entry), corners as *const () as usize, &ENGINES_CORNERS, "the darker corners")?;
        super::before(base, &at(0xAA_1290, &[0x56, 0x48, 0x83, 0xEC, 0x20]), haze as *const () as usize, &ENGINES_HAZE, "the shimmering air")
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// (The switches are the whole program's.)
    static ONE: Mutex<()> = Mutex::new(());

    fn without<T>(effect: ScreenEffect, f: impl FnOnce() -> T) -> T {
        keep(effect, false);
        let got = f();
        keep(effect, true);
        got
    }

    #[test]
    fn without_darker_edges_the_picture_is_multiplied_with_one() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        extern "system" fn engine(settings: usize, out: *mut Edges) {
            // SAFETY: this test's.
            unsafe { *out = std::array::from_fn(|i| (settings + i) as f32) };
        }
        ENGINES_EDGES.store(engine as *const () as usize, Release);
        let ask = || {
            let mut out = [0.0; 40];
            edges(100, &mut out);
            out
        };
        let whole = ask();
        assert_eq!(whole, std::array::from_fn(|i| (100 + i) as f32));
        let plain = without(ScreenEffect::DarkEdges, ask);
        // As the program reads them: three colours down and three across, and what goes on top of each.
        for (colour, more) in [(0, 14), (4, 15), (8, 16), (17, 31), (21, 32), (25, 33)] {
            assert_eq!((&plain[colour..colour + 3], plain[more]), (&[1.0; 3][..], 0.0));
        }
        let changed = (0..40).filter(|&i| plain[i] != whole[i]).count();
        assert_eq!(changed, 24, "the rest stays");
        assert_eq!(ask(), whole, "and it comes back");
    }

    #[test]
    fn only_the_corners_that_are_always_dark_are_left_out() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        extern "system" fn engine(_: usize, out: *mut Corners, settings: usize) {
            // SAFETY: this test's.
            unsafe { *out = [settings as f32; 16] };
        }
        ENGINES_CORNERS.store(engine as *const () as usize, Release);
        let ask = |which| {
            let mut out = [0.0; 16];
            corners(BASE.load(Relaxed) + which, &mut out, 3);
            out
        };
        assert_eq!(ask(ALWAYS), [3.0; 16]);
        let (always, other) = without(ScreenEffect::Vignette, || (ask(ALWAYS), ask(ALWAYS + 0x110)));
        assert_eq!(always, std::array::from_fn(|i| if i == HOW_MUCH { 0.0 } else { 3.0 }));
        assert_eq!(other, [3.0; 16]);
    }

    #[test]
    fn what_is_out_of_focus_is_blurred_as_it_was_set_up_or_not_at_all() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        focus_in_cutscenes_only(false);
        let mut object = vec![0u32; 0x2A0 / 4];
        let (way, made_for) = (focus::WAY / 4, focus::MADE_FOR / 4);
        (object[way], object[made_for]) = (4, 4);
        let kept = object.as_mut_ptr() as usize;
        // SAFETY: this test's own.
        let turn = || unsafe { focus(&raw const kept as usize, || panic!("nobody is to be asked")) };
        let now = || unsafe { ((kept + focus::WAY) as *const u32).read() };
        turn();
        assert_eq!(now(), 4);
        without(ScreenEffect::DepthOfField, turn);
        assert_eq!(now(), 0);
        turn();
        assert_eq!(now(), 4);
        // There is none yet.
        // SAFETY: as above.
        unsafe { focus(&raw const *Box::new(0usize) as usize, || false) };
    }

    #[test]
    fn the_blur_is_there_by_the_choice_and_the_cutscene() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut object = vec![0u32; 0x2A0 / 4];
        let (way, made_for) = (focus::WAY / 4, focus::MADE_FOR / 4);
        (object[way], object[made_for]) = (4, 4);
        let kept = object.as_mut_ptr() as usize;
        // SAFETY: this test's own.
        let turn = |plays: bool| unsafe {
            focus(&raw const kept as usize, || plays);
            ((kept + focus::WAY) as *const u32).read()
        };
        // Off, cutscenes only and on, each in play, in a cutscene and in play again.
        for (kept_at_all, only, want) in [(false, false, [0, 0, 0]), (true, true, [0, 4, 0]), (true, false, [4, 4, 4])] {
            keep(ScreenEffect::DepthOfField, kept_at_all);
            focus_in_cutscenes_only(only);
            assert_eq!([turn(false), turn(true), turn(false)], want, "kept {kept_at_all}, only {only}");
        }
        keep(ScreenEffect::DepthOfField, true);
        focus_in_cutscenes_only(false);
        assert_eq!(turn(false), 4);
    }

    #[test]
    fn a_cutscene_is_only_asked_about_where_its_states_are_known() {
        let code = [
            0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x68,
            0x48, 0x83, 0x3d, 0x4c, 0x17, 0xc7, 0x08, 0x00, 0xb0, 0x01,
        ];
        assert_eq!(cutscenes::cutscene_states_at(&code, 0x01d7_b380), Some(0x0a9e_cae0));
        assert_eq!(cutscenes::cutscene_states_at(&code[..18], 0x01d7_b380), None);
    }
}
