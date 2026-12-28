// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! The Trophies page: the game's list, and how far the player is by the file that the native program keeps. Both are read with that program's own code.
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::{Reply, config::Config, reply};

#[path = "../../../native/crates/hustler-pc/src/trophies/kept.rs"]
#[allow(dead_code)]
mod kept;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trophies {
    /// The game has been played long enough for the list to count.
    counted: bool,
    trophies: Vec<Row>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    number: usize,
    name: &'static str,
    about: &'static str,
    worth: u32,
    golden: bool,
    percent: u8,
    /// Seconds since 1970; none: not got yet, or before anybody counted.
    at: Option<u64>,
}

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("7952987A").join("trophies.txt")
}

fn read(data_dir: &Path) -> Result<Trophies> {
    let file = file(data_dir);
    let kept = kept::Kept::read(&file).with_context(|| format!("Could not read {}", file.display()))?;
    let counted = kept.is_some();
    let kept = kept.unwrap_or_default();
    let trophies = kept::list().iter().zip(kept.states()).enumerate().map(|(i, (one, &state))| {
        let (name, about) = one.told(state);
        Row { number: i + 1, name, about, worth: one.worth, golden: one.golden(), percent: state.percent, at: (state.at > 0).then_some(state.at) }
    });
    Ok(Trophies { counted, trophies: trophies.collect() })
}

#[tauri::command]
pub fn list_trophies(config: Config) -> Reply<Trophies> {
    reply(read(&config.paths.data_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_shows_what_the_game_wrote() {
        let data = tempfile::tempdir().unwrap();
        let before = read(data.path()).unwrap();
        assert!(!before.counted && before.trophies.len() == 54 && before.trophies.iter().all(|t| t.percent == 0 && t.at.is_none()));
        assert_eq!(before.trophies[45].name, "Secret trophy");

        std::fs::create_dir_all(file(data.path()).parent().unwrap()).unwrap();
        let mut kept = kept::Kept::default();
        (kept.report(1, 100, 0), kept.report(2, 60, 0), kept.report(46, 100, 1_797_494_461));
        kept.write(&file(data.path())).unwrap();
        let after = read(data.path()).unwrap();
        let row = |number: usize| &after.trophies[number - 1];
        assert!(after.counted);
        assert_eq!([row(1), row(2), row(46)].map(|t| (t.percent, t.at)), [(100, None), (60, None), (100, Some(1_797_494_461))]);
        assert_ne!(row(46).name, "Secret trophy");
        assert_eq!(serde_json::to_value(row(1)).unwrap()["golden"], false);
    }
}
