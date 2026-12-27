//! The game's trophies, kept on this PC (`docs/PC_SYSTEM.md`, "Trophies").
//!
//! The engine counts how far the player is with each and keeps that in a table; what it then sends to the console's own service arrives nowhere here.
//! The one function that puts a new count into the table is looked at on its way in: the trophy's number and its percentage. They go into the player's
//! file ([`kept`]), and one that is got is told of over the picture ([`crate::panels::trophy`]) with a sound ([`chime`]).
//!
//! `LARP_TROPHIES=0`: none of this. `LARP_TROPHY_NOTICE=0`: they are kept, and nothing is said. `LARP_TROPHY_SOUND=off|low|normal|high`.
//!
//! The place in the engine, the list and the quiet first minute are Darner's (TrustNo1 and contributors), by way of Tequila 0.7.2; both
//! GPL-3.0-or-later.
mod chime;
mod kept;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use larp_loader::callhook::{Regs, hook_entry};

use crate::panels::{self, trophy::Notice};
use kept::{Kept, News, list};

/// `(which table, the count, flags)`: the count has the trophy's number and its percentage. Eight registers are saved first.
const COUNTED: usize = 0x220_C530;
const ENTRY: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
const NUMBER: u64 = 0x10;
const PERCENT: u64 = 0x14;

/// With no file yet, the engine first tells what the save had already: so long nothing is news.
const QUIET: Duration = Duration::from_secs(60);

static REPORTS: OnceLock<Sender<(u32, u32)>> = OnceLock::new();
/// How far the player is; none: nobody keeps it.
static NOW: Mutex<Option<Kept>> = Mutex::new(None);

fn now() -> MutexGuard<'static, Option<Kept>> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

/// # Safety
/// `regs` are the registers the engine's function was called with.
unsafe extern "C" fn counted(regs: *mut Regs) {
    // SAFETY: by contract; the second argument is the count, which the function itself reads first of all.
    let report = unsafe {
        let count = (*regs).rdx;
        (((count + NUMBER) as *const u32).read(), ((count + PERCENT) as *const u32).read())
    };
    // (Files and panels are not for the engine's thread to wait for.)
    if let Some(reports) = REPORTS.get() {
        let _ = reports.send(report);
    }
}

/// What the thread has that keeps them.
struct Keeper {
    file: PathBuf,
    kept: Kept,
    /// There is a file: what comes now is news.
    counts: bool,
    /// When the first minute ends, once it has begun.
    quiet: Option<Instant>,
    /// They are told of over the picture.
    tells: bool,
}

