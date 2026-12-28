// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! The contexts for the compute queues, which the recording threads share.
//!
//! The engine computes some passes beside its drawing, on the card's compute queues ([`super::beside`]). Whoever records one needs a second context for
//! it, and every context has one of twelve places in the record the engine keeps of each texture's state, in some five hundred instructions. Its own
//! five recording threads have two contexts each, which makes eleven with the render thread's. With eight threads there are three places left, so until
//! now such a pass went into the drawing's list there.
//!
//! But few jobs have such a pass, and a job is whole: what it computes is in a list of its own when it ends, whoever records the next. So those threads
//! have three such contexts between them ([`contexts_for`]), and a job that needs one has it as long as it is recorded.
//!
//! Which ones need one is found out ([`Use`]): a kind of job has one until it was recorded [`TRIES`] times without a use for it, and always once it had
//! one. Should another turn out to need one after all, it gets it then and there ([`late`]): before the engine's question whether a pass is computed
//! beside the drawing is answered ([`asks`]), or, where a pass knows that without asking, when it begins ([`LAST_PLACES`]).
//!
//! The first job of a frame that is not done must never wait for later ones, for those may wait for it ([`super::order`]). So the contexts go out in the
//! order in which the jobs were taken ([`Pool::lines_up`]), and whoever has one out of that order leaves the last for those in it ([`Pool::spares`]).
//! A thread stands in some jobs until the engine knows what is seen of them, before it comes for its context. Until then one stays there for it, and
//! those behind it have the others ([`Pool::wait`]).
//!
//! **Every job has its turn on the compute queue, also one that has nothing for it.** The engine numbers the jobs of a frame and hands their lists to that
//! queue strictly by these numbers: whoever ends its list there also hands on the turn, and as long as the next number is missing, everything behind it
//! stays where it is. The engine never notices, for its threads have a context for every job and end it, empty or not. A job of ours without one has to say
//! that itself ([`passes`]). Otherwise the drawing waits on the card for what is computed beside it, for good, from the first such job on.
//!
//! It is of use with more than five recording threads only; with five every thread has its own. At a noon street, by turns in one start, a frame took
//! 20.6 ms in place of 21.3 in 2560x1440 with DLSS at Quality, 36.5 in place of 38.1 drawn at full size, and 34.3 in place of 35.8 with path tracing.
//!
//! `LARP_PC_BESIDE_SHARED=0` turns it off: with more than five threads all of it is in the drawing's lists then.
use std::cell::Cell;
use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::render::engine::{COMPUTE_BLOCK, block};
use crate::title::{get, put};

/// So many contexts have a place in a texture's record.
const PLACES: usize = 12;
/// The engine numbers its kinds of jobs; there are fewer than so many.
const KINDS: usize = 256;
/// So often a kind of job is recorded with a context before it is believed that it does not need one.
const TRIES: u32 = 16;
/// What stands for a kind that does.
const NEEDS: u32 = u32::MAX;
/// How long a job that turned out to need a context waits for one. (Nobody promises it that those who have them do not wait for it.) A kind of job does
/// so once: from then on it lines up.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long one that lined up does, and whoever begins work in a context that should be there. It is far longer than any frame, and only for the case that
/// something else than a job keeps the contexts: the job is recorded without one then, before the engine's watchdog ends the game.
///
/// It begins anew as long as draws wait for the driver ([`super::watchdog`]), for whoever has a context keeps it meanwhile. In a first start on six
/// cores at slow clocks a frame waited two minutes for its pipelines; the jobs behind gave up after two seconds, and the engine does not survive that.
const ENOUGH: Duration = Duration::from_secs(10);

/// `mov cl, [the switch]` follows this call, which makes a recording thread's second context.
const MAKES: (usize, [u8; 5]) = (0x43C_39A3, [0xE8, 0x38, 0x50, 0x55, 0x01]);
const MAKES_TO: usize = 0x591_89E0;
/// `jne`, which goes on with the thread that has one; without, the thread is not begun and those after it neither. A jump from now on.
const GOES_ON: (usize, [u8; 2], [u8; 2]) = (0x43C_3930, [0x75, 0x09], [0xEB, 0x09]);
/// The call of what a recording thread does with a job: `(job, graphics context, compute context or null)`.
const RECORDS: (usize, [u8; 5]) = (0x43C_430F, [0xE8, 0x5C, 0, 0, 0]);
const RECORDS_TO: usize = 0x43C_4370;
/// `(bit) -> bool`: whether the pass of this bit is computed beside the drawing. All who ask end up here.
const ASKS: (usize, &[u8]) = (0x522_DDA0, &[0x56, 0x48, 0x83, 0xEC, 0x20]);
/// The switch for all of it, which the engine turned on when it began.
const SWITCH: usize = 0xA94_3959;

