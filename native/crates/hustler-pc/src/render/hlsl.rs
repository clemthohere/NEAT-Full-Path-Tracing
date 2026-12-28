//! HLSL compiled at run time, for the few passes of ours that have no
//! precompiled program beside them (the DLSS Ray Reconstruction guide
//! decode and mask combine, in [`super::rrdecode`] and [`super::rrmask`],
//! ported from the old renderer's `host::compile`).
//!
//! `d3dcompiler_47.dll` is loaded from `System32` only and `D3DCompile` is
//! called by pointer, as NVAPI is loaded in [`super::reflex`]: nothing of
//! the compiler is linked into this program, and no shader compiler ships
//! with it. Where the library or the export is not there, or the source
//! does not compile, the caller falls back (Super Resolution, in the
//! passes' case) and the failure is said once per shader. Compiled blobs
//! are kept by (entry, target) for the run, so a source is compiled at
//! most once.
//!
//! The compiler takes 8 to 10 seconds for a guide decode, so what it made is
//! kept on disk too ([`keep_in`]), a file for each (entry, target) that says
//! of which source it is.
//!
//! The compiler is called with flags 0, as the old renderer's
//! `host::compile` calls it.
use std::collections::BTreeMap;
use std::ffi::{CString, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D::ID3DBlob;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
#[cfg(windows)]
use windows::core::{PCSTR, w};

/// `D3DCompile` (`d3dcompiler_47.dll`): source and its length, a name for
/// messages, no defines and no include handler, the entry point and
/// target, flags, and the code and error blobs it writes. Declared here,
/// as the `windows` features this crate asks for carry no `Fxc`.
#[cfg(windows)]
type CompileFn = unsafe extern "system" fn(
    source: *const c_void,
    source_bytes: usize,
    name: PCSTR,
    defines: *const c_void,
    include: *const c_void,
    entry: PCSTR,
    target: PCSTR,
    flags1: u32,
    flags2: u32,
    code: *mut Option<ID3DBlob>,
    errors: *mut Option<ID3DBlob>,
) -> i32;

/// `D3DCompile`, loaded once from `System32`; `None` where it is not there
/// (said by [`compile`]'s caller, once per shader).
#[cfg(windows)]
fn compiler() -> Option<CompileFn> {
    static FOUND: OnceLock<Option<CompileFn>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        // SAFETY: the platform's compiler library from Windows' folder, for
        // good; the export has the signature above (`d3dcompiler.h`), and a
        // null answer is refused before it is called.
        unsafe {
            let library = LoadLibraryExW(w!("d3dcompiler_47.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let at = GetProcAddress(library, PCSTR(c"D3DCompile".as_ptr().cast::<u8>()))?;
            Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, CompileFn>(at))
        }
    })
}

/// Compiled blobs and the failures that preceded them, by (entry, target):
/// a shader is compiled once for the run, and a failure is not retried.
static BLOBS: Mutex<BTreeMap<(&'static str, &'static str), Result<Vec<u8>, String>>> = Mutex::new(BTreeMap::new());

/// Who compiles one of them has its turn: whoever wants the same meanwhile waits for it.
static TURNS: Mutex<BTreeMap<(&'static str, &'static str), Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

/// The folder for what was compiled, if anything is kept.
static KEPT: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Where compiled programs are kept from run to run (none: they are not). Said before the first is asked for.
pub(super) fn keep_in(folder: Option<PathBuf>) {
    let folder = folder.filter(|f| std::fs::create_dir_all(f).inspect_err(|e| tracing::warn!("HLSL: {}: {e}", f.display())).is_ok());
    let _ = KEPT.set(folder);
}

const MARK: usize = blake3::OUT_LEN;

/// What a kept file begins with: marks of the source it is of and of the code behind them.
fn marks(source: &str, code: &[u8]) -> [[u8; MARK]; 2] {
    [source.as_bytes(), code].map(|b| *blake3::hash(b).as_bytes())
}

/// The code in a file, if it is whole and of this source.
fn kept(file: &Path, source: &str) -> Option<Vec<u8>> {
    let bytes = std::fs::read(file).ok()?;
    let (head, code) = bytes.split_at_checked(2 * MARK)?;
    (head == marks(source, code).as_flattened()).then(|| code.to_vec())
}

/// The kept code of a source, else what `make` has of it, which is kept then.
fn through(file: &Path, source: &str, make: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
    if let Some(code) = kept(file, source) {
        return Ok(code);
    }
    let code = make()?;
    if let Err(why) = super::ahead::replace(file, &[marks(source, &code).as_flattened(), &code].concat()) {
        tracing::warn!("HLSL: {}: {why}", file.display());
    }
    Ok(code)
}

/// Whether [`compile`] has nothing to do for it, because an earlier run kept what it made.
pub(super) fn is_kept(source: &str, entry: &str, target: &str) -> bool {
    KEPT.get().and_then(Option::as_ref).is_some_and(|folder| kept(&file(folder, entry, target), source).is_some())
}

fn file(folder: &Path, entry: &str, target: &str) -> PathBuf {
    folder.join(format!("{entry}.{target}"))
}

