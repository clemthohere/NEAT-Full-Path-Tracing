//! The programs of the path traced light, and the order in which they make a frame of it.
//!
//! Each was compiled twice, for both [`Size`]s (`shaders/paths/compile.ps1`). A driver that has never seen them needs a minute or more for one of the two. So
//! the step before play has them compiled with the engine's ([`ahead`]), and when the light is asked for the first time they are there in two seconds. Threads
//! of their own make them then: whoever plays without that step has the game's own light meanwhile.
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;

use super::sorted::{self, Sorted, Which};
use super::tables::Kit;
use super::{CELLS, CELLS_LIT, FINE, FOG_AGAIN, HINTS, ORDER_CELLS_WAYS, ORDER_HAZE_SHADE, ORDER_HAZE_SHOOT, ORDER_LOOK_SHADE, ORDER_ONCE, ORDER_THROWN, SHAFTS, SIGNS, SPOTS, SUNS, Size, THROUGH, TINTED, WORDS, World, ordered};
use crate::d3d::err;
use crate::render::compiled::{self, NAMELESS, Name};
use crate::render::micromaps;
use crate::render::ours::Ours;
use crate::render::clock;
use crate::render::pipelines::mark;
use crate::render::plan::Plan;
use crate::render::rootsig;
use crate::render::tape::List;

/// The program to run instead of ours of that name: `usual/<name>.dxil` (or `large/`) in the folder that `LARP_PATH_PROGRAMS` names, if there is one. To try and
/// measure one without another build.
pub(super) fn instead(name: &str, size: Size) -> Option<&'static [u8]> {
    static FOLDER: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    static READ: Mutex<BTreeMap<std::path::PathBuf, Option<&'static [u8]>>> = Mutex::new(BTreeMap::new());
    let folder = FOLDER.get_or_init(|| std::env::var_os("LARP_PATH_PROGRAMS").filter(|v| !v.is_empty()).map(Into::into)).as_ref()?;
    let file = folder.join(if size == Size::Usual { "usual" } else { "large" }).join(name).with_extension("dxil");
    // (It is asked for more than once, and has to be the same each time.)
    let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
    *read.entry(file).or_insert_with_key(|file| {
        let bytes = std::fs::read(file).ok()?;
        tracing::warn!(?file, bytes = bytes.len(), "path tracing: a program from there, not ours (LARP_PATH_PROGRAMS)");
        Some(bytes.leak())
    })
}

/// A bit of the settings' second word, for "tallyMore" (`HEAVY_ALONE`).
const HEAVY_ALONE: u32 = 1 << 16;

macro_rules! programs {
    ($($program:ident $file:literal $kit:expr,)*) => {
        /// A program of ours, by its place in the shaders' files.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Program { $($program,)* }

        impl Program {
            const ALL: &[Program] = &[$(Program::$program,)*];

            pub(crate) const fn name(self) -> &'static str {
                match self { $(Program::$program => $file,)* }
            }

            /// Whose inputs it reads; none: it has the root signature all the rays' programs share.
            const fn kit(self) -> Option<Kit> {
                match self { $(Program::$program => $kit,)* }
            }

            fn code(self, size: Size) -> &'static [u8] {
                if let Some(other) = instead(self.name(), size) {
                    return other;
                }
                match size {
                    Size::Usual => match self { $(Program::$program => include_bytes!(concat!("../../../shaders/paths/usual/", $file, ".dxil")),)* },
                    Size::Large => match self { $(Program::$program => include_bytes!(concat!("../../../shaders/paths/large/", $file, ".dxil")),)* },
                }
            }
        }
    };
}

programs! {
    // The frame's: what is set, what is known of its lamps and places.
    Settings "settings" None,
    FarAge "farAge" None,
    FarAdd "farAdd" None,
    Ready "ready" None,
    TellFacts "tellFacts" None,
    TellFactsWet "tellFactsWet" None,
    Lent "lent" None,
    Hints "hints" None,
    // What glows, and which of it counts where.
    Signs "signs" None,
    SignsNear "signsNear" None,
    // Panes that throw the sun about, and onto what.
    Suns "suns" None,
    SunsLook "sunsLook" None,
    Grid "grid" None,
    CellsFind "cellsFind" None,
    CellsAim "cellsAim" None,
    CellsSettle "cellsSettle" None,
    // The rays, one bounce of all of them after the other.
    Tally "tally" None,
    TallyMore "tallyMore" None,
    Starts "starts" None,
    Aim "aim" None,
    Shoot "shoot" None,
    Shade "shade" None,
    ShadeHeavy "shadeHeavy" None,
    LeafSun "leafSun" None,
    GoOn "goOn" None,
    Settle "settle" None,
    SettleGleam "settleGleam" None,
    // The lamps of each pixel, beside the rays; then from what those found to its light.
    Choose "choose" None,
    Look "look" None,
    LampsGive "lampsGive" None,
    Ways "ways" None,
    Ask "ask" None,
    GlitterGive "glitterGive" None,
    Mix "mix" None,
    Flesh "flesh" None,
    EvenFind "evenFind" None,
    Even "even" None,
    Skin "skin" None,
    Fog "fog" None,
    Mist "mist" None,
    MistScatter "mistScatter" None,
    Notes "notes" None,
    SunKept "sunKept" None,
    GlassFind "glassFind" None,
    GlassTally "glassTally" None,
    GlassTrace "glassTrace" None,
    WaterFind "waterFind" None,
    WaterTally "waterTally" None,
    WaterTrace "waterTrace" None,
    WaterMix "waterMix" None,
    // What the engine's own passes are given, taken over.
    Records "records" Some(Kit::Records),
    SunRecords "sunRecords" Some(Kit::SunRecords),
    SunInputs "sunInputs" Some(Kit::SunInputs),
    NightInputs "nightInputs" Some(Kit::NightInputs),
    Materials "materials" Some(Kit::Materials),
    Series "series" Some(Kit::Series),
    LampsBegin "lampsBegin" Some(Kit::Lights),
    LampsMask "lampsMask" Some(Kit::Lights),
    LampsCopy "lampsCopy" Some(Kit::Lights),
    Sky "sky" Some(Kit::Lights),
    SkyFine "skyFine" Some(Kit::Lights),
    Clouds "clouds" Some(Kit::Lights),
    TheirHaze "theirHaze" Some(Kit::TheirHaze),
    PictureA "gbufferFullA" Some(Kit::GatherA),
    PictureB "gbufferFullB" Some(Kit::GatherB),
    PaintA "paintA" Some(Kit::GatherA),
    PaintB "paintB" Some(Kit::GatherB),
    BeginA "begin" Some(Kit::GatherA),
    BeginB "begin" Some(Kit::GatherB),
    Cloth "cloth" Some(Kit::GatherB),
    LampsSameA "lampsSame" Some(Kit::GatherA),
    LampsSameB "lampsSame" Some(Kit::GatherB),
    GlassInputs "glassInputs" Some(Kit::GlassInputs),
    WaterBegin "waterBegin" Some(Kit::WaterInputs),
    WaterInputs "waterInputs" Some(Kit::WaterInputs),
    // Ours over what they made.
    PutLight "putLight" Some(Kit::Light),
    PutWaves "putWaves" Some(Kit::Light),
    Matter "matter" Some(Kit::Matter),
    PutGleam "putGleam" Some(Kit::Gleam),
    PutGleamBlur "putGleamB" Some(Kit::GleamBlur),
    WideCone "wideCone" Some(Kit::Cones),
    NoProbes "noProbes" Some(Kit::ProbePlaces),
    NoHits "noHits" Some(Kit::ProbeHits),
    NoTiles "noTiles" Some(Kit::MirrorTiles),
    TellWanted "tellWanted" Some(Kit::MirrorRays),
    TellWantedUnsorted "tellWanted" Some(Kit::MirrorRaysUnsorted),
    LampsNoneYet "lampsNone" Some(Kit::LampRays),
    LampsKnownYet "lampsKnown" Some(Kit::LampRays),
    LampsTold "lampsTold" Some(Kit::LampRays),
    LampsNone "lampsNone" Some(Kit::LampTiles),
    LampsKnown "lampsKnown" Some(Kit::LampTiles),
    LampsTaken "lampsTaken" Some(Kit::LampTiles),
    FarLamps "farLamps" Some(Kit::FarLamps),
    FogLight "fogLight" Some(Kit::Haze),
    AirKnown "airKnown" Some(Kit::Haze),
    FogSlices "fogSlices" Some(Kit::HazeSlices),
    MistSums "mistSums" Some(Kit::HazeSlices),
    MistBefore "mistBefore" Some(Kit::Haze),
    MistLamps "mistLamps" Some(Kit::Haze),
    GlassPut "glassPut" Some(Kit::GlassPut),
    NoPanes "noPanes" Some(Kit::PaneTiles),
    WaterPut "waterPut" Some(Kit::Gleam),
    // Scene-only diagnostics, compiled only when a scene asks for them ([`Own::prepare_compare`], [`Own::prepare_reference`]).
    Compare "compare" None,
    Truth "truth" None,
}

