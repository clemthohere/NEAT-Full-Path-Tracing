// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! What the pages offer (`launcher/src/controls.ts`), what this program takes from them, and what the native program has: nothing may be missing between them
//! without a word, and nothing may be offered that is not there.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::{
    config::Config,
    settings::{Page, SETTINGS},
};

const NATIVE_PRESETS: &str = include_str!("../../../native/crates/hustler-pc/src/settings/mod.rs");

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
    assert_eq!(presets.len(), 6);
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
    for name in ["PS5_PRO", "SERIES_X", "SERIES_S"] {
        let preset = part(&native, &format!("const {name}: PresetDef = PresetDef {{"), "\n};");
        let quoted = |field: &str| part(preset, &format!("{field}: \""), "\"").to_owned();
        let words: Vec<&str> = part(preset, "sets: &[", "\n    ],").split('"').skip(1).step_by(2).collect();
        let mut theirs: BTreeMap<&str, &str> =
            sweep.iter().map(|&key| (key, if key == "vrs_enabled" { "off" } else { "default" })).collect();
        theirs.extend(words.chunks(2).map(|pair| (pair[0], pair[1])));
        assert_eq!(ours[quoted("name").as_str()], theirs, "{name}");
        let ours = part(&text, &format!("\n    id: '{}'", quoted("name")), "settings: {");
        assert!(ours.contains(&format!("console: '{}'", quoted("console"))), "{name}");
    }
}
