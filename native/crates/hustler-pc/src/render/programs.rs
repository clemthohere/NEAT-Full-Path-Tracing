//! The pipelines of the engine's pipeline objects ([`super::pipelines`] has them by description).
//!
//! The engine draws with an object of its device's; what it described when it created the object was written down then
//! ([`super::device::described`]). An object's address is used again when it is gone, so the description decides: another one at the same address
//! is another pipeline.
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use super::ahead::{Beside, Drawn, Wanted};
use super::created;
use super::desc::Pipeline;
use super::fast::Map;
use super::list_bias;
use super::pipelines::{Made, Missing, Pipelines};
use super::raw_shadows::Raw;
use super::slow::{self, On};
use super::tape::List;

/// After so many turns (seconds) what was drawn with in them is written down ([`Drawn::lately`]). What a session draws with after the last time is not
/// made ahead in the next one: where the player stopped, a frame then waited a fifth of a second for some fifty pipelines from disk.
const LATELY: u32 = 30;
/// Default shared per-frame wait budget (ms) for in-world graphics pipelines (`LARP_PIPELINE_WAIT_MS`,
/// from Tequila / Darner by TrustNo1, GPL-3.0-or-later).
pub(super) const DEFAULT_PIPELINE_WAIT_MS: u64 = 8;

/// Parses `LARP_PIPELINE_WAIT_MS`: unset/empty defaults to [`DEFAULT_PIPELINE_WAIT_MS`],
/// `0`/`off`/`false`/`no` disables the budget (blocking up to the full wait as before).
pub(super) fn pipeline_wait_budget_of(raw: Option<&str>) -> Option<Duration> {
    let ms = match raw.map(|s| s.trim().to_ascii_lowercase()) {
        None => DEFAULT_PIPELINE_WAIT_MS,
        Some(ref s) if s.is_empty() => DEFAULT_PIPELINE_WAIT_MS,
        Some(ref s) if matches!(s.as_str(), "0" | "off" | "false" | "no") => 0,
        Some(ref s) => s.parse::<u64>().unwrap_or(DEFAULT_PIPELINE_WAIT_MS),
    };
    (ms > 0).then(|| Duration::from_millis(ms))
}

/// `LARP_PIPELINE_WAIT_MS`: per-frame wait budget in milliseconds for in-world graphics pipelines (default `8`; `0` = block as before).
/// When a mid-game graphics pipeline compile exceeds this budget, its draw is deferred until a later frame instead of stalling the frame.
pub(super) fn pipeline_wait_budget() -> Option<Duration> {
    pipeline_wait_budget_of(std::env::var("LARP_PIPELINE_WAIT_MS").ok().as_deref())
}

struct FrameBudget {
    frame: u64,
    spent: Duration,
}

impl Default for FrameBudget {
    fn default() -> Self {
        Self { frame: u64::MAX, spent: Duration::ZERO }
    }
}

/// Shared per-frame wait budget across all recording threads (modeled on Darner's `run_with_frame_budget`, GPL-3.0-or-later).
/// Fast wakes refund unused time so other draws in the same frame share the remaining budget.
struct WaitBudget {
    limit: Option<Duration>,
    state: Mutex<FrameBudget>,
    /// Draws the engine may make only once do not go by it ([`super::no_drop_once`]).
    keeps_once: bool,
}

impl WaitBudget {
    fn new(limit: Option<Duration>) -> Self {
        Self { limit, state: Mutex::new(FrameBudget::default()), keeps_once: limit.is_some() && super::no_drop_once::on() }
    }

    /// Whether a draw with this pipeline may be left out when the budget is spent.
    fn is_for(&self, of: &Pipeline) -> bool {
        !self.keeps_once || super::no_drop_once::comes_again(of)
    }

    fn limit(&self) -> Option<Duration> {
        self.limit
    }

    fn take<R>(&self, frame: u64, wait_fn: impl FnOnce(Duration) -> R) -> Option<R> {
        let limit = self.limit?;
        let left = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.frame != frame {
                state.frame = frame;
                state.spent = Duration::ZERO;
            }
            let left = limit.saturating_sub(state.spent);
            state.spent = state.spent.saturating_add(left);
            left
        };
        if left.is_zero() {
            return None;
        }
        let began = Instant::now();
        let out = wait_fn(left);
        let refund = left.saturating_sub(began.elapsed().min(left));
        if !refund.is_zero() {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.frame == frame {
                state.spent = state.spent.saturating_sub(refund);
            }
        }
        Some(out)
    }
}

