// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Rain while DLSS makes the picture: it is given the picture without the drops, and they fall into what it made.
//!
//! A drop of rain is thinner than a pixel of the picture it is drawn in, and in no two frames at the same place. So its streak was a row of dots, and as
//! nothing said what they are DLSS made a small ring of each: on every picture of rain there were chains of rings before the sky and the houses. What a
//! drop does to the picture is known, though: the picture is copied before the first one is drawn into it ([`keep`]), and what differs where the drops say
//! that they were ([`DROPS`]) is theirs. DLSS gets the picture as it was ([`apart`]) and has nothing to take for noise, nothing hides what is behind it from its
//! memory, and the drops are added to what it made, each drawn out along its streak as in a photograph, where it falls while the shutter is open ([`fall`]).
//!
//! Where the picture DLSS is given is none that the drops were drawn into, it goes on as before:
//!
//! What can be seen through leaves its vector and its depth in a picture of its own, and a pass before the upscaling puts them over those of the scene
//! behind. For a pane that is right. A drop of rain is one or two pixels wide, somewhere else in each frame and 20 to 30 pixels on from one frame to the
//! next: a pixel in fifty has the vector of a drop, and one in ten has such a one beside it, which DLSS goes by as well, being nearer. All those look
//! for what they were in the frames before at a place that has nothing to do with them, and begin anew. A line of a sign that is thinner than a pixel was
//! only there in the frames whose shift hit it, and flickered in rain, but stood still in dry air.
//!
//! But a drop that leaves no vector at all has the past of the wall behind it, and DLSS takes the drop for noise on that wall: of the thin ones far away it
//! showed a seventh of those the title has without it.
//!
//! So the program of the drops ([`DROPS`]) writes a picture of ours here in the place of that one. Before DLSS their vectors go into a copy of the
//! scene's ([`motion`]), and their depth goes nowhere: none is nearer than what is around it, and the pixels beside a drop keep their past. That picture is
//! the only one the program writes other than as a target; the depth of what can be seen through, which the haze and what is drawn later go by, is one
//! of its targets and stays.
//!
//! `LARP_RAIN_VECTORS=1`: always as the title has it, `=0`: no vector at all. `set rain_vectors on` and `off` in a scene do the same, to compare, and `alone`
//! is as in play was before the drops were taken out; `after` is as in play.
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface as _;

use super::dlss::{self, Inputs, srv_turn, target_turn, turn, uav_turn};
use super::hlsl;
use super::rrdecode::{Kept, RecordError, texture};
use super::skodar::{Eye, picture_to_picture};
use super::textures::Tex;
use crate::d3d::err;

/// The pixel program that draws the rain among what can be seen through, before its colour: where the drops are, and how they move.
const DROPS: u64 = 0x6497_4027_a11d_aa59;
/// The one that draws the same drops again, into the scene's picture.
const COLOURS: u64 = 0x89e9_ab13_95b5_d1c9;
/// Where it takes that picture from: a table of the title's and the entry in it. (By the number in the table's words, not as a view of its own.)
pub(super) const WRITES: (u8, u32) = (0, 246);

/// What becomes of the drops' vectors and depth.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Way {
    /// DLSS never sees them: they fall into what it made.
    After = 1,
    /// The vectors count for the drops' own pixels, the depth for nobody.
    Alone,
    /// Neither is left anywhere.
    Neither,
    /// Both go where the title has them.
    Titles,
}

const ALL: [Way; 4] = [Way::After, Way::Alone, Way::Neither, Way::Titles];

/// What a scene has tried last (0: nothing).
static TRIED: AtomicU8 = AtomicU8::new(0);

fn way() -> Way {
    static WANTED: OnceLock<Way> = OnceLock::new();
    let tried = TRIED.load(Relaxed);
    ALL.into_iter().find(|&w| w as u8 == tried).unwrap_or_else(|| {
        *WANTED.get_or_init(|| match std::env::var("LARP_RAIN_VECTORS").as_deref().map(str::trim) {
            Ok("1") => Way::Titles,
            Ok("0") => Way::Neither,
            _ => Way::After,
        })
    })
}

/// For a scene: `after` (as in play), `alone` (DLSS is given them with their motion), `off` or `on`, the title's way.
pub(crate) fn try_out(value: &str) -> Result<(), String> {
    let way = match value {
        "after" => 0,
        "alone" => Way::Alone as u8,
        "off" => Way::Neither as u8,
        "on" => Way::Titles as u8,
        _ => return Err("it is after, alone, on or off".into()),
    };
    TRIED.store(way, Relaxed);
    Ok(())
}

/// What the drops' program is given in the place of the title's picture.
pub(super) enum Instead {
    Nothing,
    /// Ours, which shaders write for good: two whole numbers in each pixel.
    Ours(ID3D12Resource),
}

/// Whether this pixel program is that of the drops, and writes something else than the title says.
#[inline]
pub(super) fn drawn_by(pixel: Option<u64>) -> bool {
    pixel == Some(DROPS) && way() != Way::Titles && dlss::active()
}

/// Whether this one draws the drops into the scene's picture, and they are to be had apart.
#[inline]
pub(super) fn colours(pixel: Option<u64>) -> bool {
    pixel == Some(COLOURS) && way() == Way::After && dlss::active()
}

/// So many of DLSS's pictures look for drops after some were drawn. (One would do, if nobody ever left one out.)
const LOOKS: u32 = 2;
static LOOK: AtomicU32 = AtomicU32::new(0);

/// What the drops write in a picture of this `size`.
pub(super) fn instead(size: [u32; 2]) -> Instead {
    if !matches!(way(), Way::After | Way::Alone) || passes().is_none() {
        return Instead::Nothing;
    }
    match ours(size) {
        Some(ours) => {
            LOOK.store(LOOKS, Relaxed);
            Instead::Ours(ours.left)
        }
        None => Instead::Nothing,
    }
}

