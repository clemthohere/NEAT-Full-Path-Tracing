//! Keep space for the next allocation before Windows starts demoting local heaps.
//! Adapted from LarpSandwich Native's governor.rs (MochaMishu, GPL-3.0-or-later), via Tequila v1.0.0.
//!
//! Tracks WDDM local-resident vs demoted-shared allocations to trim caches before PCIe spill,
//! leaving the player's mip selection, active effects and buffer placement budgets alone.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::astray::Astray;
use super::residency::{self, Local};

const MIB: u64 = 1 << 20;
const TIGHT_CARD: u64 = 10 << 30;
/// Residual demotion below 64 MiB (e.g. after alt-tab) does not hold pressure on (Tequila `b00bc90`).
const DEMOTED_HOLD: u64 = 64 * MIB;
const DEMOTED_URGENT: u64 = 256 * MIB;
const EVERY: Duration = Duration::from_millis(50);
const RETRY: Duration = Duration::from_secs(30);
const CALM: Duration = Duration::from_millis(750);
const FRESH: Duration = Duration::from_millis(500);

/// Space for bursts of new pictures, while unused textures can pay for it.
/// On 12 GB cards a scene change can consume over 500 MiB in a few seconds.
fn leaves(dedicated: u64) -> u64 {
    match dedicated >> 30 {
        0..=6 => 640 * MIB,
        10..=13 => 1536 * MIB,
        _ => 960 * MIB,
    }
}

#[derive(Clone, Copy, Debug)]
struct Look {
    local: Local,
    dedicated: u64,
    /// How much the process can occupy once its demoted heaps are back.
    ceiling: u64,
    reserve: u64,
    free: u64,
}

impl Look {
    fn of(dedicated: u64, [used, budget]: [u64; 2], local: Local) -> Option<Self> {
        if budget == 0 || local.all > dedicated {
            return None;
        }
        // A 32 MiB heap can fail to land locally before the last 5% is used.
        // Subtract only other residents. Our demotions are already in Requested.
        let others = local.all.checked_sub(local.resident())?;
        let fits = dedicated / 20 * 19;
        let ceiling = budget.min(fits.saturating_sub(others));
        let free = ceiling.saturating_sub(local.requested.max(used));
        Some(Self {
            local,
            dedicated,
            ceiling,
            reserve: leaves(dedicated),
            free,
        })
    }

    fn target(self) -> u64 {
        self.ceiling.saturating_sub(self.reserve)
    }
}

#[derive(Default)]
struct Rule {
    tight: bool,
    urgent: bool,
    calm: Option<Instant>,
}

impl Rule {
    fn step(&mut self, now: Instant, look: Look) {
        // Roomy >= 10 GiB cards with ample free VRAM ignore residual demotion bytes (e.g. post-alt-tab)
        // so caches do not thrash; tight < 10 GiB cards hold pressure only at >= 64 MiB demoted (Tequila `b00bc90`).
        let tight_card = look.dedicated < TIGHT_CARD;
        let demotion_counts = tight_card || look.free < look.reserve;
        if look.free < look.reserve || (demotion_counts && look.local.demoted >= DEMOTED_HOLD) {
            self.tight = true;
            self.calm = None;
        } else if look.free < look.reserve + 256 * MIB {
            self.calm = None;
        } else if self.tight && now.saturating_duration_since(*self.calm.get_or_insert(now)) >= CALM
        {
            self.tight = false;
            self.calm = None;
        }
        // Only the second stage also gives up idle buffer and ray heaps early.
        let least = if self.urgent { 750 } else { 400 };
        self.urgent = (demotion_counts && look.local.demoted >= DEMOTED_URGENT) || look.free < least * MIB;
    }
}

#[derive(Default)]
struct Watch {
    next: Option<Instant>,
    last: Option<(Instant, Local)>,
    rule: Rule,
    look: Option<Look>,
    astray: Astray,
}

impl Watch {
    fn start(setting: Option<&str>, supported: impl FnOnce() -> bool) -> Option<Mutex<Self>> {
        (super::unless_off(setting) && supported()).then(Mutex::default)
    }

    fn update(
        &mut self,
        now: Instant,
        dedicated: u64,
        memory: Option<[u64; 2]>,
        read: impl FnOnce() -> Result<Option<Local>, i32>,
    ) {
        if memory.is_some_and(|[_, room]| room != 0) && self.next.is_none_or(|at| now >= at) {
            // A pause in sampling is not evidence of sustained headroom.
            if self
                .last
                .is_some_and(|(at, _)| now.saturating_duration_since(at) > FRESH)
            {
                self.rule.calm = None;
            }
            self.next = Some(now + EVERY);
            self.last = match read() {
                Ok(local) => local.map(|s| (now, s)),
                Err(status) => {
                    // Older WDDM versions do not recognize the group queries.
                    static SAID: std::sync::Once = std::sync::Once::new();
                    SAID.call_once(|| tracing::info!("PC renderer: WDDM residency unavailable ({status:#x}), using DXGI pressure"));
                    self.next = Some(now + RETRY);
                    None
                }
            };
        }
        self.look = memory
            .zip(self.last)
            .and_then(|(m, (_, local))| Look::of(dedicated, m, local));
        if let Some(look) = self.look {
            self.rule.step(now, look);
        } else {
            self.rule = Rule::default();
        }
    }
}

