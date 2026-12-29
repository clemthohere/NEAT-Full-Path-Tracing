//! Which pipelines are finished for this program (`docs/PC_RENDER.md`, "Pipelines before play").
//!
//! What [`super::compiled`] keeps is the first half of the compiler's work. The other half, the code the card runs, the driver gives to Windows, which keeps
//! it in a folder that belongs to the path of the program ([`Place`]) and says nowhere what it has. So the names of those that are finished are written
//! down here, one file for each such folder. It begins with the card, its driver and the time Windows' file was made: if somebody empties the folder,
//! as Windows offers when it tidies up, there is another file afterwards, and everything is finished once more.
//!
//! Programs of ours have a file of their own ([`OURS`]): they are there only as long as the driver keeps its own copy of them, which goes when many of
//! the engine's pipelines were compiled ([`super::prepare`]).
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use super::compiled::{HEAD, Name};
use super::driver::Place;

// (2: what was compiled from nothing no longer counts, `Recipe::keep`; the lists before had all of it.)
const TAG: &[u8; 8] = b"HPCDONE2";
const EACH: usize = size_of::<Name>();
/// What the two kinds of files are called: for the engine's pipelines, and for programs of ours.
pub(super) const ENGINES: &str = "finished";
pub(super) const OURS: &str = "ours";
/// The file of a kind, for the folder Windows calls `place`.
pub(super) fn file(kind: &str, place: &str) -> String {
    format!("{kind}-{place}.bin")
}

/// So long is what a file begins with.
const BEGINS: u64 = (TAG.len() + HEAD + size_of::<u64>()) as u64;

/// See the module.
pub(super) struct Finished {
    /// The file, written at its end only, and what stands in it.
    known: Mutex<(File, HashSet<Name>)>,
    /// The log has the first write failure.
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
            file.set_len(whole)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::compiled::tests::folder;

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
        let file = at.join("finished-5b2c.bin");
        let len = || std::fs::metadata(&file).unwrap().len();
        assert_eq!(len() as usize, 8 + HEAD + 8 + 3 * EACH, "each once");
        // Another program's are its own.
        assert!(!open(1, &place("77", 100)).has(7));
        // Killed while it wrote the last one.
        OpenOptions::new().write(true).open(&file).unwrap().set_len(len() - 1).unwrap();
        let again = open(1, &here);
        assert!(again.has(7) && again.has(8) && !again.has(u128::MAX));
        again.add(9);
        drop(again);
        let again = open(1, &here);
        assert!(again.has(8) && again.has(9));
        drop(again);
        // Another driver, or the folder was emptied: nothing is.
        assert!(!open(2, &here).has(7));
        open(2, &here).add(7);
        assert!(open(2, &here).has(7) && !open(2, &place("5b2c", 101)).has(7));
        // The other kind has its own, and what is gone from there is gone the next time, too.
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
}
