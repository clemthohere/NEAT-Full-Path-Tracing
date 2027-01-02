//! The keys in `bindings.ini`, read as the game reads them (`native/crates/hustler-input/src/mnk.rs`; parity.rs keeps both in step). The game writes the
//! same file, and so may the player. So a change goes into the text as it is on disk: every line that was not changed here stays, known or not.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{config, settings};

/// The actions that have keys, by the names the game knows them by.
pub const ACTION_KEYS: &[&str] = &[
    "MoveUp",
    "MoveDown",
    "MoveLeft",
    "MoveRight",
    "Sprint",
    "RT",
    "LT",
    "A",
    "B",
    "X",
    "Y",
    "LB",
    "RB",
    "LS",
    "RS",
    "Menu",
    "View",
    "DpadUp",
    "DpadDown",
    "DpadLeft",
    "DpadRight",
    "Horn",
    "Headlights",
    "QuickThrow",
    "SwitchShoulder",
    "Dive",
    "VehicleAim",
    "Handbrake",
    "AircraftYawLeft",
    "AircraftYawRight",
    "AircraftPitchForward",
    "AircraftPitchBack",
    "AircraftGear",
    "Focus",
    "RightStickMouse",
    "LookUp",
    "LookDown",
    "LookLeft",
    "LookRight",
    "ToggleOnFoot",
    "ToggleCursorLock",
    "ToggleFirstPerson",
    "CycleAutoCenter",
];

/// NEAT's own live hotkeys and their defaults when omitted from an older bindings.ini.
const OWN_KEYS: &[(&str, &str)] = &[
    ("ToggleOnFoot", "F11"),
    ("ToggleCursorLock", "F12"),
    ("ToggleFirstPerson", "F7"),
    ("CycleAutoCenter", "F8"),
];

fn is_own_action(action: &str) -> bool {
    OWN_KEYS.iter().any(|(name, _)| *name == action)
}

/// Keys only: the mouse is the game's, F9/F10 are the panels', and Alt belongs to Windows.
fn can_be_own(code: u8) -> bool {
    !matches!(code, 0x01 | 0x02 | 0x04 | 0x05 | 0x06 | 0x0E | 0x0F | 0x12 | 0xA4 | 0xA5 | 0x78 | 0x79)
}

/// Those with room for one key, of a list the first, and the key they have in a file that does not name them.
pub const ONE_KEY: &[(&str, &str)] = &[
    ("Horn", "N"),
    ("Headlights", "H"),
    ("QuickThrow", "G"),
    ("SwitchShoulder", "X"),
    ("Dive", "Ctrl"),
    ("VehicleAim", "Mouse2"),
    ("Handbrake", "Space"),
    ("AircraftYawLeft", "Q"),
    ("AircraftYawRight", "E"),
    ("AircraftGear", "G"),
    ("RightStickMouse", "Alt"),
];

/// Both or none: with one of them alone a plane could be pitched one way only.
const PITCH: [(&str, &str); 2] = [("AircraftPitchForward", "Shift"), ("AircraftPitchBack", "Ctrl")];

/// What else stands in the file.
const SETTING_NAMES: &[&str] = &[
    "Enabled",
    "Sensitivity",
    "NativeAim",
    "AimSensitivity",
    "InvertY",
    "MenuMouse",
    "Prompts",
    "AutoPadLayout",
    "KeyboardDriving",
    "VehicleAutoCenter",
    "NativeActions",
    "WheelWeaponSwitch",
    "SprintMode",
];

/// Other names that the game takes.
const ALIASES: &[(&str, &str)] = &[
    ("MouseSensitivity", "AimSensitivity"),
    ("auto_pad_layout", "AutoPadLayout"),
    ("keyboard_driving", "KeyboardDriving"),
    ("vehicle_auto_center", "VehicleAutoCenter"),
    ("native_actions", "NativeActions"),
    ("wheel_weapon_switch", "WheelWeaponSwitch"),
    ("quick_throw", "QuickThrow"),
    ("switch_shoulder", "SwitchShoulder"),
    ("vehicle_aim", "VehicleAim"),
    ("aircraft_yaw_left", "AircraftYawLeft"),
    ("YawLeft", "AircraftYawLeft"),
    ("aircraft_yaw_right", "AircraftYawRight"),
    ("YawRight", "AircraftYawRight"),
    ("aircraft_gear", "AircraftGear"),
    ("LandingGear", "AircraftGear"),
    ("right_stick_mouse", "RightStickMouse"),
];