static WATCH: OnceLock<Option<Mutex<Watch>>> = OnceLock::new();
// Worker and allocation paths never wait on a kernel query or take the frame lock.
static TARGET: AtomicU64 = AtomicU64::new(u64::MAX);
static TIGHT: AtomicBool = AtomicBool::new(false);
static URGENT: AtomicBool = AtomicBool::new(false);

/// Called at frame end, never from the file worker.
pub(super) fn frame(now: Instant, memory: Option<[u64; 2]>) {
    let Some(card) = super::get() else { return };
    let Some(watch) = WATCH.get_or_init(|| {
        Watch::start(
            std::env::var("LARP_MEMORY_GOVERNOR").ok().as_deref(),
            || {
                card.memory != 0
                && !super::on_wine()
                && !super::is_uma()
                // SAFETY: a plain query on the live device. The counters must cover all its nodes.
                && unsafe { card.device.GetNodeCount() } == 1
            },
        )
    }) else {
        return;
    };
    let Ok(mut watch) = watch.try_lock() else {
        return;
    };
    watch.update(now, card.memory, memory, || residency::read(&card.device));
    let outside = watch.look.map(|look| (look.local.demoted, look.free));
    if watch.astray.step(now, outside) {
        let (away, free) = outside.unwrap_or_default();
        tracing::warn!(
            "PC renderer: Windows keeps {} MiB of the card's memory outside it with {} MiB free, and the game crawls (stray GPU upload heaps detected)",
            away >> 20,
            free >> 20,
        );
    }
    TARGET.store(watch.look.map_or(u64::MAX, Look::target), Relaxed);
    TIGHT.store(watch.rule.tight, Relaxed);
    URGENT.store(watch.rule.urgent, Relaxed);
}

/// The worker can see local growth between two frame samples.
pub(in crate::render) fn target() -> u64 {
    TARGET.load(Relaxed)
}

pub(in crate::render) fn tight() -> bool {
    TIGHT.load(Relaxed)
}

pub(in crate::render) fn urgent() -> bool {
    URGENT.load(Relaxed)
}

