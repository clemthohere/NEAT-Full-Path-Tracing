//! Native mods: every `.dll` and `.asi` in the `mods` folder beside
//! the program (and in `LARP_MODS_DIR`, when set) is loaded before the title
//! starts. Ported from LarpCity's `apps/larp/src/mods.rs` (the `mods\`
//! loader; its MFG Unlocker, `winmm.dll` and host-name parts are not part of
//! this port). `LARP_NO_MODS=1` turns it off.
//!
//! The launcher's Mods page manages the folder: `load-order.txt` in it names the mods that load first, one a line, and what is in its `disabled`
//! is not loaded. (Both as in Tequila.)
//!
//! Most mods were made for the title as a compatibility layer maps it, and some look at its header for the build they know: while they load, the header
//! of the program says the original's size again, and the original's entry from then on ([`Looks`], after Ememas07's for Tequila).
//!
//! The program is there already when a mod loads. If one changes a place that we change too, ours finds other bytes there and the game does not start:
//! then [`blamed`] names the mods. What we change about how the engine's workers sleep is left out with a mod loaded, as Tequila's testers found that
//! most mods clash with it (`LARP_PC_JOB_LOOK` set by hand keeps it).
//!
//! The `.asi` files beside a plugin host ([`ASI_HOSTS`], ViceHook) are left
//! to that host, which loads them itself once it has loaded; if it fails to
//! load, they are loaded here as without it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What was loaded, or left to a plugin host, by the files' names.
static LOADED: OnceLock<Vec<String>> = OnceLock::new();

/// In a mods folder: the names of those that load first, in their order. (The launcher writes it: `launcher/src-tauri/src/mods/folder.rs`.)
const ORDER: &str = "load-order.txt";

/// Plugin hosts that load the `.asi` files beside them themselves.
const ASI_HOSTS: &[&str] = &["vicehook.dll"];

/// What happened to one mod file in [`load_folders`].
#[derive(Debug, PartialEq, Eq)]
enum ModEvent {
    /// Loaded.
    Loaded(PathBuf),
    /// Windows did not load it, with this error.
    Failed(PathBuf, u32),
    /// An `.asi` beside a plugin host that loaded: the host loads it. Loaded
    /// here as well, it would run twice, or fail with error 126 when it sorts
    /// before the host DLL it imports.
    LeftToHost { asi: PathBuf, host: PathBuf },
}

/// Loads one of them with what it needs from its own folder, without Windows' windows about what is missing.
fn load_library(path: &Path) -> Result<(), u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, ERROR_MOD_NOT_FOUND, GetLastError};
    use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetThreadErrorMode};
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
    };
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a path with its end; the library stays for as long as the process does. The mode is this thread's and is put back.
    unsafe {
        let mut before = 0;
        SetThreadErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX, &mut before);
        let load = |how| if LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), how).is_null() { Err(GetLastError()) } else { Ok(()) };
        let went = match load(LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) {
            // (What it needs may be where only the older way looks. Any other error may be its own beginning's, which is not to run twice.)
            Err(ERROR_MOD_NOT_FOUND | ERROR_INVALID_PARAMETER) => load(LOAD_WITH_ALTERED_SEARCH_PATH),
            went => went,
        };
        SetThreadErrorMode(before, std::ptr::null_mut());
        went
    }
}

/// What the usual errors mean for a mod.
fn meaning(error: u32) -> &'static str {
    match error {
        126 => "a library it needs was not found",
        127 => "a library it needs is another version",
        193 => "it is no 64-bit library",
        1114 => "it stopped itself as it began",
        _ => "Windows says no more",
    }
}

/// The header of the process's program as mods know the title's: with the size and the entry of the original. The size is put back when this goes (what
/// the program asks Windows for lies behind the original, and is to be inside what the header says); nobody needs the entry any more.
struct Looks {
    size: *mut u32,
    before: u32,
}

impl Looks {
    /// # Safety
    /// `base` is the process's own program, mapped by Windows.
    unsafe fn original(base: usize, size: u32, entry: u32) -> Option<Looks> {
        // SAFETY: by contract; the first page is the header's, and both fields lie in it.
        unsafe {
            let head = std::slice::from_raw_parts(base as *const u8, 0x1000);
            let at = base + larp_pe::layout::optional_header_offset(head).filter(|at| at + 60 <= head.len())?;
            let (entry_at, size_at) = ((at + 16) as *mut u32, (at + 56) as *mut u32);
            let before = size_at.read_unaligned();
            write(entry_at, entry).then_some(())?;
            write(size_at, size).then_some(Looks { size: size_at, before })
        }
    }
}