/// The keys that have names, as Windows numbers them. The first name is the one that is written. (Letters and digits stand for themselves, and any key can
/// be said by its number: 0xA2.)
pub const KEY_NAMES: &[(u8, &[&str])] = &[
    (0x01, &["Mouse1", "LMB", "LeftMouse"]),
    (0x02, &["Mouse2", "RMB", "RightMouse"]),
    (0x04, &["Mouse3", "MMB"]),
    (0x05, &["Mouse4", "XButton1"]),
    (0x06, &["Mouse5", "XButton2"]),
    (0x0E, &["WheelUp"]),
    (0x0F, &["WheelDown"]),
    (0x08, &["Backspace", "Back"]),
    (0x09, &["Tab"]),
    (0x0D, &["Enter", "Return"]),
    (0x10, &["Shift"]),
    (0xA0, &["LShift", "Left_Shift", "LeftShift"]),
    (0xA1, &["RShift", "Right_Shift", "RightShift"]),
    (0x11, &["Ctrl", "Control"]),
    (0xA2, &["LCtrl", "LControl", "Left_Ctrl", "LeftCtrl"]),
    (0xA3, &["RCtrl", "RControl", "Right_Ctrl", "RightCtrl"]),
    (0x12, &["Alt", "Menu"]),
    (0xA4, &["LAlt", "LMenu", "Left_Alt", "LeftAlt"]),
    (0xA5, &["RAlt", "RMenu", "Right_Alt", "RightAlt"]),
    (0x14, &["CapsLock", "Caps"]),
    (0x1B, &["Esc", "Escape"]),
    (0x20, &["Space", "Spacebar"]),
    (0x21, &["PageUp", "PgUp"]),
    (0x22, &["PageDown", "PgDn"]),
    (0x23, &["End"]),
    (0x24, &["Home"]),
    (0x25, &["Left", "Arrow_Left"]),
    (0x26, &["Up", "Arrow_Up"]),
    (0x27, &["Right", "Arrow_Right"]),
    (0x28, &["Down", "Arrow_Down"]),
    (0x2D, &["Insert", "Ins"]),
    (0x2E, &["Delete", "Del"]),
    (0x60, &["Num0", "Numpad0"]),
    (0x61, &["Num1", "Numpad1"]),
    (0x62, &["Num2", "Numpad2"]),
    (0x63, &["Num3", "Numpad3"]),
    (0x64, &["Num4", "Numpad4"]),
    (0x65, &["Num5", "Numpad5"]),
    (0x66, &["Num6", "Numpad6"]),
    (0x67, &["Num7", "Numpad7"]),
    (0x68, &["Num8", "Numpad8"]),
    (0x69, &["Num9", "Numpad9"]),
    (0x70, &["F1"]),
    (0x71, &["F2"]),
    (0x72, &["F3"]),
    (0x73, &["F4"]),
    (0x74, &["F5"]),
    (0x75, &["F6"]),
    (0x76, &["F7"]),
    (0x77, &["F8"]),
    (0x78, &["F9"]),
    (0x79, &["F10"]),
    (0x7A, &["F11"]),
    (0x7B, &["F12"]),
    (0xBA, &["Semicolon"]),
    (0xBB, &["Equals", "Plus"]),
    (0xBC, &["Comma"]),
    (0xBD, &["Minus"]),
    (0xBE, &["Period", "Dot"]),
    (0xBF, &["Slash"]),
    (0xC0, &["Grave", "Tilde"]),
    (0xDB, &["LBracket"]),
    (0xDC, &["Backslash"]),
    (0xDD, &["RBracket"]),
    (0xDE, &["Quote", "Apostrophe"]),
];

/// What the game writes where there is no file yet, and what counts in one that gives no action a key.
pub const DEFAULT_INI: &str = "\
# Save to reload bindings while playing, or use F10 -> Controls.
# Restart to change Enabled, NativeAim, MenuMouse or prompt icons.
# Live hotkeys: [/] = AimSensitivity, and the last four lines (F5/F6 left to mods such as quicksave)
Sensitivity = 0.135
NativeAim = 1
AimSensitivity = 0.0015
InvertY = 0
MenuMouse = 1
Prompts = auto
# Set to 0 when your on-foot bindings already match the game controller layout.
AutoPadLayout = 1
KeyboardDriving = 1
VehicleAutoCenter = auto
NativeActions = 1
WheelWeaponSwitch = 1
Headlights = H
QuickThrow = G
SwitchShoulder = X
Dive = Ctrl
VehicleAim = Mouse2
Horn = N
Handbrake = Space
AircraftYawLeft = Q
AircraftYawRight = E
AircraftPitchForward = Shift
AircraftPitchBack = Ctrl
AircraftGear = G
Focus = CapsLock, Mouse4
RightStickMouse = Alt
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
Sprint = none
SprintMode = tap
RT = Mouse1
LT = Mouse2
A = Shift, Enter
B = R, Backspace
X = Space, X
Y = F
LB = Tab
RB = Q, Mouse5
LS = Ctrl
RS = C, Mouse3
Menu = Esc
View = V
DpadUp = Up
DpadDown = Down
DpadLeft = Left
DpadRight = E, Right
LookUp = I
LookDown = K
LookLeft = J
LookRight = L
# NEAT's own hotkeys. none turns one off. A game control on the same key has it first.
ToggleOnFoot = F11
ToggleCursorLock = F12
ToggleFirstPerson = F7
CycleAutoCenter = F8
";

