// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! The native program (`native/` of the repository, from Hustler): the title as a Windows program with a renderer of its own.
//!
//! A release carries its tools in `native\` beside `neat.exe`. What is the player's own game cannot be shipped, so it is made there once from their copy:
//! `larp.exe`, the title's program as Windows starts it, and `render.pack`, its shaders. They are made again only when the game, the tools or (for the
//! shaders) the graphics card is another one. Without the folder, NEAT runs the compatibility layer in `neat.exe`.
use std::{
    collections::HashSet,
    ffi::OsStr,
    fmt::Write as _,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::UNIX_EPOCH,
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{
    config::{Config, GAME_EXE},
    process::command,
};

const FOLDER: &str = "native";
const TOOL: &str = "hustler.exe";
const LIBRARY: &str = "hustler_game.dll";
const PACKER: &str = "pack-builder.exe";
/// The driver keeps what it compiled for a program by this name and place: it stays the same.
const PROGRAM: &str = "larp.exe";
const PACK: &str = "render.pack";
/// The engine's pipelines, beside the pack.
const LIST: &str = "render.pipelines";
const LIST_TAG: &[u8] = b"VICPSOS1";
const AGILITY: &str = "D3D12Core.dll";

/// What is to be made before the title can start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Program,
    Shaders,
}

impl Step {
    pub fn says(self) -> &'static str {
        match self {
            Self::Program => "Preparing the game's program",
            Self::Shaders => "Preparing shaders (once for this version, a few minutes)",
        }
    }

    fn stamp(self) -> &'static str {
        match self {
            Self::Program => "larp.stamp",
            Self::Shaders => "render.stamp",
        }
    }

    fn makes(self) -> &'static str {
        match self {
            Self::Program => PROGRAM,
            Self::Shaders => PACK,
        }
    }
}

pub struct Native {
    dir: PathBuf,
    game: PathBuf,
    cache: PathBuf,
    gpu: String,
}

/// The game's shaders as Prepare Shaders made them for the release in `root`.
pub fn pack(root: &Path) -> PathBuf {
    root.join(FOLDER).join(PACK)
}

/// Where the native program of the release in `root` looks for mods.
pub fn mods(root: &Path) -> PathBuf {
    root.join(FOLDER).join("mods")
}

/// Whether the release in `root` has the native program.
pub fn present(root: &Path) -> bool {
    let dir = root.join(FOLDER);
    [TOOL, LIBRARY, PACKER].iter().all(|name| dir.join(name).is_file())
}

/// What makes the next start of the game slow.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Slow {
    /// Which pipelines the engine has is not known yet, so none is compiled before play: the first picture waits for all of its own.
    First,
    /// They are known, and nearly none of them is compiled for this driver: all are, before play, in a window that says how far that is.
    Compiles,
    /// Another version than the one that was played last: what it changed is compiled, in that window too.
    Version,
}

/// What `pipelines.list` begins with (`compiled.rs`): eight bytes for what it is, sixteen for the card, eight for the driver; and how long a line is.
const KEPT_TAG: &[u8] = b"HPCPIPE1";
const KEPT_HEAD: usize = 64;
const KEPT_LINE: u64 = 48;
/// The engine has more than 80,000 pipelines, and a run without the step before play leaves a few thousand of them. So many are kept only after that step.
const MOST: u64 = 40_000;

/// Whether the next start of the program in `root` is a slow one, from what it left in the folder `cache` when it ran last. `driver`: whether the version
/// that is given is the one the graphics card has now.
pub fn slow_start(root: &Path, cache: &Path, driver: impl Fn(u64) -> bool) -> Option<Slow> {
    if !present(root) {
        return None;
    }
    let (dir, kept) = (root.join(FOLDER), cache.join("pipelines"));
    let known = lists(&dir, cache).iter().any(|list| fs::metadata(list).is_ok_and(|is| is.len() > LIST_TAG.len() as u64));
    if !known {
        return Some(Slow::First);
    }
    let changed = |file: PathBuf| fs::metadata(file).ok()?.modified().ok();
    if compiled(&kept.join("pc").join("pipelines.list"), driver) < MOST {
        Some(Slow::Compiles)
    } else {
        // (An update writes the program anew, and every run writes down what it drew with.)
        let (program, played) = (changed(dir.join(LIBRARY))?, changed(kept.join("pc").join("drawn.bin"))?);
        (program > played).then_some(Slow::Version)
    }
}

