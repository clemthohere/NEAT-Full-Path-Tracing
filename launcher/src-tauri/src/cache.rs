// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::config;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStorageStats {
    /// The game's shaders as PC programs: one file beside the native program, made by Prepare Shaders.
    pub pack_bytes: u64,
    /// What the card's compiler made of the native program's pipelines, without the lists of them.
    pub pipelines_bytes: u64,
    pub pipelines_files: u64,
    /// Textures as they are once unpacked, and the copies of pictures.
    pub textures_bytes: u64,
    pub textures_files: u64,
    /// What the compatibility layer kept. The native program reads none of it.
    pub old_bytes: u64,
    pub old_files: u64,
    pub total_bytes: u64,
    pub drive_free_bytes: Option<u64>,
    pub d3ds_cache_bytes: u64,
    pub nv_dxcache_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearCacheResult {
    pub removed_files: u64,
    pub reclaimed_bytes: u64,
    pub stats: CacheStorageStats,
}

fn dir_usage(root: &Path) -> (u64, u64) {
    if !root.is_dir() {
        return (0, 0);
    }
    let mut bytes = 0u64;
    let mut files = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file()
                && let Ok(meta) = entry.metadata()
            {
                bytes = bytes.saturating_add(meta.len());
                files = files.saturating_add(1);
            }
        }
    }
    (bytes, files)
}

/// The native program's folder for pipelines.
fn pipelines_in(cache_dir: &Path) -> PathBuf {
    cache_dir.join("pipelines").join("pc")
}

/// What stays there when it is cleared: the lists of which pipelines there are and which the game drew with. Without them a
/// new compile would not know those this PC met itself, and the game could not have its usual ones ready first.
const LISTS: [&str; 3] = ["created.bin", "drawn.bin", "programs-wanted.bin"];

/// Something that can be cleared: a file, or a folder that is ours with all that is in it.
struct Part {
    path: PathBuf,
    folder: bool,
    bytes: u64,
    files: u64,
}

fn entries(dir: &Path) -> impl Iterator<Item = fs::DirEntry> + use<> {
    fs::read_dir(dir).into_iter().flatten().flatten()
}

fn whole(path: PathBuf) -> Part {
    let folder = path.is_dir();
    let (bytes, files) = if folder { dir_usage(&path) } else { path.metadata().map_or((0, 0), |meta| (meta.len(), 1)) };
    Part { path, folder, bytes, files }
}

/// The files in `dir` whose names are ones we give. (`images` or `shaders` are names that others use too, and the player may have chosen a drive or a
/// folder that has such a one of their own.)
fn named(dir: &Path, ours: fn(&str) -> bool) -> Vec<Part> {
    let file = |entry: fs::DirEntry| {
        let is = entry.metadata().ok().filter(|is| is.is_file() && entry.file_name().to_str().is_some_and(ours))?;
        Some(Part { path: entry.path(), folder: false, bytes: is.len(), files: 1 })
    };
    entries(dir).filter_map(file).collect()
}

fn hex(text: &str, digits: usize) -> bool {
    text.len() == digits && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `<begins><16 digits>.<one of ends>`
fn numbered(name: &str, begins: &str, ends: [&str; 2]) -> bool {
    name.strip_prefix(begins).and_then(|rest| rest.split_once('.')).is_some_and(|(number, end)| hex(number, 16) && ends.contains(&end))
}

/// The files that Compile Pipelines makes again.
fn compiled(cache_dir: &Path) -> Vec<Part> {
    entries(&pipelines_in(cache_dir)).filter(|entry| !LISTS.iter().any(|list| entry.file_name() == *list)).map(|entry| whole(entry.path())).collect()
}

/// What only the compatibility layer reads.
fn old(cache_dir: &Path) -> Vec<Part> {
    let shaders = cache_dir.join("shaders");
    let mut parts = named(&shaders, |name| name.starts_with("translation-distrust-"));
    for dir in entries(&shaders).filter(|entry| entry.file_type().is_ok_and(|is| is.is_dir()) && entry.file_name().to_str().is_some_and(|name| hex(name, 2))) {
        parts.extend(named(&dir.path(), |name| hex(name, 62) || name.starts_with(".tmp-")));
    }
    parts.extend(entries(&cache_dir.join("pipelines")).filter_map(|entry| {
        let name = entry.file_name();
        let name = name.to_str()?;
        (entry.file_type().ok()?.is_dir() && (name == "blobs" || name.starts_with("blobs-"))).then(|| whole(entry.path()))
    }));
    parts
}

fn textures(cache_dir: &Path) -> Vec<Part> {
    let mut parts = named(&cache_dir.join("dstorage"), |name| matches!(name, "data.bin" | "index.bin") || numbered(name, "zlib-", ["dat", "idx"]));
    parts.extend(named(&cache_dir.join("images"), |name| numbered(name, "larp-image-", ["dll", "tmp"])));
    parts
}

fn usage(parts: &[Part]) -> (u64, u64) {
    parts.iter().fold((0, 0), |(bytes, files), part| (bytes.saturating_add(part.bytes), files.saturating_add(part.files)))
}

#[cfg(windows)]
pub fn drive_free_bytes(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_bytes_available: *mut u64,
            total_number_of_bytes: *mut u64,
            total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    let probe = path.ancestors().find(|dir| dir.exists())?;
    let wide: Vec<u16> = probe.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: null-terminated UTF-16 path and valid output pointer.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(not(windows))]
pub fn drive_free_bytes(_path: &Path) -> Option<u64> {
    None
}

fn os_driver_cache_bytes() -> (u64, u64) {
    let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return (0, 0);
    };
    let d3ds = dir_usage(&local.join("D3DSCache")).0;
    let nv = dir_usage(&local.join("NVIDIA").join("DXCache")).0;
    (d3ds, nv)
}

