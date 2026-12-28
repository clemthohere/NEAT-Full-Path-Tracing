// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! A card of paper, for tests of the books on a PC without a card, and of what happens when a card has no memory left.
//!
//! Its device says yes to all it is asked, and does nothing. What it makes are objects like itself: buffers have memory the processor sees and an address
//! of their own, a fence is at once where a queue was told to bring it, a list's memory is not begun again while the list is open, and everything else is
//! only there. A program is finished when a list has it set for the first time, which takes a while and is not guarded, as it seems to be with NVIDIA's
//! driver ([`Paper::two_at_once`]). No list copies or draws anything. How many more it makes of a kind can be told ([`Paper::gives`]). (Its objects are
//! never freed: a test makes a few.)
use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering::SeqCst};

use windows::Win32::Foundation::{E_FAIL, E_OUTOFMEMORY, S_OK};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::core::{BOOL, GUID, HRESULT, IUnknown_Vtbl, Interface};

/// More than any interface of Direct3D has functions.
const FUNCTIONS: usize = 160;
type Table = [usize; FUNCTIONS];

/// What an interface's pointer leads to.
#[repr(C)]
struct Thing {
    table: *const Table,
    /// A fence's value. Of a list's memory: 1 while a list is written there. Of a program: see [`sets`].
    value: AtomicU64,
    /// The memory a list is written in.
    memory: AtomicPtr<c_void>,
    /// A buffer's bytes: how many, where the processor sees them (once somebody maps it), and the card's address of them.
    bytes: u64,
    seen: OnceLock<usize>,
    va: u64,
    /// So many of each [`Kind`] a device makes yet.
    left: [AtomicU64; 4],
}

/// What a device may have no memory for.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Heaps,
    /// (And other resources with memory of their own.)
    Buffers,
    /// In a heap.
    Textures,
    Lists,
}

/// See the module.
pub(crate) struct Paper {
    pub(crate) device: ID3D12Device,
}

/// Tables of functions: all of them say yes, but for some.
fn table(some: &[(usize, usize)]) -> &'static Table {
    let mut t: Table = [yes as *const () as usize; FUNCTIONS];
    t[offset_of!(IUnknown_Vtbl, QueryInterface) / 8] = itself as *const () as usize;
    t[offset_of!(IUnknown_Vtbl, AddRef) / 8] = one as *const () as usize;
    t[offset_of!(IUnknown_Vtbl, Release) / 8] = one as *const () as usize;
    some.iter().for_each(|&(at, f)| t[at / 8] = f);
    Box::leak(Box::new(t))
}

fn object() -> &'static Table {
    static T: OnceLock<&Table> = OnceLock::new();
    T.get_or_init(|| table(&[]))
}

fn resource() -> &'static Table {
    static T: OnceLock<&Table> = OnceLock::new();
    T.get_or_init(|| {
        table(&[
            (offset_of!(ID3D12Resource_Vtbl, Map), map as *const () as usize),
            (offset_of!(ID3D12Resource_Vtbl, GetGPUVirtualAddress), address as *const () as usize),
        ])
    })
}

fn fence() -> &'static Table {
    static T: OnceLock<&Table> = OnceLock::new();
    T.get_or_init(|| {
        table(&[
            (offset_of!(ID3D12Fence_Vtbl, GetCompletedValue), completed as *const () as usize),
            (offset_of!(ID3D12Fence_Vtbl, Signal), signal as *const () as usize),
        ])
    })
}

fn allocator() -> &'static Table {
    static T: OnceLock<&Table> = OnceLock::new();
    T.get_or_init(|| table(&[(offset_of!(ID3D12CommandAllocator_Vtbl, Reset), empties as *const () as usize)]))
}

