//! All pads through SDL3's gamepad API, if there is an `SDL3.dll`: Xbox pads, Switch, 8BitDo, Stadia, Steam Input virtual pads, and generic ones,
//! with their motors and extra buttons. Looked for in `LARP_SDL_PATH`'s folder, beside the program and in the folder above. Without it the pads
//! come from [`crate::xinput`].
//!
//! Adapted from Tequila (`recompdev/tequila`, `tequila-input/src/sdl.rs`, originally Darner `gameinput/sdl.rs`, VK v0.9.2 idle polling, and
//! schema-naps `Ememas07/tequila #24` Steam Input virtual pad `28DE:11FF` support, GPL-3.0-or-later).

use std::ffi::{CStr, c_char, c_int, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::{Acquire, Release}};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};

use crate::feedback::Motors;
use crate::pad::{
    A, B, CREATE, DOWN, GUIDE, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, MISC, PADDLE_L1, PADDLE_L2, PADDLE_R1, PADDLE_R2, PADS, PadState, RIGHT,
    RIGHT_SHOULDER, RIGHT_STICK, TOUCHPAD, UP, VIEW, X, Y,
};
use crate::pads;
use crate::playstation;

/// `SDL_GamepadType`s of the PlayStation pads whose Back is Create/Share
/// (PS4, PS5): [`CREATE`] there, the touchpad is Select.
const SDL_GAMEPAD_TYPE_PS4: c_int = 5;
const SDL_GAMEPAD_TYPE_PS5: c_int = 6;

fn create_back(kind: c_int) -> bool {
    matches!(kind, SDL_GAMEPAD_TYPE_PS4 | SDL_GAMEPAD_TYPE_PS5)
}

fn is_stadia_ids(vendor: u16, product: u16) -> bool {
    vendor == 0x18D1 && product == 0x9400
}

/// The bits of one reading: on PlayStation pads Back is Create, which
/// `crate::create_tap` makes a View when pressed alone, or this at once with
/// `LARP_PS_CREATE_SELECT=1`; the touchpad click also sets its bit.
fn pad_bits(buttons: u32, back: bool, touchpad: bool, sony: bool) -> u32 {
    let mut bits = buttons;
    if touchpad {
        bits |= VIEW | TOUCHPAD;
    }
    if back {
        if sony {
            bits |= CREATE;
            if create_is_select() {
                bits |= VIEW;
            }
        } else {
            bits |= VIEW;
        }
    }
    bits
}

/// Whether Create gives the game's View at once (`LARP_PS_CREATE_SELECT=1`).
fn create_is_select() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var("LARP_PS_CREATE_SELECT").is_ok_and(|v| v.trim() == "1"));
    *ON
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The thread's period while it has a pad: a snapshot is at most this much older than SDL's state.
const TICK: Duration = Duration::from_millis(1);
/// SDL runs a rumble for a duration; the title, as XInput, sets a speed
/// that holds until the next.
const RUMBLE_HOLD_MS: u32 = 2000;
const RUMBLE_RESEND: Duration = Duration::from_secs(1);
const SDL_INIT_GAMEPAD: u32 = 0x2000;

/// `SDL_GamepadButton` by position (south: Xbox A, PlayStation cross), and
/// our bit for it.
const BUTTONS: [(c_int, u32); 19] = [
    (0, A), // south
    (1, B), // east
    (2, X), // west
    (3, Y), // north
    (6, MENU), // start
    (7, LEFT_STICK),
    (8, RIGHT_STICK),
    (9, LEFT_SHOULDER),
    (10, RIGHT_SHOULDER),
    (11, UP),
    (12, DOWN),
    (13, LEFT),
    (14, RIGHT),
    (5, GUIDE),
    (15, MISC),
    (16, PADDLE_R1),
    (17, PADDLE_L1),
    (18, PADDLE_R2),
    (19, PADDLE_L2),
];
const BACK: c_int = 4;
const TOUCHPAD_CLICK: c_int = 20;
const AXES: usize = 6;

const HINTS: [(&CStr, &CStr); 3] = [
    (c"SDL_TIMER_RESOLUTION", c"0"),
    (c"SDL_NO_SIGNAL_HANDLERS", c"1"),
    (c"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", c"1"),
];