/// All that the light of a player is made with.
const USUAL: &[Program] = Program::ALL.split_at(Program::ALL.len() - 2).0;
const _: () = assert!(matches!(Program::ALL, [.., Program::Compare, Program::Truth]));

/// A root signature with what the recorder sets in it, for programs that run on the engine's tables.
pub(crate) struct Given {
    pub(crate) signature: ID3D12RootSignature,
    pub(crate) plan: Plan,
}

/// What the programs of one size run on.
struct Signatures {
    /// Of those that trace; see [`Run::new`].
    root: ID3D12RootSignature,
    kits: Vec<Given>,
    /// What each kit's was made from.
    bytes: Vec<Vec<u8>>,
}

impl Signatures {
    fn new(device: &ID3D12Device, size: Size) -> Result<Signatures, String> {
        // SAFETY: the program has its root signature with it.
        let root: ID3D12RootSignature = unsafe { device.CreateRootSignature(0, Program::Settings.code(size)) }.map_err(err("the rays' root signature"))?;
        let (mut kits, mut bytes) = (Vec::with_capacity(Kit::ALL.len()), Vec::with_capacity(Kit::ALL.len()));
        for &kit in Kit::ALL {
            let made = rootsig::build(&[(crate::render::desc::Stage::Compute, &kit.bindings())], false).map_err(|why| format!("{kit:?}: {why}"))?;
            // SAFETY: the bytes were made for this.
            let signature = unsafe { device.CreateRootSignature(0, &made.bytes) }.map_err(|e| format!("{kit:?}: {e}"))?;
            kits.push(Given { signature, plan: made.plan });
            bytes.push(made.bytes);
        }
        Ok(Signatures { root, kits, bytes })
    }
}

/// One thing the driver has to compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    One(Program),
    /// The same work as one of them, its threads put in order by the card.
    Sorted(Which),
}

/// And what it makes of it.
enum Made {
    One(ID3D12PipelineState),
    Sorted(ID3D12StateObject),
}

impl Piece {
    /// What is run, the longest first. `sorts`: the card puts threads in order. `both`: and the other way has its turn, too. `asks`: somebody may ask what light
    /// meets ([`super::told`]). (What is left out by them is a fifth of all there is to compile.)
    fn all(sorts: bool, both: bool, asks: bool, size: Size) -> Vec<Piece> {
        let wanted = |program: &&Program| match program {
            program if Which::ALL.iter().any(|which| which.unsorted() == **program) => !sorts || both,
            Program::Ask => asks,
            _ => true,
        };
        let mut all: Vec<Piece> = USUAL.iter().filter(wanted).map(|&program| Piece::One(program)).collect();
        if sorts {
            all.extend(Which::ALL.map(Piece::Sorted));
        }
        all.sort_by_key(|piece| Reverse(piece.code(size).len()));
        all
    }

    fn wanted(device: &ID3D12Device, size: Size) -> Vec<Piece> {
        let mut all = Self::all(sorted::sorts(device), sorted::both_ways(), super::told::may_be_asked(), size);
        // (It is the longest.)
        if super::told::reference_is_ready_for(size) {
            all.insert(0, Piece::One(Program::Truth));
        }
        all
    }

    fn code(self, size: Size) -> &'static [u8] {
        match self {
            Piece::One(program) => program.code(size),
            Piece::Sorted(which) => sorted::library(size, which),
        }
    }

    fn make(self, device: &ID3D12Device, on: &Signatures, size: Size) -> Result<Made, String> {
        match self {
            Piece::One(program) => {
                let root = program.kit().map_or(&on.root, |kit| &on.kits[kit as usize].signature);
                state(device, root, program, size).map(Made::One)
            }
            Piece::Sorted(which) => sorted::object(device, &on.root, size, which).map(Made::Sorted),
        }
    }

    /// For all the driver is given: another name, and it has to compile again. `kits`: what their signatures were made from; `micromaps`: programs that trace
    /// are made ready for them.
    fn name(self, size: Size, kits: &[Vec<u8>], micromaps: bool) -> Name {
        let (kind, on): (u8, &[u8]) = match self {
            Piece::One(program) => match program.kit() {
                Some(kit) => (0, &kits[kit as usize]),
                // (These have theirs with them.)
                None => (1 + u8::from(micromaps), &[]),
            },
            // (And these take that of the others.)
            Piece::Sorted(_) => (3, mark(Program::Settings.code(size))),
        };
        [&b"paths"[..], &[kind], on, mark(self.code(size))].into_iter().fold(NAMELESS, compiled::name)
    }
}

/// How long the driver takes for a KiB of their code, in milliseconds of a thread. (From the 76 s that the usual size took in play, on a laptop with an RTX 5080,
/// 12-28: four at a time, and the sorted ones behind them.)
const COSTS: usize = 70;

