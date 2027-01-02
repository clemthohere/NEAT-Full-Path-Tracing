//! The Mods page: what is in the native program's mods folder and whether it can load, and what the page's buttons do to it.
//!
//! From Tequila 0.7.2 & v1.1.0 (`recompdev/tequila` `156812b6`, `launcher/src-tauri/src/mods.rs`, recompdev, albiiced, and contributors, GPL-3.0-or-later).
mod folder;
mod install;
mod lcp1;
mod overlays;
mod pe;
mod rpf9;

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use crate::{Reply, config::Config, native, process, reply};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModList {
    dir: PathBuf,
    mods: Vec<ModRow>,
    overlays: Vec<overlays::OverlayRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModRow {
    name: String,
    path: PathBuf,
    kind: folder::Kind,
    size: u64,
    /// Its place in the order from 1 on; none: it is off.
    position: Option<usize>,
    /// The mod that loads this one in the game's place.
    host: Option<String>,
    is_host: bool,
    problem: Option<Problem>,
}

/// Why a mod may not load. The page has the words.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "code")]
pub enum Problem {
    Broken,
    Not64Bit,
    NotDll,
    Unreadable,
    Duplicate,
    MissingDlls { names: Vec<String> },
}

/// What an install did. With `conflicts` nothing was installed yet: those are there already, and the player has to agree that they are replaced.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallReport {
    list: ModList,
    installed: Vec<String>,
    conflicts: Vec<String>,
    notes: Vec<String>,
}

/// The mods that load `.asi` files themselves (`ASI_HOSTS` of the native program's `mods.rs`).
const ASI_HOSTS: [&str; 1] = ["vicehook.dll"];

/// Held while something changes: an install runs beside the other commands.
static CHANGES: Mutex<()> = Mutex::new(());

fn mods_dir(config: &Config) -> Result<PathBuf> {
    let root = process::runtime_dir(&config.paths.larp_exe)?;
    ensure!(native::present(&root), "Mods need the native program, the folder 'native' beside neat.exe. Extract the full NEAT archive again.");
    Ok(native::mods(&root))
}

fn is_asi_host(name: &str) -> bool {
    ASI_HOSTS.iter().any(|host| folder::same(host, name))
}

fn snapshot(dir: PathBuf) -> Result<ModList> {
    let entries = folder::list(&dir)?;
    let host = entries.iter().find(|entry| entry.position.is_some() && is_asi_host(&entry.name)).map(|entry| entry.name.clone());
    let provided = Provided::by(&dir, &entries);
    let twice = |name: &str| entries.iter().filter(|other| folder::same(&other.name, name)).count() > 1;
    let row = |entry: &folder::Entry| ModRow {
        host: host.clone().filter(|_| entry.kind == folder::Kind::Asi && entry.position.is_some()),
        is_host: is_asi_host(&entry.name),
        problem: if twice(&entry.name) { Some(Problem::Duplicate) } else { problem(&entry.path, &provided) },
        name: entry.name.clone(),
        path: entry.path.clone(),
        kind: entry.kind,
        size: entry.size,
        position: entry.position,
    };
    let mods = entries.iter().map(row).collect();
    let overlays = overlays::list(&dir)?;
    Ok(ModList { dir, mods, overlays })
}

/// Where the libraries are that a mod may need: the mods that are on, and the folders that Windows searches for the game's program.
struct Provided {
    mods: HashSet<String>,
    folders: Vec<PathBuf>,
}

