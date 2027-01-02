//! Virtual overlay packs (`LCP1` patches & `RPF9` raw archive members converted to `LCP1`),
//! script companion sound folders, and VISE package / bundled-runner helpers.
//!
//! Ported and adapted from Tequila v1.1.0 (`recompdev/tequila` `156812b6`,
//! `launcher/src-tauri/src/mods/library/extras.rs` and `library.rs`, by albiiced and recompdev, GPL-3.0-or-later).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::folder::{COMPAT, is_plain, name_of, same, set_aside};
use super::install::{self, Item};
use super::{lcp1, rpf9};

/// A script is not read beyond this.
const SCRIPT_LIMIT: u64 = 4 << 20;

/// One virtual overlay package stored under `<mods_dir>/compat/<id>/patches/*.patch`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayRow {
    pub id: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub files: usize,
    pub ranges: usize,
    pub size: u64,
    pub targets: Vec<String>,
    pub problem: Option<String>,
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn short_hash(text: &str) -> String {
    let digest = Sha256::digest(text.to_ascii_lowercase().as_bytes());
    let mut hex = String::with_capacity(16);
    for byte in &digest[..8] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// Safe folder/file name for `compat/<id>/patches/<name>` (matching Tequila `compat::safe_name`).
pub(super) fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && is_plain(name)
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// Derives a safe package ID under `compat/` that never collides with `.dll`/`.asi` names.
pub(super) fn package_id(raw: &str) -> String {
    let stem = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .strip_suffix(".zip")
        .or_else(|| raw.rsplit(['/', '\\']).next().unwrap_or(raw).strip_suffix(".patch"))
        .unwrap_or_else(|| raw.rsplit(['/', '\\']).next().unwrap_or(raw));
    let cleaned: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '-' || c == '.');
    let candidate = if trimmed.len() > 48 { &trimmed[..48] } else { trimmed };
    let taken = install::has_extension(candidate, &["asi", "dll"]);
    if safe_name(candidate) && !taken {
        candidate.to_owned()
    } else {
        format!("patch-{}", short_hash(raw))
    }
}

/// Lists all virtual overlay packages in `<mods_dir>/compat/<id>/patches/*.patch`.
pub(super) fn list(mods_dir: &Path) -> Result<Vec<OverlayRow>> {
    let compat = mods_dir.join(COMPAT);
    let entries = match fs::read_dir(&compat) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("Reading {}", compat.display())),
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();

    let mut rows = Vec::new();
    for dir in dirs {
        let patches_dir = dir.join("patches");
        let patch_entries = match fs::read_dir(&patches_dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        let mut patch_files: Vec<PathBuf> = patch_entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("patch")))
            .collect();
        patch_files.sort();
        if patch_files.is_empty() {
            continue;
        }
        let id = name_of(&dir);
        let enabled = !dir.join("disabled.txt").exists();
        let mut ranges_count = 0usize;
        let mut total_size = 0u64;
        let mut targets = BTreeSet::new();
        let mut problem = None;

        for patch_path in &patch_files {
            total_size = total_size.saturating_add(fs::metadata(patch_path).map_or(0, |m| m.len()));
            let mut data = Vec::new();
            let parsed = File::open(patch_path)
                .map_err(|e| e.to_string())
                .and_then(|file| {
                    file.take(lcp1::MAX_FILE + 1)
                        .read_to_end(&mut data)
                        .map_err(|e| e.to_string())?;
                    lcp1::parse(&data, sha256_bytes)
                });
            match parsed {
                Ok(ranges) => {
                    ranges_count += ranges.len();
                    for range in ranges {
                        targets.insert(range.file);
                    }
                }
                Err(why) => {
                    problem.get_or_insert_with(|| format!("{}: {why}", name_of(patch_path)));
                }
            }
        }
        rows.push(OverlayRow {
            id,
            path: dir,
            enabled,
            files: patch_files.len(),
            ranges: ranges_count,
            size: total_size,
            targets: targets.into_iter().collect(),
            problem,
        });
    }
    Ok(rows)
}