/// `root`: the release's folder, beside whose native program the prepared shaders are.
pub fn stats(cache_dir: &Path, root: Option<&Path>) -> Result<CacheStorageStats> {
    let dir = config::absolute(cache_dir)?;
    Ok(stats_in(&dir, root, true))
}

fn stats_in(dir: &Path, root: Option<&Path>, include_os_caches: bool) -> CacheStorageStats {
    let pack_bytes = root.map_or(0, |root| crate::native::pack(root).metadata().map_or(0, |meta| meta.len()));
    let (pipelines_bytes, pipelines_files) = usage(&compiled(dir));
    let (textures_bytes, textures_files) = usage(&textures(dir));
    let (old_bytes, old_files) = usage(&old(dir));
    let (d3ds_cache_bytes, nv_dxcache_bytes) = if include_os_caches {
        os_driver_cache_bytes()
    } else {
        (0, 0)
    };
    CacheStorageStats {
        pack_bytes,
        pipelines_bytes,
        pipelines_files,
        textures_bytes,
        textures_files,
        old_bytes,
        old_files,
        total_bytes: [pack_bytes, pipelines_bytes, textures_bytes, old_bytes].iter().fold(0, |all, bytes| all.saturating_add(*bytes)),
        drive_free_bytes: drive_free_bytes(dir),
        d3ds_cache_bytes,
        nv_dxcache_bytes,
    }
}

/// Clears a part of `cache_dir` that is made again when it is needed: `"pipelines"`, `"textures"`, `"old"` or `"all"`. The lists
/// of pipelines ([`LISTS`], `created-pipelines.bin`) stay, so Compile Pipelines makes everything again without a start of the game.
pub fn clear(cache_dir: &Path, root: Option<&Path>, scope: &str) -> Result<ClearCacheResult> {
    clear_inner(cache_dir, root, scope, true)
}