/// A blob's bytes, as text shows them.
fn text(blob: &ID3DBlob) -> String {
    // SAFETY: a live blob's own bytes.
    let bytes = unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()) };
    String::from_utf8_lossy(bytes).into_owned()
}

/// Compiles `source` for `entry` at `target` (`cs_5_1` for the passes here),
/// once per (entry, target) pair for the run. An error says what the
/// compiler said, or why it could not be asked.
#[cfg(windows)]
pub(crate) fn compile(source: &str, entry: &'static str, target: &'static str) -> Result<Vec<u8>, String> {
    let key = (entry, target);
    let turn = TURNS.lock().unwrap_or_else(PoisonError::into_inner).entry(key).or_default().clone();
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(made) = BLOBS.lock().unwrap_or_else(PoisonError::into_inner).get(&key) {
        return made.clone();
    }
    let make = || compile_now(source, entry, target);
    let made = match KEPT.get().and_then(Option::as_ref) {
        Some(folder) => through(&file(folder, entry, target), source, make),
        None => make(),
    };
    if let Err(why) = &made {
        tracing::warn!(entry, target, why, "HLSL: a shader of ours did not compile; what needs it falls back (said once per shader)");
    }
    BLOBS.lock().unwrap_or_else(PoisonError::into_inner).insert(key, made.clone());
    made
}

#[cfg(not(windows))]
pub(crate) fn compile(_source: &str, _entry: &'static str, _target: &'static str) -> Result<Vec<u8>, String> {
    Err("D3DCompile is a Windows library: there is no shader compiler here".into())
}

/// The one compilation of [`compile`], on Windows.
#[cfg(windows)]
fn compile_now(source: &str, entry: &str, target: &str) -> Result<Vec<u8>, String> {
    let compile = compiler().ok_or("d3dcompiler_47.dll (D3DCompile) is not in System32")?;
    let entry = CString::new(entry).map_err(|_| "the entry point has a zero byte".to_owned())?;
    let target = CString::new(target).map_err(|_| "the target has a zero byte".to_owned())?;
    let name = CString::new("larp").expect("a plain name");
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    // SAFETY: the source, names and compiler live through the call; the out
    // blobs are ours. No defines and no include handler: the sources here
    // are whole.
    let status = unsafe {
        compile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR(name.as_ptr().cast::<u8>()),
            std::ptr::null(),
            std::ptr::null(),
            PCSTR(entry.as_ptr().cast::<u8>()),
            PCSTR(target.as_ptr().cast::<u8>()),
            0,
            0,
            &mut code,
            &mut errors,
        )
    };
    match (code, status) {
        (Some(code), status) if status >= 0 => Ok(text_bytes(&code)),
        (_, status) => {
            let said = errors.as_ref().map(|e| text(e)).unwrap_or_default();
            Err(if said.is_empty() {
                format!("D3DCompile: HRESULT {status:#x}")
            } else {
                format!("D3DCompile: HRESULT {status:#x}: {said}")
            })
        }
    }
}

/// A blob's bytes.
fn text_bytes(blob: &ID3DBlob) -> Vec<u8> {
    // SAFETY: a live blob's own bytes.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()) }.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_compiled_is_kept_until_its_source_changes() {
        let folder = std::env::temp_dir().join(format!("hustler-hlsl-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("entry.cs_5_1");
        let ask = |source: &str, new: &[u8]| through(&file, source, || Ok(new.to_vec())).unwrap();
        assert_eq!(ask("a", b"one"), b"one");
        assert_eq!(ask("a", b"two"), b"one");
        assert_eq!(ask("b", b"two"), b"two");
        // A file that is not whole is made again, and what does not compile leaves none.
        std::fs::write(&file, &std::fs::read(&file).unwrap()[..2 * MARK + 1]).unwrap();
        assert_eq!(ask("b", b"three"), b"three");
        assert!(through(&file, "c", || Err("no".into())).is_err());
        assert_eq!(ask("b", b"four"), b"three");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_shader_of_ours_compiles_when_the_platform_compiler_is_there() {
        // (Where there is no compiler the passes fall back; that is not a
        // failure of this test's subject. On Windows the compiler is part
        // of the platform, so the sources here are held to compile.)
        #[cfg(windows)]
        {
            let source = "[numthreads(1,1,1)] void hustler_hlsl_probe() {}\n";
            // (A name no pass uses: the cache must not serve another's blob.)
            match compile(source, "hustler_hlsl_probe", "cs_5_1") {
                Ok(code) => assert!(!code.is_empty()),
                Err(why) => assert!(why.contains("d3dcompiler_47"), "a compile failed for another reason: {why}"),
            }
            // (And a call again gives the same answer, compiled or not.)
            assert_eq!(
                compile(source, "hustler_hlsl_probe", "cs_5_1").map(|c| c.len()),
                compile(source, "hustler_hlsl_probe", "cs_5_1").map(|c| c.len())
            );
        }
        #[cfg(not(windows))]
        assert!(compile("", "probe", "cs_5_1").is_err());
    }
}
