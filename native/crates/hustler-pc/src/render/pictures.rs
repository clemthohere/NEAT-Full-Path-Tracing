//! What the window shows, as files (PNG) for whoever asks: the test scenes ([`crate::scene`]).
//!
//! A *film* is every frame of a stretch, none left out: what flashes for a single frame is in no picture that is asked for now and then. Its frames
//! are half as wide and as high as the window, and lie in one file row by row: first the top row of each frame, one below the other, then the second
//! row of each. So what stands still makes columns and packs well, and what flashes is a stripe across them (`tools/films.py` takes them apart). Beside
//! it lies what rays could hit in those frames ([`film_list`]), so that a shadow that goes can be told from a thing that was gone. What comes and
//! stays is as well seen in every fourth frame, and that way a film lasts for a whole street (`every`).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};

use zlib_rs::crc32::crc32;

use super::frames;

/// So many frames later than it was asked for a picture is taken: the ones before are on their way, without what the engine does now.
const LATER: u64 = 3;

struct Wish {
    path: PathBuf,
    /// The first frame it may be of.
    from: u64,
    /// So many frames of it are still to be taken, one of how many.
    left: u32,
    every: u64,
    film: Option<Film>,
    done: Option<Result<(), String>>,
}

impl Wish {
    fn wants(&self, n: u64) -> bool {
        self.left != 0 && self.from <= n && (n - self.from).is_multiple_of(self.every)
    }

    /// Whether the lists recorded now are those of a frame it wants. (That one is shown next.)
    fn wants_lists(&self, so_far: u64) -> bool {
        self.left != 0 && self.film.is_some() && (self.every == 1 || (so_far + 1) % self.every == self.from % self.every)
    }
}

/// The frames of a film so far, each at its place, and what rays could hit meanwhile.
struct Film {
    frames: Vec<Option<Vec<u8>>>,
    size: [u32; 2],
    lists: Vec<u8>,
}

/// Frames of a film at the most (they are kept in memory until the last one is there).
pub const FILM_MOST: u32 = 120;

/// A film is being taken.
static FILMS: AtomicBool = AtomicBool::new(false);

static WISHES: Mutex<Vec<Wish>> = Mutex::new(Vec::new());

fn wishes() -> MutexGuard<'static, Vec<Wish>> {
    WISHES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Wants the window's picture as it will be a few frames from now, as the file `path`. Which frame that is. (Asked for the same file again, the wish
/// before is forgotten.)
pub fn want(path: &Path) -> u64 {
    wish(path, 1, 1, None)
}

/// Wants a film of so many frames, from the same one on, each of them or one of so many.
pub fn film(path: &Path, frames: u32, every: u32) -> u64 {
    let frames = frames.clamp(1, FILM_MOST);
    let from = wish(path, frames, every.max(1), Some(Film { frames: (0..frames).map(|_| None).collect(), size: [0; 2], lists: Vec::new() }));
    FILMS.store(true, Relaxed);
    from
}

fn wish(path: &Path, left: u32, every: u32, film: Option<Film>) -> u64 {
    let from = frames::so_far() + LATER;
    let mut all = wishes();
    all.retain(|w| w.path != path);
    all.push(Wish { path: path.to_owned(), from, left, every: every.into(), film, done: None });
    from
}

/// How it went with the picture for `path`: said once, and nothing before the file is written.
pub fn there(path: &Path) -> Option<Result<(), String>> {
    let mut all = wishes();
    let i = all.iter().position(|w| w.path == path && w.done.is_some())?;
    all.remove(i).done
}

/// Whether somebody waits for frame `n`.
pub(super) fn wanted(n: u64) -> bool {
    wishes().iter().any(|w| w.wants(n))
}

/// Whether the frames are only wanted for a film: then nobody stands still for one.
pub(super) fn only_films(n: u64) -> bool {
    filming() && wishes().iter().filter(|w| w.wants(n)).all(|w| w.film.is_some())
}

/// Whether a film is being taken.
#[inline]
pub(super) fn filming() -> bool {
    FILMS.load(Relaxed)
}

