// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! What the pages offer (`launcher/src/controls.ts`), what this program takes from them, and what the native program has: nothing may be missing between them
//! without a word, and nothing may be offered that is not there.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::{
    bindings::{self, ACTION_KEYS, KEY_NAMES, ONE_KEY},
    config::Config,
    settings::{Page, SETTINGS},
};

const NATIVE_PRESETS: &str = include_str!("../../../native/crates/hustler-pc/src/settings/mod.rs");
const NATIVE_PATHS: &str = include_str!("../../../native/crates/hustler-pc/src/render/paths.rs");
const NATIVE_KEYS: &str = include_str!("../../../native/crates/hustler-input/src/mnk.rs");
const NATIVE_KEYBOARD: &str = include_str!("../../../native/crates/hustler-input/src/keys.rs");

/// Launch options that have no row on purpose: `resolution` is a setting's row, `rainFix` was one; the rest is the compatibility layer's and does nothing in
/// the native program, or holds what was typed into the file by hand.
const WITHOUT_ROW: &[&str] = &[
    "resolution", "rainFix", "ultrawide", "cardBudget", "dlssPreset", "dlssInt8", "rt", "giUltraRange", "prepareMode", "texturePolicy", "quadPrewarm",
    "lazyPipelines", "asyncCompute", "districtLogos", "cacheMaxGb", "disableD3dImplicitCache", "useMfgUnlocker", "mfgUnlocker",
];

fn controls() -> String {
    include_str!("../../src/controls.ts").replace("\r\n", "\n")
}

/// From `start` to the first `end` behind it.
fn part<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).unwrap_or_else(|| panic!("{start} is gone")) + start.len();
    let length = text[from..].find(end).unwrap_or_else(|| panic!("{start} has no end"));
    &text[from..from + length]
}

/// What stands between single quotes. (Only for lists of names: a text can have an apostrophe.)
fn names(text: &str) -> Vec<&str> {
    text.split('\'').skip(1).step_by(2).collect()
}

/// The names of all rows on the pages.
fn rows(text: &str) -> Vec<&str> {
    let sections = part(text, "export const sections: FieldSection[] = [", "\n]\n");
    sections.split("keys: [").skip(1).flat_map(|rest| names(&rest[..rest.find(']').unwrap()])).collect()
}

/// `key: 'value',` in lines.
fn pairs(text: &str) -> BTreeMap<&str, &str> {
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.trim().split_once(": '")?;
            Some((key, value.strip_suffix("',")?))
        })
        .collect()
}

#[test]
fn every_setting_has_a_row_or_a_reason() {
    let text = controls();
    let hidden: Vec<&str> = names(part(&text, "export const hiddenSettings: string[] = [", "]"));
    let shown = rows(&text);
    assert_eq!(shown.iter().collect::<BTreeSet<_>>().len(), shown.len(), "a row is there twice");
    for def in SETTINGS.iter().filter(|def| !def.ini_only()) {
        // (The page of the untested ones shows them all.)
        let is_shown = shown.contains(&def.key) || def.page == Page::Untested;
        assert!(is_shown != hidden.contains(&def.key), "{}: shown or hidden, one of them", def.key);
    }
    for key in hidden {
        assert!(SETTINGS.iter().any(|def| def.key == key), "{key} is hidden, but no setting any more");
    }
}

