//! Native mods: every `.dll` and `.asi` in the `mods` folder (beside the launcher root or beside this program),
//! and before it in `LARP_MODS_DIR`, is loaded before the title starts. `LARP_NO_MODS=1` turns it off.
//!
//! Ported from Tequila v1.0.0 & v1.1.0 (`recompdev/tequila`, `native/crates/tequila-pc/src/mods.rs`,
//! GPL-3.0-or-later; classic proxy and VISE compatibility adapted from Ememas07/tequila, host_name from Darner,
//! ViceHook/BBC/TrueKeys/LatePlugins by albiiced, GameInput shim by Marc Mas and albiiced).
//!
//! Zero side effects when no third-party native mods or root proxies are installed:
//! - No `GameInputCreate` IAT slot or import directory is touched unless a mod library is actually loaded.
//! - No CPU job hooks are disabled unless a mod is loaded.
//! - Late-plugin discovery window and Opus listener stay completely inert when no mods/VISE are present.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) mod bbc;
mod folder;
mod homestead;
mod host_name;
pub(crate) mod late_plugins;
pub(crate) mod lcp1;
pub(crate) mod overlays;
mod title_size;
pub(crate) mod title_watch;
pub(crate) mod truekeys;
pub(crate) mod truekeys_mod;
pub(crate) mod vicehook;

pub use title_size::at_load as title_size_at_load;

/// What was loaded, by the files' names.
#[derive(Default)]
struct Loaded {
    /// Of [`ROOT_PROXIES`].
    proxies: Vec<String>,
    /// From the mods folders, with those left to a plugin host.
    mods: Vec<String>,
}

static LOADED: OnceLock<Loaded> = OnceLock::new();
static ANY_LOADED: AtomicBool = AtomicBool::new(false);

/// Plugin hosts that load the `.asi` files beside them themselves.
const ASI_HOSTS: &[&str] = &["vicehook.dll"];

/// Classic drop-in proxy DLLs beside root launcher/program (one folder above `native\`).
const ROOT_PROXIES: &[&str] = &["xinput1_4.dll", "winmm.dll", "dinput8.dll", "version.dll"];

/// What happened to one mod file in [`load_folders`].
#[derive(Debug, PartialEq, Eq)]
enum ModEvent {
    Loaded(PathBuf),
    Failed(PathBuf, u32),
    LeftToHost { asi: PathBuf, host: PathBuf },
    Disabled(PathBuf),
    Off(PathBuf),
    Summary { loaded: usize, failed: usize, disabled: usize },
}

/// Disable classic mod compatibility independently of the regular mods folder.
pub(crate) fn compat_enabled() -> bool {
    !std::env::var("LARP_MOD_COMPAT").is_ok_and(|v| asks_off(&v))
}

fn compat_path_enabled() -> bool {
    !std::env::var("LARP_MOD_COMPAT_PATH").is_ok_and(|v| asks_off(&v))
}

fn should_patch_pe_compat(env_val: Option<&str>, vise_present: bool) -> bool {
    match env_val.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "on" | "true" | "yes") => true,
        Some("0" | "off" | "false" | "no") => false,
        _ => !vise_present,
    }
}

#[cfg(windows)]
fn process_base() -> usize {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
    }
    // SAFETY: returns the process's own main module handle without adding a reference.
    unsafe { GetModuleHandleW(std::ptr::null()) as usize }
}

#[cfg(not(windows))]
fn process_base() -> usize {
    0
}

#[cfg(windows)]
fn without_load_dialogs<T>(load: impl FnOnce() -> Result<T, u32>) -> Result<T, u32> {
    const SEM_FAILCRITICALERRORS: u32 = 0x0001;
    const SEM_NOOPENFILEERRORBOX: u32 = 0x8000;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLastError() -> u32;
        fn GetThreadErrorMode() -> u32;
        fn SetThreadErrorMode(new_mode: u32, old_mode: *mut u32) -> i32;
    }

    struct RestoreErrorMode(u32);
    impl Drop for RestoreErrorMode {
        fn drop(&mut self) {
            unsafe {
                let _ = SetThreadErrorMode(self.0, std::ptr::null_mut());
            }
        }
    }

    let mut previous = 0u32;
    unsafe {
        let mode = GetThreadErrorMode() | SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX;
        if SetThreadErrorMode(mode, &mut previous) == 0 {
            return Err(GetLastError());
        }
    }
    let _restore = RestoreErrorMode(previous);
    load()
}

#[cfg(windows)]
fn add_dll_dir(dir: &Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AddDllDirectory(new_directory: *const u16) -> *mut std::ffi::c_void;
    }
    if !dir.is_dir() {
        return;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let cookie = unsafe { AddDllDirectory(wide.as_ptr()) };
    if cookie.is_null() {
        tracing::warn!(dir = %dir.display(), error = %std::io::Error::last_os_error(), "mods: cannot register DLL search directory");
    }
}

#[cfg(not(windows))]
fn add_dll_dir(_dir: &Path) {}

/// Use the original title's imports. The Windows-facing table omits GameInput.
fn gameinput_rva(imports: &[larp_pe::ImportModule], size: u32) -> Option<u32> {
    let slot = imports
        .iter()
        .filter(|module| module.dll.eq_ignore_ascii_case("gameinput.dll"))
        .flat_map(|module| &module.entries)
        .find(|entry| entry.symbol == larp_pe::ImportSymbol::Ordinal(1))?
        .iat_slot_rva;
    (slot != 0 && slot.is_multiple_of(8) && slot.checked_add(8)? <= size).then_some(slot)
}

/// The size of an import directory of `modules` libraries at `rva`, its empty last row included, if all of it lies in a readable section.
fn import_directory_size(rva: u32, modules: usize, sections: &[larp_pe::SectionInfo]) -> Option<u32> {
    const DESCRIPTOR: u32 = 20;
    const READABLE: u32 = 0x4000_0000;
    let size = u32::try_from(modules).ok()?.checked_add(1)?.checked_mul(DESCRIPTOR)?;
    let end = rva.checked_add(size)?;
    let inside = sections.iter().any(|section| {
        section.characteristics & READABLE != 0
            && rva >= section.rva
            && section.rva.checked_add(section.virtual_size).is_some_and(|last| end <= last)
    });
    (rva != 0 && inside).then_some(size)
}

