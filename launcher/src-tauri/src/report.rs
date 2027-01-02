//! 1-click anonymized "Report a problem" `.zip` bundler.
//!
//! Creates a self-contained diagnostic zip in `<base>/logs/reports/neat-report-<timestamp>.zip`
//! with strict privacy guarantees:
//! - Every text/JSON file passes through [`support::Anonymizer`] (stripping Windows/Linux
//!   usernames, `USERPROFILE`, `COMPUTERNAME`, configured paths, non-system drive folders,
//!   emails, hardware IDs, IPs, webhooks, tokens, and secrets).
//! - Only allowlisted diagnostic text files are collected: NEVER saves, memory dumps (`.dmp`),
//!   screenshots, or game/mod binaries (`.exe`, `.dll`, `.asi`, `.rpf`, `.pak`).
//! - Nothing is uploaded automatically; the archive stays local for the user to inspect or share.
//!
//! Adapted from Tequila v1.0.0 (`recompdev/tequila`, `launcher/src-tauri/src/report.rs`,
//! GPL-3.0-or-later).

use std::{
    collections::HashSet,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Value, json};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{
    bindings,
    config::Config,
    hardware::Hardware,
    native, pcsetup, process,
    support::Anonymizer,
    updater,
};

const FORMAT: u32 = 1;
const MOST_NATIVE_LOGS: usize = 4;
const MOST_REPORTS: usize = 10;
const LOG_MAX_BYTES: u64 = 512 * 1024;
const PREFIX: &str = "neat-report-";

/// Allowlisted third-party mod/runtime diagnostic logs & configs useful for troubleshooting.
/// Checked case-insensitively across NEAT, Native, Mods/Plugins, Logs, and Game directories.
const EXTRA_DIAGNOSTIC_FILES: &[&str] = &[
    // Streamline & DLSS
    "sl.log",
    "streamline.log",
    "nvngx_dlss.log",
    // Mod loaders & native mod compatibility plugins
    "vise.log",
    "vise.ini",
    "vicehook.log",
    "truekeys.log",
    "dinput8.log",
    "winmm.log",
    "reshade.log",
    "dynamicweatherseasons.log",
    "rain-fix.log",
    "variableweather.log",
];

#[derive(Debug, Serialize)]
pub struct ReportEntry {
    pub name: String,
    pub size: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub files: Vec<ReportEntry>,
    pub summary: String,
}

pub fn folder(base: &Path) -> PathBuf {
    base.join("logs").join("reports")
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn tail_text_of(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len == 0 {
        return None;
    }
    if len <= max_bytes {
        let mut bytes = Vec::with_capacity(len as usize);
        file.read_to_end(&mut bytes).ok()?;
        return Some(String::from_utf8_lossy(&bytes).into_owned());
    }
    file.seek(SeekFrom::End(-(max_bytes as i64))).ok()?;
    let mut bytes = Vec::with_capacity(max_bytes as usize);
    file.read_to_end(&mut bytes).ok()?;
    let lossy = String::from_utf8_lossy(&bytes);
    let body = lossy
        .split_once('\n')
        .map_or(lossy.as_ref(), |(_, rest)| rest);
    Some(format!(
        "[truncated to last {} KiB of {} KiB]\n{body}",
        max_bytes / 1024,
        len / 1024
    ))
}

fn clean_value(value: Value, anonymizer: &Anonymizer) -> Value {
    match value {
        Value::String(text) => Value::String(anonymizer.clean(&text)),
        Value::Array(list) => {
            Value::Array(list.into_iter().map(|v| clean_value(v, anonymizer)).collect())
        }
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, clean_value(v, anonymizer)))
                .collect(),
        ),
        other => other,
    }
}

fn hiding_folders(anonymizer: &Anonymizer, base: &Path, config: &Config) -> Anonymizer {
    let mut all = anonymizer.clone();
    all.short_paths = true;
    let mut add = |folder: Option<&Path>, placeholder: &'static str| {
        if let Some(folder) = folder.filter(|p| p.is_absolute()) {
            all.add_folder(&folder.to_string_lossy(), placeholder);
        }
    };
    add(Some(&config.paths.game_dir), "<GAME>");
    add(Some(&config.paths.data_dir), "<DATA>");
    add(Some(&config.paths.cache_dir), "<CACHE>");
    add(Some(&config.paths.shader_replace), "<SHADERS>");
    add(config.paths.larp_exe.parent(), "<NEAT>");
    add(config.paths.bindings.parent(), "<BINDINGS>");
    add(Some(base), "<NEAT>");
    all
}

struct BundleFiles {
    entries: Vec<(String, String)>,
}

impl BundleFiles {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn text(&mut self, name: impl Into<String>, content: &str, anonymizer: &Anonymizer) {
        let cleaned = anonymizer.clean(content);
        if !cleaned.is_empty() {
            self.entries.push((name.into(), cleaned));
        }
    }