/// Keeps SDL's HIDAPI drivers off Sony pads when our own PlayStation reader owns them.
const PLAYSTATION_HINTS: [(&CStr, &CStr); 2] = [
    (c"SDL_JOYSTICK_HIDAPI_PS4", c"0"),
    (c"SDL_JOYSTICK_HIDAPI_PS5", c"0"),
];

fn native_playstation() -> bool {
    static OURS: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| prefer_hid(playstation::mode(), std::env::var("LARP_DS_SDL").is_ok_and(|v| v.trim() == "1")));
    *OURS
}

fn prefer_hid(mode: playstation::Mode, sdl_requested: bool) -> bool {
    use playstation::Mode;
    match mode {
        Mode::Native => true,
        Mode::Off => false,
        Mode::Auto | Mode::Both => !sdl_requested,
    }
}

type Gamepad = *mut c_void;
type Export = unsafe extern "system" fn() -> isize;

/// `SDL_GUID`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Guid([u8; 16]);

/// The vendor and product of the device itself, as SDL writes them in its GUID (little-endian, at bytes 4 and 8).
fn device_ids(guid: Guid) -> (u16, u16) {
    let word = |at: usize| u16::from_le_bytes([guid.0[at], guid.0[at + 1]]);
    (word(4), word(8))
}

/// Steam Input's virtual pad (28DE:11FF). For it `SDL_GetGamepad{Vendor,Product,Type}ForID` answer with the pad behind it (054C for a
/// DualShock 4), which our own reader cannot open: Steam hides it, or with Steam Link it is not on this PC at all.
fn steam_virtual((vendor, product): (u16, u16)) -> bool {
    vendor == 0x28de && product == 0x11ff
}

macro_rules! api {
    ($($field:ident: $name:literal => $ty:ty,)*) => {
        struct Api {
            $($field: $ty,)*
        }

        impl Api {
            fn bind(find: impl Fn(&CStr) -> Result<Export, String>) -> Result<Api, String> {
                Ok(Api {
                    $($field: {
                        let f = find($name)?;
                        // SAFETY: SDL's export of that name, of that signature.
                        unsafe { std::mem::transmute::<Export, $ty>(f) }
                    },)*
                })
            }
        }
    };
}

api! {
    get_version: c"SDL_GetVersion" => unsafe extern "C" fn() -> c_int,
    set_main_ready: c"SDL_SetMainReady" => unsafe extern "C" fn(),
    set_hint: c"SDL_SetHint" => unsafe extern "C" fn(*const c_char, *const c_char) -> bool,
    init: c"SDL_Init" => unsafe extern "C" fn(u32) -> bool,
    quit: c"SDL_Quit" => unsafe extern "C" fn(),
    get_error: c"SDL_GetError" => unsafe extern "C" fn() -> *const c_char,
    free: c"SDL_free" => unsafe extern "C" fn(*mut c_void),
    set_joystick_events_enabled: c"SDL_SetJoystickEventsEnabled" => unsafe extern "C" fn(bool),
    set_gamepad_events_enabled: c"SDL_SetGamepadEventsEnabled" => unsafe extern "C" fn(bool),
    update_gamepads: c"SDL_UpdateGamepads" => unsafe extern "C" fn(),
    get_gamepads: c"SDL_GetGamepads" => unsafe extern "C" fn(*mut c_int) -> *mut u32,
    open_gamepad: c"SDL_OpenGamepad" => unsafe extern "C" fn(u32) -> Gamepad,
    close_gamepad: c"SDL_CloseGamepad" => unsafe extern "C" fn(Gamepad),
    gamepad_connected: c"SDL_GamepadConnected" => unsafe extern "C" fn(Gamepad) -> bool,
    get_gamepad_name: c"SDL_GetGamepadName" => unsafe extern "C" fn(Gamepad) -> *const c_char,
    get_gamepad_button: c"SDL_GetGamepadButton" => unsafe extern "C" fn(Gamepad, c_int) -> bool,
    get_gamepad_axis: c"SDL_GetGamepadAxis" => unsafe extern "C" fn(Gamepad, c_int) -> i16,
    rumble_gamepad: c"SDL_RumbleGamepad" => unsafe extern "C" fn(Gamepad, u16, u16, u32) -> bool,
    get_gamepad_type_for_id: c"SDL_GetGamepadTypeForID" => unsafe extern "C" fn(u32) -> c_int,
    get_gamepad_vendor_for_id: c"SDL_GetGamepadVendorForID" => unsafe extern "C" fn(u32) -> u16,
    get_gamepad_product_for_id: c"SDL_GetGamepadProductForID" => unsafe extern "C" fn(u32) -> u16,
    get_gamepad_guid_for_id: c"SDL_GetGamepadGUIDForID" => unsafe extern "C" fn(u32) -> Guid,
}