fn check_id(id: &str) -> Result<()> {
    ensure!(!id.contains(['/', '\\']) && safe_name(id), "{id} is not a valid overlay pack name");
    Ok(())
}

/// Enables or disables a virtual overlay pack via `compat/<id>/disabled.txt`.
pub(super) fn set_enabled(mods_dir: &Path, id: &str, enabled: bool) -> Result<()> {
    check_id(id)?;
    let dir = mods_dir.join(COMPAT).join(id);
    ensure!(dir.is_dir(), "There is no virtual overlay named {id}");
    let marker = dir.join("disabled.txt");
    if enabled {
        match fs::remove_file(&marker) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error).with_context(|| format!("Enabling {id}")),
        }
    } else {
        fs::write(&marker, b"").with_context(|| format!("Disabling {id}"))
    }
}

/// Removes a virtual overlay pack by moving `compat/<id>` safely into `removed/`.
pub(super) fn remove(mods_dir: &Path, id: &str) -> Result<()> {
    check_id(id)?;
    let dir = mods_dir.join(COMPAT).join(id);
    ensure!(dir.is_dir(), "There is no virtual overlay named {id}");
    set_aside(mods_dir, &dir)?;
    Ok(())
}

// ----------------------------------------------------------------- scripts --

pub(super) fn is_script(file: &str) -> bool {
    install::has_extension(file, &["lua", "luau"])
}

fn left_out_dir(dir: &str) -> bool {
    matches!(
        dir.to_ascii_lowercase().as_str(),
        "disabled" | "docs" | "tools" | "licenses" | "examples" | "optional" | "__macosx"
    )
}

fn extra_dir(dir: &str) -> bool {
    dir.eq_ignore_ascii_case("optional") || dir.eq_ignore_ascii_case("examples")
}

/// Folders of sounds beside a script which names them. The script goes to `scripts/` and takes them along, for it names them from there.
#[derive(Default)]
pub(super) struct Companions {
    /// The scripts that have one.
    scripts: BTreeSet<String>,
    /// Where each lies in the package, with `/` at its end, and its name.
    folders: BTreeMap<String, String>,
}

impl Companions {
    /// `extras`: the release has only optional parts, which are installed then.
    pub(super) fn find(items: &[Item], extras: bool) -> Result<Companions> {
        let loose = |rel: &str| {
            !rel.split('/').any(|dir| {
                (left_out_dir(dir) && !(extras && extra_dir(dir)))
                    || ["mods", "plugins", "scripts", "profiles"]
                        .iter()
                        .any(|known| same(dir, known))
            })
        };
        let sounds: Vec<_> = items
            .iter()
            .filter(|i| install::has_extension(&i.rel, &["wav", "ogg"]) && loose(&i.rel))
            .collect();
        let mut found = Companions::default();
        if sounds.is_empty() {
            return Ok(found);
        }
        for item in items.iter().filter(|i| is_script(&i.rel) && loose(&i.rel)) {
            let at = &item.rel[..item.rel.len() - install::file_part(&item.rel).len()];
            let mut text = Vec::new();
            File::open(&item.from)?.take(SCRIPT_LIMIT).read_to_end(&mut text)?;
            let text = String::from_utf8_lossy(&text);
            for sound in &sounds {
                let Some((folder, _)) = sound.rel.strip_prefix(at).and_then(|below| below.split_once('/')) else {
                    continue;
                };
                if text.contains(&format!("\"{folder}/")) || text.contains(&format!("'{folder}/")) {
                    found.folders.insert(format!("{at}{folder}/"), folder.to_owned());
                    found.scripts.insert(item.rel.clone());
                }
            }
        }
        Ok(found)
    }

