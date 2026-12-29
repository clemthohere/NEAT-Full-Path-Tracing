// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! The grain of ground while Ray Reconstruction makes the picture: what each stone of a wet street mirrors goes into what it made.
//!
//! Asphalt in the rain mirrors a lamp as glitter: one stone in ten leans so that it has the lamp in it, and has ten times the light. Those dots are real, two pictures
//! of a reference have them at the same stones, and a photograph of a wet street at night is full of them. But a picture that is to be made larger is shifted by another
//! part of a pixel in each frame and hits another stone, so they come and go in it as noise does. Ray Reconstruction took them for that: it left a smooth red patch where
//! a red light stands in the road, with half of its light.
//!
//! So the path tracer gives it what ground without grain would mirror, and beside that how many times as much each pixel's own stone has (`grained` of
//! `shaders/paths/stages.hlsl`). The pass before Ray Reconstruction says how much of the picture that is (`sparks_out` of `shaders/rr_decode.hlsl`), and here it comes back
//! into the finished one ([`back`], `shaders/sparks.hlsl`): times the mean over the frames, as fine as that picture is. On the mean that is 1, so no light is lost and none
//! is added. What mirrors and bounced light take from the last picture was kept before ([`super::shown`]): they see the ground without grain.
//!
//! Until the program is made, and where Ray Reconstruction does not run, the ground in the picture has its grain itself ([`wanted`]).
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface as _;

use super::dlss::{self, srv_turn, turn, uav_turn};
use super::hlsl;
use super::rrdecode::{Kept, RecordError, texture, wait_for_blocks};
use crate::d3d::err;

/// A side of the square of pixels a thread group works on, and of a tile that has it written down when its grain was.
const GROUP: u32 = 8;
/// Two views are read, the others are written; so many sets of them in turn, more than there are frames under way.
const VIEWS: u32 = 8;
const SETS: u32 = 16;
/// The name of its entry: a compiled program is known by that ([`hlsl::compile`]).
const NAME: &str = "sparks_back";
/// So many of the engine's frames after the last picture that had it put back the path tracer goes on to leave the grain out.
const LASTS: u64 = 3;
/// So many times the round of the picture's shifts the mean goes over while nothing moves.
const ROUNDS: u32 = 3;

/// How the finished picture comes from the one that Ray Reconstruction was given.
pub(super) struct View {
    /// The size of that one,
    pub(super) size: [u32; 2],
    /// from a motion vector to its pixels,
    pub(super) scale: [f32; 2],
    /// by how much it is shifted, in its pixels, and after how many frames that begins again.
    pub(super) shift: [f32; 2],
    pub(super) phases: u32,
    /// Nothing is as it was in the last one.
    pub(super) reset: bool,
    /// What Ray Reconstruction lost of light without noise comes back too.
    pub(super) whole: bool,
}

/// The constants of the source.
type Words = [u32; 11];

/// Of a size of the finished picture, in unordered access for good: by how much more or less light its pixels have for their grain, in this frame and the last, and of each
/// tile when that was written and what Ray Reconstruction lost there.
#[derive(Clone)]
struct Ours {
    grain: [ID3D12Resource; 2],
    tiles: [ID3D12Resource; 2],
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Ours {}

impl Ours {
    fn new(device: &ID3D12Device, size: [u32; 2]) -> Result<Ours, RecordError> {
        let new = |size, format| texture(device, size, format, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS);
        let (each, tiles) = (|| new(size, DXGI_FORMAT_R32_UINT), || new(size.map(|n| n.div_ceil(GROUP)), DXGI_FORMAT_R32G32_UINT));
        Ok(Ours { grain: [each()?, each()?], tiles: [tiles()?, tiles()?] })
    }
}

fn ours(device: &ID3D12Device, size: [u32; 2]) -> Option<Ours> {
    static KEPT: Mutex<Kept<[u32; 2], Ours>> = Mutex::new(Kept::new());
    let now = super::frames::now();
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(ours) = kept.of(size, now) {
        return Some(ours);
    }
    let made = Ours::new(device, size).inspect_err(|why| tracing::warn!(why = why.why(), "path tracing: no room for the grain of the ground")).ok()?;
    Some(kept.keep(size, made, now))
}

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

/// The program, if it is made. The first call has a thread make it.
fn pass() -> Option<&'static Pass> {
    static MADE: OnceLock<Option<Pass>> = OnceLock::new();
    static BEGUN: AtomicBool = AtomicBool::new(false);
    if !BEGUN.load(Relaxed) && !BEGUN.swap(true, Relaxed) {
        let make = || {
            let made = super::card::get().ok_or("there is no device".to_owned()).and_then(|card| Pass::new(&card.device));
            let _ = MADE.set(made.inspect_err(|why| tracing::warn!(why, "path tracing: Ray Reconstruction takes the grain of wet ground for noise in this run")).ok());
        };
        let _ = std::thread::Builder::new().name("sparks".into()).spawn(make);
    }
    MADE.get()?.as_ref()
}

