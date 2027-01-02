//! The textures the game draws into and computes, as ordinary textures of the card (`docs/PC_RENDER.md`, "Textures").
//!
//! A texture object of the title that is a target, a depth texture or one shaders write gets a texture of its own here, made from the
//! title's description when something is first done with it: it is bound as a target, copied into, or a barrier of the engine's says that
//! shaders write it next ([`Textures::of`]). The engine makes all it might ever need while it starts, 4 GB at 2560x1440, and works in half of
//! that; until then the views of it show nothing (`views.rs`). Between lists every one of them lies in the layout COMMON: shaders read it and copies take it
//! there without a barrier, on any queue (`barriers.rs` moves it out and home within a list).

use std::borrow::Cow;
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{
    AtomicBool, AtomicU8, AtomicU32, AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed, SeqCst},
};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{HSTRING, Interface};

use super::decode::{self, Part, family, members, pc_format, typeless};
use super::ends::kept;
use super::fast::Map;
use super::resources::{self, Name, Way, What};
use super::space::{Space, Wants};
use crate::d3d::err;

#[path = "textures/spare.rs"]
mod spare;

pub(crate) const TARGET: u32 = 1;
pub(crate) const DEPTH: u32 = 2;
pub(crate) const UNORDERED: u32 = 4;
/// `D3D12_RESOURCE_FLAGS` the PC knows of the title's.
const PC_FLAGS: u32 = 0xf;
/// Under VRAM pressure, retire unused depth twins sooner on their first stay. Once recreated,
/// keep exponential backoff so recurring writes do not churn allocations (Tequila 74d5a4c, GPL-3.0-or-later).
const FIRST_IDLE: u64 = 600;
const IDLE: u64 = 1800;
const DOUBLED: u32 = 4;
/// Depth twins are looked through once in so many frames, and so many bytes go at a time.
const LOOKS: u64 = 60;
const AT_ONCE: u64 = 128 << 20;
/// Frames before twins are asked for again that could not be made.
const REFUSED: u64 = 60;
/// Of so many MiB made or given up in one frame the log hears.
const MANY: u64 = 64;
/// When so many bytes wait for their frames to pass, they go before the engine makes others ([`Textures::make_room`]).
const WAITING: u64 = 256 << 20;
/// Depth formats and the typeless ones shaders read them through.
const DEPTH_FORMATS: [(u32, u32); 4] = [(20, 19), (40, 39), (45, 44), (55, 53)];
/// Formats shaders cannot write, and the ones they write them through.
const SRGB: [(u32, u32); 3] = [(29, 28), (91, 87), (93, 88)];
/// Formats the title writes as whole numbers and reads as another family (written, read).
const CASTS: [(u32, u32); 1] = [(42, 67)];
/// Formats some cards do not both render to and let shaders write, and what stands in.
const STAND_INS: [(u32, u32); 3] = [(86, 28), (115, 28), (67, 10)];

/// The title's description of a texture, read out of `D3D12_RESOURCE_DESC`'s words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shape {
    pub(crate) dimension: u32,
    pub(crate) width: u64,
    pub(crate) height: u32,
    /// Slices, or a volume's depth.
    pub(crate) depth: u32,
    pub(crate) mips: u32,
    pub(crate) format: u32,
    pub(crate) samples: u32,
    pub(crate) flags: u32,
}

impl Shape {
    pub(crate) fn of(words: &[u32; 14]) -> Shape {
        Shape {
            dimension: words[0],
            width: u64::from(words[4]) | u64::from(words[5]) << 32,
            height: words[6],
            depth: words[7] & 0xffff,
            mips: words[7] >> 16,
            format: words[8],
            samples: words[9].max(1),
            flags: words[12] & PC_FLAGS,
        }
    }
    pub(crate) fn volume(&self) -> bool {
        self.dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D.0 as u32
    }
    /// Slices a barrier or a view counts (a volume is one).
    pub(crate) fn slices(&self) -> u32 {
        if self.volume() { 1 } else { self.depth.max(1) }
    }
    /// The game draws or computes into it.
    pub(crate) fn drawn(&self) -> bool {
        self.flags & (TARGET | DEPTH | UNORDERED) != 0
    }
}

/// Where the title's processor may read a texture that the card writes: in the title's memory, row by row, as in a buffer of the card's. (On the
/// console it is the texture itself that lies there. What a frame wrote goes there at its end, `Recorder::rows_in_place`: the title looks a frame
/// or more later.) It does read there only if it knows where that is, which its object can tell ([`InPlace::wanted`]).
pub(crate) struct InPlace {
    pub(crate) rows: Rows,
    /// The title's object.
    name: Name,
    /// So many copies were made, and so many were left out.
    copies: AtomicU32,
    left: AtomicU32,
    /// So many of the copies a list for the compute queue made, of what that queue wrote. (One of the graphics queue need not find it.)
    of_compute: AtomicU32,
    /// What was written last was left out ([`GRAPHICS`] or [`COMPUTE`]: by which queue; 0: it was not).
    owed: AtomicU8,
    /// [`InPlace::NOT_YET`], [`InPlace::SHOWN`] or [`InPlace::GIVEN_UP`].
    stage: AtomicU8,
    /// Frames' ends at which the card still had memory of its own there.
    waited: AtomicU8,
}

/// Queues, for [`InPlace::owed`].
pub(super) const GRAPHICS: u8 = 1;
pub(super) const COMPUTE: u8 = 2;
/// So many copies of a texture are made before anybody asks where it lies. (Whoever has it made and drawn into, and looks after some frames, finds
/// what he would without all this.)
const UNASKED: u32 = 64;
/// Of so many textures the log hears how the title came by their address.
const TOLD: u32 = 300;

/// Rows of a texture in the title's memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rows {
    pub(crate) address: u64,
    pub(crate) bytes: u64,
    pub(crate) footprint: D3D12_SUBRESOURCE_FOOTPRINT,
}

impl InPlace {
    const NOT_YET: u8 = 0;
    const SHOWN: u8 = 1;
    const GIVEN_UP: u8 = 2;
    /// So many frames' ends it waits for memory of the card's to go. (What nobody holds any more goes after six frames, see `space.rs`.)
    const WAITS: u8 = 60;

    /// The card has memory of its own there: whether that may go soon, and the rows are to be brought there at a later frame's end.
    pub(crate) fn waits(&self) -> bool {
        self.waited.fetch_update(AcqRel, Acquire, |n| (n < Self::WAITS).then_some(n + 1)).is_ok()
    }

    /// The title's memory there is shown to the card from now on, for as long as the engine has the texture. `Ok(false)`: not now, because the card
    /// has memory of its own there yet.
    pub(crate) fn show(&self, space: &Space) -> Result<bool, String> {
        match self.stage.load(Acquire) {
            Self::SHOWN => return Ok(true),
            Self::GIVEN_UP => return Ok(false),
            _ => {}
        }
        let shown = space.show(self.rows.address, self.rows.bytes, Wants::Buffer)?;
        if shown
            && let Err(was) = self.stage.compare_exchange(Self::NOT_YET, Self::SHOWN, AcqRel, Acquire)
        {
            // (Another list was first, or it was given up meanwhile.)
            space.no_longer(self.rows.address, self.rows.bytes);
            return Ok(was == Self::SHOWN);
        }
        Ok(shown)
    }

    pub(crate) fn given_up(&self) -> bool {
        self.stage.load(Acquire) == Self::GIVEN_UP
    }

    /// Somebody has the address, or could have it.
    pub(super) fn asked(&self) -> bool {
        self.name.asked().is_some_and(|(way, _)| way != Way::NotSoFar)
    }

    /// Whether what the card writes is to be there for the title's processor.
    pub(super) fn wanted(&self) -> bool {
        self.copies.load(Relaxed) < UNASKED || self.asked()
    }

    /// How the title came by the address, for the log.
    fn way(&self) -> String {
        let Some((way, by)) = self.name.asked() else { return "its object is gone".into() };
        let way = match way {
            Way::NotSoFar => return format!("nobody asked for its address so far, and unless somebody does only the first {UNASKED} copies are made"),
            Way::Made => return "whoever had it made may have its address".into(),
            Way::Address => "its address was asked for",
            Way::Lock => "it was locked",
        };
        let by: Vec<_> = by.iter().take_while(|&&at| at != 0).map(|at| format!("{at:#x}")).collect();
        if by.is_empty() { way.into() } else { format!("{way} at title+{}", by.join(" < ")) }
    }

    /// The engine gave the texture up. Whether the memory was shown for it.
    fn give_up(&self) -> bool {
        self.stage.swap(Self::GIVEN_UP, AcqRel) == Self::SHOWN
    }
}

/// The card has no depth texture that shaders write. They write these of the same texels, one for each plane, which lie at home as well; the copies
/// there and back are made where the engine says who comes next (`layouts.rs`). Between lists the texels are the depth texture's: nothing is lost with
/// these. Whoever records a list that names them holds them (Tequila, GPL-3.0-or-later).
pub(crate) struct Twins {
    planes: [Option<ID3D12Resource>; 2],
    /// Memory of the card behind them.
    bytes: u64,
}

// SAFETY: D3D12 resources are free-threaded.
unsafe impl Send for Twins {}
// SAFETY: as above.
unsafe impl Sync for Twins {}

impl Twins {
    pub(crate) fn plane(&self, plane: u32) -> Option<&ID3D12Resource> {
        self.planes.get(plane as usize)?.as_ref()
    }

    pub(super) fn all(&self) -> impl Iterator<Item = &ID3D12Resource> {
        self.planes.iter().flatten()
    }
}

/// The place for the [`Twins`] of a depth texture. Most of those the title says shaders write are never written: the twins are made when a barrier or a
/// draw's own view says that it comes to that ([`Textures::to_write`]).
#[derive(Default)]
struct Beside {
    /// Changes under the lock of the live textures only, while the texture is one: its bytes stay what they are once it is given up.
    twins: RwLock<Option<Arc<Twins>>>,
    /// Whoever makes them or takes them away has this until the views are told.
    making: Mutex<()>,
    /// They are there, and so are the views of them.
    ready: AtomicBool,
    /// The frame in which shaders were last to write them.
    used: AtomicU64,
    /// So often they went because nobody wrote them.
    went: AtomicU32,
    /// The frame after the one in which they could not be made (0: they could).
    refused: AtomicU64,
}

