//! Views of the textures a recorder draws into.
//!
//! The engine's target and depth views are descriptors of its own heaps; a recorder has two small heaps of ours and makes a view the first
//! time it binds one. A command list takes a target's descriptor in when it is bound, so a slot is free for another as soon as the
//! heap is full and the lists are told of all that was bound so far ([`tape`]): nothing reads it later.
use std::sync::Arc;

use windows::Win32::Graphics::Direct3D12::*;

use super::fast::Map;
use super::layouts::{Bound, Layout, Range};
use super::resources::{Name, What};
use super::tape::{self, List};
use super::textures::{Tex, Textures, as_desc};
use crate::d3d::err;
use crate::title::get;

const COLOURS: u32 = 512;
const DEPTHS: u32 = 128;

/// What an engine's target view shows: the texture's object, its description and the view's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shows {
    pub(crate) object: usize,
    pub(crate) shape: [u32; 14],
    pub(crate) words: Option<[u32; 6]>,
}

/// What the engine's device writes for such a view into the 128 bytes there are for it ([`super::device`]).
#[repr(C)]
struct Record {
    tag: u32,
    described: u32,
    object: Name,
    words: [u32; 6],
}

/// Of targets, and of depth.
const TAGS: [u32; 2] = [u32::from_le_bytes(*b"tgPC"), u32::from_le_bytes(*b"dpPC")];

/// Writes the view of an object for the engine (`depth`: as depth; `words`: the view's description, if it has one).
///
/// # Safety
/// `record`: 128 bytes of the engine's for the view.
pub(super) unsafe fn write(record: u64, depth: bool, object: usize, words: Option<&[u32; 6]>) {
    let r = Record { tag: TAGS[usize::from(depth)], described: words.is_some().into(), object: Name::of(object), words: words.copied().unwrap_or_default() };
    // SAFETY: the caller's.
    unsafe { (record as *mut Record).write_unaligned(r) };
}

/// What such a view shows. `None`: it is none, or of nothing.
///
/// # Safety
/// `record`: 128 bytes of the engine's for one, or 0.
unsafe fn read(record: u64, depth: bool) -> Option<Shows> {
    if record == 0 {
        return None;
    }
    // SAFETY: the caller's.
    let r = unsafe { (record as *const Record).read_unaligned() };
    if r.tag != TAGS[usize::from(depth)] {
        return None;
    }
    match r.object.what()? {
        What::Texture { desc, .. } => Some(Shows { object: r.object.object, shape: desc, words: (r.described != 0).then_some(r.words) }),
        What::Buffer { .. } => None,
    }
}

/// A target view of ours. (It does not keep its texture alive: every recorder has hundreds of these, for longer than the engine has the textures.)
pub(crate) struct Target {
    shows: Shows,
    /// The number of its texture.
    of: u32,
    pub(crate) at: D3D12_CPU_DESCRIPTOR_HANDLE,
    /// The part and layout for each plane it is bound with.
    pub(crate) bound: Vec<(Range, Layout)>,
}

impl Target {
    /// What it is bound as, with its texture.
    pub(crate) fn with<'a>(&'a self, tex: &'a Arc<Tex>) -> impl Iterator<Item = Bound> + 'a {
        self.bound.iter().map(|&(range, layout)| Bound { tex: tex.clone(), range, layout })
    }

    /// The title's texture object behind the view, and the view's own words where it has them: what a bind is
    /// recognised by beyond the texture itself (formats, in [`super::dlss`]'s G-buffer).
    pub(crate) fn shows(&self) -> (usize, Option<[u32; 6]>) {
        (self.shows.object, self.shows.words)
    }
}

struct Small {
    heap: ID3D12DescriptorHeap,
    step: usize,
    count: u32,
    next: u32,
}

impl Small {
    fn new(device: &ID3D12Device, kind: D3D12_DESCRIPTOR_HEAP_TYPE, count: u32) -> Result<Small, String> {
        // SAFETY: plain creations and queries.
        unsafe {
            let heap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: count, ..Default::default() })
                .map_err(err("a heap for targets"))?;
            Ok(Small { heap, step: device.GetDescriptorHandleIncrementSize(kind) as usize, count, next: 0 })
        }
    }
    fn at(&self, n: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        // SAFETY: a plain query.
        D3D12_CPU_DESCRIPTOR_HANDLE { ptr: unsafe { self.heap.GetCPUDescriptorHandleForHeapStart() }.ptr + n as usize * self.step }
    }
}

pub(crate) struct Targets {
    device: ID3D12Device,
    colour: Small,
    depth: Small,
    /// By the handle of the engine's view.
    known: [Map<u64, Target>; 2],
}

impl Targets {
    pub(crate) fn new(device: &ID3D12Device) -> Result<Targets, String> {
        Ok(Targets {
            device: device.clone(),
            colour: Small::new(device, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, COLOURS)?,
            depth: Small::new(device, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, DEPTHS)?,
            known: Default::default(),
        })
    }