/// Of a size: what the drops leave, for good as shaders write it, and at home in `COMMON` the scene's vectors with the drops', the picture before the first
/// drop, the one that DLSS is given, what the drops did to it, how they move and what they say of the wind ([`TILE`]), and the wind, from one picture to the next.
#[derive(Clone)]
struct Ours {
    left: ID3D12Resource,
    vectors: ID3D12Resource,
    before: ID3D12Resource,
    dry: ID3D12Resource,
    fallen: ID3D12Resource,
    tiles: ID3D12Resource,
    wind: ID3D12Resource,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Ours {}

impl Ours {
    /// Where the drops write is at home in `left`: as shaders write it, but for a test.
    fn new(device: &ID3D12Device, size: [u32; 2], left: D3D12_BARRIER_LAYOUT) -> Result<Ours, RecordError> {
        let new = |size, format| texture(device, size, format, D3D12_BARRIER_LAYOUT_COMMON);
        Ok(Ours {
            left: texture(device, size, DXGI_FORMAT_R32G32_UINT, left)?,
            vectors: new(size, DXGI_FORMAT_R16G16_FLOAT)?,
            before: new(size, PICTURE)?,
            dry: new(size, PICTURE)?,
            fallen: new(size, PICTURE)?,
            tiles: new([size[0].div_ceil(TILE) * TILES, size[1].div_ceil(TILE)], PICTURE)?,
            wind: new([1, 1], PICTURE)?,
        })
    }
}

fn ours(size: [u32; 2]) -> Option<Ours> {
    static KEPT: Mutex<Kept<[u32; 2], Ours>> = Mutex::new(Kept::new());
    let now = super::frames::now();
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(ours) = kept.of(size, now) {
        return Some(ours);
    }
    let device = &super::card::get()?.device;
    let made = Ours::new(device, size, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS)
        .inspect_err(|why| tracing::warn!(why = why.why(), "PC renderer: no room for the rain beside DLSS's picture"))
        .ok()?;
    Some(kept.keep(size, made, now))
}

/// The picture that was copied last: how large it was, and in which frame.
static COPIED: Mutex<Option<([u32; 2], u64)>> = Mutex::new(None);
/// How large the picture was that DLSS was given last ([`packed`]; 0: there was none). It rains into others too.
static RENDER: AtomicU64 = AtomicU64::new(0);

fn packed(size: [u32; 2]) -> u64 {
    u64::from(size[0]) | u64::from(size[1]) << 32
}

pub(super) fn size(picture: &Tex) -> Option<[u32; 2]> {
    Some([u32::try_from(picture.title.width).ok()?, picture.title.height])
}

/// Keeps the picture as it is before the frame's first drop is drawn into it. It is bound as a target, and stays so.
pub(super) fn keep(list: &ID3D12GraphicsCommandList7, picture: &Tex) {
    static LAST: AtomicU64 = AtomicU64::new(u64::MAX);
    let Some(size) = size(picture) else { return };
    if passes().is_none() || ![0, packed(size)].contains(&RENDER.load(Relaxed)) {
        return;
    }
    // (Its own size and kind, or the copy could not be made.)
    // SAFETY: a plain query.
    let of = unsafe { picture.resource.GetDesc() };
    if !floats(of.Format) || of.MipLevels != 1 || of.DepthOrArraySize != 1 || of.SampleDesc.Count != 1 || [of.Width, of.Height.into()] != size.map(u64::from) {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            let (kind, levels, slices, samples) = (of.Format.0, of.MipLevels, of.DepthOrArraySize, of.SampleDesc.Count);
            tracing::warn!("PC renderer: the drops cannot be had apart in a picture of {}x{}, format {kind}, {levels} levels, {slices} slices, {samples} samples (said once)", of.Width, of.Height);
        });
        return;
    }
    let now = super::frames::now();
    if LAST.swap(now, Relaxed) == now {
        return;
    }
    let Some(ours) = ours(size) else { return };
    let place = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: it is there for the call; nobody counts it.
        pResource: unsafe { std::mem::transmute_copy(resource) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        ..Default::default()
    };
    let read = target_turn(picture.resource.as_raw());
    turn(list, std::slice::from_ref(&read));
    // SAFETY: an open list; two textures of one size and kind, ours at home, where copies go as well.
    unsafe { list.CopyTextureRegion(&place(&ours.before), 0, 0, 0, &place(&picture.resource), None) };
    turn(list, &[read.back()]);
    *COPIED.lock().unwrap_or_else(PoisonError::into_inner) = Some((size, now));
}

/// Whether it is the format of [`PICTURE`], said or not.
fn floats(format: DXGI_FORMAT) -> bool {
    matches!(format, DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS)
}

/// A side of the square of pixels a thread group works on.
const GROUP: u32 = 8;
/// Pixels of the smaller picture on a side of a tile, of which it is known how its drops move.
const TILE: u32 = 8;
/// So many pixels side by side have what is known of it.
const TILES: u32 = 3;
/// The scene's picture, and what is made of it here.
const PICTURE: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
/// Its views (so many are read, the others written), and so many sets of them in turn: more than there are frames under way, with two in each.
const READS: u32 = 4;
const VIEWS: u32 = READS + 6;
const SETS: u32 = 32;
/// The programs: which part of the source each is of, and its name. A compiled program is known by that ([`hlsl::compile`]).
const ENTRIES: [(&str, &str); 3] = [("APART", "drops_apart"), ("WIND", "drops_wind"), ("FALL", "drops_fall")];

struct Passes {
    root: ID3D12RootSignature,
    programs: [ID3D12PipelineState; ENTRIES.len()],
    views: ID3D12DescriptorHeap,
    next: AtomicU32,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Passes {}
// SAFETY: as above.
unsafe impl Sync for Passes {}

/// The passes, if they are made. The first call has a thread make them.
fn passes() -> Option<&'static Passes> {
    static MADE: OnceLock<Option<Passes>> = OnceLock::new();
    static BEGUN: OnceLock<()> = OnceLock::new();
    if BEGUN.get().is_none() && BEGUN.set(()).is_ok() {
        let make = || {
            let made = super::card::get().ok_or("there is no device".to_owned()).and_then(|card| Passes::new(&card.device));
            let _ = MADE.set(made.inspect_err(|why| tracing::warn!(why, "PC renderer: DLSS takes the rain for noise in this run")).ok());
        };
        let _ = std::thread::Builder::new().name("rain".into()).spawn(make);
    }
    MADE.get()?.as_ref()
}

