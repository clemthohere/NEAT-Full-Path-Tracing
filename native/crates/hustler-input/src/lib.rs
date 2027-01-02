//! Controllers, keyboard and mouse of a PC, for the game's own engine.
//!
//! The engine read its pads and its keyboard through the console's library. Here the engine's functions that did so are ours ([`engine`]): they
//! give it one pad, which all pads, keys and mouse are together, and the keyboard's keys, all read once as a frame begins ([`frame`]). Pads
//! are read through XInput ([`xinput`]) or, Sony's, directly ([`playstation`]); keys and mouse become a pad by the player's `bindings.ini`
//! ([`mnk`]), and where the game can take them as they are it gets them so: the camera ([`mouselook`]), the menus and the map
//! ([`menumouse`]), driving ([`vehicle`]), and actions that no pad has a button for ([`native_actions`]).
//!
//! No reading waits: whatever can take time (a pad that has gone, motors, looking for new pads) is a thread's of its own.

mod band;
mod controls_ini;
mod create_tap;
mod driving;
mod engine;
mod feedback;
mod feel;
pub mod flight;
mod frame;
mod gameinput_shim;
pub mod gin_feel;
mod haptics;
pub mod impulse;
mod joined;
mod keys;
mod mapmark;
mod menumouse;
pub mod mnk;
mod mouselook;
mod native_actions;
pub mod pad;
pub mod pad_camera;
mod pads;
mod playstation;
#[cfg(test)]
mod program_tests;
mod prompts;
mod ps5_trigger;
mod rumble;
mod scopelook;
mod script;
mod sdl;
pub mod strength;
pub mod touchpad;
mod vehicle;
pub mod vibration;
mod xinput;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Once, OnceLock};

use larp_loader::LoadedImage;

use feedback::Feedback;
// For a panel that shows and changes the settings in `bindings.ini`, as the rest of [`mnk`]'s public half is.
pub use engine::{bind_gameinput, refresh_truekeys_pad_calls};
pub use haptics::{DUALSENSE_MOD, defer_to_mod as defer_haptics_to_mod};
pub use vehicle::{AutoCenterMode, auto_center_hook_active};

// FasterMP owns F8 and F9 only for this process and only if both DLLs loaded.
// Ported from Tequila v1.0.0 (`tequila-input/src/lib.rs`, GPL-3.0-or-later).
static MOD_KEYS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn reserve_mod_key(f: u8) {
    if (2..=12).contains(&f) {
        MOD_KEYS.fetch_or(1 << f, Ordering::Release);
    }
}
pub fn mod_key(vk: usize) -> bool {
    (0x71..=0x7b).contains(&vk) && MOD_KEYS.load(Ordering::Acquire) & (1 << (vk - 0x6f)) != 0
}

static FASTERMP: OnceLock<()> = OnceLock::new();

pub fn use_fastermp_keys() {
    let _ = FASTERMP.set(());
}

pub fn fastermp_keys() -> bool {
    FASTERMP.get().is_some()
}

/// External input mods whose cursor lock / look-hook ownership we cooperate with.
/// Ported from Tequila v1.0.0 (`tequila-input/src/lib.rs`, GPL-3.0-or-later).
pub const EXTERNAL_INPUT_MODS: &[&str] = &[
    "native_input.dll",
    "truekeys.dll",
    "truekey.dll",
    "truekeys.asi",
    "truekey.asi",
    "native-truekeys.dll",
    "native_truekeys.dll",
];

static EXTERNAL_INPUT_MOD: AtomicBool = AtomicBool::new(false);
/// Records that an external input mod (e.g. `native_input.dll`, `TrueKey.dll`) was loaded.
pub fn note_external_input_mod(name: &str) {
    if !EXTERNAL_INPUT_MOD.swap(true, Ordering::Release) {
        tracing::info!(mod_name = name, "input: external input mod detected");
    }
}

/// Returns `true` when an external input mod was recorded via [`note_external_input_mod`].
pub(crate) fn external_input_mod() -> bool {
    EXTERNAL_INPUT_MOD.load(Ordering::Acquire)
}

static TRUEKEYS: AtomicBool = AtomicBool::new(false);

/// The keyboard and the mouse are TrueKeys' (`why`: how that is known). Ours are as with `Enabled = 0` in `bindings.ini`, which its own README asks of
/// a host: no pad made of keys, no actions, no look, no key caps. Before [`install`], and before anything here reads the bindings.
pub fn yield_to_truekeys(why: &str) {
    note_external_input_mod("TrueKeys");
    if !TRUEKEYS.swap(true, Ordering::Release) {
        tracing::info!("input: NEAT's own mouse and keyboard are off, TrueKeys has them ({why}); LARP_TRUEKEYS=0 gives them back");
    }
    engine::refresh_truekeys_pad_calls();
}

/// Whether [`yield_to_truekeys`] was said.
pub fn truekeys() -> bool {
    TRUEKEYS.load(Ordering::Acquire)
}