    /// Where a script with sounds goes, or a file of their folder. Scripts in such a folder are routed like any other.
    pub(super) fn destination(&self, rel: &str) -> Option<String> {
        if self.scripts.contains(rel) {
            return Some(format!("scripts/{}", install::file_part(rel)));
        }
        if is_script(rel) {
            return None;
        }
        self.folders
            .iter()
            .find_map(|(at, folder)| Some(format!("scripts/{folder}/{}", rel.strip_prefix(at)?)))
    }
}

/// Detects VISE package roots (`.../packages/<id>/vise.mod.json`) in a file list and returns
/// the `packages/<id>/...` destination for files inside such packages.
pub(super) fn vise_package_roots(items: &[Item]) -> Vec<(String, String)> {
    let mut roots = BTreeMap::new();
    for item in items {
        let parts: Vec<&str> = item.rel.split('/').collect();
        for (i, part) in parts.iter().enumerate() {
            if same(part, "packages")
                && i + 2 < parts.len()
                && same(parts[i + 2], "vise.mod.json")
                && i + 3 == parts.len()
            {
                let prefix = format!("{}/", parts[..=i + 1].join("/"));
                let dest = format!("packages/{}/", parts[i + 1]);
                roots.insert(prefix, dest);
            }
        }
    }
    roots.into_iter().collect()
}

/// Known VISE Runner core files that mods sometimes bundle; skipped when VISE Runner is already installed.
const VISE_RUNNER_FILES: &[&str] = &[
    "vise_core.dll",
    "vise-luau.asi",
    "vise_luau.asi",
    "scripts/lib/debug_draw.luau",
];

/// Whether VISE Runner (`vise_core.dll`) is already installed in `<native_dir>` or `<root>`.
pub(super) fn vise_installed(mods_dir: &Path) -> bool {
    let native = mods_dir.parent();
    let root = native.and_then(Path::parent);
    [Some(mods_dir), native, root]
        .into_iter()
        .flatten()
        .any(|dir| dir.join("vise_core.dll").is_file())
}

/// Whether `rel` matches a bundled VISE Runner file.
pub(super) fn is_bundled_vise_file(rel: &str) -> bool {
    let norm = rel.replace('\\', "/").to_ascii_lowercase();
    let file = install::file_part(&norm);
    VISE_RUNNER_FILES.iter().any(|known| norm == *known || norm.ends_with(&format!("/{known}")) || file == *known)
}

// ----------------------------------------------------------------- patches --

#[derive(Default)]
pub(super) struct Patches {
    /// Each patch's path in the package, and the file.
    pub(super) staged: Vec<(String, PathBuf)>,
    /// Raw archive members, converted once all files are seen.
    members: Vec<(String, PathBuf)>,
    /// Patches and members that are not applied, with the reason.
    refused: Vec<String>,
    /// The patches taken as they are.
    handed: usize,
    /// What became of the raw members.
    converted: Vec<String>,
}

impl Patches {
    /// Whether this is an `LCP1` patch or a raw archive member, which is then staged or refused. Any other file is routed as usual.
    pub(super) fn take(&mut self, item: &Item) -> Result<bool> {
        if rpf9::is_member(&item.rel) {
            self.members.push((item.rel.clone(), item.from.clone()));
            return Ok(true);
        }
        if !install::has_extension(&item.rel, &["patch"]) {
            return Ok(false);
        }
        let mut data = Vec::new();
        File::open(&item.from)?.take(lcp1::MAX_FILE + 1).read_to_end(&mut data)?;
        let file = install::file_part(&item.rel);
        if !data.starts_with(lcp1::MAGIC) {
            self.refused.push(format!("{file} (not an LCP1 patch)"));
            return Ok(false);
        }
        match lcp1::parse(&data, sha256_bytes) {
            Ok(_) => {
                self.staged.push((item.rel.clone(), item.from.clone()));
                self.handed += 1;
            }
            Err(why) => self.refused.push(format!("{file} ({why})")),
        }
        Ok(true)
    }

