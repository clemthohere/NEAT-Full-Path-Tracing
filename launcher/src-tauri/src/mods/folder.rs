//! The mods folder, `native\mods` beside `neat.exe`: what is in it, and the few moves that manage it. The native program loads from it
//! (`native/crates/hustler-pc/src/mods.rs`); nothing is loaded or run here.
//!
//! - `*.dll`, `*.asi`: mods that are on.
//! - `disabled\`: those that are off. The game does not look there.
//! - `removed\`: what was taken out or replaced, so that it can be had back. Nothing is ever deleted.
//! - `load-order.txt`: optional, one file name a line, the first loads first. The others follow by name.
//!
//! From Tequila 0.7.2 (`crates/larp-modman`, recompdev and contributors, GPL-3.0-or-later), whose folder it is the same as.
use std::{
    ffi::OsStr,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;

pub const DISABLED: &str = "disabled";
pub const REMOVED: &str = "removed";
pub const COMPAT: &str = "compat";
pub const ORDER: &str = "load-order.txt";
const ORDER_SAYS: &str = "# Load order: one mod file name per line, the first loads first.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Dll,
    Asi,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The file's name, which is also what everything here knows the mod by.
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    /// Its place in the order from 1 on, if it is on.
    pub position: Option<usize>,
}

/// What kind of mod a file is by its ending; none: it is no mod.
pub fn kind(path: &Path) -> Option<Kind> {
    let ending = path.extension()?;
    [("dll", Kind::Dll), ("asi", Kind::Asi)].into_iter().find_map(|(name, kind)| ending.eq_ignore_ascii_case(name).then_some(kind))
}

/// The mods right in `folder`. None where there is no such folder.
fn files(folder: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("Reading {}", folder.display())),
    };
    let mut files: Vec<_> = entries.flatten().map(|entry| entry.path()).filter(|path| path.is_file() && kind(path).is_some()).collect();
    files.sort();
    Ok(files)
}

fn order_text(dir: &Path) -> Result<String> {
    match fs::read(dir.join(ORDER)) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_owned()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error).with_context(|| format!("Reading {ORDER}")),
    }
}

/// The names in a `load-order.txt`, each once: nothing of empty lines and of those that begin with `#`.
fn order(text: &str) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if !names.iter().any(|name| same(name, line)) {
            names.push(line);
        }
    }
    names
}

/// Those that are on, in the order the game loads them in.
fn enabled(dir: &Path, order: &[&str]) -> Result<Vec<PathBuf>> {
    let mut files = files(dir)?;
    files.sort_by_key(|path| order.iter().position(|listed| same(listed, &name_of(path))).unwrap_or(usize::MAX));
    Ok(files)
}

/// All mods: those that are on in their order, then those that are off.
pub fn list(dir: &Path) -> Result<Vec<Entry>> {
    let on = enabled(dir, &order(&order_text(dir)?))?;
    let on = on.into_iter().enumerate().map(|(i, path)| (path, Some(i + 1)));
    let off = files(&dir.join(DISABLED))?.into_iter().map(|path| (path, None));
    let entry = |(path, position): (PathBuf, _)| {
        Some(Entry { name: name_of(&path), kind: kind(&path)?, size: fs::metadata(&path).map_or(0, |is| is.len()), position, path })
    };
    Ok(on.chain(off).filter_map(entry).collect())
}

/// Turns a mod on or off. Nothing happens if it is so already.
pub fn set_enabled(dir: &Path, name: &str, on: bool) -> Result<()> {
    check(name)?;
    let off = dir.join(DISABLED);
    let (from, to) = if on { (off.as_path(), dir) } else { (dir, off.as_path()) };
    match (find(from, name)?, find(to, name)?) {
        (Some(_), Some(_)) => bail!("{name} is there twice, once turned off. Remove it, then add the one you want"),
        (None, None) => bail!("There is no mod named {name}"),
        (None, Some(_)) => Ok(()),
        (Some(file), None) => {
            fs::create_dir_all(to)?;
            fs::rename(&file, to.join(name_of(&file))).with_context(|| format!("Moving {name}"))
        }
    }
}

/// Copies a mod into the folder, turned on. What has its name already goes to `removed\`.
pub fn add(dir: &Path, source: &Path) -> Result<()> {
    let name = name_of(source);
    check(&name)?;
    // (First under a name that is no mod's: if it breaks off, all is as it was.)
    let part = dir.join(format!("{name}.part"));
    let put = || -> Result<()> {
        fs::copy(source, &part)?;
        for old in [find(dir, &name)?, find(&dir.join(DISABLED), &name)?].into_iter().flatten() {
            set_aside(dir, &old)?;
        }
        Ok(fs::rename(&part, dir.join(&name))?)
    };
    put().inspect_err(|_| _ = fs::remove_file(&part))
}