/// All of one size for the step before play.
pub(in crate::render) fn ahead(device: &ID3D12Device, size: Size) -> Result<Vec<Ours>, String> {
    let on = Arc::new(Signatures::new(device, size)?);
    let micromaps = micromaps::usable(device);
    let ours = |piece: Piece| {
        let (device, on) = (device.clone(), on.clone());
        Ours {
            what: format!("path tracing: {piece:?} for {size:?}"),
            name: piece.name(size, &on.bytes, micromaps),
            work: (piece.code(size).len() * COSTS / 1024) as u32,
            lacks: false,
            make: Box::new(move || piece.make(&device, &on, size).map(drop)),
        }
    };
    Ok(Piece::wanted(device, size).into_iter().map(ours).collect())
}

/// All of it for one size.
pub(crate) struct Own {
    on: Signatures,
    /// By [`Program`]. Without those nobody runs ([`Piece::all`]).
    states: Vec<Option<ID3D12PipelineState>>,
    /// The shading once more, where the card puts threads in order.
    sorted: Option<Sorted>,
    /// [`Program::Compare`], once a scene has asked for `set path_compare on`.
    compare: OnceLock<Option<ID3D12PipelineState>>,
    /// [`Program::Truth`], once a scene has asked for it: no player's card is given it, and if one refuses it all else goes on.
    truth: OnceLock<Option<ID3D12PipelineState>>,
}

static OWN: [OnceLock<Own>; 2] = [OnceLock::new(), OnceLock::new()];

pub(super) fn own(size: Size) -> Option<&'static Own> {
    OWN[size as usize].get()
}

/// Begins to make them, once for each size.
pub(super) fn prepare(device: &ID3D12Device, size: Size) {
    static BEGUN: [OnceLock<()>; 2] = [OnceLock::new(), OnceLock::new()];
    if BEGUN[size as usize].set(()).is_err() {
        return;
    }
    let device = device.clone();
    let make = move || {
        let began = Instant::now();
        match Own::new(&device, size) {
            Ok(made) => {
                let _ = OWN[size as usize].set(made);
                tracing::info!(?size, ms = began.elapsed().as_millis() as u64, "path tracing: its programs are there");
            }
            Err(why) => {
                tracing::warn!(?size, why, "path tracing: its programs were refused");
                super::refused();
            }
        }
    };
    if let Err(why) = std::thread::Builder::new().name("path tracing".into()).spawn(make) {
        tracing::warn!(%why, "path tracing: no thread to make its programs");
        super::refused();
    }
}

/// One that takes the driver so long is compiled.
const LONG: Duration = Duration::from_secs(5);

/// How many of them are made at a time: the game wants most of the processor. (Before play as well: what memory the driver takes for more is not known.)
pub(in crate::render) const AT_ONCE: usize = 4;

impl Own {
    fn new(device: &ID3D12Device, size: Size) -> Result<Own, String> {
        let on = Signatures::new(device, size)?;
        let pieces = Piece::wanted(device, size);
        let next = AtomicUsize::new(0);
        let made: Vec<OnceLock<Result<Made, String>>> = pieces.iter().map(|_| OnceLock::new()).collect();
        std::thread::scope(|threads| {
            for _ in 0..AT_ONCE {
                threads.spawn(|| {
                    while let Some((piece, made)) = Some(next.fetch_add(1, Relaxed)).and_then(|i| pieces.get(i).zip(made.get(i))) {
                        let began = Instant::now();
                        let _ = made.set(piece.make(device, &on, size));
                        if began.elapsed() >= LONG {
                            tracing::info!(?size, ms = began.elapsed().as_millis() as u64, "path tracing: {piece:?} was not on disk");
                        }
                    }
                });
            }
        });
        let mut states: Vec<Option<ID3D12PipelineState>> = Program::ALL.iter().map(|_| None).collect();
        let compare = OnceLock::new();
        let truth = OnceLock::new();
        let (mut objects, mut refused, mut unsorted) = ([None, None, None], Vec::new(), Vec::new());
        for (piece, made) in pieces.iter().zip(made) {
            match (piece, made.into_inner().unwrap_or_else(|| Err("a program nobody made".into()))) {
                (Piece::Sorted(which), Ok(Made::Sorted(object))) => objects[*which as usize] = Some(object),
                (Piece::Sorted(_), Err(why)) => unsorted.push(why),
                (Piece::One(Program::Truth), made) => _ = truth.set(made.ok().and_then(|made| if let Made::One(state) = made { Some(state) } else { None })),
                (Piece::One(program), Ok(Made::One(state))) => states[*program as usize] = Some(state),
                (_, Err(why)) => refused.push(why),
                (_, Ok(_)) => refused.push(format!("{piece:?} became something else")),
            }
        }
        let sorted = match objects {
            [Some(hits), Some(heavy), Some(on)] => Sorted::new(device, [hits, heavy, on]).map_err(|why| unsorted.push(why)).ok(),
            _ => None,
        };
        if !unsorted.is_empty() {
            tracing::warn!(why = unsorted.join("; "), "path tracing: the card sorts, but not our rays");
        }
        if sorted.is_none() {
            for program in Which::ALL.map(Which::unsorted) {
                let state = &mut states[program as usize];
                if state.is_none() {
                    *state = self::state(device, &on.root, program, size).map_err(|why| refused.push(why)).ok();
                }
            }
        }
        if !refused.is_empty() {
            return Err(format!("{} of {}: {}", refused.len(), pieces.len(), refused.join("; ")));
        }
        tracing::info!(by_the_card = sorted.is_some(), "path tracing: how its hits are sorted");
        Ok(Own { on, states, sorted, compare, truth })
    }

    /// Begins to make the compare program, once: compiled only when a scene runs `set path_compare on`.
    pub(super) fn prepare_compare(&'static self, device: &ID3D12Device, size: Size) {
        static BEGUN: [OnceLock<()>; 2] = [OnceLock::new(), OnceLock::new()];
        if self.compare.get().is_some() || BEGUN[size as usize].set(()).is_err() {
            return;
        }
        let device = device.clone();
        let make = move || {
            let began = Instant::now();
            let made = state(&device, &self.on.root, Program::Compare, size);
            match &made {
                Ok(_) => tracing::info!(?size, ms = began.elapsed().as_millis() as u64, "path tracing: the compare program is there"),
                Err(why) => tracing::warn!(?size, why, "path tracing: the compare program was refused"),
            }
            let _ = self.compare.set(made.ok());
        };
        if let Err(why) = std::thread::Builder::new().name("path tracing's compare".into()).spawn(make) {
            tracing::warn!(%why, "path tracing: no thread to make the compare program");
        }
    }

    pub(crate) fn compare_ready(&self) -> bool {
        self.compare.get().is_some_and(Option::is_some)
    }