    fn json(&mut self, name: impl Into<String>, value: Value, anonymizer: &Anonymizer) {
        let cleaned = clean_value(value, anonymizer);
        if let Ok(pretty) = serde_json::to_string_pretty(&cleaned) {
            self.entries.push((name.into(), pretty));
        }
    }
}

fn is_extra_diagnostic_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    EXTRA_DIAGNOSTIC_FILES.iter().any(|allowed| *allowed == lower)
}

fn list_allowlisted_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = read
        .flatten()
        .filter_map(|entry| {
            let ty = entry.file_type().ok()?;
            if !ty.is_file() {
                return None;
            }
            let name = entry.file_name();
            let name_str = name.to_str()?;
            is_extra_diagnostic_file(name_str).then(|| entry.path())
        })
        .collect();
    found.sort();
    found
}

fn collect_extra_logs(files: &mut BundleFiles, base: &Path, config: &Config, anonymizer: &Anonymizer) {
    let root = config
        .paths
        .larp_exe
        .parent()
        .filter(|p| p.is_absolute())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| base.to_path_buf());
    let mut places: Vec<(&'static str, PathBuf)> = vec![
        ("root", root.clone()),
        ("native", root.join("native")),
        ("native-plugins", root.join("native").join("plugins")),
        ("mods", root.join("mods")),
        ("plugins", root.join("plugins")),
        ("logs", base.join("logs")),
    ];
    if base != root {
        places.push(("launcher", base.to_path_buf()));
    }
    if config.paths.game_dir.is_absolute() {
        places.push(("game", config.paths.game_dir.clone()));
        places.push(("game-bin", config.paths.game_dir.join("bin")));
    }

    let mut seen_dirs: HashSet<PathBuf> = HashSet::new();
    let mut seen_files: HashSet<PathBuf> = HashSet::new();
    for (place, dir) in places {
        if !dir.is_dir() {
            continue;
        }
        let canon_dir = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !seen_dirs.insert(canon_dir) {
            continue;
        }
        for path in list_allowlisted_files(&dir) {
            let canon_file = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen_files.insert(canon_file) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(text) = tail_text_of(&path, LOG_MAX_BYTES) else {
                continue;
            };
            let safe_name = anonymizer.clean(name);
            files.text(format!("extras/{place}/{safe_name}"), &text, anonymizer);
        }
    }
}

fn collect_native_logs(files: &mut BundleFiles, base: &Path, config: &Config, anonymizer: &Anonymizer) {
    let mut dirs = vec![base.join("logs")];
    if let Some(root) = config.paths.larp_exe.parent().filter(|p| p.is_absolute()) {
        dirs.push(root.join("native").join("logs"));
        dirs.push(root.join("logs"));
    }
    let mut logs: Vec<(u64, PathBuf)> = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            let is_native_log = lower.ends_with(".log")
                && lower != "launcher.log"
                && (lower.starts_with("hustler")
                    || lower.starts_with("neat")
                    || lower.starts_with("native")
                    || lower.starts_with("larp"));
            if !is_native_log {
                continue;
            }
            let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen.insert(canon) {
                continue;
            }
            let mtime = fs::metadata(&path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            logs.push((mtime, path));
        }
    }
    logs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (_, path) in logs.into_iter().take(MOST_NATIVE_LOGS) {
        if let Some(name) = path.file_name().and_then(|n| n.to_str())
            && let Some(text) = tail_text_of(&path, LOG_MAX_BYTES)
        {
            files.text(format!("native/{}", anonymizer.clean(name)), &text, anonymizer);
        }
    }
}

/// Lists filenames only (never binary contents) of installed mods/plugins for crash triage.
fn installed_mod_names(config: &Config) -> Vec<String> {
    let Some(root) = config.paths.larp_exe.parent().filter(|p| p.is_absolute()) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for (prefix, dir) in [
        ("mods", root.join("mods")),
        ("native/plugins", root.join("native").join("plugins")),
    ] {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                names.push(format!("{prefix}/{name}"));
            }
        }
    }
    names.sort();
    names
}

fn prune_old_reports(dir: &Path) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut reports: Vec<(u64, PathBuf)> = read
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            if !name.starts_with(PREFIX) || !name.ends_with(".zip") {
                return None;
            }
            let mtime = entry
                .metadata()
                .ok()?
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_secs();
            Some((mtime, path))
        })
        .collect();
    reports.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, old) in reports.into_iter().skip(MOST_REPORTS) {
        let _ = fs::remove_file(old);
    }
}