impl Drop for Looks {
    fn drop(&mut self) {
        // SAFETY: the same field of the same header.
        unsafe { write(self.size, self.before) };
    }
}

/// # Safety
/// `at` is a number in the header of an image that Windows has mapped.
unsafe fn write(at: *mut u32, what: u32) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let mut before = 0;
    // SAFETY: by contract; the page is as it was afterwards.
    unsafe {
        let open = VirtualProtect(at.cast(), 4, PAGE_READWRITE, &mut before) != 0;
        if open {
            at.write_unaligned(what);
            VirtualProtect(at.cast(), 4, before, &mut before);
        }
        open
    }
}

/// The names in a `load-order.txt`: nothing of empty lines and of those that begin with `#`.
fn order(text: &str) -> Vec<String> {
    text.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).map(str::to_owned).collect()
}

/// Those of `files` that `order` names first, as it names them, then the others by name.
fn sort(files: &mut [PathBuf], order: &[String]) {
    files.sort();
    files.sort_by_key(|path| {
        let name = path.file_name().unwrap_or_default();
        order.iter().position(|listed| name.eq_ignore_ascii_case(listed)).unwrap_or(usize::MAX)
    });
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn file_stem(path: &Path) -> String {
    path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Loads the mods of `folders` (each one's `.dll` and `.asi` files, the
/// folders in search order) with `load`, in the order they have, a file
/// name already seen in an earlier folder skipped, and tells `event` what
/// happened to each. In a folder with a plugin host, the `.asi` files wait
/// for the host's result: left to the host once it has loaded, else loaded
/// after it, as without a host.
fn load_folders(folders: Vec<Vec<PathBuf>>, mut load: impl FnMut(&Path) -> Result<(), u32>, mut event: impl FnMut(ModEvent)) {
    let lower = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase());
    let mut seen: HashSet<String> = HashSet::new();
    let mut load_one = |path: PathBuf, event: &mut dyn FnMut(ModEvent)| -> bool {
        match load(&path) {
            Ok(()) => {
                event(ModEvent::Loaded(path));
                true
            }
            Err(code) => {
                event(ModEvent::Failed(path, code));
                false
            }
        }
    };
    for files in folders {
        let host = files
            .iter()
            .find(|p| lower(p).is_some_and(|n| ASI_HOSTS.contains(&n.as_str()) && !seen.contains(&n)))
            .cloned();
        let mut waiting: Vec<PathBuf> = Vec::new();
        let mut host_loaded = false;
        for path in files {
            let Some(name) = lower(&path) else { continue };
            if !seen.insert(name) {
                continue;
            }
            if host.is_some() && has_ext(&path, "asi") {
                waiting.push(path);
            } else if host.as_ref() == Some(&path) {
                host_loaded = load_one(path, &mut event);
            } else {
                load_one(path, &mut event);
            }
        }
        for asi in waiting {
            match &host {
                Some(host) if host_loaded => event(ModEvent::LeftToHost { asi, host: host.clone() }),
                _ => {
                    load_one(asi, &mut event);
                }
            }
        }
    }
}

/// The folders mods are read from, in order: `LARP_MODS_DIR` when set, then
/// `mods` beside the executable.
fn mod_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("LARP_MODS_DIR").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(dir));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("mods"))) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// The folder `name` beside the executable (or beside its parent when inside `native\`).
pub(crate) fn beside(name: &str) -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?.parent()?.to_owned();
    let root = if program.file_name().is_some_and(|n| n.eq_ignore_ascii_case("native")) {
        program.parent().unwrap_or(&program)
    } else {
        &program
    };
    let at_root = root.join(name);
    let own = program.join(name);
    Some(if !at_root.is_dir() && own.is_dir() { own } else { at_root })
}