    /// Begins to make the program of the reference, once: a driver that has never seen it needs some seconds.
    pub(super) fn prepare_reference(&'static self, device: &ID3D12Device, size: Size) {
        static BEGUN: [OnceLock<()>; 2] = [OnceLock::new(), OnceLock::new()];
        if self.truth.get().is_some() || BEGUN[size as usize].set(()).is_err() {
            return;
        }
        let device = device.clone();
        let make = move || {
            let began = Instant::now();
            let made = state(&device, &self.on.root, Program::Truth, size);
            match &made {
                Ok(_) => tracing::info!(?size, ms = began.elapsed().as_millis() as u64, "path tracing: the reference's program is there"),
                Err(why) => tracing::warn!(?size, why, "path tracing: the reference's program was refused"),
            }
            let _ = self.truth.set(made.ok());
        };
        if let Err(why) = std::thread::Builder::new().name("path tracing's reference".into()).spawn(make) {
            tracing::warn!(%why, "path tracing: no thread to make the reference's program");
        }
    }

    /// (Asked for by what runs it, so it was made: [`Piece::all`].)
    pub(crate) fn state(&self, program: Program) -> &ID3D12PipelineState {
        self.states[program as usize].as_ref().expect("a program that is run was made")
    }

    fn has(&self, program: Program) -> bool {
        self.states[program as usize].is_some()
    }

    /// What a program that runs on the engine's tables is given.
    pub(crate) fn given(&self, program: Program) -> Option<&Given> {
        program.kit().map(|kit| &self.on.kits[kit as usize])
    }
}

fn state(device: &ID3D12Device, root: &ID3D12RootSignature, program: Program, size: Size) -> Result<ID3D12PipelineState, String> {
    let code = program.code(size);
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        // SAFETY: the same pointer without another count of it, for the time of the call.
        pRootSignature: unsafe { std::mem::transmute_copy(root) },
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        // (The structures may have opacity micromaps.)
        Flags: if program.kit().is_none() && micromaps::usable(device) { micromaps::TRACES_THEM } else { D3D12_PIPELINE_STATE_FLAG_NONE },
        ..Default::default()
    };
    // SAFETY: a description on our stack; the code is the program's own.
    unsafe { device.CreateComputePipelineState(&desc) }.map_err(|e| format!("{}: {e}", program.name()))
}

/// What the rays go through, as addresses: the structures of what is far and near and the one for rays to lamps, and where in the pool the triangles of
/// the first two's instances are. `near`, `lamps`: there is one of what is near, and one for the lamps.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scenes {
    pub(crate) scenes: [u64; 3],
    pub(crate) places: [u64; 2],
    pub(crate) pool: u64,
    pub(crate) near: bool,
    pub(crate) lamps: bool,
}

/// A list in which programs of ours run on their own root signature.
pub(crate) struct Run<'a> {
    list: &'a List<'a>,
    own: &'a Own,
    /// The shading by programs the card puts in order.
    sorted: Option<&'a Sorted>,
    world: &'a World,
    words: [u32; WORDS],
    /// The arguments of so many groups, 12 bytes: the card's own dispatch.
    indirect: &'a ID3D12CommandSignature,
    /// Called with the name of what comes next, for the card's clock.
    mark: &'a mut dyn FnMut(&'static str),
    /// Each program by itself on that clock, and nothing beside another ([`clock::wanted`]).
    apart: bool,
    /// The picture in groups of 8 x 8.
    full: [u32; 2],
}

/// Which numbers of groups a run of rays reads and writes ([`World::orders`]).
#[derive(Clone, Copy)]
enum Orders {
    Rays,
    Glass,
    Water,
}

/// What they are told of a frame ([`Run::facts`]): `FACT_ROWS` of `shaders/paths/facts.hlsli`, and constants begin at every 256th byte.
pub(super) const FACTS: u64 = 17408;

/// What the picture of so many pixels takes in groups of `side` pixels.
pub(crate) fn groups([w, h]: [u32; 2], side: u32) -> [u32; 2] {
    [w.div_ceil(side), h.div_ceil(side)]
}