/// In a job, the kind's number. The name for the marks behind it, and in that the job's number in the frame, counted from nought.
const KIND_AT: usize = 8;
const NAME_AT: usize = 0x28;
const NUMBER_AT: usize = 0x2C;
/// Where a thread's block of data has the job's compute context.
const CONTEXT_AT: usize = 0x1108;
/// In a context: what it calls before a draw or dispatch, and with what.
const CALLS_AT: usize = 0x122C0;

/// What the engine does with a compute context when a job begins: this thread's state of it is unknown, and so is that of all (`-1`); it has a function
/// to call before a dispatch, if one was put down; and it begins with the job's name. And what ends its list.
const UNKNOWN: usize = 0x4FA_9340;
const UNKNOWN_ALL: usize = 0x4FA_8650;
const CALLS: usize = 0x9C3_B790;
const BEGINS: usize = 0x4E8_9C50;
const ENDS: usize = 0x4FB_3AB0;

/// Where the engine has its compute queue. `(queue, number) -> slot`: the job's place in the queue's ring of 64, which waits until that one is free. And
/// `(queue, number, which list allocators or 0xFF)`: hands out what the job of that number and those after it have ready, up to the first that is not done.
const QUEUE: usize = 0x75E_7088;
const SLOT: usize = 0x537_8C70;
const HANDS_ON: usize = 0x4FD_FD70;
/// The first eight bytes of a slot: the job's number; how far it is; which allocators the one before it left (`0xFF`: none); who waits for the slot. The
/// lists are in the eight behind them, null if there are none. Nought is neither done nor its turn; the first bit alone says it is its turn.
const STATE_BITS: u32 = 32;
const LEFT_BITS: u32 = 40;
const DONE: u64 = 3 << STATE_BITS;

/// The engine's functions that begin work in a compute context, and ours in front of them. The passes that do not ask come to one of them first.
type Begins = extern "system" fn(usize, usize, usize, usize) -> usize;
const LAST_PLACES: [(usize, &[u8], Begins); 3] = [
    (0x520_7E20, &[0x56, 0x57, 0x48, 0x81, 0xEC, 0x88, 0, 0, 0], starts),
    (0x53D_5DB0, &[0x56, 0x57, 0x48, 0x81, 0xEC, 0x88, 0, 0, 0], starts_other),
    (0x4E6_B090, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20], helper_of),
];

/// How many compute contexts there is room for beside the render thread's context and those of `threads` recording threads. (A single one cannot be
/// shared: it would always be the last.)
fn contexts_for(threads: usize) -> usize {
    match PLACES.saturating_sub(1 + threads).min(threads) {
        1 => 0,
        n => n,
    }
}

/// What is known of a kind of job.
#[derive(Default)]
struct Use {
    /// How often it was recorded without a use for a context, or [`NEEDS`].
    without: AtomicU32,
    /// Since the last line in the log: how often it was, how often it asked for one, and how often there was a list in it at its end.
    recorded: AtomicU32,
    asked: AtomicU32,
    listed: AtomicU32,
}

impl Use {
    fn needs(&self) -> bool {
        let n = self.without.load(Relaxed);
        n == NEEDS || n < TRIES
    }

    fn learns(&self, asked: bool, listed: bool) {
        self.recorded.fetch_add(1, Relaxed);
        self.asked.fetch_add(asked.into(), Relaxed);
        self.listed.fetch_add(listed.into(), Relaxed);
        if asked || listed {
            self.without.store(NEEDS, Relaxed);
        } else {
            // (Another thread's reading may come first: then this one is left out.)
            let n = self.without.load(Relaxed);
            if n < TRIES {
                let _ = self.without.compare_exchange(n, n + 1, Relaxed, Relaxed);
            }
        }
    }
}

struct Free {
    contexts: Vec<usize>,
    /// Who lined up and has none yet, in order, and the next one's number.
    line: Vec<u64>,
    next: u64,
}

struct Pool {
    free: Mutex<Free>,
    came: Condvar,
    /// How many there are, and how many are left when all who lined up have one (below nought: so many wait).
    made: AtomicUsize,
    left: AtomicIsize,
    kinds: [Use; KINDS],
    /// Since the last line in the log: how long jobs waited for a context, all together and the longest (microseconds); and how many got one late, and
    /// how many of those none.
    waited: AtomicU64,
    longest: AtomicU64,
    late: AtomicU32,
    refused: AtomicU32,
}