/// The one build of the game that this is made for (BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// What the input needs from the program around it.
pub struct Host {
    /// The game's program as it is mapped: the pictures of the prompts are changed through it.
    pub image: LoadedImage,
    /// The number of the frame being made: a script of inputs can wait for one.
    pub frame: fn() -> u64,
    /// The world has been drawn: such a script leaves out what was meant for the menus before it.
    pub world_drawn: fn() -> bool,
    /// Pads, keys and mouse are kept from the game: a panel of ours has them. Nothing else may ever do that, no test either: whoever sits there can
    /// always take over. Asked once a frame and for every message.
    pub held_out: fn() -> bool,
    /// Toggles first-person camera for the current session when a controller camera chord fires.
    pub toggle_first_person: fn(),
}

static HOST: OnceLock<Host> = OnceLock::new();

fn held_out() -> bool {
    HOST.get().is_some_and(|host| (host.held_out)())
}

fn toggle_first_person() {
    if let Some(host) = HOST.get() {
        (host.toggle_first_person)();
    }
}

/// The number of the frame being made, and whether the world has been drawn.
fn progress() -> (u64, bool) {
    HOST.get().map_or((0, false), |host| ((host.frame)(), (host.world_drawn)()))
}

/// Puts ours in the place of the engine's functions that asked the console's library, and begins looking for pads. An error means that nothing
/// was changed. What is only more than the console had (the mouse's camera, the prompts, a pad's haptics) says for itself in the log if it
/// cannot be there.
///
/// # Safety
/// `base` is where the program of this build is mapped, and nothing of it runs yet.
pub unsafe fn install(base: usize, host: Host) -> Result<(), String> {
    let image = host.image.clone();
    if image.base() != base {
        return Err(format!("the program is mapped at {:#x}, not at {base:#x}", image.base()));
    }
    // SAFETY: the caller's promise.
    unsafe { engine::install(base) }?;
    // The engine's functions being ours now, this is the first time.
    let _ = HOST.set(host);
    frame::begin(script::load());
    let controls = controls_ini::all();
    let get = |key: &str| controls.get(key).cloned();
    vibration::sync(get);
    strength::sync(get);
    strength::bind(get);
    if let Some(bind) = std::env::var("LARP_PAD_FIRST_PERSON")
        .ok()
        .or_else(|| controls.get("pad_first_person").cloned())
        .and_then(|v| pad_camera::Bind::parse(&v))
    {
        pad_camera::set_binding(bind.choice());
    }
    pads::start();
    impulse::start();
    rumble::start();
    let size = image.info().size_of_image as usize;
    // SAFETY: the caller's promise; each compares the program's code before it changes any.
    unsafe {
        if !truekeys() {
            prompts::install(&image);
        }
        playstation::install_hook(base, size);
        driving::install(base, size);
        haptics::install(base, size);
        mapmark::install(base);
        if !truekeys() {
            mouselook::install_asked(base);
            scopelook::install(base, size);
            vehicle::install(base);
            native_actions::install(base);
        }
    }
    if truekeys() {
        tracing::info!("input: TrueKeys owns keyboard, mouse and prompts; NEAT keeps pads");
    } else {
        tracing::info!("input: pads, keyboard and mouse are ours");
    }
    Ok(())
}

/// Says `what` once; for a panic that must not get into the engine or into Windows.
fn survived<T>(once: &'static Once, what: &str, work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|_| once.call_once(|| tracing::error!("input: {what}"))).ok()
}

/// The window's messages (raw input, keys, wheel, focus): an answer when the message is ours.
pub fn window_message(window: isize, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    static ONCE: Once = Once::new();
    survived(&ONCE, "a message of the window's was not understood", || {
        keys::window_message(message, wparam, lparam);
        frame::window_message(message, lparam);
        mnk::window_message(window as _, message, wparam, lparam)
    })?
}

/// What all pads together read in this frame, also while [`Host::held_out`] keeps them from the game: for a panel of ours, since nobody else
/// reads the pads.
pub fn pads_now() -> pad::PadState {
    frame::pads_now()
}

/// Claims the engine's virtual pad on the next pad-book update without waiting for a button press.
pub fn claim_virtual_pad() {
    engine::claim_virtual_pad();
}

/// Holds the left or the right stick of the first pad there, from -1 to 1 and up positive, for a scene that walks the player; `None` lets it go. It is
/// nobody's hand ([`untouched_for`]), and the player's own takes the stick over at once.
pub fn hold_stick(right: bool, at: Option<(f32, f32)>) {
    frame::hold_stick(right, at);
}

/// The same with the left or the right trigger, from 0 to 1.
pub fn hold_trigger(right: bool, at: Option<f32>) {
    frame::hold_trigger(right, at);
}

/// Presses a button of the first pad for that long, by its name in [`script`]'s list. It is nobody's hand either.
pub fn press_button(name: &str, held: std::time::Duration) -> Result<(), String> {
    frame::press_button(script::button(name)?, held);
    Ok(())
}

/// Whatever [`press_button`] still holds is let go.
pub fn release_buttons() {
    frame::release_buttons();
}

/// Whether [`press_button`] knows a button by that name.
pub fn is_button(name: &str) -> bool {
    script::button(name).is_ok()
}