/// Loads the `.dll` and `.asi` mods ([`mod_dirs`], [`load_folders`]), unless
/// `LARP_NO_MODS=1`. DLLs named by `LARP_LOAD_DLLS`/`VICTORY_LOAD_DLLS`
/// (the VIrage benchmark harness puts its recorder there) load first.
/// `original`: the size and the entry of the title's own program.
pub fn load_mods(original: [u32; 2]) {
    if std::env::var("LARP_NO_MODS").is_ok_and(|v| v.trim() == "1") {
        tracing::info!("mods: off (LARP_NO_MODS=1)");
        return;
    }
    // Mods that hook SDL gamepad rumble (ImpulseTriggersVI) wait for
    // SDL3.dll to be loaded, and nothing else here loads it: load the copy
    // beside the executable first when there is one. Absent: skipped.
    if let Some(sdl) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("SDL3.dll"))) {
        if sdl.is_file() {
            match load_library(&sdl) {
                Ok(()) => tracing::info!(path = %sdl.display(), "SDL3 loaded for mods"),
                Err(code) => tracing::warn!(path = %sdl.display(), error = code, "SDL3 failed to load"),
            }
        }
    }
    // DLLs a harness named by environment, loaded before the folder mods: the VIrage
    // benchmark recorder (`LARP_LOAD_DLLS`, also spelled `VICTORY_LOAD_DLLS` there).
    for dll in listed_dlls() {
        match load_library(&dll) {
            Ok(()) => tracing::info!(path = %dll.display(), "listed DLL loaded"),
            Err(code) => tracing::warn!(path = %dll.display(), error = code, "listed DLL failed to load"),
        }
    }
    let folders: Vec<Vec<PathBuf>> = mod_dirs()
        .iter()
        .filter_map(|dir| Some((dir, std::fs::read_dir(dir).ok()?)))
        .map(|(dir, entries)| {
            let mut files: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file() && (has_ext(p, "dll") || has_ext(p, "asi"))).collect();
            let listed = std::fs::read(dir.join(ORDER)).unwrap_or_default();
            sort(&mut files, &order(&String::from_utf8_lossy(&listed)));
            files
        })
        .collect();
    if folders.iter().all(Vec::is_empty) {
        return;
    }
    let [size, entry] = original;
    // SAFETY: a plain question for the process's program, which is what it looks at.
    let looks = unsafe { Looks::original(windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as usize, size, entry) };
    if looks.is_none() {
        tracing::warn!("mods: the program's header stays as it is; a mod may not know the game");
    }
    let mut loaded = Vec::new();
    load_folders(folders, load_library, |event| {
        if let ModEvent::Loaded(path) | ModEvent::LeftToHost { asi: path, .. } = &event {
            loaded.extend(path.file_name().map(|name| name.to_string_lossy().into_owned()));
        }
        match event {
            ModEvent::Loaded(dll) => {
                let name = file_stem(&dll);
                tracing::info!(mod_name = %name, path = %dll.display(), "mod loaded");
            }
            ModEvent::Failed(dll, code) => {
                let name = file_stem(&dll);
                tracing::warn!(mod_name = %name, path = %dll.display(), error = code, "mod failed to load: {}", meaning(code));
            }
            ModEvent::LeftToHost { asi, host } => {
                let name = file_stem(&asi);
                tracing::info!(mod_name = %name, path = %asi.display(), host = %host.display(), "mod left to its plugin host");
            }
        }
    });
    drop(looks);
    const JOBS: &str = "LARP_PC_JOB_LOOK";
    if !loaded.is_empty() && std::env::var_os(JOBS).is_none() {
        tracing::info!("mods: the engine's workers sleep as the engine has it, for the mods' sake");
        // SAFETY: Windows guards its variables itself; ours are read later on.
        unsafe { std::env::set_var(JOBS, "0") };
    }
    let _ = LOADED.set(loaded);
}

/// To why the game does not start: that a mod may be behind it, if there is one.
pub fn blamed(why: String) -> String {
    with_mods(why, LOADED.get().map_or(&[], Vec::as_slice))
}

fn with_mods(why: String, loaded: &[String]) -> String {
    if loaded.is_empty() {
        return why;
    }
    format!("{why}. These mods were loaded before, and one of them may be why: {}. Try it without them", loaded.join(", "))
}

/// One `LARP_LOAD_DLLS`/`VICTORY_LOAD_DLLS` value as paths: `;`- or
/// `,`-separated, blank pieces skipped.
fn parse_listed(value: &str) -> Vec<PathBuf> {
    value.split([';', ',']).map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect()
}