    /// The raw members as `LCP1` patches of the game's archives, written under a folder that is added to `temps`.
    pub(super) fn convert(&mut self, game: Option<&Path>, temps: &mut Vec<tempfile::TempDir>) -> Result<()> {
        if self.members.is_empty() {
            return Ok(());
        }
        let Some(game) = game.filter(|g| g.is_dir()) else {
            self.refused.push(format!(
                "{} raw archive entries (set the game folder in Settings, then import this package again)",
                self.members.len()
            ));
            return Ok(());
        };
        let (done, refused) = rpf9::convert(game, &self.members);
        self.refused.extend(refused);
        let dir = tempfile::tempdir()?;
        for one in done {
            if one.ranges == 0 {
                self.converted.push(format!(
                    "{} already holds the {} raw entries of this package.",
                    one.archive, one.members
                ));
                continue;
            }
            let name = format!("{}.entries.patch", one.archive.trim_end_matches(".rpf"));
            let path = dir.path().join(&name);
            fs::write(&path, &one.patch)?;
            self.converted.push(format!(
                "Converted {} raw entries of {} into a Native virtual overlay of {} chunk(s). The game file is not changed.",
                one.members, one.archive, one.ranges
            ));
            self.staged.push((name, path));
        }
        temps.push(dir);
        Ok(())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.staged.is_empty()
    }

    /// The reasons, for the refusal of a package that has nothing else.
    pub(super) fn why_not(&self) -> String {
        if self.refused.is_empty() {
            String::new()
        } else {
            format!(". Not applied: {}", self.refused.join(", "))
        }
    }

    /// Destination paths relative to `mods_dir`: `compat/<id>/patches/<name>.patch`.
    pub(super) fn destinations(&self, id: &str) -> Vec<(String, PathBuf)> {
        let folder = package_id(id);
        let mut names = BTreeSet::new();
        self.staged
            .iter()
            .map(|(rel, from)| {
                let file = install::file_part(rel);
                let mut name = if safe_name(file) {
                    file.to_owned()
                } else {
                    format!("{}.patch", short_hash(file))
                };
                if !names.insert(name.to_ascii_lowercase()) {
                    // (Such as one for each game version: Native takes the one that fits.)
                    name = format!("{}.patch", short_hash(rel));
                    names.insert(name.to_ascii_lowercase());
                }
                (format!("{COMPAT}/{folder}/patches/{name}"), from.clone())
            })
            .collect()
    }

    /// What the player should know about patches and about the steps of an installer of the package's own.
    pub(super) fn note(&self, items: &[Item]) -> Option<String> {
        let mut note = Vec::new();
        if self.handed > 0 {
            note.push(format!(
                "Staged {} LCP1 patch file(s) as a Native virtual overlay. Game files are not changed, and Native skips a patch that does not match them.",
                self.handed
            ));
        }
        note.extend(self.converted.iter().cloned());
        if !self.refused.is_empty() {
            note.push(format!("Not applied: {}.", self.refused.join(", ")));
        }
        if items.iter().any(|i| install::has_extension(&i.rel, &["exe", "cmd", "bat", "ps1"])) && !note.is_empty() {
            note.push("NEAT does not run the package's own installer scripts or patchers (.cmd, .ps1, .exe).".into());
        }
        (!note.is_empty()).then(|| note.join(" "))
    }
}