/// Only in-world graphics pipelines use the bounded wait budget. Compute pipelines and
/// pre-world startup draws wait in full so one-time initialization is never dropped.
fn should_budget_wait(is_compute: bool, world_drawn: bool, has_budget: bool) -> bool {
    !is_compute && world_drawn && has_budget
}

/// `LARP_PC_RENDER_GO_ON=0`: who records a draw waits for its pipeline there and then, and comes to the next one that is missing only after that.
fn goes_on() -> bool {
    std::env::var("LARP_PC_RENDER_GO_ON").map_or(true, |v| v.trim() != "0")
}

/// Whether a compute/pixel pair is one of the night-window programs of
/// larp-more-better #437: the distance culling
/// (`CS_DistanceWindowEmissivesCulling`) or one of the five
/// detailed/distant window draws, by exact hash (their names are shared
/// with unrelated materials).
fn window_protected(compute: Option<u64>, pixel: Option<u64>) -> bool {
    compute == Some(0xa1f6_cdf8_8749_60a9)
        || matches!(
            pixel,
            Some(
                0x8174_9e9d_e9a4_8b7b
                    | 0x5661_fc67_ffee_fd94
                    | 0x2dee_c721_a63f_e8a5
                    | 0x7bde_fdfd_e461_f6e3
                    | 0xee41_ebc3_eb3f_bbdc
            )
        )
}

/// What the engine's object stands for.
pub(crate) struct Program {
    pub(super) of: Pipeline,
    /// The engine's words for it.
    words: Arc<[u8]>,
    /// As drawn as a rule, and the form that leaves out pixels of each four ([`super::engine::quad_pixels`]).
    whole: Arc<Made>,
    quad: OnceLock<Arc<Made>>,
    pub(crate) samples: u32,
    pub(crate) sample_mask: u32,
    /// Its depth bias, where the list is to set that ([`list_bias`]).
    pub(super) bias: Option<list_bias::Bias>,
}

/// The words the engine described an object with.
pub(crate) type Describe = Box<dyn Fn(usize) -> Option<Arc<[u8]>> + Send + Sync>;

type Known = (Arc<[u8]>, Option<Arc<Program>>);

pub(crate) struct Programs {
    pub(crate) pipelines: Pipelines,
    pub(crate) raw: Raw,
    describe: Describe,
    by_object: RwLock<Map<usize, Known>>,
    /// Draws wait this long for a pipeline that is not made yet; then they are left out.
    wait: Duration,
    /// Shared per-frame wait budget for in-world graphics pipelines (`LARP_PIPELINE_WAIT_MS`).
    wait_budget: WaitBudget,
    /// Lists go on without one that is not made yet, where they can ([`Self::ready`]).
    goes_on: bool,
    /// The list of what is drawn with, for the next start.
    drawn: Option<Drawn>,
    /// Who hears what nobody ever drew with ([`Self::follow`]).
    news: OnceLock<Sender<Pipeline>>,
    beside: OnceLock<Beside>,
    pub(crate) counts: Counts,
    failed: Mutex<Vec<String>>,
}

#[derive(Default)]
pub(crate) struct Counts {
    objects: AtomicU64,
    /// Objects nobody described, or whose description says something new.
    unknown: AtomicU64,
    /// Draws and dispatches left out because their pipeline was not there yet, and because there never will be one.
    pub(crate) late: AtomicU64,
    /// In-world graphics draws deferred because the frame's pipeline wait budget expired.
    pub(crate) deferred: AtomicU64,
    /// Draws that waited for longer than that budget because they may be made only once.
    kept: AtomicU64,
    /// Those of them that were left out all the same: the driver did not come back.
    lost: AtomicU64,
    pub(crate) without: AtomicU64,
    /// Draws without their quad mask, because the pipeline for that was not there yet.
    whole: AtomicU64,
    waited_us: AtomicU64,
    /// Set in lists that went on while they were made, and how long whoever plays those waited, all together.
    behind: AtomicU64,
    behind_us: AtomicU64,
    /// Asked for because they were drawn with beside one that a draw missed.
    beside: AtomicU64,
    /// Pipelines nobody drew with that were taken from disk because of what stands beside them ([`super::kin`]).
    guesses: AtomicU64,
}

