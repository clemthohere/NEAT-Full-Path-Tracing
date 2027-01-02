//! Textures as they are once unpacked, kept from one run of the game to the next (docs/PC_SYSTEM.md, "Files"): reading them again is quicker than
//! unpacking them.
//!
//! Two files. `data.bin` has them one behind the other, each with a head: a mark, the length of the file's name, what was asked for ([`Key`]),
//! the name. `index.bin` has an entry of a fixed size for each: the key, where it begins, three lengths and sums, and a sum over the entry. It is
//! written behind the data, so whatever the program was doing when it ended, an entry is whole or it is none. Both begin with sixteen letters and
//! a sum over the unpacking code and its tables: with another one, they start anew. So they do when most of it is of files that are others by now.
//!
//! When there is as much as there may be, nothing takes the place of anything: whoever goes through all of the city again and again would have it all
//! written again and again, and that wears a drive out. What is not there is unpacked each time.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::OpenOptions;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, RwLock};
use std::time::Duration;

use larp_formats::bcpack;
use zlib_rs::crc32::crc32;

use super::files::File;
use super::{Patience, Room, begins};
use super::saves::roomy;

const LETTERS: &[u8; 16] = b"larp dstorage\0\0\0";
/// How the two files are laid out.
const LAYOUT: u32 = 1;
const START: usize = 48;
const KEY: usize = 48;
/// A key, where it begins, the lengths of name and texture, the texture's sum, the entry's own.
const ENTRY: usize = KEY + 8 + 4 * 4;
const MARK: u32 = u32::from_le_bytes(*b"LDSR");
/// The mark, the name's length, the key.
const HEAD: usize = 4 + 4 + KEY;
/// So many bytes may wait to be written. What is more is not kept.
const WAITING: usize = 64 << 20;

/// What was asked for: which file as it was then, where, and what became of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key([u8; KEY]);

impl Key {
    pub(super) fn new(file: &File, at: u64, stored: u32, bytes: u32, format: u8) -> Key {
        let name = file.name.bytes().fold(0xCBF2_9CE4_8422_2325, |sum: u64, byte| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3));
        // (What a mod lays over the file is not what was unpacked without it, and the other way round.)
        let name = name ^ file.overlay.as_ref().map_or(0, |ranges| crate::mods::overlays::mark(ranges, at, u64::from(stored)));
        let mut key = [0; KEY];
        for (place, word) in key[..32].chunks_exact_mut(8).zip([name, file.bytes, file.time, at]) {
            place.copy_from_slice(&word.to_le_bytes());
        }
        for (place, word) in key[32..].chunks_exact_mut(4).zip([stored, 0, bytes, u32::from(format) << 1]) {
            place.copy_from_slice(&word.to_le_bytes());
        }
        Key(key)
    }

    /// What it says of the file: its name's sum, how long it was and when it was written.
    fn file(&self) -> [u64; 3] {
        [0, 8, 16].map(|at| u64::from_le_bytes(self.0[at..at + 8].try_into().expect("eight bytes")))
    }
}

/// Where a texture lies in the data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    at: u64,
    name: u32,
    bytes: u32,
    sum: u32,
}

impl Place {
    /// With its head.
    fn all(&self) -> usize {
        HEAD + self.name as usize + self.bytes as usize
    }

    fn entry(&self, key: &Key) -> [u8; ENTRY] {
        let mut entry = [0; ENTRY];
        entry[..KEY].copy_from_slice(&key.0);
        entry[KEY..KEY + 8].copy_from_slice(&self.at.to_le_bytes());
        for (place, word) in entry[KEY + 8..].chunks_exact_mut(4).zip([self.name, self.bytes, self.sum]) {
            place.copy_from_slice(&word.to_le_bytes());
        }
        let sum = crc32(0, &entry[..ENTRY - 4]);
        entry[ENTRY - 4..].copy_from_slice(&sum.to_le_bytes());
        entry
    }

