//! Installs mods from files, folders and .zip archives into the mods folder, and takes a mod's own files away with it.
//!
//! Everything is checked before anything is written. Files are only read and copied: nothing of a mod is loaded or run.
//!
//! From Tequila 0.7.2 (`launcher/src-tauri/src/mods/install.rs`, recompdev and contributors), whose limits, rules for paths, skipped installers and
//! undoing are adapted from larp-more-better v0.8.1. Both GPL-3.0-or-later.
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use tempfile::TempDir;
use zip::ZipArchive;

use super::{
    folder::{self, DISABLED, ORDER, REMOVED, is_plain, kind, name_of, same, set_aside},
    pe,
};

#[derive(Clone, Copy)]
struct Limits {
    files: usize,
    bytes: u64,
}

const LIMITS: Limits = Limits { files: 4000, bytes: 2 << 30 };

const SETTINGS: &[&str] = &["ini", "json", "toml", "cfg", "txt"];
const PROGRAMS: &[&str] = &["exe", "bat", "cmd", "com", "scr", "msi", "ps1", "vbs", "js", "reg", "lnk"];
const DOCUMENTS: &[&str] = &["md", "pdf", "url", "html", "htm", "rtf"];
const DOCUMENT_NAMES: &[&str] = &["readme", "read me", "license", "licence", "changelog", "credits"];

/// What an install did, or with `conflicts` what it would replace.
#[derive(Debug, Default)]
pub struct Outcome {
    pub installed: Vec<String>,
    /// Not empty: nothing was installed, for these are there already.
    pub conflicts: Vec<String>,
    pub notes: Vec<String>,
}

/// A file to copy; `rel` is its place in the mods folder, with `/` between folders.
#[derive(Clone, Debug)]
struct Item {
    from: PathBuf,
    rel: String,
}

#[derive(Default)]
struct Plan {
    mods: Vec<Item>,
    files: Vec<Item>,
    notes: Vec<String>,
}

pub fn install(dir: &Path, sources: &[PathBuf], overwrite: bool) -> Result<Outcome> {
    install_within(dir, sources, overwrite, LIMITS)
}

fn install_within(dir: &Path, sources: &[PathBuf], overwrite: bool, limits: Limits) -> Result<Outcome> {
    ensure!(!sources.is_empty(), "Nothing was selected");
    // (What was unpacked stays until it is copied.)
    let mut unpacked = Vec::new();
    let plan = plan(dir, sources, limits, &mut unpacked)?;

    let mut outcome = Outcome { notes: plan.notes, ..Outcome::default() };
    let there = folder::list(dir)?;
    outcome.conflicts.extend(plan.mods.iter().filter_map(|item| there.iter().find(|old| same(&old.name, &item.rel))).map(|old| old.name.clone()));
    // (A mod's settings stay as the player has them. Settings chosen by themselves are meant to replace the old ones.)
    let keeps_settings = !plan.mods.is_empty();
    let mut copies = Vec::new();
    for item in plan.files {
        let target = target(dir, &item.rel)?;
        if target.symlink_metadata().is_err() {
            copies.push((item, target, false));
        } else if !target.is_file() {
            bail!("{} is a folder in the mods folder already", item.rel);
        } else if same_content(&item.from, &target)? {
            continue;
        } else if keeps_settings && ends(&item.rel, SETTINGS) {
            outcome.notes.push(format!("Kept your existing {}.", item.rel));
        } else {
            outcome.conflicts.push(item.rel.clone());
            copies.push((item, target, true));
        }
    }
    if !outcome.conflicts.is_empty() && !overwrite {
        outcome.notes.clear();
        return Ok(outcome);
    }
    outcome.conflicts.clear();

    fs::create_dir_all(dir).context("Creating the mods folder")?;
    let mut undo = Undo::default();
    for (item, target, replaces) in &copies {
        copy(dir, item, target, *replaces, &mut undo).with_context(|| format!("Copying {}", item.rel))?;
    }
    for item in &plan.mods {
        if let Err(error) = folder::add(dir, &item.from) {
            if !outcome.installed.is_empty() {
                // (Those that are in place need their files.)
                undo.keep();
                bail!("{} could not be installed: {error:#}. Installed before it: {}", item.rel, outcome.installed.join(", "));
            }
            return Err(error).with_context(|| format!("Installing {}", item.rel));
        }
        outcome.installed.push(item.rel.clone());
    }
    undo.keep();
    if plan.mods.is_empty() {
        outcome.installed = copies.into_iter().map(|(item, ..)| item.rel).collect();
    }
    Ok(outcome)
}