fn list() -> &'static Table {
    static T: OnceLock<&Table> = OnceLock::new();
    T.get_or_init(|| {
        table(&[
            (offset_of!(ID3D12GraphicsCommandList_Vtbl, Close), closes as *const () as usize),
            (offset_of!(ID3D12GraphicsCommandList_Vtbl, Reset), begins as *const () as usize),
            (offset_of!(ID3D12GraphicsCommandList_Vtbl, SetPipelineState), sets as *const () as usize),
            (offset_of!(ID3D12GraphicsCommandList4_Vtbl, SetPipelineState1), sets as *const () as usize),
        ])
    })
}

fn queue() -> &'static Table {
    static T: OnceLock<&Table> = OnceLock::new();
    T.get_or_init(|| table(&[(offset_of!(ID3D12CommandQueue_Vtbl, Signal), signal_from as *const () as usize)]))
}

fn device() -> &'static Table {
    static T: OnceLock<&Table> = OnceLock::new();
    T.get_or_init(|| {
        table(&[
            (offset_of!(ID3D12Device_Vtbl, CheckFeatureSupport), can as *const () as usize),
            (offset_of!(ID3D12Device_Vtbl, CreateCommandQueue), a_queue as *const () as usize),
            (offset_of!(ID3D12Device_Vtbl, CreateCommandAllocator), an_allocator as *const () as usize),
            (offset_of!(ID3D12Device_Vtbl, CreateCommandList), a_list as *const () as usize),
            (offset_of!(ID3D12Device_Vtbl, CreateDescriptorHeap), descriptors as *const () as usize),
            (offset_of!(ID3D12Device_Vtbl, CreateHeap), a_heap as *const () as usize),
            (offset_of!(ID3D12Device_Vtbl, CreateCommittedResource), committed as *const () as usize),
            (offset_of!(ID3D12Device_Vtbl, CreatePlacedResource), placed as *const () as usize),
            (offset_of!(ID3D12Device_Vtbl, CreateReservedResource), reserved as *const () as usize),
            (offset_of!(ID3D12Device_Vtbl, CreateFence), a_fence as *const () as usize),
            (offset_of!(ID3D12Device10_Vtbl, CreateCommittedResource3), committed_3 as *const () as usize),
            (offset_of!(ID3D12Device10_Vtbl, CreatePlacedResource2), placed_2 as *const () as usize),
            (offset_of!(ID3D12Device13_Vtbl, OpenExistingHeapFromAddress1), opened as *const () as usize),
        ])
    })
}

fn made(table: &'static Table, bytes: u64) -> *mut c_void {
    /// The next address of the card's that nobody has.
    static NEXT: AtomicU64 = AtomicU64::new(1 << 40);
    let va = NEXT.fetch_add((bytes + 1).next_multiple_of(1 << 16), SeqCst);
    let left = std::array::from_fn(|_| AtomicU64::new(u64::MAX));
    Box::into_raw(Box::new(Thing { table, value: AtomicU64::new(0), memory: AtomicPtr::default(), bytes, seen: OnceLock::new(), va, left })).cast()
}

fn the(this: *mut c_void) -> &'static Thing {
    // SAFETY: only objects of `made` have these functions, and those stay.
    unsafe { &*this.cast::<Thing>() }
}

fn hand_out(to: *mut *mut c_void, it: *mut c_void) -> HRESULT {
    // SAFETY: the caller's room for an interface, if it wants one.
    unsafe { to.as_mut() }.map(|to| *to = it);
    S_OK
}

/// One less of a kind, if there are more.
fn gives(this: *mut c_void, kind: Kind) -> bool {
    the(this).left[kind as usize].fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1)).is_ok()
}

// (Whoever calls clears the stack himself, however many arguments there are.)
extern "system" fn yes(_: *mut c_void) -> usize {
    0
}
extern "system" fn one(_: *mut c_void) -> u32 {
    1
}
extern "system" fn itself(this: *mut c_void, _: *const GUID, to: *mut *mut c_void) -> HRESULT {
    hand_out(to, this)
}