    /// Nothing: this is no whole entry.
    fn of(entry: &[u8]) -> Option<(Key, Place)> {
        let word = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap_or_default());
        let place = Place { at: u64::from(word(KEY)) | u64::from(word(KEY + 4)) << 32, name: word(KEY + 8), bytes: word(KEY + 12), sum: word(KEY + 16) };
        (crc32(0, &entry[..ENTRY - 4]) == word(ENTRY - 4)).then_some((Key(entry[..KEY].try_into().ok()?), place))
    }

    fn head(&self, key: &Key, name: &str) -> Vec<u8> {
        [&MARK.to_le_bytes(), &self.name.to_le_bytes(), &key.0[..], name.as_bytes()].concat()
    }
}

/// One to be written.
struct New {
    key: Key,
    name: Box<str>,
    bytes: Vec<u8>,
}

/// The two files, and where each ends.
struct Files {
    data: std::fs::File,
    index: std::fs::File,
    ends: [u64; 2],
    /// For the data.
    room: Room,
}

/// Those that wait, and how many bytes they have.
#[derive(Default)]
struct Queue {
    new: VecDeque<New>,
    bytes: usize,
}

pub(super) struct Store {
    /// The data once more, for reading.
    data: File,
    known: RwLock<HashMap<Key, Place>>,
    queue: Mutex<Queue>,
    more: Condvar,
    files: Mutex<Files>,
    /// So many bytes of data, and no more.
    most: u64,
    folder: PathBuf,
    new: AtomicU64,
    /// So many bytes more, and whether it was said that this is not enough.
    left: AtomicU64,
    full: AtomicBool,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}

/// How both files begin.
fn start() -> [u8; START] {
    let mut sum = blake3::Hasher::new();
    sum.update(&LAYOUT.to_le_bytes());
    for part in bcpack::IDENTITY {
        sum.update(&(part.len() as u64).to_le_bytes());
        sum.update(part);
    }
    sum.update(&[u8::from(bcpack::old_bc7_reading())]);
    let mut start = [0; START];
    start[..16].copy_from_slice(LETTERS);
    start[16..].copy_from_slice(sum.finalize().as_bytes());
    start
}