/// Takes a mod out, and its settings (`Name.ini` and such) and its folder (`Name\`) with it, unless another mod goes by the same name.
pub fn remove(dir: &Path, name: &str) -> Result<()> {
    folder::remove(dir, name)?;
    if folder::list(dir)?.iter().any(|other| same(stem(&other.name), stem(name))) {
        return Ok(());
    }
    for entry in fs::read_dir(dir)?.flatten() {
        let (own, is) = (name_of(&entry.path()), entry.file_type()?);
        let belongs = if is.is_dir() { same(&own, stem(name)) } else { is.is_file() && same(stem(&own), stem(name)) && ends(&own, SETTINGS) };
        if belongs && !is_ours(&own) {
            set_aside(dir, &entry.path()).with_context(|| format!("{name} was removed, but {own} could not be moved"))?;
        }
    }
    Ok(())
}

fn plan(dir: &Path, sources: &[PathBuf], limits: Limits, unpacked: &mut Vec<TempDir>) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut left = limits;
    let mut loose = Vec::new();
    let mut without_mods = Vec::new();
    for source in sources {
        let name = name_of(source);
        let is = source.symlink_metadata().with_context(|| format!("{name} could not be read"))?;
        ensure!(!is.file_type().is_symlink(), "{name} is a link; choose the file it leads to");
        check_source(dir, source, &name)?;
        if is.is_dir() {
            let files = walk(source, &name, &mut left)?;
            if files.iter().any(|item| kind(&item.from).is_some()) {
                package(&name, files, &mut plan)?;
            } else {
                without_mods.push((name, files));
            }
        } else if ends(&name, &["zip"]) {
            let folder = unzip(source, &name, &mut left)?;
            let files = walk(folder.path(), &name, &mut limits.clone())?;
            unpacked.push(folder);
            package(&name, files, &mut plan)?;
        } else {
            ensure!(!ends(&name, &["7z", "rar", "tar", "gz"]), "{name}: only .zip archives can be opened. Extract it first, then add the folder");
            ensure!(kind(source).is_some() || ends(&name, SETTINGS), "{name} is not a mod. Choose a .dll, .asi or .zip file, or a folder");
            spend(&mut left, is.len(), &name)?;
            safe_path(&name).with_context(|| format!("{name} cannot be installed"))?;
            loose.push(Item { from: source.clone(), rel: name });
        }
    }

    // Files and folders chosen together are one mod: VIrage.asi, VIrage.ini and the folder VIrage.
    if loose.iter().any(|item| kind(&item.from).is_some()) {
        plan.notes.extend(loose.iter().filter(|item| kind(&item.from).is_some()).filter_map(|item| left_behind(item, &loose)));
        for (folder, files) in without_mods {
            safe_path(&folder).with_context(|| format!("{folder} cannot be installed"))?;
            loose.extend(files.into_iter().map(|item| Item { rel: format!("{folder}/{}", item.rel), ..item }));
        }
        package("The selection", loose, &mut plan)?;
    } else {
        if let Some((folder, _)) = without_mods.first() {
            bail!("{folder} holds no mod (.dll or .asi file)");
        }
        let there = folder::list(dir)?;
        for item in loose {
            let mut names = plan.mods.iter().map(|own| &*own.rel).chain(there.iter().map(|old| &*old.name));
            let belongs = names.any(|name| same(stem(name), stem(&item.rel))) && !is_ours(&item.rel);
            ensure!(belongs, "{} does not belong to an installed mod. Add it together with its mod", item.rel);
            plan.files.push(item);
        }
    }

    let mut seen = HashSet::new();
    for item in plan.mods.iter().chain(&plan.files) {
        ensure!(seen.insert(item.rel.to_lowercase()), "{} is in the selection twice", item.rel);
    }
    Ok(plan)
}