#[cfg(test)]
fn left_out(kind: c_int, vendor: u16, product: u16, generic: bool, stadia: bool, playstation: bool) -> Option<&'static str> {
    left_out_with(kind, vendor, product, generic, stadia, playstation, false)
}

fn left_out_with(
    kind: c_int,
    vendor: u16,
    product: u16,
    generic: bool,
    stadia: bool,
    playstation: bool,
    sony_open: bool,
) -> Option<&'static str> {
    if playstation
        && (playstation::Sony::of(vendor, product).is_some()
            || (vendor == 0 && create_back(kind) && sony_open))
    {
        return Some("read by our own PlayStation reader");
    }
    if is_stadia_ids(vendor, product) {
        return (!stadia).then_some("LARP_HID_PADS=0");
    }
    (!generic && !(2..=6).contains(&kind)).then_some("LARP_GENERIC_PADS=0")
}

impl Api {
    fn load() -> Result<(Api, PathBuf), String> {
        let named = std::env::var_os("LARP_SDL_PATH").filter(|p| !p.is_empty()).map(PathBuf::from);
        let exe = std::env::current_exe().unwrap_or_default();
        let beside = exe.ancestors().skip(1).take(2).map(PathBuf::from);
        let path = named.into_iter().chain(beside).map(|folder| folder.join("SDL3.dll")).find(|path| path.is_file());
        let path = path.ok_or("there is no SDL3.dll beside the program")?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a terminated path.
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        if module.is_null() {
            return Err(format!("{} was not loaded: {}", path.display(), std::io::Error::last_os_error()));
        }
        let api = Api::bind(|name| {
            // SAFETY: a loaded module and a terminated name.
            unsafe { GetProcAddress(module, name.as_ptr().cast()) }
                .ok_or_else(|| format!("{} has no {}", path.display(), name.to_string_lossy()))
        })?;
        Ok((api, path))
    }

    fn error(&self) -> String {
        // SAFETY: SDL's own string, valid until its next call on this thread.
        unsafe { text((self.get_error)()) }
    }

    fn gamepads(&self) -> Option<Vec<u32>> {
        let mut count = 0;
        // SAFETY: room for the count.
        let list = unsafe { (self.get_gamepads)(&mut count) };
        if list.is_null() {
            return None;
        }
        // SAFETY: SDL's array of `count` ids, freed with SDL_free.
        let ids = unsafe { std::slice::from_raw_parts(list, count.max(0) as usize) }.to_vec();
        // SAFETY: as above.
        unsafe { (self.free)(list.cast()) };
        Some(ids)
    }
}

unsafe fn text(s: *const c_char) -> String {
    if s.is_null() {
        String::new()
    } else {
        // SAFETY: caller promises null or NUL-terminated string.
        unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned()
    }
}

struct Shared {
    pads: Mutex<[Option<PadState>; PADS]>,
    rumble: Mutex<[Option<Motors>; PADS]>,
    active: AtomicBool,
}

static SHARED: Shared = Shared { pads: Mutex::new([None; PADS]), rumble: Mutex::new([None; PADS]), active: AtomicBool::new(false) };

pub(crate) fn active() -> bool {
    SHARED.active.load(Acquire)
}

pub(crate) fn pads() -> [Option<PadState>; PADS] {
    *lock(&SHARED.pads)
}

pub(crate) fn rumble(place: usize, motors: Motors) {
    lock(&SHARED.rumble)[place] = Some(motors);
}