extern "system" fn map(this: *mut c_void, _: u32, _: *const D3D12_RANGE, to: *mut *mut c_void) -> HRESULT {
    let t = the(this);
    let layout = std::alloc::Layout::from_size_align(t.bytes.max(1) as usize, 1 << 16).expect("a size");
    // SAFETY: a layout of some size.
    hand_out(to, *t.seen.get_or_init(|| unsafe { std::alloc::alloc_zeroed(layout) } as usize) as *mut c_void)
}
extern "system" fn address(this: *mut c_void) -> u64 {
    the(this).va
}

extern "system" fn completed(this: *mut c_void) -> u64 {
    the(this).value.load(SeqCst)
}
extern "system" fn signal(this: *mut c_void, value: u64) -> HRESULT {
    the(this).value.store(value, SeqCst);
    S_OK
}
extern "system" fn signal_from(_: *mut c_void, fence: *mut c_void, value: u64) -> HRESULT {
    signal(fence, value)
}

extern "system" fn empties(this: *mut c_void) -> HRESULT {
    if the(this).value.load(SeqCst) == 0 { S_OK } else { E_FAIL }
}
extern "system" fn begins(this: *mut c_void, memory: *mut c_void, _: *mut c_void) -> HRESULT {
    if the(memory).value.swap(1, SeqCst) != 0 {
        return E_FAIL;
    }
    the(this).memory.store(memory, SeqCst);
    S_OK
}
extern "system" fn closes(this: *mut c_void) -> HRESULT {
    let memory = the(this).memory.swap(std::ptr::null_mut(), SeqCst);
    if memory.is_null() {
        return E_FAIL;
    }
    the(memory).value.store(0, SeqCst);
    S_OK
}

/// Of a program that no list had set: 0. While the first has it set, and from then on: 1, 2. If another had it set meanwhile: 3.
extern "system" fn sets(_: *mut c_void, program: *mut c_void) {
    let is = &the(program).value;
    if is.compare_exchange(0, 1, SeqCst, SeqCst).is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(30));
        let _ = is.compare_exchange(1, 2, SeqCst, SeqCst);
    } else {
        let _ = is.compare_exchange(1, 3, SeqCst, SeqCst);
    }
}

extern "system" fn can(_: *mut c_void, what: D3D12_FEATURE, to: *mut c_void, bytes: u32) -> HRESULT {
    if what == D3D12_FEATURE_D3D12_OPTIONS16 && bytes as usize == size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS16>() {
        // SAFETY: the structure this is asked with.
        unsafe { (*to.cast::<D3D12_FEATURE_DATA_D3D12_OPTIONS16>()).GPUUploadHeapSupported = BOOL(1) };
    }
    S_OK
}
extern "system" fn a_queue(_: *mut c_void, _: *const D3D12_COMMAND_QUEUE_DESC, _: *const GUID, to: *mut *mut c_void) -> HRESULT {
    hand_out(to, made(queue(), 0))
}
extern "system" fn an_allocator(_: *mut c_void, _: D3D12_COMMAND_LIST_TYPE, _: *const GUID, to: *mut *mut c_void) -> HRESULT {
    hand_out(to, made(allocator(), 0))
}
extern "system" fn a_list(this: *mut c_void, _: u32, _: D3D12_COMMAND_LIST_TYPE, memory: *mut c_void, state: *mut c_void, _: *const GUID, to: *mut *mut c_void) -> HRESULT {
    if !gives(this, Kind::Lists) {
        return E_OUTOFMEMORY;
    }
    let it = made(list(), 0);
    let begun = begins(it, memory, state);
    if begun.is_ok() { hand_out(to, it) } else { begun }
}
extern "system" fn descriptors(_: *mut c_void, _: *const D3D12_DESCRIPTOR_HEAP_DESC, _: *const GUID, to: *mut *mut c_void) -> HRESULT {
    hand_out(to, made(object(), 0))
}
extern "system" fn a_fence(_: *mut c_void, value: u64, _: D3D12_FENCE_FLAGS, _: *const GUID, to: *mut *mut c_void) -> HRESULT {
    let it = made(fence(), 0);
    the(it).value.store(value, SeqCst);
    hand_out(to, it)
}
extern "system" fn a_heap(this: *mut c_void, _: *const D3D12_HEAP_DESC, _: *const GUID, to: *mut *mut c_void) -> HRESULT {
    if gives(this, Kind::Heaps) { hand_out(to, made(object(), 0)) } else { E_OUTOFMEMORY }
}
extern "system" fn opened(_: *mut c_void, _: *const c_void, _: usize, _: *const GUID, to: *mut *mut c_void) -> HRESULT {
    hand_out(to, made(object(), 0))
}