/// Sorts the files of one archive, folder or selection into mods and what they need, from the folder on that holds the mods.
fn package(name: &str, files: Vec<Item>, plan: &mut Plan) -> Result<()> {
    let mut good = Vec::new();
    let mut refused = Vec::new();
    for (index, item) in files.iter().enumerate().filter(|(_, item)| kind(&item.from).is_some()) {
        let file = file_part(&item.rel);
        let why = if is_programs_own(file) {
            "belongs to the game's program and is no mod"
        } else {
            match pe::inspect(&item.from).with_context(|| format!("{file} could not be read"))? {
                Ok(_) => {
                    good.push(index);
                    continue;
                }
                Err(pe::Fault::Not64Bit) => "is not a 64-bit mod",
                Err(pe::Fault::NotDll) => "is a program, not a mod",
                Err(pe::Fault::Broken) => "is damaged or not a mod",
            }
        };
        refused.push((index, format!("{file} {why}")));
    }
    let depth = |rel: &str| rel.matches('/').count();
    let Some(top) = good.iter().map(|&index| depth(&files[index].rel)).min() else {
        let why = refused.into_iter().next().map_or_else(|| format!("{name} holds no mod (.dll or .asi file)"), |(_, why)| why);
        bail!("{why}");
    };
    let mut roots: Vec<&str> = good.iter().map(|&index| &*files[index].rel).filter(|rel| depth(rel) == top).map(folder_part).collect();
    roots.sort_unstable_by_key(|root| root.to_lowercase());
    roots.dedup_by(|a, b| same(a, b));
    ensure!(roots.len() == 1, "{name} holds mods in several folders ({}). Extract it and add the one you want", roots.join(", "));
    let root = roots[0];

    let (mut programs, mut nested) = (0, 0);
    for (index, item) in files.iter().enumerate() {
        let Some(rel) = below(&item.rel, root) else { continue };
        if let Some((_, why)) = refused.iter().find(|(at, _)| *at == index) {
            plan.notes.push(format!("Skipped: {why}."));
            continue;
        }
        let (file, is_mod) = (file_part(rel), kind(&item.from).is_some());
        let item = Item { from: item.from.clone(), rel: rel.to_owned() };
        if is_mod && !rel.contains('/') {
            plan.mods.push(item);
        } else if ends(file, PROGRAMS) {
            programs += 1;
        } else if is_document(file) || is_clutter(rel) {
            // (The mod does without.)
        } else if is_ours(rel.split('/').next().unwrap_or_default()) {
            plan.notes.push(format!("Skipped {rel}: the launcher uses that name itself."));
        } else {
            nested += usize::from(is_mod);
            plan.files.push(item);
        }
    }
    if programs > 0 {
        plan.notes.push(format!("{name}: programs and scripts were skipped ({programs}). Only mod files are installed."));
    }
    if nested > 0 {
        plan.notes.push(format!("{name}: DLL or ASI files in subfolders were copied ({nested}), but only the mod itself can load them."));
    }
    Ok(())
}

/// That `Name.ini` lies beside a chosen `Name.asi` and was not chosen.
fn left_behind(item: &Item, chosen: &[Item]) -> Option<String> {
    let settings = item.from.with_extension("ini");
    let name = name_of(&settings);
    let forgotten = settings.is_file() && !chosen.iter().any(|other| same(&other.rel, &name));
    forgotten.then(|| format!("{name} is beside {} but was not selected. Add it too if the mod needs it.", item.rel))
}

/// Nothing is installed from the mods folder into itself.
fn check_source(dir: &Path, source: &Path, name: &str) -> Result<()> {
    let source = fs::canonicalize(source).with_context(|| format!("{name} could not be read"))?;
    if let Ok(dir) = fs::canonicalize(dir) {
        ensure!(!source.starts_with(&dir), "{name} is in the mods folder already");
        ensure!(!dir.starts_with(&source), "{name} contains the mods folder");
    }
    Ok(())
}