impl Beside {
    fn twins(&self) -> Option<Arc<Twins>> {
        self.twins.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn bytes(&self) -> u64 {
        self.twins.read().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |t| t.bytes)
    }

    /// Nobody was to write them for so long that they may go.
    fn is_idle(&self, now: u64) -> bool {
        let went = self.went.load(Relaxed).min(DOUBLED);
        let wait = if went == 0 { FIRST_IDLE } else { IDLE << went };
        now.saturating_sub(self.used.load(SeqCst)) >= wait
    }
}

/// A texture of ours.
pub(crate) struct Tex {
    pub(crate) resource: ID3D12Resource,
    /// Told apart for good (an object's address is used again).
    pub(crate) id: u32,
    /// The title's description it was made from.
    pub(crate) title: Shape,
    /// The card's format, and those it may be viewed in besides.
    pub(crate) format: u32,
    pub(crate) casts: Vec<u32>,
    /// Its flags on the card.
    pub(crate) flags: u32,
    pub(crate) planes: u32,
    /// What shaders write in place of a depth texture the title says they write. None: it is no such texture.
    beside: Option<Box<Beside>>,
    /// Memory of the card behind the texture itself ([`Tex::bytes`]).
    own_bytes: u64,
    pub(crate) in_place: Option<InPlace>,
    /// How the title lays it out in its memory (`D3D12_TEXTURE_LAYOUT`, its own numbers and all).
    pub(crate) laid: u32,
    /// The engine let it go: it goes [`FRAMES`] later ([`Tex::still`]).
    let_go: AtomicBool,
}

/// What textures of ours were made of that nobody keeps any more. The views that lists were given for one draw keep nothing and are not written over
/// when it is done: until none of them shows it, it stays here ([`super::views::Views::frame`]), and for as many frames as all that lists may still
/// name: who had it last need not have been [`Textures::frame`]. (A card that is told to read what is gone is lost.)
static LEFT: Mutex<Vec<Left>> = Mutex::new(Vec::new());
/// Somebody looks after that. (Without views nothing shows a texture.)
static LOOKED_AFTER: AtomicBool = AtomicBool::new(false);

/// See [`LEFT`].
pub(super) struct Left {
    /// The texture's number.
    pub(super) id: u32,
    _resources: [Option<ID3D12Resource>; 3],
}

/// What there is of it by now, of the textures with these numbers.
pub(super) fn left(which: impl Fn(u32) -> bool) -> Vec<Left> {
    LOOKED_AFTER.store(true, Relaxed);
    LEFT.lock().unwrap_or_else(|e| e.into_inner()).extract_if(.., |l| which(l.id)).collect()
}

#[cfg(test)]
impl Left {
    /// Of a texture with this number, of nothing.
    pub(super) fn of(id: u32) -> Left {
        Left { id, _resources: Default::default() }
    }
}

impl Drop for Tex {
    fn drop(&mut self) {
        if LOOKED_AFTER.load(Relaxed) {
            let [one, other] = self
                .beside
                .as_mut()
                .and_then(|b| b.twins.get_mut().unwrap_or_else(|e| e.into_inner()).take())
                .map(|t| [t.plane(0).cloned(), t.plane(1).cloned()])
                .unwrap_or([None, None]);
            let left = Left { id: self.id, _resources: [Some(self.resource.clone()), one, other] };
            LEFT.lock().unwrap_or_else(|e| e.into_inner()).push(left);
        }
    }
}

// SAFETY: D3D12 resources are free-threaded.
unsafe impl Send for Tex {}
// SAFETY: as above.
unsafe impl Sync for Tex {}

/// The plain numbers shaders write in place of plane `plane` of a depth texture made in the typeless `format`.
fn twin_format(format: u32, plane: u32) -> u32 {
    match (format, plane) {
        (53, _) => 56,
        (19, 1) => 62,
        _ => 41,
    }
}

impl Tex {
    /// One that was remembered from a frame before, for a list that is recorded now. `None`: it is gone, or the engine let it go. Such a one is there
    /// for [`FRAMES`] more, which the lists begun before need; one begun with it now may reach the card after that.
    pub(super) fn still(of: &std::sync::Weak<Tex>) -> Option<Arc<Tex>> {
        of.upgrade().filter(|t| t.is_live())
    }

    /// Whether the engine has not retired this texture yet (Tequila `#482`).
    pub(super) fn is_live(&self) -> bool {
        !self.let_go.load(Relaxed)
    }

    pub(crate) fn depth(&self) -> bool {
        self.flags & DEPTH != 0
    }

    /// Shaders may write it. (Whether there is something to write by now is another matter: [`Self::twins`].)
    pub(crate) fn written(&self) -> bool {
        self.flags & UNORDERED != 0 || self.beside.is_some()
    }

    /// Shaders write other textures in its place.
    pub(crate) fn has_beside(&self) -> bool {
        self.beside.is_some()
    }

    /// Those, if they are there.
    pub(crate) fn twins(&self) -> Option<Arc<Twins>> {
        self.beside.as_ref()?.twins()
    }

    /// Memory of the card behind it and its twins.
    pub(crate) fn bytes(&self) -> u64 {
        self.own_bytes + self.beside.as_ref().map_or(0, |b| b.bytes())
    }

    /// The texture a view for shaders is of, whose plane is `plane`. `None`: what they would write is not there.
    #[cfg(test)]
    pub(crate) fn viewed(&self, unordered: bool, plane: u32) -> Option<ID3D12Resource> {
        if unordered && self.has_beside() { self.twins()?.plane(plane).cloned() } else { Some(self.resource.clone()) }
    }

    /// Whether it is what the title's description asks for. (The number of levels may be given as "all".)
    pub(crate) fn fits(&self, shape: &Shape) -> bool {
        Shape { mips: shape.mips, ..self.title } == *shape
    }

    /// The format a view asks for, as the card can show it of this texture; `None`: it cannot.
    fn view_format(&self, asked: u32, unordered: bool, plane: u32) -> Option<u32> {
        let mut f = pc_format(asked);
        if unordered && self.beside.is_some() {
            // (Its depth format, or none: the plain numbers. 16-bit depth beside a stencil is 32-bit here, the same number.)
            let plain = twin_format(self.format, plane);
            let own = f == 0 || f == self.format || matches!(f, 20..=22 | 40 | 55) || (self.format, plane, f) == (19, 0, 56);
            let f = if own { plain } else { f };
            return (family(f) == family(plain)).then_some(f);
        }
        if self.depth() {
            // Each plane is read in the one colour format it has.
            return Some(match (self.format, plane) {
                (19, 1) => 22,
                (44, 1) => 47,
                (19, _) if f == 22 => 22,
                (44, _) if f == 47 => 47,
                (19, _) => 21,
                (44, _) => 46,
                (39, _) => 41,
                (53, _) => 56,
                _ => return None,
            });
        }
        if f == 0 {
            // A view that names no format has the texture's as the title made it. That is not the one it has here where it is an sRGB one that
            // shaders write (Nerr 7c50a66, GPL-3.0-or-later).
            let titles = pc_format(self.title.format);
            f = if self.flags & UNORDERED != 0 && SRGB.iter().any(|&(srgb, _)| srgb == titles) { titles } else { self.format };
        }
        if unordered && let Some(&(_, plain)) = SRGB.iter().find(|&&(s, _)| s == f) {
            f = plain;
        }
        if f == self.format && !typeless(f) || self.casts.contains(&f) {
            return Some(f);
        }
        if STAND_INS.iter().any(|&(of, by)| of == f && by == self.format) {
            return Some(self.format);
        }
        // A typeless texture shows as any of its family.
        (typeless(self.format) && family(f) == self.format && f != self.format).then_some(f)
    }

    /// Whether a view of this dimension can be of it (`D3D12_SRV_DIMENSION`; those for shaders' writes and for targets have the same numbers). One
    /// that cannot takes the card down.
    fn shows_as(&self, dimension: u32) -> bool {
        let t = &self.title;
        let flat = |samples: bool| t.dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D.0 as u32 && (t.samples > 1) == samples;
        match dimension {
            2 | 3 => t.dimension == D3D12_RESOURCE_DIMENSION_TEXTURE1D.0 as u32,
            4 | 5 => flat(false),
            6 | 7 => flat(true),
            8 => t.volume(),
            9 | 10 => flat(false) && t.depth >= 6 && t.width == u64::from(t.height),
            _ => false,
        }
    }

    /// The whole texture as a shader view's words, for a view with none of its own.
    fn whole(&self, unordered: bool) -> [u32; 10] {
        let array = self.title.slices() > 1;
        let kind = match (self.title.dimension, array, self.title.samples > 1) {
            (2, false, _) => 2,
            (2, true, _) => 3,
            (4, _, _) => 8,
            (_, false, false) => 4,
            (_, true, false) => 5,
            (_, false, true) => 6,
            (_, true, true) => 7,
        };
        let mut w = [0u32; 10];
        w[1] = kind;
        if unordered {
            match kind {
                8 => w[4] = u32::MAX,
                3 | 5 => w[4] = self.title.slices(),
                7 => w[3] = self.title.slices(),
                _ => {}
            }
        } else {
            w[2] = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
            match kind {
                7 => w[5] = self.title.slices(),
                6 => {}
                3 | 5 => (w[5], w[7]) = (u32::MAX, self.title.slices()),
                _ => w[5] = u32::MAX,
            }
        }
        w
    }

    /// A shader (`unordered`: unordered access) view's words as the card takes them, and the part of the texture they name.
    pub(crate) fn view(&self, words: Option<&[u32; 10]>, unordered: bool) -> Option<([u32; 10], Part)> {
        if unordered && !self.written() {
            return None;
        }
        let mut w = words.copied().unwrap_or_else(|| self.whole(unordered));
        if !self.shows_as(w[1]) {
            return None;
        }
        let depth = if self.title.volume() { self.title.depth } else { self.title.slices() };
        let mut part = decode::part(&w, unordered, self.title.mips, depth, self.title.volume())?;
        if part.plane >= self.planes {
            return None;
        }
        // (The plane follows the format: a stencil view that names plane 0 is of plane 1.)
        let bytes = matches!(pc_format(w[0]), 60..=62);
        if self.planes == 2 && bytes {
            part.plane = 1;
        }
        w[0] = self.view_format(w[0], unordered, part.plane)?;
        if !self.depth() {
            return Some((w, part));
        }
        if unordered {
            // (What shaders write has one plane.)
            match w[1] {
                4 => w[3] = 0,
                5 => w[5] = 0,
                _ => {}
            }
        } else if matches!(w[0], 22 | 47) {
            part.plane = 1;
            match w[1] {
                4 => w[6] = 1,
                5 => w[8] = 1,
                _ => {}
            }
            if bytes {
                // The card shows a stencil in green, a view of plain bytes has it in red.
                let of = |n: u32| [1, 4, 4, 5, 4, 5, 6, 7][(w[2] >> (3 * n) & 7) as usize] << (3 * n);
                w[2] = w[2] & !0xfff | of(0) | of(1) | of(2) | of(3);
            }
        }
        Some((w, part))
    }

