// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Rain that leaves behind it what it is: while DLSS makes the picture, a drop's motion is that of its own pixels alone.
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
//! is as in play.
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface as _;

use super::dlss::{self, Inputs, srv_turn, turn, uav_turn};
use super::hlsl;
use super::rrdecode::{Kept, texture};
use crate::d3d::err;

/// The pixel program that draws the rain among what can be seen through, before its colour.
const DROPS: u64 = 0x6497_4027_a11d_aa59;
/// Where it takes that picture from: a table of the title's and the entry in it. (By the number in the table's words, not as a view of its own.)
pub(super) const WRITES: (u8, u32) = (0, 246);

/// What becomes of the drops' vectors and depth.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Way {
    /// The vectors count for the drops' own pixels, the depth for nobody.
    Alone = 1,
    /// Neither is left anywhere.
    Neither,
    /// Both go where the title has them.
    Titles,
}

const ALL: [Way; 3] = [Way::Alone, Way::Neither, Way::Titles];

/// What a scene has tried last (0: nothing).
static TRIED: AtomicU8 = AtomicU8::new(0);

fn way() -> Way {
    static WANTED: OnceLock<Way> = OnceLock::new();
    let tried = TRIED.load(Relaxed);
    ALL.into_iter().find(|&w| w as u8 == tried).unwrap_or_else(|| {
        *WANTED.get_or_init(|| match std::env::var("LARP_RAIN_VECTORS").as_deref().map(str::trim) {
            Ok("1") => Way::Titles,
            Ok("0") => Way::Neither,
            _ => Way::Alone,
        })
    })
}

/// For a scene: `alone` (as in play), `off` or `on`, the title's way.
pub(crate) fn try_out(value: &str) -> Result<(), String> {
    let way = match value {
        "alone" => 0,
        "off" => Way::Neither as u8,
        "on" => Way::Titles as u8,
        _ => return Err("it is alone, on or off".into()),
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

/// So many of DLSS's pictures look for drops after some were drawn. (One would do, if nobody ever left one out.)
const LOOKS: u32 = 2;
static LOOK: AtomicU32 = AtomicU32::new(0);

/// What the drops write in a picture of this `size`.
pub(super) fn instead(size: [u32; 2]) -> Instead {
    if way() != Way::Alone || pass().is_none() {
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

/// Of a size: what the drops leave, for good as shaders write it, and the scene's vectors with the drops', at home in `COMMON`.
#[derive(Clone)]
struct Ours {
    left: ID3D12Resource,
    vectors: ID3D12Resource,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Ours {}

fn ours(size: [u32; 2]) -> Option<Ours> {
    static KEPT: Mutex<Kept<[u32; 2], Ours>> = Mutex::new(Kept::new());
    let now = super::frames::now();
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(ours) = kept.of(size, now) {
        return Some(ours);
    }
    let device = &super::card::get()?.device;
    let made = texture(device, size, DXGI_FORMAT_R32G32_UINT, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS)
        .and_then(|left| Ok(Ours { left, vectors: texture(device, size, DXGI_FORMAT_R16G16_FLOAT, D3D12_BARRIER_LAYOUT_COMMON)? }))
        .inspect_err(|why| tracing::warn!(why = why.why(), "PC renderer: no room for the motion of the rain"))
        .ok()?;
    Some(kept.keep(size, made, now))
}

/// A side of the square of pixels a thread group works on.
const GROUP: u32 = 8;
/// Its views, and so many sets of them in turn: more than there are frames under way.
const VIEWS: u32 = 4;
const SETS: u32 = 16;
const ENTRY: &str = "drops_motion";

struct Pass {
    root: ID3D12RootSignature,
    program: ID3D12PipelineState,
    views: ID3D12DescriptorHeap,
    next: AtomicU32,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

/// The pass, if it is made. The first call has a thread make it.
fn pass() -> Option<&'static Pass> {
    static MADE: OnceLock<Option<Pass>> = OnceLock::new();
    static BEGUN: OnceLock<()> = OnceLock::new();
    if BEGUN.get().is_none() && BEGUN.set(()).is_ok() {
        let make = || {
            let made = super::card::get().ok_or("there is no device".to_owned()).and_then(|card| Pass::new(&card.device));
            let _ = MADE.set(made.inspect_err(|why| tracing::warn!(why, "PC renderer: the rain leaves no motion for DLSS in this run")).ok());
        };
        let _ = std::thread::Builder::new().name("rain".into()).spawn(make);
    }
    MADE.get()?.as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> Result<Pass, String> {
        let code = hlsl::compile(include_str!("../../shaders/drops.hlsl"), ENTRY, "cs_5_1")?;
        let range = |kind, at| D3D12_DESCRIPTOR_RANGE { RangeType: kind, NumDescriptors: 2, OffsetInDescriptorsFromTableStart: at, ..Default::default() };
        let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 2)];
        let parameters = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { Num32BitValues: 3, ..Default::default() } },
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
        let desc = D3D12_ROOT_SIGNATURE_DESC { NumParameters: parameters.len() as u32, pParameters: parameters.as_ptr(), ..Default::default() };
        // SAFETY: descriptions that live for the calls, a program of ours.
        unsafe {
            let mut blob: Option<ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).map_err(err("the rain's root signature"))?;
            let blob = blob.ok_or("the rain's root signature: nothing came")?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes).map_err(err("the rain's root signature"))?;
            let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            let program = device.CreateComputePipelineState(&desc).map_err(err("the rain's program"));
            std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
            let heap = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: VIEWS * SETS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            };
            let views = device.CreateDescriptorHeap(&heap).map_err(err("the rain's views"))?;
            Ok(Pass { root, program: program?, views, next: AtomicU32::new(0) })
        }
    }

    /// Records it. `depth`, if it can be read, and `vectors`, each with the format to view it in, are read by shaders by now, and what `ours` has is written.
    ///
    /// # Safety
    /// An open list; textures of this size that live until it has run.
    unsafe fn dispatch(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, depth: Option<(&ID3D12Resource, u32, bool)>, vectors: (&ID3D12Resource, u32), ours: &Ours, size: [u32; 2]) {
        let read = |format: u32| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT(format as i32),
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
            match depth {
                Some((depth, format, _)) => device.CreateShaderResourceView(depth, Some(&read(format)), cpu(0)),
                None => device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&read(DXGI_FORMAT_R32_FLOAT.0 as u32)), cpu(0)),
            }
            device.CreateShaderResourceView(vectors.0, Some(&read(vectors.1)), cpu(1));
            device.CreateUnorderedAccessView(&ours.left, None::<&ID3D12Resource>, Some(&written(DXGI_FORMAT_R32G32_UINT)), cpu(2));
            device.CreateUnorderedAccessView(&ours.vectors, None::<&ID3D12Resource>, Some(&written(DXGI_FORMAT_R16G16_FLOAT)), cpu(3));
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetComputeRootSignature(&self.root);
            list.SetPipelineState(&self.program);
            let words = [size[0], size[1], depth.map_or(0, |(.., larger)| 1 | u32::from(larger) << 1)];
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.views.GetGPUDescriptorHandleForHeapStart().ptr + u64::from(at) });
            self.waits(list);
            list.Dispatch(size[0].div_ceil(GROUP), size[1].div_ceil(GROUP), 1);
            self.waits(list);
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

