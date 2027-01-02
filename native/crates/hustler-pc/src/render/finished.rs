//! Which pipelines the driver has finished for this program, and therefore Windows keeps (`super::driver`, "before play").
//!
//! Includes Windows shader-cache growth verification (`LARP_PC_PREPARE_GROWTH`, Tequila v2.0.0 `2476f375`, by thefrizzynero)
//! and stale-cache self-repair (`LARP_PC_STALE_CACHE_REPAIR`, Tequila v2.0.0 `4cdc7c10`, by freshdyn0).
//!
//! Keeping a pipeline in `pipelines.bin` does half of the driver's work; the other half it keeps in Windows' folder, one for each path a program is
//! started from. What is in ours may not be in Windows' yet, and there is no way to ask Windows what it has. So the names of what was finished for one
//! of Windows' files are written down here, each behind the last, for that driver and that file. If the folder is emptied or the driver updated, the
//! names begin anew.
//!
//! When a run finds that cached pipelines are being recompiled slowly (`>= 50 ms` of driver CPU work) at least [`MANY`] times, [`Watch`] records
//! the cache as stale (for a full check on next start, bounded by [`COOLDOWN`] and [`REPAIRS`]) or writes the exact missed names (when `<= FEW` after
//! a prior repair) so the next start rebuilds only what was lost.
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use super::compiled::{HEAD, Name};
use super::driver::Place;

/// (What the first kind named was not always there: [`super::driver::without_its_own`].
/// Nor was what the second did: [`super::driver::probe_cache`].)
const TAG: &[u8; 8] = b"HPCDONE3";
/// What the marks beside the names begin with.
pub(super) const MARKS: &[u8; 8] = b"HPCSTAL2";
/// The names' file begins with this many bytes: tag, card head, file timestamp.
const BEGINS: u64 = (TAG.len() + HEAD + size_of::<u64>()) as u64;
const EACH: usize = size_of::<Name>();

/// The engine's pipelines, and ours.
pub(super) const ENGINES: &str = "finished";
pub(super) const OURS: &str = "ours";

pub(super) fn file(kind: &str, name: &str) -> String {
    format!("{kind}-{name}.bin")
}

/// See the module.
pub(super) struct Finished {
    /// The file, written at its end only, and what stands in it.
    known: Mutex<(File, HashSet<Name>)>,
    said: AtomicBool,
}

impl Finished {
    /// `folder`: where the first halves are kept, `head`: what theirs begin with ([`super::compiled::card`]).
    pub(super) fn open(folder: &Path, kind: &str, head: &[u8; HEAD], place: &Place) -> std::io::Result<Finished> {
        let begins = [&TAG[..], head, &place.made.to_le_bytes()].concat();
        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(folder.join(file(kind, &place.name)))?;
        let (mut have, mut known) = (Vec::new(), HashSet::new());
        file.read_to_end(&mut have)?;
        if let Some(names) = have.strip_prefix(&begins[..]) {
            known.extend(names.as_chunks::<EACH>().0.iter().map(|name| Name::from_le_bytes(*name)));
            // (The last one may have been cut short.)
            let whole = (begins.len() + names.len() / EACH * EACH) as u64;
            if whole != have.len() as u64 {
                file.set_len(whole)?;
            }
            file.seek(SeekFrom::Start(whole))?;
        } else {
            file.set_len(0)?;
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&begins)?;
        }
        Ok(Finished { known: Mutex::new((file, known)), said: AtomicBool::new(false) })
    }

    pub(super) fn has(&self, name: Name) -> bool {
        self.known.lock().unwrap_or_else(PoisonError::into_inner).1.contains(&name)
    }

    /// The driver has finished it. (If that cannot be written down, it is done once more at another start.)
    pub(super) fn add(&self, name: Name) {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if known.1.insert(name)
            && let Err(why) = super::ahead::whole_or_not(&mut known.0, |file| file.write_all(&name.to_le_bytes()))
        {
            known.1.remove(&name);
            if !self.said.swap(true, Ordering::AcqRel) {
                tracing::warn!("PC renderer: finished pipelines cannot be written: {why} (said once)");
            }
        }
    }

    /// Nothing is finished any more.
    pub(super) fn none_is(&self) -> std::io::Result<()> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.1.clear();
        known.0.set_len(BEGINS)?;
        known.0.seek(SeekFrom::Start(BEGINS)).map(drop)
    }
}