/// How many pipelines are kept for the driver there is now.
fn compiled(list: &Path, driver: impl Fn(u64) -> bool) -> u64 {
    let mut head = [0; KEPT_HEAD];
    let Ok(mut file) = fs::File::open(list) else { return 0 };
    if file.read_exact(&mut head).is_err() || !head.starts_with(KEPT_TAG) {
        return 0;
    }
    let of = u64::from_le_bytes(head[24..32].try_into().expect("eight bytes"));
    if driver(of) { file.metadata().map_or(0, |is| is.len().saturating_sub(KEPT_HEAD as u64) / KEPT_LINE) } else { 0 }
}

/// Where pipelines are written down that the engine is known to create: by this release, by the compatibility layer and by the native program.
fn lists(dir: &Path, cache: &Path) -> [PathBuf; 3] {
    let kept = cache.join("pipelines");
    [dir.join(LIST), kept.join("created-pipelines.bin"), kept.join("pc").join("created.bin")]
}

/// What asks NVIDIA's driver to keep enough room for the title's shaders, if the release in `root` has the native program: the tool and what it is told.
pub fn driver_room(root: &Path) -> Option<(PathBuf, Vec<String>)> {
    let dir = root.join(FOLDER);
    present(root).then(|| (dir.join(TOOL), vec!["driver-room".into(), dir.join(PROGRAM).to_string_lossy().into_owned()]))
}

/// A file of the game as it is now, for a stamp. (Its length and time: reading gigabytes each time would take longer than the start.)
fn fact(text: &mut String, path: &Path) {
    let is = fs::metadata(path).ok();
    let time = is.as_ref().and_then(|m| m.modified().ok()?.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_millis());
    let _ = writeln!(text, "{} {} {time}", path.display(), is.map_or(0, |m| m.len()));
}

/// What `files` of ours hold. (An update writes all of them anew, with another time, also those that did not change.)
fn content(text: &mut String, mut files: Vec<PathBuf>) {
    files.sort();
    let mut sum = Sha256::new();
    for file in files {
        sum.update(file.file_name().unwrap_or_default().as_encoded_bytes());
        sum.update(Sha256::digest(fs::read(&file).unwrap_or_default()));
    }
    let _ = writeln!(text, "{:x}", sum.finalize());
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let there = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path());
    there.flat_map(|path| if path.is_dir() { files_in(&path) } else { vec![path] }).collect()
}

impl Native {
    pub fn find(config: &Config, root: &Path) -> Option<Native> {
        present(root).then(|| Native {
            dir: root.join(FOLDER),
            game: config.paths.game_dir.clone(),
            cache: config.paths.cache_dir.clone(),
            gpu: crate::hardware::detect().gpu.unwrap_or_default(),
        })
    }

    /// What `step` is made from, in words: with other words it is made again.
    fn made_from(&self, step: Step) -> String {
        let mut text = String::new();
        fact(&mut text, &self.game.join(GAME_EXE));
        match step {
            Step::Program => content(&mut text, vec![self.dir.join(TOOL)]),
            Step::Shaders => {
                fact(&mut text, &self.game.join("shaders.rpf"));
                content(&mut text, [vec![self.dir.join(PACKER)], files_in(&self.dir.join("shader-replace"))].concat());
                let _ = writeln!(text, "{}", self.gpu);
            }
        }
        text
    }

    /// The steps that are left. (What was broken off has no stamp.)
    pub fn missing(&self) -> Vec<Step> {
        let left = |step: &Step| {
            !self.dir.join(step.makes()).is_file()
                || fs::read_to_string(self.dir.join(step.stamp())).ok().as_deref() != Some(&*self.made_from(*step))
        };
        [Step::Program, Step::Shaders].into_iter().filter(left).collect()
    }