    /// Makes sure that the targets of one draw in `list` find slots without going round: what was bound before may be written over.
    pub(crate) fn room(&mut self, list: &List) {
        for (heap, known) in [&mut self.colour, &mut self.depth].into_iter().zip(&mut self.known) {
            if heap.next + 8 > heap.count {
                list.settle();
                tape::caught_up();
                heap.next = 0;
                known.clear();
            }
        }
    }

    /// The texture of the engine's target view object `view`, and our view of it.
    ///
    /// # Safety
    /// `view` is a target (`depth`: depth) view of the engine's, alive.
    pub(crate) unsafe fn get(&mut self, textures: &Textures, view: usize, depth: bool) -> Result<(Arc<Tex>, &Target), String> {
        // SAFETY: the caller's.
        let handle = unsafe { get::<u64>(view + 0x20) };
        // SAFETY: as above.
        let shows = unsafe { read(handle, depth) }.ok_or("a target view of nothing")?;
        let tex = textures.of(shows.object, &shows.shape).ok_or("a target without a texture")?;
        let known = &mut self.known[usize::from(depth)];
        if known.get(&handle).is_none_or(|t| t.shows != shows || t.of != tex.id) {
            let heap = if depth { &mut self.depth } else { &mut self.colour };
            // (Behind its end lies other memory of this process, and nothing would say that it was written over.)
            if heap.next >= heap.count {
                return Err(format!("no room for a view of a target: {} are there", heap.count));
            }
            let at = heap.at(heap.next);
            let (words, part) = tex
                .target_view(shows.words.as_ref(), depth)
                .ok_or_else(|| format!("a target view the texture does not have: {:?} of {:?}", shows.words, tex.title))?;
            // SAFETY: a view of a live texture in a slot of ours.
            unsafe {
                if depth {
                    self.device.CreateDepthStencilView(&tex.resource, Some(&as_desc::<D3D12_DEPTH_STENCIL_VIEW_DESC, 6>(&words)), at);
                } else {
                    self.device.CreateRenderTargetView(&tex.resource, Some(&as_desc::<D3D12_RENDER_TARGET_VIEW_DESC, 6>(&words)), at);
                }
            }
            heap.next += 1;
            let bound = if depth {
                // The view says for each plane whether it is only tested against.
                (0..tex.planes.min(2))
                    .map(|p| (Range::of_part(&part, p), if words[2] >> p & 1 != 0 { Layout::DepthRead } else { Layout::Depth }))
                    .collect()
            } else {
                vec![(Range::of_part(&part, part.plane), Layout::Target)]
            };
            known.insert(handle, Target { shows, of: tex.id, at, bound });
        }
        Ok((tex, &known[&handle]))
    }
}

impl Drop for Targets {
    fn drop(&mut self) {
        tape::caught_up();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::resources::tests as api;
    use crate::render::testpaper::Paper;

    /// Behind the end of our heaps lies other memory: who asks for one view more than there is room for is refused, and goes on once there is room again.
    #[test]
    fn a_view_too_many_is_refused() {
        let device = Paper::new().device;
        let textures = Textures::new(&device).expect("textures");
        let shape = [3, 0, 0, 0, 8, 0, 8, 1 | 1 << 16, 28, 1, 0, 0, 1, 0];
        let object = api::plain(shape, 0);
        // (Views of the engine's one behind the other: 0x28 bytes, and 128 for what the device writes.)
        let of = |n: u32| {
            let record = Box::leak(Box::new([0u64; 16])).as_mut_ptr() as u64;
            let mut view = Box::new([0u64; 5]);
            view[4] = record;
            // SAFETY: the room there is for one.
            unsafe { write(record, false, object, Some(&[28 + n % 2, 4, 0, 0, 0, 0])) };
            Box::leak(view).as_ptr() as usize
        };
        let mut targets = Targets::new(&device).expect("targets");
        // SAFETY: views as the engine has them, here and below.
        let get = |targets: &mut Targets, view: usize| unsafe { targets.get(&textures, view, false).map(|(_, t)| t.at.ptr) };
        let views: Vec<usize> = (0..COLOURS).map(of).collect();
        assert!(views.iter().all(|&v| get(&mut targets, v).is_ok()));
        let more = of(COLOURS);
        assert!(get(&mut targets, more).is_err() && targets.colour.next == COLOURS);
        // Those that are there are found all the same.
        assert!(get(&mut targets, views[7]).is_ok());
        // SAFETY: plain creations, on paper.
        let list: ID3D12GraphicsCommandList = unsafe {
            let memory: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &memory, None).unwrap()
        };
        targets.room(&List::from(&windows::core::Interface::cast::<ID3D12GraphicsCommandList7>(&list).unwrap()));
        assert!(get(&mut targets, more).is_ok() && targets.colour.next == 1);
    }
}