/// Work of the driver's, for a pipeline from disk, from which on its other half was not there.
const SLOW: Duration = Duration::from_millis(50);
/// So many distinct slow cache loads in one run are no accident.
const MANY: u32 = 6;
/// If a run misses more than this after a full repair, Windows keeps next to nothing here.
const FEW: usize = 256;
/// Cooldown between full cache repairs for one Windows cache file.
const COOLDOWN: Duration = Duration::from_secs(24 * 3600);
/// Maximum full cache repairs for one Windows cache file.
const REPAIRS: u8 = 3;

/// With fewer names than this the file's length says nothing: Windows has the last 4 MB in a journal beside it.
const TELLING: u64 = 4096;
/// Windows' file has at least so many bytes for each name.
const LEAST: u64 = 256;

/// Whether a file of so many bytes can have the finished code of so many pipelines. None: nobody can say.
fn can_have(bytes: u64, names: u64) -> Option<bool> {
    (names >= TELLING).then(|| bytes >= names.saturating_mul(LEAST))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Repair {
    Now,
    Cooling(Duration),
    Spent,
}

fn may_repair(done: Option<(u8, SystemTime)>, now: SystemTime) -> Repair {
    let Some((times, last)) = done else { return Repair::Now };
    if times >= REPAIRS {
        return Repair::Spent;
    }
    let left = COOLDOWN.saturating_sub(now.duration_since(last).unwrap_or_default());
    if left.is_zero() { Repair::Now } else { Repair::Cooling(left) }
}

/// Whether what Windows lost is looked for and made again (`LARP_PC_STALE_CACHE_REPAIR=0` disables).
pub(super) fn repairs() -> bool {
    super::card::says("LARP_PC_STALE_CACHE_REPAIR")
}

fn gone(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

fn replace(path: &Path, with: &[u8]) -> std::io::Result<()> {
    let anew = path.with_extension("new");
    std::fs::write(&anew, with).and_then(|()| std::fs::rename(&anew, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&anew);
    })
}

/// What is known of one of Windows' files beside the names: whether it lost entries, was repaired, or did not grow during preparation.
pub(super) struct Mark {
    finished: PathBuf,
    stale: PathBuf,
    repaired: PathBuf,
    missed: PathBuf,
    ungrown: PathBuf,
    nvidias: bool,
    says: Vec<u8>,
}

impl Mark {
    pub(super) fn new(folder: &Path, head: &[u8; HEAD], place: &Place) -> Mark {
        let named = |kind| folder.join(file(kind, &place.name));
        Mark {
            finished: named(ENGINES),
            stale: named("stale"),
            repaired: named("repaired"),
            missed: named("missed"),
            ungrown: named("ungrown"),
            // Behind the eight-byte compiled header lies the adapter vendor id (`compiled::card`).
            nvidias: head[8..12] == super::driver_profile::NVIDIA.to_le_bytes(),
            says: [&MARKS[..], head, &place.made.to_le_bytes()].concat(),
        }
    }

    fn stands(&self, path: &Path) -> bool {
        std::fs::read(path).is_ok_and(|have| have.starts_with(&self.says))
    }

    fn done(&self) -> Option<(u8, SystemTime)> {
        let have = std::fs::read(&self.repaired).ok()?;
        let rest = have.strip_prefix(self.says.as_slice())?;
        let times = rest.first().copied().unwrap_or(1);
        let when = std::fs::metadata(&self.repaired).and_then(|m| m.modified()).ok()?;
        Some((times, when))
    }

    fn named(&self) -> Option<std::fs::Metadata> {
        let mut f = File::open(&self.finished).ok()?;
        let mut begins = vec![0; self.says.len()];
        f.read_exact(&mut begins).ok()?;
        let ours = begins.strip_prefix(TAG).is_some_and(|of| of == &self.says[MARKS.len()..]);
        f.metadata().ok().filter(|_| ours)
    }

    /// Whether Windows' file, `bytes` long now, can have what the names say it has. None: nobody can say.
    pub(super) fn bears_out(&self, bytes: u64) -> Option<bool> {
        let names = self.named().filter(|_| self.nvidias)?.len().saturating_sub(self.says.len() as u64) / EACH as u64;
        can_have(bytes, names)
    }

    /// Windows' file has next to nothing of what was compiled, so the names go. Returns `true` on the first failure (retry once on next start).
    pub(super) fn ungrown(&self) -> std::io::Result<bool> {
        let first = !self.stands(&self.ungrown);
        if first {
            std::fs::write(&self.ungrown, &self.says)?;
        }
        gone(&self.finished)?;
        Ok(first)
    }

    /// It grew: should it lose everything later, that is the first time again.
    pub(super) fn grown(&self) {
        let _ = gone(&self.ungrown);
    }

    /// Whether the next start should check and rebuild missing entries before play.
    pub(super) fn is_stale(&self) -> bool {
        repairs() && (self.stands(&self.stale) || !self.missed().is_empty())
    }

    fn missed(&self) -> Vec<Name> {
        let Ok(have) = std::fs::read(&self.missed) else { return Vec::new() };
        let Some(rest) = have.strip_prefix(self.says.as_slice()) else { return Vec::new() };
        rest.as_chunks::<EACH>().0.iter().map(|bytes| Name::from_le_bytes(*bytes)).collect()
    }

    fn misses(&self, names: &[Name]) -> std::io::Result<()> {
        let mut out = self.says.clone();
        out.extend(names.iter().flat_map(|name| name.to_le_bytes()));
        replace(&self.missed, &out)
    }

    fn forget(&self, names: &[Name]) -> std::io::Result<()> {
        let remove: HashSet<Name> = names.iter().copied().collect();
        let Ok(have) = std::fs::read(&self.finished) else {
            return gone(&self.missed);
        };
        let begins = [&TAG[..], &self.says[MARKS.len()..]].concat();
        let Some(rest) = have.strip_prefix(begins.as_slice()) else {
            return gone(&self.missed);
        };
        let mut kept = begins;
        for chunk in rest.as_chunks::<EACH>().0 {
            let name = Name::from_le_bytes(*chunk);
            if !remove.contains(&name) {
                kept.extend_from_slice(chunk);
            }
        }
        replace(&self.finished, &kept)?;
        gone(&self.missed)
    }

    /// For the compiler process, before opening [`Finished`]: clears stale or missed entries so they are rebuilt.
    pub(super) fn settle(&self) -> bool {
        if !repairs() {
            return false;
        }
        let told = self.stands(&self.stale);
        let missed = self.missed();
        if !told {
            if missed.is_empty() {
                return false;
            }
            let done = self.forget(&missed);
            match &done {
                Ok(()) => tracing::info!("PC renderer: {} pipelines the driver shader cache dropped again are rebuilt, the others are left as they are", missed.len()),
                Err(why) => tracing::warn!(%why, "PC renderer: the pipelines the driver shader cache dropped again could not be taken off the record: the next start tries again"),
            }
            return done.is_ok();
        }
        let times = self.done().map_or(0, |(times, _)| times).saturating_add(1);
        let done = std::fs::write(&self.repaired, [&self.says[..], &[times]].concat())
            .and_then(|()| gone(&self.stale))
            .and_then(|()| gone(&self.finished));
        if done.is_ok() {
            let _ = gone(&self.missed);
            tracing::info!("PC renderer: the driver shader cache had dropped precompiled entries: every pipeline is looked up there once more, and only what is missing is rebuilt");
        } else if let Err(why) = &done {
            tracing::warn!(%why, "PC renderer: the record of finished pipelines could not be reset, the driver shader cache is not repaired");
        }
        done.is_ok()
    }
}

/// Watches cached pipeline loads during play and marks the cache stale (or records missed names) if Windows dropped entries.
struct Watch {
    mark: Mark,
    state: Mutex<WatchState>,
}

#[derive(Default)]
struct WatchState {
    slow: Vec<Name>,
    seen: HashSet<Name>,
    marked: bool,
    capped: bool,
}

impl Watch {
    fn new(mark: Mark) -> Watch {
        Watch { mark, state: Mutex::new(WatchState::default()) }
    }

    fn loaded(&self, name: Name, work: Duration) {
        if work < SLOW || !repairs() {
            return;
        }
        let mut s = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if s.capped || !s.seen.insert(name) {
            return;
        }
        s.slow.push(name);
        if (s.slow.len() as u32) < MANY {
            return;
        }
        if !s.marked && self.mark.done().is_none() {
            s.marked = true;
            match std::fs::write(&self.mark.stale, &self.mark.says) {
                Ok(()) => tracing::warn!(
                    "PC renderer: the driver shader cache dropped precompiled entries ({MANY} slow loads). The next start rebuilds what is missing (LARP_PC_STALE_CACHE_REPAIR=0: not)"
                ),
                Err(why) => tracing::warn!(%why, "PC renderer: the driver shader cache dropped precompiled entries, and that could not be written down"),
            }
            return;
        }
        if !s.marked && let Some(done) = self.mark.done() {
            match may_repair(Some(done), SystemTime::now()) {
                Repair::Now => {
                    s.marked = true;
                    if let Err(why) = std::fs::write(&self.mark.stale, &self.mark.says) {
                        tracing::warn!(%why, "PC renderer: could not mark shader cache stale for repair");
                    } else {
                        tracing::warn!("PC renderer: the driver shader cache dropped precompiled entries again. The next start checks and rebuilds what is missing");
                    }
                    return;
                }
                Repair::Cooling(_) | Repair::Spent => {}
            }
        }
        if s.slow.len() > FEW {
            s.capped = true;
            let _ = gone(&self.mark.missed);
            tracing::warn!(
                "PC renderer: the driver shader cache dropped more than {FEW} precompiled entries again. They are not rebuilt before the next play: it would not keep them"
            );
            return;
        }
        let list = s.slow.clone();
        drop(s);
        let done = self.mark.misses(&list);
        if list.len() == MANY as usize {
            match done {
                Ok(()) => tracing::warn!(
                    "PC renderer: the driver shader cache dropped precompiled entries again. The next start rebuilds the ones this run missed (LARP_PC_STALE_CACHE_REPAIR=0: not)"
                ),
                Err(why) => tracing::warn!(%why, "PC renderer: the driver shader cache dropped precompiled entries again, and that could not be written down for the next start"),
            }
        }
    }
}

static WATCH: OnceLock<Watch> = OnceLock::new();

/// Starts watching cached pipeline loads for this run's Windows shader cache file.
pub(super) fn watch(mark: Mark) {
    let _ = WATCH.set(Watch::new(mark));
}

/// Reports a non-ahead cached pipeline load's CPU work time (`work`) for `name`.
pub(super) fn loaded(name: Name, work: Duration) {
    if let Some(watch) = WATCH.get() {
        watch.loaded(name, work);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::compiled::tests::folder;

    fn nvidias() -> [u8; HEAD] {
        let mut head = [1; HEAD];
        head[8..12].copy_from_slice(&crate::render::driver_profile::NVIDIA.to_le_bytes());
        head
    }

    #[test]
    fn what_is_finished_is_known_the_next_time_for_the_same_driver_and_place() {
        let at = folder("finished");
        std::fs::create_dir_all(&at).unwrap();
        let place = |name: &str, made| Place { name: name.into(), made, bytes: 0 };
        let open = |head: u8, place: &Place| Finished::open(&at, ENGINES, &[head; HEAD], place).unwrap();
        let here = place("5b2c", 100);
        let first = open(1, &here);
        assert!(!first.has(7));
        [7, 8, 7, u128::MAX].into_iter().for_each(|name| first.add(name));
        assert!(first.has(7) && first.has(u128::MAX) && !first.has(9));
        drop(first);
        let path = at.join("finished-5b2c.bin");
        let len = || std::fs::metadata(&path).unwrap().len();
        assert_eq!(len() as usize, 8 + HEAD + 8 + 3 * EACH, "each once");
        assert!(!open(1, &place("77", 100)).has(7));
        OpenOptions::new().write(true).open(&path).unwrap().set_len(len() - 1).unwrap();
        let again = open(1, &here);
        assert!(again.has(7) && again.has(8) && !again.has(u128::MAX));
        again.add(9);
        drop(again);
        let again = open(1, &here);
        assert!(again.has(8) && again.has(9));
        drop(again);
        assert!(!open(2, &here).has(7));
        open(2, &here).add(7);
        assert!(open(2, &here).has(7) && !open(2, &place("5b2c", 101)).has(7));
        let ours = || Finished::open(&at, OURS, &[2; HEAD], &here).unwrap();
        let first = ours();
        assert!(!first.has(7));
        [7, 8].into_iter().for_each(|name| first.add(name));
        first.none_is().unwrap();
        first.add(9);
        assert!(!first.has(7) && first.has(9));
        drop(first);
        assert!(ours().has(9) && !ours().has(7) && !ours().has(8));
        assert_eq!(std::fs::metadata(at.join("ours-5b2c.bin")).unwrap().len(), BEGINS + EACH as u64);
        let _ = std::fs::remove_dir_all(&at);
    }

    #[test]
    fn only_a_file_that_cannot_have_it_is_taken_for_one_that_did_not_grow() {
        const MIB: u64 = 1 << 20;
        assert_eq!(can_have(4096, 92_811), Some(false));
        assert_eq!([(982_000_000, 92_811), (342 * MIB, 121_211), (1024 * MIB, 111_426)].map(|(bytes, names)| can_have(bytes, names)), [Some(true); 3]);
        assert_eq!([0, 1, TELLING - 1].map(|names| can_have(4096, names)), [None; 3]);
        assert_eq!([TELLING * LEAST, TELLING * LEAST - 1].map(|bytes| can_have(bytes, TELLING)), [Some(true), Some(false)]);
        assert_eq!(can_have(u64::MAX - 1, u64::MAX), Some(false));
    }

    #[test]
    fn names_windows_has_nothing_of_go_and_are_made_once_more() {
        let at = folder("finished-ungrown");
        std::fs::create_dir_all(&at).unwrap();
        let place = |made| Place { name: "a".into(), made, bytes: 4096 };
        let mark = |made| Mark::new(&at, &nvidias(), &place(made));
        let prepares = |made| {
            let names = Finished::open(&at, ENGINES, &nvidias(), &place(made)).unwrap();
            (0..TELLING as Name).for_each(|n| names.add(n));
        };
        assert_eq!(mark(5).bears_out(4096), None);
        prepares(5);
        assert_eq!([4096, 64 << 20].map(|bytes| mark(5).bears_out(bytes)), [Some(false), Some(true)]);
        assert_eq!(mark(6).bears_out(4096), None);
        assert!(mark(5).ungrown().unwrap(), "the first time");
        assert!(!Finished::open(&at, ENGINES, &nvidias(), &place(5)).unwrap().has(7));
        prepares(5);
        assert!(!mark(5).ungrown().unwrap(), "it did not help");
        mark(5).grown();
        assert!(mark(5).ungrown().unwrap() && mark(6).ungrown().unwrap());
        let _ = std::fs::remove_dir_all(&at);
    }

    #[test]
    fn stale_and_missed_entries_are_repaired_selectively() {
        let at = folder("finished-stale");
        std::fs::create_dir_all(&at).unwrap();
        let place = Place { name: "a".into(), made: 5, bytes: 0 };
        let head = [1u8; HEAD];
        let mark = || Mark::new(&at, &head, &place);
        let open = || Finished::open(&at, ENGINES, &head, &place).unwrap();
        (0..60).for_each(|n| open().add(n));
        let watch = Watch::new(mark());
        (0..100).for_each(|n| watch.loaded(n, Duration::from_millis(2)));
        (1..MANY).for_each(|n| watch.loaded(n.into(), Duration::from_millis(100)));
        // Same name repeated does not push over MANY.
        (0..20).for_each(|_| watch.loaded(1, Duration::from_millis(100)));
        assert!(!mark().is_stale() && !mark().settle());
        watch.loaded(99, Duration::from_millis(100));
        assert!(mark().is_stale());
        assert!(mark().settle());
        assert!(!open().has(7));
        // Second time within cooldown: only missed entries are forgotten.
        (0..60).for_each(|n| open().add(n));
        let watch2 = Watch::new(mark());
        (0..40).for_each(|n| watch2.loaded(n, Duration::from_millis(100)));
        assert!(mark().is_stale());
        assert!(mark().settle());
        assert!((0..40).all(|n| !open().has(n)) && (40..60).all(|n| open().has(n)));
        assert!(!mark().is_stale() && !mark().settle());
        // More than FEW missed entries are not queued for rebuild.
        let watch3 = Watch::new(mark());
        (0..=FEW as Name).for_each(|n| watch3.loaded(n, SLOW));
        assert!(!mark().is_stale() && !mark().settle());
        let _ = std::fs::remove_dir_all(&at);
    }
}
