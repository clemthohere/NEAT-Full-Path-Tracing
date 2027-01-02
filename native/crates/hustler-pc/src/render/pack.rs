//! `native.pack`: the finished PC programs of the whole game in one file.
//!
//! The file, all numbers little endian: `HUSTLER2`, the number of programs (u32), nought (u32); for each program 56 bytes, by rising key:
//! hash (u64), stage (u8, the order of [`Stage`]), form (u8), nought (u16), length of the code (u32), place in the file (u64), 24 bytes
//! that mark what it was made from, length of the binding data (u32), nought (u32); then for each its binding data and its code, a DXIL
//! container.
//!
//! It is mapped, not read: 800 MB of which a place of the game needs a few dozen, and the driver takes the code from where it lies.
//! A program's binding data is read when it is first asked for and kept.
//!
//! Of the forms seven are of use here. [`USUAL`] is the program as it is. [`JOINED`] is one half of a pair of a mesh and a pixel program
//! whose values between them would not fit a mesh program's output if the mesh program handed on all it can: there the usual mesh program
//! hands on its positions alone (what the depth passes want), and the joined one the values the pixel program reads. A joined program
//! reads the same bindings as its usual form, so the file has none beside it. [`super::joined`] says which are whose. [`RAW`] is other code
//! for a compute program written by hand, bound as its usual form too ([`super::raw_shadows`]). [`PACKED`] is one half of a pair of which the
//! card holds more groups of the mesh program at a time ([`super::meshtrim`]), bound so too, and [`WRITTEN`] and [`WRITTEN_PACKED`] are a mesh
//! program written by hand for the place of the usual form and of the packed one. [`OTHER`] is a whole program with bindings of its own: the
//! translation where the usual form is written by hand, and the other way round for those that make the picture for a screen in HDR.
use std::cell::Cell;
use std::cmp::Ordering;
use std::fs::File;
use std::io::Read;
use std::ops::Deref;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READONLY, PrefetchVirtualMemory, UnmapViewOfFile,
    WIN32_MEMORY_RANGE_ENTRY,
};
use windows::Win32::System::Threading::GetCurrentProcess;

use super::bindings::Bindings;
use super::compiled;
use super::desc::Stage;

const TAG: &[u8; 8] = b"HUSTLER2";
const HEAD: usize = 16;
const ENTRY: usize = 56;
const STAGES: [Stage; 5] = [Stage::Quad, Stage::Vertex, Stage::Pixel, Stage::Compute, Stage::Mesh];

/// A program as it is.
const USUAL: u8 = 0;
/// One half of a mesh and pixel pair joined with each other.
const JOINED: u8 = 2;
/// A shadow program for Ray Reconstruction.
const RAW: u8 = 3;
/// One half of a mesh and pixel pair that hands its 16-bit values on two to a dword.
const PACKED: u8 = 4;
/// A mesh program of ours in the terms of the translation, for the place of the usual form and of the packed one.
const WRITTEN: u8 = 5;
const WRITTEN_PACKED: u8 = 6;
/// Of a program there is a translation of and one written by hand: the one that is not the usual form.
const OTHER: u8 = 7;
/// Finer hair strands & reduced close-up hair blur with DLSS/DLAA (`LARP_PC_RENDER_HAIR`, default on).
/// Ported from Tequila v1.1.0 (`recompdev/tequila`, `0551f426` / `83e6347f`, GPL-3.0-or-later).
pub(super) const FINE_HAIR: u8 = 85;
pub(super) const STRANDS: u64 = 0x1df9_1ec8_1a67_8fd0;
pub(super) const HAIR_BLUR: u64 = 0x3c0e_9845_3749_9224;

fn fine_hair_wanted_env(raw: Option<&str>) -> bool {
    !raw.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Whether Finer Hair (`LARP_PC_RENDER_HAIR`) is enabled (default ON unless explicitly turned off).
pub(super) fn fine_hair_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| fine_hair_wanted_env(std::env::var("LARP_PC_RENDER_HAIR").ok().as_deref()))
}

thread_local! {
    /// Per-thread override of [`super::hdr::never`] while precompiling both SDR (`true`) and HDR (`false`) forms of `hdr_join::ALL` shaders.
    static NEVER_HDR_OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Runs `f` on this thread with `hdr_join::ALL` shaders selecting their SDR (`OTHER`, `hdr == false`) or HDR (`USUAL`, `hdr == true`) form,
/// without touching [`super::hdr`]'s global state.
pub(super) fn with_hdr<R>(hdr: bool, f: impl FnOnce() -> R) -> R {
    struct Guard(Option<bool>);
    impl Drop for Guard {
        fn drop(&mut self) {
            NEVER_HDR_OVERRIDE.set(self.0);
        }
    }
    let _guard = Guard(NEVER_HDR_OVERRIDE.replace(Some(!hdr)));
    f()
}

/// Whether the mesh programs written by hand run in the place of their translations. `LARP_NATIVE_MESHES=0`: the translations do.
fn written_meshes() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("LARP_NATIVE_MESHES").is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false")))
}

/// Whether program `hash` runs in its [`OTHER`] form. The programs that make the picture do where there is no screen in HDR: only their translation
/// takes the settings for one. `LARP_PC_RENDER_TITLES` asks for the translations, to tell whose a fault is or what a program saves: `1` for all of
/// them, or hashes with `+` between them.
fn other_wanted(hash: u64) -> bool {
    static ASKED: OnceLock<(bool, Vec<u64>)> = OnceLock::new();
    let (all, some) = ASKED.get_or_init(|| asked(&std::env::var("LARP_PC_RENDER_TITLES").unwrap_or_default()));
    runs_other(hash, *all || some.contains(&hash), || NEVER_HDR_OVERRIDE.get().unwrap_or_else(super::hdr::never))
}

fn runs_other(hash: u64, translated: bool, never_hdr: impl FnOnce() -> bool) -> bool {
    if Pack::is_hdr_join(hash) { !translated && never_hdr() } else { translated }
}

fn asked(list: &str) -> (bool, Vec<u64>) {
    let hashes = list.split('+').map(str::trim).filter(|h| h.len() == 16).filter_map(|h| u64::from_str_radix(h, 16).ok());
    (list.trim() == "1", hashes.collect())
}

