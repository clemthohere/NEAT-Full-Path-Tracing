//! Installs mods from files, folders and .zip archives into the mods folder, and takes a mod's own files away with it.
//! Supports `.dll`/`.asi` mods, `LCP1` `.patch` virtual overlays, raw `RPF9` archive members (`hash_<16hex>` converted to
//! `LCP1` virtual overlays without touching game files), `.lua`/`.luau` scripts with companion sound folders, and VISE
//! `packages/<id>/` layouts.
//!
//! Everything is checked before anything is written. Files are only read and copied: nothing of a mod is loaded or run.
//!
//! Ported from Tequila 0.7.2 & v1.1.0 (`recompdev/tequila` `156812b6`, `launcher/src-tauri/src/mods/{install.rs,library/extras.rs}`,
//! recompdev, albiiced, and contributors), whose limits, rules for paths, skipped installers and undoing are adapted from
//! larp-more-better v0.8.1. Both GPL-3.0-or-later.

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
    folder::{self, COMPAT, DISABLED, ORDER, REMOVED, game_folder_of, is_plain, kind, name_of, same, set_aside},
    overlays, pe,
};

#[derive(Clone, Copy)]
struct Limits {
    files: usize,
    bytes: u64,
}

const LIMITS: Limits = Limits { files: 20_000, bytes: 16 * 1024 * 1024 * 1024 };

const SETTINGS: &[&str] = &["ini", "json", "toml", "cfg", "txt"];
const PROGRAMS: &[&str] = &["exe", "bat", "cmd", "com", "scr", "msi", "ps1", "vbs", "js", "reg", "lnk"];
const DOCUMENTS: &[&str] = &["md", "markdown", "mdx", "rst", "pdf", "url", "html", "htm", "rtf"];
const DOCUMENT_NAMES: &[&str] = &[
    "readme",
    "read me",
    "read_me",
    "read-me",
    "license",
    "licence",
    "changelog",
    "change log",
    "change-log",
    "change_log",
    "credits",
];
/// Lists of checksums that releases ship to verify a download.
const CHECKSUM_LISTS: &[&str] = &["sha1sums", "sha256sums", "sha512sums", "md5sums", "checksums"];

/// What an install did, or with `conflicts` what it would replace.
#[derive(Debug, Default)]
pub struct Outcome {
    pub installed: Vec<String>,
    /// Not empty: nothing was installed, for these are there already.
    pub conflicts: Vec<String>,
    pub notes: Vec<String>,
}

/// A file to copy; `rel` is its place in the destination folder, with `/` between folders.
#[derive(Clone, Debug)]
pub(super) struct Item {
    pub(super) from: PathBuf,
    pub(super) rel: String,
}

#[derive(Default)]
struct Plan {
    /// `.dll`/`.asi` mods at the root of `mods_dir`.
    mods: Vec<Item>,
    /// Companion files relative to `mods_dir`.
    files: Vec<Item>,
    /// Verified `LCP1` patch files relative to `mods_dir` (`compat/<id>/patches/<name>.patch`).
    overlay_files: Vec<Item>,
    /// VISE scripts / packages relative to `native_dir` (`scripts/...`, `packages/<id>/...`).
    native_files: Vec<Item>,
    notes: Vec<String>,
}

pub fn install(dir: &Path, sources: &[PathBuf], overwrite: bool) -> Result<Outcome> {
    install_within_for(dir, sources, overwrite, LIMITS, None)
}

pub fn install_for(dir: &Path, sources: &[PathBuf], overwrite: bool, game_dir: Option<&Path>) -> Result<Outcome> {
    install_within_for(dir, sources, overwrite, LIMITS, game_dir)
}

#[cfg(test)]
fn install_within(dir: &Path, sources: &[PathBuf], overwrite: bool, limits: Limits) -> Result<Outcome> {
    install_within_for(dir, sources, overwrite, limits, None)
}

