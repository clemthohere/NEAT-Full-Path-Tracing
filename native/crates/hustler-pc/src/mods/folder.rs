//! Mod folder conventions (`load-order.txt`, `disabled/`, `all-off.txt`) and
//! TrueKeys stand-in detection.
//!
//! Ported from Tequila v1.0.0 (`recompdev/tequila`, `crates/larp-modman/src/{lib,truekeys}.rs`,
//! GPL-3.0-or-later; TrueKeys stand-in marker from FiveNine/truekeys, `LARP_TRUEKEYS` from Larp More Better).

use std::fs;
use std::path::{Path, PathBuf};

/// Marker file in a mods folder that disables all mods across every folder.
pub(super) const OFF_MARKER: &str = "all-off.txt";
/// Subfolder holding disabled mods.
pub(super) const DISABLED_DIR: &str = "disabled";
/// Load order file inside a mods folder.
const ORDER_FILE: &str = "load-order.txt";

/// Whether `LARP_NO_MODS=1` disables mod loading.
pub(crate) fn env_off() -> bool {
    std::env::var("LARP_NO_MODS")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// Whether `dir` contains the `all-off.txt` disable marker.
pub(crate) fn is_all_off(dir: &Path) -> bool {
    dir.join(OFF_MARKER).is_file()
}

/// Lists all `.dll` and `.asi` files directly in `dir`.
pub(super) fn mod_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_file() && (super::has_ext(&path, "dll") || super::has_ext(&path, "asi")) {
            files.push(path);
        }
    }
    Ok(files)
}

/// Reads `load-order.txt` from `dir` (BOM-safe, ignoring blank and `#` comment lines).
pub(super) fn read_order(dir: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(dir.join(ORDER_FILE)) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// Sorts `files` with entries listed in `order` first (case-insensitive), then by path.
pub(super) fn apply_order(order: &[String], files: &mut [PathBuf]) {
    files.sort();
    files.sort_by_key(|path| {
        let name = path.file_name().unwrap_or_default();
        order.iter().position(|listed| name.eq_ignore_ascii_case(listed)).unwrap_or(usize::MAX)
    });
}

/// TrueKeys stand-in detection in the game directory.
pub(super) mod truekeys {
    use std::fs;
    use std::path::{Path, PathBuf};

    /// The game's FidelityFX loader, whose name TrueKeys takes.
    pub(in super::super) const LOADER: &str = "amd_fidelityfx_loader_xbox.dll";
    /// What it calls the original.
    pub(in super::super) const ORIGINAL: &str = "amd_fidelityfx_loader_xbox_original.dll";
    /// `1`: TrueKeys owns keyboard/mouse. `0`: NEAT keeps them. Unset/`auto`: detect.
    pub(in super::super) const ENV: &str = "LARP_TRUEKEYS";
    const TOO_LARGE: u64 = 64 << 20;

    pub(in super::super) fn asked() -> Option<bool> {
        meant(&std::env::var(ENV).ok()?)
    }

    pub(in super::super) fn meant(value: &str) -> Option<bool> {
        match value.trim().to_ascii_lowercase().as_str() {
            "1" | "on" | "true" | "yes" => Some(true),
            "0" | "off" | "false" | "no" => Some(false),
            _ => None,
        }
    }

    /// TrueKeys in the game's folder: the DLL that stands in for the FidelityFX loader.
    pub(in super::super) fn stand_in(game_dir: &Path) -> Option<PathBuf> {
        if game_dir.as_os_str().is_empty() {
            return None;
        }
        let original = read(&game_dir.join(ORIGINAL))?;
        let path = game_dir.join(LOADER);
        let loader = read(&path)?;
        let its = || loader.windows(8).any(|part| part.eq_ignore_ascii_case(b"truekeys"));
        (loader != original && its()).then_some(path)
    }

    fn read(path: &Path) -> Option<Vec<u8>> {
        let there = fs::metadata(path).ok()?;
        if !there.is_file() || there.len() == 0 || there.len() > TOO_LARGE {
            return None;
        }
        fs::read(path).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truekeys_stand_in_detection_matches_tequila_rules() {
        let dir = std::env::temp_dir().join(format!("neat-truekeys-detect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(truekeys::LOADER), b"MZ stock").unwrap();
        assert!(truekeys::stand_in(&dir).is_none());
        fs::write(dir.join(truekeys::ORIGINAL), b"MZ stock").unwrap();
        assert!(truekeys::stand_in(&dir).is_none());
        fs::write(dir.join(truekeys::LOADER), b"MZ..truekeys.log..").unwrap();
        assert_eq!(truekeys::stand_in(&dir), Some(dir.join(truekeys::LOADER)));
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(truekeys::stand_in(Path::new("")), None);
        assert_eq!(truekeys::meant("1"), Some(true));
        assert_eq!(truekeys::meant("0"), Some(false));
        assert_eq!(truekeys::meant("auto"), None);
    }
}