/// The engine's frame in which it was last put back; 0: it never was.
static BACK: AtomicU64 = AtomicU64::new(0);

/// Whether the path tracer is to leave the grain out of the picture, for it is put back.
pub(super) fn wanted() -> bool {
    let last = BACK.load(Relaxed);
    last != 0 && super::frames::now() <= last + LASTS
}

/// The format to view a picture of light in that shaders write.
fn light(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    matches!(format, DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS).then_some(DXGI_FORMAT_R16G16B16A16_FLOAT)
}

/// The same for the motion vectors, which are only read.
fn motion(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_R16G16_TYPELESS => DXGI_FORMAT_R16G16_FLOAT,
        DXGI_FORMAT_R32G32_TYPELESS => DXGI_FORMAT_R32G32_FLOAT,
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        other => other,
    }
}

impl Pass {
    fn new(device: &ID3D12Device) -> Result<Pass, String> {
        let code = hlsl::compile(include_str!("../../shaders/sparks.hlsl"), NAME, "cs_5_1")?;
        let range = |kind, count, at| D3D12_DESCRIPTOR_RANGE { RangeType: kind, NumDescriptors: count, OffsetInDescriptorsFromTableStart: at, ..Default::default() };
        let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 2, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, VIEWS - 2, 2)];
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
        let desc = D3D12_ROOT_SIGNATURE_DESC { NumParameters: parameters.len() as u32, pParameters: parameters.as_ptr(), ..Default::default() };
        // SAFETY: descriptions that live for the calls, a program of ours.
        unsafe {
            let mut blob: Option<ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).map_err(err("the grain's root signature"))?;
            let blob = blob.ok_or("the grain's root signature: nothing came")?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes).map_err(err("the grain's root signature"))?;
            let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            let program = device.CreateComputePipelineState(&desc).map_err(err("the grain's program"));
            std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
            let heap = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: VIEWS * SETS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            };
            let views = device.CreateDescriptorHeap(&heap).map_err(err("the grain's views"))?;
            Ok(Pass { root, program: program?, views, next: AtomicU32::new(0) })
        }
    }

    /// Records it. `sparks` is in unordered access for good, as [`Ours`] is; the vectors and `made` are at home before and after. `tick`: of this one, 1 more than in the
    /// last frame if that is what was before.
    ///
    /// # Safety
    /// An open list; textures that live until it has run. The list's heap, root signature and program are ours then.
    #[allow(clippy::too_many_arguments, reason = "one dispatch's inputs")]
    unsafe fn record(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, sparks: &ID3D12Resource, [vectors, given]: [&ID3D12Resource; 2], made: &ID3D12Resource, ours: &Ours, view: &View, tick: u32) {
        let turns = [srv_turn(vectors.as_raw(), true), srv_turn(given.as_raw(), true), uav_turn(made.as_raw(), true)];
        turn(list, &turns);
        // SAFETY: the caller's; a set of views that no frame under way reads.
        unsafe {
            let (of, moves) = (made.GetDesc(), motion(vectors.GetDesc().Format));
            let whole = [of.Width as u32, of.Height];
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let at = self.next.fetch_add(1, Relaxed) % SETS * VIEWS * step;
            let cpu = |n: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.views.GetCPUDescriptorHandleForHeapStart().ptr + (at + n * step) as usize };
            let read = |format| D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
            };
            device.CreateShaderResourceView(vectors, Some(&read(moves)), cpu(0));
            device.CreateShaderResourceView(given, Some(&read(DXGI_FORMAT_R16G16B16A16_FLOAT)), cpu(1));
            let (now, last) = ((tick & 1) as usize, (tick & 1 ^ 1) as usize);
            let written = [
                (sparks, DXGI_FORMAT_R32G32_UINT),
                (made, DXGI_FORMAT_R16G16B16A16_FLOAT),
                (&ours.grain[last], DXGI_FORMAT_R32_UINT),
                (&ours.grain[now], DXGI_FORMAT_R32_UINT),
                (&ours.tiles[last], DXGI_FORMAT_R32G32_UINT),
                (&ours.tiles[now], DXGI_FORMAT_R32G32_UINT),
            ];
            for (n, (texture, format)) in (2..).zip(written) {
                let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC { Format: format, ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D, ..Default::default() };
                device.CreateUnorderedAccessView(texture, None::<&ID3D12Resource>, Some(&desc), cpu(n));
            }
            let still = (view.phases.max(1) * ROUNDS) as f32;
            let [w, h] = view.size;
            let words: Words = [w, h, whole[0], whole[1], view.scale[0].to_bits(), view.scale[1].to_bits(), view.shift[0].to_bits(), view.shift[1].to_bits(), tick, still.to_bits(), f32::from(u8::from(view.whole)).to_bits()];
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetComputeRootSignature(&self.root);
            list.SetPipelineState(&self.program);
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.views.GetGPUDescriptorHandleForHeapStart().ptr + u64::from(at) });
            // (The pass before Ray Reconstruction wrote the grain, and the last picture's what was kept.)
            wait_for_blocks(list);
            list.Dispatch(whole[0].div_ceil(GROUP), whole[1].div_ceil(GROUP), 1);
            wait_for_blocks(list);
        }
        turn(list, &turns.iter().map(dlss::Turn::back).collect::<Vec<_>>());
    }
}