fn check_writable(dir: &Path) -> Result<()> {
    for folder in [dir.to_owned(), dir.join(DISABLED), dir.join(REMOVED), dir.join(COMPAT)] {
        let real = folder.ancestors().find_map(|part| fs::canonicalize(part).ok());
        let inside = game_folder_of(&folder).or_else(|| real.as_deref().and_then(game_folder_of));
        ensure!(inside.is_none(), "The mods folder is inside the game folder, where NEAT never writes");
    }
    Ok(())
}

fn install_within_for(
    dir: &Path,
    sources: &[PathBuf],
    overwrite: bool,
    limits: Limits,
    game_dir: Option<&Path>,
) -> Result<Outcome> {
    check_writable(dir)?;
    ensure!(!sources.is_empty(), "Nothing was selected");
    // (What was unpacked or converted stays until it is copied.)
    let mut unpacked = Vec::new();
    let plan = plan(dir, sources, limits, game_dir, &mut unpacked)?;

    let mut outcome = Outcome { notes: plan.notes, ..Outcome::default() };
    let there = folder::list(dir)?;
    outcome.conflicts.extend(
        plan.mods
            .iter()
            .filter_map(|item| there.iter().find(|old| same(&old.name, &item.rel)))
            .map(|old| old.name.clone()),
    );
    // (A mod's settings stay as the player has them. Settings chosen by themselves are meant to replace the old ones.)
    let keeps_settings = !plan.mods.is_empty() || !plan.overlay_files.is_empty() || !plan.native_files.is_empty();
    let mut copies: Vec<(Item, PathBuf, bool)> = Vec::new();
    let mut plan_copies = |base: &Path, items: Vec<Item>, keep_settings: bool| -> Result<()> {
        for item in items {
            let dest = target(base, &item.rel)?;
            if dest.symlink_metadata().is_err() {
                copies.push((item, dest, false));
            } else if !dest.is_file() {
                bail!("{} is a folder in the mods folder already", item.rel);
            } else if same_content(&item.from, &dest)? {
                continue;
            } else if keep_settings && has_extension(&item.rel, SETTINGS) {
                outcome.notes.push(format!("Kept your existing {}.", item.rel));
            } else {
                if !outcome.conflicts.iter().any(|existing| same(existing, &item.rel)) {
                    outcome.conflicts.push(item.rel.clone());
                }
                copies.push((item, dest, true));
            }
        }
        Ok(())
    };
    plan_copies(dir, plan.files, keeps_settings)?;
    plan_copies(dir, plan.overlay_files.clone(), false)?;
    let native_dir = dir.parent().unwrap_or(dir);
    let mirror_root = native_dir
        .parent()
        .filter(|root| root.join("vise_core.dll").is_file() && game_folder_of(root).is_none());
    plan_copies(native_dir, plan.native_files.clone(), keeps_settings)?;
    if let Some(root) = mirror_root {
        plan_copies(root, plan.native_files.clone(), keeps_settings)?;
    }

    if !outcome.conflicts.is_empty() && !overwrite {
        outcome.notes.clear();
        return Ok(outcome);
    }
    outcome.conflicts.clear();

    fs::create_dir_all(dir).context("Creating the mods folder")?;
    let mut undo = Undo::default();
    for (item, dest, replaces) in &copies {
        copy(dir, item, dest, *replaces, &mut undo).with_context(|| format!("Copying {}", item.rel))?;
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
        let mut seen_out = HashSet::new();
        for item in &plan.overlay_files {
            if let Some(id) = item.rel.strip_prefix(&format!("{COMPAT}/")).and_then(|rest| rest.split('/').next())
                && seen_out.insert(id.to_ascii_lowercase())
            {
                outcome.installed.push(format!("{id} (virtual overlay)"));
            }
        }
        if outcome.installed.is_empty() {
            outcome.installed = copies
                .into_iter()
                .map(|(item, ..)| item.rel)
                .filter(|rel| seen_out.insert(rel.to_ascii_lowercase()))
                .collect();
        }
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
        let belongs = if is.is_dir() {
            same(&own, stem(name))
        } else {
            is.is_file() && same(stem(&own), stem(name)) && has_extension(&own, SETTINGS)
        };
        if belongs && !is_ours(&own) {
            set_aside(dir, &entry.path()).with_context(|| format!("{name} was removed, but {own} could not be moved"))?;
        }
    }
    Ok(())
}