fn write_at(file: &std::fs::File, mut bytes: &[u8], mut at: u64) -> io::Result<()> {
    while !bytes.is_empty() {
        match file.seek_write(bytes, at)? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            n => {
                bytes = &bytes[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

/// How long a file is and when it was written, by its name; nothing: nobody can say.
type IsNow<'a> = &'a dyn Fn(&str) -> Option<[u64; 2]>;

/// How many bytes are of files that are others by now: those keys nobody asks for again.
fn of_others(data: &std::fs::File, known: &HashMap<Key, Place>, is_now: IsNow) -> u64 {
    // (One of each file's, for its name, and how much there is of it.)
    let mut files: HashMap<[u64; 3], (&Key, &Place, u64)> = HashMap::new();
    for (key, place) in known {
        files.entry(key.file()).or_insert((key, place, 0)).2 += place.all() as u64;
    }
    let other = |key: &Key, place: &Place| {
        let mut head = vec![0; HEAD + (place.name as usize).min(1 << 15)];
        let read = matches!(data.seek_read(&mut head, place.at), Ok(n) if n == head.len());
        let name = std::str::from_utf8(&head[HEAD..]).ok().filter(|name| read && head == place.head(key, name));
        name.and_then(is_now).is_some_and(|now| now != key.file()[1..])
    };
    files.values().filter(|(key, place, _)| other(key, place)).map(|(.., bytes)| bytes).sum()
}

/// Whoever found nothing good at `seen` takes only that away: in a full store the texture may have been written over there, and be somewhere else by
/// now, where it is good. (From EngineHook's `Index::remove_if`, `crates/enginehook-cache/src/index.rs`, GPL-3.0-or-later, via Tequila v1.1.0 `ff28a2c1`.)
fn remove_if(known: &mut HashMap<Key, Place>, key: &Key, seen: &Place) -> bool {
    known.get(key) == Some(seen) && known.remove(key).is_some()
}

impl Store {
    /// Deletes the one in this folder.
    pub(super) fn remove(folder: &Path) {
        for name in ["index.bin", "data.bin"] {
            let path = folder.join(name);
            let bytes = path.metadata().map_or(0, |m| m.len());
            match std::fs::remove_file(&path) {
                Ok(()) => tracing::info!("files: no unpacked textures are to be kept: {} is deleted, {} MiB", path.display(), bytes >> 20),
                Err(why) if why.kind() == io::ErrorKind::NotFound => {}
                Err(why) => tracing::warn!("files: {} cannot be deleted: {why}", path.display()),
            }
        }
    }

    /// The one in this folder, with at most so many bytes of data.
    pub(super) fn open(folder: &Path, most: u64, is_now: IsNow) -> io::Result<Store> {
        std::fs::create_dir_all(folder)?;
        const SHARE_READ: u32 = 1;
        // (No second program writes to it. Who only looks at it is soon through.)
        let patience = Patience::of(Duration::from_secs(2));
        let file = |name: &str| OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(SHARE_READ).open(folder.join(name));
        let open = |name: &str| patience.with(|| file(name));
        let (data, index) = (open("data.bin")?, open("index.bin")?);
        let path: Vec<u16> = folder.join("data.bin").as_os_str().encode_wide().chain([0]).collect();
        let start = start();
        let mut known = HashMap::new();
        let mut ends = [START as u64; 2];
        let mut anew = !(begins(&data, &start, &patience)? && begins(&index, &start, &patience)?);
        if !anew {
            let (there, entries) = (data.metadata()?.len(), std::fs::read(folder.join("index.bin"))?);
            let mut whole = 0;
            for entry in entries[START..].chunks_exact(ENTRY) {
                if let Some((key, place)) = Place::of(entry) {
                    let end = place.at.saturating_add(place.all() as u64);
                    // (There may be less than in the last run: the first ones stay.)
                    if end > most && end <= there {
                        break;
                    }
                    if place.at >= START as u64 && end <= there {
                        // (A later one of the same key was written because there was something wrong with the first.)
                        known.insert(key, place);
                        ends[0] = ends[0].max(end);
                    }
                }
                whole += 1;
            }
            ends[1] = (START + whole * ENTRY) as u64;
            let (gone, all) = (of_others(&data, &known, is_now), known.values().map(|place| place.all() as u64).sum::<u64>());
            if gone > all / 2 {
                tracing::info!("files: {} of {} MiB of unpacked textures are of files that are others by now: they are kept anew", gone >> 20, all >> 20);
                anew = true;
            }
        }
        if anew {
            known.clear();
            ends = [START as u64; 2];
            for file in [&data, &index] {
                file.set_len(0)?;
                write_at(file, &start, 0)?;
            }
        }
        // (What the last run did not finish goes, and what is too much.)
        for (file, end) in [(&data, ends[0]), (&index, ends[1])] {
            if file.metadata()?.len() > end {
                file.set_len(end)?;
            }
        }
        tracing::info!("files: {} textures of earlier runs, {} MiB, in {}", known.len(), ends[0] >> 20, folder.display());
        Ok(Store {
            data: File::open(&path, "")?,
            known: RwLock::new(known),
            queue: Mutex::default(),
            more: Condvar::new(),
            files: Mutex::new(Files { room: Room::of(&data), data, index, ends }),
            most,
            folder: folder.to_owned(),
            new: AtomicU64::new(0),
            left: AtomicU64::new(most.saturating_sub(ends[0])),
            full: AtomicBool::new(false),
        })
    }

    /// Puts what was kept for `key` into `out`, and says how many bytes it has.
    pub(super) fn get(&self, key: &Key, name: &str, out: &mut [u8], room: &mut Vec<u8>) -> Option<usize> {
        let place = *self.known.read().unwrap_or_else(|e| e.into_inner()).get(key)?;
        self.at(place, key, name, out, room)
    }

    /// The same, of what lay at `place` when it was looked up. (It may have been written over since.)
    fn at(&self, place: Place, key: &Key, name: &str, out: &mut [u8], room: &mut Vec<u8>) -> Option<usize> {
        let (all, bytes) = (place.all(), place.bytes as usize);
        if room.len() < all {
            room.resize(all, 0);
        }
        let there = &mut room[..all];
        let right = bytes <= out.len()
            && place.name as usize == name.len()
            && self.data.read(place.at, there).is_ok()
            && there[..all - bytes] == place.head(key, name)
            && crc32(0, &there[all - bytes..]) == place.sum;
        if !right {
            remove_if(&mut self.known.write().unwrap_or_else(|e| e.into_inner()), key, &place);
            return None;
        }
        out[..bytes].copy_from_slice(&there[all - bytes..]);
        Some(bytes)
    }

    /// Keeps these for the next time, if there is time to write them.
    pub(super) fn keep(&self, key: Key, name: &str, bytes: &[u8]) {
        if (HEAD + name.len() + bytes.len()) as u64 > self.left.load(Relaxed) {
            if !self.full.swap(true, Relaxed) {
                let most = self.most >> 20;
                tracing::info!("files: unpacked textures have the {most} MiB they may (LARP_DSTORAGE_CACHE_GB): what is not among them is unpacked each time");
            }
            return;
        }
        {
            let mut queue = lock(&self.queue);
            if queue.bytes + bytes.len() > WAITING {
                return;
            }
            queue.bytes += bytes.len();
        }
        let new = New { key, name: name.into(), bytes: bytes.to_vec() };
        lock(&self.queue).new.push_back(new);
        self.more.notify_one();
    }

    /// Writes what is to be kept: what one thread does.
    pub(super) fn work(&self) {
        loop {
            let new: Vec<New> = {
                let mut queue = lock(&self.queue);
                while queue.new.is_empty() {
                    queue = self.more.wait(queue).unwrap_or_else(|e| e.into_inner());
                }
                queue.new.drain(..).collect()
            };
            let bytes: usize = new.iter().map(|new| new.bytes.len()).sum();
            let written = self.write(&new);
            drop(new);
            if let Err(why) = written {
                // (Nothing is taken any more: the bytes that wait stay counted.)
                tracing::warn!("files: nothing more is kept for the next run: {why}");
                lock(&self.queue).bytes = WAITING;
                return;
            }
            lock(&self.queue).bytes -= bytes;
        }
    }

    fn write(&self, new: &[New]) -> io::Result<()> {
        if !roomy(&self.folder) {
            return Err(io::Error::other("there is little room left on the disk"));
        }
        let mut files = lock(&self.files);
        let Files { data, index, ends, room } = &mut *files;
        let mut end = ends[0];
        let (mut entries, mut places, mut keys) = (Vec::new(), Vec::new(), HashSet::new());
        for New { key, name, bytes } in new {
            let place = Place { at: end, name: name.len() as u32, bytes: bytes.len() as u32, sum: crc32(0, bytes) };
            let there = self.known.read().unwrap_or_else(|e| e.into_inner()).contains_key(key) || !keys.insert(*key);
            if there || end + place.all() as u64 > self.most {
                continue;
            }
            room.until(data, end + place.all() as u64);
            write_at(data, &[&place.head(key, name)[..], bytes].concat(), end)?;
            end += place.all() as u64;
            entries.extend_from_slice(&place.entry(key));
            places.push((*key, place));
        }
        write_at(index, &entries, ends[1])?;
        *ends = [end, ends[1] + entries.len() as u64];
        self.left.store(self.most.saturating_sub(end), Relaxed);
        self.new.fetch_add(places.len() as u64, Relaxed);
        self.known.write().unwrap_or_else(|e| e.into_inner()).extend(places);
        Ok(())
    }

    pub(super) fn line(&self) -> String {
        let known = self.known.read().unwrap_or_else(|e| e.into_inner()).len();
        format!("{known} textures kept, {} of them new, {} MiB", self.new.load(Relaxed), lock(&self.files).ends[0] >> 20)
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

#[cfg(test)]
mod remove_if_tests {
    use super::*;

    fn key(i: u32) -> Key {
        let mut key = [3; KEY];
        key[..4].copy_from_slice(&i.to_le_bytes());
        Key(key)
    }

    #[test]
    fn only_what_was_seen_is_taken_away() {
        let (old, good) = (Place { at: 48, name: 6, bytes: 100, sum: 1 }, Place { at: 4800, name: 6, bytes: 100, sum: 1 });
        let mut known = HashMap::from([(key(1), good), (key(2), old)]);
        // One that is elsewhere by now, and one of other bytes in the same place.
        assert!(!remove_if(&mut known, &key(1), &old) && !remove_if(&mut known, &key(1), &Place { sum: 2, ..good }));
        assert_eq!(known.get(&key(1)), Some(&good));
        assert!(remove_if(&mut known, &key(2), &old));
        assert!(!remove_if(&mut known, &key(2), &old), "it is gone already");
        assert_eq!(known.len(), 1);
    }
}