/// What rays can hit from now on: the engine's instances for the structure at `to`, as it describes them (64 bytes each). In the file each list
/// has 24 bytes in front: the frames shown so far, `to`, and the bytes that follow.
pub(super) fn film_list(to: u64, instances: &[u8]) {
    let so_far = frames::so_far();
    if let Some(w) = wishes().iter_mut().find(|w| w.wants_lists(so_far)) {
        let (from, every) = (w.from, w.every);
        let Some(film) = w.film.as_mut() else { return };
        if film.lists.is_empty() {
            film.list(so_far, Note::Film as u64, &note(&[from, every]));
        }
        film.list(so_far, to, instances);
    }
}

impl Film {
    fn list(&mut self, so_far: u64, to: u64, instances: &[u8]) {
        for word in [so_far, to, instances.len() as u64] {
            self.lists.extend(word.to_le_bytes());
        }
        self.lists.extend(instances);
    }
}

/// What else is told between a film's lists, where a list says the address it is for: up to eight words of 64 bits.
#[derive(Clone, Copy)]
pub(super) enum Note {
    /// Lists are recorded: in which of the rays' frames, where the materials' records are and how many, by their view, and by the engine's own word.
    Records = 1,
    /// A leaf that moves did not have the records its micromaps are of: its entry, structure, record, the frame of the rays, and how often by now.
    Others = 2,
    /// The sun's rays are recorded: the frame of the rays, where they look for the records, and in which slot.
    Sun = 3,
    /// In front of all others: the film's first frame, counted as those a list has in front, and one of how many it has.
    Film = 4,
}

pub(super) fn film_note(kind: Note, words: &[u64]) {
    film_list(kind as u64, &note(words));
}

fn note(words: &[u64]) -> Vec<u8> {
    let mut all = [0u64; 8];
    all.iter_mut().zip(words).for_each(|(to, word)| *to = *word);
    all.map(u64::to_le_bytes).concat()
}

/// Frame `n`: `picture` gives its size and its texels (red, green, blue), or why there is none of it.
pub(super) fn give(n: u64, picture: impl FnOnce() -> Result<([u32; 2], Vec<u8>), String> + Send + 'static) {
    // (Which place it has in each.)
    let paths: Vec<_> = {
        let mut all = wishes();
        let of = all.iter_mut().filter(|w| w.wants(n)).map(|w| {
            w.left -= 1;
            (w.path.clone(), w.film.as_ref().map(|f| f.frames.len() - 1 - w.left as usize))
        });
        of.collect()
    };
    // (Packing it takes longer than a frame.)
    let write = move || {
        let picture = picture();
        for (path, place) in paths {
            match place {
                None => told(&path, picture.as_ref().map_err(Clone::clone).and_then(|(size, texels)| kept(&path, &png(*size, texels, false)))),
                Some(place) => {
                    let small = picture.as_ref().map(|(size, texels)| halved(*size, texels)).map_err(Clone::clone);
                    if let Some(film) = put(&path, place, small) {
                        let lists = if film.lists.is_empty() { Ok(()) } else { kept(&path.with_extension("rays"), &film.lists) };
                        let (size, texels) = row_by_row(film);
                        told(&path, lists.and_then(|()| kept(&path, &png(size, &texels, true))));
                    }
                }
            }
        }
    };
    // (Without a thread nobody hears of it, and who waits gives up by itself.)
    if let Err(e) = std::thread::Builder::new().name("pc-picture".into()).spawn(write) {
        tracing::warn!("PC renderer: a picture of the window: {e}");
    }
}

fn kept(path: &Path, file: &[u8]) -> Result<(), String> {
    std::fs::write(path, file).map_err(|e| e.to_string())
}

fn told(path: &Path, done: Result<(), String>) {
    if let Some(w) = wishes().iter_mut().find(|w| w.path == path && w.left == 0) {
        w.done = Some(done);
    }
}

/// A frame of a film. The last one that comes gives the whole film. (The threads that make them small may overtake each other.)
fn put(path: &Path, place: usize, frame: Result<([u32; 2], Vec<u8>), String>) -> Option<Film> {
    let mut all = wishes();
    let film = all.iter_mut().find(|w| w.path == path)?.film.as_mut()?;
    match frame {
        Ok((size, texels)) if film.size == [0; 2] || film.size == size => {
            film.size = size;
            film.frames[place] = Some(texels);
        }
        other => {
            let why = other.err().unwrap_or("the window changed its size during a film".into());
            if let Some(w) = all.iter_mut().find(|w| w.path == path) {
                (w.left, w.film, w.done) = (0, None, Some(Err(why)));
            }
            FILMS.store(all.iter().any(|w| w.film.is_some()), Relaxed);
            return None;
        }
    }
    if film.frames.iter().any(Option::is_none) {
        return None;
    }
    let whole = all.iter_mut().find(|w| w.path == path)?.film.take();
    FILMS.store(all.iter().any(|w| w.film.is_some()), Relaxed);
    whole
}