pub fn create(
    base: &Path,
    config: &Config,
    hardware: &Hardware,
    checks: &[pcsetup::Check],
    build_id: &str,
    anonymizer: &Anonymizer,
) -> Result<Report> {
    let anon = hiding_folders(anonymizer, base, config);
    let mut files = BundleFiles::new();

    let launch_env = process::launch_env_snapshot(&config.launch);
    let native_present = config
        .paths
        .larp_exe
        .parent()
        .is_some_and(native::present);
    let mods = installed_mod_names(config);

    let vram_gib = hardware
        .vram_bytes
        .map(|b| ((b as f64 / (1u64 << 30) as f64) * 10.0).round() / 10.0);
    let rebar_label = match hardware.rebar {
        Some(true) => "On",
        Some(false) => "Off",
        None => "Unknown / non-NVIDIA",
    };

    let mut summary = String::new();
    summary.push_str(&format!(
        "NEAT v{} (build {})\n",
        updater::CURRENT_VERSION,
        build_id
    ));
    summary.push_str(&format!("OS: {}\n", hardware.os));
    summary.push_str(&format!(
        "GPU: {} ({})\n",
        hardware.gpu.as_deref().unwrap_or("Unknown"),
        vram_gib
            .map(|g| format!("{g:.1} GiB VRAM"))
            .unwrap_or_else(|| "VRAM unknown".into())
    ));
    summary.push_str(&format!(
        "CPU threads: {} | Resizable BAR: {} | Monitors: {} | Native: {}\n",
        hardware.logical_cores,
        rebar_label,
        hardware.monitors.len(),
        if native_present { "present" } else { "missing" }
    ));
    let check_issues: Vec<String> = checks
        .iter()
        .filter(|c| !matches!(c.status, pcsetup::Status::Ok | pcsetup::Status::Info))
        .map(|c| format!("- {}: {}", c.title, c.detail))
        .collect();
    if !check_issues.is_empty() {
        summary.push_str("PC Setup warnings:\n");
        for issue in &check_issues {
            summary.push_str(issue);
            summary.push('\n');
        }
    }
    if !mods.is_empty() {
        summary.push_str(&format!("Installed mods ({}): {}\n", mods.len(), mods.join(", ")));
    }
    let clean_summary = anon.clean(&summary);
    files.text("summary.txt", &clean_summary, &anon);

    let system_json = json!({
        "format": FORMAT,
        "version": updater::CURRENT_VERSION,
        "buildId": build_id,
        "nativePresent": native_present,
        "hardware": hardware,
        "checks": checks,
        "launchOptions": &config.launch,
        "launchEnv": launch_env,
        "mods": mods,
    });
    files.json("system.json", system_json, &anon);

    if config.paths.data_dir.is_dir() {
        let settings_ini = config.paths.data_dir.join("settings.ini");
        if let Some(text) = tail_text_of(&settings_ini, LOG_MAX_BYTES) {
            files.text("settings.ini", &text, &anon);
        }
        let crashes_log = config.paths.data_dir.join("crashes.log");
        if let Some(text) = tail_text_of(&crashes_log, LOG_MAX_BYTES) {
            files.text("crashes.log", &text, &anon);
        }
    }

    let bindings_path = bindings::resolve_path(&config.paths.bindings, &config.paths.game_dir, base);
    if let Some(text) = tail_text_of(&bindings_path, LOG_MAX_BYTES) {
        files.text("bindings.ini", &text, &anon);
    }

    let launcher_log = base.join("logs").join("launcher.log");
    if let Some(text) = tail_text_of(&launcher_log, LOG_MAX_BYTES) {
        files.text("launcher.log", &text, &anon);
    }

    collect_native_logs(&mut files, base, config, &anon);
    collect_extra_logs(&mut files, base, config, &anon);

    let reports_dir = folder(base);
    fs::create_dir_all(&reports_dir)
        .with_context(|| format!("Creating reports folder {}", reports_dir.display()))?;

    let stamp = now_secs();
    let name = format!("{PREFIX}{stamp}.zip");
    let zip_path = reports_dir.join(&name);

    let file = fs::File::create(&zip_path)
        .with_context(|| format!("Creating problem report {}", zip_path.display()))?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let mut manifest = Vec::with_capacity(files.entries.len());
    for (entry_name, content) in &files.entries {
        writer
            .start_file(entry_name, options)
            .with_context(|| format!("Writing {entry_name} into report zip"))?;
        writer.write_all(content.as_bytes())?;
        manifest.push(ReportEntry {
            name: entry_name.clone(),
            size: content.len(),
        });
    }
    writer.finish()?;

    prune_old_reports(&reports_dir);

    let size = fs::metadata(&zip_path).map_or(0, |m| m.len());
    Ok(Report {
        name,
        path: zip_path.display().to_string(),
        size,
        files: manifest,
        summary: clean_summary,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use zip::ZipArchive;

    use super::*;
    use crate::hardware::MonitorInfo;

    #[test]
    fn report_zip_anonymizes_every_file_and_excludes_saves_dumps_and_binaries() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("neat-base");
        let game = temp.path().join("PrivateUserGameDump");
        let data = temp.path().join("PrivateData");
        let cache = temp.path().join("PrivateCache");
        let logs = base.join("logs");
        let mods = base.join("mods");
        fs::create_dir_all(&logs).unwrap();
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(data.join("7952987A").join("saves")).unwrap();
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&mods).unwrap();

        // Legitimate diagnostic files containing sensitive strings that must be anonymized
        fs::write(
            logs.join("launcher.log"),
            "Started by JaneDoe on JANE-WORKSTATION from C:\\Users\\JaneDoe\\NEAT\nAuthorization: Bearer secret-jwt-123\nEmail: jane@private.org IP: 192.168.50.10\n",
        )
        .unwrap();
        fs::write(
            logs.join("hustler-2026.log"),
            "hustler_pc: loaded from C:\\Users\\JaneDoe\\PrivateGame\\game.exe\n",
        )
        .unwrap();
        fs::write(data.join("settings.ini"), "upscaler = dlss\n").unwrap();
        fs::write(mods.join("truekeys.log"), "TrueKeys active for JaneDoe\n").unwrap();

        // Forbidden files that must NEVER appear in the zip
        fs::write(data.join("7952987A").join("saves").join("slot0.sav"), b"PRIVATE SAVE DATA").unwrap();
        fs::write(logs.join("crash.dmp"), b"MEMORY DUMP BYTES").unwrap();
        fs::write(logs.join("screenshot.png"), b"PNG BYTES").unwrap();
        fs::write(game.join("game_scarlett_master.exe"), b"MZ GAME BINARY").unwrap();
        fs::write(mods.join("some_mod.dll"), b"MZ MOD BINARY").unwrap();
        fs::write(mods.join("optiscaler.log"), b"should not be bundled").unwrap();

        let mut cfg = Config::default();
        cfg.paths.game_dir = game.clone();
        cfg.paths.data_dir = data.clone();
        cfg.paths.cache_dir = cache.clone();
        cfg.paths.larp_exe = base.join("neat.exe");

        let hw = Hardware {
            gpu: Some("NVIDIA GeForce RTX 4090".into()),
            display_width: Some(3840),
            display_height: Some(2160),
            vram_bytes: Some(24 << 30),
            logical_cores: 16,
            os: "Windows 11 · 10.0.26100".into(),
            monitors: vec![MonitorInfo {
                index: 1,
                name: "Primary".into(),
                width: 3840,
                height: 2160,
                primary: true,
            }],
            rebar: Some(true),
            smt_tip: None,
        };

        let mut anon = Anonymizer::new(Some(r"C:\Users\JaneDoe"), Some("JaneDoe"));
        anon.add_name("JANE-WORKSTATION", "<PC>");

        let report = create(&base, &cfg, &hw, &[], "test-build", &anon).unwrap();
        assert!(report.size > 0);
        assert!(report.name.starts_with("neat-report-") && report.name.ends_with(".zip"));

        let mut archive = ZipArchive::new(fs::File::open(&report.path).unwrap()).unwrap();
        let mut names = Vec::new();
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).unwrap();
            let name = f.name().unwrap().into_owned();
            let mut body = String::new();
            f.read_to_string(&mut body).unwrap();
            for forbidden in [
                "JaneDoe",
                "JANE-WORKSTATION",
                "secret-jwt-123",
                "jane@private.org",
                "192.168.50.10",
                "PRIVATE SAVE DATA",
                "MEMORY DUMP BYTES",
                "MZ GAME BINARY",
                "MZ MOD BINARY",
            ] {
                assert!(
                    !body.contains(forbidden),
                    "leaked {forbidden:?} in zip entry {name}:\n{body}"
                );
            }
            names.push(name);
        }

        assert!(names.contains(&"summary.txt".to_owned()));
        assert!(names.contains(&"system.json".to_owned()));
        assert!(names.contains(&"settings.ini".to_owned()));
        assert!(names.contains(&"launcher.log".to_owned()));
        assert!(names.contains(&"native/hustler-2026.log".to_owned()));
        assert!(names.contains(&"extras/mods/truekeys.log".to_owned()));

        // Forbidden files must never be bundled
        assert!(!names.iter().any(|n| n.ends_with(".sav") || n.ends_with(".dmp") || n.ends_with(".png") || n.ends_with(".exe") || n.ends_with(".dll")));
        assert!(!names.iter().any(|n| n.contains("optiscaler")));
    }

    #[test]
    fn retention_cap_prunes_oldest_report_zips() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        for i in 0..14 {
            fs::write(dir.join(format!("{PREFIX}{:04}.zip", 1000 + i)), b"zip").unwrap();
        }
        prune_old_reports(dir);
        let remaining: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
        assert_eq!(remaining.len(), MOST_REPORTS);
    }
}