/// Puts the grain of the ground (`sparks`, of the light that this picture was made of) into `made`, what Ray Reconstruction wrote in this list from `given`. Everything
/// is at home before and after, and what the list had set is not.
pub(super) fn back(list: &ID3D12GraphicsCommandList7, sparks: &ID3D12Resource, [vectors, given]: [&ID3D12Resource; 2], made: &ID3D12Resource, view: &View) {
    let (Some(card), Some(pass)) = (super::card::get(), pass()) else { return };
    // SAFETY: a plain query.
    let of = unsafe { made.GetDesc() };
    if light(of.Format).is_none() || view.size.contains(&0) {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::warn!("path tracing: the grain of wet ground cannot go into a picture of format {} (said once)", of.Format.0));
        return;
    }
    let size = [of.Width as u32, of.Height];
    let Some(ours) = ours(&card.device, size) else { return };
    // (Two frames without it, a cut of the camera, a picture of another size: what was kept is of another view.)
    static LAST: Mutex<(u32, u64, [u32; 2])> = Mutex::new((1, 0, [0; 2]));
    let now = super::frames::now();
    let tick = {
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        let goes_on = !view.reset && last.2 == size && now <= last.1 + 2;
        *last = (last.0.wrapping_add(if goes_on { 1 } else { 3 }), now, size);
        last.0
    };
    // SAFETY: an open list of ours; the title's textures live as long as the frame, ours for some frames more.
    unsafe { pass.record(&card.device, list, sparks, [vectors, given], made, &ours, view, tick) };
    if BACK.swap(now.max(1), Relaxed) == 0 {
        tracing::info!("path tracing: the grain of the ground goes into the finished picture (said once)");
    }
}

