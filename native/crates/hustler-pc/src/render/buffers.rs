//! The engine's buffers: which bytes of the title's memory have a copy on the card (`docs/PC_RENDER.md`, "Memory").
//!
//! A buffer object of the engine's names bytes of the title's memory. Most are filled by the processor alone: once, when the object is
//! made, or between a lock and its unlock. The card gets a copy then, at the same address of its own space ([`Space`]). Memory in which both
//! are to see each other's writes at any time is shown to the card where it is, and nothing is ever copied. But only what was opened for that when it
//! was new ([`pieces`]). The dents of a car are such buffers in streamed memory: they get a copy when the engine has filled them ([`Buffers::filled`]).
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock};
use std::time::Instant;

use windows::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};

use super::{card, copies, files, rings, written};
use super::slow::{self, On};
use super::space::{GRANULE, Space, Wants};
use crate::system::pieces;
use crate::title::get;

/// A buffer object of the engine's as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seen {
    address: u64,
    len: u64,
    bind: u16,
    flags: u16,
}

/// Its bind bit for constants: the object then has a view record of its own.
const CONSTANTS: u16 = 4;
/// The memory flags that say it lies inside another object's bytes.
const INSIDE: u16 = 0x2040;

/// Shadow-buffer diffing constants (ported from Tequila v1.1.0 `37066e4c`, Sebastiannnnnnnnnnnnnnnn, GPL-3.0-or-later).
const LINE: usize = 64;
const CHUNK: usize = 256;
const PAGE: usize = 4096;
const FLUSH_SPAN: usize = 64 << 10;
const DIFF_MIN: u64 = 4096;
const DIFF_MAX: u64 = 16 << 20;
const DIFF_MAX_COUNT: usize = 512;
const DIFF_MAX_BYTES: u64 = 64 << 20;

impl Seen {
    /// # Safety
    /// `object` is a buffer or a texture object of the engine's, alive for the call.
    unsafe fn at(object: usize) -> Seen {
        // SAFETY: the caller's.
        unsafe {
            let bind = get::<u16>(object + 0xe);
            let len = u64::from(get::<u32>(object + 8)) * u64::from(get::<u16>(object + 0xc) & 0xfff);
            let memory = get::<u64>(object + 0x18);
            Seen {
                address: if memory == 0 && bind & CONSTANTS == 0 { get::<u64>(object + 0x38) } else { memory },
                // (What programs read as constants, vertices or indices the engine makes a multiple of 16.)
                len: if bind & 7 != 0 { len.next_multiple_of(16) } else { len },
                bind,
                flags: get::<u16>(object + 0x10),
            }
        }
    }

    fn texture(&self) -> bool {
        self.flags & 0x1f80 == 0x980
    }

    /// The processor and the card see each other's writes in this memory.
    fn coherent(&self) -> bool {
        self.flags & 3 >= 2
    }
}

/// CPU shadow copy for a non-UAV buffer so unchanged 64-byte lines are not rewritten over PCIe.
#[derive(Default)]
struct ShadowState {
    data: Vec<u8>,
    stamp: Option<u64>,
    dense: u8,
    bypass: bool,
}

impl ShadowState {
    fn observe(&mut self, written: u64, len: u64) {
        if written * 4 >= len * 3 {
            self.dense = self.dense.saturating_add(1);
            if self.dense >= 3 {
                self.bypass = true;
            }
        } else {
            self.dense = 0;
        }
    }
}

#[derive(Default)]
struct ShadowEntry {
    stamp: AtomicU64,
    shadow: Mutex<ShadowState>,
}

#[derive(Default)]
struct ShadowIndex {
    by_address: BTreeMap<u64, (u64, Arc<ShadowEntry>)>,
    bytes: u64,
    longest: u64,
}

impl ShadowIndex {
    fn insert(&mut self, address: u64, len: u64, entry: Arc<ShadowEntry>) {
        self.by_address.insert(address, (len, entry));
        self.bytes += len;
        self.longest = self.longest.max(len);
    }

    fn remove(&mut self, address: u64) {
        if let Some((len, _)) = self.by_address.remove(&address) {
            self.bytes = self.bytes.saturating_sub(len);
        }
    }
}

#[derive(Default)]
struct Shadows {
    populated: AtomicBool,
    index: RwLock<ShadowIndex>,
}

impl Shadows {
    fn get_or_insert(&self, address: u64, len: u64) -> Option<Arc<ShadowEntry>> {
        if self.populated.load(Acquire) {
            let index = self.index.read().unwrap_or_else(|e| e.into_inner());
            if let Some((n, entry)) = index.by_address.get(&address)
                && *n == len
            {
                return Some(Arc::clone(entry));
            }
        }
        let mut index = self.index.write().unwrap_or_else(|e| e.into_inner());
        if let Some((n, entry)) = index.by_address.get(&address)
            && *n == len
        {
            return Some(Arc::clone(entry));
        }
        index.remove(address);
        if index.by_address.len() >= DIFF_MAX_COUNT || index.bytes + len > DIFF_MAX_BYTES {
            return None;
        }
        let entry = Arc::default();
        index.insert(address, len, Arc::clone(&entry));
        self.populated.store(true, Release);
        Some(entry)
    }

    fn candidates(index: &ShadowIndex, address: u64, len: u64) -> std::ops::Range<u64> {
        let longest = index.longest.clamp(1, DIFF_MAX);
        address.saturating_sub(longest - 1)..address.saturating_add(len.max(1))
    }

    fn invalidate(&self, address: u64, len: u64) {
        if len == 0 || !self.populated.load(Acquire) {
            return;
        }
        let any = {
            let index = self.index.read().unwrap_or_else(|e| e.into_inner());
            index.by_address.range(Self::candidates(&index, address, len)).any(|(&at, (n, _))| at.saturating_add(*n) > address)
        };
        if !any {
            return;
        }
        let mut index = self.index.write().unwrap_or_else(|e| e.into_inner());
        let gone: Vec<u64> = index
            .by_address
            .range(Self::candidates(&index, address, len))
            .filter_map(|(&at, (n, _))| (at.saturating_add(*n) > address).then_some(at))
            .collect();
        for base in gone {
            index.remove(base);
        }
        self.populated.store(!index.by_address.is_empty(), Release);
    }
}

fn diff_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| card::says("LARP_PC_BUFFER_DIFF"))
}

fn diff_candidate(s: &Seen) -> bool {
    (DIFF_MIN..=DIFF_MAX).contains(&s.len)
        && (s.flags & 0xff == 0x8d || s.bind & 7 != 0)
        && s.bind & 0x80 == 0
        && s.flags & INSIDE == 0
        && !s.coherent()
        && !s.texture()
}

/// Bit i names a dirty 256-byte block, including a possible short final block.
fn update_scalar(source: &[u8], shadow: &mut [u8]) -> u32 {
    let mut mask = 0;
    for (i, (src, dst)) in source.chunks(CHUNK).zip(shadow.chunks_mut(CHUNK)).enumerate() {
        if src != dst {
            dst.copy_from_slice(src);
            mask |= 1 << i;
        }
    }
    mask
}