impl Pool {
    const fn new() -> Pool {
        Pool {
            free: Mutex::new(Free { contexts: Vec::new(), line: Vec::new(), next: 0 }),
            came: Condvar::new(),
            made: AtomicUsize::new(0),
            left: AtomicIsize::new(0),
            kinds: [const { Use { without: AtomicU32::new(0), recorded: AtomicU32::new(0), asked: AtomicU32::new(0), listed: AtomicU32::new(0) } }; KINDS],
            waited: AtomicU64::new(0),
            longest: AtomicU64::new(0),
            late: AtomicU32::new(0),
            refused: AtomicU32::new(0),
        }
    }

    fn free(&self) -> MutexGuard<'_, Free> {
        self.free.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn has(&self, context: usize) {
        self.free().contexts.push(context);
        self.made.fetch_add(1, Relaxed);
        self.left.fetch_add(1, Relaxed);
    }

    fn needs(&self, kind: usize) -> bool {
        self.made.load(Relaxed) != 0 && self.kinds.get(kind).is_some_and(Use::needs)
    }

    /// A job that needs a context was taken: its number in the line. (Whoever takes one has the ring of the jobs locked, so the numbers go up with them.)
    /// None if it is taken ahead of its turn and no context can be spared for that.
    fn lines_up(&self, ahead: bool) -> Option<u64> {
        if !ahead {
            self.left.fetch_sub(1, Relaxed);
        } else if !self.spares() {
            return None;
        }
        let mut free = self.free();
        let number = free.next;
        free.next += 1;
        free.line.push(number);
        Some(number)
    }

    /// Puts one aside for a job out of the order, unless it is the last: an earlier job may need that, and this one may have to wait for the earlier.
    fn spares(&self) -> bool {
        let mut left = self.left.load(Relaxed);
        while left > 1 {
            match self.left.compare_exchange_weak(left, left - 1, Relaxed, Relaxed) {
                Ok(_) => return true,
                Err(now) => left = now,
            }
        }
        false
    }

    /// Waits as long as `not_yet` says so, and whether that was in vain: for `patience`, and if that is [`ENOUGH`], for so long after the last draw that
    /// waited for the driver.
    fn until(&self, patience: Duration, mut not_yet: impl FnMut(&mut Free) -> bool) -> (MutexGuard<'_, Free>, bool) {
        let (mut free, mut before) = (self.free(), super::watchdog::told());
        loop {
            let (again, gone) = self.came.wait_timeout_while(free, patience, &mut not_yet).unwrap_or_else(PoisonError::into_inner);
            let now = super::watchdog::told();
            if !gone.timed_out() || patience < ENOUGH || now == before {
                return (again, gone.timed_out());
            }
            (free, before) = (again, now);
        }
    }

    /// The context for a job that lined up, as soon as there is one more than others before it still have to get; and how long that took (microseconds).
    /// None if there was none for so long.
    fn wait(&self, number: u64, patience: Duration) -> (Option<usize>, u32) {
        let began = Instant::now();
        let place = |free: &Free| free.line.iter().position(|&n| n == number);
        let too_few = |free: &mut Free| place(free).is_some_and(|before| free.contexts.len() <= before);
        let (mut free, in_vain) = self.until(patience, too_few);
        let context = if in_vain { None } else { free.contexts.pop() };
        if let Some(at) = place(&free) {
            free.line.remove(at);
        }
        if context.is_none() {
            tracing::warn!("the engine: no context for its compute queues for {:?}: {} there, {} before others; a job is recorded without", began.elapsed(), free.contexts.len(), free.line.len());
            self.left.fetch_add(1, Relaxed);
            self.refused.fetch_add(1, Relaxed);
        }
        drop(free);
        if context.is_none() {
            // (Those behind it are one place further.)
            self.came.notify_all();
        }
        (context, self.stood(began))
    }

    /// One for a job that did not line up.
    fn at_once(&self, patience: Duration) -> Option<usize> {
        let began = Instant::now();
        let (mut free, in_vain) = self.until(patience, |_| !self.spares());
        // (One that was put aside is there: `left` goes up with the context that came back.)
        let context = match in_vain {
            false => free.contexts.pop(),
            // Whoever cannot do without takes the last one, too: those who have the others may wait for this very job.
            true if patience >= ENOUGH => free.contexts.pop().inspect(|_| _ = self.left.fetch_sub(1, Relaxed)),
            true => None,
        };
        drop(free);
        self.stood(began);
        let which = if context.is_some() { &self.late } else { &self.refused };
        which.fetch_add(1, Relaxed);
        context
    }

    fn gives_back(&self, context: usize) {
        let mut free = self.free();
        free.contexts.push(context);
        // (Before the lock goes: who looks at the number and then sleeps would miss the call otherwise.)
        self.left.fetch_add(1, Relaxed);
        drop(free);
        self.came.notify_all();
    }