impl<'a> Run<'a> {
    /// Sets the root signature and all its arguments. The list has the engine's heaps set.
    ///
    /// # Safety
    /// `list` is open and everything named here outlives its execution; `shifts` is the address of the views' shifts ([`crate::render::views`]).
    /// `unsorted`: the card's own order is not made use of.
    #[expect(clippy::too_many_arguments, reason = "all of it is the frame's")]
    pub(crate) unsafe fn new(
        list: &'a List<'a>,
        own: &'a Own,
        world: &'a World,
        indirect: &'a ID3D12CommandSignature,
        scenes: &Scenes,
        shifts: u64,
        words: &[u32; WORDS],
        picture: [u32; 2],
        unsorted: bool,
        mark: &'a mut dyn FnMut(&'static str),
    ) -> Run<'a> {
        // SAFETY: the caller's; the parameters are `RS`'s of `shaders/paths/trace.hlsl`.
        unsafe {
            list.SetComputeRootSignature(&own.on.root);
            list.SetComputeRoot32BitConstants(0, words, 0);
            list.SetComputeRootUnorderedAccessView(1, world.va);
            list.SetComputeRootShaderResourceView(2, scenes.places[0]);
            list.SetComputeRootShaderResourceView(3, scenes.pool);
            list.SetComputeRootUnorderedAccessView(4, world.orders[0].1);
            list.SetComputeRootShaderResourceView(5, scenes.scenes[0]);
            list.SetComputeRootShaderResourceView(6, shifts);
            list.SetComputeRootShaderResourceView(7, scenes.scenes[1]);
            list.SetComputeRootShaderResourceView(8, scenes.places[1]);
            list.SetComputeRootShaderResourceView(9, scenes.scenes[2]);
            list.SetComputeRootShaderResourceView(10, world.va);
            // (The constants, 11, once they are there: [`Self::facts`].)
        }
        Run { list, own, sorted: own.sorted.as_ref().filter(|_| !unsorted), world, words: *words, indirect, mark, apart: clock::wanted() > 2, full: groups(picture, 8) }
    }

    /// Runs one beside what comes next: neither reads what the other writes.
    unsafe fn beside(&mut self, program: Program, [x, y, z]: [u32; 3]) {
        self.next(program.name());
        // SAFETY: the root signature is the program's.
        unsafe {
            self.list.SetPipelineState(self.own.state(program));
            self.list.Dispatch(x, y, z);
        }
    }

    /// For the clock, if each program is to be timed by itself: what runs is done, and this comes.
    fn next(&mut self, name: &'static str) {
        if self.apart {
            done(self.list);
            (self.mark)(name);
        }
    }

    /// Runs one, and lets nothing after it begin before it is done.
    unsafe fn go(&mut self, program: Program, groups: [u32; 3]) {
        // SAFETY: as in `beside`.
        unsafe { self.beside(program, groups) };
        done(self.list);
    }

    /// What is the same for all pixels from here on, for all programs that come: as constants, which wait for no memory and take no room in a program.
    /// It is what "settings" and "ready" made, or for glass and water what the engine had by then.
    unsafe fn facts(&mut self, orders: Orders) {
        let (at, program) = (self.world.facts.1 + orders as u64 * FACTS, if matches!(orders, Orders::Water) { Program::TellFactsWet } else { Program::TellFacts });
        // SAFETY: as in `go`; the buffer has room for all three, and nothing reads this one's before it is written and seen.
        unsafe {
            self.list.SetComputeRootUnorderedAccessView(4, at);
            self.beside(program, [1; 3]);
            put(self.list, &[D3D12_GLOBAL_BARRIER { AccessAfter: WRITES.AccessAfter | D3D12_BARRIER_ACCESS_CONSTANT_BUFFER, ..WRITES }]);
            self.list.SetComputeRootUnorderedAccessView(4, self.world.orders[orders as usize].1);
            self.list.SetComputeRootConstantBufferView(11, at);
        }
    }

    unsafe fn picture(&mut self, program: Program) {
        // SAFETY: as in `go`.
        unsafe { self.go(program, [self.full[0], self.full[1], 1]) };
    }

    /// One that writes how many groups others need.
    unsafe fn count(&mut self, program: Program) {
        self.next(program.name());
        // SAFETY: as in `go`.
        unsafe {
            self.list.SetPipelineState(self.own.state(program));
            self.list.Dispatch(1, 1, 1);
        }
        counted(self.list, true);
    }

    /// One with as many groups as were counted, at `at` of the numbers. (Beside what comes next, like [`Self::beside`].)
    unsafe fn as_counted(&mut self, program: Program, orders: Orders, at: u64) {
        self.next(program.name());
        // SAFETY: numbers a program of ours wrote ([`Self::count`]).
        unsafe {
            self.list.SetPipelineState(self.own.state(program));
            self.list.ExecuteIndirect(self.indirect, 1, &self.world.orders[orders as usize].0, at);
        }
    }

    /// One the card can put in order, by it or as a compute program: the groups for that are at `at`. (Beside what comes next, too.)
    unsafe fn in_order(&mut self, which: Which, at: u64) {
        let Some(sorted) = self.sorted else {
            // SAFETY: the caller's.
            return unsafe { self.as_counted(which.unsorted(), Orders::Rays, at) };
        };
        self.next(which.unsorted().name());
        // SAFETY: as in `go`; the widths were written with the numbers of groups.
        unsafe { sorted.run(self.list, self.world, which) };
    }

    /// Everything that waits in the row of rays goes its way: what each meets, its colour, the sun behind leaves, and on from there.
    unsafe fn rays(&mut self) {
        // SAFETY: as in `go`.
        unsafe {
            (self.mark)("paths: shoot, choose");
            self.count(Program::Tally);
            self.as_counted(Program::Shoot, Orders::Rays, 0);
            // (The picture's lamps have nothing to do with these rays: which each pixel looks at, and next whether it sees them.)
            self.beside(Program::Choose, [self.full[0], self.full[1], 1]);
            if ordered(ORDER_HAZE_SHOOT) {
                self.haze();
            }
            done(self.list);
            (self.mark)("paths: shade");
            self.in_order(Which::Hits, 48);
            if ordered(ORDER_HAZE_SHADE) {
                self.haze();
            }
            if ordered(ORDER_LOOK_SHADE) {
                self.beside(Program::Look, [self.full[0], self.full[1], 1]);
            }
            counted(self.list, false);
            // The ways that go on are few, but each is as long as several rays one after the other: the card is soon nearly idle and waits for the
            // last of them. So something else always runs beside them. (No ray is in the lists of two of these programs.)
            (self.mark)("paths: go on, heavy, look");
            if ordered(ORDER_ONCE) {
                // (It counts the heavy ones alone then.)
                self.list.SetComputeRoot32BitConstants(0, &[self.words[1] | HEAVY_ALONE], 1);
                self.count(Program::TallyMore);
                self.list.SetComputeRoot32BitConstants(0, &[self.words[1]], 1);
            } else {
                self.count(Program::TallyMore);
                self.in_order(Which::On, 32);
            }
            self.in_order(Which::Heavy, 64);
            if !ordered(ORDER_LOOK_SHADE) {
                self.beside(Program::Look, [self.full[0], self.full[1], 1]);
            }
            counted(self.list, false);
            (self.mark)("paths: go on, leaf sun, lamps, window sun, haze");
            self.count(Program::TallyMore);
            self.in_order(Which::On, 32);
            self.as_counted(Program::LeafSun, Orders::Rays, 16);
            // (What the lamps give each pixel, those that "look" saw.)
            self.beside(Program::LampsGive, [self.full[0], self.full[1], 1]);
            if !ordered(ORDER_THROWN) {
                self.thrown();
            }
            if !ordered(ORDER_HAZE_SHOOT | ORDER_HAZE_SHADE) {
                self.haze();
            }
            counted(self.list, false);
        }
    }

    /// What windows throw onto the picture, for "mix".
    unsafe fn thrown(&mut self) {
        if self.words[7] & TINTED != 0 {
            // SAFETY: as in `beside`.
            unsafe { self.beside(Program::SunsLook, [self.full[0].div_ceil(2), self.full[1].div_ceil(2), 1]) }; // (tiles twice as wide)
        }
    }

    /// The light in the haze, which has nothing to do with the picture.
    unsafe fn haze(&mut self) {
        // SAFETY: as in `beside`.
        unsafe {
            self.beside(Program::Fog, [16, 9, 6]);
            if self.words[7] & FINE != 0 {
                let [x, y, _] = self.world.size.mist();
                let fog_va = self.world.fog_extra_va();
                let want_extra = self.words[8] & (FOG_AGAIN | SHAFTS);
                if fog_va != 0 && want_extra != 0 {
                    self.list.SetComputeRootUnorderedAccessView(4, fog_va);
                    self.beside(Program::Mist, [x, y, 1]);
                    self.list.SetComputeRootUnorderedAccessView(4, self.world.orders[Orders::Rays as usize].1);
                } else if want_extra != 0 {
                    // Lazy fog buffer evicted under memory pressure: run bit-exact v0.18.5 single-scatter fallback.
                    self.list.SetComputeRoot32BitConstants(0, &[self.words[8] & !(FOG_AGAIN | SHAFTS)], 8);
                    self.beside(Program::Mist, [x, y, 1]);
                    self.list.SetComputeRoot32BitConstants(0, &[self.words[8]], 8);
                } else {
                    self.beside(Program::Mist, [x, y, 1]);
                }
            }
        }
    }

    /// What comes through people, for "mix".
    unsafe fn through(&mut self) {
        if self.words[7] & THROUGH != 0 {
            // SAFETY: as in `beside`.
            unsafe { self.beside(Program::Flesh, [self.full[0], self.full[1], 1]) };
        }
    }

    /// All the light of a frame, from what its picture shows to what lies in the buffer for the engine's own passes to take.
    ///
    /// # Safety
    /// The materials, the lamps, the sky and the picture of the frame were taken over ([`Kit`]).
    pub(crate) unsafe fn light(mut self, compare: Option<&super::told::CompareJob>) -> Run<'a> {
        const LIT: [u32; 3] = [64, (CELLS_LIT / 64 / 64) as u32, 1];
        // SAFETY: the caller's.
        unsafe {
            (self.mark)("paths: what is set");
            if let Some(sorted) = self.sorted {
                sorted.describe(self.list, self.world);
            }
            self.beside(Program::Settings, [1; 3]);
            self.go(Program::FarAge, [8, 1, 1]);
            self.go(Program::FarAdd, [8, 1, 1]);
            self.go(Program::Ready, [1; 3]);
            self.facts(Orders::Rays);
            // None of these five needs another: which lamps are lent to a pane, from where light comes, the lamps near each place, the cells whose
            // turn it is, where the picture's rays start.
            (self.mark)("paths: hints, lamps, cells, starts");
            self.beside(Program::Lent, LENT_GROUPS);
            self.beside(Program::Hints, [256, (HINTS / 256) as u32, 1]);
            self.beside(Program::Grid, GRID_GROUPS);
            self.beside(Program::CellsFind, [(CELLS / 64) as u32, 1, 1]);
            self.picture(Program::Starts);
            // Compare runs before `aim` overwrites OFF_THRU (where `matter` stashed picture colour & metal when `path_compare on`).
            if let (Some(job), Some(Some(pso))) = (compare.filter(|_| self.words[8] & super::COMPARE != 0), self.own.compare.get()) {
                (self.mark)("paths: compare");
                job.zero(self.list);
                self.list.SetComputeRootUnorderedAccessView(4, job.va);
                self.list.SetPipelineState(pso);
                self.list.Dispatch(self.full[0], self.full[1], 1);
                done(self.list);
                job.fetch(self.list);
                self.list.SetComputeRootUnorderedAccessView(4, self.world.orders[Orders::Rays as usize].1);
            }
            // The cells' rays and the picture's have places of their own in one row.
            (self.mark)("paths: aim");
            self.beside(Program::CellsAim, LIT);
            self.picture(Program::Aim);
            self.rays();
            (self.mark)("paths: settle");
            // Point 5 multi-scatter diffusion runs right after rays()'s barrier beside settle (zero extra barrier cost).
            if self.words[7] & FINE != 0 && self.words[8] & FOG_AGAIN != 0 {
                let fog_va = self.world.fog_extra_va();
                if fog_va != 0 {
                    let [x, y, _] = self.world.size.mist();
                    self.list.SetComputeRootUnorderedAccessView(4, fog_va);
                    self.beside(Program::MistScatter, [x, y, 1]);
                    self.list.SetComputeRootUnorderedAccessView(4, self.world.orders[Orders::Rays as usize].1);
                }
            }
            if !ordered(ORDER_CELLS_WAYS) {
                self.beside(Program::CellsSettle, LIT);
            }
            if ordered(ORDER_THROWN) {
                self.thrown();
            }
            self.beside(Program::SettleGleam, [self.full[0], self.full[1], 1]);
            self.picture(Program::Settle);
            // What glows shows in the grain of the ground, and "ways" has nothing to do with that.
            let (signs, tinted) = (self.words[7] & SIGNS != 0, self.words[7] & TINTED != 0);
            (self.mark)("paths: ways, glitter, through people");
            if ordered(ORDER_CELLS_WAYS) {
                self.beside(Program::CellsSettle, LIT);
            }
            self.beside(Program::GlitterGive, [self.full[0], self.full[1], 1]);
            if tinted {
                self.beside(Program::Suns, [(SUNS / 64) as u32, 1, 1]);
            }
            // (What comes through people is for "mix", and "ways" has nothing to do with it.)
            self.through();
            self.picture(Program::Ways);
            // Then what glows is put in order beside the next ones, for the next frame's ways.
            (self.mark)("paths: mix");
            if signs {
                self.beside(Program::Signs, [(SPOTS / 64) as u32, 1, 1]);
            }
            self.picture(Program::Mix);
            if let Some([[a, b], [c, d]]) = super::told::places().filter(|_| self.own.has(Program::Ask)) {
                let [_, _, picks, _, _, near, reach, tune, tune2] = self.words;
                self.list.SetComputeRoot32BitConstants(0, &[a, b, picks, c, d, near, reach, tune, tune2], 0);
                self.go(Program::Ask, [2, 1, 1]);
                self.list.SetComputeRoot32BitConstants(0, &self.words, 0);
            }
            // (Skin is people's, who are left out of the other two.)
            (self.mark)("paths: skin, even");
            if signs {
                self.beside(Program::SignsNear, [(HINTS / 64) as u32, 1, 1]);
            }
            self.beside(Program::Skin, [self.full[0], self.full[1], 1]);
            self.picture(Program::EvenFind);
            self.picture(Program::Even);
            if let (Some(sums), Some(Some(truth))) = (super::reference(self.world), self.own.truth.get()) {
                // It adds to its sums where the others count, and writes over what they found.
                (self.mark)("paths: the reference");
                self.list.SetComputeRoot32BitConstants(0, &super::reference_words(self.words), 0);
                self.list.SetComputeRootUnorderedAccessView(4, sums);
                self.list.SetPipelineState(truth);
                self.list.Dispatch(self.full[0], self.full[1], 1);
                super::REFERENCE_FRAMES.fetch_add(1, Relaxed);
                done(self.list);
                self.list.SetComputeRootUnorderedAccessView(4, self.world.orders[Orders::Rays as usize].1);
                self.list.SetComputeRoot32BitConstants(0, &self.words, 0);
            }
        }
        self
    }

    /// The first bytes of the buffer, for the log ([`super::told`]).
    ///
    /// # Safety
    /// `to` is a buffer of [`super::told::BYTES`] in the state for unordered access.
    pub(crate) unsafe fn notes(&mut self, to: u64) {
        // SAFETY: the caller's.
        unsafe {
            self.list.SetComputeRootUnorderedAccessView(4, to);
            self.go(Program::Notes, [1; 3]);
        }
    }

    /// Keeps the engine's shadow of the sun.
    ///
    /// # Safety
    /// The engine's passes over it were made in this list, and where they wrote it was taken over.
    pub(crate) unsafe fn sun(mut self) {
        // SAFETY: the caller's.
        unsafe {
            (self.mark)("paths: sun kept");
            self.picture(Program::SunKept);
        }
    }

    /// What windows mirror, or water (`wet`). The numbers of groups are their own: the engine may have them run beside others.
    ///
    /// # Safety
    /// What the engine's pass over them reads was taken over.
    pub(crate) unsafe fn panes(mut self, wet: bool) {
        use Program::*;
        let (orders, [find, tally, trace]) = if wet { (Orders::Water, [WaterFind, WaterTally, WaterTrace]) } else { (Orders::Glass, [GlassFind, GlassTally, GlassTrace]) };
        // SAFETY: the caller's.
        unsafe {
            (self.mark)(if wet { "paths: water" } else { "paths: glass" });
            self.go(FarAge, [8, 1, 1]);
            self.go(FarAdd, [8, 1, 1]);
            self.go(Ready, [1; 3]);
            self.facts(orders);
            self.beside(Lent, LENT_GROUPS);
            self.beside(Grid, GRID_GROUPS);
            self.picture(find);
            self.count(tally);
            self.as_counted(trace, orders, 0);
            if wet {
                done(self.list);
                self.as_counted(WaterMix, orders, 0);
            }
            counted(self.list, false);
        }
    }
}