/// All frames of a film as one picture: the first row of each, then the second of each.
fn row_by_row(film: Film) -> ([u32; 2], Vec<u8>) {
    let [width, height] = film.size;
    let frames: Vec<Vec<u8>> = film.frames.into_iter().flatten().collect();
    let row = 3 * width as usize;
    let mut texels = Vec::with_capacity(frames.len() * row * height as usize);
    for y in 0..height as usize {
        frames.iter().for_each(|f| texels.extend_from_slice(&f[y * row..][..row]));
    }
    ([width, height * frames.len() as u32], texels)
}

/// Half as wide and as high: each texel the mean of four.
fn halved([width, height]: [u32; 2], texels: &[u8]) -> ([u32; 2], Vec<u8>) {
    let ([w, h], row) = ([width as usize / 2, height as usize / 2], 3 * width as usize);
    let mut small = Vec::with_capacity(3 * w * h);
    for pair in texels.chunks_exact(2 * row).take(h) {
        let (one, two) = pair.split_at(row);
        for (a, b) in one.chunks_exact(6).zip(two.chunks_exact(6)).take(w) {
            small.extend((0..3).map(|c| ((u16::from(a[c]) + u16::from(a[c + 3]) + u16::from(b[c]) + u16::from(b[c + 3]) + 2) / 4) as u8));
        }
    }
    ([w as u32, h as u32], small)
}

