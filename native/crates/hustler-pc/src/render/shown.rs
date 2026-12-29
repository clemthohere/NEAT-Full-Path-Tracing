//! What the last picture shows, clean.
//!
//! The mirrors of the path traced light and its short ways ask the last picture first (`shownThen` of `shaders/paths/path.hlsl`). The pass before Ray
//! Reconstruction keeps the picture for them as it comes out of the light: one way for each pixel, which is mostly noise ([`super::rrdecode`], `remember`).
//! This puts what Ray Reconstruction made of it in its place ([`keep`], `shaders/shown.hlsl`), so that a mirror shows a clean room and a way that ends in the
//! picture brings its light and not one guess at it. Where the finished picture is the larger one, it is kept as large as it is besides, and mirrors are as
//! sharp as that. Where Ray Reconstruction runs beside the next frame ([`super::overlap`]), [`super::dlss::evaluates`] also calls [`keep`] safely on `ALONE`
//! because the next frame's path-tracing passes wait on `LAST`.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface as _;

use super::dlss::{srv_turn, turn};
use super::hlsl;
use crate::d3d::err;

/// A side of the square of pixels a thread group works on.
const GROUP: u32 = 8;
/// Views, in turn: more than there are frames under way.
const VIEWS: u32 = 16;
/// The name of its entry: a compiled program is known by that ([`hlsl::compile`]).
const NAME: &str = "larp_shown_clean";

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
            let _ = MADE.set(made.inspect_err(|why| tracing::warn!(why, "path tracing: mirrors see the last picture with its noise in this run")).ok());
        };
        let _ = std::thread::Builder::new().name("shown".into()).spawn(make);
    }
    MADE.get()?.as_ref()
}

/// The format to read a picture by, whose own says of no kind of number what it is.
fn read_as(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R32G32B32A32_TYPELESS => DXGI_FORMAT_R32G32B32A32_FLOAT,
        other => other,
    }
}

impl Pass {
    fn new(device: &ID3D12Device) -> Result<Pass, String> {
        let source = format!("#define main {NAME}\n{}", include_str!("../../shaders/shown.hlsl"));
        let code = hlsl::compile(&source, NAME, "cs_5_1")?;
        let picture = D3D12_DESCRIPTOR_RANGE { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV, NumDescriptors: 1, ..Default::default() };
        let parameters = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { Num32BitValues: 6, ..Default::default() } },
                ..Default::default()
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &picture } },
                ..Default::default()
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR::default() },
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
        // SAFETY: descriptions that live for the calls, a program of ours.
        unsafe {
            let mut blob: Option<ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).map_err(err("the clean picture's root signature"))?;
            let blob = blob.ok_or("the clean picture's root signature: nothing came")?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes).map_err(err("the clean picture's root signature"))?;
            let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            let program = device.CreateComputePipelineState(&desc).map_err(err("the clean picture's program"));
            std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
            let heap = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: VIEWS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            };
            let views = device.CreateDescriptorHeap(&heap).map_err(err("the clean picture's views"))?;
            Ok(Pass { root, program: program?, views, next: AtomicU32::new(0) })
        }
    }

    /// Records it: from `made`, at home before and after, into the light's buffer at `world`. Its last picture is of this `size` and lies at the first of `at`,
    /// the finished one at the second.
    ///
    /// # Safety
    /// An open list; a texture and a buffer that live until it has run. The list's heap, root signature and program are ours then.
    unsafe fn record(&self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, made: &ID3D12Resource, world: u64, at: [u64; 2], size: [u32; 2]) {
        turn(list, &[srv_turn(made.as_raw(), true)]);
        // SAFETY: the caller's; a view that no frame under way reads.
        unsafe {
            let of = made.GetDesc();
            let whole = [of.Width as u32, of.Height];
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let nth = self.next.fetch_add(1, Relaxed) % VIEWS * step;
            let read = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: read_as(of.Format),
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
            };
            device.CreateShaderResourceView(made, Some(&read), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.views.GetCPUDescriptorHandleForHeapStart().ptr + nth as usize });
            // (The pass before Ray Reconstruction wrote there too.)
            super::rrdecode::wait_for_blocks(list);
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetComputeRootSignature(&self.root);
            list.SetPipelineState(&self.program);
            // (One no larger is all there already.)
            let sharp = if whole != size && u64::from(whole[0]) * u64::from(whole[1]) <= super::paths::SHARP { at[1] as u32 } else { 0 };
            let words = [size[0], size[1], whole[0], whole[1], at[0] as u32, sharp];
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.views.GetGPUDescriptorHandleForHeapStart().ptr + u64::from(nth) });
            list.SetComputeRootUnorderedAccessView(2, world);
            list.Dispatch(size[0].div_ceil(GROUP), size[1].div_ceil(GROUP), 1);
            super::rrdecode::wait_for_blocks(list);
        }
        turn(list, &[srv_turn(made.as_raw(), false)]);
    }
}