    /// The words of a target view (`depth`: a depth view) and the part they name.
    pub(crate) fn target_view(&self, words: Option<&[u32; 6]>, depth: bool) -> Option<([u32; 6], Part)> {
        if self.flags & if depth { DEPTH } else { TARGET } == 0 {
            return None;
        }
        let slices = self.title.slices();
        let multi = self.title.samples > 1;
        let mut w = words.copied().unwrap_or_else(|| {
            let mut w = [0u32; 6];
            if depth {
                w[1] = match (slices > 1, multi) {
                    (false, false) => 3,
                    (true, false) => 4,
                    (false, true) => 5,
                    (true, true) => 6,
                };
                match w[1] {
                    4 => w[5] = slices,
                    6 => w[4] = slices,
                    _ => {}
                }
            } else {
                w[1] = match (self.title.volume(), slices > 1, multi) {
                    (true, _, _) => 8,
                    (_, false, false) => 4,
                    (_, true, false) => 5,
                    (_, false, true) => 6,
                    (_, true, true) => 7,
                };
                match w[1] {
                    5 | 8 => w[4] = if w[1] == 8 { u32::MAX } else { slices },
                    7 => w[3] = slices,
                    _ => {}
                }
            }
            w
        });
        // (The dimensions of depth views are one behind.)
        if !self.shows_as(w[1] + u32::from(depth)) {
            return None;
        }
        let part = |mip: u32, first: u32, count: u32| -> Option<Part> {
            let count = if count == u32::MAX { slices.checked_sub(first)? } else { count };
            (mip < self.title.mips.max(1) && count > 0 && first < slices && count <= slices - first)
                .then_some(Part { first_mip: mip, mips: 1, first_slice: first, slices: count, plane: 0 })
        };
        let part = if depth {
            // (Word 2: the flags.)
            match w[1] {
                1 | 3 => part(w[3], 0, 1),
                2 | 4 => part(w[3], w[4], w[5]),
                5 => part(0, 0, 1),
                6 => part(0, w[3], w[4]),
                _ => None,
            }
        } else {
            match w[1] {
                2 | 4 | 8 => part(w[2], 0, 1),
                3 | 5 => part(w[2], w[3], w[4]),
                6 => part(0, 0, 1),
                7 => part(0, w[2], w[3]),
                _ => None,
            }
        }?;
        w[0] = if depth {
            DEPTH_FORMATS.iter().find(|&&(_, typeless)| typeless == self.format).map(|&(typed, _)| typed).unwrap_or(self.format)
        } else {
            self.view_format(w[0], false, 0)?
        };
        Some((w, part))
    }
}

/// What the card says of formats, asked once.
struct Cards {
    /// Of [`STAND_INS`]: whether the other one is needed.
    stand_in: [bool; 3],
    device: ID3D12Device10,
    /// `LARP_PC_TARGET_SPARE=0`: none (Tequila v1.1.0 `a9528118`).
    spares: Option<spare::Spares>,
}

/// Cache-line-padded shard of live textures keyed by engine object address.
/// Ported from Tequila v1.1.0 (`f939c947`, GPL-3.0-or-later); rollback: `LARP_PC_TEXTURES_SHARD=0`.
#[repr(align(64))]
struct LiveShard(RwLock<Map<usize, Arc<Tex>>>);

struct LiveTable {
    shards: Box<[LiveShard]>,
}

impl LiveTable {
    const SHARDS: usize = 32;

    fn new(sharded: bool) -> Self {
        let count = if sharded { Self::SHARDS } else { 1 };
        let shards = (0..count).map(|_| LiveShard(RwLock::new(Map::default()))).collect();
        Self { shards }
    }

    #[inline]
    fn shard(&self, object: usize) -> &RwLock<Map<usize, Arc<Tex>>> {
        let idx = (object.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 59) & (self.shards.len() - 1);
        &self.shards[idx].0
    }

    #[inline]
    fn read(&self, object: usize) -> std::sync::RwLockReadGuard<'_, Map<usize, Arc<Tex>>> {
        self.shard(object).read().unwrap_or_else(|e| e.into_inner())
    }

    #[inline]
    fn write(&self, object: usize) -> std::sync::RwLockWriteGuard<'_, Map<usize, Arc<Tex>>> {
        self.shard(object).write().unwrap_or_else(|e| e.into_inner())
    }
}

/// A texture that was given up: in which frame, and whether it was to go before that has passed, but somebody had it.
struct Gone {
    frame: u64,
    held: bool,
    tex: Arc<Tex>,
}

/// Takes the textures with these numbers out of every view when no list is begun that the card is not through with. An error: it did not come to
/// that, and nothing was done; so many lists were not sent, and so many the card had.
type Room = dyn Fn(&HashSet<u32>) -> Result<(), [usize; 2]> + Send + Sync;

/// `LARP_PC_LAZY_DEPTH_TWINS=0`: every depth texture the title says shaders write gets its twins with it.
/// `LARP_PC_IDLE_TEX_EVICT=0`: they stay as long as it does (Tequila, GPL-3.0-or-later).
#[derive(Clone, Copy)]
struct Thrift {
    lazy: bool,
    evict: bool,
}

/// See the module.
pub(crate) struct Textures {
    cards: Cards,
    by_object: LiveTable,
    /// Objects of textures the card writes, by the address of their memory: the last that was made there.
    targets: RwLock<Map<u64, usize>>,
    /// Objects of textures that are only copied into, by the address of their memory or their handle.
    copied: RwLock<Map<u64, usize>>,
    next: AtomicU32,
    /// Those with a place in the title's memory ([`Tex::in_place`]) that the frame's lists wrote so far.
    wrote: Mutex<Vec<Arc<Tex>>>,
    /// Those somebody asked for after a copy on the compute queue was left out: whether a frame ended since, and how many copies there were.
    late: Mutex<Vec<(Arc<Tex>, bool, u32)>>,
    /// Of how many the log heard ([`TOLD`]).
    told: AtomicU32,
    pub(crate) counts: Counts,
    /// The last few creations that failed, for the report.
    failed: Mutex<Vec<String>>,
    /// Released or made anew: lists in flight may still use them. The bytes of those that are not held, and with how many they do not wait for the
    /// frames.
    gone: Mutex<VecDeque<Gone>>,
    pub(super) waiting: AtomicU64,
    pub(super) enough: AtomicU64,
    room: OnceLock<Box<Room>>,
    /// The frame in which it did not come to that. (Held by whoever makes room.)
    in_vain: Mutex<Option<u64>>,
    frame: AtomicU64,
    /// Is told the objects of textures just made.
    born: OnceLock<Box<dyn Fn(usize) + Send + Sync>>,
    /// Is told the bytes of the title's memory that were shown for a texture ([`InPlace::show`]) when it is given up.
    left: OnceLock<Box<dyn Fn(u64, u64) + Send + Sync>>,
    thrift: Thrift,
    /// Is told the object of a depth texture whose twins came or went.
    turned: OnceLock<Box<dyn Fn(usize) + Send + Sync>>,
    /// Twins given back because nobody wrote them for long: in which frame, so lists in flight finish with their views.
    idle: Mutex<VecDeque<(u64, Arc<Twins>)>>,
}

#[derive(Default)]
pub(crate) struct Counts {
    pub(crate) made: AtomicU64,
    pub(crate) again: AtomicU64,
    pub(crate) failed: AtomicU64,
    pub(crate) released: AtomicU64,
    pub(crate) twins: AtomicU64,
    pub(crate) twins_again: AtomicU64,
    pub(crate) twins_went: AtomicU64,
    pub(crate) twins_went_bytes: AtomicU64,
    pub(crate) twins_refused: AtomicU64,
    /// Textures of the files' kind the game copied into.
    pub(crate) taken_over: AtomicU64,
    pub(crate) bytes: AtomicU64,
    /// Textures the title's processor reads in place; copies of rows for it, and their bytes.
    pub(crate) in_place: AtomicU64,
    pub(crate) rows: AtomicU64,
    pub(crate) row_bytes: AtomicU64,
    /// Copies put off to the next frame's end, because the card had memory of its own there.
    pub(crate) rows_later: AtomicU64,
    /// Copies left out, because nobody has the address, and their bytes.
    pub(crate) rows_left: AtomicU64,
    pub(crate) left_bytes: AtomicU64,
    /// The frame, and copies, bytes, copies left out and their bytes until then, when it was last told of them ([`Textures::line`]).
    said: Mutex<[u64; 5]>,
    /// Bytes given up so far.
    given_up: AtomicU64,
    /// Bytes made and given up until the frame before.
    before: [AtomicU64; 2],
}

/// Creates a committed default-heap texture with optional castable formats and clear value.
fn committed(
    device: &ID3D12Device10,
    desc: &D3D12_RESOURCE_DESC1,
    layout: D3D12_BARRIER_LAYOUT,
    casts: &[DXGI_FORMAT],
    clear: Option<&D3D12_CLEAR_VALUE>,
) -> windows::core::Result<Option<ID3D12Resource>> {
    let mut r: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation; the descriptions and the list live for the call.
    unsafe {
        device.CreateCommittedResource3(
            &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            D3D12_HEAP_FLAG_NONE,
            desc,
            layout,
            clear.map(|c| c as *const D3D12_CLEAR_VALUE),
            None,
            if casts.is_empty() { None } else { Some(casts) },
            &mut r,
        )?;
    }
    Ok(r)
}

