//! One frame's input, read as the frame begins.
//!
//! Pads, keys and mouse are read at one moment, on the thread that makes the frame, when the engine asks for the first of them
//! ([`crate::engine`]). Everything it asks afterwards is answered from that, so a press reaches the game in the very frame that reads it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::create_tap::CreateTap;
use crate::joined::{AutoHid, InHand, MotorTarget, any_pressed, joined_input, select_host_pads};
use crate::keys::{self, Kept, Keys};
use crate::pad::{LastInput, OURS, PADS, PadState, fallback, merged, note_input, stand_in, with_keys};
use crate::script::{Scripted, played_over};
use crate::{flight, menumouse, mnk, pads, playstation, rumble, strength};

/// The game's window is in front. Until a frame has looked it counts as if it were.
static FOCUSED: AtomicBool = AtomicBool::new(true);
/// ... and nothing of ours has the input.
static THE_GAMES: AtomicBool = AtomicBool::new(false);
/// When the player last did something in the game's window: milliseconds by [`clock`] and one (0: nothing yet).
static TOUCHED: AtomicU64 = AtomicU64::new(0);

/// What the engine is told in this frame.
#[derive(Clone, Copy)]
pub(crate) struct Shown {
    pub(crate) pad: PadState,
    /// The buttons of the pad's last state that was another one than this.
    pub(crate) before: u32,
}

static SHOWN: Mutex<Shown> = Mutex::new(Shown { pad: PadState::REST, before: 0 });
/// What a scene holds of the first pad: the left and the right stick ([`crate::hold_stick`]), the triggers ([`crate::hold_trigger`]), and buttons,
/// each until its moment ([`crate::press_button`]).
struct Played {
    sticks: [Option<(f32, f32)>; 2],
    triggers: [Option<f32>; 2],
    buttons: Vec<(Instant, u32)>,
}

static PLAYED: Mutex<Played> = Mutex::new(Played { sticks: [None; 2], triggers: [None; 2], buttons: Vec::new() });
/// What all pads together read, also while something of ours has the input.
static PADS_NOW: Mutex<PadState> = Mutex::new(PadState::REST);

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn focused() -> bool {
    FOCUSED.load(Relaxed)
}

/// Whether this frame's input is the game's: its window is in front, and nothing of ours has the input.
pub(crate) fn is_the_games() -> bool {
    THE_GAMES.load(Relaxed)
}

/// Whether this frame's pad input is the game's.
pub(crate) fn is_the_pads() -> bool {
    THE_GAMES.load(Relaxed)
}

#[cfg(test)]
pub(crate) fn play(on: bool) {
    THE_GAMES.store(on, Relaxed);
}

fn clock() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// The player did something just now; it counts if the game's window is in front, for the game or for a panel of ours.
pub(crate) fn touched() {
    if focused() {
        TOUCHED.store(clock() + 1, Relaxed);
    }
}

use windows_sys::Win32::UI::WindowsAndMessaging as wm;

/// A free mouse (on the pause menu, the map, a panel): it holds no button down and is no raw look, so only its messages say that somebody uses it.
/// Ported from Tequila v1.1.0 (`recompdev/tequila`, `6b0d1a65`, GPL-3.0-or-later).
struct FreeMouse {
    /// Where its cursor was when it last counted, or was first seen.
    at: Option<[i32; 2]>,
}

impl FreeMouse {
    /// So many pixels are a hand's. Windows says "moved" of a cursor at rest too, and the desk may be knocked.
    const MOVED: i32 = 4;
    const NEW: Self = Self { at: None };

    /// Whether a message of the window's says that somebody uses it.
    fn is_used(&mut self, message: u32, lparam: isize) -> bool {
        match message {
            wm::WM_MOUSEMOVE => {
                let now = [i32::from(lparam as i16), i32::from((lparam >> 16) as i16)];
                let from = *self.at.get_or_insert(now);
                let dx = i64::from(now[0]) - i64::from(from[0]);
                let dy = i64::from(now[1]) - i64::from(from[1]);
                let moved = dx * dx + dy * dy >= i64::from(Self::MOVED).pow(2);
                if moved {
                    self.at = Some(now);
                }
                moved
            }
            wm::WM_MOUSEWHEEL | wm::WM_MOUSEHWHEEL => true,
            _ => false,
        }
    }
}