/// Every file in `folder`. Links are not followed.
fn walk(folder: &Path, name: &str, left: &mut Limits) -> Result<Vec<Item>> {
    let mut found = Vec::new();
    let mut open = vec![(folder.to_owned(), String::new())];
    while let Some((folder, prefix)) = open.pop() {
        for entry in fs::read_dir(&folder).with_context(|| format!("{name} could not be read"))? {
            let entry = entry?;
            let own = entry.file_name().into_string().ok().with_context(|| format!("{name} holds a file name that cannot be read"))?;
            let rel = format!("{prefix}{own}");
            let is = entry.file_type()?;
            ensure!(!is.is_symlink(), "{name} holds a link ({rel})");
            safe_path(&rel).with_context(|| format!("{name} cannot be installed"))?;
            if is.is_dir() {
                spend(left, 0, name)?;
                open.push((entry.path(), format!("{rel}/")));
            } else {
                spend(left, entry.metadata()?.len(), name)?;
                found.push(Item { from: entry.path(), rel });
            }
        }
    }
    found.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(found)
}

fn spend(left: &mut Limits, bytes: u64, name: &str) -> Result<()> {
    ensure!(left.files > 0, "{name} holds too many files to be a mod");
    ensure!(left.bytes >= bytes, "{name} is too large to be a mod");
    left.files -= 1;
    left.bytes -= bytes;
    Ok(())
}

/// Unpacks an archive into a new temporary folder. All that is in it is checked before the first file is written.
fn unzip(source: &Path, name: &str, left: &mut Limits) -> Result<TempDir> {
    let not_opened = || format!("{name} could not be opened. It may be damaged");
    let mut archive = ZipArchive::new(File::open(source).with_context(not_opened)?).with_context(not_opened)?;
    ensure!(archive.len() <= left.files, "{name} holds too many files to be a mod");
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).with_context(not_opened)?;
        let raw = entry.name().with_context(not_opened)?.into_owned();
        ensure!(!entry.encrypted(), "{name} has a password. Extract it first");
        ensure!(!entry.is_symlink(), "{name} is not safe to install: it holds a link ({raw})");
        let is_dir = entry.is_dir() || raw.ends_with(['/', '\\']);
        let rel = safe_path(raw.strip_suffix(['/', '\\']).unwrap_or(&raw)).with_context(|| format!("{name} is not safe to install"))?;
        spend(left, if is_dir { 0 } else { entry.size() }, name)?;
        ensure!(seen.insert(rel.to_lowercase()), "{name} is not safe to install: {rel} is in it twice");
        if !is_dir {
            entries.push((index, rel, entry.size()));
        }
    }

    let folder = tempfile::Builder::new().prefix("neat-mod-").tempdir().context("Creating a temporary folder")?;
    for (index, rel, size) in entries {
        let target = folder.path().join(&rel);
        let unpacking = || format!("Unpacking {rel}");
        fs::create_dir_all(target.parent().unwrap_or(folder.path())).with_context(unpacking)?;
        let entry = archive.by_index(index).with_context(not_opened)?;
        let mut file = File::create_new(&target).with_context(unpacking)?;
        // (Never more than it said, whatever it holds.)
        let written = io::copy(&mut entry.take(size.saturating_add(1)), &mut file).with_context(unpacking)?;
        ensure!(written == size, "{name} is damaged: {rel} has the wrong size");
    }
    Ok(folder)
}

/// A path that stays inside its folder on Windows, with `/` between folders.
fn safe_path(raw: &str) -> Result<String> {
    let parts: Vec<&str> = raw.split(['/', '\\']).collect();
    ensure!(parts.iter().all(|part| is_plain(part)), "\"{}\" is not an allowed file name", raw.escape_debug());
    Ok(parts.join("/"))
}