fn source(part: &str) -> String {
    format!("#define {part}\n{}", include_str!("../../shaders/drops.hlsl"))
}

impl Passes {
    fn new(device: &ID3D12Device) -> Result<Passes, String> {
        let codes = ENTRIES.map(|(part, name)| hlsl::compile(&source(part), name, "cs_5_1"));
        let range = |kind, count, at| D3D12_DESCRIPTOR_RANGE { RangeType: kind, NumDescriptors: count, OffsetInDescriptorsFromTableStart: at, ..Default::default() };
        let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, READS, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, VIEWS - READS, READS)];
        let parameters = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { Num32BitValues: size_of::<Words>() as u32 / 4, ..Default::default() } },
                ..Default::default()
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: ranges.len() as u32, pDescriptorRanges: ranges.as_ptr() },
                },
                ..Default::default()
            },
        ];
        let even = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_LINEAR_MIP_POINT,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: parameters.len() as u32,
            pParameters: parameters.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &even,
            ..Default::default()
        };
        // SAFETY: descriptions that live for the calls, programs of ours.
        unsafe {
            let mut blob: Option<ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).map_err(err("the rain's root signature"))?;
            let blob = blob.ok_or("the rain's root signature: nothing came")?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes).map_err(err("the rain's root signature"))?;
            let program = |code: Result<Vec<u8>, String>| {
                let code = code?;
                let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                    ..Default::default()
                };
                let program = device.CreateComputePipelineState::<ID3D12PipelineState>(&desc).map_err(err("the rain's program"));
                std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
                program
            };
            let [apart, wind, fall] = codes.map(program);
            let heap = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: VIEWS * SETS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            };
            let views = device.CreateDescriptorHeap(&heap).map_err(err("the rain's views"))?;
            Ok(Passes { root: root.clone(), programs: [apart?, wind?, fall?], views, next: AtomicU32::new(0) })
        }
    }

    /// Records some of them, one after the other, each for so many groups. They read and write these textures, each with the format to view it in, which are in the
    /// layouts for that by now.
    ///
    /// # Safety
    /// An open list; textures that live until it has run.
    unsafe fn dispatch(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, which: &[(usize, [u32; 2])], reads: &[Option<View>], writes: &[View], words: &Words) {
        let read = |format| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
        };
        let written = |format| D3D12_UNORDERED_ACCESS_VIEW_DESC { Format: format, ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D, ..Default::default() };
        // SAFETY: the caller's; a set of views that no frame under way reads.
        unsafe {
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let at = self.next.fetch_add(1, Relaxed) % SETS * VIEWS * step;
            let cpu = |n: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.views.GetCPUDescriptorHandleForHeapStart().ptr + (at + n * step) as usize };
            for n in 0..READS {
                let (texture, format) = reads.get(n as usize).copied().flatten().map_or((None, DXGI_FORMAT_R32_FLOAT), |(texture, format)| (Some(texture), format));
                device.CreateShaderResourceView(texture, Some(&read(format)), cpu(n));
            }
            for n in 0..VIEWS - READS {
                let (texture, format) = writes.get(n as usize).map_or((None, DXGI_FORMAT_R32_FLOAT), |&(texture, format)| (Some(texture), format));
                device.CreateUnorderedAccessView(texture, None::<&ID3D12Resource>, Some(&written(format)), cpu(READS + n));
            }
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetComputeRootSignature(&self.root);
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.views.GetGPUDescriptorHandleForHeapStart().ptr + u64::from(at) });
            self.waits(list);
            for &(which, groups) in which {
                list.SetPipelineState(&self.programs[which]);
                list.Dispatch(groups[0], groups[1], 1);
                self.waits(list);
            }
        }
    }

    /// What shaders wrote is there for whoever writes next.
    ///
    /// # Safety
    /// An open list.
    unsafe fn waits(&self, list: &ID3D12GraphicsCommandList7) {
        let wait = D3D12_GLOBAL_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_ALL_SHADING,
            SyncAfter: D3D12_BARRIER_SYNC_ALL_SHADING,
            AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
            AccessAfter: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        };
        let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &wait } };
        // SAFETY: the caller's; the barrier lives for the call.
        unsafe { list.Barrier(&[group]) };
    }
}

/// The groups for so many pixels.
fn groups(area: [u32; 2]) -> [u32; 2] {
    area.map(|n| n.div_ceil(GROUP))
}

/// A texture and the format to view it in.
type View<'a> = (&'a ID3D12Resource, DXGI_FORMAT);
/// The constants of the source.
type Words = [u32; 36];

/// How the last picture was seen: the way there from this one for what stands still, and the source's `ways`.
type Then = [[f32; 4]; 7];

fn words(render: [u32; 2], upscale: [u32; 2], scale: [f32; 2], flags: u32, then: Option<Then>) -> Words {
    let mut words = [0; 36];
    words[..7].copy_from_slice(&[render[0], render[1], upscale[0], upscale[1], scale[0].to_bits(), scale[1].to_bits(), flags | u32::from(then.is_some()) << 3]);
    then.iter().flatten().flatten().zip(&mut words[8..]).for_each(|(v, word)| *word = v.to_bits());
    words
}

fn seen(eye: &Eye, before: &Eye) -> Then {
    let [to_view, to_clip] = before;
    let way = |world: usize| [0, 1, 3].map(|i| (0..3).map(|k| to_view[world][k] * to_clip[k][i]).sum::<f32>());
    let [[ax, ay, az], [bx, by, bz], [cx, cy, cz]] = [0, 1, 2].map(way);
    let [r0, r1, r2, r3] = picture_to_picture(eye, before);
    // (Depth is the one plus the other over the distance.)
    [r0, r1, r2, r3, [ax, ay, az, eye[1][2][2]], [bx, by, bz, eye[1][3][2]], [cx, cy, cz, 0.0]]
}