pub(crate) fn told() {
    let until = Instant::now() + Duration::from_millis(250);
    while active() && lock(&SHARED.rumble).iter().any(Option::is_some) && Instant::now() < until {
        std::thread::sleep(TICK);
    }
}

fn sdl() -> Result<(Api, String), String> {
    let (api, path) = Api::load()?;
    // SAFETY: SDL's functions, called on the one thread that calls SDL, with terminated strings.
    unsafe {
        (api.set_main_ready)();
        for (name, value) in HINTS {
            (api.set_hint)(name.as_ptr(), value.as_ptr());
        }
        if native_playstation() {
            for (name, value) in PLAYSTATION_HINTS {
                (api.set_hint)(name.as_ptr(), value.as_ptr());
            }
        }
        if !(api.init)(SDL_INIT_GAMEPAD) {
            let why = api.error();
            (api.quit)();
            return Err(format!("SDL's gamepads did not start: {why}"));
        }
        (api.set_joystick_events_enabled)(false);
        (api.set_gamepad_events_enabled)(false);
    }
    // SAFETY: as above.
    let version = unsafe { (api.get_version)() };
    let what = format!(
        "SDL {}.{}.{} ({})",
        version / 1_000_000,
        version / 1000 % 1000,
        version % 1000,
        path.display()
    );
    Ok((api, what))
}

struct Pad {
    id: u32,
    gamepad: Gamepad,
    name: String,
    sony: bool,
    raw: Raw,
    rumble: Option<((u16, u16), Instant)>,
}

