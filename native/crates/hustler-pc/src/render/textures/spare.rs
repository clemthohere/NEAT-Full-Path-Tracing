// SPDX-License-Identifier: GPL-3.0-or-later
//! Targets made ahead (`docs/PC_RENDER.md`, "Targets made ahead").
//!
//! The title has some hundred shadow maps for its lamps, in a handful of sizes, and first draws into one when a lamp comes near. The recording thread
//! made the texture for it then, and waited: 0.1 ms as a rule, but up to 87 ms when Windows was busy with the card's memory. So one or two of each
//! description that comes again lie ready here. They are *unused*: nothing was ever recorded with them, so what is handed out is exactly what
//! [`super::committed`] would have made, empty as Windows gives it, and one that is not wanted can go at any time, without a word to the card.
//!
//! That a request takes what lies ready and a thread of its own makes up for it, that the reserve has a limit which follows the card's memory, that it
//! goes when nobody asks, and that a taker never waits for the lock are EngineHook's (`resource/alloc/{reserve,reserve_thread}.rs`,
//! `resource/recycle.rs`, GPL-3.0-or-later), which keeps heaps so. Written anew in Tequila v1.1.0 (`recompdev/tequila`, `a9528118` / `156812b6`,
//! GPL-3.0-or-later): whole textures, and no texture's place is used twice.

use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

/// Descriptions that are remembered.
const LINES: usize = 64;
/// Nobody asked for one for so long: it may go for another, and after the longer time it goes in any case.
const OLD: Duration = Duration::from_secs(5);
const GOES: Duration = Duration::from_secs(60);
/// So often the thread looks after what lies ready.
const LOOKS: Duration = Duration::from_millis(250);
/// Requests that wait for the thread. One more is forgotten: it was only a guess.
const WAITING: usize = 16;
/// So many times a taker looks at the lock before it makes its texture itself.
const TRIES: usize = 64;
/// Cards with a local budget below this are treated as small for reserve sizing.
const SMALL_CARD_BUDGET: u64 = 9 << 30;

/// Coarse VRAM pressure bucket for reserve sizing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pressure {
    Normal,
    Small,
    Tight,
}

impl Pressure {
    fn now() -> Self {
        if super::super::card::short() || super::super::card::governor::tight() {
            Self::Tight
        } else if super::super::card::memory().is_some_and(|[_, room, _]| room > 0 && room < SMALL_CARD_BUDGET) {
            Self::Small
        } else {
            Self::Normal
        }
    }
}

/// All that a texture is made from. Two that are equal make the same texture.
#[derive(Clone)]
pub(super) struct Recipe {
    pub(super) desc: D3D12_RESOURCE_DESC1,
    /// The layout it begins in.
    pub(super) layout: D3D12_BARRIER_LAYOUT,
    pub(super) casts: Cow<'static, [DXGI_FORMAT]>,
    pub(super) clear: Option<D3D12_CLEAR_VALUE>,
    /// The clear's format and value, to the bit. (Only the part of the union that is meant.)
    cleared: Option<[u32; 5]>,
}

impl PartialEq for Recipe {
    fn eq(&self, other: &Self) -> bool {
        self.desc == other.desc && self.layout == other.layout && self.cleared == other.cleared && self.casts == other.casts
    }
}

impl Recipe {
    pub(super) fn new(desc: D3D12_RESOURCE_DESC1, layout: D3D12_BARRIER_LAYOUT, casts: Cow<'static, [DXGI_FORMAT]>, clear: Option<D3D12_CLEAR_VALUE>) -> Self {
        let cleared = clear.as_ref().map(|value| {
            let [a, b, c, d] = if desc.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL) {
                // SAFETY: a depth texture's clear is made of this part, or of noughts altogether.
                let value = unsafe { value.Anonymous.DepthStencil };
                [value.Depth.to_bits(), value.Stencil.into(), 0, 0]
            } else {
                // SAFETY: any other's is four numbers.
                unsafe { value.Anonymous.Color }.map(f32::to_bits)
            };
            [value.Format.0 as u32, a, b, c, d]
        });
        Self { desc, layout, casts, clear, cleared }
    }

    /// After so many were made there will be more. The lamps' shadow maps come in sets, so one is enough. Of anything else it takes two: what the engine
    /// makes when its settings change is mostly one of a kind.
    fn after(&self) -> u32 {
        let d = &self.desc;
        let lamp = d.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL) && d.Width == u64::from(d.Height) && d.Width <= 1024 && d.SampleDesc.Count == 1;
        if lamp { 1 } else { 2 }
    }
}

