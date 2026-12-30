//! Reading and updating `controls.ini` for vibration strengths, switches, and
//! keyboard trigger strengths. Adapted from Tequila (`recompdev/tequila`,
//! `tequila-input/src/controls_ini.rs`, originally Darner, GPL-3.0-or-later).

use std::collections::HashMap;
use std::path::PathBuf;

use larp_core::text::read as text_of;

/// The first of these that is there: the file named, the one beside the
/// program, or the one in the data directory.
fn file() -> Option<(PathBuf, String)> {
    let named = std::env::var_os("LARP_CONTROLS_INI").filter(|path| !path.is_empty()).map(PathBuf::from);
    let own = std::env::current_exe().ok();
    let beside = own.iter().flat_map(|exe| exe.ancestors().skip(1).take(3)).map(|folder| folder.join("controls.ini"));
    let settings = std::env::var_os("LARP_DATA_DIR").map(|data| PathBuf::from(data).join("7952987A").join("controls.ini"));
    named.into_iter().chain(beside).chain(settings).find_map(|path| text_of(&path).ok().map(|text| (path, text)))
}

fn lines(text: &str) -> HashMap<String, String> {
    let line = |line: &str| {
        let (name, value) = line.split([';', '#']).next()?.split_once('=')?;
        let (name, value) = (name.trim(), value.trim());
        (!name.is_empty() && !name.starts_with('[') && !value.is_empty()).then(|| (name.to_ascii_lowercase(), value.to_owned()))
    };
    text.trim_start_matches('\u{FEFF}').lines().filter_map(line).collect()
}

/// What `controls.ini` says, by the names of its lines in small letters; nothing without the file.
pub(crate) fn all() -> HashMap<String, String> {
    file().map_or_else(HashMap::new, |(_, text)| lines(&text))
}

/// Puts these lines into `controls.ini`, where they are now or at its end; every other line stays as it is.
pub fn keep(these: &[(&str, &str)]) -> Result<PathBuf, String> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let first = || std::env::var_os("LARP_DATA_DIR").map(|data| (PathBuf::from(data).join("7952987A").join("controls.ini"), String::new()));
    let (path, text) = file().or_else(first).ok_or("there is no folder for controls.ini")?;
    // (Is there a file that could not be read, it is not written over.)
    if text.is_empty() && std::fs::metadata(&path).is_ok_and(|file| file.len() > 3) {
        return Err(format!("{} could not be read", path.display()));
    }
    let text = with(&text, these);
    super::mnk::save_atomic(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

fn with(text: &str, these: &[(&str, &str)]) -> String {
    these.iter().fold(text.to_owned(), |text, (name, value)| super::mnk::upsert_ini_key(&text, name, &[], value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lines_that_were_changed_are_others() {
        let old = "# mine\r\njump = Space\r\nlt_strength = 60 # half\r\n";
        assert_eq!(with(old, &[("lt_strength", "55"), ("rt_strength", "80")]), "# mine\r\njump = Space\r\nlt_strength = 55\r\nrt_strength = 80\r\n");
        assert_eq!(lines(&with("", &[("vibration_game", "0")]))["vibration_game"], "0");
    }
}