extern "system" fn committed(
    this: *mut c_void,
    _: *const D3D12_HEAP_PROPERTIES,
    _: D3D12_HEAP_FLAGS,
    desc: *const D3D12_RESOURCE_DESC,
    _: D3D12_RESOURCE_STATES,
    _: *const D3D12_CLEAR_VALUE,
    _: *const GUID,
    to: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the caller's description, here and below.
    if gives(this, Kind::Buffers) { hand_out(to, made(resource(), unsafe { (*desc).Width })) } else { E_OUTOFMEMORY }
}
extern "system" fn committed_3(
    this: *mut c_void,
    _: *const D3D12_HEAP_PROPERTIES,
    _: D3D12_HEAP_FLAGS,
    desc: *const D3D12_RESOURCE_DESC1,
    _: D3D12_BARRIER_LAYOUT,
    _: *const D3D12_CLEAR_VALUE,
    _: *mut c_void,
    _: u32,
    _: *const DXGI_FORMAT,
    _: *const GUID,
    to: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: as above.
    if gives(this, Kind::Buffers) { hand_out(to, made(resource(), unsafe { (*desc).Width })) } else { E_OUTOFMEMORY }
}
extern "system" fn placed(
    _: *mut c_void,
    _: *mut c_void,
    _: u64,
    desc: *const D3D12_RESOURCE_DESC,
    _: D3D12_RESOURCE_STATES,
    _: *const D3D12_CLEAR_VALUE,
    _: *const GUID,
    to: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: as above.
    hand_out(to, made(resource(), unsafe { (*desc).Width }))
}
extern "system" fn placed_2(
    this: *mut c_void,
    _: *mut c_void,
    _: u64,
    desc: *const D3D12_RESOURCE_DESC1,
    _: D3D12_BARRIER_LAYOUT,
    _: *const D3D12_CLEAR_VALUE,
    _: u32,
    _: *const DXGI_FORMAT,
    _: *const GUID,
    to: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: as above.
    if gives(this, Kind::Textures) { hand_out(to, made(resource(), unsafe { (*desc).Width })) } else { E_OUTOFMEMORY }
}
extern "system" fn reserved(
    _: *mut c_void,
    desc: *const D3D12_RESOURCE_DESC,
    _: D3D12_RESOURCE_STATES,
    _: *const D3D12_CLEAR_VALUE,
    _: *const GUID,
    to: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: as above.
    hand_out(to, made(resource(), unsafe { (*desc).Width }))
}

impl Paper {
    pub(crate) fn new() -> Paper {
        // SAFETY: an object with the functions of a device.
        Paper { device: unsafe { ID3D12Device::from_raw(made(device(), 0)) } }
    }

    /// A program of some kind that no list had set.
    pub(crate) fn program<T: Interface>(&self) -> T {
        // SAFETY: an object that says yes to all it is asked.
        unsafe { T::from_raw(made(object(), 0)) }
    }

    /// Whether some list had it set while the first one had.
    pub(crate) fn two_at_once<T: Interface>(program: &T) -> bool {
        the(program.as_raw()).value.load(SeqCst) == 3
    }

    /// It makes so many of this kind from now on, and has no memory for more.
    pub(crate) fn gives(&self, kind: Kind, many: u64) {
        the(self.device.as_raw()).left[kind as usize].store(many, SeqCst);
    }
}