/// What may lie ready, by the card's memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Limit {
    /// In all.
    bytes: u64,
    /// Of one description, if it is small.
    each: usize,
}

impl Limit {
    /// Two of one description only up to this size.
    const SMALL: u64 = 1 << 20;

    pub(super) fn of(pressure: Pressure, full: bool) -> Self {
        match pressure {
            _ if full => Self { bytes: 0, each: 0 },
            Pressure::Normal => Self { bytes: 24 << 20, each: 2 },
            Pressure::Small => Self { bytes: 6 << 20, each: 1 },
            Pressure::Tight => Self { bytes: 2 << 20, each: 1 },
        }
    }

    fn now() -> Self {
        Self::of(Pressure::now(), false)
    }

    /// How many of `bytes` each may lie ready: none of those that would take more than a third of all there is.
    fn count(self, bytes: u64) -> usize {
        match bytes {
            0 => 0,
            _ if bytes > self.bytes / 3 => 0,
            _ if bytes > Self::SMALL => self.each.min(1),
            _ => self.each,
        }
    }
}

struct Line<R> {
    recipe: Recipe,
    bytes: u64,
    ready: Vec<R>,
    /// How many the engine had made, and when the last.
    seen: u32,
    asked: Instant,
}

impl<R> Line<R> {
    fn held(&self) -> u64 {
        self.bytes * self.ready.len() as u64
    }
}

/// What lies ready, by description, and what was asked for before. Only the thread adds to it or makes room. Whatever leaves it is handed to the caller, so
/// that nothing is given back to the driver under the lock.
struct Shelf<R> {
    lines: Vec<Line<R>>,
}

impl<R> Default for Shelf<R> {
    fn default() -> Self {
        Self { lines: Vec::new() }
    }
}

impl<R> Shelf<R> {
    fn held(&self) -> u64 {
        self.lines.iter().map(Line::held).sum()
    }

    fn take(&mut self, recipe: &Recipe) -> Option<(R, u64)> {
        let line = self.lines.iter_mut().find(|l| !l.ready.is_empty() && l.recipe == *recipe)?;
        line.ready.pop().map(|r| (r, line.bytes))
    }

    /// The engine had one made.
    #[must_use]
    fn ask(&mut self, recipe: &Recipe, bytes: u64, now: Instant) -> Vec<R> {
        if let Some(line) = self.lines.iter_mut().find(|l| l.recipe == *recipe) {
            line.seen = line.seen.saturating_add(1);
            line.asked = now;
            return Vec::new();
        }
        let mut gone = Vec::new();
        if self.lines.len() >= LINES
            && let Some((oldest, _)) = self.lines.iter().enumerate().min_by_key(|(_, l)| l.asked)
        {
            gone = self.lines.swap_remove(oldest).ready;
        }
        self.lines.push(Line { recipe: recipe.clone(), bytes, ready: Vec::new(), seen: 1, asked: now });
        gone
    }