/// The DLLs named by the environment ([`parse_listed`]), de-duplicated in order.
fn listed_dlls() -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut dlls = Vec::new();
    for name in ["LARP_LOAD_DLLS", "VICTORY_LOAD_DLLS"] {
        if let Ok(value) = std::env::var(name) {
            for dll in parse_listed(&value) {
                if seen.insert(dll.clone()) {
                    dlls.push(dll);
                }
            }
        }
    }
    dlls
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(folders: Vec<Vec<&str>>, fail: &[&str]) -> Vec<ModEvent> {
        let folders = folders.into_iter().map(|f| f.into_iter().map(PathBuf::from).collect()).collect();
        let mut events = Vec::new();
        load_folders(
            folders,
            |p| if fail.iter().any(|f| p.ends_with(f)) { Err(126) } else { Ok(()) },
            |e| events.push(e),
        );
        events
    }

    #[test]
    fn the_listed_ones_come_first() {
        let listed = order("\u{feff}# first\r\n b.asi \r\n\r\ngone.dll\r\nA.dll\r\n");
        assert_eq!(listed, ["b.asi", "gone.dll", "A.dll"]);
        let mut files = ["m/z.dll", "m/a.dll", "m/c.asi", "m/B.ASI"].map(PathBuf::from);
        sort(&mut files, &listed);
        assert_eq!(files, ["m/B.ASI", "m/a.dll", "m/c.asi", "m/z.dll"].map(PathBuf::from));
        sort(&mut files, &[]);
        assert_eq!(files, ["m/B.ASI", "m/a.dll", "m/c.asi", "m/z.dll"].map(PathBuf::from));
    }

    #[test]
    fn an_error_names_the_mods() {
        assert_eq!(with_mods("no".into(), &[]), "no");
        assert_eq!(with_mods("no".into(), &["a.dll".into(), "b.asi".into()]), "no. These mods were loaded before, and one of them may be why: a.dll, b.asi. Try it without them");
    }

    #[test]
    fn a_library_that_is_none_says_why() {
        let file = std::env::temp_dir().join(format!("no-mod-{}.dll", std::process::id()));
        std::fs::write(&file, "no library").unwrap();
        let went = load_library(&file);
        std::fs::remove_file(&file).unwrap();
        assert_eq!((went, load_library(&file)), (Err(193), Err(126)));
    }

    #[test]
    fn the_header_looks_like_the_original_while_mods_load() {
        // SAFETY: a page of ours, as Windows gives it, with what is looked for in a header; it is let go of at the end.
        unsafe {
            use windows_sys::Win32::System::Memory::*;
            let page = VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as usize;
            let put = |at: usize, what: u32| ((page + at) as *mut u32).write_unaligned(what);
            let word = |at: usize| ((page + at) as *const u32).read_unaligned();
            put(0, 0x5a4d);
            put(0x3c, 0x80);
            put(0x80, 0x4550);
            put(0x98, 0x20b);
            put(0x98 + 16, 0x9000);
            put(0x98 + 56, 0x8000);
            VirtualProtect(page as _, 0x1000, PAGE_READONLY, &mut 0);
            let looks = Looks::original(page, 0x7000, 0x1234).unwrap();
            assert_eq!([word(0x98 + 16), word(0x98 + 56)], [0x1234, 0x7000]);
            drop(looks);
            assert_eq!([word(0x98 + 16), word(0x98 + 56)], [0x1234, 0x8000]);
            VirtualFree(page as _, 0, MEM_RELEASE);
        }
    }

    #[test]
    fn listed_dlls_split_on_semicolons_and_commas() {
        assert_eq!(parse_listed(r"C:\bench\virage.dll"), vec![PathBuf::from(r"C:\bench\virage.dll")]);
        assert_eq!(
            parse_listed(r"C:\a.dll; C:\b.dll,D:\c.dll"),
            vec![PathBuf::from(r"C:\a.dll"), PathBuf::from(r"C:\b.dll"), PathBuf::from(r"D:\c.dll")]
        );
        assert!(parse_listed("").is_empty());
        assert!(parse_listed(" ; , ").is_empty());
    }

    #[test]
    fn loads_dlls_and_asis_and_skips_duplicate_names() {
        let events = run(vec![vec!["a/menu.dll", "a/trainer.asi"], vec!["b/MENU.dll", "b/other.dll"]], &[]);
        assert_eq!(
            events,
            vec![
                ModEvent::Loaded("a/menu.dll".into()),
                ModEvent::Loaded("a/trainer.asi".into()),
                ModEvent::Loaded("b/other.dll".into()),
            ]
        );
    }

    #[test]
    fn asis_beside_vicehook_are_left_to_it_unless_it_fails() {
        let events = run(vec![vec!["m/x.asi", "m/ViceHook.dll"]], &[]);
        assert_eq!(
            events,
            vec![
                ModEvent::Loaded("m/ViceHook.dll".into()),
                ModEvent::LeftToHost { asi: "m/x.asi".into(), host: "m/ViceHook.dll".into() },
            ]
        );
        let events = run(vec![vec!["m/x.asi", "m/ViceHook.dll"]], &["ViceHook.dll"]);
        assert_eq!(
            events,
            vec![ModEvent::Failed("m/ViceHook.dll".into(), 126), ModEvent::Loaded("m/x.asi".into())]
        );
    }
}