/// The vectors DLSS is to be given in the place of the scene's, with those of the drops among them; none: no drop was drawn, or theirs do not count. Everything is
/// at home before and after, and what the list had set is not.
pub(super) fn motion(list: &ID3D12GraphicsCommandList7, input: &Inputs, vectors: &super::textures::Tex) -> Option<ID3D12Resource> {
    LOOK.fetch_update(Relaxed, Relaxed, |n| n.checked_sub(1)).ok()?;
    let (pass, ours, card) = (pass()?, ours(input.render)?, super::card::get()?);
    let depth = input.depth_tex.as_ref().filter(|_| input.depth_format != 0).map(|tex| (tex.viewed(false, 0), input.depth_format, input.flags & dlss::FFX_DEPTH_INVERTED != 0));
    let format = vectors.view(None, false).map(|(words, _)| words[0]).filter(|&f| f != 0).unwrap_or(vectors.format);
    let mut turns = vec![srv_turn(vectors.viewed(false, 0).as_raw(), true), uav_turn(ours.vectors.as_raw(), true)];
    turns.extend(depth.map(|(depth, ..)| srv_turn(depth.as_raw(), true)));
    turn(list, &turns);
    // SAFETY: an open list of ours; the title's textures live as long as the frame, ours for some frames more.
    unsafe { pass.dispatch(&card.device, list, depth, (vectors.viewed(false, 0), format), &ours, input.render) };
    turn(list, &turns.iter().map(dlss::Turn::back).collect::<Vec<_>>());
    Some(ours.vectors)
}

#[cfg(test)]
mod tests {
    use super::super::testgpu::{Gpu, committed};
    use super::*;

    #[test]
    fn a_scene_says_where_the_drops_leave_their_motion() {
        assert_eq!(way(), Way::Alone);
        for (value, now) in [("on", Way::Titles), ("off", Way::Neither), ("alone", Way::Alone)] {
            assert!(try_out(value).is_ok() && way() == now, "{value}");
        }
        assert!(try_out("1").is_err() && way() == Way::Alone);
        // (There is no DLSS here, and the title's own way of smoothing knows what to do with the drops.)
        assert!(!drawn_by(Some(DROPS)) && !drawn_by(Some(1)) && !drawn_by(None));
    }