    fn stood(&self, since: Instant) -> u32 {
        let us = since.elapsed().as_micros() as u64;
        self.waited.fetch_add(us, Relaxed);
        self.longest.fetch_max(us, Relaxed);
        us.min(u32::MAX.into()) as u32
    }

    fn line(&self, name: impl Fn(usize) -> String) -> Option<String> {
        let (mut jobs, mut with, mut kinds) = (0, 0, Vec::new());
        for (n, k) in self.kinds.iter().enumerate() {
            let [recorded, asked, listed] = [&k.recorded, &k.asked, &k.listed].map(|c| c.swap(0, Relaxed));
            jobs += recorded;
            if k.needs() && recorded != 0 {
                with += recorded;
                kinds.push((recorded, format!("{} {recorded}/{asked}/{listed}", name(n))));
            }
        }
        if jobs == 0 {
            return None;
        }
        kinds.sort_by_key(|k| std::cmp::Reverse(k.0));
        let ms = |us: &AtomicU64| us.swap(0, Relaxed) as f64 / 1000.0;
        Some(format!(
            "computed beside the drawing: {} contexts for all recording threads; {with} of {jobs} jobs had one (and asked for it, and used it: {}); they waited {:.1} ms, the longest {:.2} ms; \
             {} got one late, {} none",
            self.made.load(Relaxed),
            kinds.into_iter().map(|k| k.1).collect::<Vec<_>>().join(", "),
            ms(&self.waited),
            ms(&self.longest),
            self.late.swap(0, Relaxed),
            self.refused.swap(0, Relaxed),
        ))
    }
}

static POOL: Pool = Pool::new();
/// Where the program is, once all of it is in place; and how many contexts there may be.
static BASE: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);
/// How often the engine wanted to make one.
static WANTED: AtomicUsize = AtomicUsize::new(0);
static ASKED: AtomicUsize = AtomicUsize::new(0);
static STARTS: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
static NAMES: OnceLock<&'static [(u32, &'static str)]> = OnceLock::new();

/// The job a recording thread is in.
#[derive(Clone, Copy)]
struct Job {
    at: usize,
    kind: usize,
    /// Its context, if it has one, and whether it got that when it had begun: then its list is ours to end, and whether it has.
    context: usize,
    late: bool,
    ended: bool,
    /// It asked for one. And there was none to be had.
    asked: bool,
    refused: bool,
    /// How long it waited for its context before it began, in microseconds.
    stood: u32,
}

thread_local! {
    /// The number in the line of the job this thread took; none if that does not need a context. (`None`: nobody said that it took one.)
    static NUMBER: Cell<Option<Option<u64>>> = const { Cell::new(None) };
    static JOB: Cell<Option<Job>> = const { Cell::new(None) };
}

fn base() -> usize {
    BASE.load(Acquire)
}

/// A function of the engine's.
fn function(rva: usize) -> usize {
    base() + rva
}

/// Whether a job of this kind would have to wait for a context now.
pub(super) fn waits(kind: usize) -> bool {
    POOL.needs(kind) && POOL.left.load(Relaxed) <= 0
}

/// The calling thread, which has the ring locked, takes a job of this kind out of it, ahead of its turn or not. Whether it may: not ahead if there is no
/// context to spare for it.
pub(super) fn takes(kind: usize, ahead: bool) -> bool {
    let number = POOL.needs(kind).then(|| POOL.lines_up(ahead));
    if number == Some(None) {
        return false;
    }
    NUMBER.set(Some(number.flatten()));
    true
}

/// How long the calling thread's job waited for a context before it began, in microseconds.
pub(super) fn stood() -> u32 {
    JOB.get().map_or(0, |j| j.stood)
}

/// How the contexts were used since the last time, for the log.
pub(crate) fn line() -> Option<String> {
    POOL.line(|kind| {
        let names = NAMES.get().copied().unwrap_or_default();
        names.iter().find(|(id, _)| *id as usize == kind).map_or_else(|| format!("job {kind}"), |(_, name)| name.to_string())
    })
}

/// In place of the engine's call that makes a recording thread's compute context: null for all but the first few.
extern "system" fn makes(what: usize) -> usize {
    let n = WANTED.fetch_add(1, Relaxed);
    if n >= MOST.load(Relaxed) {
        return 0;
    }
    // SAFETY: the function the call was to, with its argument.
    let context = unsafe { std::mem::transmute::<usize, extern "system" fn(usize) -> usize>(function(MAKES_TO))(what) };
    if context != 0 {
        POOL.has(context);
    } else if POOL.made.load(Relaxed) == 0 {
        tracing::warn!("the engine: no context for its compute queues: nothing is computed beside the drawing");
        // SAFETY: the engine's switch, a byte.
        unsafe { put(function(SWITCH), 0u8) };
    }
    context
}