/// What the launcher writes there: the camera behind a car goes back only if the player asks for it.
pub fn new_file() -> String {
    DEFAULT_INI.replace("VehicleAutoCenter = auto", "VehicleAutoCenter = off")
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BindingsPayload {
    pub path: PathBuf,
    pub exists: bool,
    pub bindings: Bindings,
    /// The lines that the game does not understand and leaves out.
    pub wrong: Vec<String>,
    /// After a reset: where the text is that was there before.
    pub kept: Option<PathBuf>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Bindings {
    pub sensitivity: f32,
    pub native_aim: bool,
    pub aim_sensitivity: f32,
    pub invert_y: bool,
    pub menu_mouse: bool,
    pub prompts: String,
    pub keyboard_driving: bool,
    pub vehicle_auto_center: String,
    pub native_actions: bool,
    pub wheel_weapon_switch: bool,
    pub sprint_mode: String,
    pub keys: BTreeMap<String, Vec<String>>,
}

impl Default for Bindings {
    fn default() -> Self {
        parse(&new_file()).0
    }
}

impl Bindings {
    /// What the file says behind each name, all names in the same order.
    fn lines(&self) -> Vec<(&'static str, String)> {
        let flag = |on: bool| u8::from(on).to_string();
        let mut lines = vec![
            ("Sensitivity", self.sensitivity.to_string()),
            ("NativeAim", flag(self.native_aim)),
            ("AimSensitivity", self.aim_sensitivity.to_string()),
            ("InvertY", flag(self.invert_y)),
            ("MenuMouse", flag(self.menu_mouse)),
            ("Prompts", self.prompts.clone()),
            ("KeyboardDriving", flag(self.keyboard_driving)),
            ("VehicleAutoCenter", self.vehicle_auto_center.clone()),
            ("NativeActions", flag(self.native_actions)),
            ("WheelWeaponSwitch", flag(self.wheel_weapon_switch)),
            ("SprintMode", self.sprint_mode.clone()),
        ];
        lines.extend(ACTION_KEYS.iter().map(|&action| (action, self.keys_line(action))));
        lines
    }

    fn keys_line(&self, action: &str) -> String {
        self.keys.get(action).filter(|keys| !keys.is_empty()).map_or_else(|| "none".to_owned(), |keys| keys.join(", "))
    }

    /// Whether every action has the same keys, whatever names they go by.
    fn same_keys(&self, other: &Self) -> bool {
        let keys = |b: &Self, action| b.keys.get(action).map(|keys| keys.iter().map(|name| key(name)).collect::<Vec<_>>());
        ACTION_KEYS
            .iter()
            .filter(|&&action| !is_own_action(action))
            .all(|&action| keys(self, action) == keys(other, action))
    }
}

/// The file the player chose, if one was chosen and is still there. Without one the keys are in the game's folder.
pub fn chosen(bindings: &Path) -> Option<&Path> {
    Some(bindings).filter(|path| !path.as_os_str().is_empty() && config::validate_path("bindings", path).is_ok())
}

pub fn resolve_path(bindings: &Path, game_dir: &Path, base: &Path) -> PathBuf {
    if let Some(chosen) = chosen(bindings) {
        return chosen.to_owned();
    }
    if !game_dir.as_os_str().is_empty() {
        return game_dir.join("bindings.ini");
    }
    base.join("bindings.ini")
}

fn parse_flag(input: &str) -> Option<bool> {
    match input.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn is_unbound(input: &str) -> bool {
    matches!(
        input.trim().to_ascii_lowercase().as_str(),
        "" | "none" | "unbound" | "off"
    )
}

fn normalize_sprint_mode(input: &str) -> Option<&'static str> {
    match input.trim().to_ascii_lowercase().as_str() {
        "click" => Some("click"),
        "hold" | "holdls" => Some("hold"),
        "tap" | "tapa" => Some("tap"),
        "holda" => Some("holda"),
        _ => None,
    }
}

fn normalize_prompts(input: &str) -> Option<&'static str> {
    match input.trim().to_ascii_lowercase().as_str() {
        "auto" => Some("auto"),
        "keys" | "keycaps" | "keyboard" | "kb" => Some("keys"),
        "xbox" => Some("xbox"),
        "playstation" | "ps" | "dualsense" => Some("playstation"),
        _ => None,
    }
}

fn normalize_auto_center(input: &str) -> Option<&'static str> {
    match input.trim().to_ascii_lowercase().as_str() {
        "auto" | "delay" | "pc" => Some("auto"),
        "0" | "off" | "false" | "no" | "never" => Some("off"),
        "1" | "on" | "true" | "yes" | "stock" => Some("on"),
        _ => None,
    }
}