/// A picture of eight bits a colour as a PNG file. `alike`: each row is told by what is other than in the one above it.
fn png([width, height]: [u32; 2], texels: &[u8], alike: bool) -> Vec<u8> {
    let mut rows = Vec::with_capacity(texels.len() + height as usize);
    let mut above: Option<&[u8]> = None;
    for row in texels.chunks_exact(3 * width.max(1) as usize) {
        match above.filter(|_| alike) {
            Some(above) => {
                rows.push(2);
                rows.extend(row.iter().zip(above).map(|(a, b)| a.wrapping_sub(*b)));
            }
            None => {
                rows.push(0);
                rows.extend_from_slice(row);
            }
        }
        above = Some(row);
    }
    let mut packed = vec![0; zlib_rs::compress_bound(rows.len())];
    let (packed, _) = zlib_rs::compress_slice(&mut packed, &rows, zlib_rs::DeflateConfig::new(3));
    let head = [&width.to_be_bytes()[..], &height.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, data) in [(b"IHDR", &head[..]), (b"IDAT", packed), (b"IEND", &[])] {
        file.extend((data.len() as u32).to_be_bytes());
        let from = file.len();
        file.extend(name);
        file.extend(data);
        let sum = crc32(0, &file[from..]);
        file.extend(sum.to_be_bytes());
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (The wishes are everybody's.)
    static ALONE: Mutex<()> = Mutex::new(());

    #[test]
    fn a_picture_is_written_for_who_asked_and_told_once() {
        let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = std::env::temp_dir().join(format!("hustler-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (one, two, nowhere) = (folder.join("one.png"), folder.join("two.png"), folder.join("no such folder").join("three.png"));
        let from = want(&one);
        assert_eq!((want(&two), want(&nowhere)), (from, from));
        assert!(!wanted(from - 1) && wanted(from) && wanted(from + 9));
        let texels: Vec<u8> = (0..3 * 5 * 4).map(|i| i * 4).collect();
        give(from - 1, || Err("nobody waits for this one".into()));
        let these = texels.clone();
        give(from + 1, move || Ok(([5, 4], these)));
        assert!(!wanted(from + 9), "it is taken once");
        let wait = |path: &Path| (0..2000).find_map(|_| there(path).or_else(|| (std::thread::sleep(std::time::Duration::from_millis(5)), None).1)).unwrap();
        assert_eq!((wait(&one), wait(&two)), (Ok(()), Ok(())));
        assert!(wait(&nowhere).is_err());
        assert!(there(&one).is_none());
        let file = std::fs::read(&one).unwrap();
        assert_eq!(file, std::fs::read(&two).unwrap());
        // Its parts, each with its sum; the rows are what was given.
        let word = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
        let (mut at, mut parts) = (8, Vec::new());
        while at < file.len() {
            let len = word(at) as usize;
            assert_eq!(word(at + 8 + len), crc32(0, &file[at + 4..at + 8 + len]));
            parts.push((String::from_utf8_lossy(&file[at + 4..at + 8]).into_owned(), at + 8, len));
            at += 12 + len;
        }
        assert_eq!(parts.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["IHDR", "IDAT", "IEND"]);
        assert_eq!((word(parts[0].1), word(parts[0].1 + 4)), (5, 4));
        let mut rows = vec![0; 1000];
        let (rows, _) = zlib_rs::decompress_slice(&mut rows, &file[parts[1].1..][..parts[1].2], zlib_rs::InflateConfig::default());
        let want: Vec<u8> = texels.chunks(15).flat_map(|row| [&[0], row].concat()).collect();
        assert_eq!(rows, want);
        // A frame there is no picture of.
        let from = want_again(&one);
        give(from, || Err("no such format".into()));
        assert_eq!(wait(&one), Err("no such format".into()));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_film_has_every_frame_in_its_order_and_what_rays_could_hit() {
        let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = std::env::temp_dir().join(format!("hustler-film-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("film.png");
        let from = film(&path, 3, 1);
        assert!(filming() && wanted(from) && only_films(from));
        film_list(0x1234, &[7; 64]);
        film_note(Note::Sun, &[1, 2, 3]);
        for n in 0..3u8 {
            // (The first ones take the longest.)
            give(from + u64::from(n), move || {
                std::thread::sleep(std::time::Duration::from_millis(40 * u64::from(2 - n)));
                Ok(([4, 2], vec![n; 3 * 4 * 2]))
            });
        }
        assert!(!wanted(from + 3), "three and no more");
        let done = (0..2000).find_map(|_| there(&path).or_else(|| (std::thread::sleep(std::time::Duration::from_millis(5)), None).1)).unwrap();
        assert_eq!(done, Ok(()));
        let rows: Vec<u8> = (0..3).flat_map(|n| vec![n; 3 * 2]).collect();
        assert_eq!(std::fs::read(&path).unwrap(), png([2, 3], &rows, true));
        let two = Film { frames: vec![Some(vec![1, 1, 1, 2, 2, 2]), Some(vec![3, 3, 3, 4, 4, 4])], size: [1, 2], lists: Vec::new() };
        assert_eq!(row_by_row(two), ([1, 4], vec![1, 1, 1, 3, 3, 3, 2, 2, 2, 4, 4, 4]));
        let lists = std::fs::read(path.with_extension("rays")).unwrap();
        assert_eq!((lists.len(), &lists[8..48]), (3 * 88, &[4u64, 64, from, 1, 0].map(u64::to_le_bytes).concat()[..]));
        let lists = &lists[88..];
        assert_eq!((&lists[8..24], &lists[24..88]), (&[0x1234u64.to_le_bytes(), 64u64.to_le_bytes()].concat()[..], &[7; 64][..]));
        assert_eq!(&lists[96..144], [3u64, 64, 1, 2, 3, 0].map(u64::to_le_bytes).concat());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(halved([3, 2], &[0, 10, 20, 4, 10, 20, 99, 99, 99, 0, 10, 20, 5, 11, 21, 99, 99, 99]), ([1, 1], vec![2, 10, 20]));
    }

    #[test]
    fn a_film_can_have_one_frame_of_four() {
        let film = Film { frames: vec![None; 2], size: [0; 2], lists: Vec::new() };
        let mut w = Wish { path: PathBuf::new(), from: 10, left: 2, every: 4, film: Some(film), done: None };
        assert_eq!((0..20).filter(|&n| w.wants(n)).collect::<Vec<_>>(), [10, 14, 18]);
        // (The lists of frame 10 are recorded while the ninth is the last one shown.)
        assert_eq!((8..20).filter(|&n| w.wants_lists(n)).collect::<Vec<_>>(), [9, 13, 17]);
        w.left = 0;
        assert!(!w.wants(14) && !w.wants_lists(13));
    }

    fn want_again(path: &Path) -> u64 {
        want(path);
        want(path)
    }
}