fn plan(
    dir: &Path,
    sources: &[PathBuf],
    limits: Limits,
    game_dir: Option<&Path>,
    unpacked: &mut Vec<TempDir>,
) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut left = limits;
    let mut loose = Vec::new();
    let mut loose_patches = Vec::new();
    let mut without_mods = Vec::new();
    for source in sources {
        let name = name_of(source);
        let is = source.symlink_metadata().with_context(|| format!("{name} could not be read"))?;
        ensure!(!is.file_type().is_symlink(), "{name} is a link; choose the file it leads to");
        let is_zip = is.is_file() && has_extension(&name, &["zip"]);
        if !is_zip {
            check_source(dir, source, &name)?;
        }
        if is.is_dir() {
            let files = walk(source, &name, &mut left)?;
            if is_package_content(&files) {
                package(dir, &name, files, game_dir, unpacked, &mut plan)?;
            } else {
                without_mods.push((name, files));
            }
        } else if is_zip {
            let folder = unzip(source, &name, &mut left)?;
            let files = walk(folder.path(), &name, &mut limits.clone())?;
            unpacked.push(folder);
            package(dir, &name, files, game_dir, unpacked, &mut plan)?;
        } else if has_extension(&name, &["patch"]) {
            spend(&mut left, is.len(), &name)?;
            safe_path(&name).with_context(|| format!("{name} cannot be installed"))?;
            overlays::validate_standalone_patch(source)?;
            loose_patches.push(Item { from: source.clone(), rel: name });
        } else {
            ensure!(!has_extension(&name, &["7z", "rar", "tar", "gz"]), "{name}: only .zip archives can be opened. Extract it first, then add the folder");
            ensure!(
                kind(source).is_some() || has_extension(&name, SETTINGS) || overlays::is_script(&name),
                "{name} is not a mod. Choose a .dll, .asi, .patch or .zip file, or a folder"
            );
            spend(&mut left, is.len(), &name)?;
            safe_path(&name).with_context(|| format!("{name} cannot be installed"))?;
            loose.push(Item { from: source.clone(), rel: name });
        }
    }

    // Standalone LCP1 patch files picked or dropped directly.
    for item in loose_patches {
        let mut patches = overlays::Patches::default();
        patches.take(&item)?;
        for (rel, from) in patches.destinations(&item.rel) {
            plan.overlay_files.push(Item { from, rel });
        }
        if let Some(note) = patches.note(&[]) {
            plan.notes.push(note);
        }
    }

    // Files and folders chosen together are one mod: VIrage.asi, VIrage.ini and the folder VIrage.
    if loose.iter().any(|item| kind(&item.from).is_some() || overlays::is_script(&item.rel)) {
        plan.notes.extend(loose.iter().filter(|item| kind(&item.from).is_some()).filter_map(|item| left_behind(item, &loose)));
        for (folder, files) in without_mods {
            safe_path(&folder).with_context(|| format!("{folder} cannot be installed"))?;
            loose.extend(files.into_iter().map(|item| Item { rel: format!("{folder}/{}", item.rel), ..item }));
        }
        package(dir, "The selection", loose, game_dir, unpacked, &mut plan)?;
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
    for item in plan.mods.iter().chain(&plan.files).chain(&plan.overlay_files) {
        ensure!(seen.insert(item.rel.to_lowercase()), "{} is in the selection twice", item.rel);
    }
    let mut seen_native = HashSet::new();
    for item in &plan.native_files {
        ensure!(seen_native.insert(item.rel.to_lowercase()), "{} is in the selection twice", item.rel);
    }
    Ok(plan)
}

fn is_package_content(files: &[Item]) -> bool {
    files.iter().any(|item| {
        kind(&item.from).is_some()
            || has_extension(&item.rel, &["patch"])
            || super::rpf9::is_member(&item.rel)
            || overlays::is_script(&item.rel)
            || same(file_part(&item.rel), "vise.mod.json")
    })
}