    #[test]
    fn the_program_compiles() {
        if let Err(why) = hlsl::compile(include_str!("../../shaders/drops.hlsl"), ENTRY, "cs_5_1") {
            assert!(why.contains("d3dcompiler_47"), "{why}");
        }
    }

    /// On the card: a drop's motion is there for its own pixel, one behind a pane leaves none, and nothing of them is left for the next picture.
    #[test]
    fn a_drops_motion_is_that_of_its_own_pixel() {
        let Some(gpu) = Gpu::get() else { return };
        let (device, size) = (&gpu.device, [64u32, 16u32]);
        let count = (size[0] * size[1]) as usize;
        let new = |format, home| texture(device, size, format, home).map_err(|e| e.why()).expect("a texture");
        let (scene, depth) = (new(DXGI_FORMAT_R16G16_FLOAT, D3D12_BARRIER_LAYOUT_COMMON), new(DXGI_FORMAT_R32_FLOAT, D3D12_BARRIER_LAYOUT_COMMON));
        // (Copies take textures in `COMMON` as they are.)
        let ours = Ours { left: new(DXGI_FORMAT_R32G32_UINT, D3D12_BARRIER_LAYOUT_COMMON), vectors: new(DXGI_FORMAT_R16G16_FLOAT, D3D12_BARRIER_LAYOUT_COMMON) };
        let buffer = committed(device, D3D12_HEAP_TYPE_DEFAULT, 1 << 20, D3D12_RESOURCE_FLAG_NONE);
        let whole = |t: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(t.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            ..Default::default()
        };
        let rows = |format, each: u32| D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(buffer.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size[0], Height: size[1], Depth: 1, RowPitch: each * size[0] },
                },
            },
        };
        let fill = |t: &ID3D12Resource, format, words: Vec<u32>| {
            // SAFETY: plain numbers.
            gpu.write_buffer(&buffer, 0, unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), 4 * words.len()) });
            // SAFETY: an open list, live resources of these sizes.
            gpu.run(|l| unsafe { l.CopyTextureRegion(&whole(t), 0, 0, 0, &rows(format, (4 * words.len() / count) as u32), None) });
        };
        let (still, falls, pane, drop) = (0x3800_3400u32, 0x4900_b800u32, 0.5f32, 0.25f32);
        // Three pixels have a drop; before the second there is a pane.
        let (near, hidden, other) = (5 * 64 + 7, 5 * 64 + 20, 9 * 64 + 63);
        fill(&scene, DXGI_FORMAT_R16G16_FLOAT, vec![still; count]);
        fill(&depth, DXGI_FORMAT_R32_FLOAT, (0..count).map(|n| if n == hidden { pane } else { 0.01 }.to_bits()).collect());
        fill(&ours.left, DXGI_FORMAT_R32G32_UINT, (0..count).flat_map(|n| if [near, hidden, other].contains(&n) { [falls, drop.to_bits()] } else { [0; 2] }).collect());
        let pass = Pass::new(device).unwrap();
        let one = || {
            gpu.run(|l| {
                let turns = [srv_turn(scene.as_raw(), true), srv_turn(depth.as_raw(), true), uav_turn(ours.left.as_raw(), true), uav_turn(ours.vectors.as_raw(), true)];
                turn(l, &turns);
                // SAFETY: an open list, live textures of this size.
                unsafe { pass.dispatch(device, l, Some((&depth, DXGI_FORMAT_R32_FLOAT.0 as u32, true)), (&scene, DXGI_FORMAT_R16G16_FLOAT.0 as u32), &ours, size) };
                turn(l, &turns.iter().map(dlss::Turn::back).collect::<Vec<_>>());
            });
            // SAFETY: as above.
            gpu.run(|l| unsafe { l.CopyTextureRegion(&rows(DXGI_FORMAT_R16G16_FLOAT, 4), 0, 0, 0, &whole(&ours.vectors), None) });
            gpu.read_buffer(&buffer, 0, 4 * count as u64).chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect::<Vec<u32>>()
        };
        let made = one();
        assert_eq!(gpu.complaints(), Vec::<String>::new());
        assert!((0..count).all(|n| made[n] == if n == near || n == other { falls } else { still }), "{:x} {:x} {:x} {:x}", made[near], made[near + 1], made[hidden], made[other]);
        assert!(one().iter().all(|&v| v == still), "a drop of the picture before");
    }
}