    /// The command for `step`; then [`Native::made`].
    pub fn make(&self, step: Step, base: &Command) -> Result<Command> {
        let stamp = self.dir.join(step.stamp());
        if stamp.exists() {
            fs::remove_file(&stamp).with_context(|| format!("Removing {}", stamp.display()))?;
        }
        Ok(match step {
            Step::Program => {
                let mut tool = self.from(base, TOOL);
                tool.arg("pc-program").arg(self.game.join(GAME_EXE)).arg(self.dir.join(PROGRAM));
                tool
            }
            Step::Shaders => {
                let mut tool = self.from(base, PACKER);
                tool.arg(&self.game).arg("--out").arg(&self.dir);
                if let Some(list) = self.pipelines()? {
                    tool.arg("--pipelines").arg(list);
                }
                tool
            }
        })
    }

    pub fn made(&self, step: Step) -> Result<()> {
        let _ = fs::remove_file(self.known());
        let file = self.dir.join(step.makes());
        ensure!(file.is_file(), "{} was not made", file.display());
        let stamp = self.dir.join(step.stamp());
        fs::write(&stamp, self.made_from(step)).with_context(|| format!("Writing {}", stamp.display()))
    }

    fn known(&self) -> PathBuf {
        self.dir.join("known.pipelines")
    }

    /// Every pipeline the engine is known to create, in one file: what this release knew, what the compatibility layer saw, and what this program saw.
    /// The shaders of some come only in pairs, so the pack is made with this list.
    fn pipelines(&self) -> Result<Option<PathBuf>> {
        let read: Vec<_> = lists(&self.dir, &self.cache).iter().filter_map(|list| fs::read(list).ok()).collect();
        let Some(all) = joined(&read) else { return Ok(None) };
        let file = self.known();
        fs::write(&file, all).with_context(|| format!("Writing {}", file.display()))?;
        Ok(Some(file))
    }

    /// The title, with the environment of `base`.
    pub fn title(&self, base: &Command) -> Result<Command> {
        self.runtime(base)?;
        Ok(self.from(base, PROGRAM))
    }

    /// Direct3D's own library has to be in a folder beside the program: there it is the same file as `neat.exe`'s, not a second copy.
    fn runtime(&self, base: &Command) -> Result<()> {
        let there = self.dir.join("D3D12").join(AGILITY);
        let root = base.get_current_dir().map(|dir| dir.join("D3D12").join(AGILITY)).filter(|file| file.is_file());
        let Some(ours) = root else {
            ensure!(there.is_file(), "Direct3D 12 Agility SDK is missing: install it on the Runtimes page");
            return Ok(());
        };
        if there.is_file() {
            if same_file::is_same_file(&ours, &there).unwrap_or(false) || fs::read(&ours).ok() == fs::read(&there).ok() {
                return Ok(());
            }
            fs::remove_file(&there).with_context(|| format!("Replacing {}", there.display()))?;
        }
        fs::create_dir_all(there.parent().unwrap_or(&self.dir))?;
        fs::hard_link(&ours, &there).or_else(|_| fs::copy(&ours, &there).map(drop)).with_context(|| format!("Installing {}", there.display()))
    }