    /// Whether one more is to be made, and what goes for it: of descriptions nobody asked for lately, those first that wait longest. (If all are wanted,
    /// none goes. They would only take turns.)
    #[must_use]
    fn make_room(&mut self, recipe: &Recipe, limit: Limit, now: Instant) -> (bool, Vec<R>) {
        let Some(line) = self.lines.iter().find(|l| l.recipe == *recipe) else { return (false, Vec::new()) };
        let bytes = line.bytes;
        if line.seen < recipe.after() || line.ready.len() >= limit.count(bytes) {
            return (false, Vec::new());
        }
        let mut free = limit.bytes.saturating_sub(self.held());
        if free >= bytes {
            return (true, Vec::new());
        }
        let mut old: Vec<&mut Line<R>> =
            self.lines.iter_mut().filter(|l| !l.ready.is_empty() && now.saturating_duration_since(l.asked) >= OLD).collect();
        if free + old.iter().map(|l| l.held()).sum::<u64>() < bytes {
            return (false, Vec::new());
        }
        old.sort_unstable_by_key(|l| l.asked);
        let mut gone = Vec::new();
        for line in old {
            if free >= bytes {
                break;
            }
            free += line.held();
            gone.append(&mut line.ready);
        }
        (true, gone)
    }

    /// One was made. It comes back if there is no place for it any more.
    fn put(&mut self, recipe: &Recipe, made: R, limit: Limit) -> Option<R> {
        let held = self.held();
        match self.lines.iter_mut().find(|l| l.recipe == *recipe) {
            Some(line) if held + line.bytes <= limit.bytes && line.ready.len() < limit.count(line.bytes) => {
                line.ready.push(made);
                None
            }
            _ => Some(made),
        }
    }

    /// It could not be made: it is as if it had never been asked for.
    fn forget(&mut self, recipe: &Recipe) {
        self.lines.retain(|l| l.recipe != *recipe || !l.ready.is_empty());
    }

    /// What nobody asked for in a minute, and what is over the limit, those first that wait longest.
    #[must_use]
    fn trim(&mut self, limit: Limit, now: Instant) -> Vec<R> {
        let mut held = self.held();
        let mut all: Vec<&mut Line<R>> = self.lines.iter_mut().filter(|l| !l.ready.is_empty()).collect();
        all.sort_unstable_by_key(|l| l.asked);
        let mut gone = Vec::new();
        for line in all {
            if held > limit.bytes || now.saturating_duration_since(line.asked) >= GOES {
                held -= line.held();
                gone.append(&mut line.ready);
            }
        }
        gone
    }

    #[must_use]
    fn empty(&mut self) -> Vec<R> {
        self.lines.iter_mut().flat_map(|l| std::mem::take(&mut l.ready)).collect()
    }
}

fn lock<R>(shelf: &Mutex<Shelf<R>>) -> MutexGuard<'_, Shelf<R>> {
    shelf.lock().unwrap_or_else(|e| e.into_inner())
}

/// (Whoever has the lock moves a few words. If he was put to sleep with it, nobody waits for him.)
fn glance<R>(shelf: &Mutex<Shelf<R>>) -> Option<MutexGuard<'_, Shelf<R>>> {
    for _ in 0..TRIES {
        match shelf.try_lock() {
            Ok(shelf) => return Some(shelf),
            Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => std::hint::spin_loop(),
        }
    }
    None
}

struct Ask {
    recipe: Recipe,
    bytes: u64,
}

