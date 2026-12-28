//! The end of a frame: which of the engine's contexts ends it, and whether it is time to say something in the log. (What the window shows then:
//! [`super::screen`].)
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use crate::title::get;

/// The graphics context, in the engine's thread-local data.
const CONTEXT: usize = 0x12a8;

pub(super) struct FrameEnd {
    frames: AtomicU64,
    /// Lines in the log every so many frames.
    every: u64,
    began: Instant,
}

impl FrameEnd {
    pub(super) fn new() -> FrameEnd {
        let every = std::env::var("LARP_PC_RENDER_EVERY").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(300);
        FrameEnd { frames: AtomicU64::new(0), every: u64::max(every, 1), began: Instant::now() }
    }

    /// The graphics context of the calling thread.
    pub(super) fn context(&self) -> usize {
        match crate::engine::thread_block() {
            0 => 0,
            // SAFETY: the engine's data of a thread that draws.
            block => unsafe { get::<usize>(block + CONTEXT) },
        }
    }

    /// What to say in the log after this frame, of parts that end with `last`.
    pub(super) fn says(&self, last: u64) -> RangeInclusive<u64> {
        parts(self.frames.fetch_add(1, Relaxed) + 1, self.every, last)
    }

    pub(super) fn line(&self) -> String {
        let frames = self.frames.load(Relaxed);
        format!("{frames} frames, {:.0} s", self.began.elapsed().as_secs_f64())
    }
}

/// The parts that are said after frame number `frame`: one after each, from every so many frames on. (All of them at once where the next so many come
/// before that would be through.)
fn parts(frame: u64, every: u64, last: u64) -> RangeInclusive<u64> {
    #[allow(clippy::reversed_empty_ranges)]
    const NONE: RangeInclusive<u64> = 1..=0;
    match frame.checked_rem(every) {
        _ if frame < every => NONE,
        Some(0) if every <= last => 0..=last,
        Some(part) if every > last && part <= last => part..=part,
        _ => NONE,
    }
}

#[cfg(test)]
mod tests {
    use super::parts;

    #[test]
    fn the_log_gets_each_part_once_and_one_a_frame() {
        let said = |frames: std::ops::RangeInclusive<u64>, every| frames.map(|f| parts(f, every, 3).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert!(said(1..=299, 300).concat().is_empty());
        assert_eq!(said(300..=304, 300), [vec![0], vec![1], vec![2], vec![3], vec![]]);
        assert_eq!(said(300..=600, 300).concat(), [0, 1, 2, 3, 0]);
        // Fewer frames than there are parts: all at once.
        assert_eq!(said(1..=4, 2), [vec![], vec![0, 1, 2, 3], vec![], vec![0, 1, 2, 3]]);
    }
}