/// The place of `rel` in the mods folder, unless a link is on the way there.
fn target(dir: &Path, rel: &str) -> Result<PathBuf> {
    let mut path = dir.to_owned();
    for part in rel.split('/') {
        path.push(part);
        let link = path.symlink_metadata().is_ok_and(|is| is.file_type().is_symlink());
        ensure!(!link, "{} is a link, and nothing is written through links", path.display());
    }
    Ok(path)
}

fn copy(dir: &Path, item: &Item, target: &Path, replaces: bool, undo: &mut Undo) -> Result<()> {
    let parent = target.parent().context("No folder to copy into")?;
    let missing: Vec<_> = parent.ancestors().take_while(|folder| folder.symlink_metadata().is_err()).map(Path::to_owned).collect();
    for folder in missing.into_iter().rev() {
        fs::create_dir(&folder)?;
        undo.steps.push(Step::Folder(folder));
    }
    // (First under another name: if it breaks off, all is as it was.)
    let part = parent.join(format!("{}.part", name_of(target)));
    ensure!(part.symlink_metadata().is_err(), "{} is in the way; delete it and try again", part.display());
    undo.steps.push(Step::File(part.clone()));
    fs::copy(&item.from, &part)?;
    if replaces {
        undo.steps.push(Step::Moved(target.to_owned(), set_aside(dir, target)?));
    }
    fs::rename(&part, target)?;
    undo.steps.push(Step::File(target.to_owned()));
    Ok(())
}

enum Step {
    File(PathBuf),
    Folder(PathBuf),
    /// Where a replaced file was, and where it is now.
    Moved(PathBuf, PathBuf),
}

/// Takes back an install that breaks off, unless it is told to keep it.
#[derive(Default)]
struct Undo {
    steps: Vec<Step>,
}

impl Undo {
    fn keep(&mut self) {
        self.steps.clear();
    }
}

impl Drop for Undo {
    fn drop(&mut self) {
        for step in self.steps.drain(..).rev() {
            let _ = match step {
                Step::File(path) => fs::remove_file(path),
                // (Only if it is empty.)
                Step::Folder(path) => fs::remove_dir(path),
                Step::Moved(from, to) => fs::rename(to, from),
            };
        }
    }
}

fn same_content(a: &Path, b: &Path) -> Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut left, mut right) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let read = a.read(&mut left)?;
        if read == 0 {
            return Ok(true);
        }
        if b.read_exact(&mut right[..read]).is_err() || left[..read] != right[..read] {
            return Ok(false);
        }
    }
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn file_part(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn folder_part(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// `rel` as seen from `root`; none if it is not in there.
fn below<'a>(rel: &'a str, root: &str) -> Option<&'a str> {
    if root.is_empty() {
        return Some(rel);
    }
    let (head, rest) = rel.split_at_checked(root.len())?;
    same(head, root).then(|| rest.strip_prefix('/')).flatten()
}

fn ends(name: &str, with: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(_, own)| with.iter().any(|other| same(own, other)))
}

/// What has a meaning of its own in the mods folder.
fn is_ours(name: &str) -> bool {
    [ORDER, DISABLED, REMOVED].iter().any(|own| same(name, own))
}

fn is_document(file: &str) -> bool {
    let named = || DOCUMENT_NAMES.iter().any(|name| stem(file).to_ascii_lowercase().starts_with(name));
    ends(file, DOCUMENTS) || (!file.contains('.') || ends(file, &["txt"])) && named()
}

/// What Windows and macOS leave in folders and archives.
fn is_clutter(rel: &str) -> bool {
    let file = file_part(rel);
    rel.split('/').any(|part| same(part, "__MACOSX")) || file.starts_with("._") || [".DS_Store", "desktop.ini", "Thumbs.db"].iter().any(|name| same(file, name))
}

/// What the game's program brings itself: a second one, loaded as a mod, would be in its way.
fn is_programs_own(file: &str) -> bool {
    let file = file.to_ascii_lowercase();
    ["sdl3.dll", "d3d12core.dll", "d3d12sdklayers.dll", "vise_core.dll"].contains(&&*file)
        || file.ends_with(".dll") && (file.starts_with("sl.") || file.starts_with("amd_ags"))
}

#[cfg(test)]
mod tests;