/// The number of a key by any of its names.
fn key(token: &str) -> Option<u8> {
    let name = token.trim().to_ascii_uppercase();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(name.as_bytes()[0]);
    }
    if let Some(hex) = name.strip_prefix("0X") {
        return u8::from_str_radix(hex, 16).ok().filter(|code| *code > 0 && *code < 255);
    }
    KEY_NAMES.iter().find(|(_, names)| names.iter().any(|one| one.eq_ignore_ascii_case(&name))).map(|(code, _)| *code)
}

pub fn normalize_key(token: &str) -> Result<String> {
    let token = token.trim();
    let code = key(token).with_context(|| format!("Unsupported key binding: {token}"))?;
    Ok(match KEY_NAMES.iter().find(|(named, _)| *named == code) {
        _ if token.len() > 1 && token.as_bytes()[..2].eq_ignore_ascii_case(b"0x") => format!("0x{code:02X}"),
        Some((_, names)) => names[0].to_owned(),
        None => char::from(code).to_string(),
    })
}

/// The keys of a list, and whether those are all of them: what is no key is left out.
fn keys_of(value: &str) -> (Vec<String>, bool) {
    if is_unbound(value) {
        return (Vec::new(), true);
    }
    let names: Vec<_> = value.split(',').map(|one| normalize_key(one).ok()).collect();
    let all = !names.contains(&None);
    (names.into_iter().flatten().collect(), all)
}

/// The name that the game knows a line by, if it knows it.
pub fn canonical(name: &str) -> Option<&'static str> {
    let is = |one: &str| one.eq_ignore_ascii_case(name);
    let alias = ALIASES.iter().find(|(alias, _)| is(alias)).map(|(_, meant)| *meant);
    alias.or_else(|| SETTING_NAMES.iter().chain(ACTION_KEYS).copied().find(|one| is(one)))
}

/// A text as the game takes it by itself.
struct Decoded {
    bindings: Bindings,
    /// It gives an action a key, or says that it has none.
    has_actions: bool,
    /// The actions whose lines count.
    named: BTreeSet<&'static str>,
    /// Whether keys follow the game's own layout of the pad, where the text says so.
    pad_layout: Option<bool>,
    wrong: Vec<String>,
}

fn decode(text: &str) -> Decoded {
    let mut read = Decoded {
        bindings: Bindings {
            sensitivity: 0.045,
            native_aim: true,
            aim_sensitivity: 0.0015,
            invert_y: false,
            menu_mouse: true,
            prompts: "auto".to_owned(),
            keyboard_driving: true,
            vehicle_auto_center: "auto".to_owned(),
            native_actions: true,
            wheel_weapon_switch: true,
            sprint_mode: "tap".to_owned(),
            keys: ACTION_KEYS.iter().map(|&action| (action.to_owned(), Vec::new())).collect(),
        },
        has_actions: false,
        named: BTreeSet::new(),
        pad_layout: None,
        wrong: Vec::new(),
    };
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || (line.starts_with('[') && line.ends_with(']')) {
            continue;
        }
        let understood = match line.split_once('=') {
            // (A name the game does not know is nothing wrong either.)
            Some((name, value)) => canonical(name.trim()).is_none_or(|name| read.take(name, value)),
            None => false,
        };
        if !understood {
            read.wrong.push(format!("line {}: {line}", i + 1));
        }
    }
    read.usual_keys();
    read
}