/// The window's messages about a free mouse: they come between the frames, however few those are.
pub(crate) fn window_message(message: u32, lparam: isize) {
    static MOUSE: Mutex<FreeMouse> = Mutex::new(FreeMouse::NEW);
    if matches!(message, wm::WM_MOUSEMOVE | wm::WM_MOUSEWHEEL | wm::WM_MOUSEHWHEEL) && lock(&MOUSE).is_used(message, lparam) {
        touched();
    }
}

pub(crate) fn untouched_for() -> Option<Duration> {
    let at = TOUCHED.load(Relaxed);
    (at != 0).then(|| Duration::from_millis((clock() + 1).saturating_sub(at)))
}

/// Something is pressed now: a key or a button of the mouse in the game's window, or an Xbox pad. Then it was touched.
pub(crate) fn stirs() -> bool {
    let stirs = keys::window().is_some() && (!keys::down().is_empty() || crate::xinput::pressed());
    if stirs {
        touched();
    }
    stirs
}

pub(crate) fn hold_stick(right: bool, at: Option<(f32, f32)>) {
    lock(&PLAYED).sticks[usize::from(right)] = at;
}

pub(crate) fn hold_trigger(right: bool, at: Option<f32>) {
    lock(&PLAYED).triggers[usize::from(right)] = at;
}

pub(crate) fn press_button(bit: u32, held: Duration) {
    lock(&PLAYED).buttons.push((Instant::now() + held, bit));
}

pub(crate) fn release_buttons() {
    lock(&PLAYED).buttons.clear();
}

pub(crate) fn shown() -> Shown {
    *lock(&SHOWN)
}

pub(crate) fn pads_now() -> PadState {
    *lock(&PADS_NOW)
}

impl Shown {
    fn next(&mut self, pad: PadState) {
        if pad != self.pad {
            *self = Self { pad, before: self.pad.buttons };
        }
    }
}

/// What is kept from one frame to the next.
struct Reader {
    /// The PlayStation pads' waits are counted from here.
    began: Instant,
    script: Option<Scripted>,
    auto: AutoHid,
    in_hand: InHand,
    /// What the Xbox pads read last, by their places in Windows.
    xbox: [Option<PadState>; PADS],
    /// What the host pads read, by their places.
    pads: [Option<PadState>; PADS],
    /// What the PlayStation pads read, by their numbers, the one in the player's hands first.
    reports: Vec<(u64, PadState)>,
    /// The pads whose motors turn.
    motors: Vec<MotorTarget>,
    /// A pad was used: from then on a keyboard without bindings is a keyboard, and no stand-in for a pad.
    pad_used: bool,
    create: CreateTap,
    /// Create pressed alone is the game's View.
    create_is_view: bool,
    buttons: Kept,
    keys: Kept,
    /// Something of ours had the input in the frame before.
    out: bool,
    /// The next frame shows every press since this one, not only the last.
    every_press: bool,
    /// The keyboard in the frame before.
    held: Keys,
    /// Optional controller first-person camera chord (`Triangle/Y + D-Pad Down`, etc.).
    camera: Option<(crate::pad_camera::Bind, crate::pad_camera::Camera)>,
    in_play: bool,
}

/// What all pads together read, and which kind of them the player is using.
struct Pads {
    all: PadState,
    used: Option<LastInput>,
}

impl Reader {
    fn new(script: Option<Scripted>) -> Self {
        Self {
            began: Instant::now(),
            script,
            auto: AutoHid::default(),
            in_hand: InHand::default(),
            xbox: [None; PADS],
            pads: [None; PADS],
            reports: Vec::new(),
            motors: Vec::new(),
            pad_used: false,
            create: CreateTap::default(),
            create_is_view: crate::create_tap::wanted(),
            buttons: Kept::default(),
            keys: Kept::default(),
            out: false,
            every_press: false,
            held: Keys::default(),
            camera: None,
            in_play: false,
        }
    }