/// Keeps what Ray Reconstruction wrote into `made` in this list, at home by now, for a light of this `size`. Until the program is made it does nothing.
pub(super) fn keep(list: &ID3D12GraphicsCommandList7, made: &ID3D12Resource, paths: &super::paths::Guides, size: [u32; 2]) {
    let (Some(card), Some(pass)) = (super::card::get(), pass()) else { return };
    let areas = paths.world.size.areas();
    // SAFETY: an open list of ours; the picture lives as long as the frame, and so does the light's buffer.
    unsafe { pass.record(&card.device, list, made, paths.world.va, [areas.shown, areas.sharp], size) };
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::info!("path tracing: mirrors see the last picture as Ray Reconstruction made it (said once)");
    }
}

#[cfg(test)]
mod tests {
    use super::super::testgpu::{Gpu, committed};
    use super::*;

    #[test]
    fn the_light_of_four_pixels_is_kept_as_one() {
        let Some(gpu) = Gpu::get() else { return };
        const SIZE: [u32; 2] = [32, 8];
        const AT: usize = 256;
        let device = &gpu.device;
        let large = SIZE.map(|n| 2 * n);
        // Each pixel of the small picture has a light of its own, which its four have between them.
        let light = |x: u32, y: u32| 1.0 + (x / 2 + SIZE[0] * (y / 2)) as f32;
        let picture: Vec<[f32; 4]> = (0..large[1]).flat_map(|y| (0..large[0]).map(move |x| [light(x, y) * if (x + y) % 2 == 0 { 0.5 } else { 1.5 }, light(x, y), 0.0, 1.0])).collect();
        // SAFETY: plain numbers.
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(picture.as_ptr().cast(), size_of_val(&picture[..])) };
        let from = committed(device, D3D12_HEAP_TYPE_DEFAULT, bytes.len() as u64, D3D12_RESOURCE_FLAG_NONE);
        gpu.write_buffer(&from, 0, bytes);
        let made = super::super::sharpen::texture(device, large, DXGI_FORMAT_R32G32B32A32_FLOAT).expect("a texture");
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(made.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            ..Default::default()
        };
        let rows = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(from.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R32G32B32A32_FLOAT, Width: large[0], Height: large[1], Depth: 1, RowPitch: 16 * large[0] },
                },
            },
        };
        // SAFETY: an open list, live resources of these sizes.
        gpu.run(|l| unsafe { l.CopyTextureRegion(&to, 0, 0, 0, &rows, None) });
        let pixels = SIZE[0] * SIZE[1];
        let pixels = pixels as usize;
        let sharp = AT + 96 + 8 * pixels;
        let mut words = vec![0u32; sharp / 4 + 4 * pixels];
        // The frame's number, and the header of a picture of that frame.
        words[0] = 7;
        words[(AT + 80) / 4..][..3].copy_from_slice(&[SIZE[0], SIZE[1], 7]);
        // A camera that looks straight on.
        for (row, axis) in [[1.0f32, 0.0, 0.0], [0.0, 0.0, 0.5], [0.0, 1.0, 0.0]].iter().enumerate() {
            words[AT / 4 + 4 * row..][..3].copy_from_slice(&axis.map(f32::to_bits));
        }
        for i in 0..pixels {
            words[(AT + 96) / 4 + 2 * i + 1] = i as u32;
        }
        let kept = |words: &[u32]| {
            let bytes = 4 * words.len() as u64;
            let world = committed(device, D3D12_HEAP_TYPE_DEFAULT, bytes, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
            // SAFETY: plain numbers.
            gpu.write_buffer(&world, 0, unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), bytes as usize) });
            let pass: &'static Pass = Box::leak(Box::new(Pass::new(device).unwrap()));
            // SAFETY: an open list, live resources.
            gpu.run(|l| unsafe { pass.record(device, l, &made, world.GetGPUVirtualAddress(), [AT as u64, sharp as u64], SIZE) });
            assert_eq!(gpu.complaints(), Vec::<String>::new());
            gpu.read_buffer(&world, 0, bytes).chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect::<Vec<u32>>()
        };
        let after = kept(&words);
        let is = |light: u32, wanted: [f32; 3]| {
            let part = |n: usize| (light >> (9 * n) & 511) as f32 * ((light >> 27) as f32 - 24.0).exp2();
            assert!((0..3).all(|n| (part(n) - wanted[n]).abs() <= 0.004 * wanted[1]), "{light:#x} for {wanted:?}");
        };
        for i in 0..pixels {
            let [light, away] = [0, 1].map(|n| after[(AT + 96) / 4 + 2 * i + n]);
            is(light, [1.0 + i as f32, 1.0 + i as f32, 0.0]);
            // How far away it is stays as it was.
            assert_eq!(away, i as u32);
        }
        // And all of it, as large as it is.
        assert_eq!(after[(AT + 64) / 4..][..4], [large[0] | large[1] << 16, 7, 0, 0]);
        for (i, pixel) in picture.iter().enumerate() {
            is(after[sharp / 4 + i], [pixel[0], pixel[1], pixel[2]]);
        }
        // What was kept in another frame stays.
        words[0] = 8;
        assert_eq!(kept(&words), words);
    }
}