/// The file in memory, for as long as anything of it is in use.
struct Map {
    at: *const u8,
    len: usize,
}
// SAFETY: a read-only view of a file, unmapped by the last owner.
unsafe impl Send for Map {}
// SAFETY: as above, nobody writes it.
unsafe impl Sync for Map {}

impl Map {
    fn of(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let len = file.metadata().map_err(|e| format!("{}: {e}", path.display()))?.len();
        // (An empty file cannot be mapped.)
        if len < HEAD as u64 {
            return Err(format!("{}: {len} bytes are no pack of programs", path.display()));
        }
        // SAFETY: a read-only mapping of the whole open file. The view keeps the mapping and the file alive by itself, so both handles
        // may go. Opened as `File` opens it, others may still replace the file by renaming another over it, but not shorten it while it
        // is mapped.
        let at = unsafe {
            let mapping = CreateFileMappingW(HANDLE(file.as_raw_handle()), None, PAGE_READONLY, 0, 0, None).map_err(|e| format!("{}: {e}", path.display()))?;
            let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
            let why = windows::core::Error::from_thread();
            let _ = CloseHandle(mapping);
            if view.Value.is_null() {
                return Err(format!("{}: {why}", path.display()));
            }
            view.Value
        };
        Ok(Self { at: at.cast::<u8>(), len: len as usize })
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: the view is `len` bytes and lives as long as this.
        unsafe { std::slice::from_raw_parts(self.at, self.len) }
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: the view made in `of`, unmapped once.
        unsafe {
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.at.cast_mut().cast() });
        }
    }
}

struct Entry {
    hash: u64,
    stage: Stage,
    form: u8,
    at: usize,
    bindings: usize,
    code: usize,
    read: OnceLock<Result<Arc<Bindings>, String>>,
}

impl Entry {
    fn key(&self) -> (u64, Stage, u8) {
        (self.hash, self.stage, self.form)
    }
}

/// The code of a program: a DXIL container.
#[derive(Clone)]
pub struct Code(Held);

#[derive(Clone)]
enum Held {
    /// In a mapped file.
    File { map: Arc<Map>, at: usize, len: usize },
    /// In this program.
    Here(&'static [u8]),
}

impl Deref for Code {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match &self.0 {
            Held::File { map, at, len } => &map.bytes()[*at..*at + *len],
            Held::Here(code) => code,
        }
    }
}

/// A finished program.
#[derive(Clone)]
pub struct Program {
    pub code: Code,
    pub bindings: Arc<Bindings>,
}

/// A hand-optimized native shader override verified against its serialized bindings digest.
/// Ported from recompdev/tequila (4d90112, af14da5; GPL-3.0-or-later), with road normal bias fix
/// from VK / skuzadev (#1566) on `0xd4f7cbbbf181e452`.
struct BuiltinNative {
    hash: u64,
    stage: Stage,
    /// First 16 hex characters of the BLAKE3 digest of the usual-form serialized bindings.
    expected_binds: &'static str,
    nvidia_only: bool,
    dxil: &'static [u8],
}

const ROAD: u64 = 0xd4f7_cbbb_f181_e452;

/// Surfaces with lit windows, whose curve is asked at four places of the pixel (`tower_window.hlsli`).
/// `LARP_TOWER_WINDOWS=0` returns them to the pack. Ported from Tequila v2.0.0 (`d9757d4d`, freshdyn0
/// after LarpSandwich Native / MochaMishu).
const WINDOWS: [u64; 2] = [0x7bde_fdfd_e461_f6e3, 0xee41_ebc3_eb3f_bbdc];

/// PT-active subset of Tequila's optimized native shaders (volumetric clouds/fog, async instance
/// update, and road/G-buffer/tower-window pixel shaders that still execute when NEAT Path Tracing is active).
const BUILTIN_NATIVE: &[BuiltinNative] = &[
    BuiltinNative { hash: 0xa3d1_a26a_d0c8_c2cd, stage: Stage::Compute, expected_binds: "25f52bc05b2cda15", nvidia_only: false, dxil: include_bytes!("../../shaders/native_overrides/a3d1a26ad0c8c2cd.compute.dxil") },
    BuiltinNative { hash: 0x8bbc_bda6_008e_aa37, stage: Stage::Compute, expected_binds: "830e17076b798c16", nvidia_only: true, dxil: include_bytes!("../../shaders/native_overrides/8bbcbda6008eaa37.compute.dxil") },
    BuiltinNative { hash: 0x7bde_fdfd_e461_f6e3, stage: Stage::Pixel, expected_binds: "424d2e3960730684", nvidia_only: true, dxil: include_bytes!("../../shaders/native_overrides/7bdefdfde461f6e3.pixel.dxil") },
    BuiltinNative { hash: 0x7bde_fdfd_e461_f6e3, stage: Stage::Quad, expected_binds: "06273df02bf5ba90", nvidia_only: true, dxil: include_bytes!("../../shaders/native_overrides/7bdefdfde461f6e3.quad-mask-pixel.dxil") },
    BuiltinNative { hash: 0xd4f7_cbbb_f181_e452, stage: Stage::Pixel, expected_binds: "f2ed702b30a30473", nvidia_only: false, dxil: include_bytes!("../../shaders/native_overrides/d4f7cbbbf181e452.pixel.dxil") },
    BuiltinNative { hash: 0xd4f7_cbbb_f181_e452, stage: Stage::Quad, expected_binds: "f8e43aa648f034b1", nvidia_only: false, dxil: include_bytes!("../../shaders/native_overrides/d4f7cbbbf181e452.quad-mask-pixel.dxil") },
    BuiltinNative { hash: 0x48e7_4d16_cbfa_45e3, stage: Stage::Pixel, expected_binds: "42fdd800ffe05c54", nvidia_only: false, dxil: include_bytes!("../../shaders/native_overrides/48e74d16cbfa45e3.pixel.dxil") },
    BuiltinNative { hash: 0x48e7_4d16_cbfa_45e3, stage: Stage::Quad, expected_binds: "734ee5d5ecc0cbad", nvidia_only: false, dxil: include_bytes!("../../shaders/native_overrides/48e74d16cbfa45e3.quad-mask-pixel.dxil") },
    BuiltinNative { hash: 0x5b6e_ed17_c131_f881, stage: Stage::Compute, expected_binds: "99f67003c4a64cfc", nvidia_only: true, dxil: include_bytes!("../../shaders/native_overrides/5b6eed17c131f881.compute.dxil") },
    BuiltinNative { hash: 0xe5a6_ec76_5799_0b89, stage: Stage::Pixel, expected_binds: "a5d7b90b4626ae78", nvidia_only: false, dxil: include_bytes!("../../shaders/native_overrides/e5a6ec7657990b89.pixel.dxil") },
    BuiltinNative { hash: 0xe5a6_ec76_5799_0b89, stage: Stage::Quad, expected_binds: "7e298cd268871ac2", nvidia_only: false, dxil: include_bytes!("../../shaders/native_overrides/e5a6ec7657990b89.quad-mask-pixel.dxil") },
    BuiltinNative { hash: 0xee41_ebc3_eb3f_bbdc, stage: Stage::Pixel, expected_binds: "d4da1e5a1aa48930", nvidia_only: true, dxil: include_bytes!("../../shaders/native_overrides/ee41ebc3eb3fbbdc.pixel.dxil") },
    BuiltinNative { hash: 0xee41_ebc3_eb3f_bbdc, stage: Stage::Quad, expected_binds: "4ee8e35acbdeeaa1", nvidia_only: true, dxil: include_bytes!("../../shaders/native_overrides/ee41ebc3eb3fbbdc.quad-mask-pixel.dxil") },
];