/// The job of this slot has nothing for the compute queue. If its turn has come, nobody else will hand that on: then with these allocators.
fn passes(slot: &AtomicU64) -> Option<u8> {
    let mut is = slot.load(Acquire);
    while (is >> STATE_BITS) as u8 == 0 {
        // (The lists' half stays as it is: only the job itself changes that before it is done.)
        match slot.compare_exchange_weak(is, is | DONE, AcqRel, Acquire) {
            Ok(_) => return None,
            Err(now) => is = now,
        }
    }
    Some((is >> LEFT_BITS) as u8)
}

/// In place of a recording thread's call for a job.
extern "system" fn records(job: usize, graphics: usize, own: usize) {
    // SAFETY: the function the call was to, with its arguments, or another context of the same sort, which this thread has alone.
    let engines = |context: usize| unsafe {
        std::mem::transmute::<usize, extern "system" fn(usize, usize, usize)>(function(RECORDS_TO))(job, graphics, context);
    };
    if POOL.made.load(Relaxed) == 0 {
        return engines(own);
    }
    // SAFETY: a job of the engine's, which has its kind's number there.
    let kind = unsafe { get::<u32>(job + KIND_AT) } as usize;
    let number = NUMBER.take().unwrap_or_else(|| POOL.needs(kind).then(|| POOL.lines_up(false)).flatten());
    let (context, stood) = number.map_or((Some(0), 0), |n| POOL.wait(n, ENOUGH));
    let (context, refused) = (context.unwrap_or(0), context.is_none());
    JOB.set(Some(Job { at: job, kind, context, late: false, ended: false, asked: false, refused, stood }));
    engines(context);
    ends();
    let Some(done) = JOB.take() else { return };
    if done.context != 0 {
        // SAFETY: this thread's own field, which the engine sets for each job; a field of the context's, which the engine clears for those it gave out.
        unsafe {
            put(super::thread_block() + CONTEXT_AT, 0usize);
            if done.late {
                put(done.context + CALLS_AT, [0u64; 2]);
            }
        }
        POOL.gives_back(done.context);
    }
}

/// What the calling thread records of its job is all recorded: the engine is about to end its lists.
pub(super) fn ends() {
    let Some(mut job) = JOB.get().filter(|j| !j.ended) else { return };
    job.ended = true;
    let mut listed = false;
    if job.context != 0 {
        // SAFETY: a context of the engine's this thread has.
        listed = unsafe { get::<usize>(job.context + COMPUTE_BLOCK + block::LIST) } != 0;
        if job.late {
            // SAFETY: as above; the engine does so itself for one it gave out.
            unsafe { std::mem::transmute::<usize, extern "system" fn(usize)>(function(ENDS))(job.context) };
        }
    } else {
        // SAFETY: the engine's queue, there since before its first job, and its own functions for a job's end on it, with a job it is recording now.
        unsafe {
            let (queue, number): (usize, u32) = (get(function(QUEUE)), get(job.at + NUMBER_AT));
            if queue != 0 {
                let slot = std::mem::transmute::<usize, extern "system" fn(usize, u32) -> usize>(function(SLOT))(queue, number);
                if let Some(left) = passes(&*(slot as *const AtomicU64)) {
                    std::mem::transmute::<usize, extern "system" fn(usize, u32, u8)>(function(HANDS_ON))(queue, number, left);
                }
            }
        }
    }
    if let Some(k) = POOL.kinds.get(job.kind) {
        k.learns(job.asked, listed);
    }
    JOB.set(Some(job));
}

/// The calling thread's job needs a context: whether it has one now, or needs none of ours.
fn late(patience: Duration) -> bool {
    let Some(mut job) = JOB.get().filter(|j| !j.ended) else { return true };
    if job.context == 0 && (!job.refused || patience > PATIENCE) {
        match POOL.at_once(patience) {
            Some(context) => {
                (job.context, job.late) = (context, true);
                job.refused = false;
                // SAFETY: what the engine does for a context when a job begins, on the job's thread, with one of its contexts nobody else has.
                unsafe {
                    put(super::thread_block() + CONTEXT_AT, context);
                    std::mem::transmute::<usize, extern "system" fn()>(function(UNKNOWN))();
                    std::mem::transmute::<usize, extern "system" fn(u32)>(function(UNKNOWN_ALL))(u32::MAX);
                    let calls: usize = get(function(CALLS));
                    if calls != 0 {
                        std::mem::transmute::<usize, extern "system" fn(usize)>(calls)(context);
                    }
                    std::mem::transmute::<usize, extern "system" fn(usize, usize)>(function(BEGINS))(context, job.at + NAME_AT);
                }
            }
            None => job.refused = true,
        }
    }
    job.asked = true;
    JOB.set(Some(job));
    job.context != 0
}