/// A texture of the title's in a format and with flags of the card's.
fn description(title: &Shape, format: u32, flags: u32) -> D3D12_RESOURCE_DESC1 {
    D3D12_RESOURCE_DESC1 {
        Dimension: D3D12_RESOURCE_DIMENSION(title.dimension as i32),
        Width: title.width,
        Height: title.height,
        DepthOrArraySize: title.depth.max(1) as u16,
        MipLevels: title.mips as u16,
        Format: DXGI_FORMAT(format as i32),
        SampleDesc: DXGI_SAMPLE_DESC { Count: title.samples, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAGS(flags as i32),
        ..Default::default()
    }
}

impl Textures {
    pub(crate) fn new(device: &ID3D12Device) -> Result<Textures, String> {
        let stand_in = STAND_INS.map(|(f, _)| {
            let mut s = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: DXGI_FORMAT(f as i32), ..Default::default() };
            let both = D3D12_FORMAT_SUPPORT1_RENDER_TARGET.0 | D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0;
            // SAFETY: a plain query into our own structure.
            let r = unsafe { device.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT, (&raw mut s).cast(), size_of_val(&s) as u32) };
            r.is_err() || s.Support1.0 & both != both
        });
        let device: ID3D12Device10 = device.cast().map_err(err("the device is no ID3D12Device10"))?;
        let spares = if spare::Spares::wanted() { spare::Spares::new(&device) } else { None };
        Ok(Textures {
            cards: Cards { stand_in, device, spares },
            by_object: LiveTable::new(super::card::says("LARP_PC_TEXTURES_SHARD")),
            targets: RwLock::default(),
            copied: RwLock::default(),
            next: AtomicU32::new(1),
            wrote: Mutex::default(),
            late: Mutex::default(),
            told: AtomicU32::new(0),
            counts: Counts::default(),
            failed: Mutex::new(Vec::new()),
            gone: Mutex::new(VecDeque::new()),
            waiting: AtomicU64::new(0),
            enough: AtomicU64::new(WAITING),
            room: OnceLock::new(),
            in_vain: Mutex::default(),
            frame: AtomicU64::new(0),
            born: OnceLock::new(),
            left: OnceLock::new(),
            thrift: Thrift {
                lazy: super::card::says("LARP_PC_LAZY_DEPTH_TWINS"),
                evict: super::card::says("LARP_PC_IDLE_TEX_EVICT"),
            },
            turned: OnceLock::new(),
            idle: Mutex::default(),
        })
    }

    /// Who is told the object of each texture that is made, on the thread that needed it. (Once.)
    pub(crate) fn on_birth(&self, tell: Box<dyn Fn(usize) + Send + Sync>) {
        let _ = self.born.set(tell);
    }

    /// Who is told of memory that was shown for a texture and needs to be no longer. (Once.)
    pub(crate) fn on_leaving(&self, tell: Box<dyn Fn(u64, u64) + Send + Sync>) {
        let _ = self.left.set(tell);
    }

    /// Who is told when what shaders write in place of a depth texture comes or goes. (Once.)
    pub(crate) fn on_twins(&self, tell: Box<dyn Fn(usize) + Send + Sync>) {
        let _ = self.turned.set(tell);
    }

    /// Who makes room before many are made ([`Self::make_room`]). (Once.)
    pub(crate) fn on_want_of_room(&self, make: Box<Room>) {
        let _ = self.room.set(make);
    }

    /// The card's description of a title texture: format, castable formats, flags.
    fn plan(&self, t: &Shape) -> (u32, Vec<u32>, u32) {
        let mut flags = t.flags;
        let mut format = pc_format(t.format);
        if flags & DEPTH != 0 {
            // A PC depth texture is never written by shaders.
            flags &= !UNORDERED;
            if let Some(&(_, typeless)) = DEPTH_FORMATS.iter().find(|&&(typed, _)| typed == format) {
                format = typeless;
            }
            return (format, Vec::new(), flags);
        }
        if flags & (TARGET | UNORDERED) != 0
            && let Some(i) = STAND_INS.iter().position(|&(f, _)| f == format)
            && self.cards.stand_in[i]
        {
            format = STAND_INS[i].1;
        }
        // (An sRGB texture shaders write is made in its plain twin: the views say which is meant.)
        if flags & UNORDERED != 0 && let Some(&(_, plain)) = SRGB.iter().find(|&&(s, _)| s == format) {
            format = plain;
        }
        let mut casts: Vec<u32> = if typeless(format) { Vec::new() } else { members(format).filter(|&m| m != format).collect() };
        if flags & UNORDERED != 0 {
            casts.extend(CASTS.iter().filter(|c| c.0 == format).map(|c| c.1));
        }
        (format, casts, flags)
    }

    fn create(&self, title: &Shape, format: u32, flags: u32, casts: &[u32]) -> windows::core::Result<Option<ID3D12Resource>> {
        let list: Vec<DXGI_FORMAT> = casts.iter().map(|&f| DXGI_FORMAT(f as i32)).collect();
        let desc = description(title, format, flags);
        committed(&self.cards.device, &desc, D3D12_BARRIER_LAYOUT_COMMON, &list, None)
    }

    fn size(&self, title: &Shape, format: u32, flags: u32) -> u64 {
        let desc = description(title, format, flags);
        // SAFETY: a plain query of a live texture's description.
        unsafe { self.cards.device.GetResourceAllocationInfo2(0, 1, &desc, None) }.SizeInBytes
    }

    fn name<'a>(&self, t: &Tex, all: impl Iterator<Item = &'a ID3D12Resource>) {
        if super::crash::watched() {
            let name = HSTRING::from(format!("picture {}, {}x{}x{} format {}", t.id, t.title.width, t.title.height, t.title.depth, t.format));
            for r in all {
                // SAFETY: a texture just made; the name is copied.
                let _ = unsafe { r.SetName(&name) };
            }
        }
    }

    /// What shaders write in place of the `planes` planes of a depth texture that was made in the typeless `format`.
    fn make_twins(&self, title: &Shape, format: u32, planes: u32) -> Result<Twins, String> {
        let mut twins = Twins { planes: [None, None], bytes: 0 };
        for (plane, twin) in twins.planes.iter_mut().enumerate().take(planes as usize) {
            let format = family(twin_format(format, plane as u32));
            let made = self
                .create(title, format, UNORDERED, &[])
                .map_err(|e| e.to_string())
                .and_then(|r| r.ok_or_else(|| "nothing came back".into()))
                .map_err(|e| format!("{title:?}, the one shaders write: {e}"))?;
            *twin = Some(made);
            twins.bytes += self.size(title, format, UNORDERED);
        }
        Ok(twins)
    }

    /// Makes a texture for a description.
    pub(crate) fn make(&self, title: Shape) -> Result<Tex, String> {
        let (format, mut casts, flags) = self.plan(&title);
        let list: Vec<DXGI_FORMAT> = casts.iter().map(|&f| DXGI_FORMAT(f as i32)).collect();
        let original = description(&title, format, flags);
        let spares = self.cards.spares.as_ref().filter(|_| flags & (TARGET | DEPTH | UNORDERED) != 0);
        let spares = spares.map(|s| (s, spare::Recipe::new(original, D3D12_BARRIER_LAYOUT_COMMON, Cow::Owned(list), None)));
        let mut used = format;
        let mut prepared_bytes = None;
        let mut made = match spares.as_ref().and_then(|(s, r)| s.take(r)) {
            Some((resource, bytes)) => {
                prepared_bytes = Some(bytes);
                Ok(Some(resource))
            }
            None => self.create(&title, format, flags, &casts),
        };
        let as_asked = matches!(made, Ok(Some(_)));
        if !as_asked && !casts.is_empty() {
            // Typeless shows as all of its family; only what other families read is lost.
            casts.clear();
            used = family(format);
            made = self.create(&title, used, flags, &[]);
        }
        let resource = match made {
            Ok(Some(r)) => r,
            Ok(None) => return Err(format!("{title:?}: nothing came back")),
            Err(e) => return Err(format!("{title:?} as format {used}: {e}")),
        };
        let own_bytes = prepared_bytes.unwrap_or_else(|| self.size(&title, used, flags));
        // (What the engine makes while it starts is one of a kind, or all of the kind at once.)
        if let Some((spares, recipe)) = spares.filter(|_| as_asked && self.frame.load(Relaxed) >= 60) {
            spares.ask(recipe, own_bytes);
        }
        let mut all = own_bytes;
        let planes = if matches!(used, 19 | 44) { 2 } else { 1 };
        // (24-bit depth is copied to and from nothing else; the console has none.)
        let beside = if title.flags & (DEPTH | UNORDERED) == DEPTH | UNORDERED && matches!(used, 19 | 39 | 53) && title.samples == 1 {
            let mut b = Beside::default();
            if !self.thrift.lazy {
                let twins = Arc::new(self.make_twins(&title, used, planes)?);
                all += twins.bytes;
                *b.twins.get_mut().unwrap_or_else(|e| e.into_inner()) = Some(twins);
                b.ready.store(true, Relaxed);
                b.used.store(self.frame.load(Relaxed), Relaxed);
                self.counts.twins.fetch_add(1, Relaxed);
            }
            Some(Box::new(b))
        } else {
            None
        };
        // (All levels: the title may leave their number to the API.)
        // SAFETY: as above.
        let mips = unsafe { resource.GetDesc() }.MipLevels.into();
        self.counts.bytes.fetch_add(all, Relaxed);
        let id = self.next.fetch_add(1, Relaxed);
        super::listing::made(id, title.width, title.height, format);
        let tex = Tex {
            resource,
            id,
            title: Shape { mips, ..title },
            format: used,
            casts,
            flags,
            planes,
            beside,
            own_bytes,
            in_place: None,
            laid: 0,
            let_go: AtomicBool::new(false),
        };
        self.name(&tex, std::iter::once(&tex.resource));
        if let Some(twins) = tex.twins() {
            self.name(&tex, twins.all());
        }
        Ok(tex)
    }

    /// Shaders are to write `t`, the texture of `object`, from here on: what they write in place of a depth texture is made now if it is not there, and
    /// the views of it are written, before anybody says a word about it to the card. `false`: they cannot write it.
    #[inline]
    pub(crate) fn to_write(&self, object: usize, t: &Arc<Tex>) -> bool {
        let Some(b) = &t.beside else { return t.flags & UNORDERED != 0 };
        // (In this order: [`Self::evict`] looks at the two the other way round, so one of us sees the other.)
        b.used.store(self.frame.load(Relaxed), SeqCst);
        b.ready.load(SeqCst) || self.twin(object, t, b)
    }

    #[cold]
    fn twin(&self, object: usize, t: &Arc<Tex>, b: &Beside) -> bool {
        // (Whoever comes second waits until the views are written: its work may go by them.)
        let _making = b.making.lock().unwrap_or_else(|e| e.into_inner());
        if b.ready.load(SeqCst) {
            return true;
        }
        let refused = b.refused.load(Relaxed);
        if refused != 0 && self.frame.load(Relaxed) + 1 < refused + REFUSED {
            return false;
        }
        let twins = match self.make_twins(&t.title, t.format, t.planes) {
            Ok(twins) => Arc::new(twins),
            Err(why) => {
                b.refused.store(self.frame.load(Relaxed) + 1, Relaxed);
                self.counts.twins_refused.fetch_add(1, Relaxed);
                self.failure(why);
                return false;
            }
        };
        self.name(t, twins.all());
        self.counts.bytes.fetch_add(twins.bytes, Relaxed);
        {
            let all = self.by_object.write(object);
            if all.get(&object).is_none_or(|l| l.id != t.id) {
                // (The engine gave the texture up meanwhile. Nobody has seen these.)
                self.counts.given_up.fetch_add(twins.bytes, Relaxed);
                return false;
            }
            *b.twins.write().unwrap_or_else(|e| e.into_inner()) = Some(twins);
        }
        b.refused.store(0, Relaxed);
        self.counts.twins.fetch_add(1, Relaxed);
        self.counts.twins_again.fetch_add((b.went.load(Relaxed) != 0).into(), Relaxed);
        if let Some(tell) = self.turned.get() {
            tell(object);
        }
        b.ready.store(true, SeqCst);
        true
    }

    /// The twins of `t`, the texture of `object`, go, if nobody wrote them for long and nobody holds them. The bytes that were given back.
    fn evict(&self, object: usize, t: &Arc<Tex>) -> Option<u64> {
        let b = t.beside.as_ref()?;
        let _making = b.making.try_lock().ok()?;
        let now = self.frame.load(Relaxed);
        let twins = {
            let all = self.by_object.write(object);
            all.get(&object).filter(|l| l.id == t.id)?;
            let mut twins = b.twins.write().unwrap_or_else(|e| e.into_inner());
            // (A recorder that named them in a barrier holds them, and gets no others before it is through.)
            twins.as_ref().filter(|t| Arc::strong_count(t) == 1)?;
            b.ready.store(false, SeqCst);
            if !b.is_idle(now) {
                b.ready.store(true, SeqCst);
                return None;
            }
            twins.take()?
        };
        if let Some(tell) = self.turned.get() {
            tell(object);
        }
        b.went.fetch_add(1, Relaxed);
        let bytes = twins.bytes;
        let c = &self.counts;
        c.twins_went.fetch_add(1, Relaxed);
        c.twins_went_bytes.fetch_add(bytes, Relaxed);
        c.given_up.fetch_add(bytes, Relaxed);
        self.idle.lock().unwrap_or_else(|e| e.into_inner()).push_back((now, twins));
        Some(bytes)
    }

    /// Under VRAM pressure, retire idle depth twins (oldest unused first, capped per sweep).
    fn trim(&self, now: u64, tight: bool) {
        if !self.thrift.evict || !tight || !now.is_multiple_of(LOOKS) {
            return;
        }
        let mut idle: Vec<(u64, usize, Arc<Tex>)> = Vec::new();
        for shard in &self.by_object.shards {
            let all = shard.0.read().unwrap_or_else(|e| e.into_inner());
            for (&object, t) in all.iter() {
                if let Some(b) = t.beside.as_ref().filter(|b| b.ready.load(Relaxed) && b.is_idle(now)) {
                    idle.push((b.used.load(Relaxed), object, t.clone()));
                }
            }
        }
        idle.sort_unstable_by_key(|&(used, object, _)| (used, object));
        let (mut count, mut bytes) = (0, 0);
        for (_, object, t) in idle {
            if bytes >= AT_ONCE {
                break;
            }
            if let Some(went) = self.evict(object, &t) {
                (count, bytes) = (count + 1, bytes + went);
            }
        }
        if count != 0 {
            tracing::info!(
                "PC renderer: the card's memory is short: what shaders write in place of {count} depth textures goes, {} MiB nobody wrote for long",
                bytes >> 20
            );
        }
    }

    fn failure(&self, why: String) {
        let mut f = self.failed.lock().unwrap_or_else(|e| e.into_inner());
        if f.len() < 16 && !f.contains(&why) {
            tracing::warn!(why, "PC renderer: a texture could not be made");
            f.push(why);
        }
    }

    /// Twins for a texture no object has (test helper).
    #[cfg(test)]
    pub(crate) fn give_twins(&self, t: &Tex) {
        if let Some(b) = &t.beside && b.twins().is_none() {
            *b.twins.write().unwrap() = Some(Arc::new(self.make_twins(&t.title, t.format, t.planes).unwrap()));
            b.ready.store(true, SeqCst);
        }
    }

    /// Whether the title's processor reads the texture in place, and where: the title lays those out in plain rows (which begin on 256 bytes, as a
    /// copy's into a buffer do), and nothing else that the card writes.
    fn in_place(&self, t: &Tex, object: usize, words: &[u32; 14]) -> Option<InPlace> {
        /// `D3D12_TEXTURE_LAYOUT_ROW_MAJOR`, and the console's own word for it.
        const PLAIN: [u32; 2] = [1, 0x100];
        let simple = t.title.mips == 1 && t.title.depth <= 1 && t.title.samples == 1 && !t.depth() && family(t.format) == family(pc_format(t.title.format));
        if !PLAIN.contains(&words[11]) || !simple {
            return None;
        }
        let Some(What::Texture { address, .. }) = resources::what(object) else { return None };
        if address == 0 || super::files::is_handle(address) || super::files::word(address).is_none() {
            return None;
        }
        let (mut at, mut rows) = (D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(), 0);
        // SAFETY: plain questions about a live texture.
        unsafe { self.cards.device.GetCopyableFootprints(&t.resource.GetDesc(), 0, 1, 0, Some(&mut at), Some(&mut rows), None, None) };
        let bytes = u64::from(at.Footprint.RowPitch) * u64::from(rows);
        Some(InPlace {
            rows: Rows { address, bytes, footprint: at.Footprint },
            name: Name::of(object),
            copies: AtomicU32::new(0),
            left: AtomicU32::new(0),
            of_compute: AtomicU32::new(0),
            owed: AtomicU8::new(0),
            stage: AtomicU8::new(InPlace::NOT_YET),
            waited: AtomicU8::new(0),
        })
    }

    /// The texture of the title's object at `object`, if something was done with it already. (One of another object that had the address
    /// before goes.)
    pub(crate) fn fitting(&self, object: usize, words: &[u32; 14]) -> Option<Arc<Tex>> {
        let t = self.get(object)?;
        if t.fits(&Shape::of(words)) {
            return Some(t);
        }
        self.counts.again.fetch_add(1, Relaxed);
        self.released(object, t.id);
        None
    }

    /// The same for whoever draws, computes or copies into it: made now if it is not there.
    ///
    /// It is made outside the lock: that takes 0.05 to 0.5 ms, and every draw of every other list looks textures up meanwhile. When two lists want
    /// the same one at the same time, the one that is there first stays.
    pub(crate) fn of(&self, object: usize, words: &[u32; 14]) -> Option<Arc<Tex>> {
        let shape = Shape::of(words);
        let there = |all: &Map<usize, Arc<Tex>>| all.get(&object).filter(|t| t.fits(&shape)).cloned();
        let known = there(&self.by_object.read(object));
        if known.is_some() {
            return known;
        }
        match self.make(shape) {
            Ok(mut t) => {
                (t.laid, t.in_place) = (words[11], self.in_place(&t, object, words));
                let t = Arc::new(t);
                #[cfg(test)]
                tests::MEANWHILE.take().into_iter().for_each(|f| f());
                let before = {
                    let mut all = self.by_object.write(object);
                    if let Some(first) = there(&all) {
                        // (Nobody has seen this one.)
                        self.counts.given_up.fetch_add(t.bytes(), Relaxed);
                        return Some(first);
                    }
                    all.insert(object, t.clone())
                };
                self.counts.made.fetch_add(1, Relaxed);
                self.counts.in_place.fetch_add(t.in_place.is_some().into(), Relaxed);
                if let Some(before) = before {
                    self.counts.again.fetch_add(1, Relaxed);
                    self.retire(before);
                }
                if let Some(tell) = self.born.get() {
                    tell(object);
                }
                Some(t)
            }
            Err(why) => {
                self.counts.failed.fetch_add(1, Relaxed);
                self.failure(why);
                None
            }
        }
    }

    /// The engine made an object for a texture the card writes, whose memory begins at `address`.
    pub(crate) fn made_at(&self, address: u64, object: usize) {
        if address != 0 {
            self.targets.write().unwrap_or_else(|e| e.into_inner()).insert(address, object);
        }
    }
    /// The last one it made there, for a view that names it by the address.
    pub(crate) fn target_at(&self, address: u64) -> Option<usize> {
        self.targets.read().unwrap_or_else(|e| e.into_inner()).get(&address).copied()
    }

    /// The engine gave up an object, whose memory is at `address`: its texture goes when the last list and view that hold it are done, and no view
    /// finds it by the address.
    pub(crate) fn let_go(&self, object: usize, address: u64) {
        for book in [&self.targets, &self.copied] {
            // (Most stand in neither.)
            let its = |all: &Map<u64, usize>| all.get(&address) == Some(&object);
            if its(&book.read().unwrap_or_else(|e| e.into_inner())) {
                let mut all = book.write().unwrap_or_else(|e| e.into_inner());
                if its(&all) {
                    all.remove(&address);
                }
            }
        }
        if let Some(id) = self.get(object).map(|t| t.id) {
            self.released(object, id);
        }
    }

    /// Texture `id` is an object's no longer: it goes as said above. (The object may have another by now.)
    fn released(&self, object: usize, id: u32) {
        let mut all = self.by_object.write(object);
        if all.get(&object).is_some_and(|t| t.id == id)
            && let Some(t) = all.remove(&object)
        {
            drop(all);
            self.counts.released.fetch_add(1, Relaxed);
            self.retire(t);
        }
    }

    /// A list wrote these, which the title's processor reads in place.
    pub(crate) fn wrote(&self, these: Vec<Arc<Tex>>) {
        if !these.is_empty() {
            let mut all = self.wrote.lock().unwrap_or_else(|e| e.into_inner());
            for t in these {
                // (The last that was written goes last: two may lie in the same memory.)
                all.retain(|o| o.id != t.id);
                all.push(t);
            }
        }
    }

    pub(crate) fn has_written(&self) -> bool {
        !self.wrote.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }

    /// All of those since the last time it was asked.
    pub(crate) fn written(&self) -> Vec<Arc<Tex>> {
        std::mem::take(&mut *self.wrote.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The rows of one of them are on their way to the title's memory, in a list for `queue`.
    pub(super) fn brought(&self, t: &Tex, queue: u8) {
        let Some(p) = &t.in_place else { return };
        if queue == COMPUTE {
            p.of_compute.fetch_add(1, Relaxed);
        }
        if p.copies.fetch_add(1, Relaxed) == 0 {
            self.tell(t, "the first copy", p);
        }
    }

    /// One that `queue` wrote stays where it is, because nobody has the address of the title's memory for it.
    pub(super) fn left_out(&self, t: &Arc<Tex>, queue: u8) {
        let Some(p) = &t.in_place else { return };
        // (If somebody asks at this moment, either he finds this or it is found below that he did.)
        p.owed.store(queue, SeqCst);
        if p.asked() {
            return self.owed(t, p);
        }
        self.counts.rows_left.fetch_add(1, Relaxed);
        self.counts.left_bytes.fetch_add(p.rows.bytes, Relaxed);
        if p.left.fetch_add(1, Relaxed) == 0 {
            self.tell(t, "left out from now on", p);
        }
    }

    /// The title has the address of the texture at `object` from now on ([`Way`]). What was left out before goes there at the next frame's end.
    pub(crate) fn asked(&self, object: usize) {
        if let Some(t) = self.get(object)
            && let Some(p) = &t.in_place
        {
            if p.left.load(Relaxed) != 0 {
                self.tell(&t, "copied again", p);
            }
            self.owed(&t, p);
        }
    }

    fn owed(&self, t: &Arc<Tex>, p: &InPlace) {
        match p.owed.swap(0, SeqCst) {
            0 => {}
            // (A list of that queue may write it at the frame's end, and the copy is on the other one: see `Recorder::put_in_place`.)
            COMPUTE => self.late.lock().unwrap_or_else(|e| e.into_inner()).push((t.clone(), false, p.of_compute.load(Relaxed))),
            _ => self.wrote(vec![t.clone()]),
        }
    }

    /// The frame's end: which of those that were written since the last one are copied now. The others are left out.
    pub(crate) fn choose(&self) {
        let mut due = Vec::new();
        self.late.lock().unwrap_or_else(|e| e.into_inner()).retain_mut(|(t, ended, of_compute)| {
            // (One that the compute queue wrote again since, with a list that knew of it, is there; one that was given up is nobody's. A copy on the
            // graphics queue says nothing: it may have come before what the compute queue wrote.)
            let still = t.in_place.as_ref().is_some_and(|p| !p.given_up() && p.of_compute.load(Relaxed) == *of_compute);
            if still && *ended {
                due.push(t.clone());
            }
            still && !std::mem::replace(ended, true)
        });
        self.wrote(due);
        let mut left = Vec::new();
        self.wrote.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| {
            let wanted = t.in_place.as_ref().is_some_and(InPlace::wanted);
            if !wanted {
                left.push(t.clone());
            }
            wanted
        });
        left.iter().for_each(|t| self.left_out(t, GRAPHICS));
    }

    fn tell(&self, t: &Tex, what: &str, p: &InPlace) {
        if self.told.fetch_add(1, Relaxed) < TOLD {
            tracing::info!(
                "PC renderer: rows for the title's processor: {what} of tex{} {}x{} format {}, {} KiB at {:#x} ({} copied, {} left out): {}",
                t.id, t.title.width, t.title.height, t.title.format, p.rows.bytes >> 10, p.rows.address, p.copies.load(Relaxed), p.left.load(Relaxed), p.way()
            );
        }
    }

    fn retire(&self, t: Arc<Tex>) {
        t.let_go.store(true, Relaxed);
        if let Some(p) = &t.in_place {
            // (Nobody reads it there any more, and by the frame's end the memory may be somebody else's.)
            self.wrote.lock().unwrap_or_else(|e| e.into_inner()).retain(|o| o.id != t.id);
            if p.give_up()
                && let Some(tell) = self.left.get()
            {
                tell(p.rows.address, p.rows.bytes);
            }
        }
        // (It is out of the books: its twins neither come nor go any more.)
        let bytes = t.bytes();
        self.counts.given_up.fetch_add(bytes, Relaxed);
        self.waiting.fetch_add(bytes, Relaxed);
        let mut gone = self.gone.lock().unwrap_or_else(|e| e.into_inner());
        gone.push_back(Gone { frame: self.frame.load(Relaxed), held: false, tex: t });
    }

    /// How many bytes were given up and are not gone yet.
    pub(crate) fn given_up(&self) -> u64 {
        self.gone.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|g| g.tex.bytes()).sum()
    }

    /// The engine is about to make a texture the card writes. If much was given up and waits for its frames to pass, that goes first: when a setting
    /// wants other pictures it gives up 2 GB and makes as much in one frame, more than a card has beside the rest; and whoever goes through such a
    /// setting's values in a menu would have one set more with each of them, until there is no memory at all.
    ///
    /// The engine puts the new ones into the memory of the old, so at this moment nobody uses them any more, neither the card nor who records for it.
    /// (Later, when lists are begun again, there is no such moment: they may look at places that still show an old one.)
    pub(crate) fn make_room(&self) {
        let much = || self.waiting.load(Relaxed) >= self.enough.load(Relaxed);
        if !much() {
            return;
        }
        let Some(room) = self.room.get() else { return };
        let mut in_vain = self.in_vain.lock().unwrap_or_else(|e| e.into_inner());
        let frame = Some(self.frame.load(Relaxed));
        // (Another thread may have made room meanwhile, or waited in vain.)
        if !much() || *in_vain == frame {
            return;
        }
        let these: HashSet<u32> = self.gone.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|g| g.tex.id).collect();
        let began = Instant::now();
        let still = room(&these);
        let after = began.elapsed().as_secs_f32() * 1e3;
        if let Err([unsent, sent]) = still {
            *in_vain = frame;
            tracing::warn!(
                "PC renderer: pictures anew: {} given up wait for their frames: {unsent} lists were not sent, the card had {sent}, after {after:.1} ms",
                these.len()
            );
            return;
        }
        let (mut went, mut held) = (Vec::new(), 0);
        {
            let mut gone = self.gone.lock().unwrap_or_else(|e| e.into_inner());
            for mut g in std::mem::take(&mut *gone) {
                // Who still has one may begin a list with it: that waits as before. (Nobody comes to have one any more.)
                if these.contains(&g.tex.id) && !g.held {
                    let b = g.tex.bytes();
                    self.waiting.fetch_sub(b, Relaxed);
                    g.held = Arc::strong_count(&g.tex) > 1;
                    held += if g.held { b } else { 0 };
                }
                if these.contains(&g.tex.id) && Arc::strong_count(&g.tex) == 1 { went.push(g.tex) } else { gone.push_back(g) }
            }
        }
        let (count, bytes) = (went.len(), went.iter().map(|t| t.bytes()).sum::<u64>());
        if let Some(spares) = &self.cards.spares {
            spares.release();
        }
        // (Released outside the lock. Nothing shows them: whoever made room saw to that.)
        drop(went);
        drop(left(|id| these.contains(&id)));
        tracing::info!(
            "PC renderer: pictures anew: {count} given up went before others are made, {} MiB (and {} are held), after {after:.1} + {:.1} ms",
            bytes >> 20,
            held >> 20,
            began.elapsed().as_secs_f32() * 1e3 - after
        );
    }

    /// The texture of an object, if it has one.
    #[inline]
    pub(crate) fn get(&self, object: usize) -> Option<Arc<Tex>> {
        self.by_object.read(object).get(&object).cloned()
    }

    /// A texture in memory at `address` is ours because something is copied into it.
    pub(crate) fn copied(&self, address: u64, object: usize) {
        if address != 0 {
            self.copied.write().unwrap_or_else(|e| e.into_inner()).insert(address, object);
        }
    }
    /// Its object, for a view that names it by the address.
    pub(crate) fn copied_at(&self, address: u64) -> Option<usize> {
        let object = *self.copied.read().unwrap_or_else(|e| e.into_inner()).get(&address)?;
        self.get(object).map(|_| object)
    }

    /// A frame ended: what was released [`kept`] frames ago is used by no list.
    pub(crate) fn frame(&self) {
        let now = self.frame.fetch_add(1, Relaxed) + 1;
        let mut done = Vec::new();
        {
            let mut gone = self.gone.lock().unwrap_or_else(|e| e.into_inner());
            while gone.front().is_some_and(|g| g.frame + kept() <= now) {
                done.extend(gone.pop_front());
            }
        }
        let mut idle = Vec::new();
        {
            let mut all = self.idle.lock().unwrap_or_else(|e| e.into_inner());
            while all.front().is_some_and(|(frame, _)| frame + kept() <= now) {
                if let Some((_, twins)) = all.pop_front() {
                    idle.push(twins);
                }
            }
        }
        for Gone { frame, tex, .. } in &done {
            super::crash::goes(tex.id, tex.bytes(), || {
                format!(
                    "{}x{}x{} format {}, given up in frame {frame}, {} others keep it",
                    tex.title.width, tex.title.height, tex.title.depth, tex.format, Arc::strong_count(tex) - 1
                )
            });
        }
        self.waiting.fetch_sub(done.iter().filter(|g| !g.held).map(|g| g.tex.bytes()).sum(), Relaxed);
        let freed: u64 = done.iter().map(|g| g.tex.bytes()).sum::<u64>() + idle.iter().map(|t| t.bytes).sum::<u64>();
        self.tell_of_many(freed);
        // (Freed outside the lock.)
        drop(done);
        drop(idle);
        self.trim(now, super::card::short() || super::card::governor::tight());
    }

    /// The log hears of a frame in which the game made its pictures anew (after some of its settings changed): both the old and the new ones take
    /// memory of the card for a while.
    fn tell_of_many(&self, freed: u64) {
        let c = &self.counts;
        let [made, given_up] = [&c.bytes, &c.given_up].map(|n| n.load(Relaxed));
        let [made, given_up] = [made - c.before[0].swap(made, Relaxed), given_up - c.before[1].swap(given_up, Relaxed)].map(|n| n >> 20);
        let freed = freed >> 20;
        if made.max(given_up).max(freed) >= MANY {
            let memory = super::card::memory().map(super::card::memory_line).unwrap_or_default();
            tracing::info!("PC renderer: pictures anew in frame {}: {made} MiB made, {given_up} given up, {freed} freed; {memory}", self.frame.load(Relaxed));
        }
    }

    /// Every texture there is, for the debug view.
    pub(crate) fn all(&self) -> Vec<(usize, Arc<Tex>)> {
        let mut out = Vec::new();
        for shard in &self.by_object.shards {
            let all = shard.0.read().unwrap_or_else(|e| e.into_inner());
            out.extend(all.iter().map(|(&o, t)| (o, t.clone())));
        }
        out
    }

    /// The one with this number.
    pub(super) fn numbered(&self, id: u32) -> Option<Arc<Tex>> {
        for shard in &self.by_object.shards {
            let all = shard.0.read().unwrap_or_else(|e| e.into_inner());
            if let Some(found) = all.values().find(|t| t.id == id) {
                return Some(found.clone());
            }
        }
        None
    }

    pub(crate) fn line(&self) -> String {
        let c = &self.counts;
        let now = [self.frame.load(Relaxed), c.rows.load(Relaxed), c.row_bytes.load(Relaxed), c.rows_left.load(Relaxed), c.left_bytes.load(Relaxed)];
        let before = std::mem::replace(&mut *c.said.lock().unwrap_or_else(|e| e.into_inner()), now);
        let since: [f64; 5] = std::array::from_fn(|i| now[i].saturating_sub(before[i]) as f64);
        let a_frame = |i: usize| since[i] / since[0].max(1.0);
        const MIB: f64 = (1 << 20) as f64;
        let (mut there, mut bytes) = (0usize, 0u64);
        for shard in &self.by_object.shards {
            let all = shard.0.read().unwrap_or_else(|e| e.into_inner());
            for t in all.values() {
                there += 1;
                bytes += t.bytes();
            }
        }
        let spares_line = self.cards.spares.as_ref().map(spare::Spares::line).unwrap_or_default();
        format!(
            "textures: {there} there with {} MiB; {} made ({} at a used address, {} released, {} failed, {} depth ones with another for shaders to write [{} evicted ({} MiB), {} rebuilt, {} refused], {} in place of a file's), {} MiB asked for in all{spares_line}; {} the title's processor \
             may read, for which {} copies carried {} MiB ({} put off by a frame, {} with {} MiB left out as nobody has the address; in each of the last {} frames {:.1} with {:.2} MiB, and {:.1} \
             with {:.2} MiB left out)",
            bytes >> 20,
            c.made.load(Relaxed),
            c.again.load(Relaxed),
            c.released.load(Relaxed),
            c.failed.load(Relaxed),
            c.twins.load(Relaxed),
            c.twins_went.load(Relaxed),
            c.twins_went_bytes.load(Relaxed) >> 20,
            c.twins_again.load(Relaxed),
            c.twins_refused.load(Relaxed),
            c.taken_over.load(Relaxed),
            c.bytes.load(Relaxed) >> 20,
            c.in_place.load(Relaxed),
            c.rows.load(Relaxed),
            c.row_bytes.load(Relaxed) >> 20,
            c.rows_later.load(Relaxed),
            now[3],
            now[4] >> 20,
            since[0],
            a_frame(1),
            a_frame(2) / MIB,
            a_frame(3),
            a_frame(4) / MIB
        )
    }
}