/// The thread: until nobody can ask any more. Everything is made and given back outside the lock.
fn serve<R>(asked: Receiver<Ask>, shelf: &Mutex<Shelf<R>>, limit: impl Fn() -> Limit, mut make: impl FnMut(&Recipe) -> Option<R>, made: &AtomicU64) {
    let mut holds = false;
    loop {
        let next = if holds { asked.recv_timeout(LOOKS) } else { asked.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        if matches!(next, Err(RecvTimeoutError::Disconnected)) {
            return;
        }
        let gone = lock(shelf).trim(limit(), Instant::now());
        drop(gone);
        if let Ok(Ask { recipe, bytes }) = next {
            let gone = lock(shelf).ask(&recipe, bytes, Instant::now());
            drop(gone);
            loop {
                let (more, gone) = lock(shelf).make_room(&recipe, limit(), Instant::now());
                drop(gone);
                if !more {
                    break;
                }
                let Some(one) = make(&recipe) else {
                    lock(shelf).forget(&recipe);
                    break;
                };
                // (The card's memory may have become short while the driver was at it.)
                let back = lock(shelf).put(&recipe, one, limit());
                if back.is_some() {
                    drop(back);
                    break;
                }
                made.fetch_add(1, Relaxed);
            }
        }
        holds = lock(shelf).held() != 0;
    }
}

/// See the module.
pub(super) struct Spares {
    shelf: Arc<Mutex<Shelf<ID3D12Resource>>>,
    asks: Option<SyncSender<Ask>>,
    worker: Option<std::thread::JoinHandle<()>>,
    made: Arc<AtomicU64>,
    used: AtomicU64,
}

impl Spares {
    /// `LARP_PC_TARGET_SPARE=0`: every target is made by the thread that needs it, when it needs it.
    pub(super) fn wanted() -> bool {
        super::super::card::says("LARP_PC_TARGET_SPARE")
    }

    pub(super) fn new(device: &ID3D12Device10) -> Option<Self> {
        Self::within(device, Limit::now)
    }

    fn within(device: &ID3D12Device10, limit: impl Fn() -> Limit + Send + 'static) -> Option<Self> {
        let (shelf, made) = <(Arc<Mutex<Shelf<ID3D12Resource>>>, Arc<AtomicU64>)>::default();
        let (asks, asked) = sync_channel(WAITING);
        let (device, on, count) = (device.clone(), shelf.clone(), made.clone());
        let make = move |r: &Recipe| match super::committed(&device, &r.desc, r.layout, &r.casts, r.clear.as_ref()) {
            Ok(Some(resource)) => Some(resource),
            other => {
                tracing::warn!("PC renderer: could not make a target ahead: {other:?}");
                None
            }
        };
        match std::thread::Builder::new().name("pc-target-spares".into()).spawn(move || serve(asked, &on, limit, make, &count)) {
            Ok(worker) => Some(Self { shelf, asks: Some(asks), worker: Some(worker), made, used: AtomicU64::new(0) }),
            Err(why) => {
                tracing::warn!("PC renderer: cannot make targets ahead: {why}");
                None
            }
        }
    }

    /// One that lies ready, and its bytes. Never waits.
    pub(super) fn take(&self, recipe: &Recipe) -> Option<(ID3D12Resource, u64)> {
        let taken = glance(&self.shelf)?.take(recipe)?;
        self.used.fetch_add(1, Relaxed);
        Some(taken)
    }

    /// The engine had one made of `bytes`, from here or not: the thread makes up for it. Never waits.
    pub(super) fn ask(&self, recipe: Recipe, bytes: u64) {
        if let Some(asks) = &self.asks {
            let _ = asks.try_send(Ask { recipe, bytes });
        }
    }

    /// Memory was refused or room is being made: all of it goes, now.
    pub(super) fn release(&self) {
        let gone = lock(&self.shelf).empty();
        drop(gone);
    }

    /// For the log.
    pub(super) fn line(&self) -> String {
        let held = lock(&self.shelf).held();
        format!("; {} targets made ahead, {} used, {} KiB ready", self.made.load(Relaxed), self.used.load(Relaxed), held >> 10)
    }
}

impl Drop for Spares {
    fn drop(&mut self) {
        drop(self.asks.take());
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            tracing::warn!("PC renderer: the thread that makes targets ahead panicked");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DEPTH, Shape, TARGET, UNORDERED, description};
    use super::*;

    const MIB: u64 = 1 << 20;
    const ROOMY: Limit = Limit { bytes: 24 << 20, each: 2 };
    const NOTHING: Limit = Limit { bytes: 0, each: 0 };

    fn words(dimension: u32, width: u32, height: u32, depth: u32, mips: u32, format: u32, samples: u32, flags: u32) -> [u32; 14] {
        [dimension, 0, 0, 0, width, 0, height, depth | mips << 16, format, samples, 0, 0, flags, 0]
    }

    fn recipe(width: u32, height: u32, flags: u32) -> Recipe {
        let shape = Shape::of(&words(3, width, height, 1, 1, 53, 1, flags));
        Recipe::new(description(&shape, 53, flags), D3D12_BARRIER_LAYOUT_COMMON, Cow::Borrowed(&[]), None)
    }

    fn depth_clear(depth: f32, stencil: u8) -> D3D12_CLEAR_VALUE {
        let value = D3D12_DEPTH_STENCIL_VALUE { Depth: depth, Stencil: stencil };
        D3D12_CLEAR_VALUE { Format: DXGI_FORMAT(20), Anonymous: D3D12_CLEAR_VALUE_0 { DepthStencil: value } }
    }

    fn colour_clear(colour: [f32; 4]) -> D3D12_CLEAR_VALUE {
        D3D12_CLEAR_VALUE { Format: DXGI_FORMAT(28), Anonymous: D3D12_CLEAR_VALUE_0 { Color: colour } }
    }

    #[test]
    fn only_what_makes_the_very_same_texture_is_equal() {
        let of = |change: fn(&mut D3D12_RESOURCE_DESC1), casts: &'static [DXGI_FORMAT], clear| {
            let mut desc = recipe(256, 256, DEPTH).desc;
            change(&mut desc);
            Recipe::new(desc, D3D12_BARRIER_LAYOUT_COMMON, Cow::Borrowed(casts), clear)
        };
        let plain = of(|_| {}, &[], None);
        assert!(plain == of(|_| {}, &[], None) && plain == plain.clone());
        assert!(plain != Recipe { layout: D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_COMMON, ..plain.clone() }, "one that begins in another layout");
        let changes: [fn(&mut D3D12_RESOURCE_DESC1); 10] = [
            |d| d.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE3D,
            |d| d.Alignment = 65536,
            |d| d.Width += 1,
            |d| d.Height += 1,
            |d| d.DepthOrArraySize += 1,
            |d| d.MipLevels += 1,
            |d| d.Format = DXGI_FORMAT(39),
            |d| d.SampleDesc.Count = 4,
            |d| d.Layout = D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE,
            |d| d.Flags |= D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
        ];
        assert!(changes.iter().all(|&change| of(change, &[], None) != plain));
        let (one, other) = (&[DXGI_FORMAT(28), DXGI_FORMAT(29)], &[DXGI_FORMAT(29), DXGI_FORMAT(28)]);
        assert!(of(|_| {}, one, None) != plain && of(|_| {}, one, None) != of(|_| {}, other, None));
        let depth = |d, s| of(|_| {}, &[], Some(depth_clear(d, s)));
        assert!(depth(0.0, 0) == depth(0.0, 0) && depth(0.0, 0) != plain);
        assert!(depth(0.0, 0) != depth(-0.0, 0) && depth(0.0, 0) != depth(1.0, 0) && depth(0.0, 0) != depth(0.0, 1));
        assert!(depth(0.0, 0) == of(|_| {}, &[], Some(D3D12_CLEAR_VALUE { Format: DXGI_FORMAT(20), ..Default::default() })), "all noughts");
        let colour = |c| Recipe::new(recipe(256, 256, TARGET).desc, D3D12_BARRIER_LAYOUT_COMMON, Cow::Borrowed(&[]), Some(colour_clear(c)));
        assert!(colour([0.0, 0.0, 0.0, 1.0]) == colour([0.0, 0.0, 0.0, 1.0]) && colour([0.0, 0.0, 0.0, 1.0]) != colour([0.0; 4]));
        assert!(colour([f32::NAN; 4]) == colour([f32::NAN; 4]), "a taker finds it again whatever the number is");
    }

    #[test]
    fn a_small_card_keeps_little_and_a_full_one_nothing() {
        let all = [Pressure::Normal, Pressure::Small, Pressure::Tight].map(|p| Limit::of(p, false));
        assert_eq!(all.map(|l| l.bytes / MIB), [24, 6, 2]);
        assert_eq!(all.map(|l| l.count(384 << 10)), [2, 1, 1]);
        assert_eq!(all.map(|l| l.count(2 * MIB)), [1, 1, 0]);
        assert_eq!(all.map(|l| l.count(8 * MIB)), [1, 0, 0]);
        assert_eq!(all.map(|l| l.count(1920 * 1088 * 4 + 64 * 1024)), [0; 3]);
        for pressure in [Pressure::Normal, Pressure::Small, Pressure::Tight] {
            assert_eq!(Limit::of(pressure, true), NOTHING);
            assert_eq!(Limit::of(pressure, false).count(0), 0);
        }
        assert_eq!(NOTHING.count(1), 0);
    }

    #[test]
    fn a_lamp_comes_again_after_one_and_the_rest_after_two() {
        let mut shelf = Shelf::<u32>::default();
        let now = Instant::now();
        for (r, after) in [
            (recipe(256, 256, DEPTH), 1),
            (recipe(1024, 1024, DEPTH), 1),
            (recipe(2048, 2048, DEPTH), 2),
            (recipe(1920, 1080, DEPTH), 2),
            (recipe(256, 256, TARGET), 2),
            (recipe(64, 64, UNORDERED), 2),
        ] {
            assert!(!shelf.make_room(&r, ROOMY, now).0, "never seen");
            for n in 1..=3 {
                assert!(shelf.ask(&r, MIB, now).is_empty());
                assert_eq!(shelf.make_room(&r, ROOMY, now).0, n >= after, "{after}: {n}");
            }
        }
    }

    #[test]
    fn what_is_wanted_stays_and_what_is_old_makes_room() {
        let limit = Limit { bytes: 6 * MIB, each: 2 };
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let [a, b, c, big] = [128, 256, 512, 1024].map(|size| recipe(size, size, DEPTH));
        let mut shelf = Shelf::default();
        for (s, r, name) in [(0, &a, 'a'), (1, &b, 'b'), (2, &c, 'c')] {
            assert!(shelf.ask(r, MIB, at(s)).is_empty());
            for _ in 0..2 {
                assert_eq!(shelf.make_room(r, limit, at(s)), (true, vec![]));
                assert!(shelf.put(r, name, limit).is_none());
            }
            assert_eq!(shelf.make_room(r, limit, at(s)), (false, vec![]), "two of one, no more");
            assert_eq!(shelf.put(r, 'x', limit), Some('x'));
        }
        assert_eq!(shelf.held(), 6 * MIB);
        assert!(shelf.ask(&big, 2 * MIB, at(4)).is_empty());
        assert_eq!(shelf.make_room(&big, limit, at(4)), (false, vec![]));
        assert_eq!(shelf.make_room(&big, limit, at(7)), (true, vec!['a', 'a']));
        assert!(shelf.put(&big, 'd', limit).is_none());
        assert_eq!((shelf.held(), shelf.take(&a), shelf.take(&b)), (6 * MIB, None, Some(('b', MIB))));
        assert!(shelf.ask(&b, MIB, at(20)).is_empty());
        let mut wide = recipe(512, 512, DEPTH);
        wide.desc.DepthOrArraySize = 6;
        assert!(shelf.ask(&wide, 2 * MIB, at(20)).is_empty());
        assert_eq!(shelf.make_room(&wide, limit, at(20)), (true, vec!['c', 'c']));
    }

    #[test]
    fn nothing_outlives_a_minute_without_a_wish_or_a_card_that_became_small() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let [a, b] = [128, 256].map(|size| recipe(size, size, DEPTH));
        let mut shelf = Shelf::default();
        for (s, r, name) in [(0, &a, 'a'), (30, &b, 'b')] {
            assert!(shelf.ask(r, MIB, at(s)).is_empty() && shelf.put(r, name, ROOMY).is_none());
        }
        assert_eq!(shelf.trim(ROOMY, at(59)), vec![]);
        assert_eq!(shelf.trim(ROOMY, at(60)), vec!['a']);
        assert_eq!(shelf.trim(Limit { bytes: 0, each: 0 }, at(61)), vec!['b']);
        assert_eq!(shelf.held(), 0);
    }
}