/// Points the import directory of a PE32+ image, whose first page is `head`, at `size` bytes at `rva`.
fn set_import_directory(head: &mut [u8], rva: u32, size: u32) -> Result<(), &'static str> {
    use larp_pe::layout::{self, dir};
    let lfanew = layout::read_u32(head, layout::DOS_E_LFANEW).ok_or("header too small")? as usize;
    if lfanew.checked_add(4).and_then(|end| head.get(lfanew..end)) != Some(b"PE\0\0".as_slice()) {
        return Err("missing PE signature");
    }
    let optional = layout::optional_header_offset(head).ok_or("OptionalHeader out of bounds")?;
    if optional.checked_add(2).and_then(|end| head.get(optional..end)) != Some([0x0B, 0x02].as_slice()) {
        return Err("not a PE32+ image");
    }
    let at = layout::data_directory_offset(head, dir::IMPORT).ok_or("no import directory entry")?;
    let entry = at
        .checked_add(layout::DATA_DIRECTORY_SIZE)
        .and_then(|end| head.get_mut(at..end))
        .ok_or("import directory entry out of bounds")?;
    entry[..4].copy_from_slice(&rva.to_le_bytes());
    entry[4..].copy_from_slice(&size.to_le_bytes());
    Ok(())
}

#[cfg(windows)]
fn expose_import_directory(base: usize, rva: u32, size: u32) -> Result<(), String> {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let mut old = 0u32;
    unsafe {
        if VirtualProtect(base as *const _, 0x1000, PAGE_READWRITE, &mut old) == 0 {
            return Err(format!("VirtualProtect failed: {}", std::io::Error::last_os_error()));
        }
        let head = std::slice::from_raw_parts_mut(base as *mut u8, 0x1000);
        let result = set_import_directory(head, rva, size);
        if VirtualProtect(base as *const _, 0x1000, old, &mut old) == 0 {
            tracing::warn!(error = %std::io::Error::last_os_error(), "mods: could not restore PE header protection");
        }
        result.map_err(str::to_owned)
    }
}

#[cfg(windows)]
fn prepare_gameinput_once() {
    static GAMEINPUT: std::sync::Once = std::sync::Once::new();
    GAMEINPUT.call_once(prepare_gameinput);
}

#[cfg(not(windows))]
fn prepare_gameinput_once() {}

/// A mod can chain GameInputCreate in its DLL initializer, before system::install.
/// Resolve and bind it once, without touching the IAT when no library is loaded.
#[cfg(windows)]
fn prepare_gameinput() {
    let Some(own) = crate::system::program::own() else { return };
    if blake3::Hash::from_bytes(own.hash).to_hex().as_str() != crate::title::BUILD {
        tracing::warn!("mods: skipping GameInput binding for an unknown title build");
        return;
    }
    let info = &own.info;
    let Some(rva) = gameinput_rva(&info.imports, info.size_of_image) else {
        tracing::warn!("mods: no valid GameInput.dll ordinal 1 import in the title");
        return;
    };
    let base = process_base();
    if base == 0
        || !info.sections.iter().any(|section| {
            section.characteristics & 0x4000_0000 != 0
                && rva >= section.rva
                && section.rva.checked_add(section.virtual_size).is_some_and(|end| rva + 8 <= end)
        })
    {
        tracing::warn!("mods: GameInput import outside a readable title section");
        return;
    }
    // SAFETY: verified program's aligned import lies in mapped data before title starts.
    if let Err(error) = unsafe { hustler_input::bind_gameinput((base + rva as usize) as *mut usize) } {
        tracing::warn!(%error, "mods: could not bind GameInput before loading mods");
        return;
    }
    if !compat_enabled() || !should_patch_pe_compat(std::env::var("LARP_MOD_PE_COMPAT").ok().as_deref(), false) {
        return;
    }
    let Some(size) = import_directory_size(own.import_table, info.imports.len(), &info.sections) else {
        tracing::warn!("mods: original import directory outside a readable title section");
        return;
    };
    match expose_import_directory(base, own.import_table, size) {
        Ok(()) => tracing::info!("mods: exposed original import directory for GameInput discovery (LARP_MOD_PE_COMPAT=0 disables)"),
        Err(why) => tracing::warn!(error = %why, "mods: could not expose original import directory"),
    }
}

fn load_library_ex(path: &Path, compat: bool) -> Result<(), u32> {
    load_library_handle(path, compat).map(|_| ())
}

#[cfg(windows)]
fn load_library_handle(path: &Path, compat: bool) -> Result<*mut std::ffi::c_void, u32> {
    use std::os::windows::ffi::OsStrExt;
    prepare_gameinput_once();
    const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
    const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;
    const LOAD_LIBRARY_SEARCH_USER_DIRS: u32 = 0x0000_0400;
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut std::ffi::c_void, flags: u32) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
    }
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    if !compat {
        let handle = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), 0) };
        return if handle.is_null() { Err(unsafe { GetLastError() }) } else { Ok(handle) };
    }
    without_load_dialogs(|| {
        let handle = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_USER_DIRS | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
            )
        };
        if !handle.is_null() {
            return Ok(handle);
        }
        let code = unsafe { GetLastError() };
        if !matches!(code, 126 | 87) {
            return Err(code);
        }
        let handle = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if handle.is_null() { Err(unsafe { GetLastError() }) } else { Ok(handle) }
    })
}

#[cfg(not(windows))]
fn load_library_handle(_path: &Path, _compat: bool) -> Result<*mut std::ffi::c_void, u32> {
    Err(0)
}

fn mapped_image_size(base: usize) -> Option<u64> {
    unsafe {
        let head = std::slice::from_raw_parts(base as *const u8, 0x1000);
        let e_lfanew = u32::from_le_bytes(head.get(0x3c..0x40)?.try_into().ok()?) as usize;
        let size_of_image = u32::from_le_bytes(head.get(e_lfanew + 0x50..e_lfanew + 0x54)?.try_into().ok()?);
        Some(u64::from(size_of_image))
    }
}

fn patch_pe_header_bytes(head: &mut [u8], original_size_of_image: u32, original_entry_rva: u32) -> Result<(), String> {
    let e_lfanew = u32::from_le_bytes(head.get(0x3c..0x40).ok_or("header too small")?.try_into().unwrap()) as usize;
    let sig = head.get(e_lfanew..e_lfanew + 4).ok_or("NT header out of bounds")?;
    if sig != b"PE\0\0" {
        return Err("missing PE signature".into());
    }
    let entry_off = e_lfanew + 0x28;
    let size_off = e_lfanew + 0x50;
    if size_off + 4 > head.len() {
        return Err("OptionalHeader out of bounds".into());
    }
    head[entry_off..entry_off + 4].copy_from_slice(&original_entry_rva.to_le_bytes());
    head[size_off..size_off + 4].copy_from_slice(&original_size_of_image.to_le_bytes());
    Ok(())
}