impl Program {
    /// Its programs' hashes: the compute program's, the mesh or vertex program's, the pixel program's.
    pub(super) fn hashes(&self) -> [Option<u64>; 3] {
        [self.of.compute, self.of.mesh.or(self.of.vertex), self.of.pixel]
    }

    /// Its compute program's hash, where it has one.
    pub(crate) fn compute(&self) -> Option<u64> {
        self.of.compute
    }

    /// Whether this is one of the night-window programs of larp-more-better
    /// #437 (see [`window_protected`]).
    fn window_protected(&self) -> bool {
        window_protected(self.of.compute, self.of.pixel)
    }

    /// Its programs' hashes, for people.
    pub(crate) fn names(&self) -> String {
        let of = &self.of;
        let mut names: Vec<String> = Vec::new();
        for (stage, hash) in [("cs", of.compute), ("ms", of.mesh), ("vs", of.vertex), ("ps", of.pixel)] {
            names.extend(hash.map(|h| format!("{stage}={h:016x}")));
        }
        names.join(" ")
    }
}

impl Programs {
    pub(crate) fn new(pipelines: Pipelines, describe: Describe, wait: Duration) -> Programs {
        Programs {
            raw: Raw::of(&pipelines),
            pipelines,
            describe,
            by_object: RwLock::default(),
            wait,
            wait_budget: WaitBudget::new(None),
            goes_on: goes_on(),
            drawn: None,
            news: OnceLock::new(),
            beside: OnceLock::new(),
            counts: Counts::default(),
            failed: Mutex::default(),
        }
    }

    /// Sets the shared per-frame wait budget for in-world graphics pipelines (`None` blocks up to `wait` as before).
    pub(crate) fn with_wait_budget(mut self, limit: Option<Duration>) -> Programs {
        self.wait_budget = WaitBudget::new(limit);
        self
    }

    /// Writes down from now on what is drawn with.
    pub(crate) fn noted_in(self, drawn: Option<Drawn>) -> Programs {
        Programs { drawn, ..self }
    }

    /// Makes what was drawn with in earlier runs, the first of `before` first, and leaves room for what is new. (Behind what a draw waits for.)
    /// `there`: so many were asked for this way already. Returned: how many are now.
    pub(crate) fn ahead(&self, before: &[Wanted], there: usize) -> usize {
        let room = (self.pipelines.most() * 3 / 4).saturating_sub(there);
        before.iter().take(room).for_each(|(of, quad)| drop(self.pipelines.prepare(of, *quad)));
        there + before.len().min(room)
    }