impl Decoded {
    /// Takes what a line says; false if that is not understood, or not all of it.
    fn take(&mut self, name: &'static str, value: &str) -> bool {
        fn set<T>(to: &mut T, value: Option<T>) -> bool {
            value.map(|value| *to = value).is_some()
        }
        let number = || value.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0);
        let b = &mut self.bindings;
        match name {
            "Enabled" => parse_flag(value).is_some(),
            "AutoPadLayout" => set(&mut self.pad_layout, parse_flag(value).map(Some)),
            "Sensitivity" => set(&mut b.sensitivity, number()),
            "AimSensitivity" => set(&mut b.aim_sensitivity, number()),
            "NativeAim" => set(&mut b.native_aim, parse_flag(value)),
            "InvertY" => set(&mut b.invert_y, parse_flag(value)),
            "MenuMouse" => set(&mut b.menu_mouse, parse_flag(value)),
            "KeyboardDriving" => set(&mut b.keyboard_driving, parse_flag(value)),
            "NativeActions" => set(&mut b.native_actions, parse_flag(value)),
            "WheelWeaponSwitch" => set(&mut b.wheel_weapon_switch, parse_flag(value)),
            "Prompts" => set(&mut b.prompts, normalize_prompts(value).map(str::to_owned)),
            "VehicleAutoCenter" => set(&mut b.vehicle_auto_center, normalize_auto_center(value).map(str::to_owned)),
            "SprintMode" => set(&mut b.sprint_mode, normalize_sprint_mode(value).map(str::to_owned)),
            action => self.bind(action, value),
        }
    }

    fn bind(&mut self, action: &'static str, value: &str) -> bool {
        let (names, all) = keys_of(value);
        let bound = self.bindings.keys.entry(action.to_owned()).or_default();
        if is_own_action(action) {
            let (valid, bad): (Vec<_>, Vec<_>) =
                names.into_iter().partition(|name| key(name).is_some_and(can_be_own));
            *bound = valid;
            self.named.insert(action);
            return all && bad.is_empty();
        }
        self.has_actions = true;
        if ONE_KEY.iter().any(|(one, _)| *one == action) {
            // (The last line counts, and one with something wrong in it not at all.)
            if !all {
                return false;
            }
            bound.clear();
            bound.extend(names.into_iter().take(1));
        } else {
            for name in names {
                if !bound.iter().any(|there| key(there) == key(&name)) {
                    bound.push(name);
                }
            }
        }
        self.named.insert(action);
        all
    }

    /// The keys of actions that a text does not name, as older ones do not.
    fn usual_keys(&mut self) {
        let named = &self.named;
        let keys = &mut self.bindings.keys;
        let mut usual = |action: &str, name: &str| {
            if !named.contains(action) {
                keys.insert(action.to_owned(), vec![name.to_owned()]);
            }
        };
        usual("Focus", "CapsLock");
        for (action, name) in ONE_KEY {
            usual(action, name);
        }
        for (action, name) in OWN_KEYS {
            usual(action, name);
        }
        if !PITCH.iter().any(|(action, _)| named.contains(action)) {
            for (action, name) in PITCH {
                usual(action, name);
            }
        }
        // The horn never takes its key from another action.
        if !named.contains("Horn") && keys.iter().any(|(action, names)| action != "Horn" && names.iter().any(|name| key(name) == Some(b'N'))) {
            keys.insert("Horn".to_owned(), Vec::new());
        }
    }
}

/// A text without a single action counts with the usual keys: what it says comes on top of them.
fn with_usual_keys(text: &str) -> String {
    format!("{DEFAULT_INI}\n{}", text.trim_start_matches('\u{feff}'))
}

/// What a text says in the game, and the lines that it does not understand.
pub fn parse(text: &str) -> (Bindings, Vec<String>) {
    let read = decode(text);
    let bindings = if read.has_actions { read.bindings } else { decode(&with_usual_keys(text)).bindings };
    (bindings, read.wrong)
}

/// A value from the page as it goes into the file.
fn checked(name: &str, value: &str) -> Result<String> {
    let number = |from: f32, to: f32| value.parse::<f32>().is_ok_and(|v| (from..=to).contains(&v));
    Ok(match name {
        "Sensitivity" => {
            ensure!(number(0.005, 5.0), "Stick sensitivity must be between 0.005 and 5.0");
            value.to_owned()
        }
        "AimSensitivity" => {
            ensure!(number(0.00005, 0.05), "1:1 Aim sensitivity must be between 0.00005 and 0.05");
            value.to_owned()
        }
        "SprintMode" => normalize_sprint_mode(value).context("Sprint mode must be click, hold, tap, or holda")?.to_owned(),
        "Prompts" => normalize_prompts(value).context("Prompts must be auto, keys, xbox, or playstation")?.to_owned(),
        "VehicleAutoCenter" => normalize_auto_center(value).context("Vehicle auto-center must be auto, off, or on")?.to_owned(),
        action if ACTION_KEYS.contains(&action) && !is_unbound(value) => {
            let keys = value.split(',').map(normalize_key).collect::<Result<Vec<_>>>()?;
            if is_own_action(action) {
                for k in &keys {
                    ensure!(
                        key(k).is_some_and(can_be_own),
                        "{k} cannot be used for a NEAT hotkey (mouse, Alt, F9 and F10 are reserved)"
                    );
                }
            }
            keys.join(", ")
        }
        _ => value.to_owned(),
    })
}