struct Builtins {
    enabled: bool,
    shaders: &'static [BuiltinNative],
    nvidia: bool,
    road_normals: bool,
    windows: bool,
}

/// Says once for each program that an embedded one stays out because the pack binds that program otherwise (Tequila v2.0.0 `fc852abd`, napfkuchen1).
fn refused(hash: u64, stage: Stage, expected: &str, found: &str) {
    static SAID: std::sync::Mutex<Vec<(u64, Stage)>> = std::sync::Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !said.contains(&(hash, stage)) {
        said.push((hash, stage));
        tracing::warn!("PC renderer: the embedded {} program {hash:016x} is made for bindings {expected}, the pack has {found}: the pack's own runs", name(stage));
    }
}

impl Builtins {
    fn new(shaders: &'static [BuiltinNative], setting: Option<&str>, nvidia: bool, road_normals: bool, windows: bool) -> Self {
        let off = setting.is_some_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
        Self { enabled: !off, shaders: if off { &[] } else { shaders }, nvidia, road_normals, windows }
    }

    fn from_env() -> Self {
        let setting = std::env::var("LARP_PC_NATIVE_SHADERS").ok();
        let off = |name| std::env::var(name).is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
        let road_normals = !off("LARP_PC_ROAD_NORMALS");
        let windows = !off("LARP_TOWER_WINDOWS");
        Self::new(BUILTIN_NATIVE, setting.as_deref(), super::card::is_nvidias(), road_normals, windows)
    }

    fn builtin_native(&self, hash: u64, stage: Stage, bindings_bytes: &[u8]) -> Option<Code> {
        if hash == ROAD && !self.road_normals {
            return None;
        }
        if !self.windows && WINDOWS.contains(&hash) {
            return None;
        }
        let shader = self.shaders.iter().find(|s| s.hash == hash && s.stage == stage && (!s.nvidia_only || self.nvidia))?;
        let digest = blake3::hash(bindings_bytes).to_hex();
        if shader.expected_binds != &digest[..16] {
            refused(hash, stage, shader.expected_binds, &digest[..16]);
            return None;
        }
        Some(Code(Held::Here(shader.dxil)))
    }
}

pub struct Pack {
    map: Arc<Map>,
    /// The programs of the two forms, by rising key.
    programs: Vec<Entry>,
    /// See [`Self::with_others`].
    others: Option<PathBuf>,
    builtins: Builtins,
}

impl Pack {
    /// Has Windows read all of the file, in order, while others go on. For whoever is about to look into every program: one by one, a hard disk
    /// takes ten times as long.
    pub fn read_ahead(&self) {
        let map = self.map.clone();
        let read = move || {
            let all = WIN32_MEMORY_RANGE_ENTRY { VirtualAddress: map.at.cast_mut().cast(), NumberOfBytes: map.len };
            // SAFETY: the view is there as long as this.
            if let Err(e) = unsafe { PrefetchVirtualMemory(GetCurrentProcess(), &[all], 0) } {
                tracing::debug!("the programs are read as they are needed: {e}");
            }
        };
        let _ = std::thread::Builder::new().name("pc-pack".into()).spawn(read);
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let map = Map::of(path)?;
        let programs = index(map.bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { map: Arc::new(map), programs, others: None, builtins: Builtins::from_env() })
    }