    fn camera(&mut self, bind: crate::pad_camera::Bind, in_play: bool) {
        self.in_play = in_play;
        if bind == crate::pad_camera::Bind::Off {
            self.camera = None;
        } else if self.camera.as_ref().is_none_or(|(old, _)| *old != bind) {
            self.camera = Some((bind, crate::pad_camera::Camera::default()));
        }
    }

    /// The pads' part of a frame, after the Xbox pads were read; `read` reads the PlayStation pads.
    fn pads(&mut self, mode: playstation::Mode, focused: bool, now: u64, read: impl FnOnce(&mut Vec<(u64, PadState)>)) -> Pads {
        self.auto.sample(mode, &self.pads, now, &mut self.reports, |out| {
            read(out);
            self.in_hand.first(out);
        });
        self.auto.streams = crate::haptics::streams();
        playstation::beside_remapper(self.auto.twins.any());
        let mut pads = self.pads;
        if focused {
            self.auto.motor_targets(mode, &pads, &self.reports, &mut self.motors);
        } else {
            // Everything is let go, and no motor turns, until the player is back.
            pads.fill(None);
            self.reports.clear();
            self.motors.clear();
        }
        let active = any_pressed(&pads);
        let mut hid = self.reports.first().copied();
        let used = select_host_pads(mode, &mut pads, active, hid.map(|(_, pad)| pad));
        if let Some((bind, camera)) = &mut self.camera {
            let connections = [crate::pad_camera::PadConnection::XInput; PADS];
            camera.poll(*bind, &connections, &mut pads, &mut hid, focused && self.in_play);
        }
        // The script plays on the first pad, for runs nobody plays: without the focus too, and it is no player's hand.
        if let Some(script) = &self.script {
            pads[0] = Some(script.over(pads[0].unwrap_or_default()));
        }
        // (No player's hand either: a scene's walk or drive.)
        let mut played = lock(&PLAYED);
        let buttons = played.buttons.iter().fold(0, |all, &(_, bit)| all | bit);
        if (played.sticks, played.triggers, buttons) != ([None; 2], [None; 2], 0) {
            pads[0] = Some(played_over(played.sticks, played.triggers, buttons, pads[0].unwrap_or_default()));
        }
        // (Behind the frame, so that the shortest press is seen in one.)
        let moment = Instant::now();
        played.buttons.retain(|&(until, _)| until > moment);
        drop(played);
        Pads { all: joined_input(mode, &pads, hid.map(|(_, pad)| pad)), used }
    }

    /// The game's part of what the pads read, nothing while something of ours has the input (`out`).
    fn game_pad(&mut self, out: bool, all: PadState) -> PadState {
        let buttons = self.buttons.pass_buttons(out, all.buttons & !OURS);
        if out { PadState::REST } else { PadState { buttons, ..all } }
    }
}

static READER: Mutex<Option<Reader>> = Mutex::new(None);

/// The script to play, if there is one. Before the first frame.
pub(crate) fn begin(script: Option<Scripted>) {
    *lock(&READER) = Some(Reader::new(script));
}