fn clear_inner(cache_dir: &Path, root: Option<&Path>, scope: &str, include_os_caches: bool) -> Result<ClearCacheResult> {
    let dir = config::writable_dir(cache_dir)?;
    let targets: Vec<Part> = match scope {
        "pipelines" => compiled(&dir),
        "textures" => textures(&dir),
        "old" => old(&dir),
        "all" => compiled(&dir).into_iter().chain(textures(&dir)).chain(old(&dir)).collect(),
        other => bail!("Unknown cache clear scope: {other}"),
    };
    let (reclaimed_bytes, removed_files) = usage(&targets);
    let (pipelines, mut emptied) = (dir.join("pipelines"), BTreeSet::new());
    for Part { path, folder, .. } in &targets {
        if *folder { fs::remove_dir_all(path) } else { fs::remove_file(path) }.with_context(|| format!("Clearing {}", path.display()))?;
        if !path.starts_with(&pipelines) {
            emptied.extend(path.ancestors().skip(1).take_while(|above| *above != dir));
        }
    }
    // The folders they were in, the inner ones first: each goes only if nothing else is in it.
    for folder in emptied.into_iter().rev() {
        let _ = fs::remove_dir(folder);
    }
    Ok(ClearCacheResult {
        removed_files,
        reclaimed_bytes,
        stats: stats_in(&dir, root, include_os_caches),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("whiskey-launcher-cache-{label}-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn each_part_is_counted_and_cleared_by_itself_and_the_lists_stay() {
        let root = scratch("scopes");
        let cache = root.join("cache");
        let file = |name: &str, bytes: usize| {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![1u8; bytes]).unwrap();
        };
        file("native/render.pack", 1000);
        for (name, bytes) in [("pipelines.bin", 300), ("pipelines.list", 40), ("ready-0a.bin", 5), ("finished-0b.bin", 5)] {
            file(&format!("cache/pipelines/pc/{name}"), bytes);
        }
        let lists = LISTS.map(|list| format!("cache/pipelines/pc/{list}"));
        for list in lists.iter().map(String::as_str).chain(["cache/pipelines/created-pipelines.bin"]) {
            file(list, 7);
        }
        file("cache/dstorage/data.bin", 80);
        file("cache/images/larp-image-0123456789abcdef.dll", 20);
        file(&format!("cache/shaders/ab/{}", "1".repeat(62)), 100);
        file("cache/pipelines/blobs/01/b1", 250);
        file("cache/pipelines/blobs-pix/02/b2", 50);

        let all = stats_in(&cache, Some(&root), false);
        assert_eq!((all.pack_bytes, all.pipelines_bytes, all.pipelines_files), (1000, 350, 4));
        assert_eq!((all.textures_bytes, all.textures_files), (100, 2));
        assert_eq!((all.old_bytes, all.old_files), (400, 3));
        assert_eq!(all.total_bytes, 1850);
        assert_eq!(stats_in(&cache, None, false).pack_bytes, 0);

        let cleared = clear_inner(&cache, Some(&root), "pipelines", false).unwrap();
        assert_eq!((cleared.removed_files, cleared.reclaimed_bytes), (4, 350));
        assert_eq!((cleared.stats.pipelines_bytes, cleared.stats.textures_bytes, cleared.stats.old_bytes), (0, 100, 400));
        let cleared = clear_inner(&cache, Some(&root), "old", false).unwrap();
        assert_eq!((cleared.removed_files, cleared.reclaimed_bytes, cleared.stats.old_bytes), (3, 400, 0));
        let cleared = clear_inner(&cache, Some(&root), "all", false).unwrap();
        assert_eq!((cleared.removed_files, cleared.reclaimed_bytes, cleared.stats.total_bytes), (2, 100, 1000));
        for list in &lists {
            assert!(root.join(list).is_file(), "{list} is gone");
        }
        assert!(cache.join("pipelines/created-pipelines.bin").is_file());
        assert!(root.join("native/render.pack").is_file());

        assert!(clear_inner(&cache, None, "invalid", false).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn what_somebody_else_put_into_folders_of_the_same_names_stays() {
        let root = scratch("shared");
        let file = |name: &str| {
            fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            fs::write(root.join(name), "12345").unwrap();
        };
        let bucket = format!("shaders/0a/{}", "b".repeat(62));
        let ours = [
            "images/larp-image-0123456789abcdef.dll",
            "images/larp-image-0123456789abcdef.tmp",
            "dstorage/data.bin",
            "dstorage/index.bin",
            "dstorage/zlib-0000000000000003.dat",
            "dstorage/zlib-0000000000000003.idx",
            "shaders/translation-distrust-0123456789abcdef-01",
            "shaders/0a/.tmp-12-0",
            &bucket,
        ];
        let theirs = ["images/holiday.png", "images/2026/larp-image-0123456789abcdef.dll", "images/larp-image-of-me.dll", "shaders/water.hlsl", "shaders/0a/notes.txt", "shaders/mine/a.fx"];
        ours.iter().chain(&theirs).for_each(|name| file(name));
        fs::create_dir(root.join("shaders/ff")).unwrap();

        let all = stats_in(&root, None, false);
        assert_eq!((all.textures_files, all.old_files, all.total_bytes), (6, 3, 45), "only ours is counted");
        let cleared = clear_inner(&root, None, "all", false).unwrap();
        assert_eq!((cleared.removed_files, cleared.reclaimed_bytes, cleared.stats.total_bytes), (9, 45, 0));
        for name in ours {
            assert!(!root.join(name).exists(), "{name} is still there");
        }
        for name in theirs {
            assert_eq!(fs::read(root.join(name)).unwrap(), b"12345", "{name}");
        }
        assert!(!root.join("dstorage").exists() && root.join("shaders/ff").is_dir());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn refuses_clearing_inside_larp_source_tree() {
        let root = scratch("repo-guard");
        fs::write(root.join(".larp-root"), b"").unwrap();
        let inside = root.join("cache");
        fs::create_dir_all(inside.join("shaders")).unwrap();
        assert!(clear_inner(&inside, None, "old", false).is_err());
        assert!(inside.join("shaders").is_dir());
        fs::remove_dir_all(&root).unwrap();
    }
}