/// The last picture as the drops need it, by the camera of this one (`eye`). None: one of the two is not known.
fn then(eye: Option<Eye>) -> Option<Then> {
    /// The cameras of the last two pictures and their frames.
    static EYES: Mutex<[Option<(u64, Eye)>; 2]> = Mutex::new([None; 2]);
    let now = super::frames::now();
    let mut eyes = EYES.lock().unwrap_or_else(PoisonError::into_inner);
    if eyes[1].is_none_or(|(at, _)| at != now) {
        eyes[0] = eyes[1];
    }
    eyes[1] = eye.map(|eye| (now, eye));
    let ((_, eye), (_, before)) = (eyes[1]?, eyes[0].filter(|&(at, _)| now.saturating_sub(at) <= 2)?);
    Some(seen(&eye, &before)).filter(|m| m.iter().flatten().all(|v| v.is_finite()))
}

/// What DLSS is to be given in the place of the title's.
pub(super) struct Rain {
    /// The scene's motion vectors, with those of drops it still sees among them.
    pub(super) vectors: ID3D12Resource,
    /// The picture without the drops, if they can be had apart, and what they did to it, in the format [`PICTURE`]. They are to [`Rain::fall`] then.
    pub(super) dry: Option<[ID3D12Resource; 2]>,
    ours: Ours,
}

/// Takes the drops of rain out of the picture, or their motion into the vectors. None: no drop was drawn, or they do not count. (`falls`: there is a picture for
/// them to fall into. `eye`: the picture's camera.) Everything is at home before and after, and what the list had set is not.
pub(super) fn apart(list: &ID3D12GraphicsCommandList7, input: &Inputs, picture: &Tex, vectors: &Tex, falls: bool, eye: Option<Eye>) -> Option<Rain> {
    RENDER.store(packed(input.render), Relaxed);
    let then = then(eye);
    LOOK.fetch_update(Relaxed, Relaxed, |n| n.checked_sub(1)).ok()?;
    let (passes, ours, card) = (passes()?, ours(input.render)?, super::card::get()?);
    // (Several threads record a frame: this may be recorded before the copy that the card makes before it. The frame before speaks for it then.)
    let copied = COPIED.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|(size, at)| size == input.render && super::frames::now().saturating_sub(at) <= 1);
    // SAFETY: a plain query.
    let dry = copied && falls && way() == Way::After && floats(unsafe { picture.resource.GetDesc() }.Format);
    let depth = input.depth_tex.as_ref().filter(|_| input.depth_format != 0).map(|tex| (tex.viewed(false, 0), DXGI_FORMAT(input.depth_format as i32)));
    let format = vectors.view(None, false).map(|(words, _)| words[0]).filter(|&f| f != 0).unwrap_or(vectors.format);
    let flags = depth.map_or(0, |_| 1 | u32::from(input.flags & dlss::FFX_DEPTH_INVERTED != 0) << 1) | u32::from(dry) << 2;
    // SAFETY: an open list of ours; the title's textures live as long as the frame, ours for some frames more.
    unsafe {
        let views = [depth, Some((vectors.viewed(false, 0), DXGI_FORMAT(format as i32))), dry.then(|| (picture.viewed(false, 0), PICTURE)), dry.then_some((&ours.before, PICTURE))];
        passes.apart(&card.device, list, views, &ours, &words(input.render, input.upscale, input.mv_scale, flags, then));
    }
    static SAID: AtomicU8 = AtomicU8::new(0);
    if SAID.fetch_or(1 << u8::from(dry), Relaxed) & 1 << u8::from(dry) == 0 {
        tracing::info!("PC renderer: the rain {} (said once)", if dry { "falls into the picture that DLSS made" } else { "is in the picture that DLSS is given" });
    }
    Some(Rain { vectors: ours.vectors.clone(), dry: dry.then(|| [ours.dry.clone(), ours.fallen.clone()]), ours })
}

impl Passes {
    /// The first two of them, from and to textures that are at home before and after. (But for what the drops leave.)
    ///
    /// # Safety
    /// As [`Passes::dispatch`] has it.
    unsafe fn apart(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, reads: [Option<View>; READS as usize], ours: &Ours, words: &Words) {
        let mut turns: Vec<_> = reads.iter().flatten().map(|(texture, _)| srv_turn(texture.as_raw(), true)).collect();
        turns.extend([&ours.vectors, &ours.dry, &ours.fallen, &ours.tiles, &ours.wind].map(|texture| uav_turn(texture.as_raw(), true)));
        turn(list, &turns);
        let writes = [(&ours.left, DXGI_FORMAT_R32G32_UINT), (&ours.vectors, DXGI_FORMAT_R16G16_FLOAT), (&ours.dry, PICTURE), (&ours.fallen, PICTURE), (&ours.tiles, PICTURE), (&ours.wind, PICTURE)];
        // SAFETY: the caller's.
        unsafe { self.dispatch(device, list, &[(0, groups([words[0], words[1]])), (1, [1, 1])], &reads, &writes, words) };
        turn(list, &turns.iter().map(dlss::Turn::back).collect::<Vec<_>>());
    }

    /// The last: the drops fall into `made`, at home before and after.
    ///
    /// # Safety
    /// As [`Passes::dispatch`] has it.
    unsafe fn fall(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, ours: &Ours, made: &ID3D12Resource, words: &Words) {
        let turns = [srv_turn(ours.fallen.as_raw(), true), srv_turn(ours.tiles.as_raw(), true), uav_turn(made.as_raw(), true)];
        turn(list, &turns);
        // SAFETY: the caller's.
        unsafe { self.dispatch(device, list, &[(2, groups([words[2], words[3]]))], &[Some((&ours.fallen, PICTURE)), Some((&ours.tiles, PICTURE))], &[(made, PICTURE)], words) };
        turn(list, &turns.iter().map(dlss::Turn::back).collect::<Vec<_>>());
    }
}

/// Whether drops can fall into a picture that is viewed in this format.
pub(super) fn may_fall_into(format: Option<u32>) -> bool {
    format == Some(PICTURE.0 as u32)
}