/// Sorts the files of one archive, folder or selection into mods, virtual overlays, scripts/VISE packages, and what they need.
fn package(
    dir: &Path,
    name: &str,
    files: Vec<Item>,
    game_dir: Option<&Path>,
    unpacked: &mut Vec<TempDir>,
    plan: &mut Plan,
) -> Result<()> {
    // 1. Collect LCP1 patches and raw RPF9 archive members first (never installed as loose files).
    let mut patches = overlays::Patches::default();
    let mut remaining = Vec::with_capacity(files.len());
    for item in &files {
        if patches.take(item)? {
            continue;
        }
        remaining.push(item.clone());
    }
    patches.convert(game_dir, unpacked)?;

    // 2. Skip bundled VISE Runner files when VISE Runner is already installed and the package has other content.
    if overlays::vise_installed(dir) {
        let has_non_vise = remaining.iter().any(|item| {
            let file = file_part(&item.rel);
            !overlays::is_bundled_vise_file(&item.rel)
                && !has_extension(file, PROGRAMS)
                && !is_document(file)
                && !is_clutter(&item.rel)
                && !has_extension(file, SETTINGS)
        });
        if has_non_vise {
            let before = remaining.len();
            remaining.retain(|item| !overlays::is_bundled_vise_file(&item.rel));
            let skipped = before - remaining.len();
            if skipped > 0 {
                let word = if skipped == 1 { "file" } else { "files" };
                plan.notes.push(format!(
                    "Skipped {skipped} bundled VISE Runner {word} because VISE Runner is already installed."
                ));
            }
        }
    }

    // 3. Preserve VISE `packages/<id>/vise.mod.json` layouts intact under `native/packages/<id>/`.
    let vise_roots = overlays::vise_package_roots(&remaining);
    let mut after_vise = Vec::with_capacity(remaining.len());
    let mut added_native = false;
    for item in remaining {
        if let Some((prefix, dest_prefix)) = vise_roots.iter().find(|(p, _)| item.rel.starts_with(p)) {
            let rest = &item.rel[prefix.len()..];
            let file = file_part(rest);
            if has_extension(file, PROGRAMS) || is_document(file) || is_clutter(&item.rel) {
                continue;
            }
            plan.native_files.push(Item { from: item.from, rel: format!("{dest_prefix}{rest}") });
            added_native = true;
        } else {
            after_vise.push(item);
        }
    }

    // 4. Route `.lua`/`.luau` scripts and companion `.wav`/`.ogg` sound folders to `native/scripts/`.
    let only_optional = {
        let mut dirs_opt = after_vise.iter().filter(|i| overlays::is_script(&i.rel)).map(|i| {
            i.rel
                .split('/')
                .any(|d| d.eq_ignore_ascii_case("optional") || d.eq_ignore_ascii_case("examples"))
        });
        dirs_opt.next() == Some(true) && dirs_opt.all(|v| v)
    };
    let companions = overlays::Companions::find(&after_vise, only_optional)?;
    let mut for_dlls = Vec::with_capacity(after_vise.len());
    for item in after_vise {
        if let Some(dest) = companions.destination(&item.rel) {
            plan.native_files.push(Item { from: item.from, rel: dest });
            added_native = true;
            continue;
        }
        if overlays::is_script(&item.rel) {
            let rel = if let Some((_, tail)) = split_after_dir(&item.rel, "scripts") {
                format!("scripts/{tail}")
            } else {
                format!("scripts/{}", file_part(&item.rel))
            };
            plan.native_files.push(Item { from: item.from, rel });
            added_native = true;
            continue;
        }
        for_dlls.push(item);
    }

    // 5. Stage verified LCP1 / converted RPF9 patches under `compat/<id>/patches/`.
    let has_overlays = !patches.is_empty();
    if has_overlays {
        for (rel, from) in patches.destinations(name) {
            plan.overlay_files.push(Item { from, rel });
        }
    }
    if let Some(note) = patches.note(&files) {
        plan.notes.push(note);
    }

    // 6. Standard `.dll`/`.asi` package installation on remaining files.
    let mut good = Vec::new();
    let mut refused = Vec::new();
    for (index, item) in for_dlls.iter().enumerate().filter(|(_, item)| kind(&item.from).is_some()) {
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
    let Some(top) = good.iter().map(|&index| depth(&for_dlls[index].rel)).min() else {
        if has_overlays || added_native {
            for (_, why) in refused {
                plan.notes.push(format!("Skipped: {why}."));
            }
            return Ok(());
        }
        let why = refused
            .into_iter()
            .next()
            .map_or_else(|| format!("{name} holds no mod (.dll or .asi file){}", patches.why_not()), |(_, why)| why);
        bail!("{why}");
    };
    let mut roots: Vec<&str> = good.iter().map(|&index| &*for_dlls[index].rel).filter(|rel| depth(rel) == top).map(folder_part).collect();
    roots.sort_unstable_by_key(|root| root.to_lowercase());
    roots.dedup_by(|a, b| same(a, b));
    ensure!(roots.len() == 1, "{name} holds mods in several folders ({}). Extract it and add the one you want", roots.join(", "));
    let root = roots[0];

    let (mut programs, mut nested) = (0, 0);
    for (index, item) in for_dlls.iter().enumerate() {
        let Some(rel) = below(&item.rel, root) else { continue };
        if let Some((_, why)) = refused.iter().find(|(at, _)| *at == index) {
            plan.notes.push(format!("Skipped: {why}."));
            continue;
        }
        let (file, is_mod) = (file_part(rel), kind(&item.from).is_some());
        let item = Item { from: item.from.clone(), rel: rel.to_owned() };
        if is_mod && !rel.contains('/') {
            plan.mods.push(item);
        } else if has_extension(file, PROGRAMS) {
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

fn split_after_dir<'a>(rel: &'a str, dir: &str) -> Option<(&'a str, &'a str)> {
    let parts: Vec<&str> = rel.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        if same(part, dir) && i + 1 < parts.len() {
            let head_len: usize = parts[..=i].iter().map(|p| p.len()).sum::<usize>() + i;
            return Some((&rel[..head_len], &rel[head_len + 1..]));
        }
    }
    None
}

/// That `Name.ini` lies beside a chosen `Name.asi` and was not chosen.
fn left_behind(item: &Item, chosen: &[Item]) -> Option<String> {
    let settings = item.from.with_extension("ini");
    let name = name_of(&settings);
    let forgotten = settings.is_file() && !chosen.iter().any(|other| same(&other.rel, &name));
    forgotten.then(|| format!("{name} is beside {} but was not selected. Add it too if the mod needs it.", item.rel))
}

/// Nothing is installed from the mods folder into itself or from inside the game folder.
fn check_source(dir: &Path, source: &Path, name: &str) -> Result<()> {
    let source = fs::canonicalize(source).with_context(|| format!("{name} could not be read"))?;
    ensure!(game_folder_of(&source).is_none(), "{name} is inside the game folder. Only add files that belong to a mod");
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
        // Validate and count every entry, but never unpack documentation or OS metadata so case aliases cannot block a real payload.
        if !is_dir && (is_document(file_part(&rel)) || is_clutter(&rel)) {
            continue;
        }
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

/// The place of `rel` in `dir`, unless a link is on the way there.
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

pub(super) fn file_part(rel: &str) -> &str {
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

pub(super) fn has_extension(name: &str, with: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(_, own)| with.iter().any(|other| same(own, other)))
}

/// What has a meaning of its own in the mods folder.
fn is_ours(name: &str) -> bool {
    [ORDER, DISABLED, REMOVED, COMPAT].iter().any(|own| same(name, own))
}

fn is_document(file: &str) -> bool {
    let lower = stem(file).to_ascii_lowercase();
    let named = || DOCUMENT_NAMES.iter().any(|name| lower.starts_with(name)) || CHECKSUM_LISTS.contains(&lower.as_str());
    has_extension(file, DOCUMENTS) || (!file.contains('.') || has_extension(file, &["txt"])) && named()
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