    /// A number for each program in a pack's file, that is another one for other code or other binding data. (Only the list in front is read.)
    pub(super) fn numbers(path: &Path) -> std::io::Result<Vec<u64>> {
        let mut file = File::open(path)?;
        let mut head = [0; HEAD];
        file.read_exact(&mut head)?;
        let count = u32::from_le_bytes(head[8..12].try_into().expect("four bytes")) as usize;
        if !head.starts_with(TAG) || (HEAD + count * ENTRY) as u64 > file.metadata()?.len() {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut list = vec![0; count * ENTRY];
        file.read_exact(&mut list)?;
        // (Its place in the file is another one as soon as one before it has another length.)
        let number = |e: &[u8; ENTRY]| compiled::sum(&[&e[..16], &e[24..]].concat());
        Ok(list.as_chunks::<ENTRY>().0.iter().map(number).collect())
    }

    /// Programs of a folder run in the place of the pack's, for tests: the code of `<hash>.<stage>.dxil`, with the bindings of the one it
    /// stands in for.
    pub(crate) fn with_others(self, folder: Option<PathBuf>) -> Self {
        Self { others: folder, ..self }
    }

    fn other(&self, hash: u64, stage: Stage, form: &str) -> Option<Code> {
        let file = self.others.as_ref()?.join(format!("{hash:016x}.{}{form}.dxil", name(stage).replace(' ', "-")));
        let map = Map::of(&file).ok()?;
        tracing::warn!(file = %file.display(), "PC renderer: a program of a folder runs in the place of the pack's");
        Some(Code(Held::File { at: 0, len: map.len, map: Arc::new(map) }))
    }

    /// Whether `hash` is one of the RenoDX.4 HDR-joined programs (may carry an SDR `OTHER` form beside `USUAL`).
    pub(super) fn is_hdr_join(hash: u64) -> bool {
        larp_shader::emit::hdr_join::needs_layer_constants(hash)
    }

    /// Whether the pack's usual form of `(hash, stage)` carries the VSH5 `RENO4` flag.
    fn marked(&self, hash: u64, stage: Stage) -> bool {
        self.entry((hash, stage, USUAL))
            .is_some_and(|e| self.binding_bytes(e).is_some_and(|b| Bindings::read(b).is_ok_and(|r| r.reno4)))
    }

    fn binding_bytes(&self, entry: &Entry) -> Option<&[u8]> {
        self.map.bytes().get(entry.at..entry.at + entry.bindings)
    }

    /// Whether it has a finished program `hash` of `stage`.
    pub(super) fn has(&self, hash: u64, stage: Stage) -> bool {
        self.entry((hash, stage, USUAL)).is_some()
    }

    fn entry(&self, key: (u64, Stage, u8)) -> Option<&Entry> {
        self.programs.binary_search_by(|e| e.key().cmp(&key)).ok().map(|i| &self.programs[i])
    }

    /// Program `hash` of `stage`; none where the pack does not have it or its binding data does not read ([`Self::program`] says which).
    pub fn find(&self, hash: u64, stage: Stage) -> Option<Program> {
        self.program(hash, stage).ok()
    }

    /// [`Self::find`] with the reason.
    pub fn program(&self, hash: u64, stage: Stage) -> Result<Program, String> {
        let other = self.second(hash, stage);
        let usual = || self.entry((hash, stage, USUAL)).ok_or_else(|| format!("no finished {} program {hash:016x} in the pack", name(stage)));
        let entry = other.map_or_else(usual, Ok)?;
        let binding_bytes = &self.map.bytes()[entry.at..entry.at + entry.bindings];
        let bindings = entry.read.get_or_init(|| {
            let read = Bindings::read(binding_bytes)?;
            if read.reno4 && !super::hdr_hooks::accepts(hash, stage) {
                return Err("RenoDX constants on an unknown shader".into());
            }
            let of = if stage == Stage::Quad { Stage::Pixel } else { stage };
            if read.stage == of { Ok(Arc::new(read)) } else { Err(format!("its binding data is that of a {} program", name(read.stage))) }
        });
        let bindings = bindings.clone().map_err(|e| format!("{} program {hash:016x}: {e}", name(stage)))?;
        if other.is_some() {
            return Ok(Program { code: self.code(entry), bindings });
        }
        let newer = || super::decal_tiles::of(hash, stage, &bindings).map(|code| Code(Held::Here(code)));
        let builtin = || (!other_wanted(hash) && !bindings.reno4).then(|| self.builtins.builtin_native(hash, stage, binding_bytes)).flatten();
        let code = self
            .other(hash, stage, "")
            .or_else(|| self.ours(hash, stage, WRITTEN))
            .or_else(newer)
            .or_else(builtin)
            .or_else(|| self.fine_hair(hash, stage))
            .unwrap_or_else(|| {
                let usual = self.code(entry);
                if self.builtins.enabled
                    && !other_wanted(hash)
                    && !bindings.reno4
                    && let Some(new) = super::meshtrim::untraced_rays_opt::of(hash, stage, &usual)
                {
                    return Code(Held::Here(new));
                }
                usual
            });
        Ok(Program { code, bindings })
    }

    /// Both finer-hair stages must be present with matching bindings and no shader-folder override.
    pub(super) fn hair_pair(&self) -> bool {
        self.others.is_none()
            && [(STRANDS, Stage::Vertex), (HAIR_BLUR, Stage::Pixel)].into_iter().all(|(hash, stage)| {
                let Some(base) = self.entry((hash, stage, USUAL)) else { return false };
                let Some(fine) = self.entry((hash, stage, FINE_HAIR)) else { return false };
                fine.code > 0 && self.binding_bytes(base) == self.binding_bytes(fine)
            })
    }

    /// Returns the `FINE_HAIR` (form 85) code when both stages are available, `LARP_PC_RENDER_HAIR` is on (default), and DLSS is active.
    fn fine_hair(&self, hash: u64, stage: Stage) -> Option<Code> {
        let is_hair = (hash == STRANDS && stage == Stage::Vertex) || (hash == HAIR_BLUR && stage == Stage::Pixel);
        if !is_hair || !fine_hair_enabled() || !self.hair_pair() {
            return None;
        }
        // DLSS is active unless upscaler was explicitly set to off (0.0).
        if crate::settings::wanted(larp_game::settings::Target::Upscaler) == Some(0.0) {
            return None;
        }
        self.entry((hash, stage, FINE_HAIR)).map(|e| self.code(e))
    }

    /// The pack's own code of a program in its usual form, whatever runs in its place.
    #[cfg(test)]
    pub(super) fn usual(&self, hash: u64, stage: Stage) -> Result<Program, String> {
        let entry = self.entry((hash, stage, USUAL)).ok_or("not in the pack")?;
        Ok(Program { code: self.code(entry), ..self.program(hash, stage)? })
    }

    /// Its other form, if that is the one to run.
    fn second(&self, hash: u64, stage: Stage) -> Option<&Entry> {
        self.entry((hash, stage, OTHER)).filter(|_| other_wanted(hash))
    }

    /// The code of a joined program: of `stage` `Mesh` under a key of [`super::joined`], of `Pixel` or `Quad` under the program's hash.
    /// What it reads stands with the usual form.
    pub fn joined(&self, key: u64, stage: Stage) -> Option<Code> {
        self.entry((key, stage, JOINED)).map(|e| self.code(e))
    }

    /// The code of the raw version of compute program `hash`. What it reads stands with the usual form.
    pub fn raw(&self, hash: u64) -> Option<Code> {
        self.entry((hash, Stage::Compute, RAW)).map(|e| self.code(e))
    }

    /// The code of program `hash` with its 16-bit values packed, where the pack has it so; what it reads stands with the usual form. (Of a folder:
    /// `<hash>.<stage>-packed.dxil`.)
    pub fn packed(&self, hash: u64, stage: Stage) -> Option<Code> {
        if self.marked(hash, stage) {
            return None;
        }
        let packed = || self.ours(hash, stage, WRITTEN_PACKED).or_else(|| self.entry((hash, stage, PACKED)).map(|e| self.code(e)));
        self.second(hash, stage).is_none().then(|| self.other(hash, stage, "-packed").or_else(packed)).flatten()
    }

    /// The mesh program written by hand for the place of `hash`, if the pack has one and the translation is not asked for.
    fn ours(&self, hash: u64, stage: Stage, form: u8) -> Option<Code> {
        let wanted = stage == Stage::Mesh && written_meshes();
        self.entry((hash, stage, form)).filter(|_| wanted).map(|e| self.code(e))
    }

    fn code(&self, entry: &Entry) -> Code {
        Code(Held::File { map: self.map.clone(), at: entry.at + entry.bindings, len: entry.code })
    }

    /// The keys of its joined programs of `stage`, rising.
    #[cfg(test)]
    pub(crate) fn joined_keys(&self, stage: Stage) -> impl Iterator<Item = u64> + '_ {
        self.programs.iter().filter(move |e| e.form == JOINED && e.stage == stage).map(|e| e.hash)
    }