/// What the page says of the levels of path tracing is what the program does, and the one it calls the default is the program's.
#[test]
fn the_levels_of_path_tracing_are_the_programs() {
    let text = controls();
    let number = |line: &str, name: &str| -> u32 {
        let rest = &line[line.find(name).unwrap_or_else(|| panic!("{name} is gone")) + name.len()..];
        rest.trim_start_matches([':', ' ', '\'']).chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
    };
    let said: Vec<_> = part(&text, "export const pathTracingLevels = [\n", "\n]\n")
        .lines()
        .map(|line| (names(line)[0], number(line, "paths"), line.contains("on every other pixel"), number(line, "bounces")))
        .collect();
    let native = NATIVE_PATHS.replace("\r\n", "\n");
    let does: Vec<_> = part(&native, "const PROFILES: [Profile; 4] = [\n", "\n];")
        .lines()
        .map(|line| (number(line, "samples"), line.contains("half: true"), number(line, "bounces")))
        .collect();
    let def = SETTINGS.iter().find(|def| def.key == "path_tracing").unwrap();
    let levels = def.choices.iter().skip(1).zip(does).map(|(choice, (paths, half, bounces))| (choice.text, paths, half, bounces));
    assert_eq!(said, levels.collect::<Vec<_>>());
    let usual = part(&text, "  path_tracing: [\n", "\n  ],").lines().find(|line| line.contains("'default'")).unwrap();
    assert!(def.target.layer_default().unwrap().starts_with(names(usual)[0]), "{usual}");
}

/// Each launch option has a row that is shown, and all that the row offers is taken.
#[test]
fn every_launch_option_has_a_row_and_takes_what_it_offers() {
    let text = controls();
    let shown = rows(&text);
    let fields = part(&text, "export const launchFields: LaunchFieldMeta[] = [", "\n]\n");
    let fields: BTreeMap<&str, &str> = fields.split("\n    key: '").skip(1).map(|field| field.split_once('\'').unwrap()).collect();
    let config = serde_json::to_value(Config::default()).unwrap();
    let options = config["launch"].as_object().unwrap();

    for key in options.keys().map(String::as_str) {
        assert!(fields.contains_key(key) != WITHOUT_ROW.contains(&key), "{key}: a row or a reason, one of them");
    }
    for (key, field) in fields {
        assert!(shown.contains(&key), "{key} is on no page");
        let was = options.get(key).unwrap_or_else(|| panic!("{key} is no launch option"));
        let offered: Vec<Value> = if field.contains("control: 'toggle'") {
            vec![json!(true), json!(false)]
        } else if field.contains("control: 'integer'") {
            vec![Value::Null, json!(6)]
        } else {
            let values = field.lines().filter_map(|line| line.trim().strip_prefix("['")?.split_once('\''));
            values.map(|(value, _)| if was.is_number() { json!(value.parse::<u64>().unwrap()) } else { json!(value) }).collect()
        };
        assert!(offered.contains(was), "{key}: {was} is the default, but not offered");
        for value in offered {
            let mut config = config.clone();
            config["launch"][key] = value.clone();
            let config: Config = serde_json::from_value(config).unwrap_or_else(|e| panic!("{key} = {value}: {e}"));
            config.validate().unwrap_or_else(|e| panic!("{key} = {value}: {e}"));
            assert_eq!(serde_json::to_value(&config.launch).unwrap()[key], value, "{key}");
        }
    }
}

/// The presets, by name: what each sets, with the console's own where that is meant.
fn presets(text: &str) -> BTreeMap<&str, BTreeMap<&str, &str>> {
    let own = part(text, "const consolesOwn: Record<string, string> = {", "\n}\n");
    let mut consoles: BTreeMap<&str, &str> = names(part(own, "[", "]")).into_iter().map(|key| (key, "default")).collect();
    consoles.extend(pairs(own));
    let list = part(text, "export const qualityPresets: QualityPreset[] = [", "\n]\n");
    list.split("\n    id: '")
        .skip(1)
        .map(|preset| {
            let (id, rest) = preset.split_once('\'').unwrap();
            let settings = &rest[rest.find("settings: {").unwrap() + "settings: {".len()..];
            let settings = &settings[..settings.find('}').unwrap()];
            let mut sets = if settings.contains("...consolesOwn") { consoles.clone() } else { BTreeMap::new() };
            if settings.contains('\n') {
                sets.extend(pairs(settings));
            } else {
                sets.extend(settings.split(", ").filter_map(|pair| pair.trim().split_once(": '")).map(|(k, v)| (k, v.trim_end_matches('\''))));
            }
            (id, sets)
        })
        .collect()
}