/// Takes a mod out: both, if there are two of its name.
pub fn remove(dir: &Path, name: &str) -> Result<()> {
    check(name)?;
    let found: Vec<_> = [find(dir, name)?, find(&dir.join(DISABLED), name)?].into_iter().flatten().collect();
    ensure!(!found.is_empty(), "There is no mod named {name}");
    found.iter().try_for_each(|file| set_aside(dir, file).map(drop))
}

/// Puts a mod that is on at `position` (from 1 on; past the end is last). What the player wrote behind `#` stays, at the top, and so do names of mods
/// that are off or gone, behind the one they stood behind.
pub fn set_position(dir: &Path, name: &str, position: usize) -> Result<()> {
    check(name)?;
    ensure!(!name.starts_with([' ', '#']), "{name} cannot be put in order by that name. Rename it");
    let text = order_text(dir)?;
    let listed = order(&text);
    let mut names: Vec<String> = enabled(dir, &listed)?.iter().map(|path| name_of(path)).collect();
    let from = names.iter().position(|own| same(own, name)).with_context(|| format!("{name} is not turned on"))?;
    let moved = names.remove(from);
    names.insert(position.saturating_sub(1).min(names.len()), moved);
    let mut next = 0;
    for old in listed {
        next = 1 + names.iter().position(|own| same(own, old)).unwrap_or_else(|| {
            names.insert(next, old.to_owned());
            next
        });
    }
    let mut lines: Vec<&str> = text.lines().map(str::trim).filter(|line| line.starts_with('#')).collect();
    if lines.is_empty() {
        lines.push(ORDER_SAYS);
    }
    lines.extend(names.iter().map(String::as_str));
    let part = dir.join(format!("{ORDER}.part"));
    fs::write(&part, lines.join("\r\n") + "\r\n")?;
    fs::rename(&part, dir.join(ORDER)).with_context(|| format!("Writing {ORDER}"))
}

/// Moves a file or folder of the mods folder to `removed\`, with a number if one of its name is there. Where it is now.
pub fn set_aside(dir: &Path, path: &Path) -> Result<PathBuf> {
    let removed = dir.join(REMOVED);
    fs::create_dir_all(&removed)?;
    let name = name_of(path);
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() && !path.is_dir() => (stem, format!(".{ending}")),
        _ => (&*name, String::new()),
    };
    let names = std::iter::once(name.clone()).chain((2..).map(|n| format!("{stem} ({n}){ending}")));
    let free = names.map(|name| removed.join(name)).find(|path| path.symlink_metadata().is_err()).context("No name is free")?;
    fs::rename(path, &free).with_context(|| format!("Moving {name} to {REMOVED}"))?;
    Ok(free)
}

/// The mod in `folder` by that name.
fn find(folder: &Path, name: &str) -> Result<Option<PathBuf>> {
    Ok(files(folder)?.into_iter().find(|path| same(&name_of(path), name)))
}

/// A mod's name is that of a file and nothing else: none leads out of the folder.
fn check(name: &str) -> Result<()> {
    ensure!(!name.contains(['/', '\\']) && kind(Path::new(name)).is_some() && is_plain(name), "{name} is not the name of a mod (a .dll or .asi file)");
    Ok(())
}

/// A name that Windows takes for that of an ordinary file or folder.
pub fn is_plain(name: &str) -> bool {
    !name.is_empty() && !name.ends_with(['.', ' ']) && !name.chars().any(|c| c.is_control() || ":?*\"<>|".contains(c)) && !is_device(name)
}

/// A device's name (`CON`, `COM1`), whatever follows the first dot.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end_matches(' ').to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().filter_map(|port| stem.strip_prefix(port)).any(|rest| {
        let mut rest = rest.chars();
        matches!(rest.next(), Some('0'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}')) && rest.next().is_none()
    });
    numbered || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&&*stem)
}

pub fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or(OsStr::new("")).to_string_lossy().into_owned()
}