impl Keeper {
    fn run(mut self, reports: &Receiver<(u32, u32)>) {
        loop {
            let report = match self.quiet {
                Some(until) => reports.recv_timeout(until.saturating_duration_since(Instant::now())),
                None => reports.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            // (The minute ends without a report, too: that is written down, or the next start would have another one.)
            self.minute(Instant::now());
            match report {
                Ok((number, percent)) => {
                    if let Some(notice) = self.report(number, percent, Instant::now()).filter(|_| self.tells) {
                        panels::tell_of_trophy(notice);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Ends the first minute when it is over.
    fn minute(&mut self, at: Instant) {
        if self.quiet.is_some_and(|until| at >= until) {
            (self.quiet, self.counts) = (None, true);
            let got = self.kept.states().iter().filter(|state| state.got()).count();
            tracing::info!("trophies: the save has {got} of {} already", list().len());
            self.write();
        }
    }

    fn write(&self) {
        if let Err(e) = self.kept.write(&self.file) {
            tracing::warn!("trophies: not kept in {}: {e}", self.file.display());
        }
    }

    /// The game says how far the player is with one. What there is to tell the player of it.
    fn report(&mut self, number: u32, percent: u32, at: Instant) -> Option<Notice> {
        if !self.counts {
            self.quiet.get_or_insert(at + QUIET);
        }
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let news = self.kept.report(number, percent, if self.counts { seconds } else { 0 })?;
        *now() = Some(self.kept.clone());
        if !self.counts {
            return None;
        }
        tracing::info!("trophies: number {number} is at {percent} %");
        self.write();
        let one = &list()[number as usize - 1];
        (news != News::Further).then_some(Notice { name: one.name, about: one.about, worth: one.worth, golden: one.golden() || news == News::All, all: news == News::All })
    }
}

/// Plays what belongs to a notice.
pub(crate) fn sound(golden: bool) {
    chime::play(golden);
}

/// One as the player reads of it.
pub(crate) struct Shown {
    pub(crate) name: &'static str,
    pub(crate) about: &'static str,
    pub(crate) state: String,
}

/// All of them as they are; none if they are not kept.
pub(crate) fn shown() -> Vec<Shown> {
    let now = now();
    let states = now.iter().flat_map(|kept| kept.states());
    list()
        .iter()
        .zip(states)
        .map(|(one, &state)| {
            let (name, about) = one.told(state);
            Shown { name, about, state: if state.got() { format!("Unlocked, {} G", one.worth) } else { format!("{} %, {} G", state.percent, one.worth) } }
        })
        .collect()
}

/// Reads the player's file; one that is none of ours is put aside, and it begins anew. (One that cannot be read stays as it is.)
fn read(file: &Path) -> Result<Option<Kept>, String> {
    let said = |e: std::io::Error| format!("{}: {e}", file.display());
    let kept = Kept::read(file).map_err(said)?;
    if kept.is_none() && file.exists() {
        let aside = file.with_extension("old");
        std::fs::rename(file, &aside).map_err(said)?;
        tracing::warn!("trophies: {} was no list of them; it is {} now", file.display(), aside.display());
    }
    Ok(kept)
}

/// Begins to listen. Without it the game runs as well.
///
/// # Safety
/// The program of this build ([`crate::title::BUILD`]) is mapped at `base` and nothing of it runs yet.
/// `folder`: the player's own.
pub(crate) unsafe fn install(base: usize, folder: &Path) {
    let on = |name| std::env::var(name).map_or(true, |value| value.trim() != "0");
    if !on("LARP_TROPHIES") {
        return tracing::info!("trophies: none are kept (LARP_TROPHIES=0)");
    }
    let begin = || -> Result<PathBuf, String> {
        let file = folder.join("trophies.txt");
        let before = read(&file)?;
        let (say, heard) = channel();
        let keeper = Keeper { file: file.clone(), counts: before.is_some(), kept: before.unwrap_or_default(), quiet: None, tells: on("LARP_TROPHY_NOTICE") };
        let kept = keeper.kept.clone();
        std::thread::Builder::new().name("pc-trophies".into()).spawn(move || keeper.run(&heard)).map_err(|e| e.to_string())?;
        // SAFETY: by contract; the bytes are compared, and are whole instructions that name no place.
        unsafe { hook_entry(base + COUNTED, &ENTRY, counted) }.map_err(|e| e.to_string())?;
        let _ = REPORTS.set(say);
        *now() = Some(kept);
        Ok(file)
    };
    match begin() {
        Ok(file) => tracing::info!("trophies: kept in {}", file.display()),
        Err(why) => tracing::warn!("trophies: none are kept: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_and_percentage_are_read_from_the_count() {
        let count: [u32; 10] = [0, 0, 0, 0, 12, 40, 0, 0, 0, 0];
        let (say, heard) = channel();
        REPORTS.set(say).unwrap();
        // SAFETY: plain numbers.
        let mut regs: Regs = unsafe { std::mem::zeroed() };
        regs.rdx = count.as_ptr() as u64;
        // SAFETY: a count as the engine has them.
        unsafe { counted(&mut regs) };
        assert_eq!(heard.try_recv(), Ok((12, 40)));
    }

    #[test]
    fn the_first_minute_is_quiet_and_what_follows_is_told() {
        let folder = std::env::temp_dir().join(format!("neat-trophy-keeper-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("trophies.txt");
        let new = |before: Option<Kept>| Keeper { file: file.clone(), counts: before.is_some(), kept: before.unwrap_or_default(), quiet: None, tells: true };
        let start = Instant::now();
        let mut keeper = new(read(&file).unwrap());
        assert_eq!(keeper.report(1, 100, start), None);
        keeper.minute(start + QUIET / 2);
        assert!(!file.exists() && !keeper.counts, "a start that ends within the minute does not count");
        keeper.minute(start + QUIET);
        assert!(file.exists() && keeper.counts && keeper.quiet.is_none());
        assert_eq!(keeper.kept.states()[0].at, 0, "nobody knows when");
        assert_eq!((keeper.report(1, 100, start), keeper.report(2, 50, start)), (None, None));
        let notice = keeper.report(2, 100, start).unwrap();
        assert_eq!((notice.worth, notice.golden, notice.all), (20, false, false));
        assert!(keeper.report(6, 100, start).unwrap().golden && keeper.kept.states()[5].at > 0);
        // The next start knows them, and has no such minute.
        let again = read(&file).unwrap();
        assert_eq!(again.as_ref(), Some(&keeper.kept));
        let mut keeper = new(again);
        assert!(keeper.report(3, 100, start).is_some() && keeper.quiet.is_none());
        let last = (1..=54).filter_map(|n| keeper.report(n, 100, start)).last().unwrap();
        assert!(last.all && last.golden);
        // Something else under this name is put aside.
        std::fs::write(&file, "something else").unwrap();
        assert_eq!(read(&file).unwrap(), None);
        assert_eq!(std::fs::read_to_string(folder.join("trophies.old")).unwrap(), "something else");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