impl Rain {
    /// The drops fall into what DLSS made of the picture without them, `made`, which is at home before and after.
    pub(super) fn fall(&self, list: &ID3D12GraphicsCommandList7, input: &Inputs, made: &ID3D12Resource) {
        let (Some(_), Some(passes), Some(card)) = (&self.dry, passes(), super::card::get()) else { return };
        // SAFETY: an open list of ours; the title's picture lives as long as the frame, ours for some frames more.
        unsafe { passes.fall(&card.device, list, &self.ours, made, &words(input.render, input.upscale, input.mv_scale, 0, None)) };
    }
}

#[cfg(test)]
mod tests {
    use super::super::testgpu::{Gpu, committed};
    use super::*;

    #[test]
    fn a_scene_says_what_becomes_of_the_drops() {
        assert_eq!(way(), Way::After);
        for (value, now) in [("on", Way::Titles), ("off", Way::Neither), ("alone", Way::Alone), ("after", Way::After)] {
            assert!(try_out(value).is_ok() && way() == now, "{value}");
        }
        assert!(try_out("1").is_err() && way() == Way::After);
        // (There is no DLSS here, and the title's own way of smoothing knows what to do with the drops.)
        assert!(!drawn_by(Some(DROPS)) && !drawn_by(Some(1)) && !drawn_by(None) && !colours(Some(COLOURS)));
    }

    #[test]
    fn the_programs_compile() {
        for (part, name) in ENTRIES {
            if let Err(why) = hlsl::compile(&source(part), name, "cs_5_1") {
                assert!(why.contains("d3dcompiler_47"), "{name}: {why}");
            }
        }
    }

