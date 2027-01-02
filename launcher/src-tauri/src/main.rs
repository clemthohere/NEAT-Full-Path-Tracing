#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bindings;
mod cache;
mod config;
mod hardware;
mod journal;
mod mods;
mod native;
#[cfg(test)]
mod parity;
mod pcsetup;
mod process;
mod report;
mod runtimes;
mod settings;
mod support;
mod trophies;
mod updater;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
};

use anyhow::{Context, Result, ensure};
use config::{Config, LaunchOptions, validate_path};
use serde::{Deserialize, Serialize};
use settings::Values;
use tauri::{AppHandle, Listener, Manager, State, WindowEvent, async_runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

#[derive(Clone)]
struct Launcher {
    base: PathBuf,
    operations: Arc<Mutex<()>>,
    settings_io: Arc<Mutex<()>>,
    /// What went wrong when the version before an update was put back.
    unfinished: Option<String>,
    /// What went wrong when the older launcher's folder was taken over.
    takeover: Option<String>,
    /// The config that is there could be neither read nor copied.
    config_unkept: Arc<AtomicBool>,
    runner: process::Runner,
}

type Reply<T> = std::result::Result<T, String>;

fn reply<T>(result: Result<T>) -> Reply<T> {
    result.map_err(|error| format!("{error:#}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    app_version: String,
    updates_enabled: bool,
    native_missing: bool,
    config: Config,
    config_path: PathBuf,
    default_launch: LaunchOptions,
    default_settings: Values,
    definitions: Vec<settings::Definition>,
    notice: Option<String>,
}

#[tauri::command]
fn bootstrap(state: State<'_, Launcher>) -> Bootstrap {
    let config::Opened { config, notice, unkept } = Config::open(&state.base);
    state.config_unkept.store(unkept, Relaxed);
    let notice = [state.unfinished.clone(), state.takeover.clone(), notice].into_iter().flatten().reduce(|all, one| format!("{all}\n{one}"));
    Bootstrap {
        app_version: updater::CURRENT_VERSION.to_owned(),
        updates_enabled: !updater::REPO.is_empty(),
        native_missing: updater::native_missing(),
        config,
        config_path: state.base.join("launcher-config.json"),
        default_launch: LaunchOptions::default(),
        default_settings: settings::default_values(),
        definitions: settings::definitions(),
        notice,
    }
}

/// Every session there is, the oldest first.
#[tauri::command]
async fn sessions(state: State<'_, Launcher>) -> Reply<Vec<journal::Session>> {
    let (base, io) = (state.base.clone(), state.settings_io.clone());
    async_runtime::spawn_blocking(move || {
        let _io = io.lock().unwrap();
        reply(journal::read(&base))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn load_setups(state: State<'_, Launcher>) -> Reply<Vec<journal::Setup>> {
    reply(journal::load_setups(&state.base))
}

#[tauri::command]
fn save_setups(state: State<'_, Launcher>, setups: Vec<journal::Setup>) -> Reply<()> {
    let _io = state.settings_io.lock().unwrap();
    reply(journal::save_setups(&state.base, &setups))
}

#[tauri::command]
fn hardware_info() -> hardware::Hardware {
    hardware::detect()
}

#[tauri::command]
fn check_path(key: String, path: PathBuf) -> Reply<()> {
    reply(validate_path(&key, &path))
}

#[tauri::command]
fn save_config(state: State<'_, Launcher>, config: Config) -> Reply<()> {
    let _lock = state.settings_io.lock().unwrap();
    reply((|| {
        if state.config_unkept.load(Relaxed) {
            // (It may be free by now.)
            Config::keep(&state.base).context("Not saved: the launcher-config.json that is there can be neither read nor copied")?;
            state.config_unkept.store(false, Relaxed);
        }
        config.save(&state.base)
    })())
}

#[tauri::command]
fn load_settings(state: State<'_, Launcher>, data_dir: PathBuf) -> Reply<Values> {
    let _lock = state.settings_io.lock().unwrap();
    reply(config::data_dir(&data_dir).and_then(|dir| settings::load_or_seed(&dir)))
}

#[tauri::command]
fn load_console_defaults(data_dir: PathBuf) -> Reply<Values> {
    reply(config::data_dir(&data_dir).map(|dir| settings::load_console_defaults(&dir)))
}

#[tauri::command]
fn save_settings(state: State<'_, Launcher>, data_dir: PathBuf, changes: Values) -> Reply<Values> {
    let _lock = state.settings_io.lock().unwrap();
    reply(config::data_dir(&data_dir).and_then(|dir| settings::save(&dir, &changes)))
}

#[tauri::command]
fn chosen_resolution(state: State<'_, Launcher>, data_dir: PathBuf) -> Reply<Option<String>> {
    let _lock = state.settings_io.lock().unwrap();
    reply(config::data_dir(&data_dir).and_then(|dir| settings::chosen_resolution(&dir)))
}

#[tauri::command]
fn load_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
) -> Reply<bindings::BindingsPayload> {
    let _lock = state.settings_io.lock().unwrap();
    let target = bindings::resolve_path(&bindings_path, &game_dir, &state.base);
    reply(bindings::load(&target))
}

#[tauri::command]
fn save_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
    before: bindings::Bindings,
    after: bindings::Bindings,
) -> Reply<bindings::BindingsPayload> {
    let _lock = state.settings_io.lock().unwrap();
    let target = bindings::resolve_path(&bindings_path, &game_dir, &state.base);
    reply(bindings::save(&target, &before, &after))
}

#[tauri::command]
fn reset_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
) -> Reply<bindings::BindingsPayload> {
    let _lock = state.settings_io.lock().unwrap();
    let target = bindings::resolve_path(&bindings_path, &game_dir, &state.base);
    reply(bindings::reset(&target))
}

#[tauri::command]
fn start_process(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    kind: process::Kind,
    changes: Values,
) -> Reply<()> {
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| "Runtime installation is in progress".to_owned())?;
    // (Tried again: there may be room by now. It costs nothing where there is nothing to put back.)
    reply(updater::recover_installation())?;
    let _settings = state.settings_io.lock().unwrap();
    reply(state.runner.start(app, &state.base, config, kind, changes))
}

#[tauri::command]
fn stop_process(state: State<'_, Launcher>) -> Reply<()> {
    reply(state.runner.stop())
}

#[tauri::command]
async fn runtime_status(larp_exe: PathBuf) -> Reply<Vec<runtimes::Status>> {
    async_runtime::spawn_blocking(move || {
        let root = process::runtime_dir(&larp_exe).ok();
        runtimes::list(root.as_deref())
    })
    .await
    .map_err(|error| error.to_string())
}

fn runtime_operation(
    state: &Launcher,
    exe: &Path,
    action: impl FnOnce(&Path) -> Result<()>,
) -> Result<Vec<runtimes::Status>> {
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| anyhow::anyhow!("An installation is already in progress"))?;
    ensure!(
        !state.runner.busy(),
        "Stop the game before installing runtimes"
    );
    let root = process::runtime_dir(exe)?;
    action(&root)?;
    Ok(runtimes::list(Some(&root)))
}

#[tauri::command]
async fn install_runtimes(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: Option<String>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            runtimes::install(&app, root, id.as_deref())
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn import_runtime(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: String,
    files: Vec<PathBuf>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            runtimes::import(&app, root, &id, &files)
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn check_update() -> Reply<updater::UpdateInfo> {
    async_runtime::spawn_blocking(|| reply(updater::check()))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
) -> Reply<updater::UpdateInfo> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let _operation = state
                .operations
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Another installation or update is already in progress"))?;
            ensure!(
                !state.runner.busy(),
                "Stop the game before installing an update"
            );
            updater::install_and_restart(&app, &larp_exe)
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn list_releases() -> Reply<Vec<updater::ReleaseEntry>> {
    async_runtime::spawn_blocking(|| reply(updater::list_releases()))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_release(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    tag: String,
    asset_url: String,
    checksums_url: String,
) -> Reply<updater::UpdateInfo> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let _operation = state
                .operations
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Another installation or update is already in progress"))?;
            ensure!(
                !state.runner.busy(),
                "Stop the game before switching versions"
            );
            updater::install_release(&app, &larp_exe, tag, asset_url, checksums_url)
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// External setup links the launcher may open. Only these fixed URLs are accepted.
const COMMUNITY_LINKS: &[(&str, &str)] = &[
    ("nvidia-driver", "https://www.nvidia.com/en-us/geforce/drivers/"),
    ("fork-github", "https://github.com/clemthohere/NEAT-Xbox-compatibility-layer"),
    ("releases", "https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases"),
    ("report", "https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/issues"),
];

/// The folder `whiskey.exe` runs from (its runtimes, the MFG ini), or the
/// launcher's own folder when whiskey.exe is not chosen yet.
fn runtime_root(state: &Launcher, config: &Config) -> PathBuf {
    process::runtime_dir(&config.paths.larp_exe).unwrap_or_else(|_| state.base.clone())
}

#[tauri::command]
async fn pc_checks(state: State<'_, Launcher>, config: Config, texture: String) -> Reply<Vec<pcsetup::Check>> {
    let root = runtime_root(&state, &config);
    async_runtime::spawn_blocking(move || pcsetup::run_checks(&config, &root, &texture))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn pc_fix(state: State<'_, Launcher>, config: Config, id: String) -> Reply<String> {
    let root = runtime_root(&state, &config);
    let result = async_runtime::spawn_blocking(move || pcsetup::apply(&id, &config, &root))
        .await
        .map_err(|error| error.to_string())?;
    reply(result)
}

#[tauri::command]
fn find_saves(data_dir: PathBuf, extra: Option<PathBuf>) -> Vec<pcsetup::SaveSource> {
    pcsetup::find_saves(&data_dir, extra.as_deref())
}

#[tauri::command]
fn import_saves(state: State<'_, Launcher>, source: PathBuf, data_dir: PathBuf) -> Reply<String> {
    let _settings = state.settings_io.lock().unwrap();
    if state.runner.busy() {
        return Err("Stop the game before importing saves.".into());
    }
    reply(pcsetup::import_saves(&source, &data_dir))
}

#[tauri::command]
fn open_link(name: String) -> Reply<()> {
    reply((|| {
        let url = COMMUNITY_LINKS
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, url)| *url)
            .context("Unknown link")?;
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(url)
            .spawn()
            .context("Opening the link in your browser")?;
        Ok(())
    })())
}

#[tauri::command]
fn open_logs(state: State<'_, Launcher>) -> Reply<()> {
    reply((|| {
        let logs = state.base.join("logs");
        fs::create_dir_all(&logs).context("Creating the logs folder")?;
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(logs)
            .spawn()
            .context("Opening the logs folder")?;
        Ok(())
    })())
}

#[tauri::command]
async fn create_problem_report(
    state: State<'_, Launcher>,
    config: Config,
    texture: String,
) -> Reply<report::Report> {
    let base = state.base.clone();
    let root = runtime_root(&state, &config);
    async_runtime::spawn_blocking(move || {
        let hw = hardware::detect();
        let checks = pcsetup::run_checks(&config, &root, &texture);
        let anon = support::Anonymizer::from_env();
        reply(report::create(
            &base,
            &config,
            &hw,
            &checks,
            env!("WHISKEY_BUILD_ID"),
            &anon,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn open_reports_folder(state: State<'_, Launcher>) -> Reply<()> {
    reply((|| {
        let dir = report::folder(&state.base);
        fs::create_dir_all(&dir).context("Creating the reports folder")?;
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(dir)
            .spawn()
            .context("Opening the reports folder")?;
        Ok(())
    })())
}

/// Strip the Windows verbatim `\\?\` prefix returned by `canonicalize()` so ShellLink targets stay clean.
#[cfg(windows)]
fn strip_verbatim(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Creates a Windows `.lnk` shortcut at `link_path` pointing to `target_exe` with `args`.
/// Adapted from Tequila v1.0.0 (`b61ebad` / `808c018`, GPL-3.0-or-later).
#[cfg(windows)]
fn create_shortcut_at(link_path: &Path, target_exe: &Path, args: &str) -> Result<()> {
    let link = link_path.to_path_buf();
    let target = strip_verbatim(&target_exe.canonicalize().unwrap_or_else(|_| target_exe.to_path_buf()));
    let arguments = args.to_owned();
    std::thread::spawn(move || -> Result<()> {
        use std::os::windows::ffi::OsStrExt;
        use windows::{
            Win32::{
                System::Com::{
                    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance,
                    CoInitializeEx, CoUninitialize, IPersistFile,
                },
                UI::Shell::{IShellLinkW, ShellLink},
            },
            core::{Interface, PCWSTR},
        };
        let to_wide = |s: &std::ffi::OsStr| -> Vec<u16> {
            s.encode_wide().chain(Some(0)).collect()
        };
        let target_w = to_wide(target.as_os_str());
        let args_w = to_wide(std::ffi::OsStr::new(&arguments));
        let desc_w = to_wide(std::ffi::OsStr::new("Launch NEAT directly into the game"));
        let work_dir = target.parent().unwrap_or_else(|| Path::new(""));
        let work_w = to_wide(work_dir.as_os_str());
        let link_w = to_wide(link.as_os_str());
        // SAFETY: dedicated STA COM thread creates ShellLink, writes `.lnk`, and uninitializes COM.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .context("Initializing COM for shortcut creation")?;
            let result = (|| -> Result<()> {
                let shell_link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                        .context("Creating Windows ShellLink object")?;
                shell_link
                    .SetPath(PCWSTR(target_w.as_ptr()))
                    .context("Setting shortcut target")?;
                shell_link
                    .SetArguments(PCWSTR(args_w.as_ptr()))
                    .context("Setting shortcut arguments")?;
                shell_link
                    .SetDescription(PCWSTR(desc_w.as_ptr()))
                    .context("Setting shortcut description")?;
                if !work_dir.as_os_str().is_empty() {
                    shell_link
                        .SetWorkingDirectory(PCWSTR(work_w.as_ptr()))
                        .context("Setting shortcut working directory")?;
                }
                shell_link
                    .SetIconLocation(PCWSTR(target_w.as_ptr()), 0)
                    .context("Setting shortcut icon")?;
                let persist: IPersistFile = shell_link
                    .cast()
                    .context("Querying IPersistFile on ShellLink")?;
                persist
                    .Save(PCWSTR(link_w.as_ptr()), true)
                    .with_context(|| format!("Saving shortcut to {}", link.display()))?;
                Ok(())
            })();
            CoUninitialize();
            result
        }
    })
    .join()
    .map_err(|_| anyhow::anyhow!("Shortcut thread panicked"))?
}

#[cfg(not(windows))]
fn create_shortcut_at(_link_path: &Path, _target_exe: &Path, _args: &str) -> Result<()> {
    anyhow::bail!("Desktop shortcuts are only supported on Windows")
}

#[tauri::command]
fn create_direct_shortcut(app: AppHandle) -> Reply<String> {
    reply((|| {
        let desktop = app
            .path()
            .desktop_dir()
            .or_else(|_| {
                std::env::var_os("USERPROFILE")
                    .map(|p| PathBuf::from(p).join("Desktop"))
                    .context("Could not locate your Desktop folder")
            })
            .context("Locating Desktop folder")?;
        ensure!(desktop.is_dir(), "Desktop folder does not exist: {}", desktop.display());
        let exe = std::env::current_exe().context("Locating neat-launcher.exe")?;
        let link = desktop.join("NEAT (Direct Play).lnk");
        create_shortcut_at(&link, &exe, "--play")?;
        Ok(link.display().to_string())
    })())
}

#[tauri::command]
async fn cache_storage_stats(cache_dir: PathBuf, larp_exe: PathBuf) -> Reply<cache::CacheStorageStats> {
    let result = async_runtime::spawn_blocking(move || cache::stats(&cache_dir, larp_exe.parent()))
        .await
        .map_err(|error| error.to_string())?;
    reply(result)
}

/// Whether the next start of the game is a slow one, and why.
#[tauri::command]
async fn slow_start(cache_dir: PathBuf, larp_exe: PathBuf) -> Option<native::Slow> {
    async_runtime::spawn_blocking(move || native::slow_start(larp_exe.parent()?, &cache_dir, pcsetup::is_driver)).await.ok()?
}

#[tauri::command]
async fn clear_cache(
    state: State<'_, Launcher>,
    cache_dir: PathBuf,
    larp_exe: PathBuf,
    data_dir: PathBuf,
    scope: String,
) -> Reply<cache::ClearCacheResult> {
    if state.runner.is_active() {
        return Err("Stop the active NEAT process before clearing caches.".into());
    }
    let result = async_runtime::spawn_blocking(move || {
        // (Another launcher may have started the game.)
        let _alone = process::keep_game_out(&data_dir)?;
        cache::clear(&cache_dir, larp_exe.parent(), &scope)
    })
    .await
    .map_err(|error| error.to_string())?;
    reply(result)
}

#[tauri::command]
fn open_folder(path: PathBuf) -> Reply<()> {
    reply((|| {
        let abs = config::absolute(&path)?;
        let dir = if abs.is_dir() {
            abs
        } else if abs.is_file() {
            abs.parent()
                .context("This file has no parent folder")?
                .to_owned()
        } else if let Some(parent) = abs.parent().filter(|p| p.is_dir()) {
            parent.to_owned()
        } else {
            anyhow::bail!("Folder does not exist: {}", abs.display());
        };
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(&dir)
            .spawn()
            .with_context(|| format!("Opening {}", dir.display()))?;
        Ok(())
    })())
}

/// NEAT's license, a text without an ending that Windows would know, in the editor of Windows.
#[tauri::command]
fn open_license(state: State<'_, Launcher>, larp_exe: PathBuf) -> Reply<()> {
    reply((|| {
        let license = process::runtime_dir(&larp_exe).unwrap_or_else(|_| state.base.clone()).join("LICENSE");
        ensure!(license.is_file(), "There is no LICENSE in {}", license.parent().unwrap_or(&license).display());
        let editor = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("notepad.exe");
        process::command(editor)
            .arg(&license)
            .spawn()
            .with_context(|| format!("Opening {}", license.display()))?;
        Ok(())
    })())
}

/// The build's identity (`build.rs`), kept in the executable as
/// `WHISKEY-BUILD-ID:<id>;` for scripts/build-release.ps1 to check.
#[used]
static BUILD_ID: &str = concat!("WHISKEY-BUILD-ID:", env!("WHISKEY_BUILD_ID"), ";");

/// `--play`, behind the program's own name: the game starts with the saved settings, without the launcher's window (for a shortcut, or Steam).
/// (From Tequila, as what belongs to it below.)
fn wants_play(args: impl IntoIterator<Item = std::ffi::OsString>) -> bool {
    args.into_iter().skip(1).any(|arg| arg.eq_ignore_ascii_case("--play"))
}

/// How the game ended, from what the runner says of it (`process-status`); nothing while it runs.
fn play_ended(payload: &str) -> Option<Result<()>> {
    #[derive(Deserialize)]
    struct Said {
        active: bool,
        failed: bool,
        message: String,
    }
    let said: Said = serde_json::from_str(payload).ok()?;
    (!said.active).then(|| if said.failed { Err(anyhow::anyhow!(said.message)) } else { Ok(()) })
}

/// Returns once the game has ended: its output comes through this process, and Steam counts the time for as long as this one runs.
fn play_saved(app: &AppHandle) -> Result<()> {
    let state = app.state::<Launcher>();
    let (send, ended) = mpsc::channel();
    app.listen("process-status", move |event| {
        if let Some(end) = play_ended(event.payload()) {
            let _ = send.send(end);
        }
    });
    let start = || {
        let config = Config::load(&state.base)?;
        updater::recover_installation()?;
        state.runner.start(app.clone(), &state.base, config, process::Kind::Play, Values::new())
    };
    start().context("The game could not be started. Open the launcher without --play to check its settings")?;
    ended.recv().context("The game is no longer watched")?
}

/// `--play` from its start to its end, not on the main thread, which the message box needs.
fn play_and_exit(app: &AppHandle) {
    let result = play_saved(app);
    if let Err(error) = &result {
        app.dialog().message(format!("{error:#}")).title("NEAT").kind(MessageDialogKind::Error).blocking_show();
    }
    app.exit(i32::from(result.is_err()));
}

#[cfg(test)]
mod play_tests {
    use super::*;

    #[test]
    fn the_word_is_found_behind_the_programs_name_only() {
        let wants = |args: &[&str]| wants_play(args.iter().map(std::ffi::OsString::from));
        assert!(wants(&["neat-launcher.exe", "--play"]) && wants(&["neat-launcher.exe", "--other", "--PLAY"]));
        for args in [&[][..], &["neat-launcher.exe"], &["--play"], &["neat-launcher.exe", "play"], &["neat-launcher.exe", "--player"], &["neat-launcher.exe", "--play=1"]] {
            assert!(!wants(args), "{args:?}");
        }
    }

    #[test]
    fn it_waits_for_the_games_end_and_says_what_went_wrong() {
        let said = |active: bool, failed: bool| format!(r#"{{"kind":"play","active":{active},"message":"why","done":null,"total":null,"failed":{failed}}}"#);
        assert!(play_ended(&said(true, false)).is_none() && play_ended("null").is_none());
        assert!(play_ended(&said(false, false)).unwrap().is_ok());
        assert_eq!(play_ended(&said(false, true)).unwrap().unwrap_err().to_string(), "why");
    }

    #[cfg(windows)]
    #[test]
    fn creates_direct_launch_lnk_file() {
        let dir = tempfile::tempdir().unwrap();
        let lnk = dir.path().join("NEAT (Direct Play).lnk");
        let exe = std::env::current_exe().unwrap();
        let expected = strip_verbatim(&exe.canonicalize().unwrap());
        create_shortcut_at(&lnk, &exe, "--play").unwrap();
        let meta = fs::metadata(&lnk).unwrap();
        assert!(meta.is_file() && meta.len() > 64);

        let lnk_clone = lnk.clone();
        let (resolved_path, resolved_args) = std::thread::spawn(move || {
            use std::os::windows::ffi::OsStrExt;
            use windows::{
                Win32::{
                    Storage::FileSystem::WIN32_FIND_DATAW,
                    System::Com::{
                        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance,
                        CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ,
                    },
                    UI::Shell::{IShellLinkW, ShellLink},
                },
                core::{Interface, PCWSTR},
            };
            let lnk_w: Vec<u16> = lnk_clone.as_os_str().encode_wide().chain(Some(0)).collect();
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
                let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                let persist: IPersistFile = sl.cast().unwrap();
                persist.Load(PCWSTR(lnk_w.as_ptr()), STGM_READ).unwrap();
                let mut path_buf = [0u16; 1024];
                let mut find_data = WIN32_FIND_DATAW::default();
                let mut args_buf = [0u16; 256];
                sl.GetPath(&mut path_buf, &mut find_data, 0).unwrap();
                sl.GetArguments(&mut args_buf).unwrap();
                CoUninitialize();
                let to_str = |buf: &[u16]| {
                    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    String::from_utf16_lossy(&buf[..len])
                };
                (to_str(&path_buf), to_str(&args_buf))
            }
        })
        .join()
        .unwrap();
        assert_eq!(resolved_args, "--play");
        assert!(
            !resolved_path.starts_with(r"\\?\")
                && resolved_path.eq_ignore_ascii_case(&expected.display().to_string()),
            "got {resolved_path:?}, expected {:?}",
            expected.display()
        );
    }
}

fn main() {
    std::hint::black_box(BUILD_ID);
    let play = wants_play(std::env::args_os());
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            // (Not a reason to end: without a window nobody would learn why.)
            let unfinished = updater::recover_installation().err().map(|error| {
                format!(
                    "The last update was cut short, and the version before it could not be put back yet: {error:#}.\n\
                     Make room on this drive and start the launcher again; Play and Update wait for that. If it does not help, extract the whole \
                     neat-win64.zip into this folder again and delete the folder .neat-rollback there."
                )
            });
            updater::cleanup_old_launcher();
            // (Older versions took such a folder, whoever's it was. Only who has the launcher's own data there goes on with it.)
            let user_data = Path::new("F:/UserData");
            let ours = |name: &str| user_data.join(name).join("launcher-config.json").is_file();
            let portable = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_owned))
                .filter(|dir| dir.join("launcher-config.json").is_file());
            let (base, legacy_base) = if let Some(dir) = portable {
                (dir, None)
            } else if ours("neat-launcher") || ours("whiskey-launcher") {
                (
                    user_data.join("neat-launcher"),
                    Some(user_data.join("whiskey-launcher")),
                )
            } else {
                let dir = app.path().app_config_dir()?;
                let legacy = dir.parent().map(|p| p.join("app.whiskey.launcher"));
                (dir, legacy)
            };
            let takeover = config::migrate_legacy_base(&base, legacy_base.as_deref()).err().map(|error| format!("{error:#}"));
            let webview_data = base.join("webview");
            fs::create_dir_all(&webview_data)?;
            app.manage(Launcher {
                base,
                operations: Arc::default(),
                settings_io: Arc::default(),
                unfinished,
                takeover,
                config_unkept: Arc::default(),
                runner: process::Runner::default(),
            });
            if play {
                let app = app.handle().clone();
                std::thread::Builder::new().name("play".into()).spawn(move || play_and_exit(&app))?;
                return Ok(());
            }
            let window = &app.config().app.windows[0];
            tauri::WebviewWindowBuilder::from_config(app, window)?
                .data_directory(webview_data)
                .build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(event, WindowEvent::CloseRequested { .. }) {
                let _ = window.state::<Launcher>().runner.leave();
            }
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            hardware_info,
            sessions,
            load_setups,
            save_setups,
            check_path,
            save_config,
            load_settings,
            load_console_defaults,
            save_settings,
            chosen_resolution,
            load_bindings,
            save_bindings,
            reset_bindings,
            start_process,
            stop_process,
            runtime_status,
            install_runtimes,
            import_runtime,
            check_update,
            install_update,
            list_releases,
            install_release,
            open_logs,
            create_problem_report,
            open_reports_folder,
            create_direct_shortcut,
            open_folder,
            open_license,
            cache_storage_stats,
            slow_start,
            clear_cache,
            open_link,
            pc_checks,
            pc_fix,
            find_saves,
            import_saves,
            mods::list_mods,
            mods::set_mod_enabled,
            mods::install_mods,
            mods::remove_mod,
            mods::move_mod,
            mods::set_overlay_enabled,
            mods::remove_overlay,
            mods::make_mods_folder,
            trophies::list_trophies,
        ])
        .run(tauri::generate_context!())
        .expect("LARP Launcher failed to start");
}