/// Reads everything for the frame that begins. The answer is the keyboard's keys.
pub(crate) fn next() -> Keys {
    let window = keys::window();
    let focused = window.is_some();
    let (out, (made, world)) = (crate::held_out(), crate::progress());
    FOCUSED.store(focused, Relaxed);
    THE_GAMES.store(focused && !out, Relaxed);

    let mut reader_guard = lock(&READER);
    let reader = reader_guard.get_or_insert_with(|| Reader::new(None));
    if let Some(script) = &mut reader.script {
        script.advance(Instant::now(), made, world);
    }
    let bind = crate::pad_camera::binding();
    let playing = bind != crate::pad_camera::Bind::Off && focused && !out && world && crate::vehicle::in_world();
    reader.camera(bind, playing);
    reader.pads = pads::read(&mut reader.xbox);
    let now = reader.began.elapsed().as_micros() as u64;
    let Pads { mut all, used } = reader.pads(playstation::mode(), focused, now, playstation::pads_into);
    let toggle_fp = !out && reader.camera.as_mut().is_some_and(|(_, camera)| camera.take());
    rumble::route(&reader.motors);
    if !focused {
        // (The pad reads as let go then, which is no press of Create.)
        reader.create.spend();
    }
    if reader.create_is_view {
        let raw = all.buttons;
        if out {
            reader.create.spend();
        }
        reader.create.step(raw, &mut all, Instant::now());
    }
    all.buttons &= !OURS;
    *lock(&PADS_NOW) = all;
    if let Some(input) = used
        && !out
    {
        note_input(input);
        menumouse::on_pad_activity();
        reader.pad_used = true;
    }
    let pad = flight::pad(reader.game_pad(out, all));

    let down = if focused { keys::down() } else { Keys::default() };
    // (Fingers only: the script's presses are not in `used`, and those a scene makes come as messages of the window's.)
    if used.is_some() || !down.is_empty() {
        touched();
    }
    let passed = reader.keys.pass(out, flight::keys(out, down));
    if out || reader.out {
        // What was pressed for something of ours, the key that closed it among them.
        keys::forget_all();
    }
    reader.out = out;
    if focused && !out {
        strength::frame();
    }
    let held = keys::frame(passed, if reader.every_press { keys::ALL } else { keys::LAST });
    let previous = std::mem::replace(&mut reader.held, held);
    menumouse::on_keys(held, previous, crate::mouselook::ui_mode, mnk::only_button);
    let typed = mnk::sample(window.filter(|_| !out), keys::was_unfocused(), held, passed.buttons());
    reader.every_press = typed.as_ref().is_some_and(|typed| typed.retain_taps);
    let mut keyboard = held.without(keys::MOUSE);
    let mut pad = pad;
    let mut typed = if crate::truekeys() {
        if world || reader.pad_used { PadState::REST } else { stand_in(keyboard) }
    } else {
        match typed {
            Some(typed) => typed.pad,
            None if reader.pad_used => PadState::REST,
            None => fallback(keyboard),
        }
    };
    let games = focused && !out;
    // External GameInput hooks and in-place vtable wrappers read this frame's state
    // once per frame (ported from Tequila v1.0.0, commit 2560917, GPL-3.0-or-later).
    let hooked = games && crate::gameinput_shim::external_gameinput_hooked();
    if hooked {
        let (mod_keys, controller) = through_mod(pad, keyboard);
        if let Some(mod_keys) = mod_keys {
            keyboard = mod_keys.without(keys::MOUSE);
        }
        if let Some(controller) = controller {
            pad = controller;
            typed = PadState::REST;
        }
    }
    let wrapped = games && !hooked && crate::gameinput_shim::shim_wrapped();
    if wrapped {
        let published = with_keys(pad, &typed);
        let (mod_keys, mod_pad) = through_wrapper(published, keyboard);
        let ours = published.buttons & OURS;
        if let Some(mod_pad) = mod_pad
            && mod_pad != (PadState { buttons: published.buttons & !OURS, ..published })
        {
            pad = PadState { buttons: mod_pad.buttons | ours, ..mod_pad };
            typed = PadState::REST;
        }
        if let Some(mod_keys) = mod_keys
            && mod_keys != keyboard
        {
            keyboard = mod_keys.without(keys::MOUSE);
        }
    }
    if !(hooked || wrapped) {
        crate::gameinput_shim::publish(pad, keyboard);
    }
    if !pad.pressed() && (!keyboard.is_empty() || typed.pressed()) {
        note_input(LastInput::KeyboardMouse);
    }
    lock(&SHOWN).next(with_keys(pad, &typed));
    drop(reader_guard);
    if toggle_fp {
        crate::toggle_first_person();
    }
    keyboard
}