    /// Windows' software device fell (d3d10warp.dll, on a thread of its own) when two devices had the same new programs of ours at once.
    fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// On the card: the drops are taken out of the picture and fall as lines into the larger one, also from under a glow; where they can not be had apart a drop's
    /// motion is there for its own pixel; one behind a pane is none, and nothing of them is left for the next picture.
    #[test]
    fn drops_fall_into_the_finished_picture() {
        let _one = one_at_a_time();
        let Some(gpu) = Gpu::get() else { return };
        const SIZE: [u32; 2] = [64, 16];
        let (device, whole) = (&gpu.device, SIZE.map(|n| 2 * n));
        let count = (SIZE[0] * SIZE[1]) as usize;
        let new = |size, format| texture(device, size, format, D3D12_BARRIER_LAYOUT_COMMON).map_err(|e| e.why()).expect("a texture");
        let (scene, depth, picture, made) = (new(SIZE, DXGI_FORMAT_R16G16_FLOAT), new(SIZE, DXGI_FORMAT_R32_FLOAT), new(SIZE, PICTURE), new(whole, PICTURE));
        // (Copies take textures in `COMMON` as they are.)
        let ours = Ours::new(device, SIZE, D3D12_BARRIER_LAYOUT_COMMON).map_err(|e| e.why()).expect("textures");
        let buffer = committed(device, D3D12_HEAP_TYPE_DEFAULT, 1 << 20, D3D12_RESOURCE_FLAG_NONE);
        let all = |t: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(t.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            ..Default::default()
        };
        let rows = |format, size: [u32; 2], each: u32| D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(buffer.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size[0], Height: size[1], Depth: 1, RowPitch: each * size[0] },
                },
            },
        };
        let fill = |t: &ID3D12Resource, format, size: [u32; 2], words: Vec<u32>| {
            // SAFETY: plain numbers.
            gpu.write_buffer(&buffer, 0, unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), 4 * words.len()) });
            // SAFETY: an open list, live resources of these sizes.
            gpu.run(|l| unsafe { l.CopyTextureRegion(&all(t), 0, 0, 0, &rows(format, size, 4 * words.len() as u32 / (size[0] * size[1])), None) });
        };
        let read = |t: &ID3D12Resource, format, size: [u32; 2], each: u32| {
            // SAFETY: as above.
            gpu.run(|l| unsafe { l.CopyTextureRegion(&rows(format, size, each), 0, 0, 0, &all(t), None) });
            gpu.read_buffer(&buffer, 0, u64::from(each * size[0] * size[1])).chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect::<Vec<u32>>()
        };
        // Halves: a quarter and a half; 8 pixels down and none across; one, one and a half, and two.
        let (still, falls, pane, drop) = (0x3800_3400u32, 0x4800_0000u32, 0.5f32, 0.25f32);
        let grey = |half: u32| [half | half << 16, half | 0x3c00_0000];
        let (one, lit, other) = (0x3c00u32, 0x3e00u32, 0x4000u32);
        // Four pixels have a drop, two of one streak; before the third there is a pane; over the last and all around it a glow was drawn.
        let (near, under, hidden, late) = (5 * 64 + 20, 7 * 64 + 20, 5 * 64 + 40, 9 * 64 + 60);
        let falling = [near, under, hidden, late];
        let last = |n: usize| n % 64 >= 56 && n / 64 >= 8;
        let passes = Passes::new(device).unwrap();
        let apart = |dry: bool| {
            fill(&ours.left, DXGI_FORMAT_R32G32_UINT, SIZE, (0..count).flat_map(|n| if falling.contains(&n) { [falls, drop.to_bits()] } else { [0; 2] }).collect());
            let words = words(SIZE, whole, [1.0, 1.0], 3 | u32::from(dry) << 2, None);
            gpu.run(|l| {
                let left = uav_turn(ours.left.as_raw(), true);
                turn(l, std::slice::from_ref(&left));
                let of = |texture, format| Some((texture, format));
                let views = [of(&depth, DXGI_FORMAT_R32_FLOAT), of(&scene, DXGI_FORMAT_R16G16_FLOAT), of(&picture, PICTURE).filter(|_| dry), of(&ours.before, PICTURE).filter(|_| dry)];
                // SAFETY: an open list, live textures of this size.
                unsafe { passes.apart(device, l, views, &ours, &words) };
                turn(l, &[left.back()]);
            });
            assert_eq!(gpu.complaints(), Vec::<String>::new());
            assert!(read(&ours.left, DXGI_FORMAT_R32G32_UINT, SIZE, 8).iter().all(|&w| w == 0), "a drop for the next picture");
            read(&ours.vectors, DXGI_FORMAT_R16G16_FLOAT, SIZE, 4)
        };
        fill(&scene, DXGI_FORMAT_R16G16_FLOAT, SIZE, vec![still; count]);
        fill(&depth, DXGI_FORMAT_R32_FLOAT, SIZE, (0..count).map(|n| if n == hidden { pane } else { 0.01 }.to_bits()).collect());
        fill(&ours.before, PICTURE, SIZE, vec![grey(one); count].concat());
        // (Two and a half: the glow's one and the drop's half.)
        let glows = |drop: u32| (0..count).flat_map(|n| grey(if n == late { drop } else if last(n) { other } else if falling.contains(&n) { lit } else { one })).collect();
        fill(&picture, PICTURE, SIZE, glows(0x4100));
        // Not apart: their motion, for each its own pixel's.
        let vectors = apart(false);
        assert!((0..count).all(|n| vectors[n] == if falling.contains(&n) && n != hidden { falls } else { still }), "{:x} {:x} {:x}", vectors[near], vectors[near + 1], vectors[hidden]);
        // Apart, and the glow stays.
        let vectors = apart(true);
        assert!(vectors.iter().all(|&v| v == still), "{:x} {:x} {:x}", vectors[near], vectors[hidden], vectors[late]);
        let dry = read(&ours.dry, PICTURE, SIZE, 8);
        assert!((0..count).all(|n| dry[2 * n..][..2] == grey(if last(n) { other } else if n == hidden { lit } else { one })), "{:x} {:x} {:x}", dry[2 * near], dry[2 * hidden], dry[2 * late]);
        let fallen = read(&ours.fallen, PICTURE, SIZE, 8);
        assert!((0..count).all(|n| fallen[2 * n] == if [near, under, late].contains(&n) { 0x3800_3800 } else { 0 }), "{:x} {:x}", fallen[2 * near], fallen[2 * late]);
        // One that can not be seen before what came over it adds nothing.
        fill(&picture, PICTURE, SIZE, glows(other));
        apart(true);
        // They fall: each half of a pixel's light over two pixels to either side, as light as they were together.
        let pixels = (whole[0] * whole[1]) as usize;
        fill(&made, PICTURE, whole, vec![grey(one); pixels].concat());
        // SAFETY: an open list, live textures of these sizes.
        gpu.run(|l| unsafe { passes.fall(device, l, &ours, &made, &words(SIZE, whole, [1.0, 1.0], 0, None)) });
        assert_eq!(gpu.complaints(), Vec::<String>::new());
        let light: Vec<f32> = read(&made, PICTURE, whole, 8).iter().step_by(2).map(|w| half(w & 0xffff) - 1.0).collect();
        let at = |x: usize, y: usize| light[y * 128 + x];
        let sum: f32 = light.iter().sum();
        assert!((sum - 4.0).abs() < 0.1, "{sum}");
        // (What a drop hides at the least may take the last digit of a half.)
        assert!((0..pixels).all(|n| light[n].abs() < 1e-3 || ((38..44).contains(&(n % 128)) && (5..21).contains(&(n / 128)))), "beside the streak");
        // From the first dot to the second it is one line.
        let line: Vec<f32> = (10..16).map(|y| at(40, y)).collect();
        assert!(line.iter().all(|&l| l > 0.1 && l < 0.4), "{line:?}");
        // A drop that hides half of a spark in the noise takes no more than half of what DLSS makes of the place, and one that is light on a dark place adds all its light.
        fill(&ours.before, PICTURE, SIZE, (0..count).flat_map(|n| grey(if n == near { 0x5400 } else if n == under { 0 } else { one })).collect()); // (64, nothing, 1)
        fill(&picture, PICTURE, SIZE, (0..count).flat_map(|n| grey(if n == near { 0x5000 } else if n == under { 0x3800 } else { one })).collect()); // (32, 0.5)
        apart(true);
        let fallen = read(&ours.fallen, PICTURE, SIZE, 8);
        assert_eq!(fallen[2 * near..][..2], [0, 0x3800_0000], "it adds nothing");
        assert_eq!(fallen[2 * under], 0x3800_3800);
        assert!(half(fallen[2 * under + 1] >> 16) < 2e-4, "it hides nothing");
        fill(&made, PICTURE, whole, vec![grey(one); pixels].concat());
        // SAFETY: as above.
        gpu.run(|l| unsafe { passes.fall(device, l, &ours, &made, &words(SIZE, whole, [1.0, 1.0], 0, None)) });
        assert_eq!(gpu.complaints(), Vec::<String>::new());
        let light: Vec<f32> = read(&made, PICTURE, whole, 8).iter().step_by(2).map(|w| half(w & 0xffff)).collect();
        assert!(light.iter().all(|&l| l > 0.5 && l < 1.5), "{light:?}");
    }

    /// On the card: from a car that drives, and in one that goes backwards, a drop's way is that of its streak, whatever the wind. One before a lamp is
    /// bounded, and its streak is smooth.
    #[test]
    fn a_streak_lies_as_the_drop_falls_through_the_world() {
        let _one = one_at_a_time();
        let Some(gpu) = Gpu::get() else { return };
        const SIZE: [u32; 2] = [256, 128];
        const FAR: f32 = 5000.0;
        let (device, whole) = (&gpu.device, SIZE.map(|n| 2 * n));
        let count = (SIZE[0] * SIZE[1]) as usize;
        let new = |size, format| texture(device, size, format, D3D12_BARRIER_LAYOUT_COMMON).map_err(|e| e.why()).expect("a texture");
        let (scene, picture, made) = (new(SIZE, DXGI_FORMAT_R16G16_FLOAT), new(SIZE, PICTURE), new(whole, PICTURE));
        let ours = Ours::new(device, SIZE, D3D12_BARRIER_LAYOUT_COMMON).map_err(|e| e.why()).expect("textures");
        let buffer = committed(device, D3D12_HEAP_TYPE_DEFAULT, 1 << 21, D3D12_RESOURCE_FLAG_NONE);
        let all = |t: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(t.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            ..Default::default()
        };
        let rows = |format, size: [u32; 2], each: u32| D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(buffer.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size[0], Height: size[1], Depth: 1, RowPitch: (each * size[0]).next_multiple_of(256) },
                },
            },
        };
        let fill = |t: &ID3D12Resource, format, size: [u32; 2], words: Vec<u32>| {
            // SAFETY: plain numbers.
            gpu.write_buffer(&buffer, 0, unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), 4 * words.len()) });
            // SAFETY: an open list, live resources of these sizes.
            gpu.run(|l| unsafe { l.CopyTextureRegion(&all(t), 0, 0, 0, &rows(format, size, 4 * words.len() as u32 / (size[0] * size[1])), None) });
        };
        // (Eight bytes a pixel.)
        let read = |t: &ID3D12Resource, size: [u32; 2]| {
            // SAFETY: as above.
            gpu.run(|l| unsafe { l.CopyTextureRegion(&rows(PICTURE, size, 8), 0, 0, 0, &all(t), None) });
            let row = (8 * size[0]).next_multiple_of(256) as usize;
            let bytes = gpu.read_buffer(&buffer, 0, row as u64 * u64::from(size[1]));
            let halves = |b: &[u8]| [0, 2, 4, 6].map(|n| half(u32::from(u16::from_le_bytes([b[n], b[n + 1]]))));
            bytes.chunks_exact(row).flat_map(|line| line[..8 * size[0] as usize].chunks_exact(8).map(halves)).collect::<Vec<[f32; 4]>>()
        };
        let passes = Passes::new(device).unwrap();
        let grey = |light: f32| [f16(light) | f16(light) << 16, f16(light) | 0x3c00_0000];
        fill(&scene, DXGI_FORMAT_R16G16_FLOAT, SIZE, vec![0; count]);
        fill(&ours.before, PICTURE, SIZE, vec![grey(1.0); count].concat());
        // The title's camera at a place, looking north and 3 degrees down.
        let eye = |y: f32| {
            let (sin, cos) = (-3f32).to_radians().sin_cos();
            let matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, -sin, cos, 0.0], [0.0, -cos, -sin, 0.0], [-663.0, y, 3.9, 1.0]];
            dlss::camera_matrices(matrix, [0.1, FAR, 50.0, 2.0], [0.1, FAR], 50f32.to_radians(), true).expect("a camera")
        };
        // Where a place is in a camera's picture, and its depth.
        let place = |eye: &Eye, at: [f64; 3]| {
            let times = |v: [f64; 4], m: &[[f32; 4]; 4]| [0, 1, 2, 3].map(|j| (0..4).map(|k| v[k] * f64::from(m[k][j])).sum::<f64>());
            let c = times(times([at[0], at[1], at[2], 1.0], &eye[0]), &eye[1]);
            ([(c[0] / c[3] + 1.0) * 0.5 * f64::from(SIZE[0]), (1.0 - c[1] / c[3]) * 0.5 * f64::from(SIZE[1])], c[2] / c[3])
        };
        let tiles = [SIZE[0] / TILE, SIZE[1] / TILE];
        // The car goes so far in a picture, and the wind blows so far.
        for (step, wind) in [(0.6f32, [0.2f64, 0.3]), (0.6, [-0.1, -0.4]), (-0.6, [0.05, 0.12]), (0.0, [0.3, 0.1])] {
            let (now, before) = (eye(-100.0), eye(-100.0 - step));
            let words = words(SIZE, whole, [1.0, 1.0], 2 | 4, Some(seen(&now, &before)));
            // One drop in the middle of each tile, near ones and far ones, and each falls as fast as it likes; the first tile is nothing else than one.
            let (mut left, mut lit, mut ways) = (vec![0u32; 2 * count], vec![grey(1.0); count], Vec::new());
            for n in 0..tiles[0] * tiles[1] {
                let (i, j) = (n % tiles[0], n / tiles[0]);
                let far = 0.9 * (1.0 + f64::from(n * 7 % 16) * 0.5);
                let fall = -0.27 * (0.8 + 0.4 * f64::from(n * 5 % 11) / 10.0);
                for k in if n == 0 { 0..64 } else { 27..28 } {
                    let (x, y) = (i * TILE + k % 8, j * TILE + k / 8);
                    // From the picture to the world: along the camera's axes.
                    let (sx, sy) = (f64::from(now[1][0][0]), f64::from(now[1][1][1]));
                    let v = [((f64::from(x) + 0.5) / f64::from(SIZE[0]) * 2.0 - 1.0) / sx * far, (1.0 - (f64::from(y) + 0.5) / f64::from(SIZE[1]) * 2.0) / sy * far, far];
                    let world = [0, 1, 2].map(|a| (0..3).map(|b| (v[b] - f64::from(now[0][3][b])) * f64::from(now[0][a][b])).sum::<f64>());
                    let moved = [wind[0], wind[1], fall];
                    let (here, depth) = place(&now, world);
                    let (there, _) = place(&before, [0, 1, 2].map(|a| world[a] - moved[a]));
                    // A hundredth of the way, seen from here: that is how the streak lies.
                    let (near, _) = place(&now, [0, 1, 2].map(|a| world[a] - 0.01 * moved[a]));
                    let pixel = (y * SIZE[0] + x) as usize;
                    left[2 * pixel] = f16((there[0] - here[0]) as f32) | f16((there[1] - here[1]) as f32) << 16;
                    left[2 * pixel + 1] = (depth as f32).to_bits();
                    lit[pixel] = grey(1.5);
                    if k == 27 {
                        ways.push([0, 1].map(|a| (near[a] - here[a]) * 100.0));
                    }
                }
            }
            fill(&picture, PICTURE, SIZE, lit.concat());
            // (The wind is known from the picture before.)
            for _ in 0..4 {
                fill(&ours.left, DXGI_FORMAT_R32G32_UINT, SIZE, left.clone());
                gpu.run(|l| {
                    let turned = uav_turn(ours.left.as_raw(), true);
                    turn(l, std::slice::from_ref(&turned));
                    let of = |texture, format| Some((texture, format));
                    let views = [None, of(&scene, DXGI_FORMAT_R16G16_FLOAT), of(&picture, PICTURE), of(&ours.before, PICTURE)];
                    // SAFETY: an open list, live textures of this size.
                    unsafe { passes.apart(device, l, views, &ours, &words) };
                    turn(l, &[turned.back()]);
                });
                assert_eq!(gpu.complaints(), Vec::<String>::new());
            }
            let found = read(&ours.wind, [1, 1])[0];
            assert!((0..2).all(|a| (f64::from(found[a]) - wind[a]).abs() < 0.02) && (found[2] + 0.27).abs() < 0.03, "{step} {wind:?}: {found:?}");
            let told = read(&ours.tiles, [tiles[0] * TILES, tiles[1]]);
            for (n, way) in ways.iter().enumerate() {
                let [x, y, much, _] = told[n * TILES as usize].map(f64::from);
                let (long, true_) = (x.hypot(y), way[0].hypot(way[1]));
                let off = ((x * way[1] - y * way[0]) / (long * true_)).abs().asin().to_degrees();
                // (Where a drop comes nearly straight at the camera there is no way to speak of.)
                assert!(much > 0.0 && (true_ < 3.0 || off < 2.0 && (long / true_ - 1.0).abs() < 0.05), "{step} {wind:?}, tile {n}: {x} {y} for {way:?}");
            }
            assert!(read(&ours.fallen, SIZE)[..8].iter().all(|p| p[0] > 0.0), "a drop that fills its tile is one too");
            assert!((found[3] - 1.0).abs() < 0.02, "how light it is: {found:?}");
        }
        // One before a lamp is no more than so many times as light as the picture, whose light it was seen to have.
        let lone = 64 * 256 + 128;
        let lamp = |n: usize| grey(if n == lone { 30000.0 } else { 1.0 });
        fill(&picture, PICTURE, SIZE, (0..count).flat_map(lamp).collect());
        fill(&ours.left, DXGI_FORMAT_R32G32_UINT, SIZE, (0..count).flat_map(|n| if n == lone { [0x5000, 0.25f32.to_bits()] } else { [0; 2] }).collect());
        gpu.run(|l| {
            let turned = uav_turn(ours.left.as_raw(), true);
            turn(l, std::slice::from_ref(&turned));
            let views = [None, Some((&scene, DXGI_FORMAT_R16G16_FLOAT)), Some((&picture, PICTURE)), Some((&ours.before, PICTURE))];
            // SAFETY: an open list, live textures of this size.
            unsafe { passes.apart(device, l, views, &ours, &words(SIZE, whole, [1.0, 1.0], 2 | 4, None)) };
            turn(l, &[turned.back()]);
        });
        let light = read(&ours.fallen, SIZE)[lone][0];
        assert!(light > 100.0 && light < 3000.0, "{light}");
        // And drawn out it is one smooth streak: from its middle on each row has less than the one before, no string of beads.
        fill(&ours.fallen, PICTURE, SIZE, (0..count).flat_map(|n| if n == lone { grey(100.0) } else { [0; 2] }).collect());
        for (right, down) in [(0.0f32, 48.0f32), (8.0, 47.0), (22.0, 42.0)] {
            let tile = |n: u32| if n.is_multiple_of(TILES) { [f16(right) | f16(down) << 16, 0x3c00] } else { [0; 2] };
            fill(&ours.tiles, PICTURE, [tiles[0] * TILES, tiles[1]], (0..tiles[1]).flat_map(|_| (0..tiles[0] * TILES).flat_map(tile)).collect());
            fill(&made, PICTURE, whole, vec![0; 2 * 4 * count]);
            // SAFETY: an open list, live textures of these sizes.
            gpu.run(|l| unsafe { passes.fall(device, l, &ours, &made, &words(SIZE, whole, [1.0, 1.0], 0, None)) });
            assert_eq!(gpu.complaints(), Vec::<String>::new());
            let light = read(&made, whole);
            let rows: Vec<f32> = light.chunks_exact(512).map(|row| row.iter().map(|p| p[0]).sum()).collect();
            assert!((129..160).all(|y| rows[y + 1] <= rows[y] * 1.03), "{right} {down}: {:?}", &rows[129..160]);
            let sum: f32 = rows.iter().sum();
            assert!((sum - 400.0).abs() < 12.0 && rows[129 + 12] > 0.5 * rows[129], "{right} {down}: {sum}, {:?}", &rows[129..160]);
        }
    }

    #[test]
    fn what_stands_still_moves_as_the_camera_does() {
        let eye = |x: f32| [[[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [-x, 0.0, 0.0, 1.0]], [[1.0, 0.0, 0.0, 0.0], [0.0, 2.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.1, 0.0]]];
        assert_eq!(then(Some(eye(5000.0))), None, "nothing is known of the picture before");
        // (The same frame again is the same picture.)
        assert_eq!(then(Some(eye(5000.0))), None);
        // One step to the right moves what stands 4 m away and right before it a quarter of that back.
        let way = picture_to_picture(&eye(5001.0), &eye(5000.0));
        let (depth, at) = (0.1 / 4.0, |row: usize| way[row]);
        let was: Vec<f32> = (0..4).map(|k| depth * at(2)[k] + at(3)[k]).collect();
        assert!((was[0] / was[3] - 0.25).abs() < 1e-5 && was[1].abs() < 1e-6 && was[3] > 0.0, "{was:?}");
    }

    /// The half next to a number that is none of the least.
    fn f16(value: f32) -> u32 {
        let bits = (value.abs() * 2f32.powi(-112)).to_bits() + 0x1000;
        if value.abs() < 1e-4 { 0 } else { bits >> 13 & 0x7fff | u32::from(value < 0.0) << 15 }
    }

    /// A half's number.
    fn half(word: u32) -> f32 {
        let (exponent, rest) = (word >> 10 & 31, (word & 1023) as f32 / 1024.0);
        let size = if exponent == 0 { rest * 2f32.powi(-14) } else { (1.0 + rest) * 2f32.powi(exponent as i32 - 15) };
        if word >> 15 != 0 { -size } else { size }
    }
}