impl Provided {
    fn by(dir: &Path, entries: &[folder::Entry]) -> Self {
        let mut folders = vec![dir.to_owned()];
        folders.extend(dir.parent().map(Path::to_owned));
        if let Some(windows) = std::env::var_os("WINDIR").map(PathBuf::from) {
            folders.extend([windows.join("System32"), windows]);
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        folders.extend(std::env::split_paths(&path).filter(|folder| folder.is_absolute()));
        Provided { mods: entries.iter().filter(|entry| entry.position.is_some()).map(|entry| entry.name.to_lowercase()).collect(), folders }
    }

    fn has(&self, library: &str) -> bool {
        let library = library.to_lowercase();
        // (The first two are names of Windows' own for libraries of its own: there is no such file.)
        library.starts_with("api-ms-")
            || library.starts_with("ext-ms-")
            || self.mods.contains(&library)
            || self.folders.iter().any(|folder| folder.join(&library).is_file())
    }
}

fn problem(path: &Path, provided: &Provided) -> Option<Problem> {
    let needs = match pe::inspect(path) {
        Err(_) => return Some(Problem::Unreadable),
        Ok(Err(pe::Fault::Broken)) => return Some(Problem::Broken),
        Ok(Err(pe::Fault::Not64Bit)) => return Some(Problem::Not64Bit),
        Ok(Err(pe::Fault::NotDll)) => return Some(Problem::NotDll),
        Ok(Ok(needs)) => needs,
    };
    let names: Vec<_> = needs.into_iter().filter(|library| !provided.has(library)).collect();
    (!names.is_empty()).then_some(Problem::MissingDlls { names })
}

/// Does something to the mods folder, never two things at once, and says how it is then.
fn change<T>(config: &Config, does: impl FnOnce(&Path) -> Result<T>) -> Result<(T, ModList)> {
    let _held = CHANGES.lock().unwrap_or_else(|held| held.into_inner());
    let dir = mods_dir(config)?;
    let done = does(&dir)?;
    Ok((done, snapshot(dir)?))
}

fn changed(config: &Config, does: impl FnOnce(&Path) -> Result<()>) -> Reply<ModList> {
    reply(change(config, does).map(|(_, list)| list))
}

#[tauri::command(async)]
pub fn list_mods(config: Config) -> Reply<ModList> {
    changed(&config, |_| Ok(()))
}

#[tauri::command(async)]
pub fn set_mod_enabled(config: Config, name: String, enabled: bool) -> Reply<ModList> {
    changed(&config, |dir| folder::set_enabled(dir, &name, enabled))
}

#[tauri::command(async)]
pub fn remove_mod(config: Config, name: String) -> Reply<ModList> {
    changed(&config, |dir| install::remove(dir, &name))
}

#[tauri::command(async)]
pub fn move_mod(config: Config, name: String, position: usize) -> Reply<ModList> {
    changed(&config, |dir| folder::set_position(dir, &name, position))
}

#[tauri::command(async)]
pub fn set_overlay_enabled(config: Config, id: String, enabled: bool) -> Reply<ModList> {
    changed(&config, |dir| overlays::set_enabled(dir, &id, enabled))
}

#[tauri::command(async)]
pub fn remove_overlay(config: Config, id: String) -> Reply<ModList> {
    changed(&config, |dir| overlays::remove(dir, &id))
}

/// Installs what was chosen or dropped: files (`.dll`, `.asi`, `.patch`), folders and `.zip` archives.
#[tauri::command(async)]
pub fn install_mods(config: Config, sources: Vec<PathBuf>, overwrite: bool) -> Reply<InstallReport> {
    let game_dir = (!config.paths.game_dir.as_os_str().is_empty()).then_some(config.paths.game_dir.as_path());
    let done = change(&config, |dir| install::install_for(dir, &sources, overwrite, game_dir));
    reply(done.map(|(install::Outcome { installed, conflicts, notes }, list)| InstallReport { list, installed, conflicts, notes }))
}

/// The folder, for the page to open it: it is there afterwards.
#[tauri::command]
pub fn make_mods_folder(config: Config) -> Reply<PathBuf> {
    reply(mods_dir(&config).and_then(|dir| {
        fs::create_dir_all(&dir).context("Creating the mods folder")?;
        Ok(dir)
    }))
}

#[cfg(test)]
mod tests {
    use super::{pe::sample, *};

    /// A release with the native program, and what the launcher is told of it.
    fn release() -> (tempfile::TempDir, Config) {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("native")).unwrap();
        for file in ["neat.exe", "native/hustler.exe", "native/hustler_game.dll", "native/pack-builder.exe"] {
            fs::write(root.path().join(file), "").unwrap();
        }
        let mut config = Config::default();
        config.paths.larp_exe = root.path().join("neat.exe");
        (root, config)
    }

    fn names(list: &ModList) -> Vec<(&str, Option<usize>)> {
        list.mods.iter().map(|row| (&*row.name, row.position)).collect()
    }