#[test]
fn presets_set_what_there_is() {
    let text = controls();
    let presets = presets(&text);
    assert_eq!(presets.len(), 5);
    for (id, sets) in &presets {
        assert!(sets.len() > 20, "{id}: {sets:?}");
        for (key, value) in sets {
            let def = SETTINGS.iter().find(|def| def.key == *key).unwrap_or_else(|| panic!("{id}: {key} is no setting"));
            assert!(*value == "default" || def.choices.iter().any(|choice| choice.text == *value), "{id}: {key} has no {value}");
        }
    }
}

/// The console presets here are the ones of the menu in the game.
#[test]
fn console_presets_are_the_programs() {
    let text = controls();
    let ours = presets(&text);
    let native = NATIVE_PRESETS.replace("\r\n", "\n");
    let sweep = part(&native, "const INI_SWEEP: &[&str] = &[", "];");
    let sweep: Vec<&str> = sweep.split('"').skip(1).step_by(2).collect();
    for name in ["PS5_PRO", "SERIES_X"] {
        let preset = part(&native, &format!("const {name}: PresetDef = PresetDef {{"), "\n};");
        let quoted = |field: &str| part(preset, &format!("{field}: \""), "\"").to_owned();
        let words: Vec<&str> = part(preset, "sets: &[", "\n    ],").split('"').skip(1).step_by(2).collect();
        let mut theirs: BTreeMap<&str, &str> =
            sweep.iter().map(|&key| (key, if key == "vrs_enabled" { "off" } else { "default" })).collect();
        theirs.extend(words.chunks(2).map(|pair| (pair[0], pair[1])));
        assert_eq!(ours[quoted("name").as_str()], theirs, "{name}");
    }
}

/// What stands between double quotes.
fn quoted(text: &str) -> Vec<&str> {
    text.split('"').skip(1).step_by(2).collect()
}

#[test]
fn a_new_file_for_the_keys_is_the_games_own() {
    let native = NATIVE_KEYS.replace("\r\n", "\n");
    assert_eq!(part(&native, "const DEFAULT_BINDINGS_INI: &str = \"\\\n", "\";"), bindings::DEFAULT_INI);
    let (all, wrong) = bindings::parse(bindings::DEFAULT_INI);
    assert!(wrong.is_empty(), "{wrong:?}");
    // What an action has in a file that does not name it is what a new file says too.
    for (action, key) in ONE_KEY {
        assert_eq!(all.keys[*action], [*key], "{action}");
    }
}

#[test]
fn the_launcher_knows_the_keys_by_the_games_names() {
    let native = NATIVE_KEYS.replace("\r\n", "\n");
    let number = |text: &str| match text.trim().trim_end_matches(',') {
        name if name.starts_with("WHEEL_") => part(&native, &format!("const {name}: u8 = 0x"), ";").to_owned(),
        hex if hex.starts_with("0x") => hex[2..].to_owned(),
        number => format!("{:X}", number.parse::<u8>().unwrap()),
    };
    let number = |text: &str| u8::from_str_radix(&number(text), 16).unwrap();
    let read = part(&native, "fn key(name: &str) -> Option<u8> {", "\n}\n");
    let theirs: BTreeMap<String, u8> = read
        .lines()
        .filter(|line| line.trim_start().starts_with('"'))
        .filter_map(|line| line.split_once("=>"))
        .flat_map(|(names, code)| quoted(names).into_iter().map(move |name| (name.to_owned(), code)))
        .map(|(name, code)| (name, number(code)))
        .collect();
    let ours = KEY_NAMES.iter().flat_map(|(code, names)| names.iter().map(|name| (name.to_ascii_uppercase(), *code))).collect();
    assert_eq!(theirs, ours);
    // And the launcher writes them as the game does.
    let written = part(&native, "pub fn vk_name(vk: u8) -> String {", "\n}\n");
    let mut count = 0;
    for (code, name) in written.lines().filter_map(|line| line.strip_suffix(".to_owned(),")?.split_once("=>")) {
        assert_eq!(bindings::normalize_key(quoted(name)[0]).unwrap(), quoted(name)[0]);
        assert_eq!(KEY_NAMES.iter().find(|(ours, _)| *ours == number(code)).unwrap().1[0], quoted(name)[0]);
        count += 1;
    }
    assert!(count > 40, "{count}");
}