/// A view description from its words.
pub(crate) fn as_desc<T, const N: usize>(words: &[u32; N]) -> T {
    assert!(size_of::<T>() <= size_of::<[u32; N]>());
    // SAFETY: the D3D12 view descriptions are plain words in this order (`decode`'s test holds the layout to it).
    unsafe { words.as_ptr().cast::<T>().read_unaligned() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::testgpu::Gpu;

    thread_local! {
        /// What another thread does while a texture is made and not known yet ([`Textures::of`]).
        pub(super) static MEANWHILE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    }

    fn words(dimension: u32, width: u32, height: u32, depth: u32, mips: u32, format: u32, samples: u32, flags: u32) -> [u32; 14] {
        [dimension, 0, 0, 0, width, 0, height, depth | mips << 16, format, samples, 0, 0, flags, 0]
    }

    #[test]
    fn a_description_reads_as_the_api_lays_it_out() {
        let d = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D,
            Alignment: 65536,
            Width: 64,
            Height: 32,
            DepthOrArraySize: 16,
            MipLevels: 3,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        };
        // SAFETY: 56 bytes of plain data.
        let w: [u32; 14] = unsafe { std::mem::transmute(d) };
        let s = Shape::of(&w);
        assert_eq!((s.dimension, s.width, s.height, s.depth, s.mips, s.format, s.samples, s.flags), (4, 64, 32, 16, 3, 10, 1, 4));
        assert!(s.volume() && s.slices() == 1 && s.drawn());
    }

    /// Under VRAM pressure, depth twins retire after `FIRST_IDLE` on their first stay, then back off exponentially.
    #[test]
    fn beside_retires_sooner_on_first_idle_then_backs_off() {
        let b = Beside::default();
        b.used.store(100, SeqCst);
        assert!(!b.is_idle(100 + FIRST_IDLE - 1));
        assert!(b.is_idle(100 + FIRST_IDLE));
        b.went.store(1, Relaxed);
        assert!(!b.is_idle(100 + (IDLE << 1) - 1));
        assert!(b.is_idle(100 + (IDLE << 1)));
        b.went.store(10, Relaxed);
        assert!(!b.is_idle(100 + (IDLE << DOUBLED) - 1));
        assert!(b.is_idle(100 + (IDLE << DOUBLED)));
    }

    /// Lazy depth twins are created on first write, retired when idle under pressure, and recreated if written again.
    #[test]
    fn idle_twins_go_when_memory_is_short_and_come_again() {
        let Some(gpu) = Gpu::get() else { return };
        let mut all = Textures::new(&gpu.device).expect("textures");
        all.thrift = Thrift { lazy: true, evict: true };
        let turned = Arc::new(Mutex::new(Vec::new()));
        let told = turned.clone();
        all.on_twins(Box::new(move |object| told.lock().unwrap().push(object)));
        let shape = words(3, 128, 128, 1, 1, 20, 1, DEPTH | UNORDERED);
        let t = all.of(0x5000, &shape).unwrap();
        let own = t.bytes();
        assert!(t.has_beside() && t.twins().is_none() && all.counts.twins.load(Relaxed) == 0);
        // First write allocates the twins and notifies views.
        assert!(all.to_write(0x5000, &t));
        assert!(t.twins().is_some() && t.bytes() > own);
        assert_eq!(std::mem::take(&mut *turned.lock().unwrap()), [0x5000]);
        // Not yet idle before FIRST_IDLE frames, and not trimmed when pressure is off.
        all.frame.store(FIRST_IDLE - 60, Relaxed);
        all.trim(FIRST_IDLE - 60, true);
        assert!(t.twins().is_some());
        all.frame.store(FIRST_IDLE, Relaxed);
        all.trim(FIRST_IDLE, false);
        assert!(t.twins().is_some());
        // Under pressure at FIRST_IDLE, twins are evicted and views notified.
        all.trim(FIRST_IDLE, true);
        assert!(t.twins().is_none() && t.bytes() == own);
        assert_eq!(std::mem::take(&mut *turned.lock().unwrap()), [0x5000]);
        assert_eq!(all.counts.twins_went.load(Relaxed), 1);
        // Re-writing recreates them with backed-off idle window.
        assert!(all.to_write(0x5000, &t));
        assert!(t.twins().is_some() && all.counts.twins_again.load(Relaxed) == 1);
        all.frame.store(FIRST_IDLE + FIRST_IDLE, Relaxed);
        all.trim(FIRST_IDLE + FIRST_IDLE, true);
        assert!(t.twins().is_some());
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }

    /// While one thread makes a texture others find theirs, and the same one if they want it: the first in stays.
    #[test]
    fn nobody_waits_while_a_texture_is_made() {
        let Some(gpu) = Gpu::get() else { return };
        let all = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let born = Arc::new(Mutex::new(Vec::new()));
        let told = born.clone();
        all.on_birth(Box::new(move |object| told.lock().unwrap().push(object)));
        let shape = words(3, 64, 64, 1, 1, 10, 1, TARGET);
        let other = all.of(0x1000, &shape).unwrap();
        // (A lock held here would stop this thread for good.)
        let (find, seen) = (all.clone(), Arc::new(Mutex::new(None)));
        let first = seen.clone();
        MEANWHILE.set(Some(Box::new(move || {
            assert_eq!(find.get(0x1000).map(|t| t.id), Some(other.id));
            assert!(find.get(0x2000).is_none());
            *first.lock().unwrap() = find.of(0x2000, &shape);
        })));
        let mine = all.of(0x2000, &shape).unwrap();
        let first = seen.lock().unwrap().take().expect("made meanwhile");
        assert!(Arc::ptr_eq(&mine, &first) && Arc::ptr_eq(&mine, &all.get(0x2000).unwrap()));
        assert_eq!(*born.lock().unwrap(), [0x1000, 0x2000]);
        let c = &all.counts;
        assert_eq!([&c.made, &c.again, &c.released].map(|n| n.load(Relaxed)), [2, 0, 0]);
        // One of another shape is put in its place, and the one before goes with the frames.
        let next = all.of(0x2000, &words(3, 128, 64, 1, 1, 10, 1, TARGET)).unwrap();
        assert!(next.id != first.id && all.given_up() == first.bytes());
        assert_eq!([&c.made, &c.again].map(|n| n.load(Relaxed)), [3, 1]);
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }

    #[test]
    fn an_srgb_texture_shaders_write_is_read_as_one_by_a_view_without_a_format() {
        let Some(gpu) = Gpu::get() else { return };
        let all = Textures::new(&gpu.device).unwrap();
        for (srgb, plain) in [(29, 28), (91, 87)] {
            let t = all.make(Shape::of(&words(3, 32, 32, 1, 1, srgb, 1, TARGET | UNORDERED))).unwrap();
            assert_eq!([t.view_format(0, false, 0), t.view_format(0, true, 0)], [Some(srgb), Some(plain)]);
            assert_eq!([t.view_format(plain, false, 0), t.view_format(srgb, true, 0)], [Some(plain); 2]);
            assert_eq!((t.view(None, false).unwrap().0[0], t.target_view(None, false).unwrap().0[0]), (srgb, srgb));
        }
        assert!(gpu.complaints().is_empty());
    }

    /// Every kind of texture the game draws into, made on the card, with views of every kind made of it: the debug layer has no word
    /// against any (`HUSTLER_D3D_DEBUG=1`), and formats turn out as the views need them.
    #[test]
    fn textures_and_their_views_are_what_the_card_takes() {
        let Some(gpu) = Gpu::get() else { return };
        let all = Textures::new(&gpu.device).expect("textures");
        // SAFETY: heaps of our own; views of live textures.
        unsafe {
            let heap = |ty| -> D3D12_CPU_DESCRIPTOR_HANDLE {
                let h: ID3D12DescriptorHeap =
                    gpu.device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: ty, NumDescriptors: 1, ..Default::default() }).expect("heap");
                let at = h.GetCPUDescriptorHandleForHeapStart();
                std::mem::forget(h);
                at
            };
            let (views, targets, depths) = (heap(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV), heap(D3D12_DESCRIPTOR_HEAP_TYPE_RTV), heap(D3D12_DESCRIPTOR_HEAP_TYPE_DSV));
            let cases = [
                (words(3, 256, 256, 1, 1, 10, 1, TARGET | UNORDERED), "a half-float target shaders write"),
                (words(3, 256, 256, 1, 9, 29, 1, TARGET | UNORDERED), "an sRGB target shaders write"),
                (words(3, 256, 256, 1, 1, 91, 1, TARGET), "a BGRA sRGB target"),
                (words(3, 256, 256, 4, 1, 40, 1, DEPTH), "a depth array"),
                (words(3, 256, 256, 1, 1, 20, 1, DEPTH | UNORDERED), "depth with a stencil plane the title says shaders write"),
                (words(3, 256, 256, 1, 1, 55, 1, DEPTH), "16-bit depth"),
                (words(3, 128, 128, 6, 1, 53, 1, DEPTH | UNORDERED), "16-bit depth shaders write"),
                (words(3, 128, 128, 1, 1, 40, 1, DEPTH | UNORDERED), "32-bit depth shaders write"),
                (words(3, 256, 128, 1, 1, 118, 1, DEPTH | UNORDERED), "16-bit depth with stencil shaders write"),
                (words(3, 256, 256, 1, 1, 42, 1, UNORDERED), "whole numbers read as shared exponents"),
                (words(3, 256, 256, 1, 1, 67, 1, TARGET), "shared exponents rendered to"),
                (words(4, 64, 64, 64, 4, 10, 1, UNORDERED), "a volume"),
                (words(3, 256, 256, 6, 3, 26, 1, TARGET | UNORDERED), "a cube"),
                (words(3, 256, 256, 1, 1, 27, 1, TARGET | UNORDERED), "a typeless one"),
                (words(2, 256, 1, 1, 1, 41, 1, UNORDERED), "one dimension"),
                (words(3, 256, 256, 1, 1, 61, 1, TARGET | UNORDERED), "one channel of eight bits"),
                (words(3, 256, 256, 1, 1, 24, 1, TARGET | UNORDERED), "ten bits a channel"),
                (words(3, 256, 256, 1, 1, 10, 4, TARGET), "four samples"),
            ];
            for (n, (w, name)) in cases.iter().enumerate() {
                let t = all.of(0x1000 + n, w).unwrap_or_else(|| panic!("{name}: not made: {:?} {:?}", all.failed.lock().unwrap(), gpu.complaints()));
                assert!(Arc::ptr_eq(&t, &all.of(0x1000 + n, w).unwrap()), "{name}: made twice");
                // A view of everything needs a format where the texture has none itself.
                let typed = |w: &mut Option<[u32; 10]>, unordered: bool| {
                    if typeless(t.format) && !t.depth() {
                        let mut all = t.whole(unordered);
                        all[0] = 28;
                        *w = Some(all);
                    }
                };
                let mut asked = None;
                typed(&mut asked, false);
                let (d, _) = t.view(asked.as_ref(), false).unwrap_or_else(|| panic!("{name}: no shader view"));
                gpu.device.CreateShaderResourceView(&t.resource, Some(&as_desc::<D3D12_SHADER_RESOURCE_VIEW_DESC, 10>(&d)), views);
                for cast in t.casts.iter().copied() {
                    let mut asked = t.whole(false);
                    asked[0] = cast;
                    let (d, _) = t.view(Some(&asked), false).unwrap_or_else(|| panic!("{name}: no view as {cast}"));
                    gpu.device.CreateShaderResourceView(&t.resource, Some(&as_desc::<D3D12_SHADER_RESOURCE_VIEW_DESC, 10>(&d)), views);
                }
                if t.written() {
                    if t.has_beside() {
                        assert!(all.to_write(0x1000 + n, &t), "{name}: twins");
                    }
                    let mut asked = None;
                    typed(&mut asked, true);
                    let (d, _) = t.view(asked.as_ref(), true).unwrap_or_else(|| panic!("{name}: no unordered view"));
                    let of = t.viewed(true, 0).expect("writable resource");
                    gpu.device.CreateUnorderedAccessView(&of, None, Some(&as_desc::<D3D12_UNORDERED_ACCESS_VIEW_DESC, 10>(&d)), views);
                } else {
                    assert!(t.view(None, true).is_none(), "{name}");
                }
                if t.flags & TARGET != 0 {
                    let mut asked = None;
                    if t.format == 27 {
                        asked = Some([28, 4, 0, 0, 0, 0]);
                    }
                    let (d, _) = t.target_view(asked.as_ref(), false).unwrap_or_else(|| panic!("{name}: no target view"));
                    gpu.device.CreateRenderTargetView(&t.resource, Some(&as_desc::<D3D12_RENDER_TARGET_VIEW_DESC, 6>(&d)), targets);
                }
                if t.flags & DEPTH != 0 {
                    let (d, _) = t.target_view(None, true).unwrap_or_else(|| panic!("{name}: no depth view"));
                    gpu.device.CreateDepthStencilView(&t.resource, Some(&as_desc::<D3D12_DEPTH_STENCIL_VIEW_DESC, 6>(&d)), depths);
                }
                let said = gpu.complaints();
                assert!(said.is_empty(), "{name}: {:?} casts {:?}: {}", t.format, t.casts, said.join(" | "));
            }
            // The stencil plane, named by its format alone.
            let t = all.of(0x1004, &cases[4].0).unwrap();
            let mut stencil = t.whole(false);
            stencil[0] = 22;
            let (d, part) = t.view(Some(&stencil), false).expect("the stencil plane");
            assert_eq!((d[0], d[6], part.plane, t.planes), (22, 1, 1, 2));
            gpu.device.CreateShaderResourceView(&t.resource, Some(&as_desc::<D3D12_SHADER_RESOURCE_VIEW_DESC, 10>(&d)), views);
            // The engine's 16-bit depth with stencil: compute programs write its halves as 16-bit numbers and as bytes, others read the
            // stencil as bytes, in red.
            let (n, _) = cases.iter().enumerate().find(|(_, c)| c.0[8] == 118).expect("a case");
            let t = all.of(0x1000 + n, &cases[n].0).unwrap();
            for (asked, plane, is, dimension) in [(56, 0, 41, 4), (62, 1, 62, 4), (62, 0, 62, 4), (62, 1, 62, 5)] {
                let asked = if dimension == 4 { [asked, 4, 0, plane, 0, 0, 0, 0, 0, 0] } else { [asked, 5, 0, 0, 1, plane, 0, 0, 0, 0] };
                let (d, part) = t.view(Some(&asked), true).expect("a half shaders write");
                assert_eq!((d[0], part.plane, d[if dimension == 4 { 3 } else { 5 }]), (is, u32::from(is == 62), 0));
                let of = t.viewed(true, part.plane).expect("twin plane");
                gpu.device.CreateUnorderedAccessView(&of, None, Some(&as_desc::<D3D12_UNORDERED_ACCESS_VIEW_DESC, 10>(&d)), views);
            }
            let mut asked = t.whole(false);
            (asked[0], asked[6]) = (62, 1);
            let (d, part) = t.view(Some(&asked), false).expect("the stencil as bytes");
            assert_eq!((d[0], d[2] & 0xfff, d[6], part.plane), (22, 0o5441, 1, 1));
            gpu.device.CreateShaderResourceView(&t.resource, Some(&as_desc::<D3D12_SHADER_RESOURCE_VIEW_DESC, 10>(&d)), views);
            let said = gpu.complaints();
            assert!(said.is_empty(), "{}", said.join(" | "));
            gpu.device.GetDeviceRemovedReason().expect("every view was one the card takes");
        }
        // An address used again with another shape is another texture; a released one goes.
        let first = all.of(0x1000, &cases_first()).unwrap();
        let other = all.of(0x1000, &words(3, 128, 128, 1, 1, 10, 1, TARGET)).unwrap();
        assert_ne!(first.id, other.id);
        // (Word of the first one that comes late does not take the second away.)
        all.released(0x1000, first.id);
        assert_eq!(all.get(0x1000).map(|t| t.id), Some(other.id));
        all.released(0x1000, other.id);
        assert!(all.get(0x1000).is_none());
        assert_eq!((all.counts.again.load(Relaxed), all.counts.released.load(Relaxed), all.counts.failed.load(Relaxed)), (1, 1, 0));
        println!("{}", all.line());
    }

    fn cases_first() -> [u32; 14] {
        words(3, 256, 256, 1, 1, 10, 1, TARGET | UNORDERED)
    }
}