    fn row<'a>(list: &'a ModList, name: &str) -> &'a ModRow {
        list.mods.iter().find(|row| row.name == name).unwrap()
    }

    #[test]
    fn the_buttons_work_on_the_native_programs_folder() {
        let (root, config) = release();
        let dir = root.path().join("native").join("mods");
        let list = list_mods(config.clone()).unwrap();
        assert!(list.dir == dir && list.mods.is_empty() && list.overlays.is_empty() && !dir.exists(), "looking does not make it");
        let files = ["One.dll", "two.asi"].map(|name| root.path().join(name));
        files.iter().for_each(|file| fs::write(file, sample::dll(&[])).unwrap());
        let add = |file: &PathBuf, over| install_mods(config.clone(), vec![file.clone()], over).unwrap();
        assert_eq!(names(&add(&files[0], false).list), [("One.dll", Some(1))]);
        let asked = add(&files[0], false);
        assert!(asked.conflicts == ["One.dll"] && asked.installed.is_empty());
        assert_eq!(add(&files[0], true).installed, ["One.dll"]);
        add(&files[1], false);
        assert_eq!(names(&move_mod(config.clone(), "two.asi".into(), 1).unwrap()), [("two.asi", Some(1)), ("One.dll", Some(2))]);
        assert_eq!(names(&set_mod_enabled(config.clone(), "two.asi".into(), false).unwrap()), [("One.dll", Some(1)), ("two.asi", None)]);
        assert_eq!(names(&remove_mod(config.clone(), "One.dll".into()).unwrap()), [("two.asi", None)]);
        assert!(dir.join("removed").join("One.dll").is_file());
        assert_eq!(make_mods_folder(config), Ok(dir));
    }

    #[test]
    fn overlay_commands_install_toggle_and_remove() {
        use sha2::{Digest, Sha256};

        let (root, config) = release();
        let patch_path = root.path().join("roads.patch");
        let payload = b"patched-bytes";
        let patch = lcp1::encode(&[lcp1::Range {
            file: "levels.rpf".into(),
            offset: 128,
            old: [0; 32],
            new: Sha256::digest(payload).into(),
            bytes: payload.as_slice().into(),
        }]);
        fs::write(&patch_path, &patch).unwrap();
        let report = install_mods(config.clone(), vec![patch_path], false).unwrap();
        assert_eq!(report.list.overlays.len(), 1);
        assert_eq!(report.list.overlays[0].id, "roads");
        assert!(report.list.overlays[0].enabled);

        let off = set_overlay_enabled(config.clone(), "roads".into(), false).unwrap();
        assert!(!off.overlays[0].enabled);
        let on = set_overlay_enabled(config.clone(), "roads".into(), true).unwrap();
        assert!(on.overlays[0].enabled);
        let gone = remove_overlay(config, "roads".into()).unwrap();
        assert!(gone.overlays.is_empty());
    }

    #[test]
    fn without_the_native_program_there_are_no_mods() {
        let (root, config) = release();
        fs::remove_file(root.path().join("native/hustler.exe")).unwrap();
        assert!(list_mods(config.clone()).unwrap_err().contains("native program"));
        assert!(make_mods_folder(config).is_err() && list_mods(Config::default()).is_err());
        assert!(!root.path().join("native/mods").exists());
    }

    #[test]
    fn it_says_what_keeps_a_mod_from_loading_and_loads_none() {
        let (root, config) = release();
        let dir = root.path().join("native").join("mods");
        fs::create_dir_all(dir.join("disabled")).unwrap();
        let write = |name: &str, what: Vec<u8>| fs::write(dir.join(name), what).unwrap();
        write("Needs.dll", sample::dll(&["api-ms-win-core.dll", "Friend.dll", "no_such_library.dll"]));
        write("Friend.dll", sample::dll(&[]));
        write("Old.dll", sample::file(0x014c, 0x2000, &[]));
        write("Text.asi", b"text".to_vec());
        write("Twice.dll", sample::dll(&[]));
        write("disabled/Twice.dll", sample::dll(&[]));
        let list = list_mods(config.clone()).unwrap();
        let problem = |name: &str| row(&list, name).problem.as_ref();
        assert_eq!(problem("Needs.dll"), Some(&Problem::MissingDlls { names: vec!["no_such_library.dll".into()] }));
        assert_eq!(["Friend.dll", "Old.dll", "Text.asi", "Twice.dll"].map(problem), [None, Some(&Problem::Not64Bit), Some(&Problem::Broken), Some(&Problem::Duplicate)]);
        // One that loads the others says so, as long as it is on.
        write("ViceHook.dll", sample::dll(&[]));
        let list = list_mods(config.clone()).unwrap();
        assert!(row(&list, "Text.asi").host.as_deref() == Some("ViceHook.dll") && row(&list, "Old.dll").host.is_none() && row(&list, "ViceHook.dll").is_host);
        assert!(row(&set_mod_enabled(config, "ViceHook.dll".into(), false).unwrap(), "Text.asi").host.is_none());
    }

    /// `src/mods.ts` reads these names.
    #[test]
    fn the_page_gets_what_it_reads() {
        let (root, config) = release();
        let dir = root.path().join("native").join("mods");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("One.asi"), sample::dll(&["none.dll"])).unwrap();
        let json = serde_json::to_value(list_mods(config).unwrap()).unwrap();
        let keys = |value: &serde_json::Value| value.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" ");
        assert_eq!(keys(&json), "dir mods overlays");
        assert_eq!(keys(&json["mods"][0]), "host isHost kind name path position problem size");
        assert_eq!(json["mods"][0]["kind"], "asi");
        assert_eq!(json["mods"][0]["problem"], serde_json::json!({ "code": "missingDlls", "names": ["none.dll"] }));
        assert_eq!(serde_json::to_value(Problem::Not64Bit).unwrap()["code"], "not64Bit");
    }
}