/// Append to the existing frame report without another driver call. Ignore old
/// counters during a stall, when the last frame could be arbitrarily far away.
pub(super) fn line() -> Option<String> {
    let (look, tight) = {
        let watch = WATCH.get()?.as_ref()?.try_lock().ok()?;
        if watch.last?.0.elapsed() > FRESH {
            return None;
        }
        (watch.look?, watch.rule.tight)
    };
    Some(format!(
        "WDDM {} MiB requested, {} resident, {} demoted, {} local across all processes, {} allowed, {} free, cache pressure {}",
        look.local.requested >> 20,
        look.local.resident() >> 20,
        look.local.demoted >> 20,
        look.local.all >> 20,
        look.ceiling >> 20,
        look.free >> 20,
        tight,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(requested: u64, demoted: u64, all: u64) -> Local {
        Local {
            requested: requested * MIB,
            demoted: demoted * MIB,
            all: all * MIB,
        }
    }

    #[test]
    fn rollback_skips_device_probes_and_unsupported_devices_stay_on_dxgi() {
        for setting in ["0", " OFF ", "false", "no"] {
            assert!(Watch::start(Some(setting), || panic!("device probed")).is_none());
        }
        assert!(Watch::start(None, || true).is_some());
        assert!(Watch::start(Some("1"), || false).is_none());
    }

    #[test]
    fn competing_processes_and_demotions_count_once() {
        // LarpSandwich's 16 GB example. DXGI still shows 73 MiB available,
        // but the demoted 311 MiB have nowhere to come back to.
        let look = |s: Local| Look::of(15_977 * MIB, [s.requested, 14_662 * MIB], s).unwrap();
        let full = look(local(14_589, 311, 15_178));
        let resident = look(local(14_589, 0, 15_489));
        assert_eq!(full.ceiling, resident.ceiling);
        assert_eq!((full.ceiling / MIB, full.free), (14_278, 0));
        let good = look(local(13_700, 0, 14_600));
        assert_eq!(good.free / MIB, 578);
        assert_eq!(good.target() / MIB, 13_318);
    }

    #[test]
    fn a_cap_or_a_newer_dxgi_allocation_can_only_reduce_headroom() {
        let s = local(6000, 0, 6500);
        let look = |used, room| Look::of(8018 * MIB, [used * MIB, room * MIB], s).unwrap();
        assert_eq!(look(5900u64, 6800u64).free, 800 * MIB);
        assert_eq!(look(6200, 6800).free, 600 * MIB);
        assert_eq!(look(6200, 6800).target(), 5840 * MIB);
        assert_eq!(look(6200, 512).target(), 0);
        assert!(Look::of(8018 * MIB, [0, 0], s).is_none());
        assert!(Look::of(512 * MIB, [s.requested, 9000 * MIB], s).is_none());
        assert_eq!(
            [5920, 8018, 11943, 16045].map(|m| leaves(m * MIB) / MIB),
            [640, 960, 1536, 960]
        );
    }

    #[test]
    fn pressure_precedes_demotion_and_recovery_requires_sustained_room() {
        let now = Instant::now();
        let mut rule = Rule::default();
        let mut step = |ms, free, demoted| {
            let s = local(12_000, demoted, 12_900 - demoted);
            let look = Look::of(16_045 * MIB, [s.requested, (12_000 + free) * MIB], s).unwrap();
            rule.step(now + Duration::from_millis(ms), look);
            (rule.tight, rule.urgent)
        };
        assert_eq!(step(0, 1500u64, 0), (false, false));
        assert_eq!(step(50, 959, 0), (true, false));
        assert_eq!(step(100, 399, 0), (true, true));
        assert_eq!(step(150, 749, 0), (true, true));
        assert_eq!(step(200, 750, 0), (true, false));
        assert_eq!(step(300, 1300, 0), (true, false));
        assert_eq!(step(900, 1215, 0), (true, false));
        assert_eq!(step(1000, 1216, 0), (true, false));
        assert_eq!(step(1749, 1216, 0), (true, false));
        assert_eq!(step(1750, 1216, 0), (false, false));
        // Roomy >= 10 GiB card with ample free VRAM ignores residual post-alt-tab demotion bytes.
        assert_eq!(step(1800, 2000, 8), (false, false));
        assert_eq!(step(1850, 2000, 353), (false, false));
        // Tight < 10 GiB card holds pressure at >= 64 MiB demoted, urgent at >= 256 MiB, and recovers below 64 MiB.
        let mut tight_rule = Rule::default();
        let mut tight_step = |ms, free, demoted| {
            let s = local(5_000, demoted, 5_500 - demoted);
            let look = Look::of(8_018 * MIB, [s.requested, (5_000 + free) * MIB], s).unwrap();
            tight_rule.step(now + Duration::from_millis(ms), look);
            (tight_rule.tight, tight_rule.urgent)
        };
        assert_eq!(tight_step(0, 1800u64, 63), (false, false));
        assert_eq!(tight_step(50, 1800, 64), (true, false));
        assert_eq!(tight_step(100, 1800, 256), (true, true));
        assert_eq!(tight_step(150, 1800, 63), (true, false));
        assert_eq!(tight_step(900, 1800, 63), (false, false));
    }

    #[test]
    fn the_adapter_can_fill_before_the_process_budget_does() {
        let now = Instant::now();
        let mut w = Watch::default();
        let memory = Some([13_000 * MIB, 14_632 * MIB]);
        let mut step = |ms, all| {
            w.update(
                now + Duration::from_millis(ms),
                16_045 * MIB,
                memory,
                || Ok(Some(local(13_000, 0, all))),
            );
            (w.rule.tight, w.rule.urgent)
        };
        assert_eq!(step(0, 13_500), (false, false));
        assert_eq!(step(50, 14_400), (true, false));
        assert_eq!(step(100, 15_000), (true, true));
        assert_eq!(step(150, 13_500), (true, false));
        assert_eq!(
            step(5000, 13_500),
            (true, false),
            "a pause cannot release pressure"
        );
        assert_eq!(step(5400, 13_500), (true, false));
        assert_eq!(step(5800, 13_500), (false, false));
    }

    #[test]
    fn the_cache_rechecks_the_player_limit_and_forgets_bad_samples() {
        let start = Instant::now();
        let mut w = Watch::default();
        let card = 16_045 * MIB;
        let memory = Some([12_000 * MIB, 14_000 * MIB]);
        let read = || Ok(Some(local(12_000, 0, 13_000)));
        w.update(start, card, memory, read);
        assert!(!w.rule.tight);
        w.update(
            start + Duration::from_millis(49),
            card,
            Some([12_000 * MIB, 12_300 * MIB]),
            || panic!("early poll"),
        );
        assert!(w.rule.urgent);
        w.update(start + EVERY, card, memory, || Err(-1));
        assert!(w.look.is_none() && !w.rule.tight && !w.rule.urgent);
        w.update(start + EVERY * 2, card, memory, || panic!("backoff"));
        let retry = start + EVERY + RETRY;
        w.update(retry, card, memory, read);
        assert!(w.look.is_some());
        w.update(retry + EVERY, card, None, || panic!("missing DXGI"));
        assert!(w.look.is_none());
        w.update(retry + EVERY * 2, card, memory, || Ok(None));
        assert!(w.look.is_none());
    }
}