/// The lamps near each place: 48 x 48 x 12 of them (`GRID_N` of `shaders/paths/shared.hlsli`), a layer below the other.
const GRID_GROUPS: [u32; 3] = [48 / 8, 48 * 12 / 8, 1];
/// All 256 lamps, five a group ("lent").
const LENT_GROUPS: [u32; 3] = [52, 1, 1];

/// Where programs of ours run.
pub(super) const OURS: D3D12_BARRIER_SYNC = D3D12_BARRIER_SYNC(D3D12_BARRIER_SYNC_COMPUTE_SHADING.0 | D3D12_BARRIER_SYNC_RAYTRACING.0);

const WRITES: D3D12_GLOBAL_BARRIER = D3D12_GLOBAL_BARRIER {
    SyncBefore: OURS,
    SyncAfter: OURS,
    AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
    // (The buffer of the paths is bound to be read alone, too.)
    AccessAfter: D3D12_BARRIER_ACCESS(D3D12_BARRIER_ACCESS_UNORDERED_ACCESS.0 | D3D12_BARRIER_ACCESS_SHADER_RESOURCE.0),
};

/// What a program of ours wrote is seen by the next one.
pub(crate) fn done(list: &List) {
    put(list, &[WRITES]);
}

/// What compute wrote so far is seen by a program of ours next, or by the engine's, however it reads it.
pub(crate) fn seen(list: &List) {
    put(list, &[D3D12_GLOBAL_BARRIER { AccessAfter: D3D12_BARRIER_ACCESS_COMMON, ..WRITES }]);
}