/// How long ago the player last did something in the game's window with a pad, a key or the mouse, in a panel of ours too; `None`: nothing yet. What a script of inputs or a scene presses is nobody's hand.
pub fn untouched_for() -> Option<std::time::Duration> {
    frame::untouched_for()
}

/// Whether the title is paused, by its own flags or its pause menu, or shows its map, with somebody playing.
pub fn paused() -> bool {
    // SAFETY: the host owns the verified retail image until the program exits.
    HOST.get().is_some_and(|host| unsafe { mouselook::paused(host.image.base()) })
}

/// Whether the title's Photo Mode is currently active (`*CPhotoModeMgr == 2`).
pub fn photo_mode() -> bool {
    // SAFETY: the host owns the verified retail image until the program exits.
    HOST.get().is_some_and(|host| unsafe { mouselook::photo_mode(host.image.base()) })
}

/// The title is loading or showing its front end, outside the pause menu (Tequila v2.0.0 `90f006fa`).
pub fn on_loading_screen() -> bool {
    // SAFETY: the host owns the verified retail image until the program exits.
    HOST.get().is_some_and(|host| unsafe { mouselook::loading(host.image.base()) })
}

/// Whether somebody presses something this very moment, whatever the frames do. (While they go on, [`untouched_for`] says it.)
pub fn stirs() -> bool {
    frame::stirs()
}

/// Imports still to bind. If a mod could have chained the shim during startup,
/// leave its slot alone when the rest of the imports are filled.
/// Ported from Tequila v1.0.0 (`tequila-input/src/lib.rs`, GPL-3.0-or-later).
pub fn imports() -> Vec<(&'static str, &'static str, usize)> {
    if engine::game_input_slot_fn().is_some() {
        return Vec::new();
    }
    vec![("gameinput.dll", "#1", gameinput_shim::game_input_create as *const () as usize)]
}

/// The end: motors off, the pads' light as it was, triggers released, and nothing turns them on again, whatever the game still asks for. For every
/// way out of the program, while its threads still run; more than once does no harm. A pad that does not answer is waited for a quarter of a
/// second.
pub fn shut_down() {
    impulse::stop();
    haptics::stop();
    rumble::stop();
    playstation::stop_rumble();
}

/// Whether this is the process of its own that `test` (by its path) wants, because it changes for good what other tests need as it was. Anywhere
/// else this makes one for it, with `variables` set, and requires that the test ran there and passed.
#[cfg(test)]
pub(crate) fn alone(test: &str, variables: &[(&str, &dyn AsRef<std::ffi::OsStr>)]) -> bool {
    const ALONE: &str = "HUSTLER_TEST_ALONE";
    if std::env::var(ALONE).is_ok_and(|alone| alone == test) {
        return true;
    }
    let (_, name) = test.split_once("::").unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child.args(["--exact", name, "--nocapture", "--include-ignored"]).env(ALONE, test);
    for (variable, value) in variables {
        child.env(variable, value);
    }
    let child = child.output().unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success() && said.contains("1 passed;"), "{said}{}", String::from_utf8_lossy(&child.stderr));
    print!("{said}");
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_exposes_gameinput_shim() {
        let [(library, function, address)] = imports()[..] else { panic!("one function") };
        assert_eq!((library, function), ("gameinput.dll", "#1"));
        assert_eq!(address, gameinput_shim::game_input_create as *const () as usize);
        let mut object = std::ptr::null();
        assert_eq!(unsafe { gameinput_shim::game_input_create(&mut object) }, gameinput_shim::S_OK);
        assert!(!object.is_null());
        assert!(unsafe { gameinput_shim::game_input_create(std::ptr::null_mut()) } < 0);
    }

    #[test]
    fn external_input_mod_list_matches_supported_names() {
        for name in ["native_input.dll", "truekeys.dll", "truekey.dll", "truekeys.asi", "truekey.asi", "native-truekeys.dll", "native_truekeys.dll"] {
            assert!(EXTERNAL_INPUT_MODS.contains(&name), "missing {name}");
        }
    }

    /// TrueKeys has the keyboard and the mouse: ours are as with `Enabled = 0`, and nothing is written for them.
    #[test]
    fn truekeys_turns_ours_off() {
        let ini = std::env::temp_dir().join(format!("neat-truekeys-{}.ini", std::process::id()));
        if !alone(concat!(module_path!(), "::truekeys_turns_ours_off"), &[("LARP_MNK", &"1"), ("LARP_MNK_BINDINGS", &ini)]) {
            assert!(!ini.exists());
            return;
        }
        assert!(!truekeys() && !external_input_mod());
        yield_to_truekeys("a test");
        assert!(truekeys() && external_input_mod());
        assert!(!mnk::enabled());
        assert!(mnk::aim_settings().is_none() && mnk::vehicle_settings().is_none() && mnk::native_action_settings().is_none());
    }

    #[test]
    fn a_panic_stays_here_and_is_said_once() {
        static ONCE: Once = Once::new();
        assert_eq!(survived(&ONCE, "test", || 5), Some(5));
        assert_eq!(survived(&ONCE, "test", || -> i32 { panic!("expected by a test") }), None);
        assert!(ONCE.is_completed());
    }
}