    /// What was drawn with in earlier runs, side by side: a draw that misses one of them has those beside it made too.
    pub(crate) fn were_beside<'a>(&self, all: impl Iterator<Item = &'a Wanted>) {
        let _ = self.beside.set(Beside::new(all, &self.pipelines));
    }

    /// Has the driver compile what is in this PC's own list ([`super::met`]) and not kept yet: some pipelines more after each run. How many that were.
    pub(crate) fn keep(&self, list: &Path) -> usize {
        let all = created::pipelines(list).unwrap_or_default();
        all.iter().filter(|of| self.pipelines.keep(of, false) == Ok(true)).count()
    }

    /// A turn of the pipelines is over ([`Pipelines::turn`]). Now and then it is written down what was drawn with lately.
    ///
    /// # Safety
    /// As there.
    pub(crate) unsafe fn turn(&self, through: &dyn Fn(Instant) -> bool) {
        // SAFETY: the caller's.
        let now = unsafe { self.pipelines.turn(through) };
        if now.is_multiple_of(LATELY)
            && let Some(d) = &self.drawn
        {
            d.lately(&self.pipelines.wanted_since(now - LATELY));
        }
    }

    fn note(&self, of: &Pipeline, quad: bool, words: &[u8]) {
        if let Some(d) = &self.drawn
            && d.note(of, quad, words)
            && !quad
            && super::frames::world_drawn()
            && let Some(news) = self.news.get()
        {
            let _ = news.send(of.clone());
        }
    }

    /// Has made what is likely now, whenever play draws with something nobody drew with before ([`super::kin`]). For a thread of its own; `kin` takes its
    /// time.
    pub(super) fn follow(&self, kin: impl FnOnce() -> super::kin::Listed) {
        let (tell, hears) = channel();
        let mut kin = kin();
        if self.news.set(tell).is_err() {
            return;
        }
        for of in hears {
            for likely in kin.met(&of) {
                if self.counts.guesses.load(Relaxed) < super::kin::MOST && self.guess(&likely) {
                    self.counts.guesses.fetch_add(1, Relaxed);
                }
            }
        }
    }

    /// Takes a pipeline from disk that is only likely to be drawn with. (Compiling one takes a hundred times as long: that waits until somebody draws with
    /// it.) Whether it did: not without memory to spare.
    fn guess(&self, of: &Pipeline) -> bool {
        let kept = !super::card::short() && !super::card::governor::tight() && self.pipelines.missing(of, false).is_ok_and(|(m, _)| matches!(m, Missing::Nothing));
        if kept {
            drop(self.pipelines.prepare(of, false));
        }
        kept
    }

    /// What an API object of the engine's draws with. `None`: nobody knows it.
    pub(crate) fn of(&self, object: usize) -> Option<Arc<Program>> {
        let words = (self.describe)(object)?;
        if let Some((w, p)) = self.by_object.read().unwrap_or_else(|e| e.into_inner()).get(&object)
            && Arc::ptr_eq(w, &words)
        {
            return p.clone();
        }
        let program = match created::pipeline(&words) {
            Ok(of) => {
                let whole = self.pipelines.get(&of, false);
                self.note(&of, false, &words);
                let (samples, sample_mask) = of.graphics.as_ref().map_or((1, 1), |g| (g.samples.Count.max(1), g.sample_mask));
                self.counts.objects.fetch_add(1, Relaxed);
                let bias = of.graphics.as_ref().and_then(list_bias::of);
                Some(Arc::new(Program { of, words: words.clone(), whole, quad: OnceLock::new(), samples, sample_mask, bias }))
            }
            Err(why) => {
                self.counts.unknown.fetch_add(1, Relaxed);
                self.say(&format!("a pipeline's description: {why}"));
                None
            }
        };
        self.by_object.write().unwrap_or_else(|e| e.into_inner()).insert(object, (words, program.clone()));
        program
    }

    /// The pipeline to draw with now. `None`: not yet, or never (counted).
    ///
    /// The night-window programs (larp-more-better #437) are waited for
    /// without the bound below: the culling dispatch writes the indirect
    /// window draws' counts, and a skipped one leaves them another frame's,
    /// so the distant windows flicker. Their pixel programs share names
    /// with unrelated surface materials, so they are named by hash here
    /// (the exact Series X programs of `emit::window_rooms` in
    /// `larp-shader`, plus its culling compute program). A protected
    /// pipeline that fails to make is still left out at once (above).
    ///
    /// `goes_on`: whether the list can go on without it, if it is not there. Then it is asked for, what comes behind it is asked for as soon as the
    /// recorder comes to that, and its state may be missing in what is returned: [`Self::set`] sees to it.
    pub(crate) fn ready<'a>(&self, p: &'a Program, quad: bool, goes_on: impl FnOnce() -> bool) -> Option<&'a Arc<Made>> {
        self.ready_at(p, quad, goes_on, super::frames::now(), super::frames::world_drawn())
    }

    fn ready_at<'a>(&self, p: &'a Program, quad: bool, goes_on: impl FnOnce() -> bool, frame: u64, world_drawn: bool) -> Option<&'a Arc<Made>> {
        let with_mask = || {
            self.note(&p.of, true, &p.words);
            self.pipelines.get(&p.of, true)
        };
        let made = if quad { p.quad.get_or_init(with_mask) } else { &p.whole };
        if self.pipelines.want(made) {
            return Some(made);
        }
        if let Some(why) = made.failed() {
            self.counts.without.fetch_add(1, Relaxed);
            self.say(why);
            return None;
        }
        // (It may only have been asked for ahead of its time, or its state went because nobody wanted it for long: now it is wanted.)
        let _ = self.pipelines.get(&p.of, quad);
        // Something begins to fade: until its form for that is there it is drawn whole, for a few frames, and nobody waits.
        if quad && self.pipelines.want(&p.whole) {
            self.counts.whole.fetch_add(1, Relaxed);
            return Some(&p.whole);
        }
        let began = Instant::now();
        // The draws behind this one miss what was drawn with beside it, as a rule, and would wait for one after the other.
        if let Some(beside) = self.beside.get() {
            self.counts.beside.fetch_add(beside.ask(made, &self.pipelines), Relaxed);
        }
        let protected = p.window_protected();
        let in_world = should_budget_wait(made.is_compute() || protected, world_drawn, self.wait_budget.limit().is_some());
        let budgeted = in_world && self.wait_budget.is_for(&p.of);
        if !budgeted && !self.wait.is_zero() && self.goes_on && goes_on() {
            return Some(made);
        }
        let there = if protected {
            // Waited for outright (its maker always finishes, failed or not).
            made.wait_until_over();
            made.state().is_some()
        } else if self.wait.is_zero() {
            false
        } else if budgeted {
            self.wait_budget.take(frame, |left| made.wait(left.min(self.wait)).is_some()).unwrap_or(false)
        } else if self.wait_budget.keeps_once {
            made.wait_once(self.wait)
        } else {
            made.wait(self.wait).is_some()
        };
        self.counts.waited_us.fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        slow::spent(On::Programs, began.elapsed());
        if in_world && !budgeted {
            self.kept_waiting(p, frame, began.elapsed(), there);
        }
        if !there {
            if let Some(why) = made.failed() {
                self.say(why);
            } else if budgeted {
                let n = self.counts.deferred.fetch_add(1, Relaxed);
                if n < 16 {
                    tracing::info!(
                        frame,
                        deferred = n + 1,
                        budget_ms = self.wait_budget.limit().map_or(0, |d| d.as_millis() as u64),
                        programs = %p.names(),
                        "PC renderer: deferred graphics draw while pipeline compiles on worker"
                    );
                }
            }
            self.counts.late.fetch_add(1, Relaxed);
        }
        there.then_some(made)
    }

    /// A draw that may be made only once waited for so long, which one that comes again would not have.
    #[cold]
    fn kept_waiting(&self, p: &Program, frame: u64, waited: Duration, there: bool) {
        if self.wait_budget.limit().is_none_or(|limit| waited <= limit) {
            return;
        }
        let n = self.counts.kept.fetch_add(1, Relaxed);
        if n < 16 {
            tracing::info!(
                frame,
                kept = n + 1,
                waited_ms = waited.as_millis() as u64,
                there,
                programs = %p.names(),
                "PC renderer: a draw that may be made only once waited for its pipeline"
            );
        }
        if !there && self.wait_budget.keeps_once && self.counts.lost.fetch_add(1, Relaxed) < 16 {
            tracing::warn!(
                frame,
                waited_ms = waited.as_millis() as u64,
                programs = %p.names(),
                "PC renderer: a draw that may be made only once is left out: its pipeline did not come"
            );
        }
    }

    /// Sets what [`Self::ready`] returned. `false`: there is no state of it, and the list cannot go on without.
    ///
    /// # Safety
    /// The programs stay until the card is through with the list.
    pub(crate) unsafe fn set(&self, made: &Made, list: &List) -> bool {
        if made.set(*list) {
            return true;
        }
        if !list.is_taped() {
            return false;
        }
        self.counts.behind.fetch_add(1, Relaxed);
        let counts = std::ptr::from_ref(&self.counts);
        // SAFETY: the caller's; a pipeline stays as long as they do.
        unsafe {
            made.set_when_there(list, move |waited, there| {
                (*counts).behind_us.fetch_add(waited.as_micros() as u64, Relaxed);
                slow::spent(On::Players, waited);
                if !there {
                    (*counts).without.fetch_add(1, Relaxed);
                }
            });
        }
        true
    }

    /// Waits for an object's form with the quad mask: a test looks at the first picture, not at one a few frames later.
    #[cfg(test)]
    pub(crate) fn masked_is_there(&self, object: usize) -> bool {
        self.of(object).is_some_and(|p| p.quad.get_or_init(|| self.pipelines.get(&p.of, true)).wait(self.wait).is_some())
    }

    /// Waits for an object's pipeline: without it a dispatch does nothing, and a test would take that for an answer of the card's.
    #[cfg(test)]
    pub(crate) fn is_there(&self, object: usize) -> Result<(), String> {
        let p = self.of(object).ok_or("an object nobody knows")?;
        let there = p.whole.wait(self.wait).is_some();
        there.then_some(()).ok_or_else(|| p.whole.failed().unwrap_or("no pipeline in time").into())
    }

    fn say(&self, why: &str) {
        let mut f = self.failed.lock().unwrap_or_else(|e| e.into_inner());
        if f.len() < 40 && !f.iter().any(|w| w == why) {
            tracing::warn!(why, "PC renderer: a pipeline that will not draw");
            f.push(why.to_owned());
        }
    }

    pub(crate) fn waiting(&self) -> u64 {
        self.pipelines.stats().waiting
    }

    pub(crate) fn line(&self) -> String {
        let (c, s) = (&self.counts, self.pipelines.stats());
        let n = |v: &AtomicU64| v.load(Relaxed);
        format!(
            "pipelines: {} objects of the engine's ({} not understood), {} made in {:.0} ms of threads (longest {:.0} ms), {} of them from disk in {:.0} ms, {} gone again ({} \
             may stay), {} waiting, {} failed; \
             {} by helpers while the picture stood still (up to {} at a time, and {} times without memory for another, with {} MiB free the last time); \
             {} draws left out until theirs is there ({} deferred by wait budget), {} for good, {} whole meanwhile; waited {} ms; {} waited past the budget (may be drawn only once), {} of them in vain, lists went on {} times and their players waited {} ms, \
             and {} were made with one that was missed; {} guessed from what is beside them; {} root signatures; {}; {} drawn with so far, in all runs; {}; {}; {}",
            n(&c.objects),
            n(&c.unknown),
            s.made,
            s.milliseconds,
            s.longest_milliseconds,
            s.from_disk,
            s.from_disk_milliseconds,
            s.gone,
            self.pipelines.most(),
            s.waiting,
            s.failed,
            s.helped,
            s.most_helpers,
            s.no_room,
            s.free_then,
            n(&c.late),
            n(&c.deferred),
            n(&c.without),
            n(&c.whole),
            n(&c.waited_us) / 1000,
            n(&c.kept),
            n(&c.lost),
            n(&c.behind),
            n(&c.behind_us) / 1000,
            n(&c.beside),
            n(&c.guesses),
            s.signatures,
            self.pipelines.kept(),
            self.drawn.as_ref().map_or(0, Drawn::len),
            self.pipelines.shortage(),
            self.raw.line(),
            super::meshtrim::line(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The night-window programs (larp-more-better #437) and no neighbours.
    #[test]
    fn the_window_programs_are_protected_by_hash() {
        assert!(window_protected(Some(0xa1f6_cdf8_8749_60a9), None));
        for hash in [0x8174_9e9d_e9a4_8b7b, 0x5661_fc67_ffee_fd94, 0x2dee_c721_a63f_e8a5, 0x7bde_fdfd_e461_f6e3, 0xee41_ebc3_eb3f_bbdc] {
            assert!(window_protected(None, Some(hash)), "{hash:016x}");
        }
        assert!(!window_protected(None, Some(0xee41_ebc3_eb3f_bbdd)));
        assert!(!window_protected(Some(0xa1f6_cdf8_8749_60a8), None));
        assert!(!window_protected(None, None));
    }

    #[test]
    fn pipeline_wait_budget_parses_defaults_zero_and_numbers() {
        let default = Some(Duration::from_millis(DEFAULT_PIPELINE_WAIT_MS));
        assert_eq!(pipeline_wait_budget_of(None), default);
        assert_eq!(pipeline_wait_budget_of(Some("")), default);
        assert_eq!(pipeline_wait_budget_of(Some("   ")), default);
        assert_eq!(pipeline_wait_budget_of(Some("invalid")), default);
        for off in ["0", " 0 ", "off", "OFF", "false", "no"] {
            assert_eq!(pipeline_wait_budget_of(Some(off)), None, "{off:?}");
        }
        assert_eq!(pipeline_wait_budget_of(Some("12")), Some(Duration::from_millis(12)));
        assert_eq!(pipeline_wait_budget_of(Some(" 4 ")), Some(Duration::from_millis(4)));
    }

    #[test]
    fn should_budget_wait_protects_compute_and_pre_world_draws() {
        assert!(should_budget_wait(false, true, true));
        assert!(!should_budget_wait(true, true, true), "compute pipelines must never be deferred");
        assert!(!should_budget_wait(false, false, true), "pre-world startup draws must wait in full");
        assert!(!should_budget_wait(false, true, false), "LARP_PIPELINE_WAIT_MS=0 disables the budget");
    }

    #[test]
    fn wait_budget_shares_per_frame_refunds_unused_and_resets_next_frame() {
        let budget = WaitBudget::new(Some(Duration::from_millis(20)));
        let mut seen = Vec::new();
        // Frame 0 (must not collide with initial sentinel u64::MAX).
        let first = budget.take(0, |left| {
            seen.push(left);
            "fast"
        });
        assert_eq!(first, Some("fast"));
        assert_eq!(seen[0], Duration::from_millis(20));
        // Fast return refunded nearly all budget, so the next wait in the same frame still runs.
        let second = budget.take(0, |left| {
            seen.push(left);
            std::thread::sleep(left);
            "spent"
        });
        assert_eq!(second, Some("spent"));
        assert!(seen[1] > Duration::from_millis(10));
        // Budget is now exhausted for frame 0: returns None immediately.
        assert_eq!(budget.take(0, |_| panic!("must not wait with exhausted budget")), None);
        // Next frame resets the budget cleanly.
        let next = budget.take(1, |left| left);
        assert_eq!(next, Some(Duration::from_millis(20)));
    }

    #[test]
    fn ready_at_defers_in_world_graphics_when_budget_is_spent() {
        use super::super::bindings::tests::{Data, VERTEX};
        use super::super::no_drop_once::tests::{MATERIAL, words as described};
        use super::super::pack::tests::pack;
        use super::super::pipelines::tests::compiled;

        let Some(gpu) = super::super::testgpu::Gpu::get() else { return };
        let Some(code) = compiled("vs_6_0", "float4 main() : SV_Position { return float4(0,0,0,1); }") else { return };
        let pack = pack("wait-budget-defer", &[(99, 1, 0, Data::of(VERTEX).written(), code)]);
        // Zero worker threads: pipeline stays uncompiled.
        let pipelines = Pipelines::new(&gpu.device, Arc::new(pack), 0).unwrap();
        let of = Pipeline { pixel: None, ..created::pipeline(&described([99, 0], MATERIAL, 20, true, true)).unwrap() };
        let words: Arc<[u8]> = vec![0u8; 4].into();
        let whole = pipelines.get(&of, false);
        assert_eq!(whole.failed(), None);
        let program = Program { of, words, whole: whole.clone(), quad: OnceLock::new(), samples: 1, sample_mask: 1, bias: None };
        let programs = Programs::new(pipelines, Box::new(|_| None), Duration::from_secs(10)).with_wait_budget(Some(Duration::from_millis(5)));
        let began = Instant::now();
        // In-world graphics draw defers cleanly after ~5 ms instead of blocking for 10 s.
        assert!(programs.ready_at(&program, false, || true, 10, true).is_none());
        assert!(began.elapsed() < Duration::from_secs(2));
        // Same frame hits exhausted budget immediately (0 ms).
        let instant = Instant::now();
        assert!(programs.ready_at(&program, false, || true, 10, true).is_none());
        assert!(instant.elapsed() < Duration::from_millis(50));
        assert_eq!(programs.counts.deferred.load(Relaxed), 2);
        assert_eq!(programs.counts.late.load(Relaxed), 2);
        let _ = whole;
    }

    #[test]
    fn without_a_budget_nothing_is_told_apart() {
        let budget = WaitBudget::new(None);
        assert!(!budget.keeps_once && budget.is_for(&Pipeline::compute(1)));
        let default = WaitBudget::new(Some(Duration::from_millis(DEFAULT_PIPELINE_WAIT_MS)));
        assert_eq!(default.keeps_once, super::super::no_drop_once::on());
    }
}