/// The keys and the pad that an external GameInput hook makes of this frame's; `None` where it has nothing to say. A mod that never reads our pad has
/// one of its own beside the player's controller, which goes on playing then.
pub(crate) fn through_mod(pad: PadState, keyboard: Keys) -> (Option<Keys>, Option<PadState>) {
    crate::gameinput_shim::publish(pad, keyboard);
    let (keys, its) = crate::engine::external_readings().unwrap_or_default();
    let chained = crate::gameinput_shim::pad_is_chained();
    (keys, its.map(|its| if chained { its } else { merged(&[Some(pad), Some(its)]) }))
}

/// What a wrapper in the shim's own tables makes of `pad` and `keyboard`; `None` where it gives no reading.
pub(crate) fn through_wrapper(pad: PadState, keyboard: Keys) -> (Option<Keys>, Option<PadState>) {
    crate::gameinput_shim::publish(pad, keyboard);
    crate::engine::external_readings().unwrap_or_default()
}

/// The frame could not be read: nothing is pressed in it.
pub(crate) fn nothing() -> Keys {
    THE_GAMES.store(false, Relaxed);
    crate::gameinput_shim::publish(PadState::REST, Keys::default());
    lock(&SHOWN).next(PadState::REST);
    Keys::default()
}

#[cfg(test)]
pub(crate) fn show(pad: PadState) {
    lock(&SHOWN).next(pad);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad::{A, B, X};
    use crate::playstation::Mode;

    const PRESSED: PadState = PadState { buttons: A, left_trigger: 0.5, left_x: -0.75, ..PadState::REST };

    fn frame(reader: &mut Reader, focused: bool, now: u64, reports: &[(u64, PadState)]) -> PadState {
        reader.pads(Mode::Auto, focused, now, |out| out.extend_from_slice(reports)).all
    }

    #[test]
    fn a_touch_counts_when_the_window_is_in_front() {
        FOCUSED.store(false, Relaxed);
        touched();
        assert_eq!(untouched_for(), None, "in another window");
        FOCUSED.store(true, Relaxed);
        assert_eq!(untouched_for(), None, "the window in front is no touch");
        touched();
        let at_once = untouched_for().expect("a touch");
        std::thread::sleep(Duration::from_millis(30));
        FOCUSED.store(false, Relaxed);
        touched();
        let later = untouched_for().expect("a touch");
        FOCUSED.store(true, Relaxed);
        assert!(at_once < Duration::from_secs(5) && later >= at_once + Duration::from_millis(25), "{at_once:?}, {later:?}");
    }

    #[test]
    fn a_pad_is_read_in_its_frame() {
        let mut reader = Reader::new(None);
        assert_eq!(frame(&mut reader, true, 0, &[]), PadState::REST);
        assert!(reader.motors.is_empty());
        reader.pads[2] = Some(PRESSED);
        assert_eq!(frame(&mut reader, true, 16_667, &[]), PRESSED);
        assert_eq!(reader.motors, [MotorTarget::Host(2)]);
    }

    #[test]
    fn a_scene_holds_a_stick_until_a_hand_does() {
        let mut reader = Reader::new(None);
        hold_stick(false, Some((0.0, 0.5)));
        let walks = frame(&mut reader, false, 0, &[]);
        reader.pads[0] = Some(PRESSED);
        let hand = frame(&mut reader, true, 16_667, &[]);
        hold_stick(false, None);
        assert_eq!(walks, PadState { left_y: 0.5, ..PadState::REST }, "without a pad and without the focus");
        assert_eq!(hand, PRESSED, "their hand is on it");
        reader.pads[0] = None;
        assert_eq!(frame(&mut reader, true, 33_333, &[]), PadState::REST);
        // And its triggers and buttons, these for as long as it said, but for one frame at the least.
        hold_trigger(true, Some(0.75));
        press_button(crate::pad::Y, Duration::ZERO);
        press_button(crate::pad::A, Duration::from_secs(600));
        let drives = frame(&mut reader, true, 50_000, &[]);
        assert_eq!((drives.right_trigger, drives.buttons), (0.75, crate::pad::Y | crate::pad::A));
        let later = frame(&mut reader, true, 66_667, &[]);
        assert_eq!((later.right_trigger, later.buttons), (0.75, crate::pad::A));
        hold_trigger(true, None);
        release_buttons();
        assert_eq!(frame(&mut reader, true, 83_333, &[]), PadState::REST);
    }

    #[test]
    fn a_pad_leaves_and_comes_back_in_another_place() {
        let mut reader = Reader::new(None);
        reader.pads[0] = Some(PRESSED);
        assert_eq!(frame(&mut reader, true, 0, &[]), PRESSED);
        reader.pads[0] = None;
        assert_eq!(frame(&mut reader, true, 16_667, &[]), PadState::REST);
        assert!(reader.motors.is_empty());
        reader.pads[3] = Some(PRESSED);
        assert_eq!(frame(&mut reader, true, 33_333, &[]), PRESSED);
        assert_eq!(reader.motors, [MotorTarget::Host(3)]);
        // A PlayStation pad comes back with a new number.
        reader.pads[3] = None;
        for (id, begins) in [(7, 1_000_000), (9, 2_000_000)] {
            assert_eq!(frame(&mut reader, true, begins, &[(id, PRESSED)]).buttons, A, "at once: no other pad could be the same finger's");
            assert_eq!(reader.motors, [MotorTarget::Hid(id)]);
            assert_eq!(frame(&mut reader, true, begins + 16_667, &[]), PadState::REST);
        }
    }

    #[test]
    fn of_two_playstation_pads_the_one_in_the_players_hands_plays() {
        for mode in [Mode::Auto, Mode::Native, Mode::Both] {
            let mut reader = Reader::new(None);
            let mut now = 0;
            let mut frame = |first, second| {
                now += 16_667;
                let pads = reader.pads(mode, true, now, |out| out.extend([(1, first), (2, second)]));
                (pads.all, reader.motors.clone())
            };
            // The one found first charges, and lies on its trigger, which trembles.
            let lies = |by| PadState { right_trigger: 0.4 + by, ..PadState::REST };
            assert_eq!(frame(lies(0.0), PadState::REST).0, lies(0.0), "nobody has touched one");
            for i in 0..3 {
                let (all, motors) = frame(lies(0.02 * i as f32), PRESSED);
                assert_eq!(all, PRESSED, "{mode:?}");
                if mode == Mode::Auto {
                    assert_eq!(motors, [MotorTarget::Hid(2)]);
                }
            }
            assert_eq!(frame(lies(0.0), PadState::REST).0, PadState::REST, "let go, but still in their hands");
            // Now they take the other one.
            let (all, motors) = frame(PadState { buttons: X, ..lies(0.0) }, PadState::REST);
            assert_eq!(all, PadState { buttons: X, ..lies(0.0) });
            if mode == Mode::Auto {
                assert_eq!(motors, [MotorTarget::Hid(1)]);
            }
        }
    }

    #[test]
    fn without_the_focus_everything_is_let_go_and_no_motor_turns() {
        for mode in [Mode::Auto, Mode::Native, Mode::Both, Mode::Off] {
            let mut reader = Reader::new(None);
            let frame = |reader: &mut Reader, focused, now| {
                let pads = reader.pads(mode, focused, now, |out| out.push((1, PadState { buttons: X, ..PadState::REST })));
                (pads.all, pads.used)
            };
            reader.pads[1] = Some(PRESSED);
            frame(&mut reader, true, 0);
            let (there, _) = frame(&mut reader, true, 50_000);
            assert_ne!(there, PadState::REST);
            assert!(!reader.motors.is_empty());
            assert_eq!(frame(&mut reader, false, 66_667), (PadState::REST, None));
            assert!(reader.motors.is_empty(), "{mode:?}");
            assert_eq!(frame(&mut reader, true, 83_333).0, there);
            assert!(!reader.motors.is_empty());
        }
    }

    #[test]
    fn a_panel_of_ours_has_the_pad_and_the_button_that_closed_it() {
        let mut reader = Reader::new(None);
        let stick = PadState { left_x: 0.5, ..PadState::REST };
        let with = |buttons| PadState { buttons, ..stick };
        assert_eq!(reader.game_pad(false, with(A)), with(A));
        assert_eq!(reader.game_pad(true, with(A)), PadState::REST);
        // B closes the panel, and stays down for a while.
        assert_eq!(reader.game_pad(false, with(A | B)), with(A));
        assert_eq!(reader.game_pad(false, with(B)), stick);
        assert_eq!(reader.game_pad(false, stick), stick);
        assert_eq!(reader.game_pad(false, with(B)), with(B));
    }

    #[test]
    fn a_script_plays_without_the_focus_and_is_no_players_hand() {
        let mut reader = Reader::new(Some(crate::script::from_text("0s down A")));
        reader.script.as_mut().unwrap().advance(Instant::now(), 1, false);
        for focused in [true, false] {
            let pads = reader.pads(Mode::Auto, focused, 0, |_| {});
            assert_eq!((pads.all.buttons, pads.used), (A, None));
        }
        reader.pads[0] = Some(PadState { buttons: X, ..PadState::REST });
        let pads = reader.pads(Mode::Auto, true, 0, |_| {});
        assert_eq!((pads.all.buttons, pads.used), (A | X, Some(LastInput::Pad)));
    }

    #[test]
    fn the_state_before_is_the_last_that_was_another() {
        let mut shown = Shown { pad: PadState::REST, before: 0 };
        let with = |buttons, left_x| PadState { buttons, left_x, ..PadState::REST };
        shown.next(with(A, 0.0));
        shown.next(with(A, 0.0));
        assert_eq!((shown.pad.buttons, shown.before), (A, 0));
        shown.next(with(0, 0.0));
        shown.next(with(0, 0.0));
        assert_eq!((shown.pad.buttons, shown.before), (0, A));
        shown.next(with(0, 0.5));
        assert_eq!((shown.pad.buttons, shown.before), (0, 0));
    }

    #[test]
    fn a_free_mouse_counts_once_it_moves_or_its_wheel_turns() {
        let at = |x: i16, y: i16| (isize::from(y) << 16) | (x as u16 as isize);
        let mut mouse = FreeMouse::NEW;
        let mut moves = |x, y| mouse.is_used(wm::WM_MOUSEMOVE, at(x, y));
        assert!(!moves(500, 300), "a first message says where the cursor is, not that it moved");
        assert!(!moves(500, 300), "Windows says so of a cursor at rest too");
        assert!(!moves(502, 299) && !moves(499, 301), "a knock on the desk");
        assert!(moves(504, 300));
        assert!(!moves(505, 300), "from where it counted last");
        assert!(moves(505, 304));
        // Left of the window and above it.
        assert!(moves(-3, -2) && !moves(-4, -2));
        assert!(moves(i16::MIN, i16::MIN) && moves(i16::MAX, i16::MAX), "cursor warps cannot overflow the distance check");
        assert!(mouse.is_used(wm::WM_MOUSEWHEEL, 0) && mouse.is_used(wm::WM_MOUSEHWHEEL, 0));
        assert!(!mouse.is_used(wm::WM_SETCURSOR, 0) && !mouse.is_used(wm::WM_PAINT, 0));
    }

    /// Without the focus, so the keys' part is not in it ([`crate::keys`] measures that), and without PlayStation pads.
    #[test]
    #[ignore = "measures this computer"]
    fn a_whole_frame() {
        if !crate::alone(concat!(module_path!(), "::a_whole_frame"), &[("LARP_DUALSENSE", &"0"), ("LARP_MNK", &"0")]) {
            return;
        }
        begin(None);
        pads::start();
        rumble::start();
        let mut times: Vec<_> = (0..1000)
            .map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(2));
                let begun = Instant::now();
                std::hint::black_box(next());
                begun.elapsed()
            })
            .collect();
        times.sort();
        println!("a frame: {:?} as a rule, {:?} one in a hundred, at worst {:?}", times[500], times[990], times[999]);
    }
}