/// In place of the engine's function that says whether a pass is computed beside the drawing. If so, the job that asks needs a context.
extern "system" fn asks(bit: u32) -> bool {
    // SAFETY: the function this stands in for, with its argument.
    unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> bool>(ASKED.load(Acquire))(bit) && late(PATIENCE) }
}

/// For the functions that begin work in a context that should be there. (Who was told no by [`asks`] draws in place of it; from here the engine goes on
/// with nought, which ends the game. So it waits as long as those who lined up.)
fn begins(which: usize, mut arguments: [usize; 4], context: usize) -> usize {
    if arguments[context] == 0 {
        arguments[context] = JOB.get().filter(|_| late(ENOUGH)).map_or(0, |_| JOB.get().map_or(0, |j| j.context));
        if arguments[context] == 0 {
            return 0;
        }
    }
    let [a, b, c, d] = arguments;
    // SAFETY: the function this stands in for, with its arguments, or a context of the same sort for none.
    unsafe { std::mem::transmute::<usize, Begins>(STARTS[which].load(Acquire))(a, b, c, d) }
}
extern "system" fn starts(a: usize, context: usize, c: usize, d: usize) -> usize {
    begins(0, [a, context, c, d], 1)
}
extern "system" fn starts_other(a: usize, context: usize, c: usize, d: usize) -> usize {
    begins(1, [a, context, c, d], 1)
}
extern "system" fn helper_of(context: usize, b: usize, c: usize, d: usize) -> usize {
    begins(2, [context, b, c, d], 0)
}

/// Puts it in place for `threads` recording threads. How many contexts they share: none if it was turned off or there is no room, and the engine's switch
/// has to be off then.
///
/// # Safety
/// The program of this build is mapped at `base`, nothing of it runs yet, and it will have so many recording threads.
pub(super) unsafe fn install(base: usize, threads: usize, names: &'static [(u32, &'static str)]) -> usize {
    let most = contexts_for(threads);
    if most == 0 || std::env::var("LARP_PC_BESIDE_SHARED").is_ok_and(|v| matches!(v.trim(), "0" | "off")) {
        return 0;
    }
    BASE.store(base, Release);
    MOST.store(most, Relaxed);
    let _ = NAMES.set(names);
    // SAFETY: by contract; all bytes are compared first. Until a context is made each of ours does what the engine's did.
    let placed = unsafe {
        super::change(base, GOES_ON.0, &GOES_ON.1, &GOES_ON.2, "threads without a compute context")
            .and_then(|()| call(base, &MAKES, makes as *const () as usize))
            .and_then(|()| call(base, &RECORDS, records as *const () as usize))
            .and_then(|()| put_before(base, ASKS.0, ASKS.1, asks as *const () as usize, &ASKED))
            .and_then(|()| LAST_PLACES.iter().zip(&STARTS).try_for_each(|(&(rva, entry, ours), original)| put_before(base, rva, entry, ours as usize, original)))
    };
    match placed {
        Ok(()) => most,
        Err(why) => {
            tracing::warn!("{why}; nothing is computed beside the drawing");
            0
        }
    }
}

/// # Safety
/// See [`install`].
pub(super) unsafe fn call(base: usize, (rva, is): &(usize, [u8; 5]), ours: usize) -> Result<(), String> {
    // SAFETY: by contract.
    unsafe { larp_loader::call_site(base + rva, is, ours) }.map_err(|e| format!("the engine: a call at +{rva:#x}: {e}"))
}