#[cfg(test)]
fn patch_pe_size_of_image_bytes(head: &mut [u8], size_of_image: u32) -> Result<(), String> {
    let e_lfanew = u32::from_le_bytes(head.get(0x3c..0x40).ok_or("header too small")?.try_into().unwrap()) as usize;
    let sig = head.get(e_lfanew..e_lfanew + 4).ok_or("NT header out of bounds")?;
    if sig != b"PE\0\0" {
        return Err("missing PE signature".into());
    }
    let size_off = e_lfanew + 0x50;
    if size_off + 4 > head.len() {
        return Err("OptionalHeader out of bounds".into());
    }
    head[size_off..size_off + 4].copy_from_slice(&size_of_image.to_le_bytes());
    Ok(())
}

#[cfg(windows)]
fn patch_pe_header_compat(base: usize, original_size_of_image: u32, original_entry_rva: u32) -> Result<(), String> {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let mut old = 0u32;
    unsafe {
        if VirtualProtect(base as *const _, 0x1000, PAGE_READWRITE, &mut old) == 0 {
            return Err(format!("VirtualProtect failed: {}", std::io::Error::last_os_error()));
        }
        let head = std::slice::from_raw_parts_mut(base as *mut u8, 0x1000);
        let res = patch_pe_header_bytes(head, original_size_of_image, original_entry_rva);
        if VirtualProtect(base as *const _, 0x1000, old, &mut old) == 0 {
            tracing::warn!(error = %std::io::Error::last_os_error(), "mods: could not restore PE header protection");
        }
        res
    }
}

#[cfg(not(windows))]
fn patch_pe_header_compat(_base: usize, _original_size_of_image: u32, _original_entry_rva: u32) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn patch_pe_size_of_image(base: usize, size_of_image: u32) -> Result<(), String> {
    use std::sync::atomic::{AtomicU32, Ordering};
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    if base == 0 {
        return Err("null module base".into());
    }
    let size_off = unsafe {
        let head = std::slice::from_raw_parts(base as *const u8, 0x1000);
        let e_lfanew = u32::from_le_bytes(head.get(0x3c..0x40).ok_or("header too small")?.try_into().unwrap()) as usize;
        let sig = head.get(e_lfanew..e_lfanew + 4).ok_or("NT header out of bounds")?;
        if sig != b"PE\0\0" {
            return Err("missing PE signature".into());
        }
        let off = e_lfanew + 0x50;
        if off + 4 > head.len() || (base + off) % align_of::<AtomicU32>() != 0 {
            return Err("OptionalHeader SizeOfImage out of bounds or unaligned".into());
        }
        off
    };
    let mut old = 0u32;
    unsafe {
        if VirtualProtect(base as *const _, 0x1000, PAGE_READWRITE, &mut old) == 0 {
            return Err(format!("VirtualProtect failed: {}", std::io::Error::last_os_error()));
        }
        AtomicU32::from_ptr((base + size_off) as *mut u32).store(size_of_image, Ordering::Release);
        if VirtualProtect(base as *const _, 0x1000, old, &mut old) == 0 {
            tracing::warn!(error = %std::io::Error::last_os_error(), "mods: could not restore PE header protection");
        }
        Ok(())
    }
}

#[cfg(not(windows))]
fn patch_pe_size_of_image(_base: usize, _size_of_image: u32) -> Result<(), String> {
    Ok(())
}

struct PeSizeRestore {
    base: usize,
    mapped_size: u32,
}

impl Drop for PeSizeRestore {
    fn drop(&mut self) {
        if title_size::holds(self.base) {
            return;
        }
        match patch_pe_size_of_image(self.base, self.mapped_size) {
            Ok(()) => tracing::info!(
                size_of_image = format_args!("{:#x}", self.mapped_size),
                "mods: restored PE SizeOfImage after mod load"
            ),
            Err(why) => tracing::warn!(
                error = %why,
                size_of_image = format_args!("{:#x}", self.mapped_size),
                "mods: failed to restore PE SizeOfImage after mod load"
            ),
        }
    }
}

#[cfg(windows)]
fn vise_handoff(base: usize, root_dir: Option<&Path>, vise_proxy_loaded: bool) -> bool {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }
    type SetGameImageFn = unsafe extern "C" fn(*const c_void, u64);
    type BootstrapFn = unsafe extern "C" fn(*const u16) -> i32;

    let core_name: Vec<u16> = "vise_core.dll".encode_utf16().chain(std::iter::once(0)).collect();
    let mut core = unsafe { GetModuleHandleW(core_name.as_ptr()) };
    let mut loaded_directly = false;

    if core.is_null()
        && let Some(root) = root_dir
    {
        let candidate = root.join("vise_core.dll");
        if candidate.is_file() {
            let _path_guard = if compat_path_enabled() && host_name::configured().is_none() {
                Some(host_name::apply_path(&root.join("neat.exe")))
            } else {
                None
            };
            match load_library_ex(&candidate, true) {
                Ok(()) => {
                    core = unsafe { GetModuleHandleW(core_name.as_ptr()) };
                    loaded_directly = !core.is_null();
                    tracing::info!(path = %candidate.display(), "mods: loaded vise_core.dll directly from root");
                }
                Err(code) => {
                    tracing::warn!(path = %candidate.display(), error = code, "mods: failed to load vise_core.dll from root");
                }
            }
        }
    }

    if core.is_null() {
        return vise_proxy_loaded;
    }

    let Some(mapped_size) = (base != 0).then(|| mapped_image_size(base)).flatten() else {
        tracing::warn!("mods: VISE detected but mapped SizeOfImage could not be read");
        return true;
    };

    unsafe {
        let set_img = GetProcAddress(core, c"vise_core_set_game_image".as_ptr().cast());
        if !set_img.is_null() {
            let set_img: SetGameImageFn = std::mem::transmute(set_img);
            set_img(base as *const c_void, mapped_size);
            tracing::info!(base = format_args!("{base:#x}"), mapped_size = format_args!("{mapped_size:#x}"), "mods: handed HUSTLER2 image to vise_core_set_game_image");
        } else {
            tracing::warn!("mods: vise_core.dll has no vise_core_set_game_image export");
        }
        if loaded_directly
            && let Some(root) = root_dir
        {
            let bootstrap = GetProcAddress(core, c"vise_core_bootstrap".as_ptr().cast());
            if !bootstrap.is_null() {
                let bootstrap: BootstrapFn = std::mem::transmute(bootstrap);
                let root_wide: Vec<u16> = root.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
                let rc = bootstrap(root_wide.as_ptr());
                tracing::info!(root = %root.display(), rc, "mods: called vise_core_bootstrap");
            } else {
                tracing::warn!("mods: vise_core.dll has no vise_core_bootstrap export");
            }
        }
    }
    true
}