    /// The programs it has as they are.
    pub fn programs(&self) -> impl Iterator<Item = (u64, Stage)> + '_ {
        self.programs.iter().filter(|e| e.form == USUAL).map(|e| (e.hash, e.stage))
    }
}

/// The stage's name in a message.
pub(super) fn name(stage: Stage) -> &'static str {
    match stage {
        Stage::Quad => "quad mask pixel",
        Stage::Vertex => "vertex",
        Stage::Pixel => "pixel",
        Stage::Compute => "compute",
        Stage::Mesh => "mesh",
    }
}

/// The entries of the forms we use, sorted, every one inside the file and every code a container of its length.
fn index(file: &[u8]) -> Result<Vec<Entry>, String> {
    let u32_at = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().expect("four bytes"));
    let u64_at = |at: usize| u64::from_le_bytes(file[at..at + 8].try_into().expect("eight bytes"));
    if file.len() < HEAD || !file.starts_with(TAG) {
        return Err("not a pack of programs".to_owned());
    }
    let count = u32_at(8) as usize;
    let data = HEAD + count * ENTRY;
    if data > file.len() {
        return Err(format!("a list of {count} programs in {} bytes", file.len()));
    }
    let mut out = Vec::with_capacity(count);
    for e in (HEAD..data).step_by(ENTRY) {
        let (hash, stage, form) = (u64_at(e), file[e + 8], file[e + 9]);
        let (code, at, bindings) = (u32_at(e + 12) as usize, u64_at(e + 16), u32_at(e + 48) as usize);
        let end = at.checked_add((bindings + code) as u64);
        if at < data as u64 || end.is_none_or(|end| end > file.len() as u64) {
            return Err(format!("program {hash:016x} lies outside the file"));
        }
        let Some(&stage) = STAGES.get(usize::from(stage)) else {
            return Err(format!("program {hash:016x} of stage number {stage}"));
        };
        if matches!(form, USUAL | JOINED | RAW | PACKED | WRITTEN | WRITTEN_PACKED | OTHER | FINE_HAIR) {
            out.push(Entry { hash, stage, form, at: at as usize, bindings, code, read: OnceLock::new() });
        }
    }
    // (Written in this order; what a search depends on is not taken on trust.)
    out.sort_by_key(Entry::key);
    match out.windows(2).find(|p| p[0].key().cmp(&p[1].key()) == Ordering::Equal) {
        Some(twice) => Err(format!("program {:016x} stands in it twice", twice[0].hash)),
        None => Ok(out),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::bindings::tests::{Data, MESH, PIXEL, VERTEX};
    use super::*;

    /// The pack of this PC, for the tests that go through all of it (another one: `HUSTLER_TEST_PACK=<file>`).
    pub(crate) fn real() -> PathBuf {
        std::env::var_os("HUSTLER_TEST_PACK").map_or_else(|| PathBuf::from(r"WORK\Larp\bin-htest\shader-replace\native.pack"), PathBuf::from)
    }

    /// A pack to write: hash, stage, form, binding data, code.
    pub(crate) fn written(programs: &[(u64, u8, u8, Vec<u8>, Vec<u8>)]) -> Vec<u8> {
        let mut at = (HEAD + ENTRY * programs.len()) as u64;
        let mut out = TAG.to_vec();
        out.extend((programs.len() as u32).to_le_bytes());
        out.extend([0; 4]);
        for (hash, stage, form, bindings, code) in programs {
            out.extend(hash.to_le_bytes());
            out.extend([*stage, *form, 0, 0]);
            out.extend((code.len() as u32).to_le_bytes());
            out.extend(at.to_le_bytes());
            out.extend([0xee; 24]);
            out.extend((bindings.len() as u32).to_le_bytes());
            out.extend([0; 4]);
            at += (bindings.len() + code.len()) as u64;
        }
        for (.., bindings, code) in programs {
            out.extend(bindings);
            out.extend(code);
        }
        out
    }

    /// A pack of these programs from a file of its own.
    pub(crate) fn pack(name: &str, programs: &[(u64, u8, u8, Vec<u8>, Vec<u8>)]) -> Pack {
        let dir = std::env::temp_dir().join("hustler_pc_render_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}-{}.pack", std::process::id()));
        std::fs::write(&path, written(programs)).unwrap();
        let pack = Pack::open(&path).unwrap();
        // (Mapped, it cannot go: the next run of the test writes over it.)
        let _ = std::fs::remove_file(&path);
        pack
    }

    #[test]
    fn a_program_is_found_by_hash_and_stage_with_its_bindings() {
        let pixel = Data::of(PIXEL).with_words(3).written();
        let pack = pack(
            "found",
            &[
                (7, 0, 0, Data::of(PIXEL).with_words(6).written(), b"the quad one".to_vec()),
                (7, 2, 0, pixel, b"the pixel one".to_vec()),
                (7, 2, 1, vec![1], b"another form".to_vec()),
                (7, 2, 2, vec![], b"joined".to_vec()),
                (7, 3, 3, vec![], b"raw".to_vec()),
                (3, 4, 0, Data::of(MESH).written(), b"a mesh".to_vec()),
                (4, 1, 0, Data::of(PIXEL).written(), b"says pixel".to_vec()),
                (5, 1, 0, b"VSH5 and nonsense".to_vec(), b"x".to_vec()),
            ],
        );
        let found = pack.find(7, Stage::Pixel).unwrap();
        assert_eq!((&found.code[..], found.bindings.word_count()), (&b"the pixel one"[..], 4));
        assert_eq!(pack.find(7, Stage::Quad).unwrap().bindings.word_count(), 8);
        assert_eq!(&pack.find(3, Stage::Mesh).unwrap().code[..], b"a mesh");
        assert_eq!(&pack.raw(7).unwrap()[..], b"raw");
        assert!(pack.raw(3).is_none());
        assert_eq!(&pack.joined(7, Stage::Pixel).unwrap()[..], b"joined");
        assert!(pack.joined(3, Stage::Mesh).is_none() && pack.find(3, Stage::Vertex).is_none());
        assert_eq!(pack.program(3, Stage::Vertex).err().unwrap(), "no finished vertex program 0000000000000003 in the pack");
        assert!(pack.program(4, Stage::Vertex).err().unwrap().contains("that of a pixel program"));
        assert!(pack.program(5, Stage::Vertex).err().unwrap().contains("digest"));
        assert_eq!(pack.programs().count(), 5);
        // Read once, the binding data is the same one for everybody; the code outlives the pack.
        assert!(Arc::ptr_eq(&found.bindings, &pack.find(7, Stage::Pixel).unwrap().bindings));
        drop(pack);
        assert_eq!(&found.code[..], b"the pixel one");
    }

    #[test]
    fn a_mesh_program_of_ours_runs_in_the_place_of_the_translation() {
        let words = Data::of(MESH).with_words(3).written();
        let programs = [(7, 4, USUAL, words.clone(), b"usual".to_vec()), (7, 4, PACKED, vec![], b"packed".to_vec()), (7, 4, WRITTEN, vec![], b"ours".to_vec())];
        let some = pack("written", &programs);
        assert_eq!((&some.find(7, Stage::Mesh).unwrap().code[..], some.find(7, Stage::Mesh).unwrap().bindings.word_count()), (&b"ours"[..], 4));
        assert_eq!((&some.packed(7, Stage::Mesh).unwrap()[..], some.programs().count()), (&b"packed"[..], 1));
        let both = pack("written both", &[&programs[..], &[(7, 4, WRITTEN_PACKED, vec![], b"ours packed".to_vec())]].concat());
        assert_eq!(&both.packed(7, Stage::Mesh).unwrap()[..], b"ours packed");
    }

    #[test]
    fn a_packed_form_stands_beside_the_usual_one() {
        let words = Data::of(PIXEL).with_words(3).written();
        let pack = pack("packed", &[(7, 2, USUAL, words.clone(), b"usual".to_vec()), (7, 2, PACKED, vec![], b"packed".to_vec()), (8, 2, USUAL, words, b"usual".to_vec())]);
        assert_eq!((&pack.find(7, Stage::Pixel).unwrap().code[..], &pack.packed(7, Stage::Pixel).unwrap()[..]), (&b"usual"[..], &b"packed"[..]));
        assert!(pack.packed(8, Stage::Pixel).is_none() && pack.packed(7, Stage::Quad).is_none());
        assert_eq!(pack.programs().count(), 2);
    }

    #[test]
    fn a_program_runs_in_its_other_form_where_that_is_asked_for() {
        assert_eq!(asked(""), (false, vec![]));
        assert_eq!(asked("1"), (true, vec![]));
        assert_eq!(asked("915ed81ea580a276 + 00000000000000ff+ff"), (false, vec![0x915e_d81e_a580_a276, 0xff]));
        // The one that makes the picture runs as we wrote it while there is no screen in HDR, every other one always.
        let picture = 0x7c64_9c42_2f62_08e4;
        assert_eq!([(false, true), (false, false), (true, true)].map(|(translated, never)| runs_other(picture, translated, || never)), [true, false, false]);
        assert_eq!([false, true].map(|translated| runs_other(9, translated, || true)), [false, true]);
        // Both stand in the pack, each with its own bindings, and the usual one is found.
        let words = |n| Data::of(PIXEL).with_words(n).written();
        let pack = pack("other", &[(9, 2, USUAL, words(3), b"ours".to_vec()), (9, 2, OTHER, words(6), b"the title's".to_vec()), (9, 2, PACKED, vec![], b"packed".to_vec())]);
        let found = pack.find(9, Stage::Pixel).unwrap();
        assert_eq!((&found.code[..], found.bindings.word_count()), (&b"ours"[..], 4));
        assert_eq!(&pack.packed(9, Stage::Pixel).unwrap()[..], b"packed");
        assert_eq!(pack.programs().count(), 1);
    }

    #[test]
    fn hdr_join_programs_select_both_sdr_and_hdr_forms_under_with_hdr() {
        let picture = 0x7c64_9c42_2f62_08e4;
        assert!(Pack::is_hdr_join(picture));
        assert!(!Pack::is_hdr_join(9));
        let words = |n| Data::of(PIXEL).with_words(n).written();
        let pack = pack(
            "hdr-both",
            &[
                (picture, 2, USUAL, words(6), b"hdr".to_vec()),
                (picture, 2, OTHER, words(3), b"sdr".to_vec()),
                (9, 2, USUAL, words(3), b"plain".to_vec()),
                (9, 2, OTHER, words(6), b"other".to_vec()),
            ],
        );
        let sdr = with_hdr(false, || pack.find(picture, Stage::Pixel).unwrap());
        let hdr = with_hdr(true, || pack.find(picture, Stage::Pixel).unwrap());
        assert_eq!((&sdr.code[..], sdr.bindings.word_count()), (&b"sdr"[..], 4));
        assert_eq!((&hdr.code[..], hdr.bindings.word_count()), (&b"hdr"[..], 8));
        // Non-hdr_join shaders are unaffected by `with_hdr`.
        assert_eq!(&with_hdr(false, || pack.find(9, Stage::Pixel).unwrap()).code[..], b"plain");
        assert_eq!(&with_hdr(true, || pack.find(9, Stage::Pixel).unwrap()).code[..], b"plain");
        // Nesting restores the outer override.
        with_hdr(true, || {
            assert_eq!(&with_hdr(false, || pack.find(picture, Stage::Pixel).unwrap()).code[..], b"sdr");
            assert_eq!(&pack.find(picture, Stage::Pixel).unwrap().code[..], b"hdr");
        });
    }

    #[test]
    fn a_program_of_a_folder_runs_in_the_place_of_the_packs() {
        let folder = std::env::temp_dir().join(format!("hustler_pc_render_others_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let code = b"another program of the same bindings";
        std::fs::write(folder.join("0000000000000007.quad-mask-pixel.dxil"), code).unwrap();
        let words = |n| Data::of(PIXEL).with_words(n).written();
        let programs = [(7, 0, 0, words(6), b"the quad one".to_vec()), (7, 2, 0, words(3), b"the pixel one".to_vec())];
        let pack = pack("others", &programs).with_others(Some(folder.clone()));
        let quad = pack.find(7, Stage::Quad).unwrap();
        assert_eq!((&quad.code[..], quad.bindings.word_count()), (&code[..], 8));
        assert_eq!(&pack.find(7, Stage::Pixel).unwrap().code[..], b"the pixel one");
        drop((quad, pack));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_that_is_no_pack_is_refused() {
        let good = written(&[(1, 2, 0, vec![1, 2], vec![3])]);
        assert_eq!(index(&good).unwrap().len(), 1);
        for n in 0..good.len() {
            assert!(index(&good[..n]).is_err(), "cut at {n}");
        }
        let mut huge = good.clone();
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(index(&huge).err().unwrap().contains("4294967295 programs"));
        let mut far = good.clone();
        far[HEAD + 16..HEAD + 24].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(index(&far).err().unwrap().contains("outside"));
        let mut stage = good;
        stage[HEAD + 8] = 5;
        assert!(index(&stage).err().unwrap().contains("stage number 5"));
        assert!(index(&written(&[(1, 2, 0, vec![], vec![]), (1, 2, 0, vec![], vec![])])).err().unwrap().contains("twice"));
        assert!(Pack::open(Path::new(r"C:\there is no such pack")).is_err());
    }

    /// The order the file is written in is not what the search depends on.
    #[test]
    fn a_pack_in_another_order_is_searched_as_well() {
        let programs: Vec<_> = [9u64, 2, 5, 7, 1].iter().map(|&h| (h, 1, 0, Data::of(VERTEX).written(), h.to_le_bytes().to_vec())).collect();
        let pack = pack("order", &programs);
        for h in [9u64, 2, 5, 7, 1] {
            assert_eq!(&pack.find(h, Stage::Vertex).unwrap().code[..], h.to_le_bytes());
        }
    }

    /// (a) Every program of the real pack reads, as a program of its stage, and its code is one whole container.
    #[test]
    #[ignore = "needs the pack of the game's programs"]
    fn every_finished_program_reads() {
        let began = std::time::Instant::now();
        let pack = Pack::open(&real()).unwrap();
        let opened = began.elapsed();
        let mut count = std::collections::BTreeMap::new();
        let mut refused = Vec::new();
        for (hash, stage) in pack.programs() {
            match pack.program(hash, stage) {
                Ok(p) => {
                    let len = u32::from_le_bytes(p.code[24..28].try_into().unwrap()) as usize;
                    assert!(p.code.starts_with(b"DXBC") && len == p.code.len(), "{hash:016x}");
                    *count.entry(stage).or_insert(0) += 1;
                }
                Err(e) => refused.push(e),
            }
        }
        println!("opened in {opened:?}, all read after {:?}: {count:?}; refused: {refused:?}", began.elapsed());
        assert!(refused.is_empty());
        assert_eq!(count.values().sum::<usize>(), pack.programs().count());
    }

    #[test]
    fn builtin_native_overrides_have_valid_dxbc_containers() {
        assert_eq!(BUILTIN_NATIVE.len(), 13);
        for shader in BUILTIN_NATIVE {
            assert_eq!(shader.expected_binds.len(), 16, "{:016x} {:?}", shader.hash, shader.stage);
            assert!(shader.expected_binds.bytes().all(|b| b.is_ascii_hexdigit()), "{:016x}", shader.hash);
            assert!(shader.dxil.len() >= 32 && shader.dxil.starts_with(b"DXBC"), "{:016x} {:?}", shader.hash, shader.stage);
            let declared = u32::from_le_bytes(shader.dxil[24..28].try_into().unwrap()) as usize;
            assert_eq!(declared, shader.dxil.len(), "{:016x} {:?}", shader.hash, shader.stage);
        }
    }

    #[test]
    fn builtin_native_respects_digest_vendor_and_switches() {
        let bindings = Data::of(PIXEL).with_words(3).written();
        let digest: &'static str = Box::leak(blake3::hash(&bindings).to_hex()[..16].to_owned().into_boxed_str());
        let sample = Box::leak(Box::new([
            BuiltinNative { hash: 0x1111, stage: Stage::Pixel, expected_binds: digest, nvidia_only: false, dxil: b"native-any" },
            BuiltinNative { hash: 0x2222, stage: Stage::Pixel, expected_binds: digest, nvidia_only: true, dxil: b"native-nv" },
            BuiltinNative { hash: ROAD, stage: Stage::Pixel, expected_binds: digest, nvidia_only: false, dxil: b"native-road" },
            BuiltinNative { hash: WINDOWS[0], stage: Stage::Pixel, expected_binds: digest, nvidia_only: true, dxil: b"native-win0" },
            BuiltinNative { hash: WINDOWS[1], stage: Stage::Pixel, expected_binds: digest, nvidia_only: true, dxil: b"native-win1" },
        ]));

        // Matching digest returns override; mismatched bindings fall back.
        let on_nv = Builtins::new(sample, None, true, true, true);
        assert_eq!(on_nv.builtin_native(0x1111, Stage::Pixel, &bindings).as_deref(), Some(&b"native-any"[..]));
        assert_eq!(on_nv.builtin_native(0x2222, Stage::Pixel, &bindings).as_deref(), Some(&b"native-nv"[..]));
        assert_eq!(on_nv.builtin_native(ROAD, Stage::Pixel, &bindings).as_deref(), Some(&b"native-road"[..]));
        assert_eq!(on_nv.builtin_native(WINDOWS[0], Stage::Pixel, &bindings).as_deref(), Some(&b"native-win0"[..]));
        assert_eq!(on_nv.builtin_native(WINDOWS[1], Stage::Pixel, &bindings).as_deref(), Some(&b"native-win1"[..]));
        assert!(on_nv.builtin_native(0x1111, Stage::Pixel, b"different-bindings").is_none());
        assert!(on_nv.builtin_native(0x1111, Stage::Quad, &bindings).is_none());

        // Non-NVIDIA skips nvidia_only entries.
        let non_nv = Builtins::new(sample, None, false, true, true);
        assert_eq!(non_nv.builtin_native(0x1111, Stage::Pixel, &bindings).as_deref(), Some(&b"native-any"[..]));
        assert!(non_nv.builtin_native(0x2222, Stage::Pixel, &bindings).is_none());
        assert!(non_nv.builtin_native(WINDOWS[0], Stage::Pixel, &bindings).is_none());

        // Road-normal switch gates only ROAD.
        let no_road = Builtins::new(sample, None, true, false, true);
        assert_eq!(no_road.builtin_native(0x1111, Stage::Pixel, &bindings).as_deref(), Some(&b"native-any"[..]));
        assert!(no_road.builtin_native(ROAD, Stage::Pixel, &bindings).is_none());
        assert_eq!(no_road.builtin_native(WINDOWS[0], Stage::Pixel, &bindings).as_deref(), Some(&b"native-win0"[..]));

        // Tower-window switch gates both WINDOWS hashes together.
        let no_windows = Builtins::new(sample, None, true, true, false);
        assert_eq!(no_windows.builtin_native(ROAD, Stage::Pixel, &bindings).as_deref(), Some(&b"native-road"[..]));
        assert!(no_windows.builtin_native(WINDOWS[0], Stage::Pixel, &bindings).is_none());
        assert!(no_windows.builtin_native(WINDOWS[1], Stage::Pixel, &bindings).is_none());

        // Master switch disables all builtin overrides.
        let off = Builtins::new(sample, Some("0"), true, true, true);
        assert!(off.builtin_native(0x1111, Stage::Pixel, &bindings).is_none());
        assert!(off.builtin_native(ROAD, Stage::Pixel, &bindings).is_none());
        assert!(off.builtin_native(WINDOWS[0], Stage::Pixel, &bindings).is_none());

        // End-to-end Pack::program uses matching builtin and falls back on mismatch.
        let mut p = pack(
            "builtin-native",
            &[
                (0x1111, 2, USUAL, bindings.clone(), b"pack-usual".to_vec()),
                (0x2222, 2, USUAL, Data::of(PIXEL).with_words(6).written(), b"pack-other-binds".to_vec()),
            ],
        );
        p.builtins = on_nv;
        assert_eq!(&p.find(0x1111, Stage::Pixel).unwrap().code[..], b"native-any");
        assert_eq!(&p.find(0x2222, Stage::Pixel).unwrap().code[..], b"pack-other-binds");
    }

    #[test]
    fn tower_windows_go_back_to_the_pack_together() {
        for hash in WINDOWS {
            let of = |stage| BUILTIN_NATIVE.iter().filter(move |s| s.hash == hash && s.stage == stage).count();
            assert_eq!((of(Stage::Pixel), of(Stage::Quad)), (1, 1), "{hash:016x}");
        }
    }

    #[test]
    fn fine_hair_requires_both_programs_and_matching_bindings() {
        let vs = Data::of(VERTEX).written();
        let ps = Data::of(PIXEL).with_words(3).written();
        let mut entries = vec![
            (STRANDS, 1, USUAL, vs.clone(), vec![1]),
            (STRANDS, 1, FINE_HAIR, vs, vec![2]),
            (HAIR_BLUR, 2, USUAL, ps.clone(), vec![3]),
        ];
        assert!(!pack("hair-one", &entries).hair_pair());
        entries.push((HAIR_BLUR, 2, FINE_HAIR, ps, vec![4]));
        let complete = pack("hair-both", &entries);
        assert!(complete.hair_pair());
        assert_eq!(&complete.program(STRANDS, Stage::Vertex).unwrap().code[..], &[2]);
        assert_eq!(&complete.program(HAIR_BLUR, Stage::Pixel).unwrap().code[..], &[4]);
        entries[3].3 = Data::of(PIXEL).with_words(4).written();
        assert!(!pack("hair-mismatch", &entries).hair_pair());
        assert_eq!(&pack("hair-mismatch-fallback", &entries).program(STRANDS, Stage::Vertex).unwrap().code[..], &[1]);
    }

    #[test]
    fn fine_hair_env_defaults_on() {
        assert!(fine_hair_wanted_env(None));
        assert!(fine_hair_wanted_env(Some("1")));
        assert!(fine_hair_wanted_env(Some("on")));
        for off in ["0", "off", "false", "no", "OFF", " 0 "] {
            assert!(!fine_hair_wanted_env(Some(off)), "{off:?}");
        }
    }
}