/// `text` with what was changed on the page, from `before` to `after`.
fn edit(text: &str, before: &Bindings, after: &Bindings) -> Result<String> {
    let mut changes = Vec::new();
    for ((name, was), (_, is)) in before.lines().into_iter().zip(after.lines()) {
        if was != is {
            changes.push((name, checked(name, &is)?));
        }
    }
    if changes.is_empty() {
        return Ok(text.to_owned());
    }
    let mut text = text.to_owned();
    if changes.iter().any(|(name, _)| ACTION_KEYS.contains(name) && !is_own_action(name)) {
        let mut now = decode(&text);
        if !now.has_actions {
            // (With its first action the others would lose their keys.)
            text = with_usual_keys(&text);
            now = decode(&text);
        }
        if now.pad_layout.is_none() {
            // The game follows its own layout of the pad for as long as all keys are the usual ones. One other key must not end that.
            let follows = now.bindings.same_keys(&decode(DEFAULT_INI).bindings);
            changes.push(("AutoPadLayout", u8::from(follows).to_string()));
        }
        if !PITCH.iter().any(|(action, _)| now.named.contains(action))
            && let [Some(_), None] | [None, Some(_)] = PITCH.map(|(action, _)| changes.iter().find(|(name, _)| *name == action))
        {
            // The first line for one of them takes the usual key from the other: that is said as well.
            let (other, _) = PITCH[usize::from(changes.iter().any(|(name, _)| *name == PITCH[0].0))];
            changes.push((other, now.bindings.keys_line(other)));
        }
    }
    Ok(with_lines(&text, &changes))
}