    /// Another program of `native\` in place of that of `base`, with what the launcher sets for it.
    fn from(&self, base: &Command, name: &str) -> Command {
        let mut child = command(self.dir.join(name));
        child.current_dir(&self.dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (key, value) in base.get_envs() {
            match value {
                // (The compatibility layer's own hand-written shaders are not this program's: it has a folder beside it.)
                Some(value) if key != OsStr::new("LARP_SHADER_REPLACE") => child.env(key, value),
                _ => child.env_remove(key),
            };
        }
        child
    }
}

/// `lists` in one, each pipeline once. Nothing: there is none in them. (A record behind its length; the last may have been cut off.)
fn joined(lists: &[Vec<u8>]) -> Option<Vec<u8>> {
    let mut seen = HashSet::new();
    let mut all = LIST_TAG.to_vec();
    for list in lists {
        let mut rest = list.strip_prefix(LIST_TAG).unwrap_or_default();
        while let Some((len, behind)) = rest.split_first_chunk::<4>() {
            let Some((record, behind)) = behind.split_at_checked(u32::from_le_bytes(*len) as usize) else { break };
            if seen.insert(record) {
                all.extend_from_slice(len);
                all.extend_from_slice(record);
            }
            rest = behind;
        }
    }
    (!seen.is_empty()).then_some(all)
}

/// Why the title did not start, from what it said: the program's own words behind "the game cannot start".
pub fn why(said: &str) -> Option<String> {
    let line = said.lines().rev().find_map(|line| line.split_once("the game cannot start: "))?.1.trim();
    (!line.is_empty()).then(|| format!("The game cannot start: {line}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(root: &Path) -> Native {
        let (dir, game, cache) = (root.join(FOLDER), root.join("game"), root.join("cache"));
        for folder in [&dir, &game, &cache, &root.join("D3D12")] {
            fs::create_dir_all(folder).unwrap();
        }
        for name in [TOOL, LIBRARY, PACKER] {
            fs::write(dir.join(name), name).unwrap();
        }
        fs::write(game.join(GAME_EXE), "exe").unwrap();
        fs::write(game.join("shaders.rpf"), "shaders").unwrap();
        fs::write(root.join("D3D12").join(AGILITY), "core").unwrap();
        Native { dir, game, cache, gpu: "RTX".into() }
    }

    fn base(root: &Path) -> Command {
        let mut base = command(root.join("neat.exe"));
        base.current_dir(root).env("LARP_CACHE_DIR", "c").env("LARP_SHADER_REPLACE", "s").env_remove("LARP_VSYNC");
        base
    }

    fn list(records: &[&[u8]]) -> Vec<u8> {
        let record = |r: &&[u8]| [&(r.len() as u32).to_le_bytes(), *r].concat();
        [LIST_TAG.to_vec(), records.iter().flat_map(record).collect()].concat()
    }

    #[test]
    fn it_is_there_only_with_all_its_tools() {
        let temp = tempfile::tempdir().unwrap();
        assert!(!present(temp.path()) && driver_room(temp.path()).is_none());
        installed(temp.path());
        assert!(present(temp.path()));
        let (tool, args) = driver_room(temp.path()).unwrap();
        assert!(tool.ends_with("native/hustler.exe") && args[0] == "driver-room" && args[1].ends_with(PROGRAM), "the driver is asked about the program that plays");
        fs::remove_file(temp.path().join(FOLDER).join(LIBRARY)).unwrap();
        assert!(!present(temp.path()));
    }

    #[test]
    fn a_slow_start_is_told_from_what_the_last_run_left() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let slow = |driver| slow_start(root, &root.join("cache"), |of| of == driver);
        assert_eq!(slow(7), None, "without the native program");
        let native = installed(root);
        assert_eq!(slow(7), Some(Slow::First));
        let pc = native.cache.join("pipelines").join("pc");
        fs::create_dir_all(&pc).unwrap();
        fs::write(pc.join("created.bin"), LIST_TAG).unwrap();
        assert_eq!(slow(7), Some(Slow::First), "a list with nothing in it");
        // The first run: it wrote down what there is, and kept what it drew with.
        fs::write(pc.join("created.bin"), list(&[b"one"])).unwrap();
        assert_eq!(slow(7), Some(Slow::Compiles), "nothing is kept");
        let keep = |lines: u64| {
            let head = [KEPT_TAG, &[1; 16], &7u64.to_le_bytes(), &[0; 32]].concat();
            fs::write(pc.join("pipelines.list"), [head, vec![0; (lines * KEPT_LINE) as usize]].concat()).unwrap();
        };
        keep(3_000);
        fs::write(pc.join("drawn.bin"), "").unwrap();
        assert_eq!(slow(7), Some(Slow::Compiles));
        // Behind the step before play.
        keep(84_000);
        assert_eq!(slow(7), None);
        assert_eq!(slow(8), Some(Slow::Compiles), "another driver");
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        fs::File::options().write(true).open(native.dir.join(LIBRARY)).unwrap().set_modified(later).unwrap();
        assert_eq!(slow(7), Some(Slow::Version), "an update");
        fs::File::options().write(true).open(pc.join("drawn.bin")).unwrap().set_modified(later).unwrap();
        assert_eq!(slow(7), None, "and it was played");
    }

    #[test]
    fn each_step_is_done_once_until_something_it_is_made_from_changes() {
        let temp = tempfile::tempdir().unwrap();
        let mut native = installed(temp.path());
        assert_eq!(native.missing(), [Step::Program, Step::Shaders]);
        for step in [Step::Program, Step::Shaders] {
            native.make(step, &base(temp.path())).unwrap();
            assert!(native.made(step).is_err(), "nothing was made");
            fs::write(native.dir.join(step.makes()), "made").unwrap();
            native.made(step).unwrap();
        }
        assert_eq!(native.missing(), []);
        // Broken off: the old file is no longer taken for a whole one.
        native.make(Step::Shaders, &base(temp.path())).unwrap();
        assert_eq!(native.missing(), [Step::Shaders]);
        native.made(Step::Shaders).unwrap();
        // Another card, other tools, another game.
        native.gpu = "another".into();
        assert_eq!(native.missing(), [Step::Shaders]);
        native.gpu = "RTX".into();
        fs::write(native.dir.join(TOOL), TOOL).unwrap();
        assert_eq!(native.missing(), [], "an update that changed nothing");
        fs::write(native.dir.join(TOOL), "a new version").unwrap();
        assert_eq!(native.missing(), [Step::Program]);
        fs::write(native.game.join(GAME_EXE), "another build").unwrap();
        assert_eq!(native.missing(), [Step::Program, Step::Shaders]);
    }

    #[test]
    fn its_programs_get_the_launchers_settings_and_their_own_shaders() {
        let temp = tempfile::tempdir().unwrap();
        let native = installed(temp.path());
        let title = native.title(&base(temp.path())).unwrap();
        assert_eq!(title.get_program(), native.dir.join(PROGRAM));
        assert_eq!(title.get_current_dir(), Some(&*native.dir));
        let of = |name: &str| title.get_envs().find(|(key, _)| *key == OsStr::new(name)).map(|(_, value)| value);
        assert_eq!(of("LARP_CACHE_DIR"), Some(Some(OsStr::new("c"))));
        assert_eq!(of("LARP_SHADER_REPLACE"), Some(None));
        assert_eq!(of("LARP_VSYNC"), Some(None));
        // Direct3D's library is beside it, and follows the one the launcher installs.
        let core = native.dir.join("D3D12").join(AGILITY);
        assert_eq!(fs::read(&core).unwrap(), b"core");
        fs::remove_file(temp.path().join("D3D12").join(AGILITY)).unwrap();
        fs::write(temp.path().join("D3D12").join(AGILITY), "newer").unwrap();
        native.title(&base(temp.path())).unwrap();
        assert_eq!(fs::read(&core).unwrap(), b"newer");
    }

    #[test]
    fn the_shaders_are_made_with_every_known_pipeline_once() {
        assert_eq!(joined(&[]), None);
        assert_eq!(joined(&[b"something else".to_vec(), list(&[])]), None);
        let mut cut = list(&[b"b", b"cc"]);
        cut.extend([9, 0, 0, 0, 1]);
        assert_eq!(joined(&[list(&[b"a", b"b"]), cut]), Some(list(&[b"a", b"b", b"cc"])));

        let temp = tempfile::tempdir().unwrap();
        let native = installed(temp.path());
        let arguments = |c: &Command| c.get_args().map(OsStr::to_owned).collect::<Vec<_>>();
        assert!(!arguments(&native.make(Step::Shaders, &base(temp.path())).unwrap()).contains(&"--pipelines".into()));
        let kept = native.cache.join("pipelines").join("pc");
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("created.bin"), list(&[b"a"])).unwrap();
        let with = arguments(&native.make(Step::Shaders, &base(temp.path())).unwrap());
        assert_eq!(with[3..], ["--pipelines".into(), native.known().into_os_string()]);
        assert_eq!(fs::read(native.known()).unwrap(), list(&[b"a"]));
        fs::write(native.dir.join(PACK), "made").unwrap();
        native.made(Step::Shaders).unwrap();
        assert!(!native.known().exists());
    }

    #[test]
    fn the_program_says_why_it_does_not_start() {
        let said = "INFO x\n2026 ERROR hustler_pc::start: the game cannot start: the folder is full\nINFO y\n";
        assert_eq!(why(said).as_deref(), Some("The game cannot start: the folder is full"));
        assert_eq!(why("INFO everything is in place; the game begins"), None);
    }
}