#[cfg(test)]
mod tests {
    use super::super::testgpu::{Gpu, committed};
    use super::*;

    /// As the shaders pack light: 9 bits each and what they have in common.
    fn pack9(light: f32) -> u32 {
        let e = light.max(6e-5).log2().floor() as i32 + 1;
        let m = ((light / 2f32.powi(e - 9)).round() as u32).min(511);
        m | m << 9 | m << 18 | ((e + 15) as u32) << 27
    }

    fn half(word: u32) -> f32 {
        let (exponent, rest) = (word >> 10 & 31, (word & 1023) as f32 / 1024.0);
        if exponent == 0 { rest * 2f32.powi(-14) } else { (1.0 + rest) * 2f32.powi(exponent as i32 - 15) }
    }

    #[test]
    fn each_stone_gets_its_light_and_the_ground_keeps_all_of_it() {
        let Some(gpu) = Gpu::get() else { return };
        const SIZE: [u32; 2] = [32, 16];
        let (device, whole) = (&gpu.device, SIZE.map(|n| 2 * n));
        let new = |size, format, home| texture(device, size, format, home).map_err(|e| e.why()).expect("a texture");
        let common = D3D12_BARRIER_LAYOUT_COMMON;
        let (sparks, vectors, made) = (new(SIZE, DXGI_FORMAT_R32G32_UINT, common), new(SIZE, DXGI_FORMAT_R16G16_FLOAT, common), new(whole, DXGI_FORMAT_R16G16B16A16_FLOAT, common));
        let given = new(SIZE, DXGI_FORMAT_R16G16B16A16_FLOAT, common);
        let ours = Ours::new(device, whole).map_err(|e| e.why()).expect("textures");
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
        let pass = Pass::new(device).unwrap();
        // One frame of a picture that Ray Reconstruction made as "kept" says, and what comes out.
        let frame = |tick: u32, shift: [f32; 2], kept: Vec<[u32; 2]>| {
            fill(&made, DXGI_FORMAT_R16G16B16A16_FLOAT, whole, kept.concat());
            gpu.run(|l| {
                let grain = uav_turn(sparks.as_raw(), true);
                turn(l, std::slice::from_ref(&grain));
                let view = View { size: SIZE, scale: [1.0; 2], shift, phases: 4, reset: false, whole: true };
                // SAFETY: an open list, live textures of these sizes.
                unsafe { pass.record(device, l, &sparks, [&vectors, &given], &made, &ours, &view, tick) };
                turn(l, &[grain.back()]);
            });
            assert_eq!(gpu.complaints(), Vec::<String>::new());
            // SAFETY: as above.
            gpu.run(|l| unsafe { l.CopyTextureRegion(&rows(DXGI_FORMAT_R16G16B16A16_FLOAT, whole, 8), 0, 0, 0, &all(&made), None) });
            let light = gpu.read_buffer(&buffer, 0, 8 * u64::from(whole[0] * whole[1]));
            light.chunks_exact(8).map(|b| half(u32::from(u16::from_le_bytes([b[0], b[1]])))).collect::<Vec<f32>>()
        };
        // Stones of a pixel of the larger picture: one in four has four times the light, the others none.
        let shines = |x: i32, y: i32| (x * 7 + y * 3).rem_euclid(4) == 0;
        let pixels = (whole[0] * whole[1]) as usize;
        const ROUND: [[f32; 2]; 4] = [[-0.25, -0.25], [0.25, 0.25], [-0.25, 0.25], [0.25, -0.25]];
        // The right half of the picture is no ground.
        let ground = |x: u32| x < SIZE[0] / 2;
        fill(&vectors, DXGI_FORMAT_R16G16_FLOAT, SIZE, vec![0; (SIZE[0] * SIZE[1]) as usize]);
        fill(&given, DXGI_FORMAT_R16G16B16A16_FLOAT, SIZE, vec![[0x3c00_3c00u32, 0x3c00_3c00]; (SIZE[0] * SIZE[1]) as usize].concat());
        // Half of the light there is mirrored, and Ray Reconstruction kept it all; nearly all is, and it lost half of that: the ground has all of it in both.
        for (part, kept, start) in [(0.5, [0x3c00_3c00u32, 0x3c00_3c00], 5), (0.95, [0x3800_3800, 0x3800_3800], 1005)] {
            let mut light = Vec::new();
            for n in 0..64u32 {
                let shift = ROUND[(n % 4) as usize];
                // (What lies at the middle of a pixel is that far from there in the picture that stands still.)
                let at = |i: u32, s: f32| ((i as f32 + 0.5 - s) * 2.0).floor() as i32;
                let words = (0..SIZE[1]).flat_map(|y| (0..SIZE[0]).map(move |x| [x, y])).flat_map(|[x, y]| {
                    if ground(x) { [pack9(if shines(at(x, shift[0]), at(y, shift[1])) { 4.0 } else { 0.0 }), pack9(part)] } else { [0; 2] }
                });
                fill(&sparks, DXGI_FORMAT_R32G32_UINT, SIZE, words.collect());
                light = frame(n + start, shift, vec![kept; pixels]);
            }
            let at = |x: u32, y: u32| light[(y * whole[0] + x) as usize];
            let (mut sum, mut bright, mut dark) = (0.0, Vec::new(), Vec::new());
            for (y, x) in (0..whole[1]).flat_map(|y| (0..whole[0]).map(move |x| (y, x))) {
                if x >= whole[0] / 2 {
                    assert_eq!(at(x, y), half(kept[0] & 0xffff), "no ground at {x} {y}");
                    continue;
                }
                sum += at(x, y);
                if shines(x as i32, y as i32) { bright.push(at(x, y)) } else { dark.push(at(x, y)) }
            }
            let mean = sum / (pixels / 2) as f32;
            assert!((mean - 1.0).abs() < 0.03, "all the light: {mean}");
            let least = |v: &[f32]| v.iter().copied().fold(f32::MAX, f32::min);
            let most = |v: &[f32]| v.iter().copied().fold(0.0, f32::max);
            // The rest of the light is no mirror's: so much where the stone has none, and three times the mirror's more where it has four times as much.
            let (dim, lit) = (1.0 - part, 1.0 + 3.0 * part);
            assert!(least(&bright) > 0.88 * lit && most(&bright) < 1.08 * lit, "{} to {} of {lit}", least(&bright), most(&bright));
            assert!(least(&dark) > dim - 0.05 && most(&dark) < dim + 0.15, "{} to {} of {dim}", least(&dark), most(&dark));
        }
        // And on the move: all the ground goes by, four pixels a frame, and still has all of its light.
        fill(&vectors, DXGI_FORMAT_R16G16_FLOAT, SIZE, vec![0xc000; (SIZE[0] * SIZE[1]) as usize]);
        let smooth = (0..SIZE[0] * SIZE[1]).flat_map(|n| if ground(n % SIZE[0]) { [pack9(1.0), pack9(0.95)] } else { [0; 2] });
        fill(&sparks, DXGI_FORMAT_R32G32_UINT, SIZE, smooth.collect());
        let half_lost = || vec![[0x3800_3800u32, 0x3800_3800]; pixels];
        let light = (0..64).map(|n| frame(n + 2005, [0.0; 2], half_lost())).last().unwrap();
        for (n, light) in light.iter().enumerate().filter(|(n, _)| (n % whole[0] as usize) < whole[0] as usize / 2) {
            assert!((light - 1.0).abs() < 0.05, "at {n}: {light}");
        }
        // Then a tile that misses a lamp for some frames, which Ray Reconstruction does not: no dark square. (Nor does what stands before the ground, a leg, shine at its edge.)
        fill(&vectors, DXGI_FORMAT_R16G16_FLOAT, SIZE, vec![0; (SIZE[0] * SIZE[1]) as usize]);
        let square = |n: u32| (8..12).contains(&(n % SIZE[0])) && (4..8).contains(&(n / SIZE[0]));
        let misses = (0..SIZE[0] * SIZE[1]).flat_map(|n| if square(n) { [0x2e66_2e66u32, 0x2e66_2e66] } else { [0x3c00_3c00; 2] });
        fill(&given, DXGI_FORMAT_R16G16B16A16_FLOAT, SIZE, misses.collect());
        let fewer = (0..SIZE[0] * SIZE[1]).flat_map(|n| if ground(n % SIZE[0]) { [pack9(1.0), pack9(if square(n) { 0.095 } else { 0.95 })] } else { [0; 2] });
        fill(&sparks, DXGI_FORMAT_R32G32_UINT, SIZE, fewer.collect());
        let leg = |n: u32| n % whole[0] == 3;
        let light = (0..6).map(|n| frame(n + 2069, [0.0; 2], (0..pixels as u32).map(|n| if leg(n) { [0x2c00_2c00u32, 0x2c00_2c00] } else { [0x3800_3800; 2] }).collect())).last().unwrap();
        for (n, light) in light.iter().enumerate().filter(|(n, _)| (n % whole[0] as usize) < whole[0] as usize / 2) {
            assert!(if leg(n as u32) { *light < 0.07 } else { *light > 0.8 && *light < 1.05 }, "at {n}: {light}");
        }
    }