/// [`done`], and numbers of groups were written that the card's front end reads next (`now`), or were read and are written again.
fn counted(list: &List, now: bool) {
    let read = D3D12_GLOBAL_BARRIER { SyncAfter: D3D12_BARRIER_SYNC_EXECUTE_INDIRECT, AccessAfter: D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT, ..WRITES };
    let write = D3D12_GLOBAL_BARRIER { SyncBefore: D3D12_BARRIER_SYNC_EXECUTE_INDIRECT, AccessBefore: D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT, ..WRITES };
    put(list, &[WRITES, if now { read } else { write }]);
}

pub(super) fn put(list: &List, all: &[D3D12_GLOBAL_BARRIER]) {
    // SAFETY: a list of the caller's.
    unsafe { list.barriers(all, &[]) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_program_is_whole() {
        for size in [Size::Usual, Size::Large] {
            for &program in Program::ALL {
                let code = program.code(size);
                assert_eq!(code.get(..4), Some(&b"DXBC"[..]), "{} for {size:?}", program.name());
                // (A program nobody signed is refused by the card.)
                assert!(code[4..20].iter().any(|&b| b != 0), "{} for {size:?} is not signed", program.name());
            }
        }
    }

    /// Whoever changes a source and not all programs made of it, or merges two branches that both did, plays with light that no source says. `compile.ps1`
    /// leaves a mark for each program in `made.txt`; this works them out from the sources as it does.
    #[test]
    fn no_program_is_older_than_its_sources() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders/paths");
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap_or_else(|e| panic!("{name}: {e}")).replace('\r', "");
        fn lines(file: &str, read: &dyn Fn(&str) -> String, seen: &mut Vec<String>, all: &mut Vec<String>) {
            if seen.iter().any(|had| had == file) {
                return;
            }
            seen.push(file.to_owned());
            let text = read(file);
            let own: Vec<&str> = text.lines().map(|line| line.split("//").next().unwrap().trim_end()).filter(|line| !line.is_empty()).collect();
            all.extend(own.iter().map(|&line| line.to_owned()));
            for line in own {
                if let Some(other) = line.strip_prefix("#include \"").and_then(|rest| rest.strip_suffix('"')) {
                    lines(other, read, seen, all);
                }
            }
        }
        let (script, made) = (read("compile.ps1"), read("made.txt"));
        let jobs = script.split("@'\n").nth(1).unwrap().split("\n'@").next().unwrap();
        let mut old = Vec::new();
        for job in jobs.lines() {
            let mut words = job.split(' ');
            let (source, name) = (words.next().unwrap(), words.nth(1).unwrap());
            let mut all = vec![job.to_owned()];
            lines(&format!("{source}.hlsl"), &read, &mut Vec::new(), &mut all);
            let mark: String = sha1(all.join("\n").as_bytes()).iter().map(|word| format!("{word:08x}")).collect();
            if !made.lines().any(|line| line.split_once(' ') == Some((name, &mark))) {
                old.push(name);
            }
        }
        assert!(old.is_empty(), "their sources changed since, or their marks were lost: compile.ps1 -Only {}", old.join(","));
        assert_eq!(made.lines().count(), jobs.lines().count(), "made.txt has programs that compile.ps1 does not");
    }

    /// (What the script finds in .NET.)
    fn sha1(bytes: &[u8]) -> [u32; 5] {
        let mut all = bytes.to_vec();
        all.push(0x80);
        all.resize((all.len() + 8).next_multiple_of(64) - 8, 0);
        all.extend((bytes.len() as u64 * 8).to_be_bytes());
        let mut state = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
        for block in all.chunks_exact(64) {
            let mut words: Vec<u32> = block.chunks_exact(4).map(|four| u32::from_be_bytes(four.try_into().unwrap())).collect();
            for i in 16..80 {
                words.push((words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1));
            }
            let [mut a, mut b, mut c, mut d, mut e] = state;
            for (i, word) in words.iter().enumerate() {
                let (f, k) = match i / 20 {
                    0 => (b & c | !b & d, 0x5a827999),
                    1 => (b ^ c ^ d, 0x6ed9eba1),
                    2 => (b & c | b & d | c & d, 0x8f1bbcdc),
                    _ => (b ^ c ^ d, 0xca62c1d6u32),
                };
                (a, b, c, d, e) = (a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*word), a, b.rotate_left(30), c, d);
            }
            for (had, new) in state.iter_mut().zip([a, b, c, d, e]) {
                *had = had.wrapping_add(new);
            }
        }
        state
    }

    #[test]
    fn what_nobody_runs_is_not_compiled() {
        let all = |sorts, both, asks| Piece::all(sorts, both, asks, Size::Usual);
        let has = |all: &[Piece], program| all.contains(&Piece::One(program));
        let (sorted, unsorted) = (all(true, false, false), all(false, false, false));
        for which in Which::ALL {
            let program = which.unsorted();
            assert!(sorted.contains(&Piece::Sorted(which)) && !unsorted.contains(&Piece::Sorted(which)));
            assert!(!has(&sorted, program) && has(&unsorted, program) && has(&all(true, true, false), program));
        }
        assert!(!has(&sorted, Program::Ask) && has(&all(true, false, true), Program::Ask));
        assert_eq!(all(true, true, true).len(), USUAL.len() + 3);
        assert_eq!((sorted.len(), unsorted.len()), (USUAL.len() - 1, USUAL.len() - 1));
        assert!(sorted.is_sorted_by_key(|piece| Reverse(piece.code(Size::Usual).len())), "the longest first");
    }

    /// One name for two that differ, and the step before play would leave out one of them.
    #[test]
    fn what_the_driver_is_given_has_a_name_of_its_own() {
        let kits: Vec<Vec<u8>> = Kit::ALL.iter().map(|kit| rootsig::build(&[(crate::render::desc::Stage::Compute, &kit.bindings())], false).unwrap().bytes).collect();
        let mut of = std::collections::HashMap::<Name, Vec<(Piece, Size)>>::new();
        for size in [Size::Usual, Size::Large] {
            for piece in Piece::all(true, true, true, size) {
                of.entry(piece.name(size, &kits, true)).or_default().push((piece, size));
                let traces = matches!(piece, Piece::One(program) if program.kit().is_none());
                assert_eq!(piece.name(size, &kits, true) != piece.name(size, &kits, false), traces, "{piece:?}");
                let other: Vec<Vec<u8>> = kits.iter().map(|bytes| [bytes, &[0][..]].concat()).collect();
                let on_a_kit = matches!(piece, Piece::One(program) if program.kit().is_some());
                assert_eq!(piece.name(size, &kits, true) != piece.name(size, &other, true), on_a_kit, "{piece:?}");
            }
        }
        // (Some are the same for both sizes. Two kits may be the same to the driver as well.)
        for same in of.values().filter(|same| same.len() > 1) {
            let [first, ..] = same[..] else { unreachable!() };
            assert!(same.iter().all(|&(piece, size)| piece.code(size) == first.0.code(first.1)), "{same:?}");
        }
    }

    /// What the card asks for before it takes a program, without a card: one register that no place in [`Kit::bindings`] names, and all of the light is refused.
    #[test]
    fn every_register_of_a_program_is_named_where_it_runs() {
        let signatures: Vec<_> = Kit::ALL.iter().map(|kit| rootsig::build(&[(crate::render::desc::Stage::Compute, &kit.bindings())], false).unwrap().bytes).collect();
        let mut missing = Vec::new();
        for size in [Size::Usual, Size::Large] {
            // (The rays' programs bring theirs.)
            for (&program, kit) in Program::ALL.iter().filter_map(|p| Some((p, p.kit()?))) {
                let of = rootsig::tests::unserved(program.code(size), &signatures[kit as usize]);
                if !of.is_empty() {
                    missing.push(format!("{size:?} {} at {kit:?}: {of:?}", program.name()));
                }
            }
        }
        assert!(missing.is_empty(), "kind, space, first and last register: {}", missing.join("\n"));
    }

    /// Verifies on WARP that the widened 9-word root signature (`WORDS = 9`) and `Settings`/`Compare`/`Matter` DXILs create valid PSOs.
    #[test]
    fn compare_and_settings_create_9word_pso_on_warp() {
        let Some(gpu) = crate::render::testgpu::Gpu::get() else { return };
        for size in [Size::Usual, Size::Large] {
            let sigs = Signatures::new(&gpu.device, size).expect("9-word root signatures");
            for program in [Program::Settings, Program::Compare] {
                state(&gpu.device, &sigs.root, program, size).unwrap_or_else(|why| panic!("{size:?} {}: {why}", program.name()));
            }
            let matter_kit = Program::Matter.kit().expect("Matter kit");
            state(&gpu.device, &sigs.kits[matter_kit as usize].signature, Program::Matter, size)
                .unwrap_or_else(|why| panic!("{size:?} matter: {why}"));
        }
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }

    /// Verifies on WARP that Point 5's `MistScatter` and `Kit::HazeSlices` (`u246` `fogExtra`) fog DXILs create valid PSOs
    /// at both sizes and that the lazy `fog_extra` buffer (`<= 30 MiB`) allocates on demand and evicts under pressure.
    #[test]
    fn fog_point5_psos_and_lazy_buffer_on_warp() {
        let Some(gpu) = crate::render::testgpu::Gpu::get() else { return };
        for size in [Size::Usual, Size::Large] {
            let sigs = Signatures::new(&gpu.device, size).expect("Point 5 root signatures");
            state(&gpu.device, &sigs.root, Program::MistScatter, size)
                .unwrap_or_else(|why| panic!("{size:?} mistScatter: {why}"));
            for program in [Program::MistSums, Program::FogSlices, Program::FogLight, Program::MistLamps] {
                let kit = program.kit().expect("fog kit");
                state(&gpu.device, &sigs.kits[kit as usize].signature, program, size)
                    .unwrap_or_else(|why| panic!("{size:?} {}: {why}", program.name()));
            }
        }
        // Verify lazy fog_extra allocation (<= 30 MiB) and eviction on pressure without touching rays.ib_cache.
        let bytes = Size::Usual.fog_extra_bytes();
        assert!(bytes <= super::super::FOG_EXTRA_BUDGET);
        let fog_buf = crate::render::rays::own_buffer(&gpu.device, bytes).expect("lazy fog_extra buffer on WARP");
        // SAFETY: live D3D12 buffer owned by this test.
        assert_ne!(unsafe { fog_buf.GetGPUVirtualAddress() }, 0);
        drop(fog_buf);
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }

    /// The whole of it, made by the card the tests draw with.
    #[test]
    #[ignore = "takes the driver half a minute the first time"]
    fn the_card_takes_them_all() {
        let Some(gpu) = crate::render::testgpu::Gpu::get() else { return };
        let mut refused = Vec::new();
        for size in [Size::Usual, Size::Large] {
            match Own::new(&gpu.device, size) {
                Ok(own) => {
                    let sorts = sorted::sorts(&gpu.device);
                    let there = own.states.iter().flatten().count();
                    println!("{size:?}: {there} of {} there; the card sorts: {sorts}, by programs of ours: {}", own.states.len(), own.sorted.is_some());
                    if let Err(why) = state(&gpu.device, &own.on.root, Program::Compare, size) {
                        refused.push(format!("{size:?}: compare: {why}"));
                    }
                    if let Err(why) = state(&gpu.device, &own.on.root, Program::Truth, size) {
                        refused.push(format!("{size:?}: the reference: {why}"));
                    }
                    if sorts && own.sorted.is_none() {
                        let why = Which::ALL.map(|which| sorted::object(&gpu.device, &own.on.root, size, which).err().unwrap_or_default());
                        refused.push(format!("{size:?}: the sorted ones: {why:?}"));
                    }
                }
                Err(why) => refused.push(format!("{size:?}: {why}")),
            }
        }
        assert!(refused.is_empty(), "{}", refused.join("\n"));
    }
}