#[cfg(not(windows))]
fn vise_handoff(_base: usize, _root_dir: Option<&Path>, vise_proxy_loaded: bool) -> bool {
    vise_proxy_loaded
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn file_stem(path: &Path) -> String {
    path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn is_external_input_mod_name(name: &str) -> bool {
    hustler_input::EXTERNAL_INPUT_MODS.iter().any(|known| name.eq_ignore_ascii_case(known))
}

fn load_folders(
    folders: Vec<(Vec<String>, Vec<PathBuf>)>,
    pending: &mut vicehook::Pending,
    mut load: impl FnMut(&Path) -> Result<(), u32>,
    mut event: impl FnMut(ModEvent),
) {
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
    for (order, mut files) in folders {
        folder::apply_order(&order, &mut files);
        files.retain(|p| lower(p).is_some_and(|n| seen.insert(n)));
        let host = files.iter().find(|p| lower(p).is_some_and(|n| ASI_HOSTS.contains(&n.as_str()))).cloned();
        if host.is_none() {
            pending.plan_folder(&mut files);
        }
        let mut waiting: Vec<PathBuf> = Vec::new();
        let mut host_loaded = false;
        for path in files {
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

fn load_from(
    pending: &mut vicehook::Pending,
    dirs: &[PathBuf],
    homestead_first: bool,
    early_pair: Option<usize>,
    load: impl FnMut(&Path) -> Result<(), u32>,
    mut event: impl FnMut(ModEvent),
) {
    if let Some(dir) = dirs.iter().find(|dir| folder::is_all_off(dir)) {
        event(ModEvent::Off(dir.join(folder::OFF_MARKER)));
        return;
    }
    let skip_truekeys = folder::truekeys::asked() == Some(false);
    let files_in = |dir: &Path| {
        let mut files = folder::mod_files(dir).unwrap_or_else(|why| {
            if dir.is_dir() {
                tracing::warn!(dir = %dir.display(), error = %why, "mods: could not list files");
            }
            Vec::new()
        });
        if skip_truekeys {
            files.retain(|path| {
                let is_tk = path.file_name().is_some_and(|n| truekeys::is_its_name(&n.to_string_lossy()));
                if is_tk {
                    tracing::info!(path = %path.display(), "TrueKeys: skipped in mods folder (LARP_TRUEKEYS=0)");
                }
                !is_tk
            });
        }
        files
    };
    let mut folders: Vec<_> = dirs.iter().map(|dir| (folder::read_order(dir), files_in(dir))).collect();
    if let Some((order, _)) = folders.first_mut().filter(|_| homestead_first) {
        homestead::first(order);
    }
    if early_pair.is_some() {
        for (_, files) in &mut folders {
            files.retain(|p| !fmp_library(p));
        }
    }
    for (_, files) in &mut folders {
        files.retain(|p| !truekeys_mod::defer(p));
    }
    let (mut loaded, mut failed) = early_pair.map_or((0, 0), |n| (n, FMP_FILES.len() - n));
    let (mut left, mut disabled) = (0, 0);
    load_folders(folders, pending, load, |e| {
        match e {
            ModEvent::Loaded(_) => loaded += 1,
            ModEvent::Failed(..) => failed += 1,
            ModEvent::LeftToHost { .. } => left += 1,
            _ => {}
        }
        event(e);
    });
    for dir in dirs {
        let mut files = files_in(&dir.join(folder::DISABLED_DIR));
        files.sort();
        for path in files {
            disabled += 1;
            event(ModEvent::Disabled(path));
        }
    }
    if loaded + failed + left + disabled > 0 {
        event(ModEvent::Summary { loaded, failed, disabled });
    }
}

fn error_meaning(code: u32) -> Option<&'static str> {
    match code {
        126 => Some("a DLL it depends on was not found"),
        127 => Some("a function it needs is missing from a DLL it depends on"),
        193 => Some("not a valid 64-bit Windows DLL"),
        1114 => Some("it stopped itself as it began"),
        _ => None,
    }
}

const NATIVE: &str = "native";

fn root_dir(program: &Path) -> Option<&Path> {
    if program.file_name().is_some_and(|name| name.eq_ignore_ascii_case(NATIVE)) {
        program.parent()
    } else {
        Some(program)
    }
}

fn dirs_of(named: Option<PathBuf>, program: Option<&Path>) -> Vec<PathBuf> {
    let beside = [program.and_then(root_dir), program].into_iter().flatten().map(|dir| dir.join("mods"));
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in named.into_iter().chain(beside) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn load_root_proxies(program: &Path, compat: bool, compat_path: bool) -> (Vec<String>, bool) {
    let Some(root) = root_dir(program).filter(|&dir| dir != program) else {
        return (Vec::new(), false);
    };
    let mut loaded = Vec::new();
    let mut xinput_loaded = false;
    let root_exe = root.join("neat.exe");
    for name in if compat { ROOT_PROXIES } else { &["winmm.dll"] } {
        let proxy = root.join(name);
        if !proxy.is_file() || program.join(name).is_file() {
            continue;
        }
        let _path_guard = if compat_path { Some(host_name::apply_path(&root_exe)) } else { None };
        match load_library_ex(&proxy, compat) {
            Ok(()) => {
                tracing::info!(path = %proxy.display(), "mods: classic root proxy loaded");
                loaded.push((*name).to_owned());
                if name.eq_ignore_ascii_case("xinput1_4.dll") {
                    xinput_loaded = true;
                }
            }
            Err(code) => {
                tracing::warn!(path = %proxy.display(), error = code, "mods: classic root proxy failed to load");
            }
        }
    }
    (loaded, xinput_loaded)
}

const FMP_FILES: [&str; 2] = ["sixm_host.dll", "sixm.dll"];

fn fmp_library(path: &Path) -> bool {
    path.file_name().is_some_and(|s| FMP_FILES.iter().any(|name| s.eq_ignore_ascii_case(name)))
}

fn fmp_pair_dir(dirs: &[PathBuf]) -> Option<PathBuf> {
    let first = |file: &str| dirs.iter().find(|dir| dir.join(file).is_file());
    let host = first("sixm_host.dll")?;
    (first("sixm.dll")? == host).then(|| host.clone())
}

fn fmp_files(dir: &Path) -> Vec<PathBuf> {
    FMP_FILES.map(|name| dir.join(name)).to_vec()
}

struct HostTrace {
    path: PathBuf,
    start: u64,
    prefix: Vec<u8>,
}

impl HostTrace {
    fn before(path: PathBuf) -> Self {
        use std::io::Read;
        let mut prefix = Vec::new();
        let start = std::fs::File::open(&path).ok().map_or(0, |file| {
            let len = file.metadata().map_or(0, |m| m.len());
            let _ = file.take(len.min(48)).read_to_end(&mut prefix);
            len
        });
        Self { path, start, prefix }
    }

    fn poll(&mut self) -> std::io::Result<bool> {
        Ok(fmp_result(&self.read()?))
    }

    fn read(&mut self) -> std::io::Result<String> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = std::fs::File::open(&self.path)?;
        if self.start != 0 {
            let mut prefix = [0u8; 48];
            if file.metadata()?.len() < self.start
                || (!self.prefix.is_empty()
                    && (file.read_exact(&mut prefix[..self.prefix.len()]).is_err()
                        || prefix[..self.prefix.len()] != self.prefix[..]))
            {
                self.start = 0;
            }
        }
        file.seek(SeekFrom::Start(self.start))?;
        let mut bytes = Vec::new();
        file.take(256 * 1024).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

fn fmp_result(log: &str) -> bool {
    ["host: installed", "host: not installed", "host: existing mod API", "mods: first tick"]
        .iter()
        .any(|needle| log.contains(needle))
}

fn wait_for_fmp(log: &mut HostTrace, budget: std::time::Duration) -> bool {
    let start = std::time::Instant::now();
    loop {
        if log.poll().unwrap_or(false) {
            return true;
        }
        let left = budget.saturating_sub(start.elapsed());
        if left.is_zero() {
            return false;
        }
        std::thread::sleep(left.min(std::time::Duration::from_millis(25)));
    }
}

fn classic_window(base: usize, original_size_of_image: u32, original_entry_rva: u32) -> Option<PeSizeRestore> {
    let mut restore = None;
    let mapped_size = mapped_image_size(base).and_then(|s| u32::try_from(s).ok());
    match patch_pe_header_compat(base, original_size_of_image, original_entry_rva) {
        Ok(()) => {
            if let Some(mapped_size) = mapped_size.filter(|&s| s > original_size_of_image) {
                restore = Some(PeSizeRestore { base, mapped_size });
            }
            tracing::info!(
                size_of_image = format_args!("{original_size_of_image:#x}"),
                entry_rva = format_args!("{original_entry_rva:#x}"),
                "mods: classic PE header compat active (SizeOfImage & AddressOfEntryPoint restored for mod scanners; LARP_MOD_PE_COMPAT=0 disables)"
            );
        }
        Err(why) => tracing::warn!(error = %why, "mods: classic PE header compat skipped"),
    }
    restore
}

fn native_aware_host(host: &Path) -> bool {
    let name: Vec<u8> = "tequila_native.dll".encode_utf16().flat_map(u16::to_le_bytes).collect();
    std::fs::read(host).is_ok_and(|bytes| bytes.windows(name.len()).any(|part| part == name))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FmpHeader {
    AsMapped,
    BeforeLoad,
    AfterHostCheck,
}

fn fmp_header(compat: bool, native_process: bool, host: &Path) -> FmpHeader {
    if !compat {
        FmpHeader::AsMapped
    } else if native_process && native_aware_host(host) {
        FmpHeader::AfterHostCheck
    } else {
        FmpHeader::BeforeLoad
    }
}

fn watch_fmp<G>(log: &mut HostTrace, budget: std::time::Duration, cancel: &AtomicBool, window: impl FnOnce() -> G) -> (Option<G>, bool) {
    let start = std::time::Instant::now();
    let mut window = Some(window);
    let mut guard = None;
    loop {
        let text = log.read().unwrap_or_default();
        if text.contains("host: executable title image found")
            && !text.contains("host: not installed")
            && let Some(window) = window.take()
        {
            guard = Some(window());
        }
        if fmp_result(&text) {
            return (guard, true);
        }
        if cancel.load(Ordering::Acquire) || start.elapsed() >= budget {
            return (guard, false);
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn run_fmp<G: Send>(
    header: FmpHeader,
    log: &mut HostTrace,
    budget: std::time::Duration,
    window: impl FnOnce() -> G + Send,
    load: impl FnOnce() -> Vec<String>,
) -> Vec<String> {
    let start = std::time::Instant::now();
    let done = |result_seen: bool| {
        tracing::info!(result_seen, elapsed_ms = start.elapsed().as_millis() as u64, "FasterMP: initial host wait complete, loading remaining mods");
    };
    if header != FmpHeader::AfterHostCheck {
        let _window = (header == FmpHeader::BeforeLoad).then(window);
        let loaded = load();
        if fastermp_pair(&loaded) {
            done(wait_for_fmp(log, budget));
        }
        return loaded;
    }
    let cancel = AtomicBool::new(false);
    let running = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            running.wait();
            watch_fmp(log, budget, &cancel, window)
        });
        running.wait();
        let loaded = load();
        let pair = fastermp_pair(&loaded);
        if !pair {
            cancel.store(true, Ordering::Release);
        }
        if let Ok((_window, result_seen)) = watcher.join()
            && pair
        {
            done(result_seen);
        }
        loaded
    })
}

fn load_fmp_pair(dir: &Path, mut load: impl FnMut(&Path) -> Result<(), u32>) -> Vec<String> {
    let mut loaded = Vec::new();
    for file in fmp_files(dir) {
        match load(&file) {
            Ok(()) => {
                loaded.push(file.file_name().unwrap().to_string_lossy().into_owned());
                report(ModEvent::Loaded(file));
            }
            Err(code) => report(ModEvent::Failed(file, code)),
        }
    }
    loaded
}

fn start_fmp(dir: &Path, compat: bool, base: usize, size: u32, entry: u32) -> Vec<String> {
    let path = std::env::var_os("SIXM_HOST_LOG").map(PathBuf::from).unwrap_or_else(|| dir.join("sixm-host.log"));
    let mut log = HostTrace::before(path);
    let patch = base != 0 && compat && should_patch_pe_compat(std::env::var("LARP_MOD_PE_COMPAT").ok().as_deref(), false);
    let header = fmp_header(patch, module_loaded("hustler_game.dll"), &dir.join("sixm_host.dll"));
    run_fmp(
        header,
        &mut log,
        std::time::Duration::from_secs(12),
        || classic_window(base, size, entry),
        || load_fmp_pair(dir, |p| load_library_ex(p, compat)),
    )
}

pub(crate) fn module_loaded(name: &str) -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    !unsafe { GetModuleHandleW(wide.as_ptr()) }.is_null()
}

fn fastermp_pair(loaded: &[String]) -> bool {
    FMP_FILES.iter().all(|wanted| loaded.iter().any(|name| name.eq_ignore_ascii_case(wanted)))
}

fn parse_listed(value: &str) -> Vec<PathBuf> {
    value.split([';', ',']).map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect()
}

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

/// Loads classic root proxies, hands off to VISE if present (or enables classic PE header compat otherwise),
/// and loads `.dll` / `.asi` mods unless `LARP_NO_MODS=1`.
pub(crate) fn load_mods(original_size_of_image: u32, original_entry_rva: u32) -> (vicehook::Pending, bbc::Pending) {
    if folder::env_off() {
        tracing::info!("mods: off (LARP_NO_MODS=1)");
        return Default::default();
    }
    let program = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_owned()));
    let root = program.as_deref().and_then(root_dir).map(Path::to_owned);
    let env_dir = |variable: &str| std::env::var_os(variable).filter(|value| !value.is_empty()).map(PathBuf::from);
    let dirs = dirs_of(env_dir("LARP_MODS_DIR"), program.as_deref());
    if let Some(dir) = dirs.iter().find(|dir| folder::is_all_off(dir)) {
        report(ModEvent::Off(dir.join(folder::OFF_MARKER)));
        // (VISE and its own plugins are there all the same.)
        title_size::hold(process_base(), original_size_of_image, title_size::wanted());
        return Default::default();
    }

    // Load optional SDL3.dll beside executable for rumble-hooking mods (e.g. ImpulseTriggersVI).
    if let Some(sdl) = program.as_deref().map(|dir| dir.join("SDL3.dll")).filter(|p| p.is_file()) {
        match load_library_ex(&sdl, true) {
            Ok(()) => tracing::info!(path = %sdl.display(), "SDL3 loaded for mods"),
            Err(code) => tracing::warn!(path = %sdl.display(), error = code, "SDL3 failed to load"),
        }
    }
    // Load benchmark harness DLLs if explicitly requested via environment.
    for dll in listed_dlls() {
        match load_library_ex(&dll, true) {
            Ok(()) => tracing::info!(path = %dll.display(), "listed DLL loaded"),
            Err(code) => tracing::warn!(path = %dll.display(), error = code, "listed DLL failed to load"),
        }
    }

    let compat = compat_enabled();
    let compat_path = compat && compat_path_enabled() && host_name::configured().is_none();
    let base = process_base();
    let title_watch = compat && title_watch::enabled();

    let pair_dir = env_dir("TEQUILA_FMP_PAIR").filter(|p| {
        fmp_pair_dir(&dirs).is_some_and(|d| std::path::absolute(d).ok().as_ref() == Some(p))
    });
    if compat {
        for dir in root.iter().chain(&dirs) {
            add_dll_dir(dir);
        }
    }

    let initial = pair_dir
        .as_deref()
        .map_or_else(Vec::new, |dir| start_fmp(dir, compat, base, original_size_of_image, original_entry_rva));
    let early_pair = pair_dir.as_ref().map(|_| initial.len());

    // After the pair: a Native-aware host checks the mapped size first.
    if title_size::hold(base, original_size_of_image, title_size::wanted()) {
        // The mapped import directory lies above the title's size. Mods find the original's inside it.
        prepare_gameinput_once();
    }
    // The size the header says now, before the compatibility header changes it for a while.
    let mapped_size = (base != 0).then(|| mapped_image_size(base)).flatten().map_or(0, |size| size as u32);

    let _name = host_name::apply();
    let mut homestead = homestead::layout(program.as_deref(), &dirs).filter(|_| compat);
    if homestead.is_some()
        && ["NEAT_HOMESTEAD_START", "TEQUILA_HOMESTEAD_START"]
            .iter()
            .any(|k| std::env::var(k).is_ok_and(|v| asks_off(&v)))
    {
        tracing::info!("mods: Homestead is loaded in its turn, and nobody waits for it");
        homestead = None;
    }
    if let Some(layout) = homestead {
        tracing::info!(?layout, "mods: Homestead goes first and other mods wait up to 3 s until it finds the game");
    }
    let bridge = homestead == Some(homestead::Layout::Bridge);
    let compat_path = compat_path && !bridge;

    let (proxies, vise_proxy_loaded) = match program.as_deref() {
        Some(prog) => load_root_proxies(prog, compat, compat_path),
        None => (Vec::new(), false),
    };
    let mut loaded = Loaded { proxies, mods: initial };

    let has_mod_files = compat
        && dirs
            .iter()
            .any(|dir| folder::mod_files(dir).is_ok_and(|f| f.iter().any(|p| early_pair.is_none() || !fmp_library(p))));
    let vise_present = if bridge {
        true
    } else if compat && base != 0 {
        vise_handoff(base, root.as_deref(), vise_proxy_loaded)
    } else {
        vise_proxy_loaded
    };
    let mut _pe_size_guard = if has_mod_files
        && base != 0
        && should_patch_pe_compat(std::env::var("LARP_MOD_PE_COMPAT").ok().as_deref().or(bridge.then_some("1")), vise_present)
    {
        classic_window(base, original_size_of_image, original_entry_rva)
    } else {
        None
    };

    let root_exe = root.as_deref().map(|r| r.join("neat.exe"));
    let mut start = homestead.map(|_| homestead::Start::before(&dirs[0]));
    let mut bbc = bbc::Pending::default();
    let load_one = |path: &Path| -> Result<(), u32> {
        let outside_native = match (program.as_deref(), path.parent()) {
            (Some(prog), Some(parent)) => !parent.starts_with(prog),
            _ => false,
        };
        let _path_guard = if compat_path && outside_native {
            root_exe.as_deref().map(host_name::apply_path)
        } else {
            None
        };
        let watch = title_watch::before(path, title_watch);
        let result = load_library_handle(path, compat).map(|handle| {
            if compat && has_ext(path, "dll") {
                // SAFETY: handle stays loaded until process exit.
                unsafe { bbc.consider(handle, path) };
            }
        });
        if let Some(watch) = watch {
            // SAFETY: title mapping and loaded mod lifetime.
            unsafe { watch.after(path, result.is_ok(), base, mapped_size) };
        }
        if homestead::is(path)
            && let Some(start) = start.take()
        {
            drop(_path_guard);
            if result.is_ok() {
                start.wait();
            }
            if bridge {
                drop(_pe_size_guard.take());
            }
        }
        result
    };

    let mut pending = vicehook::Pending::new(
        compat && (vise_present || module_loaded("vise_core.dll")),
        program.as_deref(),
        root.as_deref(),
        compat_path,
    );
    load_from(&mut pending, &dirs, homestead.is_some(), early_pair, load_one, |event| {
        if let ModEvent::Loaded(path) | ModEvent::LeftToHost { asi: path, .. } = &event {
            if let Some(name) = path.file_name() {
                let name = name.to_string_lossy();
                if is_external_input_mod_name(&name) && !truekeys::is_its_name(&name) {
                    hustler_input::note_external_input_mod(&name);
                }
                loaded.mods.push(name.into_owned());
            }
        }
        if let ModEvent::Loaded(path) = &event
            && path.file_name().is_some_and(|name| hustler_input::DUALSENSE_MOD.iter().any(|known| name.eq_ignore_ascii_case(known)))
        {
            hustler_input::defer_haptics_to_mod();
        }
        report(event);
    });
    drop(_pe_size_guard);

    let waiting = pending.deferred().chain(truekeys_mod::deferred()).map(file_name);
    let all: Vec<String> = loaded.proxies.iter().chain(&loaded.mods).cloned().chain(waiting).collect();
    ANY_LOADED.store(!all.is_empty(), Ordering::Release);
    const JOBS: &str = "LARP_PC_JOB_LOOK";
    if !all.is_empty() && std::env::var_os(JOBS).is_none() {
        tracing::info!("mods: the engine's workers sleep as the engine has it, for the mods' sake");
        // SAFETY: Windows guards its variables itself; ours are read later on.
        unsafe { std::env::set_var(JOBS, "0") };
    }
    if fastermp_pair(&loaded.mods) {
        hustler_input::use_fastermp_keys();
        tracing::info!("FasterMP: both DLLs loaded, F8/F9 reserved for FasterMP during gameplay");
    }
    let _ = LOADED.set(loaded);
    (pending, bbc)
}

/// To an error while the game starts: what of others' was loaded before it, if anything.
pub fn blamed(why: String) -> String {
    let loaded = LOADED.get();
    let plugins = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("plugins")));
    let plugins = plugins.map_or_else(Vec::new, |dir| others_plugins(&dir, loaded.map_or(&[], |loaded| &loaded.mods), module_loaded));
    let why = match loaded {
        Some(loaded) => with_mods(why, loaded),
        None => why,
    };
    with_plugins(why, &plugins)
}

fn others_plugins(dir: &Path, ours: &[String], there: impl Fn(&str) -> bool) -> Vec<String> {
    let mut names: Vec<String> = folder::mod_files(dir).unwrap_or_default().iter().map(|path| file_name(path)).collect();
    names.retain(|name| !name.to_ascii_lowercase().starts_with("vise") && !ours.iter().any(|mine| mine.eq_ignore_ascii_case(name)) && there(name));
    names.sort_unstable();
    names
}

const CHANGED_BEFORE: &str = "is not the code the hook was written for";

fn with_plugins(why: String, plugins: &[String]) -> String {
    if plugins.is_empty() || !why.contains(CHANGED_BEFORE) {
        return why;
    }
    format!(
        "what lies in native\\plugins ({}) has probably changed the game's code first. Turn it off on the launcher's Mods page or move it out of there, and \
         start again. What failed: {why}",
        plugins.join(", ")
    )
}

fn with_mods(why: String, loaded: &Loaded) -> String {
    let kinds = [("root proxies", &loaded.proxies), ("mods", &loaded.mods)];
    let named: Vec<String> = kinds.iter().filter(|(_, names)| !names.is_empty()).map(|(kind, names)| format!("{kind}: {}", names.join(", "))).collect();
    if named.is_empty() { why } else { format!("{why}. Loaded before failure ({})", named.join("; ")) }
}

fn asks_off(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")
}

fn report(event: ModEvent) {
    match event {
        ModEvent::Loaded(dll) => {
            let name = file_stem(&dll);
            tracing::info!(mod_name = %name, path = %dll.display(), "mod loaded");
        }
        ModEvent::Failed(dll, code) => {
            let name = file_stem(&dll);
            let meaning = error_meaning(code).unwrap_or("Windows says no more");
            tracing::warn!(mod_name = %name, path = %dll.display(), error = code, "mod failed to load: {meaning}");
        }
        ModEvent::LeftToHost { asi, host } => {
            let name = file_stem(&asi);
            tracing::info!(mod_name = %name, path = %asi.display(), host = %host.display(), "mod left to its plugin host");
        }
        ModEvent::Disabled(dll) => {
            let name = file_stem(&dll);
            tracing::info!(mod_name = %name, path = %dll.display(), "mod skipped (disabled)");
        }
        ModEvent::Off(marker) => {
            tracing::info!(marker = %marker.display(), "mods: off");
        }
        ModEvent::Summary { loaded, failed, disabled } => {
            tracing::info!(loaded, failed, disabled, "mods summary");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) struct Temp(pub(super) PathBuf);

    impl Temp {
        pub(super) fn new(test: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("neat-mods-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }

        pub(super) fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn run(folders: Vec<Vec<&str>>, fail: &[&str]) -> Vec<ModEvent> {
        let folders = folders.into_iter().map(|f| (Vec::new(), f.into_iter().map(PathBuf::from).collect())).collect();
        let mut events = Vec::new();
        load_folders(
            folders,
            &mut Default::default(),
            |p| if fail.iter().any(|f| p.ends_with(f)) { Err(126) } else { Ok(()) },
            |e| events.push(e),
        );
        events
    }

    fn from(dirs: &[&Path], fail: &[&str]) -> Vec<ModEvent> {
        let dirs: Vec<PathBuf> = dirs.iter().map(|d| d.to_path_buf()).collect();
        let mut events = Vec::new();
        load_from(&mut Default::default(), &dirs, false, None, |p| if fail.iter().any(|f| p.ends_with(f)) { Err(193) } else { Ok(()) }, |e| events.push(e));
        events
    }

    #[test]
    fn the_folders_are_root_and_native_mods() {
        let below = dirs_of(None, Some(Path::new("root/bin/native")));
        assert_eq!(below, ["root/bin/mods", "root/bin/native/mods"].map(PathBuf::from));
        let beside = dirs_of(Some("mine".into()), Some(Path::new("root/bin")));
        assert_eq!(beside, ["mine", "root/bin/mods"].map(PathBuf::from));
        assert!(dirs_of(None, None).is_empty());
    }

    #[test]
    fn external_input_mod_names_match_case_insensitively() {
        for name in ["native_input.dll", "NATIVE_INPUT.DLL", "TrueKeys.dll", "truekey.dll", "TrueKeys.ASI", "truekey.asi", "Native-TrueKeys.dll", "native_truekeys.dll"] {
            assert!(is_external_input_mod_name(name), "expected {name} to match");
        }
        assert!(!is_external_input_mod_name("worldsmith.dll"));
    }

    #[test]
    fn gameinput_lookup_requires_the_exact_ordinal_and_an_aligned_in_image_slot() {
        use larp_pe::{ImportEntry, ImportModule, ImportSymbol};
        let lookup = |dll: &str, symbol, iat_slot_rva| {
            let entries = vec![ImportEntry { symbol, iat_slot_rva }];
            gameinput_rva(&[ImportModule { dll: dll.into(), entries }], 0x2000)
        };
        let ordinal = ImportSymbol::Ordinal(1);
        assert_eq!(lookup("GameInput.DLL", ordinal.clone(), 0x1ff8), Some(0x1ff8));
        assert_eq!(lookup("notgameinput.dll", ordinal.clone(), 0x1000), None);
        assert_eq!(lookup("gameinput.dll", ImportSymbol::Ordinal(2), 0x1000), None);
        assert_eq!(lookup("gameinput.dll", ImportSymbol::Name { hint: 1, name: "#1".into() }, 0x1000), None);
        for invalid in [0, 0x1001, 0x2000, 0xffff_fff8] {
            assert_eq!(lookup("gameinput.dll", ordinal.clone(), invalid), None);
        }
    }

    #[test]
    fn an_error_at_the_start_names_root_proxies_and_mods_apart() {
        let said = |proxies: &[&str], mods: &[&str]| {
            let [proxies, mods] = [proxies, mods].map(|names| names.iter().map(|name| name.to_string()).collect());
            with_mods("it is another at +1".into(), &Loaded { proxies, mods })
        };
        assert_eq!(said(&[], &[]), "it is another at +1");
        assert_eq!(said(&["xinput1_4.dll"], &["a.dll", "b.asi"]), "it is another at +1. Loaded before failure (root proxies: xinput1_4.dll; mods: a.dll, b.asi)");
        assert_eq!(said(&["xinput1_4.dll", "winmm.dll"], &[]), "it is another at +1. Loaded before failure (root proxies: xinput1_4.dll, winmm.dll)");
        assert_eq!(said(&[], &["a.dll"]), "it is another at +1. Loaded before failure (mods: a.dll)");
    }

    #[test]
    fn a_plugin_that_changed_the_code_first_is_named_first() {
        let temp = Temp::new("others-plugins");
        temp.write("Kerosene/keep.txt", "");
        for name in ["zebra.asi", "Kerosene.asi", "VISE-luau.asi", "both.asi", "idle.asi", "Kerosene.ini"] {
            temp.write(name, "");
        }
        let plugins = others_plugins(&temp.0, &["BOTH.asi".into()], |name| name != "idle.asi");
        assert_eq!(plugins, ["Kerosene.asi", "zebra.asi"]);
        let other = format!("the game's files, paths at +11348f0: {}", larp_loader::DetourError::OtherCode(0x1_4113_48F0));
        let said = with_plugins(other.clone(), &plugins);
        assert!(said.starts_with("what lies in native\\plugins (Kerosene.asi, zebra.asi) has probably changed the game's code first."), "{said}");
        assert_eq!(with_plugins(other.clone(), &[]), other);
        assert_eq!(with_plugins("there is no render.pack".into(), &plugins), "there is no render.pack");
    }

    #[test]
    fn loads_dlls_and_asis_and_skips_duplicate_names() {
        let events = run(vec![vec!["a/menu.dll", "a/trainer.asi"], vec!["b/MENU.dll", "b/other.dll"]], &[]);
        assert_eq!(events, vec![ModEvent::Loaded("a/menu.dll".into()), ModEvent::Loaded("a/trainer.asi".into()), ModEvent::Loaded("b/other.dll".into())]);
    }

    #[test]
    fn asis_beside_vicehook_are_left_to_it_unless_it_fails() {
        let events = run(vec![vec!["m/x.asi", "m/ViceHook.dll"]], &[]);
        assert_eq!(events, vec![ModEvent::Loaded("m/ViceHook.dll".into()), ModEvent::LeftToHost { asi: "m/x.asi".into(), host: "m/ViceHook.dll".into() }]);
        let events = run(vec![vec!["m/x.asi", "m/ViceHook.dll"]], &["ViceHook.dll"]);
        assert_eq!(events, vec![ModEvent::Failed("m/ViceHook.dll".into(), 126), ModEvent::Loaded("m/x.asi".into())]);
    }

    #[test]
    fn follows_the_load_order_skips_disabled_and_counts() {
        let temp = Temp::new("order");
        let a = temp.write("mods/a.dll", "");
        let b = temp.write("mods/b.asi", "");
        let c = temp.write("mods/c.dll", "");
        let off = temp.write("mods/disabled/d.dll", "");
        temp.write("mods/load-order.txt", "# first\r\n\r\nC.DLL\r\nunknown.dll\r\nd.dll\r\nc.dll\r\n");
        assert_eq!(
            from(&[&temp.0.join("mods")], &["a.dll"]),
            vec![
                ModEvent::Loaded(c),
                ModEvent::Failed(a, 193),
                ModEvent::Loaded(b),
                ModEvent::Disabled(off),
                ModEvent::Summary { loaded: 2, failed: 1, disabled: 1 },
            ]
        );
    }

    #[test]
    fn the_off_marker_of_any_folder_turns_every_folder_off() {
        let temp = Temp::new("off");
        temp.write("one/a.dll", "");
        temp.write("two/b.dll", "");
        let marker = temp.write("two/all-off.txt", "");
        assert_eq!(from(&[&temp.0.join("one"), &temp.0.join("two")], &[]), vec![ModEvent::Off(marker)]);
    }

    #[test]
    fn fastermp_requires_both_libraries() {
        assert!(!fastermp_pair(&[]));
        assert!(!fastermp_pair(&["sixm.dll".into()]));
        assert!(!fastermp_pair(&["sixm_host.dll".into(), "other.dll".into()]));
        assert!(fastermp_pair(&["SixM.dll".into(), "SIXM_HOST.DLL".into()]));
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
    fn import_directory_and_pe_compat_helpers_validate_bounds() {
        let section = |characteristics| {
            [larp_pe::SectionInfo { name: ".rdata".into(), virtual_size: 0x1000, rva: 0x2000, file_size: 0x1000, file_offset: 0x400, characteristics }]
        };
        assert_eq!(import_directory_size(0x2000, 3, &section(0x4000_0040)), Some(80));
        assert_eq!(import_directory_size(0x2000, 3, &section(0x40)), None);
        assert!(should_patch_pe_compat(None, false));
        assert!(!should_patch_pe_compat(None, true));
        assert!(should_patch_pe_compat(Some("1"), true));
        assert!(!should_patch_pe_compat(Some("0"), false));

        let mut head = vec![0u8; 0x400];
        head[0x3c..0x40].copy_from_slice(&0x100u32.to_le_bytes());
        head[0x100..0x104].copy_from_slice(b"PE\0\0");
        head[0x118..0x11a].copy_from_slice(&0x20Bu16.to_le_bytes());
        head[0x118 + 108..0x118 + 112].copy_from_slice(&16u32.to_le_bytes());
        set_import_directory(&mut head, 0x1234_5678, 80).unwrap();
        assert_eq!(u32::from_le_bytes(head[0x190..0x194].try_into().unwrap()), 0x1234_5678);
        patch_pe_header_bytes(&mut head, 0x0b06_d000, 0x00ab_cdef).unwrap();
        patch_pe_size_of_image_bytes(&mut head, 0x0b07_3000).unwrap();
        assert_eq!(u32::from_le_bytes(head[0x128..0x12c].try_into().unwrap()), 0x00ab_cdef);
        assert_eq!(u32::from_le_bytes(head[0x150..0x154].try_into().unwrap()), 0x0b07_3000);
    }
}