#[test]
fn every_action_of_the_game_has_a_row_with_the_room_it_has() {
    let native = NATIVE_KEYS.replace("\r\n", "\n");
    let controls = part(&native, "pub const CONTROLS: &[ControlMeta] = &[", "\n];");
    let mut theirs = BTreeSet::new();
    for control in controls.split("ControlMeta { key: ").skip(1) {
        let (names, _) = control.split_once(", label:").unwrap();
        let names = quoted(names);
        theirs.insert(names[0]);
        for name in &names {
            assert_eq!(bindings::canonical(name), Some(names[0]), "{name}");
        }
    }
    assert_eq!(theirs, ACTION_KEYS.iter().copied().collect());

    // The names in the game's own reader, line by line, and which of them have room for one key.
    let reader = part(&native, "fn decode_bindings(file: &str) -> Decoded {", "\n}\n");
    let mut one_key = BTreeSet::new();
    for branch in reader.split("\n            if out.").skip(1) {
        let (names, does) = branch.split_once(" {\n").unwrap();
        let known: BTreeSet<_> = quoted(names).into_iter().map(|name| bindings::canonical(name).unwrap_or_else(|| panic!("{name} is new"))).collect();
        assert_eq!(known.len(), 1, "{names}");
        if does.contains("= single()?") {
            one_key.extend(known);
        }
    }
    assert_eq!(one_key, ONE_KEY.iter().map(|(action, _)| *action).collect());

    let text = controls_of_keys();
    let rows: Vec<&str> = text.split("{ key: '").skip(1).collect();
    let action = |row: &&str| ACTION_KEYS.iter().copied().find(|action| row.starts_with(&format!("{action}'")));
    assert_eq!(rows.len(), ACTION_KEYS.len());
    assert_eq!(rows.iter().filter_map(action).collect::<BTreeSet<_>>(), theirs);
    assert_eq!(rows.iter().filter(|row| row.lines().next().unwrap().contains("oneKey: true")).filter_map(action).collect::<BTreeSet<_>>(), one_key);
}

/// The page offers none of the keys that the game never gets. (Shift, Ctrl and Alt without a side are taken for both sides.)
#[test]
fn the_programs_own_keys_are_refused() {
    let native = NATIVE_KEYBOARD.replace("\r\n", "\n");
    assert!(part(&native, "const GAME_KEYS: Keys = {", "};").contains("!is_ours(vk)"));
    let never = part(&native, "const fn is_ours(vk: u8) -> bool {", "\n}\n");
    let never = part(never, "matches!(vk, ", ")").split(" | ").map(|code| bindings::normalize_key(code).unwrap());
    let never: BTreeSet<u8> = never.map(|code| u8::from_str_radix(&code[2..], 16).unwrap()).collect();
    let text = controls();
    let ours = part(&text, "export const programKeys: Record<string, string> = {", "\n}\n");
    let ours = pairs(ours).into_keys().map(|name| KEY_NAMES.iter().find(|(_, names)| names[0] == name).unwrap().0);
    assert_eq!(never, ours.collect());
}

fn controls_of_keys() -> String {
    part(&controls(), "export const keybindGroups: KeybindGroupMeta[] = [", "\n]\n").to_owned()
}
