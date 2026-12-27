// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
use std::{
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

/// The files that Compile Pipelines makes again.
fn compiled(cache_dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(pipelines_in(cache_dir)).into_iter().flatten().flatten();
    entries
        .filter(|entry| !LISTS.iter().any(|list| entry.file_name() == *list))
        .map(|entry| entry.path())
        .collect()
}

/// The folders only the compatibility layer reads.
fn old_dirs(cache_dir: &Path) -> Vec<PathBuf> {
    let blobs = fs::read_dir(cache_dir.join("pipelines")).into_iter().flatten().flatten().filter_map(|entry| {
        let name = entry.file_name();
        let name = name.to_str()?;
        (entry.file_type().ok()?.is_dir() && (name == "blobs" || name.starts_with("blobs-"))).then(|| entry.path())
    });
    [cache_dir.join("shaders")].into_iter().chain(blobs).filter(|dir| dir.is_dir()).collect()
}

fn texture_dirs(cache_dir: &Path) -> [PathBuf; 2] {
    [cache_dir.join("dstorage"), cache_dir.join("images")]
}

fn usage(paths: &[PathBuf]) -> (u64, u64) {
    paths.iter().fold((0, 0), |(bytes, files), path| {
        let (b, f) = if path.is_dir() { dir_usage(path) } else { path.metadata().map_or((0, 0), |meta| (meta.len(), 1)) };
        (bytes.saturating_add(b), files.saturating_add(f))
    })
}

#[cfg(windows)]
fn drive_free_bytes(path: &Path) -> Option<u64> {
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
fn drive_free_bytes(_path: &Path) -> Option<u64> {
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
    let (textures_bytes, textures_files) = usage(&texture_dirs(dir));
    let (old_bytes, old_files) = usage(&old_dirs(dir));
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

fn remove_counted(path: &Path) -> Result<(u64, u64)> {
    let (bytes, files) = usage(&[path.to_owned()]);
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else if path.is_file() {
        fs::remove_file(path)
    } else {
        return Ok((0, 0));
    }
    .with_context(|| format!("Clearing {}", path.display()))?;
    Ok((files, bytes))
}

/// Clears a part of `cache_dir` that is made again when it is needed: `"pipelines"`, `"textures"`, `"old"` or `"all"`. The lists
/// of pipelines ([`LISTS`], `created-pipelines.bin`) stay, so Compile Pipelines makes everything again without a start of the game.
pub fn clear(cache_dir: &Path, root: Option<&Path>, scope: &str) -> Result<ClearCacheResult> {
    clear_inner(cache_dir, root, scope, true)
}

fn clear_inner(cache_dir: &Path, root: Option<&Path>, scope: &str, include_os_caches: bool) -> Result<ClearCacheResult> {
    let dir = config::writable_dir(cache_dir)?;
    let targets = match scope {
        "pipelines" => compiled(&dir),
        "textures" => texture_dirs(&dir).to_vec(),
        "old" => old_dirs(&dir),
        "all" => [compiled(&dir), texture_dirs(&dir).to_vec(), old_dirs(&dir)].concat(),
        other => bail!("Unknown cache clear scope: {other}"),
    };
    let mut removed_files = 0u64;
    let mut reclaimed_bytes = 0u64;
    for target in targets {
        let (files, bytes) = remove_counted(&target)?;
        removed_files = removed_files.saturating_add(files);
        reclaimed_bytes = reclaimed_bytes.saturating_add(bytes);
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
        file("cache/images/a", 20);
        file("cache/shaders/ab/s1", 100);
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