/// Validates a standalone `.patch` file.
pub(super) fn validate_standalone_patch(path: &Path) -> Result<()> {
    let mut data = Vec::new();
    File::open(path)?.take(lcp1::MAX_FILE + 1).read_to_end(&mut data)?;
    if !data.starts_with(lcp1::MAGIC) {
        bail!("{} is not an LCP1 patch file", name_of(path));
    }
    lcp1::parse(&data, sha256_bytes)
        .map(|_| ())
        .map_err(|why| anyhow::anyhow!("{} is not a valid LCP1 patch ({why})", name_of(path)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::install::install_for;
    use crate::mods::pe::sample;

    fn put(base: &Path, rel: &str, data: &[u8]) -> Result<()> {
        let path = base.join(rel);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, data)?;
        Ok(())
    }

    fn make_patch(file: &str, offset: u64, new: &[u8]) -> Vec<u8> {
        let mut data = lcp1::MAGIC.to_vec();
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&(file.len() as u16).to_le_bytes());
        data.extend_from_slice(file.as_bytes());
        data.extend_from_slice(&offset.to_le_bytes());
        data.extend_from_slice(&(new.len() as u32).to_le_bytes());
        data.extend_from_slice(&[0; 32]);
        data.extend_from_slice(&Sha256::digest(new));
        data.extend_from_slice(new);
        data
    }

    #[test]
    fn a_patch_pack_stages_lists_toggles_and_removes_cleanly() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mods = dir.path().join("native/mods");
        let src = dir.path().join("in/pack");
        put(&src, "Extra/models.patch", &make_patch("levels.rpf", 64, b"new"))?;

        let out = install_for(&mods, &[src], false, None)?;
        assert!(out.conflicts.is_empty());
        assert!(out.notes.iter().any(|n| n.contains("Staged 1 LCP1 patch")), "{:?}", out.notes);
        assert!(!out.notes.iter().any(|n| n.contains("does not run")), "{:?}", out.notes);

        let rows = list(&mods)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "pack");
        assert!(rows[0].enabled);
        assert_eq!(rows[0].files, 1);
        assert_eq!(rows[0].ranges, 1);
        assert_eq!(rows[0].targets, ["levels.rpf"]);
        assert!(rows[0].problem.is_none());

        set_enabled(&mods, "pack", false)?;
        assert!(!list(&mods)?[0].enabled);
        assert!(mods.join("compat/pack/disabled.txt").is_file());

        set_enabled(&mods, "pack", true)?;
        assert!(list(&mods)?[0].enabled);
        assert!(!mods.join("compat/pack/disabled.txt").exists());

        remove(&mods, "pack")?;
        assert!(list(&mods)?.is_empty());
        assert!(mods.join("removed/pack/patches/models.patch").is_file());
        Ok(())
    }

    #[test]
    fn standalone_patch_file_can_be_installed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mods = dir.path().join("native/mods");
        let patch_path = dir.path().join("in/roads.patch");
        put(&dir.path().join("in"), "roads.patch", &make_patch("roads.rpf", 16, b"abcd"))?;

        let out = install_for(&mods, &[patch_path], false, None)?;
        assert!(out.conflicts.is_empty());
        let rows = list(&mods)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "roads");
        assert_eq!(rows[0].targets, ["roads.rpf"]);
        Ok(())
    }

    #[test]
    fn damaged_and_foreign_patches_report_not_applied() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mods = dir.path().join("native/mods");
        let src = dir.path().join("in/pack");
        let mut damaged = make_patch("levels.rpf", 64, b"new");
        *damaged.last_mut().unwrap() ^= 1;
        put(&src, "a.luau", b"-- script")?;
        put(&src, "damaged.patch", &damaged)?;
        put(&src, "source.patch", b"--- a\n+++ b\n")?;

        let out = install_for(&mods, &[src], false, None)?;
        assert!(out.notes.iter().any(|n| n.contains("Not applied: damaged.patch")), "{:?}", out.notes);
        assert!(out.notes.iter().any(|n| n.contains("source.patch (not an LCP1 patch)")), "{:?}", out.notes);
        assert!(dir.path().join("native/scripts/a.luau").is_file());
        Ok(())
    }

    #[test]
    fn installers_warn_with_patches_and_raw_members_need_game_folder() -> Result<()> {
        for extra in ["Patcher/tool.exe", "setup.ps1", "INSTALL.cmd"] {
            let dir = tempfile::tempdir()?;
            let mods = dir.path().join("native/mods");
            let src = dir.path().join("in/pack");
            put(&src, "Extra/a.luau", b"-- script")?;
            put(&src, "Extra/a.patch", &make_patch("levels.rpf", 64, b"new"))?;
            put(&src, extra, b"x")?;
            let out = install_for(&mods, &[src], false, None)?;
            assert!(
                out.notes.iter().any(|n| n.contains("NEAT does not run the package's own installer")),
                "{extra}: {:?}",
                out.notes
            );
            assert!(!mods.join(extra).exists());
        }

        let dir = tempfile::tempdir()?;
        let mods = dir.path().join("native/mods");
        let src = dir.path().join("in/pack");
        put(&src, "a.luau", b"-- script")?;
        put(&src, "Data/clips/hash_19dc9ca93065a31a", b"x")?;
        let out = install_for(&mods, std::slice::from_ref(&src), false, None)?;
        assert!(out.notes.iter().any(|n| n.contains("set the game folder")), "{:?}", out.notes);
        assert!(!mods.join("Data/clips/hash_19dc9ca93065a31a").exists());

        let game = dir.path().join("game");
        fs::create_dir_all(&game)?;
        let out2 = install_for(&mods, &[src], true, Some(&game))?;
        assert!(out2.notes.iter().any(|n| n.contains("is not in the game folder")), "{:?}", out2.notes);
        Ok(())
    }

    #[test]
    fn companion_sound_folders_go_with_script_to_scripts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mods = dir.path().join("native/mods");
        let src = dir.path().join("in/pack");
        put(
            &src,
            "Release/Extra/move.luau",
            b"play('clips/' .. name) vise.audio.play_at(\"sounds/\" .. file)",
        )?;
        put(&src, "Release/Extra/sounds/fire.wav", b"a")?;
        put(&src, "Release/Extra/sounds/deep/loop.ogg", b"b")?;
        put(&src, "Release/Extra/clips/x.ogg", b"c")?;
        put(&src, "Release/Extra/unnamed/y.wav", b"d")?;

        install_for(&mods, &[src], false, None)?;
        assert!(dir.path().join("native/scripts/move.luau").is_file());
        assert!(dir.path().join("native/scripts/sounds/fire.wav").is_file());
        assert!(dir.path().join("native/scripts/sounds/deep/loop.ogg").is_file());
        assert!(dir.path().join("native/scripts/clips/x.ogg").is_file());
        assert!(!dir.path().join("native/scripts/unnamed/y.wav").exists());
        Ok(())
    }

    #[test]
    fn vise_package_layout_stays_intact() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mods = dir.path().join("native/mods");
        let src = dir.path().join("in/atm");
        put(&src, "Release/packages/atm_mod/vise.mod.json", b"{}")?;
        put(&src, "Release/packages/atm_mod/plugins/atm-mod.asi", &sample::dll(&[]))?;
        put(&src, "Release/packages/atm_mod/scripts/main.luau", b"return 1")?;

        install_for(&mods, &[src], false, None)?;
        assert!(dir.path().join("native/packages/atm_mod/vise.mod.json").is_file());
        assert!(dir.path().join("native/packages/atm_mod/plugins/atm-mod.asi").is_file());
        assert!(dir.path().join("native/packages/atm_mod/scripts/main.luau").is_file());
        assert!(!mods.join("atm-mod.asi").exists());
        Ok(())
    }

    #[test]
    fn bundled_vise_runner_files_skipped_when_vise_installed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mods = dir.path().join("native/mods");
        put(dir.path(), "native/vise_core.dll", &sample::dll(&[]))?;
        let src = dir.path().join("in/swing");
        put(&src, "scripts/web_swing.luau", b"return 1")?;
        put(&src, "scripts/lib/debug_draw.luau", b"bundled")?;
        put(&src, "vise_core.dll", &sample::dll(&[]))?;

        let out = install_for(&mods, &[src], false, None)?;
        assert!(dir.path().join("native/scripts/web_swing.luau").is_file());
        assert!(!dir.path().join("native/scripts/lib/debug_draw.luau").exists());
        assert!(!mods.join("vise_core.dll").exists());
        assert!(out.notes.iter().any(|n| n.contains("bundled VISE Runner")), "{:?}", out.notes);
        Ok(())
    }
}