/// `text` with other values behind some names. A name that stands there more than once is there once then; one that is not comes last.
fn with_lines(text: &str, changes: &[(&'static str, String)]) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines = Vec::new();
    let mut written = BTreeSet::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let says = line.split('#').next().unwrap_or("");
        let name = says.split_once('=').and_then(|(name, _)| canonical(name.trim()));
        match changes.iter().find(|(changed, _)| Some(*changed) == name) {
            None => lines.push(line.to_owned()),
            Some((name, value)) if written.insert(*name) => {
                lines.push(format!("{name} = {value}{}", line[says.trim_end().len()..].trim_end()));
            }
            Some(_) => {}
        }
    }
    lines.extend(changes.iter().filter(|(name, _)| !written.contains(name)).map(|(name, value)| format!("{name} = {value}")));
    lines.push(String::new());
    lines.join(newline)
}

fn payload(path: &Path, text: Option<&str>) -> BindingsPayload {
    let (bindings, wrong) = text.map_or_else(|| parse(&new_file()), parse);
    BindingsPayload { path: path.to_owned(), exists: text.is_some(), bindings, wrong, kept: None }
}

pub fn load(path: &Path) -> Result<BindingsPayload> {
    Ok(payload(path, settings::read_text(path)?.as_deref()))
}

/// Saves what was changed on the page. `before`: what the page was made from. The file may say something else by now.
pub fn save(path: &Path, before: &Bindings, after: &Bindings) -> Result<BindingsPayload> {
    let there = settings::read_text(path)?;
    let text = edit(there.as_deref().unwrap_or(&new_file()), before, after)?;
    if there.as_ref() != Some(&text) {
        settings::atomic_write(path, text.as_bytes())?;
    }
    Ok(payload(path, Some(&text)))
}

/// The first file of a new player.
pub fn create(path: &Path) -> Result<()> {
    settings::atomic_write(path, new_file().as_bytes())
}

/// Everything as in the beginning. What the file said stays beside it, as after a reset in the game.
pub fn reset(path: &Path) -> Result<BindingsPayload> {
    let new = new_file();
    let kept = match settings::read_text(path)? {
        Some(text) if text != new && text != DEFAULT_INI => settings::keep_copy(path, "old")?,
        _ => None,
    };
    settings::atomic_write(path, new.as_bytes())?;
    Ok(BindingsPayload { kept, ..payload(path, Some(&new)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bindings_roundtrip_and_preserve_rockstar_pc_defaults() {
        let def = Bindings::default();
        let text = new_file();
        // (By the device used last: keys always would be wrong for a player with a pad.)
        assert!(text.contains("Prompts = auto"));
        assert!(text.contains("KeyboardDriving = 1"));
        assert!(text.contains("VehicleAutoCenter = off"));
        assert!(text.contains("NativeActions = 1"));
        assert!(text.contains("WheelWeaponSwitch = 1"));
        assert!(text.contains("Sprint = none"));
        assert!(text.contains("A = Shift, Enter"));
        assert_eq!(parse(&text), (def, Vec::new()));
    }

    #[test]
    fn legacy_bindings_backfill_native_actions_without_clobbering_custom_keys() {
        let legacy = "Sensitivity = 0.12\nMoveUp = W\nA = Enter\nSprint = Shift\nSprintMode = click\n";
        let (parsed, wrong) = parse(legacy);
        assert_eq!(wrong, Vec::<String>::new(), "legacy ini should parse");
        assert_eq!(parsed.keys["A"], vec!["Enter"]);
        assert_eq!(parsed.keys["Sprint"], vec!["Shift"]);
        assert_eq!(parsed.sprint_mode, "click");
        assert!(parsed.native_actions);
        assert!(parsed.keyboard_driving);
        assert_eq!(parsed.keys["Headlights"], vec!["H"]);
        // (The game gives it this one alone where the file does not name it.)
        assert_eq!(parsed.keys["Focus"], vec!["CapsLock"]);
    }

    #[test]
    fn normalizes_named_alpha_and_hex_keys() {
        assert_eq!(normalize_key("w").unwrap(), "W");
        assert_eq!(normalize_key("mouse1").unwrap(), "Mouse1");
        assert_eq!(normalize_key("wheelup").unwrap(), "WheelUp");
        assert_eq!(normalize_key("capslock").unwrap(), "CapsLock");
        assert_eq!(normalize_key("f8").unwrap(), "F8");
        assert_eq!(normalize_key("numpad4").unwrap(), "Num4");
        assert_eq!(normalize_key("0xa2").unwrap(), "0xA2");
        assert!(normalize_key("0x00").is_err());
        assert!(normalize_key("0xFF").is_err());
        assert!(normalize_key("NotAKey").is_err());
    }

    /// `after` with another list of keys for an action.
    fn with(bindings: &Bindings, action: &str, keys: &[&str]) -> Bindings {
        let mut after = bindings.clone();
        after.keys.insert(action.to_owned(), keys.iter().map(|&key| key.to_owned()).collect());
        after
    }

    #[test]
    fn what_the_games_menu_writes_is_read() {
        let text = format!("\u{feff}{DEFAULT_INI}").replace("Horn = N", "Horn = B").replace("MoveUp = W", "MoveUp = Semicolon")
            + "LookUp = LBracket\nAutoPadLayout = 0\nTomorrow = 1\n[Keys]\n";
        let (parsed, wrong) = parse(&text);
        assert_eq!(wrong, Vec::<String>::new());
        assert_eq!((&parsed.keys["Horn"], &parsed.keys["MoveUp"]), (&vec!["B".to_owned()], &vec!["Semicolon".to_owned()]));
        assert_eq!(parsed.keys["LookUp"], ["I", "LBracket"]);
        assert_eq!(parsed.keys["AircraftPitchForward"], ["Shift"]);
        assert_eq!(parsed.prompts, "auto");
    }

    #[test]
    fn a_line_nobody_understands_takes_no_other_along() {
        let (parsed, wrong) = parse("MoveUp = Z, bogus\nwhat is this\nSensitivity = fast\nHandbrake = B, bogus\nY = F\n");
        assert_eq!(wrong, ["line 1: MoveUp = Z, bogus", "line 2: what is this", "line 3: Sensitivity = fast", "line 4: Handbrake = B, bogus"]);
        assert_eq!((&parsed.keys["MoveUp"], &parsed.keys["Handbrake"], &parsed.keys["Y"]), (&vec!["Z".into()], &vec!["Space".into()], &vec!["F".into()]));
        assert_eq!(parsed.sensitivity, 0.045);
        // An action with room for one key has the first of the last line; no horn where N does something else.
        let (parsed, _) = parse("Handbrake = B\nhandbrake = C, V\nView = N\nPrompts = xbox\n");
        assert_eq!((&parsed.keys["Handbrake"], parsed.keys["Horn"].len()), (&vec!["C".to_owned()], 0));
        // Settings alone leave the usual keys.
        let (parsed, _) = parse("Sensitivity = 0.2\n");
        assert_eq!((parsed.sensitivity, &parsed.keys["A"]), (0.2, &vec!["Shift".to_owned(), "Enter".to_owned()]));
    }

    /// The page was read when the launcher started; the game was played since and has written the file itself.
    #[test]
    fn a_change_here_leaves_what_the_game_wrote_since() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("bindings.ini");
        create(&path).unwrap();
        let page = load(&path).unwrap().bindings;
        let played = new_file()
            .replace("AimSensitivity = 0.0015", "MouseSensitivity = 0.003 # [ and ]")
            .replace("Horn = N", "Horn = B")
            .replace("AutoPadLayout = 1", "AutoPadLayout = 0")
            .replace("Y = F\n", "Y = F # out\nTomorrow = 1\nY = T\n");
        std::fs::write(&path, &played).unwrap();
        let mut after = with(&page, "Y", &["F", "0x5A"]);
        after.invert_y = true;
        let saved = save(&path, &page, &after).unwrap();
        let expected = played.replace("Y = F # out\nTomorrow = 1\nY = T\n", "Y = F, 0x5A # out\nTomorrow = 1\n").replace("InvertY = 0", "InvertY = 1");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
        assert_eq!((saved.bindings.aim_sensitivity, &saved.bindings.keys["Horn"]), (0.003, &vec!["B".to_owned()]));
        assert_eq!(saved, load(&path).unwrap());
        // Nothing changed, nothing written; and a value that is not possible is not saved.
        assert_eq!(save(&path, &page, &page).unwrap(), saved);
        assert!(save(&path, &page, &with(&page, "Y", &["bogus"])).is_err());
        assert!(save(&path, &page, &Bindings { sensitivity: 9.0, ..page.clone() }).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
    }

    #[test]
    fn a_changed_key_leaves_the_pad_layout_as_it_was() {
        // Files of the launcher had no line for it: with all keys as usual it is on in the game.
        let old = DEFAULT_INI.lines().filter(|line| !["AutoPadLayout", "Horn", "AircraftPitch", "AircraftGear"].iter().any(|name| line.starts_with(name)));
        let old = old.collect::<Vec<_>>().join("\r\n");
        let page = parse(&old).0;
        let headlights = with(&page, "Headlights", &["J"]);
        let new = edit(&old, &page, &headlights).unwrap();
        assert_eq!(new, old.replace("Headlights = H", "Headlights = J") + "\r\nAutoPadLayout = 1\r\n");
        // Where the player had other keys it is off, and stays off.
        let other = old.replace("MoveUp = W", "MoveUp = 0x5A");
        let new = edit(&other, &page, &headlights).unwrap();
        assert!(new.contains("AutoPadLayout = 0") && new.contains("MoveUp = 0x5A"));
        // What is no key does not decide it.
        assert!(!edit(&old, &page, &Bindings { invert_y: true, ..page.clone() }).unwrap().contains("AutoPadLayout"));
        // One way of the pitch does not take the key of the other.
        let new = edit(&old, &page, &with(&page, "AircraftPitchBack", &["Num5"])).unwrap();
        assert_eq!((&parse(&new).0.keys["AircraftPitchForward"], &parse(&new).0.keys["AircraftPitchBack"]), (&vec!["Shift".to_owned()], &vec!["Num5".to_owned()]));
        // Nor does the first key in a file that had only settings.
        let new = parse(&edit("InvertY = 1", &page, &headlights).unwrap()).0;
        assert_eq!((new.invert_y, &new.keys["Headlights"], &new.keys["MoveUp"]), (true, &vec!["J".to_owned()], &vec!["W".to_owned()]));
    }

    #[test]
    fn a_reset_keeps_what_was_there() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("bindings.ini");
        let reset = || reset(&path).unwrap().kept.map(|kept| (kept.file_name().unwrap().to_str().unwrap().to_owned(), std::fs::read_to_string(kept).unwrap()));
        assert_eq!(reset(), None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), new_file());
        assert_eq!(reset(), None);
        for (text, name) in [("MoveUp = Z\n", "bindings.ini.old"), ("MoveUp = T\n", "bindings.ini.old2"), ("MoveUp = Z\n", "bindings.ini.old")] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(reset(), Some((name.to_owned(), text.to_owned())));
            assert_eq!(load(&path).unwrap().bindings, Bindings::default());
        }
    }

    #[test]
    fn own_hotkeys_backfill_customize_clear_and_reject_reserved() {
        // Older bindings.ini without the four NEAT hotkeys gets NEAT defaults.
        let (legacy, wrong) = parse("MoveUp = W\n");
        assert!(wrong.is_empty());
        assert_eq!(legacy.keys["ToggleOnFoot"], vec!["F11"]);
        assert_eq!(legacy.keys["ToggleCursorLock"], vec!["F12"]);
        assert_eq!(legacy.keys["ToggleFirstPerson"], vec!["F7"]);
        assert_eq!(legacy.keys["CycleAutoCenter"], vec!["F8"]);

        // Customizing or clearing to none works and preserves normal actions.
        let (custom, wrong) = parse("ToggleFirstPerson = F4, Home\nToggleCursorLock = none\n");
        assert!(wrong.is_empty());
        assert_eq!(custom.keys["ToggleFirstPerson"], vec!["F4", "Home"]);
        assert!(custom.keys["ToggleCursorLock"].is_empty());
        assert_eq!(custom.keys["MoveUp"], vec!["W"]);

        // Mouse/Alt/F9/F10 are rejected for own hotkeys.
        let page = Bindings::default();
        assert!(edit(&new_file(), &page, &with(&page, "ToggleFirstPerson", &["Mouse1"])).is_err());
        assert!(edit(&new_file(), &page, &with(&page, "ToggleFirstPerson", &["F10"])).is_err());
        assert!(edit(&new_file(), &page, &with(&page, "ToggleFirstPerson", &["Alt"])).is_err());
        let saved = edit(&new_file(), &page, &with(&page, "ToggleFirstPerson", &[])).unwrap();
        assert!(saved.contains("ToggleFirstPerson = none"));
    }
}