/// # Safety
/// See [`install`].
unsafe fn put_before(base: usize, rva: usize, entry: &[u8], ours: usize, original: &AtomicUsize) -> Result<(), String> {
    // SAFETY: by contract.
    unsafe { larp_loader::detour(base + rva, entry, &[], ours, original) }.map_err(|e| format!("the engine: a function at +{rva:#x}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_context_has_a_place() {
        assert_eq!([5, 6, 7, 8, 11, 12].map(contexts_for), [5, 5, 4, 3, 0, 0]);
        assert_eq!([9, 10].map(contexts_for), [2, 0]);
        assert!((5..12).all(|threads| 1 + threads + contexts_for(threads) <= PLACES));
    }

    /// The queue's ring as the engine has it: what [`HANDS_ON`] and the end of a list do with it.
    struct Ring {
        slots: Vec<(AtomicU64, Option<u32>)>,
        handed_out: Vec<u32>,
    }

    impl Ring {
        /// As it is when a frame begins: the first job's turn.
        fn new() -> Ring {
            let slot = |n: u64| (AtomicU64::new(0xFF << LEFT_BITS | u64::from(n == 0) << STATE_BITS | n), None);
            Ring { slots: (0..64).map(slot).collect(), handed_out: Vec::new() }
        }

        fn is_free_for(&self, job: u32) -> bool {
            self.slots[job as usize % 64].0.load(Relaxed) as u32 == job
        }

        fn hands_on(&mut self, mut job: u32, mut left: u8) {
            loop {
                let (slot, lists) = &mut self.slots[job as usize % 64];
                let is = slot.load(Relaxed);
                self.handed_out.extend(lists.take());
                if (is >> STATE_BITS) as u8 == 0 {
                    slot.store(is & !(0xFF << LEFT_BITS) | u64::from(left) << LEFT_BITS | 1 << STATE_BITS, Relaxed);
                    return;
                }
                slot.store(0xFF << LEFT_BITS | u64::from(job + 64), Relaxed);
                (job, left) = (job + 1, 0xFF);
            }
        }

        /// A job is recorded: with a context, which the engine ends, or without.
        fn ends(&mut self, job: u32, context: bool) {
            let (slot, lists) = &mut self.slots[job as usize % 64];
            assert_eq!(slot.load(Relaxed) as u32, job);
            if context {
                *lists = Some(job);
            }
            if let Some(left) = passes(slot) {
                self.hands_on(job, left);
            }
        }
    }

    #[test]
    fn a_job_without_a_context_hands_on_the_turn() {
        let context = |job: u32| !matches!(job % 7, 0 | 3 | 4);
        // Whoever comes first, as far as the ring reaches: one after the other, each four backwards, and all it holds backwards.
        for at_a_time in [1, 4, 64] {
            let mut ring = Ring::new();
            for first in (0..256).step_by(at_a_time) {
                for job in (first..first + at_a_time as u32).rev() {
                    assert!(ring.is_free_for(job));
                    ring.ends(job, context(job));
                }
            }
            assert_eq!(ring.handed_out, (0..256).filter(|&job| context(job)).collect::<Vec<_>>());
            assert!(ring.is_free_for(256 + 63));
        }
        // As it was: the fourth says nothing, and nothing behind it reaches the card.
        let mut ring = Ring::new();
        (0..64).filter(|&job| job != 3).for_each(|job| ring.ends(job, true));
        assert_eq!(ring.handed_out, [0, 1, 2]);
        assert!(!ring.is_free_for(3 + 64), "and whoever comes round to its place waits");
        ring.ends(3, false);
        assert_eq!(ring.handed_out, (0..64).filter(|&job| job != 3).collect::<Vec<_>>());
    }

    #[test]
    fn a_kind_keeps_its_context_once_it_had_a_use_for_it() {
        let (never, late) = (Use::default(), Use::default());
        for _ in 0..TRIES {
            assert!(never.needs(), "nobody knows yet");
            never.learns(false, false);
        }
        assert!(!never.needs());
        never.learns(false, false);
        assert!(!never.needs());
        (0..TRIES).for_each(|_| late.learns(false, false));
        late.learns(true, false);
        (0..2 * TRIES).for_each(|_| late.learns(false, false));
        assert!(late.needs());
    }

    #[test]
    fn the_last_in_line_waits_until_there_is_one_more_than_those_before_it_need() {
        let pool = Pool::new();
        assert!(!pool.needs(1), "there is none yet");
        pool.has(0x100);
        pool.has(0x200);
        assert!(pool.needs(1));
        let numbers: Vec<_> = (0..3).map(|_| pool.lines_up(false).unwrap()).collect();
        assert_eq!(pool.left.load(Relaxed), -1);
        let got = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            // The last in line comes first, and waits.
            for &n in numbers.iter().rev() {
                let (pool, got) = (&pool, &got);
                s.spawn(move || {
                    let (context, _) = pool.wait(n, ENOUGH);
                    got.lock().unwrap().push(n);
                    std::thread::sleep(Duration::from_millis(5));
                    pool.gives_back(context.unwrap());
                });
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let got = got.into_inner().unwrap();
        assert_eq!(got.len(), 3);
        // (Of the two contexts one stays for the first, whenever it comes.)
        let place = |n: u64| got.iter().position(|&g| g == n);
        assert!(place(1) < place(2), "{got:?}: it had to wait for another's");
        assert_eq!(pool.left.load(Relaxed), 2);
    }

    #[test]
    fn the_last_one_is_for_the_order() {
        let pool = Pool::new();
        pool.has(0x100);
        assert_eq!((pool.at_once(Duration::from_millis(1)), pool.lines_up(true)), (None, None));
        pool.has(0x200);
        pool.has(0x300);
        // One late and one ahead of its turn, and that is all; whoever lines up in the order has the last.
        let late = pool.at_once(Duration::ZERO).unwrap();
        let ahead = pool.lines_up(true).unwrap();
        assert_eq!((pool.at_once(Duration::from_millis(1)), pool.lines_up(true)), (None, None));
        let in_order = pool.lines_up(false).unwrap();
        let mut all = [late, pool.wait(ahead, ENOUGH).0.unwrap(), pool.wait(in_order, ENOUGH).0.unwrap()];
        all.sort();
        assert_eq!(all, [0x100, 0x200, 0x300]);
        assert_eq!((pool.left.load(Relaxed), pool.late.load(Relaxed), pool.refused.load(Relaxed)), (0, 1, 2));
        all.iter().for_each(|&context| pool.gives_back(context));
        assert_eq!(pool.left.load(Relaxed), 3);
    }

    #[test]
    fn who_cannot_do_without_takes_the_last_one_in_the_end() {
        let pool = Pool::new();
        [0x100, 0x200].into_iter().for_each(|context| pool.has(context));
        // The other one's job waits for this one's, which did not line up.
        let kept = pool.wait(pool.lines_up(false).unwrap(), Duration::ZERO).0.unwrap();
        assert_eq!((pool.at_once(Duration::from_millis(1)), pool.left.load(Relaxed)), (None, 1), "it can do without");
        let last = pool.at_once(ENOUGH).unwrap();
        assert_eq!((pool.left.load(Relaxed), pool.free().contexts.len()), (0, 0));
        // Whoever comes now waits for the next that comes back.
        let next = pool.lines_up(false).unwrap();
        assert_eq!(pool.left.load(Relaxed), -1);
        pool.gives_back(last);
        assert_eq!(pool.wait(next, Duration::ZERO).0, Some(last));
        [kept, last].into_iter().for_each(|context| pool.gives_back(context));
        assert_eq!((pool.left.load(Relaxed), pool.free().contexts.len()), (2, 2));
    }

    #[test]
    fn nobody_waits_for_one_that_has_not_come_for_its_context() {
        let pool = Pool::new();
        [0x100, 0x200, 0x300].into_iter().for_each(|context| pool.has(context));
        // One ahead of its turn stands until something is known that comes of the jobs before it. Those go on one after the other, all the while.
        let ahead = pool.lines_up(true).unwrap();
        let mut before = Vec::new();
        for _ in 0..4 {
            before.push(pool.lines_up(false).unwrap());
        }
        for &n in &before {
            let (context, _) = pool.wait(n, Duration::ZERO);
            pool.gives_back(context.expect("one of the other two"));
        }
        // Two of them at once, and there is still one for the first.
        let two = [pool.lines_up(false).unwrap(), pool.lines_up(false).unwrap()].map(|n| pool.wait(n, Duration::ZERO).0.unwrap());
        let third = pool.lines_up(false).unwrap();
        assert_eq!(pool.wait(third, Duration::from_millis(1)).0, None, "the last is the first one's");
        let first = pool.wait(ahead, Duration::ZERO).0.unwrap();
        [first, two[0], two[1]].into_iter().for_each(|context| pool.gives_back(context));
        assert_eq!((pool.left.load(Relaxed), pool.free().line.len(), pool.refused.load(Relaxed)), (3, 0, 1));
    }

    #[test]
    fn whoever_waits_in_vain_keeps_nobody_after_it() {
        let pool = Pool::new();
        pool.has(0x100);
        pool.has(0x200);
        let kept = [pool.lines_up(false).unwrap(), pool.lines_up(false).unwrap()].map(|n| pool.wait(n, Duration::ZERO).0.unwrap());
        let (in_vain, next) = (pool.lines_up(false).unwrap(), pool.lines_up(false).unwrap());
        std::thread::scope(|s| {
            let last = s.spawn(|| pool.wait(next, ENOUGH).0);
            assert_eq!(pool.wait(in_vain, Duration::from_millis(5)).0, None);
            pool.gives_back(kept[0]);
            assert_eq!(last.join().unwrap(), Some(kept[0]));
        });
        kept.into_iter().for_each(|context| pool.gives_back(context));
        assert_eq!((pool.left.load(Relaxed), pool.free().line.len()), (2, 0));
    }
}