impl Pad {
    fn close(&self, api: &Api) {
        // SAFETY: the slot is removed immediately after this call.
        unsafe { (api.close_gamepad)(self.gamepad) };
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Raw {
    buttons: u32,
    axes: [i16; AXES],
}

fn buttons_from(mut pressed: impl FnMut(c_int) -> bool) -> u32 {
    BUTTONS
        .iter()
        .filter(|&&(button, _)| pressed(button))
        .fold(0, |all, (_, bit)| all | bit)
}

impl Raw {
    fn read(api: &Api, gamepad: Gamepad, sony: bool) -> Raw {
        // SAFETY: an open gamepad and SDL's button and axis numbers.
        unsafe {
            let down = |button| (api.get_gamepad_button)(gamepad, button);
            Raw {
                buttons: pad_bits(buttons_from(down), down(BACK), down(TOUCHPAD_CLICK), sony),
                axes: std::array::from_fn(|axis| (api.get_gamepad_axis)(gamepad, axis as c_int)),
            }
        }
    }

    fn state(&self) -> PadState {
        let [left_x, left_y, right_x, right_y, left_trigger, right_trigger] = self.axes.map(f32::from);
        let stick = |v: f32| (v / 32767.0).clamp(-1.0, 1.0);
        let trigger = |v: f32| (v / 32767.0).clamp(0.0, 1.0);
        PadState {
            buttons: self.buttons,
            left_trigger: trigger(left_trigger),
            right_trigger: trigger(right_trigger),
            left_x: stick(left_x),
            left_y: stick(-left_y),
            right_x: stick(right_x),
            right_y: stick(-right_y),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Decided {
    generation: u64,
    sony_open: bool,
}

impl Decided {
    fn now() -> Self {
        Self { generation: pads::generation(), sony_open: playstation::connected() }
    }
}

struct Thread {
    api: Api,
    shared: &'static Shared,
    pads: [Option<Pad>; PADS],
    refused: Vec<u32>,
    decided: Decided,
    rumble_refused: bool,
}

pub(crate) fn run() -> String {
    let (api, what) = match sdl() {
        Ok(started) => started,
        Err(why) => return why,
    };
    let mut thread = Thread {
        api,
        shared: &SHARED,
        pads: [const { None }; PADS],
        refused: Vec::new(),
        decided: Decided::now(),
        rumble_refused: false,
    };
    thread.tick();
    SHARED.active.store(true, Release);
    tracing::info!("pads: read by {what}");
    loop {
        std::thread::sleep(pads::period(TICK, thread.pads.iter().any(Option::is_some)));
        thread.tick();
    }
}

impl Thread {
    fn tick(&mut self) {
        pump();
        // SAFETY: SDL's call, on its thread.
        unsafe { (self.api.update_gamepads)() };
        self.plug();
        self.read();
        self.rumble();
    }

    fn plug(&mut self) {
        let Some(listed) = self.api.gamepads() else {
            return;
        };
        let now = Decided::now();
        let redecide = now != self.decided;
        if redecide {
            self.decided = now;
            self.refused.clear();
        }
        for slot in 0..PADS {
            let Some(pad) = &self.pads[slot] else {
                continue;
            };
            // SAFETY: an open gamepad.
            let connected = listed.contains(&pad.id) && unsafe { (self.api.gamepad_connected)(pad.gamepad) };
            let dropped = if redecide && connected {
                let id = pad.id;
                // SAFETY: an id SDL listed; plain queries.
                let (kind, vendor, product) = unsafe {
                    (
                        (self.api.get_gamepad_type_for_id)(id),
                        (self.api.get_gamepad_vendor_for_id)(id),
                        (self.api.get_gamepad_product_for_id)(id),
                    )
                };
                // SAFETY: as above.
                let device = device_ids(unsafe { (self.api.get_gamepad_guid_for_id)(id) });
                left_out_with(
                    kind,
                    vendor,
                    product,
                    pads::generic(),
                    pads::stadia(),
                    native_playstation() && !steam_virtual(device),
                    self.decided.sony_open,
                )
            } else {
                None
            };
            if connected && dropped.is_none() {
                continue;
            }
            match dropped {
                Some(why) => {
                    tracing::info!(slot, "pads: let go ({why}): {}", pad.name);
                    self.refused.push(pad.id);
                }
                None => tracing::info!(slot, "pads: disconnected: {}", pad.name),
            }
            pad.close(&self.api);
            self.pads[slot] = None;
            lock(&self.shared.pads)[slot] = None;
        }
        self.refused.retain(|id| listed.contains(id));
        for id in listed {
            if self.refused.contains(&id) || self.pads.iter().flatten().any(|p| p.id == id) {
                continue;
            }
            let Some(slot) = self.pads.iter().position(Option::is_none) else {
                return;
            };
            // SAFETY: an id SDL listed; plain queries.
            let (kind, vendor, product) = unsafe {
                (
                    (self.api.get_gamepad_type_for_id)(id),
                    (self.api.get_gamepad_vendor_for_id)(id),
                    (self.api.get_gamepad_product_for_id)(id),
                )
            };
            // SAFETY: an id SDL listed.
            let device = device_ids(unsafe { (self.api.get_gamepad_guid_for_id)(id) });
            if let Some(why) = left_out_with(
                kind,
                vendor,
                product,
                pads::generic(),
                pads::stadia(),
                native_playstation() && !steam_virtual(device),
                self.decided.sony_open,
            ) {
                tracing::info!(id, "pads: {vendor:04X}:{product:04X} left out ({why})");
                self.refused.push(id);
                continue;
            }
            // SAFETY: an id SDL listed.
            let gamepad = unsafe { (self.api.open_gamepad)(id) };
            if gamepad.is_null() {
                tracing::warn!(id, "pads: SDL did not open a pad, it is left out: {}", self.api.error());
                self.refused.push(id);
                continue;
            }
            // SAFETY: an open gamepad; its name or null.
            let name = unsafe { text((self.api.get_gamepad_name)(gamepad)) };
            tracing::info!(slot, "pads: connected: {name}");
            let sony = create_back(kind);
            let raw = Raw::read(&self.api, gamepad, sony);
            self.pads[slot] = Some(Pad {
                id,
                gamepad,
                name,
                sony,
                raw,
                rumble: None,
            });
            lock(&self.shared.pads)[slot] = Some(raw.state());
        }
    }

    fn read(&mut self) {
        let mut snapshot = lock(&self.shared.pads);
        for (pad, shown) in self.pads.iter_mut().zip(snapshot.iter_mut()) {
            let Some(pad) = pad else {
                continue;
            };
            let raw = Raw::read(&self.api, pad.gamepad, pad.sony);
            if raw != pad.raw {
                pad.raw = raw;
                *shown = Some(raw.state());
            }
        }
    }

    fn rumble(&mut self) {
        let asked = *lock(&self.shared.rumble);
        for (slot, pad) in self.pads.iter_mut().enumerate() {
            let Some(pad) = pad else {
                continue;
            };
            let held = pad
                .rumble
                .filter(|(_, sent)| sent.elapsed() >= RUMBLE_RESEND)
                .map(|(speeds, _)| speeds);
            let Some(speeds @ (low, high)) = asked[slot].map(Motors::speeds).or(held) else {
                continue;
            };
            let stop = speeds == (0, 0);
            // SAFETY: an open gamepad.
            let sent = unsafe {
                (self.api.rumble_gamepad)(
                    pad.gamepad,
                    low,
                    high,
                    if stop { 0 } else { RUMBLE_HOLD_MS },
                )
            };
            if !sent && !self.rumble_refused {
                self.rumble_refused = true;
                tracing::warn!(slot, "pads: SDL refused a rumble, the pad stays still: {}", self.api.error());
            }
            pad.rumble = (!stop).then(|| (speeds, Instant::now()));
        }
        for (left, told) in lock(&self.shared.rumble).iter_mut().zip(asked) {
            if *left == told {
                *left = None;
            }
        }
    }
}

fn pump() {
    // SAFETY: room for a message; a message taken is handed on as is.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f1_leaves_out_other_controllers_and_the_stadia_controller() {
        for kind in 2..=6 {
            assert_eq!(left_out(kind, 0x045E, 0x0B13, false, false, false), None);
        }
        for kind in [0, 1, 7] {
            assert_eq!(left_out(kind, 0x057E, 0x2009, true, false, false), None);
            assert_eq!(left_out(kind, 0x057E, 0x2009, false, true, false), Some("LARP_GENERIC_PADS=0"));
        }
        assert_eq!(left_out(1, 0x18D1, 0x9400, false, true, false), None);
        assert_eq!(left_out(1, 0x18D1, 0x9400, true, false, false), Some("LARP_HID_PADS=0"));
    }

    #[test]
    fn steam_inputs_virtual_pad_is_known_by_its_own_ids() {
        let guid = |vendor: u16, product: u16| {
            let mut bytes = [0; 16];
            bytes[4..6].copy_from_slice(&vendor.to_le_bytes());
            bytes[8..10].copy_from_slice(&product.to_le_bytes());
            Guid(bytes)
        };
        assert!(steam_virtual(device_ids(guid(0x28de, 0x11ff))));
        assert!(!steam_virtual(device_ids(guid(0x054c, 0x09cc))));
        assert!(!steam_virtual(device_ids(guid(0x28de, 0x1205))), "the Steam Deck's own pad");
        // SDL reports the DualShock 4 behind it, and it stays with SDL all the same.
        let playstation = !steam_virtual(device_ids(guid(0x28de, 0x11ff)));
        assert_eq!(left_out(5, 0x054C, 0x09CC, true, true, playstation), None);
    }

    #[test]
    fn sony_pads_are_left_to_our_own_reader_when_it_is_on() {
        for (product, kind) in [(0x0CE6, 6), (0x0DF2, 6), (0x09CC, 5)] {
            assert_eq!(left_out(kind, 0x054C, product, true, true, true), Some("read by our own PlayStation reader"));
            assert_eq!(left_out(kind, 0x054C, product, true, true, false), None);
        }
        assert_eq!(left_out(5, 0x0F0D, 0x00EE, true, true, true), None);
        assert_eq!(left_out(4, 0x054C, 0x0268, true, true, true), None);
    }

    #[test]
    fn guide_misc_and_the_paddles_are_read_as_ours_and_leave_no_xinput_bits() {
        for (button, expected) in [
            (5, GUIDE),
            (15, MISC),
            (16, PADDLE_R1),
            (17, PADDLE_L1),
            (18, PADDLE_R2),
            (19, PADDLE_L2),
        ] {
            let bits = buttons_from(|b| b == button);
            assert_eq!(bits, expected);
            assert_eq!(bits & !crate::pad::EXTRA, 0);
        }
    }
}