    // LAB: a street goes by, stops, and stands, with a post before it, a kerb, and a tile that misses its lamp for six frames.
    #[test]
    fn lab_street() {
        let Some(gpu) = Gpu::get() else { return };
        const SIZE: [u32; 2] = [128, 72];
        let (device, whole) = (&gpu.device, SIZE.map(|n| 2 * n));
        let (w, h) = (whole[0] as usize, whole[1] as usize);
        let common = D3D12_BARRIER_LAYOUT_COMMON;
        let new = |size, format| texture(device, size, format, common).map_err(|e| e.why()).expect("a texture");
        let (sparks, vectors, made) = (new(SIZE, DXGI_FORMAT_R32G32_UINT), new(SIZE, DXGI_FORMAT_R32G32_FLOAT), new(whole, DXGI_FORMAT_R16G16B16A16_FLOAT));
        let given = new(SIZE, DXGI_FORMAT_R16G16B16A16_FLOAT);
        let ours = Ours::new(device, whole).map_err(|e| e.why()).expect("textures");
        let buffer = committed(device, D3D12_HEAP_TYPE_DEFAULT, 1 << 20, D3D12_RESOURCE_FLAG_NONE);
        let all = |t: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::ManuallyDrop::new(Some(t.clone())), Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, ..Default::default() };
        let rows = |format, size: [u32; 2], each: u32| D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(buffer.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size[0], Height: size[1], Depth: 1, RowPitch: each * size[0] } } },
        };
        let fill = |t: &ID3D12Resource, format, size: [u32; 2], words: Vec<u32>| {
            gpu.write_buffer(&buffer, 0, unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), 4 * words.len()) });
            gpu.run(|l| unsafe { l.CopyTextureRegion(&all(t), 0, 0, 0, &rows(format, size, 4 * words.len() as u32 / (size[0] * size[1])), None) });
        };
        let to_half = |v: f32| -> u32 { let v = v.max(6.2e-5); let e = v.log2().floor() as i32; let m = ((v / 2f32.powi(e) - 1.0) * 1024.0).round() as u32; ((e + 15) as u32) << 10 | m.min(1023) };
        let texel = |v: f32| { let x = to_half(v); [x | x << 16, x | 0x3c00_0000] };
        let hash = |x: i32, y: i32, k: u32| { let mut v = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ k; v ^= v >> 16; v = v.wrapping_mul(0x7feb_352d); v ^= v >> 15; v = v.wrapping_mul(0x846c_a68b); ((v ^ v >> 16) >> 8) as f32 / 16_777_216.0 };
        let stone = |x: f32, y: f32| if hash((x * 1.5).floor() as i32, (y * 1.5).floor() as i32, 1) < 0.03 { 22.0 } else { 0.3505f32 };
        let paint = |x: f32, y: f32| 0.5 + hash((x * 1.05).floor() as i32, (y * 1.05).floor() as i32, 2);
        let halton = |mut i: u32, b: u32| { let (mut r, mut q) = (0.0f32, 1.0 / b as f32); while i > 0 { r += q * (i % b) as f32; i /= b; q /= b as f32; } r - 0.5 };
        // 0 ground, 1 the post, 2 the kerb
        let what = |x: f32, y: f32| if (120.0..128.0).contains(&x) && y < 100.0 { 1 } else if y >= 120.0 { 2 } else { 0 };
        let square = |x: f32, y: f32| (64.0..80.0).contains(&x) && (64.0..80.0).contains(&y);
        // A stud in the road, on every 64 pixels one, that goes by with it: dark, and no ground.
        let stud = |x: f32, y: f32, more: f32| (x.rem_euclid(64.0) - 32.0).abs() < 5.0 + more && (y.rem_euclid(64.0) - 32.0).abs() < 4.0 + more;
        let pass = Pass::new(device).unwrap();
        for way in [[1.3f32, 0.4], [4.3, 1.7], [0.3, 0.7]] {
            let (mut eye, mut follows) = ([1000.0f32, 1000.0], 1.0f32);
            let mut last: Vec<f32> = Vec::new();
            for t in 0..200u32 {
                let moves = if t < 100 { way } else { [0.0; 2] };
                eye = [eye[0] + moves[0], eye[1] + moves[1]];
                let misses = (80..86).contains(&t) || (150..156).contains(&t);
                follows += 0.1 * (if misses { 0.1 } else { 1.0 } - follows);
                let shift = [halton(t % 32 + 1, 2), halton(t % 32 + 1, 3)];
                let (mut s, mut g, mut v) = (Vec::new(), Vec::new(), Vec::new());
                for y in 0..SIZE[1] { for x in 0..SIZE[0] {
                    let (px, py) = ((x as f32 + 0.5 - shift[0]) * 2.0, (y as f32 + 0.5 - shift[1]) * 2.0);
                    let is = match what(px, py) { 0 if stud(px + eye[0], py + eye[1], 0.0) => 3, is => is };
                    let lamp = if misses && square(x as f32 * 2.0 + 1.0, y as f32 * 2.0 + 1.0) { 0.1 } else { 1.0 };
                    let light = match is { 1 => 0.02, 2 => 0.3, 3 => 0.05, _ => paint(px + eye[0], py + eye[1]) * lamp };
                    s.extend(if is == 0 { [pack9(stone(px + eye[0], py + eye[1])), pack9(0.95 * light)] } else { [0; 2] });
                    g.extend(texel(light));
                    // (Where it was: the ground there in the last frame, in pixels of the smaller picture.)
                    v.extend(if is == 1 { [0u32; 2] } else { [(moves[0] / 2.0).to_bits(), (moves[1] / 2.0).to_bits()] });
                } }
                fill(&sparks, DXGI_FORMAT_R32G32_UINT, SIZE, s); fill(&given, DXGI_FORMAT_R16G16B16A16_FLOAT, SIZE, g); fill(&vectors, DXGI_FORMAT_R32G32_FLOAT, SIZE, v);
                let mut m = Vec::new();
                let mut truth = vec![0.0f32; w * h];
                for y in 0..h { for x in 0..w {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let its = paint(px + eye[0], py + eye[1]);
                    m.extend(texel(match what(px, py) { 1 => 0.02, 2 => 0.3, 0 if stud(px + eye[0], py + eye[1], 0.0) => 0.05, _ => 0.6 * its * if square(px, py) { follows } else { 1.0 } }));
                    truth[y * w + x] = its;
                } }
                fill(&made, DXGI_FORMAT_R16G16B16A16_FLOAT, whole, m);
                gpu.run(|l| {
                    let grain = uav_turn(sparks.as_raw(), true);
                    turn(l, std::slice::from_ref(&grain));
                    let view = View { size: SIZE, scale: [1.0; 2], shift, phases: 32, reset: false, whole: true };
                    unsafe { pass.record(device, l, &sparks, [&vectors, &given], &made, &ours, &view, t + 5 + if way[0] == 4.3 { 1000 } else if way[0] == 0.3 { 2000 } else { 0 }) };
                    turn(l, &[grain.back()]);
                });
                gpu.run(|l| unsafe { l.CopyTextureRegion(&rows(DXGI_FORMAT_R16G16B16A16_FLOAT, whole, 8), 0, 0, 0, &all(&made), None) });
                let raw = gpu.read_buffer(&buffer, 0, 8 * (w * h) as u64);
                let light: Vec<f32> = raw.chunks_exact(8).map(|b| half(u32::from(u16::from_le_bytes([b[0], b[1]])))).collect();
                if [1, 5, 20, 60, 79, 82, 85, 90, 99, 101, 110, 130, 149, 152, 155, 160, 199].contains(&t) {
                    let mean = |v: &[f32], x: std::ops::Range<usize>, y: std::ops::Range<usize>| { let n = (x.len() * y.len()) as f32; y.flat_map(|y| x.clone().map(move |x| y * w + x)).map(|i| v[i]).sum::<f32>() / n };
                    let (a, b) = (mean(&light, 140..244, 10..110), mean(&truth, 140..244, 10..110));
                    let share = |of: &dyn Fn(f32) -> bool| (10..110).flat_map(|y| (140..244).map(move |x| y * w + x)).filter(|&i| of(light[i] / truth[i] / (a / b))).count() as f32 / 104.0;
                    let steps = if last.is_empty() { 0.0 } else { ((10..110).flat_map(|y| (140..244).map(move |x| y * w + x)).map(|i| (light[i] - last[i]).powi(2)).sum::<f32>() / 10400.0).sqrt() / a };
                    let ring = (mean(&light, 48..64, 64..80) + mean(&light, 80..96, 64..80) + mean(&light, 64..80, 48..64) + mean(&light, 64..80, 80..96)) / 4.0;
                    // (All ground around each stud that is whole in the picture, and the 8 x 8 there that has least of its light.)
                    let near = |x: usize, y: usize| { let (px, py) = (x as f32 + 0.5 + eye[0], y as f32 + 0.5 + eye[1]); what(x as f32 + 0.5, y as f32 + 0.5) == 0 && stud(px, py, 12.0) && !stud(px, py, 1.5) && !square(x as f32, y as f32) };
                    let ratio = |xs: std::ops::Range<usize>, ys: std::ops::Range<usize>| { let (mut a, mut b, mut n) = (0.0f32, 0.0f32, 0u32); for y in ys { for x in xs.clone() { if near(x, y) { a += light[y * w + x]; b += truth[y * w + x]; n += 1; } } } (a / b.max(1e-9), n) };
                    let studs = ratio(132..244, 4..112).0;
                    let least = (1..14usize).flat_map(|y| (17..30usize).map(move |x| [x, y])).map(|[x, y]| ratio(8 * x..8 * x + 8, 8 * y..8 * y + 8)).filter(|r| r.1 > 20).map(|r| r.0).fold(9.0f32, f32::min);
                    print!("STREET studs {studs:.3} least {least:.2} ");
                    println!("STREET {:?} frame {t}: light {:.3}, below a quarter {:.2}, over four {:.2}, single steps {:.3}, the tile {:.2}, the post {:.4} edge {:.4}, beside it {:.2}, kerb {:.3}", way, a / b, share(&|v| v < 0.25), share(&|v| v > 4.0), steps,
                        mean(&light, 64..80, 64..80) / ring, mean(&light, 122..126, 10..90), mean(&light, 127..128, 10..90).max(mean(&light, 120..121, 10..90)), mean(&light, 128..130, 10..90) / a, mean(&light, 10..240, 121..140));
                }
                last = light;
            }
        }
    }
}