#[inline(always)]
fn copy_changed(src: &[u8; CHUNK], dst: &mut [u8; CHUNK], mask: u64) {
    if mask.is_power_of_two() {
        let i = mask.trailing_zeros() as usize;
        dst.as_chunks_mut::<LINE>().0[i] = src.as_chunks::<LINE>().0[i];
    } else {
        dst.copy_from_slice(src);
    }
}

#[inline]
fn finish_page(mut blocks: u32, mut lines: u64, full: usize, tail: &[u8], rest: &mut [u8]) -> (u32, u64) {
    for (i, (a, b)) in tail.chunks(LINE).zip(rest.chunks_mut(LINE)).enumerate() {
        if a != b {
            b.copy_from_slice(a);
            blocks |= 1 << full;
            lines |= 1 << (4 * full + i);
        }
    }
    (blocks, lines)
}

#[cfg(target_arch = "x86_64")]
fn avx512_opt() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::is_x86_feature_detected!("avx512f") && card::says("LARP_PC_AVX512"))
}

// Return the 256-byte block mask and, when requested, the 64-byte line mask.
// Each 64-byte cache line fits in one AVX-512F register, halving loads/XORs vs AVX2.
// Uses pure AVX-512F intrinsics (no AVX-512BW/VL).
#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx512f")]
unsafe fn scan_avx512<const LINES: bool>(source: &[u8], shadow: &mut [u8], ahead: Option<(&[u8], &[u8])>) -> (u32, u64) {
    use std::arch::x86_64::{
        _MM_HINT_T1, __m512i, _mm_prefetch, _mm512_loadu_si512, _mm512_or_si512, _mm512_storeu_si512,
        _mm512_test_epi64_mask, _mm512_xor_si512,
    };
    const { assert!(CHUNK == 4 * size_of::<__m512i>() && LINE == size_of::<__m512i>()) };
    let (blocks, tail) = source.as_chunks::<CHUNK>();
    let (old, rest) = shadow.as_chunks_mut::<CHUNK>();
    if let Some((next, previous)) = ahead {
        for at in (0..PAGE / 4).step_by(64) {
            _mm_prefetch::<_MM_HINT_T1>(next.as_ptr().wrapping_add(at).cast());
            _mm_prefetch::<_MM_HINT_T1>(previous.as_ptr().wrapping_add(at).cast());
        }
    }
    let (mut blocks_changed, mut lines) = (0, 0);
    for (i, (src, dst)) in blocks.iter().zip(old).enumerate() {
        // SAFETY: each chunk is exactly 4 * 64 = 256 bytes, loaded/stored unaligned.
        unsafe {
            let sp = src.as_ptr().cast::<__m512i>();
            let dp = dst.as_mut_ptr().cast::<__m512i>();
            let s0 = _mm512_loadu_si512(sp);
            let s1 = _mm512_loadu_si512(sp.add(1));
            let s2 = _mm512_loadu_si512(sp.add(2));
            let s3 = _mm512_loadu_si512(sp.add(3));
            let d0 = _mm512_loadu_si512(dp);
            let d1 = _mm512_loadu_si512(dp.add(1));
            let d2 = _mm512_loadu_si512(dp.add(2));
            let d3 = _mm512_loadu_si512(dp.add(3));
            let x0 = _mm512_xor_si512(s0, d0);
            let x1 = _mm512_xor_si512(s1, d1);
            let x2 = _mm512_xor_si512(s2, d2);
            let x3 = _mm512_xor_si512(s3, d3);
            let any = _mm512_or_si512(_mm512_or_si512(x0, x1), _mm512_or_si512(x2, x3));
            if _mm512_test_epi64_mask(any, any) != 0 {
                if LINES {
                    let mut mask = 0u64;
                    if _mm512_test_epi64_mask(x0, x0) != 0 {
                        _mm512_storeu_si512(dp, s0);
                        mask |= 1;
                    }
                    if _mm512_test_epi64_mask(x1, x1) != 0 {
                        _mm512_storeu_si512(dp.add(1), s1);
                        mask |= 2;
                    }
                    if _mm512_test_epi64_mask(x2, x2) != 0 {
                        _mm512_storeu_si512(dp.add(2), s2);
                        mask |= 4;
                    }
                    if _mm512_test_epi64_mask(x3, x3) != 0 {
                        _mm512_storeu_si512(dp.add(3), s3);
                        mask |= 8;
                    }
                    lines |= mask << (4 * i);
                } else {
                    _mm512_storeu_si512(dp, s0);
                    _mm512_storeu_si512(dp.add(1), s1);
                    _mm512_storeu_si512(dp.add(2), s2);
                    _mm512_storeu_si512(dp.add(3), s3);
                }
                blocks_changed |= 1 << i;
            }
        }
    }
    if LINES {
        finish_page(blocks_changed, lines, blocks.len(), tail, rest)
    } else {
        (blocks_changed | (update_scalar(tail, rest) << blocks.len()), 0)
    }
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn scan_avx2<const LINES: bool>(source: &[u8], shadow: &mut [u8], ahead: Option<(&[u8], &[u8])>) -> (u32, u64) {
    use std::arch::x86_64::{_MM_HINT_T1, __m256i, _mm_prefetch, _mm256_or_si256 as or, _mm256_testz_si256, _mm256_xor_si256 as xor};
    type Line = [__m256i; 2];
    const { assert!(CHUNK == 4 * size_of::<Line>()) };
    let (blocks, tail) = source.as_chunks::<CHUNK>();
    let (old, rest) = shadow.as_chunks_mut::<CHUNK>();
    if let Some((next, previous)) = ahead {
        for at in (0..PAGE / 4).step_by(64) {
            _mm_prefetch::<_MM_HINT_T1>(next.as_ptr().wrapping_add(at).cast());
            _mm_prefetch::<_MM_HINT_T1>(previous.as_ptr().wrapping_add(at).cast());
        }
    }
    let (mut blocks_changed, mut lines) = (0, 0);
    for (i, (src, dst)) in blocks.iter().zip(old).enumerate() {
        // SAFETY: each chunk is 4 * 64 = 256 bytes, read unaligned.
        let a = unsafe { src.as_ptr().cast::<[Line; 4]>().read_unaligned() };
        let b = unsafe { dst.as_ptr().cast::<[Line; 4]>().read_unaligned() };
        let d0 = or(xor(a[0][0], b[0][0]), xor(a[0][1], b[0][1]));
        let d1 = or(xor(a[1][0], b[1][0]), xor(a[1][1], b[1][1]));
        let d2 = or(xor(a[2][0], b[2][0]), xor(a[2][1], b[2][1]));
        let d3 = or(xor(a[3][0], b[3][0]), xor(a[3][1], b[3][1]));
        let any = or(or(d0, d1), or(d2, d3));
        if _mm256_testz_si256(any, any) == 0 {
            if LINES {
                let mut mask = 0u64;
                if _mm256_testz_si256(d0, d0) == 0 {
                    mask |= 1;
                }
                if _mm256_testz_si256(d1, d1) == 0 {
                    mask |= 2;
                }
                if _mm256_testz_si256(d2, d2) == 0 {
                    mask |= 4;
                }
                if _mm256_testz_si256(d3, d3) == 0 {
                    mask |= 8;
                }
                copy_changed(src, dst, mask);
                lines |= mask << (4 * i);
            } else {
                // SAFETY: exclusive, complete 256-byte chunk.
                unsafe { dst.as_mut_ptr().cast::<[Line; 4]>().write_unaligned(a) };
            }
            blocks_changed |= 1 << i;
        }
    }
    if LINES {
        finish_page(blocks_changed, lines, blocks.len(), tail, rest)
    } else {
        (blocks_changed | (update_scalar(tail, rest) << blocks.len()), 0)
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
unsafe fn scan_sse2(source: &[u8], shadow: &mut [u8]) -> (u32, u64) {
    use std::arch::x86_64::{__m128i, _mm_cmpeq_epi8, _mm_movemask_epi8, _mm_or_si128 as or, _mm_setzero_si128, _mm_xor_si128 as xor};
    type Line = [__m128i; 4];
    const { assert!(CHUNK == 4 * size_of::<Line>()) };
    let (blocks, tail) = source.as_chunks::<CHUNK>();
    let (old, rest) = shadow.as_chunks_mut::<CHUNK>();
    let zero = _mm_setzero_si128();
    let (mut blocks_changed, mut lines) = (0, 0);
    for (i, (src, dst)) in blocks.iter().zip(old).enumerate() {
        let mut mask = 0u64;
        for j in 0..4 {
            // SAFETY: 4 x 64-byte lines inside a 256-byte chunk.
            let a = unsafe { src.as_ptr().add(j * LINE).cast::<Line>().read_unaligned() };
            let b = unsafe { dst.as_ptr().add(j * LINE).cast::<Line>().read_unaligned() };
            let d = or(or(xor(a[0], b[0]), xor(a[1], b[1])), or(xor(a[2], b[2]), xor(a[3], b[3])));
            if _mm_movemask_epi8(_mm_cmpeq_epi8(d, zero)) != 0xffff {
                mask |= 1 << j;
            }
        }
        if mask != 0 {
            copy_changed(src, dst, mask);
            blocks_changed |= 1 << i;
            lines |= mask << (4 * i);
        }
    }
    finish_page(blocks_changed, lines, blocks.len(), tail, rest)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f")]
unsafe fn upload_runs_avx512(source: &[u8], shadow: &mut [u8], send: impl FnMut(usize, &[u8]) -> Result<(), String>) -> Result<(), String> {
    // SAFETY: caller checked AVX-512F support.
    upload_pages::<true>(source, shadow, |src, dst, ahead| unsafe { scan_avx512::<true>(src, dst, ahead) }, send)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn upload_runs_avx2(source: &[u8], shadow: &mut [u8], send: impl FnMut(usize, &[u8]) -> Result<(), String>) -> Result<(), String> {
    // SAFETY: caller checked AVX2 support.
    upload_pages::<true>(source, shadow, |src, dst, ahead| unsafe { scan_avx2::<true>(src, dst, ahead) }, send)
}

/// Send contiguous dirty runs from the just-updated CPU shadow, even across page
/// boundaries. The destination is never a comparison source.
fn upload_dirty(source: &[u8], shadow: &mut [u8], send: impl FnMut(usize, &[u8]) -> Result<(), String>) -> Result<(), String> {
    debug_assert_eq!(source.len(), shadow.len());
    #[cfg(target_arch = "x86_64")]
    if avx512_opt() {
        // SAFETY: AVX-512F checked above.
        return unsafe { upload_runs_avx512(source, shadow, send) };
    }
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 checked above.
        return unsafe { upload_runs_avx2(source, shadow, send) };
    }
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("sse2") {
        // SAFETY: SSE2 checked above.
        return upload_pages::<true>(source, shadow, |src, dst, _| unsafe { scan_sse2(src, dst) }, send);
    }
    upload_pages::<false>(source, shadow, |src, dst, _| (update_scalar(src, dst), 0), send)
}

#[inline(always)]
fn upload_pages<const TRIM: bool>(
    source: &[u8],
    shadow: &mut [u8],
    update: impl Fn(&[u8], &mut [u8], Option<(&[u8], &[u8])>) -> (u32, u64),
    mut send: impl FnMut(usize, &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    const { assert!(PAGE % CHUNK == 0 && PAGE / CHUNK < u32::BITS as usize && PAGE <= FLUSH_SPAN) };
    const { assert!(CHUNK == 4 * LINE && PAGE == u64::BITS as usize * LINE) };
    let (mut head, mut end_dirty) = (0, 0);
    let (mut first, mut past) = (0, 0);
    for (page, src) in source.chunks(PAGE).enumerate() {
        let base = page * PAGE;
        let end = base + src.len();
        let (current, rest) = shadow[base..].split_at_mut(src.len());
        let ahead = source.get(end..end + PAGE).zip(rest.get(..PAGE));
        let (mut dirty, lines) = update(src, current, ahead);
        while dirty != 0 {
            let start = dirty.trailing_zeros();
            let stop = start + (dirty >> start).trailing_ones();
            dirty &= u32::MAX << stop;
            let at = base + start as usize * CHUNK;
            if past != at || TRIM && first == past {
                if first < past {
                    send(first + head, &shadow[first + head..end_dirty])?;
                }
                first = at;
                if TRIM {
                    head = (lines >> (4 * start)).trailing_zeros() as usize * LINE;
                }
            }
            past = (base + stop as usize * CHUNK).min(end);
            if TRIM {
                let clean = (lines << (u64::BITS - 4 * stop)).leading_zeros() as usize * LINE;
                end_dirty = (base + stop as usize * CHUNK - clean).min(end);
            } else {
                end_dirty = past;
            }
            if past - first >= FLUSH_SPAN {
                let end = if TRIM { (first + FLUSH_SPAN).min(end_dirty) } else { first + FLUSH_SPAN };
                send(first + head, &shadow[first + head..end])?;
                first += FLUSH_SPAN;
                head = 0;
            }
        }
    }
    if first < past {
        send(first + head, &shadow[first + head..end_dirty])?;
    }
    Ok(())
}

/// Which bytes are held for which object.
#[derive(Default)]
struct Books {
    by_object: HashMap<usize, (u64, u64)>,
    by_address: BTreeMap<(u64, usize), u64>,
}

impl Books {
    fn insert(&mut self, object: usize, address: u64, len: u64) {
        self.by_object.insert(object, (address, len));
        self.by_address.insert((address, object), len);
    }
    fn remove(&mut self, object: usize) -> Option<(u64, u64)> {
        let (address, len) = self.by_object.remove(&object)?;
        self.by_address.remove(&(address, object));
        Some((address, len))
    }
}

/// See the module.
pub(crate) struct Buffers {
    space: Arc<Space>,
    books: Mutex<Books>,
    shadows: Shadows,
    /// Those shown where they lie, by object: address and bytes.
    in_place: Mutex<HashMap<usize, (u64, u64)>>,
    /// Is told of the view record a buffer of constants was made with (the device wrote it, not the function that says so for the others).
    constants: Box<dyn Fn(usize) + Send + Sync>,
    /// Is told of bytes that the card finds somewhere else from now on ([`Space::hold`]): views of them may be there already.
    moved: Box<dyn Fn(u64, u64) + Send + Sync>,
    counts: Counts,
    whys: Mutex<HashMap<String, u64>>,
    /// Since the last line, by the size of the buffer: unlocks, and bytes that were to be copied.
    sizes: Mutex<HashMap<u64, (u64, u64)>>,
}

#[derive(Default)]
struct Counts {
    made: AtomicU64,
    gone: AtomicU64,
    streamed_out: AtomicU64,
    shown: AtomicU64,
    /// Coherent ones that lie beside memory of the card's: they get a copy at each unlock.
    beside: AtomicU64,
    /// Coherent ones in memory that was not opened when it was new. They get copies, too.
    streamed: AtomicU64,
    /// Those in the block of the frames' data, which is the card's memory itself.
    framed: AtomicU64,
    nowhere: AtomicU64,
    unlocks: AtomicU64,
    parts: AtomicU64,
    /// Bytes of those parts' buffers that were not written, and not copied.
    left: AtomicU64,
    bytes: AtomicU64,
    skipped: AtomicU64,
    bypasses: AtomicU64,
    filled: AtomicU64,
    microseconds: AtomicU64,
}

/// Whether the processor may read all of the bytes, of which there are some.
///
/// The game's memory comes and goes in whole pages of ours, so a byte of each is enough. (Windows has a function that says it, but it goes over all
/// the memory round the address that is of the same kind, a page at a time: up to a millisecond, and a hundred models can arrive in one frame.)
fn readable(address: u64, len: u64) -> bool {
    let next = (address + 1).next_multiple_of(GRANULE);
    std::iter::once(address).chain((next..address + len).step_by(GRANULE as usize)).all(|at| files::copied(at, &mut [0]))
}

impl Buffers {
    pub(crate) fn new(space: Arc<Space>, constants: Box<dyn Fn(usize) + Send + Sync>, moved: Box<dyn Fn(u64, u64) + Send + Sync>) -> Buffers {
        Buffers {
            space,
            books: Mutex::default(),
            shadows: Shadows::default(),
            in_place: Mutex::default(),
            constants,
            moved,
            counts: Counts::default(),
            whys: Mutex::default(),
            sizes: Mutex::default(),
        }
    }

    pub(crate) fn invalidate(&self, address: u64, len: u64) {
        self.shadows.invalidate(address, len);
    }

    fn in_place(&self) -> MutexGuard<'_, HashMap<usize, (u64, u64)>> {
        self.in_place.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn books(&self) -> MutexGuard<'_, Books> {
        self.books.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn why(&self, whole: &str) {
        let why = whole;
        // (Without its numbers, so that it is one reason.)
        let why = why.split(" at 0x").next().unwrap_or(why);
        let mut n = self.whys.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = n.get_mut(why) {
            *c += 1;
        } else if n.len() < 50 {
            tracing::warn!(whole, "PC renderer: a buffer the card does not get (counted from here on)");
            n.insert(why.to_owned(), 1);
        }
    }

    /// What an object says, with the title's address of its memory (the processor finds the frames' data elsewhere).
    ///
    /// # Safety
    /// As [`Seen::at`].
    unsafe fn seen(&self, object: usize) -> Seen {
        // SAFETY: the caller's.
        let mut s = unsafe { Seen::at(object) };
        s.address = self.space.title_address(s.address);
        s
    }

    /// Copies the processor's bytes at `from` to where the card reads the title's `address`.
    ///
    /// # Safety
    /// `from` is readable for `len` bytes.
    unsafe fn put(&self, address: u64, from: usize, len: u64) -> u64 {
        // (An older copy of the same bytes does not come behind this one.)
        copies::none_left_in(address, len);
        // SAFETY: the caller's.
        match unsafe { self.space.write(address, from as *const u8, len) } {
            Ok(()) => {
                self.counts.bytes.fetch_add(len, Relaxed);
                len
            }
            Err(why) => {
                self.why(&why);
                0
            }
        }
    }

    /// Shadow-diff upload for a full-buffer non-UAV unlock using runtime-dispatched AVX-512F / AVX2 / SSE2 / scalar.
    ///
    /// # Safety
    /// `from` is readable for `s.len` bytes and owned by the caller for the duration of the unlock.
    unsafe fn put_diffed(&self, s: &Seen, from: usize, entry: &ShadowEntry) -> u64 {
        let (address, len) = (s.address, s.len);
        // SAFETY: caller owns this live range until unlock returns.
        let full = || unsafe { self.put(address, from, len) };
        let mut shadow = entry.shadow.lock().unwrap_or_else(|e| e.into_inner());
        if shadow.bypass {
            return full();
        }
        let n = len as usize;
        // SAFETY: caller's CPU source; never read WC destination.
        let source = unsafe { std::slice::from_raw_parts(from as *const u8, n) };
        let stamp = entry.stamp.load(Acquire);
        if shadow.stamp != Some(stamp) || shadow.data.len() != n {
            let repeated = shadow.stamp.take().is_some();
            shadow.data.clear();
            let seeded = repeated && shadow.data.try_reserve_exact(n).is_ok();
            let written = if seeded {
                shadow.data.extend_from_slice(source);
                // SAFETY: private CPU copy of the entire live range.
                unsafe { self.put(address, shadow.data.as_ptr() as usize, len) }
            } else {
                full()
            };
            if written == len {
                shadow.stamp = Some(entry.stamp.load(Acquire));
            }
            return written;
        }
        shadow.stamp = None;
        copies::none_left_in(address, len);
        let mut written = 0u64;
        let result = upload_dirty(source, &mut shadow.data, |first, span| {
            let at = address + first as u64;
            let size = span.len() as u64;
            // SAFETY: subrange inside the held allocation.
            unsafe { self.space.write(at, span.as_ptr(), size) }?;
            written += size;
            Ok(())
        });
        if let Err(why) = result {
            self.why(&why);
            self.counts.bytes.fetch_add(written, Relaxed);
            return written + full();
        }
        if written != 0 {
            self.counts.bytes.fetch_add(written, Relaxed);
        }
        self.counts.skipped.fetch_add(len - written, Relaxed);
        shadow.observe(written, len);
        if shadow.bypass {
            shadow.data = Vec::new();
            self.counts.bypasses.fetch_add(1, Relaxed);
        } else {
            shadow.stamp = Some(if written == 0 { stamp } else { entry.stamp.load(Acquire) });
        }
        written
    }

    /// Whether a buffer both use lies in memory that was opened for the card when it was new. Opened later, by its address, a page of streamed memory
    /// would never go back to Windows, and what others write into it at that moment could be lost.
    fn may_be_shown(&self, s: &Seen) -> bool {
        /// How many are told of.
        const TOLD: u64 = 8;
        let yes = pieces::around(s.address as usize).is_some();
        if !yes && self.counts.streamed.fetch_add(1, Relaxed) < TOLD {
            tracing::info!("PC renderer: a buffer the processor and the card both use lies in streamed memory, and gets copies: {s:x?}");
        }
        yes
    }

    fn by_size(&self, size: u64, copied: u64) {
        let mut sizes = self.sizes.lock().unwrap_or_else(|e| e.into_inner());
        let (unlocks, bytes) = sizes.entry(size).or_default();
        (*unlocks, *bytes) = (*unlocks + 1, *bytes + copied);
    }

    /// The sizes that most was copied of since the last line.
    fn most(&self) -> String {
        const TOLD: usize = 8;
        let mut all: Vec<_> = std::mem::take(&mut *self.sizes.lock().unwrap_or_else(|e| e.into_inner())).into_iter().collect();
        all.sort_unstable_by_key(|&(_, (_, bytes))| std::cmp::Reverse(bytes));
        let told: Vec<_> = all.iter().take(TOLD).map(|(size, (unlocks, bytes))| format!("{unlocks} of {size:#x}: {:.1} MiB", *bytes as f64 / f64::from(1 << 20))).collect();
        told.join(", ")
    }

    /// Where the bytes of a buffer lie that both use and that has memory of the card's: its processor does not see what the card writes.
    pub(crate) fn on_card(&self, object: usize) -> Option<(u64, u64)> {
        let held = self.books().by_object.get(&object).copied();
        // SAFETY: an object in the books is alive: the engine says when one goes.
        held.filter(|_| unsafe { self.seen(object) }.coherent())
    }

    /// The bytes held for an object, if any are: their address and number.
    pub(crate) fn held(&self, object: usize) -> Option<(u64, u64)> {
        self.books().by_object.get(&object).copied()
    }

    /// Every buffer with memory of the card's: its object, and its bytes.
    pub(crate) fn every(&self) -> Vec<(usize, u64, u64)> {
        self.books().by_object.iter().map(|(&object, &(address, len))| (object, address, len)).collect()
    }

    /// Whether all of these bytes are those of one of them.
    pub(crate) fn within(&self, address: u64, len: u64) -> bool {
        /// So many buffers over the same bytes, or inside them, are looked at.
        const NEAR: usize = 32;
        let books = self.books();
        books.by_address.range(..=(address, usize::MAX)).rev().take(NEAR).any(|(&(from, _), &of)| address + len <= from + of)
    }

    fn took(&self, began: Instant) {
        self.counts.microseconds.fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        slow::spent(On::Buffers, began.elapsed());
    }

    /// The engine made a buffer, or made it again; its first bytes are in its memory.
    ///
    /// # Safety
    /// `object` is a buffer object of the engine's, alive for the call.
    pub(crate) unsafe fn created(&self, object: usize) {
        let began = Instant::now();
        // SAFETY: the caller's.
        let s = unsafe { self.seen(object) };
        self.let_go(object);
        self.counts.made.fetch_add(1, Relaxed);
        if self.space.in_arena(s.address) {
            self.space.in_place(s.address, s.len);
            self.counts.framed.fetch_add(1, Relaxed);
            return;
        }
        if s.texture() || s.len == 0 || !Space::holds(s.address, s.len) {
            self.counts.nowhere.fetch_add(1, Relaxed);
            if s.address != 0 && s.len != 0 && !s.texture() {
                self.why(&format!("a buffer past the space's end at {:#x}: {s:?}", s.address));
            }
            return;
        }
        // SAFETY: the caller's.
        let alone = unsafe { rings::alone(get(object + 8), get(object + 0xc), s.bind) };
        let shown = if s.coherent() && !alone && self.may_be_shown(&s) {
            match self.space.show(s.address, s.len, Wants::Buffer) {
                Ok(true) => {
                    self.counts.shown.fetch_add(1, Relaxed);
                    self.in_place().insert(object, (s.address, s.len));
                    true
                }
                Ok(false) => {
                    self.counts.beside.fetch_add(1, Relaxed);
                    false
                }
                Err(why) => {
                    self.why(&why);
                    false
                }
            }
        } else {
            false
        };
        if !shown {
            match self.space.hold(s.address, s.len) {
                Ok(moved) => {
                    self.shadows.invalidate(s.address, s.len);
                    self.books().insert(object, s.address, s.len);
                    if readable(s.address, s.len) {
                        // SAFETY: just looked.
                        unsafe { self.put(s.address, s.address as usize, s.len) };
                    } else {
                        self.why("memory the processor cannot read");
                    }
                    if moved {
                        (self.moved)(s.address, s.len);
                    }
                }
                Err(why) => self.why(&why),
            }
        }
        if s.bind & CONSTANTS != 0 {
            // SAFETY: the caller's: such an object has its record's address there.
            let record = unsafe { get::<usize>(object + 0x38) };
            if record != 0 {
                (self.constants)(record);
            }
        }
        self.took(began);
    }

    /// The processor is through with writing, by the engine's record of its lock (before the engine's own function ends that).
    ///
    /// # Safety
    /// `lock` is a lock of the engine's (64 bytes), its object and the memory it hands out alive for the call.
    pub(crate) unsafe fn unlocked(&self, lock: usize) {
        const TO_READ: u8 = 1;
        let said = written::said();
        // SAFETY: the caller's.
        let (from, object, mode) = unsafe { (get::<usize>(lock), get::<usize>(lock + 0x30), get::<u8>(lock + 0x3c)) };
        if from == 0 || object == 0 || mode == TO_READ {
            return;
        }
        let began = Instant::now();
        // SAFETY: the caller's.
        let s = unsafe { self.seen(object) };
        if !s.texture() {
            // SAFETY: the caller's: the lock is open still, and to write.
            unsafe { super::long_noise::hand_over(from, object, s.len, get(lock + 0x20)) };
        }
        if let Some(said) = said.filter(|s| s.rows) {
            written::rows_are(s.address, said.bytes.min(s.len));
        }
        if self.space.in_arena(s.address) {
            self.space.in_place(s.address, s.len);
            return;
        }
        if s.texture() {
            // Rows of texels, which the card copies from where it has memory for them.
            // SAFETY: the caller's: the lock says how many bytes it handed out.
            let len = u64::from(unsafe { get::<u32>(lock + 0x18) });
            if len != 0 && self.space.backed(from as u64, len) {
                // SAFETY: the memory of the lock.
                unsafe { self.put(from as u64, from, len) };
            }
            return;
        }
        if s.len == 0 || !Space::holds(s.address, s.len) {
            return;
        }
        // SAFETY: the caller's: what was written, if the engine says it (from the first byte of the whole).
        let [begin, end] = unsafe { get::<[u64; 2]>(lock + 0x20) };
        let inside = s.flags & INSIDE != 0;
        let (at, len) = match said {
            Some(said) => (0, said.bytes.min(s.len)),
            None if !inside && begin < end && end <= s.len => (begin, end - begin),
            None => (0, s.len),
        };
        self.counts.unlocks.fetch_add(1, Relaxed);
        self.counts.parts.fetch_add(u64::from(len != s.len), Relaxed);
        self.counts.left.fetch_add(s.len - len, Relaxed);
        // (Inside another object's bytes the pointer says where.)
        let address = if inside { from as u64 } else { s.address };
        let diff_entry = (at == 0 && len == s.len && !inside && diff_enabled() && diff_candidate(&s))
            .then(|| self.shadows.get_or_insert(address, len))
            .flatten();
        // SAFETY: the memory of the lock, or the part of it that was written; and what the thread is given are bytes of the title's that the console's card
        // reads in place, so the engine leaves them as they are until the card is through with them, or says that they go.
        let copied = unsafe {
            if let Some(entry) = diff_entry {
                self.put_diffed(&s, from, &entry)
            } else {
                self.shadows.invalidate(address + at, len);
                if from as u64 == address && copies::takes(&self.space, address + at, len) {
                    self.counts.bytes.fetch_add(len, Relaxed);
                    len
                } else {
                    self.put(address + at, from + at as usize, len)
                }
            }
        };
        self.by_size(s.len, copied);
        self.took(began);
    }

    /// The processor wrote a buffer's bytes without a lock (the engine's copies of vertices for its editor).
    ///
    /// # Safety
    /// As [`Self::created`].
    pub(crate) unsafe fn filled(&self, object: usize) {
        let held = self.books().by_object.get(&object).copied();
        if let Some((address, len)) = held {
            self.shadows.invalidate(address, len);
            self.counts.filled.fetch_add(1, Relaxed);
            // SAFETY: the memory of a live buffer of the engine's.
            unsafe { self.put(address, address as usize, len) };
        }
    }

    /// The engine gives a buffer's memory up.
    pub(crate) fn released(&self, object: usize) {
        if self.let_go(object) {
            self.counts.gone.fetch_add(1, Relaxed);
        }
    }

    fn let_go(&self, object: usize) -> bool {
        rings::gone(object);
        let both = self.in_place().remove(&object);
        if let Some((address, len)) = both {
            self.space.no_longer(address, len);
        }
        let held = self.books().remove(object);
        if let Some((address, len)) = held {
            self.shadows.invalidate(address, len);
            copies::none_left_in(address, len);
            self.space.let_go(address, len);
        }
        held.is_some()
    }

    /// Streamed memory goes back: the buffers that lie in it are gone, whatever becomes of their objects.
    pub(crate) fn streamed_out(&self, address: u64, len: u64) {
        self.shadows.invalidate(address, len.max(1));
        copies::none_left_in(address, len.max(1));
        let gone: Vec<(u64, u64)> = {
            let mut b = self.books();
            let objects: Vec<usize> = b.by_address.range((address, 0)..(address + len.max(1), 0)).map(|((_, object), _)| *object).collect();
            objects.into_iter().inspect(|&o| rings::gone(o)).filter_map(|o| b.remove(o)).collect()
        };
        let both: Vec<_> = self.in_place().extract_if(|_, (a, _)| a.wrapping_sub(address) < len.max(1)).map(|(_, bytes)| bytes).collect();
        both.into_iter().for_each(|(address, len)| self.space.no_longer(address, len));
        self.counts.streamed_out.fetch_add(gone.len() as u64, Relaxed);
        for (address, len) in gone {
            self.space.let_go(address, len);
        }
    }

    /// Every buffer there is, by address: its bytes, bind and memory flags, whether the card reads the title's own memory there, and for those
    /// that are meant to be read there what the system says of that memory.
    ///
    /// # Safety
    /// The engine makes and releases no buffer meanwhile (else a line is wrong).
    pub(crate) unsafe fn all(&self) -> String {
        let meant = self.in_place().clone();
        let mut all: Vec<(u64, u64, usize, bool)> = self.books().by_object.iter().map(|(&o, &(a, len))| (a, len, o, false)).collect();
        all.extend(meant.into_iter().map(|(o, (a, len))| (a, len, o, true)));
        all.sort_unstable();
        let mut text = String::new();
        for (address, len, object, meant) in all {
            // SAFETY: the caller's: an object that is alive.
            let s = unsafe { Seen::at(object) };
            let there = self.space.pointer(address) == Some(address as *mut u8);
            text += &format!("{address:#x} +{len:#x} object {object:#x} bind {:#x} flags {:#x} {}", s.bind, s.flags, if there { "title" } else { "card" });
            if meant {
                let mut m = MEMORY_BASIC_INFORMATION::default();
                // SAFETY: a plain query into our own structure.
                unsafe { VirtualQuery(Some(address as *const _), &mut m, size_of_val(&m)) };
                text += &format!(
                    " MEANT allocation {:#x} region {:#x} +{:#x} protect {:#x} type {:#x}",
                    m.AllocationBase as usize, m.BaseAddress as usize, m.RegionSize, m.Protect.0, m.Type.0
                );
            }
            text.push('\n');
        }
        text
    }

    pub(crate) fn line(&self) -> String {
        let c = &self.counts;
        let n = |v: &AtomicU64| v.load(Relaxed);
        let held = self.books().by_object.len();
        format!(
            "buffers: {} made ({} shown in place, {} beside memory of the card's, {} in the frames' data, {} without memory), {} gone, {} streamed out, {held} held; {} unlocks ({} of a part, {} MiB less, {} MiB diff-skipped, {} bypassed), \
             {} filled; {} MiB copied, {:.1} ms (most since the last line: {}); {}; {:?}",
            n(&c.made),
            n(&c.shown),
            n(&c.beside),
            n(&c.framed),
            n(&c.nowhere),
            n(&c.gone),
            n(&c.streamed_out),
            n(&c.unlocks),
            n(&c.parts),
            n(&c.left) >> 20,
            n(&c.skipped) >> 20,
            n(&c.bypasses),
            n(&c.filled),
            n(&c.bytes) >> 20,
            n(&c.microseconds) as f64 / 1000.0,
            self.most(),
            copies::line(),
            self.whys.lock().unwrap_or_else(|e| e.into_inner()),
        ) + &rings::line()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::testgpu::Gpu;
    use windows::Win32::System::Memory::{MEM_COMMIT, MEM_DECOMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};

    /// Memory at an address of the title's, for good.
    fn memory(at: usize, bytes: usize) -> usize {
        // SAFETY: a plain reservation of our own.
        let p = unsafe { VirtualAlloc(Some(at as *const _), bytes, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as usize;
        assert_eq!(p, at, "the place is free");
        p
    }

    fn put<T>(at: usize, value: T) {
        // SAFETY: memory of the test's.
        unsafe { (at as *mut T).write_unaligned(value) }
    }

    /// An engine's buffer: its bytes' address, count, stride, bind and memory flags.
    fn object(address: usize, count: u32, stride: u16, bind: u16, flags: u16) -> Box<[u64; 9]> {
        let o = Box::new([0u64; 9]);
        let at = o.as_ptr() as usize;
        put(at + 8, count);
        put(at + 0xc, stride);
        put(at + 0xe, bind);
        put(at + 0x10, flags);
        put(at + 0x18, address);
        o
    }

    fn lock(pointer: usize, object: usize, part: [u64; 2], mode: u8) -> Box<[u64; 8]> {
        let l = Box::new([0u64; 8]);
        let at = l.as_ptr() as usize;
        put(at, pointer);
        put(at + 0x20, part);
        put(at + 0x30, object);
        put(at + 0x3c, mode);
        l
    }

    #[test]
    fn bytes_with_a_page_missing_are_not_read() {
        const AT: usize = 0x9_4e00_0000;
        const BYTES: usize = 4 * GRANULE as usize;
        // Memory behind the first, the second and the fourth page.
        // SAFETY: plain reservations of our own.
        unsafe {
            assert_eq!(VirtualAlloc(Some(AT as *const _), BYTES, MEM_RESERVE, PAGE_READWRITE) as usize, AT, "the place is free");
            for page in [0, 1, 3] {
                assert!(!VirtualAlloc(Some((AT + page * GRANULE as usize) as *const _), GRANULE as usize, MEM_COMMIT, PAGE_READWRITE).is_null());
            }
        }
        let (at, page) = (AT as u64, GRANULE);
        for (from, len, there) in [
            (0, 1, true),
            (0, 2 * page, true),
            (page - 1, 2, true),
            (8, 2 * page - 8, true),
            (8, 2 * page - 7, false),
            (2 * page - 1, 1, true),
            (2 * page - 1, 2, false),
            (2 * page, 16, false),
            (page, 3 * page, false),
            (3 * page, page, true),
            (3 * page + 5, page, false),
        ] {
            assert_eq!(readable(at + from, len), there, "{from:#x} +{len:#x}");
        }
        assert!(!readable(0x10, 16));
    }

    #[test]
    fn the_card_has_what_the_processor_wrote_as_long_as_the_buffer_lives() {
        let Some(gpu) = Gpu::get() else { return };
        const AT: usize = 0x9_4000_0000;
        let m = memory(AT, 1 << 20);
        let space = Arc::new(Space::new(&gpu.device).expect("the space"));
        let (told, went) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let buffers = Buffers::new(space.clone(), {
            let told = told.clone();
            Box::new(move |record| told.lock().unwrap().push(record))
        }, {
            let went = went.clone();
            Box::new(move |address, len| went.lock().unwrap().push((address, len)))
        });
        // SAFETY: the card's memory behind an address the test has backed.
        let on_card = |at: usize| unsafe { space.pointer(at as u64).expect("memory of the card's").cast::<u32>().read_unaligned() };
        let at = |o: &Box<[u64; 9]>| o.as_ptr() as usize;

        // Made with bytes in it, 20 of them rounded up to 32 (vertices).
        put(m + 0x100, [1u32, 2, 3, 4, 5]);
        let a = object(m + 0x100, 5, 4, 1, 0);
        // SAFETY: objects and locks of the test's, here and below.
        unsafe { buffers.created(at(&a)) };
        assert_eq!([0, 4, 16].map(|i| on_card(m + 0x100 + i)), [1, 2, 5]);
        assert_eq!(buffers.books().by_object[&at(&a)], ((m + 0x100) as u64, 32));
        // Written again, but the lock says only which part; then all of it; a lock to read changes nothing.
        put(m + 0x100, [10u32, 20, 30, 40, 50]);
        unsafe { buffers.unlocked(lock(m + 0x100, at(&a), [4, 12], 2).as_ptr() as usize) };
        assert_eq!([0, 4, 8, 12].map(|i| on_card(m + 0x100 + i)), [1, 20, 30, 4]);
        put(m + 0x100, [11u32, 21]);
        unsafe { buffers.unlocked(lock(m + 0x100, at(&a), [0, 0], 1).as_ptr() as usize) };
        assert_eq!(on_card(m + 0x100), 1);
        unsafe { buffers.unlocked(lock(m + 0x100, at(&a), [0, 0], 2).as_ptr() as usize) };
        assert_eq!([0, 4, 8].map(|i| on_card(m + 0x100 + i)), [11, 21, 30]);
        // The engine's code knows how much it wrote, for the one unlock it is said of.
        put(m + 0x100, [13u32, 23, 33]);
        written::say(8);
        unsafe { buffers.unlocked(lock(m + 0x100, at(&a), [0, 0], 2).as_ptr() as usize) };
        assert_eq!([0, 4, 8].map(|i| on_card(m + 0x100 + i)), [13, 23, 30]);
        unsafe { buffers.unlocked(lock(m + 0x100, at(&a), [0, 0], 2).as_ptr() as usize) };
        assert_eq!(on_card(m + 0x108), 33);
        // Without a lock.
        put(m + 0x100, 12u32);
        unsafe { buffers.filled(at(&a)) };
        assert_eq!(on_card(m + 0x100), 12);

        // Memory both write is shown in place, if it was opened when it was new: nothing is copied, nothing is held.
        pieces::open_with(&gpu.device).expect("a device that opens memory");
        let new = pieces::new(1 << 20, 0).expect("a piece") + 0x2_0000;
        let b = object(new, 64, 4, 0, 2);
        unsafe { buffers.created(at(&b)) };
        put(new, 77u32);
        assert_eq!((on_card(new), space.pointer(new as u64).unwrap() as usize), (77, new));
        // Streamed memory was not: a copy when it is made and whenever the engine has filled it, and Windows gets the page back.
        let dents = object(m + 0x8_0000, 16, 4, 1, 2);
        put(m + 0x8_0000, 70u32);
        unsafe { buffers.created(at(&dents)) };
        put(m + 0x8_0000, 71u32);
        assert_eq!((space.is_shown((m + 0x8_0000) as u64), on_card(m + 0x8_0000)), (false, 70));
        unsafe { buffers.filled(at(&dents)) };
        assert_eq!((on_card(m + 0x8_0000), space.opened_by_address()), (71, 0));
        buffers.released(at(&dents));
        // SAFETY: memory of the test's that nobody has any more.
        unsafe { VirtualFree((m + 0x8_0000) as *mut _, 0x1_0000, MEM_DECOMMIT) }.expect("the page goes back");
        // Shown because a view of it came first: the buffer has the card's memory all the same, and who has views of it is told.
        let early = (m + 0x5_0000) as u64;
        assert_eq!(space.show(early, 64, Wants::Perhaps), Ok(true));
        let f = object(m + 0x5_0000, 16, 4, 0, 0);
        put(m + 0x5_0000, 8u32);
        unsafe { buffers.created(at(&f)) };
        assert_eq!((space.is_shown(early), on_card(m + 0x5_0000), std::mem::take(&mut *went.lock().unwrap())), (false, 8, vec![(early, 64)]));
        put(m + 0x5_0000, 9u32);
        assert_eq!(on_card(m + 0x5_0000), 8);
        buffers.released(at(&f));
        // The one both use goes, and nobody needs the title's memory there any more; made again it does.
        assert!(!space.may_go(new as u64));
        buffers.released(at(&b));
        assert!(space.may_go(new as u64));
        unsafe { buffers.created(at(&b)) };
        unsafe { buffers.created(at(&b)) };
        buffers.released(at(&b));
        assert!(space.may_go(new as u64) && went.lock().unwrap().is_empty());
        // Beside memory of the card's it gets a copy like the others.
        put(m + 0x200, 5u32);
        let c = object(m + 0x200, 4, 4, 0, 3);
        unsafe { buffers.created(at(&c)) };
        put(m + 0x200, 6u32);
        assert_eq!(on_card(m + 0x200), 5);
        unsafe { buffers.unlocked(lock(m + 0x200, at(&c), [0, 0], 2).as_ptr() as usize) };
        assert_eq!(on_card(m + 0x200), 6);

        // Constants: the record is passed on.
        let d = object(m + 0x3000, 4, 16, CONSTANTS, 0);
        put(at(&d) + 0x38, 0x1234usize);
        unsafe { buffers.created(at(&d)) };
        assert_eq!(*told.lock().unwrap(), [0x1234]);

        // Gone: by the engine's word, by streaming, and because the object was made again.
        let far = memory(AT + (32 << 20), 1 << 20);
        buffers.released(at(&a));
        buffers.released(at(&a));
        put(at(&d) + 0x18, far);
        unsafe { buffers.created(at(&d)) };
        assert_eq!(buffers.books().by_address.keys().copied().collect::<Vec<_>>(), [((m + 0x200) as u64, at(&c)), (far as u64, at(&d))]);
        assert!(space.backed(far as u64, 64));
        buffers.streamed_out(far as u64, 0x1000);
        assert_eq!(buffers.books().by_object.len(), 1);
        buffers.released(at(&d));
        // (The memory goes some frames later, and only what nobody holds.)
        (0..10).for_each(|_| space.frame());
        assert!(space.backed((m + 0x200) as u64, 16) && !space.backed(far as u64, 16));
        // An object whose memory cannot be read has some on the card all the same.
        let e = object(AT + (64 << 20), 4, 4, 0, 0);
        unsafe { buffers.created(at(&e)) };
        assert_eq!(buffers.whys.lock().unwrap().keys().cloned().collect::<Vec<_>>(), ["memory the processor cannot read"]);
        assert!(gpu.complaints().is_empty());
    }

    #[test]
    fn a_big_buffer_is_there_before_the_card_gets_a_list() {
        let Some(gpu) = Gpu::get() else { return };
        const AT: usize = 0x9_5000_0000;
        const BYTES: usize = 4 << 20;
        let m = memory(AT, BYTES);
        let space = Arc::new(Space::new(&gpu.device).expect("the space"));
        let buffers = Buffers::new(space.clone(), Box::new(|_| {}), Box::new(|_, _| {}));
        // SAFETY: the card's memory behind an address the test has backed.
        let on_card = |at: usize| unsafe { space.pointer(at as u64).expect("memory of the card's").cast::<u32>().read_unaligned() };
        copies::start().unwrap();
        let o = object(m, BYTES as u32 / 4, 4, 0, 0);
        let object = o.as_ptr() as usize;
        let last = m + BYTES - 4;
        // SAFETY: objects and locks of the test's, here and below.
        unsafe { buffers.created(object) };
        for i in 1..=100u32 {
            // All of it, and at once a few bytes of the same, which come last.
            put(m, i);
            put(last, i);
            unsafe { buffers.unlocked(lock(m, object, [0, 0], 2).as_ptr() as usize) };
            put(m, 1000 * i);
            unsafe { buffers.unlocked(lock(m, object, [0, 4], 2).as_ptr() as usize) };
            copies::all_made();
            assert_eq!((on_card(m), on_card(last)), (1000 * i, i));
        }
        // Its memory may go as soon as it is released, and as soon as it was streamed out.
        for gone in [true, false] {
            unsafe { buffers.unlocked(lock(m, object, [0, 0], 2).as_ptr() as usize) };
            if gone { buffers.released(object) } else { buffers.streamed_out(m as u64, BYTES as u64) }
            // SAFETY: memory of the test's that nobody has any more; and it is there again.
            unsafe {
                VirtualFree(m as *mut _, BYTES, MEM_DECOMMIT).expect("the pages go");
                assert!(!VirtualAlloc(Some(m as *const _), BYTES, MEM_COMMIT, PAGE_READWRITE).is_null());
                buffers.created(object);
            }
        }
        copies::all_made();
        assert!(copies::line().contains(", 0 without memory)"), "{}", copies::line());
        assert!(gpu.complaints().is_empty());
    }

    #[test]
    fn shadow_diff_scanners_match_scalar_and_trim_clean_lines() {
        let len = PAGE * 3 + 700;
        let base: Vec<u8> = (0..len).map(|i| ((i * 31 + 7) & 0xff) as u8).collect();
        let mut source = base.clone();
        // Mutate individual 64-byte lines across page boundaries and the short tail.
        for &pos in &[0usize, 64, 300, PAGE - 1, PAGE + 128, PAGE * 2 + 512, len - 5] {
            source[pos] ^= 0xa5;
        }
        let apply = |run: &mut dyn FnMut(&[u8], &mut [u8], &mut dyn FnMut(usize, &[u8]) -> Result<(), String>) -> Result<(), String>| {
            let mut shadow = base.clone();
            let mut remote = base.clone();
            let mut spans = Vec::new();
            run(&source, &mut shadow, &mut |at, bytes| {
                remote[at..at + bytes.len()].copy_from_slice(bytes);
                spans.push((at, bytes.len()));
                Ok(())
            })
            .unwrap();
            assert_eq!(shadow, source);
            assert_eq!(remote, source);
            spans
        };
        let scalar = apply(&mut |src, dst, send| upload_pages::<false>(src, dst, |a, b, _| (update_scalar(a, b), 0), send));
        let dispatched = apply(&mut |src, dst, send| upload_dirty(src, dst, send));
        assert!(!scalar.is_empty() && !dispatched.is_empty());
        // Unchanged second pass emits zero spans.
        let mut shadow = source.clone();
        let mut count = 0usize;
        upload_dirty(&source, &mut shadow, |_, _| {
            count += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 0);
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("sse2") {
            let sse = apply(&mut |src, dst, send| upload_pages::<true>(src, dst, |a, b, _| unsafe { scan_sse2(a, b) }, send));
            if std::is_x86_feature_detected!("avx2") {
                let avx2 = apply(&mut |src, dst, send| unsafe { upload_runs_avx2(src, dst, send) });
                assert_eq!(avx2, sse);
            }
            if std::is_x86_feature_detected!("avx512f") {
                let avx512 = apply(&mut |src, dst, send| unsafe { upload_runs_avx512(src, dst, send) });
                assert_eq!(avx512, sse);
            }
        }
    }

    #[test]
    fn shadows_invalidate_overlapping_ranges_and_bypass_dense_writes() {
        let shadows = Shadows::default();
        let a = shadows.get_or_insert(0x10000, 0x4000).unwrap();
        let b = shadows.get_or_insert(0x20000, 0x4000).unwrap();
        assert!(Arc::ptr_eq(&a, &shadows.get_or_insert(0x10000, 0x4000).unwrap()));
        // Overlapping write invalidates only `a`.
        shadows.invalidate(0x12000, 64);
        assert!(!Arc::ptr_eq(&a, &shadows.get_or_insert(0x10000, 0x4000).unwrap()));
        assert!(Arc::ptr_eq(&b, &shadows.get_or_insert(0x20000, 0x4000).unwrap()));
        let mut st = ShadowState::default();
        st.observe(800, 1000);
        st.observe(800, 1000);
        assert!(!st.bypass);
        st.observe(800, 1000);
        assert!(st.bypass);
    }
}