pub fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Returns the enclosing game folder if `path` lies inside a folder containing the game executable.
pub fn game_folder_of(path: &Path) -> Option<&Path> {
    path.ancestors().find(|dir| dir.join(crate::config::GAME_EXE).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file).unwrap();
        }
        dir
    }

    fn names(dir: &Path) -> Vec<(String, Option<usize>)> {
        list(dir).unwrap().into_iter().map(|own| (own.name, own.position)).collect()
    }

    fn are(all: &[(&str, usize)]) -> Vec<(String, Option<usize>)> {
        all.iter().map(|&(name, at)| (name.to_owned(), (at > 0).then_some(at))).collect()
    }

    #[test]
    fn it_lists_mods_and_nothing_else() {
        let dir = folder(&["b.asi", "a.DLL", "readme.txt", "removed/old.dll", "sub/deep.dll", "disabled/c.dll"]);
        assert_eq!(names(dir.path()), are(&[("a.DLL", 1), ("b.asi", 2), ("c.dll", 0)]));
        let none = dir.path().join("none");
        assert!(list(&none).unwrap().is_empty() && !none.exists());
    }

    #[test]
    fn a_mod_goes_on_and_off_by_moving() {
        let dir = folder(&["Menu.dll", "twice.dll", "disabled/twice.dll"]);
        let dir = dir.path();
        set_enabled(dir, "menu.DLL", false).unwrap();
        assert!(dir.join("disabled/Menu.dll").is_file() && !dir.join("Menu.dll").exists());
        set_enabled(dir, "menu.dll", false).unwrap();
        set_enabled(dir, "menu.dll", true).unwrap();
        assert!(dir.join("Menu.dll").is_file());
        assert!(set_enabled(dir, "other.dll", true).is_err());
        assert!(set_enabled(dir, "twice.dll", false).is_err() && set_enabled(dir, "twice.dll", true).is_err(), "neither is written over");
        assert_eq!(fs::read_to_string(dir.join("twice.dll")).unwrap(), "twice.dll");
    }

    #[test]
    fn no_name_leads_out_of_it() {
        let dir = folder(&["mods/a.dll", "outside.dll"]);
        let mods = dir.path().join("mods");
        let outside = dir.path().join("outside.dll");
        let names = "../outside.dll ..\\outside.dll disabled/a.dll C:a.dll a.txt .. CON.dll nul.dll com1.dll LPT9.asi com\u{b9}.dll con.foo.dll conin$.dll a.dll.";
        for name in names.split(' ').chain(["", "a.dll ", outside.to_str().unwrap()]) {
            assert!(remove(&mods, name).is_err() && set_enabled(&mods, name, false).is_err() && set_position(&mods, name, 1).is_err(), "{name}");
        }
        assert!(outside.is_file() && mods.join("a.dll").is_file());
    }

    #[test]
    fn what_goes_can_be_had_back() {
        let dir = folder(&["a.dll", "disabled/a.dll", "removed/a.dll", "new/A.dll"]);
        let dir = dir.path();
        add(dir, &dir.join("new/A.dll")).unwrap();
        assert_eq!(names(dir), are(&[("A.dll", 1)]));
        let read = |file: &str| fs::read_to_string(dir.join(file)).unwrap();
        assert_eq!([read("A.dll"), read("removed/a.dll"), read("removed/a (2).dll"), read("removed/a (3).dll")], ["new/A.dll", "removed/a.dll", "a.dll", "disabled/a.dll"]);
        remove(dir, "a.dll").unwrap();
        assert!(names(dir).is_empty() && remove(dir, "a.dll").is_err());
        assert!(add(dir, &dir.join("gone.dll")).is_err() && !dir.join("gone.dll.part").exists());
    }

    #[test]
    fn a_mod_moves_in_the_order_and_the_players_words_stay() {
        let dir = folder(&["a.dll", "b.dll", "c.asi", "disabled/off.dll"]);
        let dir = dir.path();
        set_position(dir, "c.asi", 1).unwrap();
        assert_eq!(names(dir), are(&[("c.asi", 1), ("a.dll", 2), ("b.dll", 3), ("off.dll", 0)]));
        assert_eq!(fs::read_to_string(dir.join(ORDER)).unwrap(), format!("{ORDER_SAYS}\r\nc.asi\r\na.dll\r\nb.dll\r\n"));
        fs::write(dir.join(ORDER), "\u{feff}off.dll\n\n B.DLL \n# mine\nb.dll\ngone.dll\na.dll\n").unwrap();
        assert_eq!(names(dir), are(&[("b.dll", 1), ("a.dll", 2), ("c.asi", 3), ("off.dll", 0)]));
        set_position(dir, "a.dll", 1).unwrap();
        assert_eq!(fs::read_to_string(dir.join(ORDER)).unwrap(), "# mine\r\noff.dll\r\na.dll\r\nb.dll\r\ngone.dll\r\nc.asi\r\n");
        set_position(dir, "a.dll", 99).unwrap();
        assert_eq!(names(dir), are(&[("b.dll", 1), ("c.asi", 2), ("a.dll", 3), ("off.dll", 0)]));
        assert!(set_position(dir, "off.dll", 1).is_err());
    }
}
