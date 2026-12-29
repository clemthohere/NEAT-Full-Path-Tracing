// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! The journal: what each session was like, read from the log that the game writes while the launcher is closed. The log grows by megabytes an hour;
//! what the journal keeps of a session is a few hundred bytes, so the log can start anew and the journal goes on.
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    config::LaunchOptions,
    settings::{self, Values},
};

/// Sessions that are kept, and points of each one's curve.
const KEPT: usize = 120;
const POINTS: usize = 90;
/// With fewer draws a frame than this a menu or a loading screen is shown. (Those have about ten, the world has thousands.)
const WORLD: u32 = 1000;
/// So long after the world appears it still loads, and counts for nothing (seconds).
const ARRIVES: f64 = 15.0;
/// A session without so much play is left out, unless it broke off (seconds).
const LEAST: u32 = 30;
/// At this size the log starts anew; the one before is kept beside it.
const FULL: u64 = 16 << 20;
/// Grows when more of a log is understood: what an older journal has is read again then.
const READS: u32 = 2;

const PLAY: &str = "[launcher] Play \u{2022}";
const TOLD: &str = "[launcher] session ";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum End {
    #[default]
    Ended,
    /// The graphics card stopped answering.
    Card,
    Crash,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    /// In milliseconds since 1970: also what a session is known by.
    pub began: u64,
    /// How long it was, and how much of that in the world (seconds).
    pub seconds: u32,
    pub played: u32,
    /// Frames that the game drew a second, and the same by what 99 of 100 frames stay within.
    pub fps: f32,
    pub low: f32,
    /// The longest frame (milliseconds), and how many took over one and a half times as long as usual.
    pub longest: f32,
    pub long_frames: Option<u32>,
    /// The part of the time in which the card had work, where the log says it.
    pub card: Option<f32>,
    /// The card's memory: the most in use, how much there is, and the most beside it in the PC's (MB).
    pub memory: Option<[u32; 3]>,
    /// Frames a second over the time in the world.
    pub curve: Vec<f32>,
    pub end: End,
    /// What was set: of the game's settings all that were not left to it, of the launcher's what differed from its defaults (unknown in older logs).
    pub settings: Values,
    pub launch: Option<Map<String, Value>>,
    /// Played with the native program of before Hustler, whose figures say little about today's.
    pub older: bool,
}

/// What the launcher writes into the log before a session.
#[derive(Serialize, Deserialize)]
struct Told {
    at: u64,
    launch: Map<String, Value>,
    settings: Values,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    /// Where in the log the last session begins, and how long the log was.
    from: u64,
    size: u64,
    reads: u32,
    sessions: Vec<Session>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn book_path(base: &Path) -> PathBuf {
    base.join("sessions.json")
}

fn log_path(base: &Path) -> PathBuf {
    base.join("logs").join("launcher.log")
}

/// The log that was full.
fn log_before(base: &Path) -> PathBuf {
    log_path(base).with_file_name("launcher-before.log")
}

/// The line with which a session's settings get into the log.
pub fn told(launch: &LaunchOptions, settings: Values) -> Result<String> {
    let (Value::Object(all), Value::Object(own)) = (serde_json::to_value(launch)?, serde_json::to_value(LaunchOptions::default())?) else {
        anyhow::bail!("launch options are an object");
    };
    let launch = all.into_iter().filter(|(key, value)| own.get(key) != Some(value)).collect();
    let mut settings: Values = settings.into_iter().filter(|(_, value)| value != "default").collect();
    // (Its default was another once: a session that says nothing of it had none.)
    settings.entry("path_tracing".into()).or_insert_with(|| "normal".into());
    Ok(format!("{TOLD}{}", serde_json::to_string(&Told { at: now(), launch, settings })?))
}

/// All sessions there are, the oldest first: those kept, and what the log has since.
pub fn read(base: &Path) -> Result<Vec<Session>> {
    let path = book_path(base);
    let text = settings::read_optional(&path)?;
    let mut book: Book = match serde_json::from_str(&text) {
        Ok(book) => book,
        Err(_) => {
            // (Written anew from the log below. A text that is no journal is kept.)
            if !text.is_empty() {
                settings::keep_copy(&path, "broken")?;
            }
            Book::default()
        }
    };
    let log = log_path(base);
    let size = fs::metadata(&log).map_or(0, |log| log.len());
    let again = book.reads < READS;
    if size == book.size && !again {
        return Ok(book.sessions);
    }
    let part = |log: &Path, from: u64| {
        let mut file = File::open(log).with_context(|| format!("Reading {}", log.display()))?;
        file.seek(SeekFrom::Start(from))?;
        sessions(BufReader::with_capacity(1 << 16, file), from)
    };
    let before = log_before(base);
    let mut found = if again && before.exists() { part(&before, 0)?.1 } else { Vec::new() };
    let mut last = 0;
    if size > 0 {
        let more = part(&log, if again || size < book.size { 0 } else { book.from })?;
        last = more.0;
        found.extend(more.1);
    }
    for one in found {
        match book.sessions.iter_mut().find(|kept| kept.began == one.began) {
            Some(kept) => *kept = one,
            None => book.sessions.push(one),
        }
    }
    book.sessions.sort_by_key(|one| one.began);
    let over = book.sessions.len().saturating_sub(KEPT);
    book.sessions.drain(..over);
    (book.from, book.size, book.reads) = (last, size, READS);
    settings::atomic_write(&path, serde_json::to_string(&book)?.as_bytes())?;
    Ok(book.sessions)
}

/// Before a session: a log that is full starts anew, once the journal has read it.
pub fn turn(base: &Path) -> Result<()> {
    let log = log_path(base);
    if fs::metadata(&log).map_or(0, |log| log.len()) < FULL {
        return Ok(());
    }
    read(base)?;
    fs::rename(&log, log_before(base))?;
    let path = book_path(base);
    let mut book: Book = serde_json::from_str(&settings::read_optional(&path)?)?;
    (book.from, book.size) = (0, 0);
    settings::atomic_write(&path, serde_json::to_string(&book)?.as_bytes())
}

/// The sessions of a log that is read from `at` on, and where the last of them begins.
fn sessions(mut log: impl BufRead, mut at: u64) -> Result<(u64, Vec<Session>)> {
    let (mut found, mut open, mut last, mut bytes) = (Vec::new(), None::<Reader>, at, Vec::new());
    loop {
        bytes.clear();
        let read = log.read_until(b'\n', &mut bytes)?;
        if read == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&bytes);
        let line = line.trim_end();
        if line.starts_with(PLAY) {
            found.extend(open.replace(Reader::default()).and_then(Reader::done));
            last = at;
        } else if let Some(open) = &mut open {
            open.line(line);
        }
        at += read as u64;
    }
    found.extend(open.and_then(Reader::done));
    Ok((last, found))
}

/// Some seconds of play in the world.
struct Piece {
    /// Since the world appeared, and how long it is (seconds).
    after: f64,
    seconds: f64,
    fps: f64,
    /// What 99 of 100 of its frames stay within, and the longest (milliseconds).
    within: f64,
    longest: f64,
    long: Option<u32>,
    empty: Option<f64>,
}

/// Reads one session, line by line.
#[derive(Default)]
struct Reader {
    session: Session,
    first: Option<u64>,
    last: u64,
    world: f64,
    pieces: Vec<Piece>,
    /// What the lines before the rate said of the same seconds: how long the card had nothing to do in a frame, and the times of its frames.
    empty: Option<f64>,
    times: Option<(f64, f64, Option<u32>)>,
}

impl Reader {
    fn line(&mut self, line: &str) {
        let line = line.strip_prefix("[stderr] ").or_else(|| line.strip_prefix("[stdout] ")).unwrap_or(line);
        if let Some(told) = line.strip_prefix(TOLD) {
            if let Ok(told) = serde_json::from_str::<Told>(told) {
                self.session.began = told.at;
                self.session.settings = told.settings;
                self.session.launch = Some(told.launch);
            }
            return;
        }
        if self.session.launch.is_none()
            && let Some((_, list)) = line.strip_prefix("settings ").and_then(|line| line.split_once(" options set: "))
        {
            // (`...; not in this program yet: ...` were set as well.)
            let list = list.replace("; not in this program yet: ", ", ");
            self.session.settings = list.split(", ").filter_map(|one| one.split_once('=')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect();
        }
        if line.contains("host GPU device removed") || line.starts_with("larp: host GPU failure") {
            self.session.end = End::Card;
        } else if self.session.end == End::Ended
            && (line.starts_with("larp: unhandled exception") || line.starts_with("the game gave up, at ") || line.contains(" panicked at "))
        {
            self.session.end = End::Crash;
        }
        let Some(time) = line.split_once(' ').and_then(|(time, _)| moment(time)) else { return };
        self.first.get_or_insert(time);
        self.last = self.last.max(time);
        if let Some(rest) = after(line, "graphics queue stood empty ") {
            self.empty = number(rest);
        } else if let Some(rest) = after(line, "larp_gpu::host: times between presents over ") {
            let part = |name| after(rest, name).and_then(number);
            // (Only today's says how many were long.)
            let long = rest.rsplit_once("; ").and_then(|(_, rest)| number(rest)).map(|long| long as u32);
            self.times = part(" 99th ").zip(part("longest ")).map(|(within, longest)| (within, longest, long));
        } else if let Some(rest) = after(line, "larp_gpu::host: card memory: the card's own in use ") {
            let own = number(rest);
            let room = after(rest, "budget of ").and_then(number);
            let beside = after(rest, "shared with the card in use ").and_then(number);
            if let (Some(own), Some(room), Some(beside)) = (own, room, beside) {
                let [most, _, most_beside] = self.session.memory.unwrap_or_default();
                self.session.memory = Some([most.max(own as u32), room as u32, most_beside.max(beside as u32)]);
            }
        } else if let Some(rest) = after(line, "larp_gpu::host: ") {
            self.rate(rest);
        }
    }

    /// `30.4 fps, 32.9 ms/frame, 6161 draws/frame`, which ends what is said of some seconds. (The program before Hustler had more between the last two.)
    fn rate(&mut self, line: &str) {
        let Some((fps, rest)) = line.split_once(" fps, ") else { return };
        let draws = rest.split_once(" draws/frame").and_then(|(rest, _)| number(rest.rsplit(' ').next()?));
        let (Some(fps), Some(draws)) = (number(fps), draws) else { return };
        let (times, empty) = (self.times.take(), self.empty.take());
        let Some((within, longest, long)) = times else { return };
        if draws < f64::from(WORLD) || fps <= 0.0 {
            return;
        }
        // (The log says a rate every five seconds. What a piece was, its neighbours in time say no better.)
        let seconds = 5.0;
        self.pieces.push(Piece { after: self.world, seconds, fps, within, longest, long, empty });
        self.world += seconds;
    }

    /// The session, if it was one worth keeping.
    fn done(self) -> Option<Session> {
        let mut session = self.session;
        if session.began == 0 {
            session.began = self.first?;
        }
        session.seconds = (self.last.saturating_sub(self.first.unwrap_or(self.last)) / 1000) as u32;
        session.played = self.world as u32;
        if session.played < LEAST && session.end == End::Ended {
            return None;
        }
        let pieces: Vec<_> = self.pieces.iter().filter(|piece| piece.after >= ARRIVES).collect();
        let all: f64 = pieces.iter().map(|piece| piece.seconds).sum();
        if all > 0.0 {
            // (Means over frames: of the rate that is the time's.)
            let frames: f64 = pieces.iter().map(|piece| piece.fps * piece.seconds).sum();
            let mean = |of: &dyn Fn(&Piece) -> f64| pieces.iter().map(|piece| of(piece) * piece.fps * piece.seconds).sum::<f64>() / frames;
            session.fps = (frames / all) as f32;
            session.low = (1000.0 / mean(&|piece| piece.within)) as f32;
            session.longest = pieces.iter().map(|piece| piece.longest).fold(0.0, f64::max) as f32;
            session.long_frames = pieces.iter().map(|piece| piece.long).sum();
            session.older = session.long_frames.is_none();
            let known: Vec<_> = pieces.iter().filter_map(|piece| Some((piece.empty? * piece.fps / 1000.0, piece.seconds))).collect();
            let time: f64 = known.iter().map(|(_, seconds)| seconds).sum();
            if time > 0.0 {
                let empty = known.iter().map(|(part, seconds)| part * seconds).sum::<f64>() / time;
                session.card = Some((1.0 - empty).clamp(0.0, 1.0) as f32);
            }
            let each = pieces.len().div_ceil(POINTS);
            let point = |some: &[&Piece]| (some.iter().map(|piece| piece.fps).sum::<f64>() / some.len() as f64 * 10.0).round() as f32 / 10.0;
            session.curve = pieces.chunks(each).map(point).collect();
        }
        Some(session)
    }
}

fn after<'a>(text: &'a str, words: &str) -> Option<&'a str> {
    text.find(words).map(|at| &text[at + words.len()..])
}

/// The number that a text begins with.
fn number(text: &str) -> Option<f64> {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    text[..end].trim_end_matches('.').parse().ok()
}

/// `2026-12-26T11:38:41.726463Z` in milliseconds since 1970.
fn moment(text: &str) -> Option<u64> {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[10] != b'T' || bytes.last() != Some(&b'Z') {
        return None;
    }
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    // (Days of the civil calendar: years that begin in March end with the leap day.)
    let (y, m) = if month > 2 { (year, month - 3) } else { (year.checked_sub(1)?, month + 9) };
    let days = (365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day).checked_sub(719_469)?;
    let millis = text.get(20..23).and_then(|part| part.parse::<u64>().ok()).unwrap_or(0);
    Some((((days * 24 + part(11, 13)?) * 60 + part(14, 16)?) * 60 + part(17, 19)?) * 1000 + millis)
}

/// A setup of the player's: a name, and what it sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Setup {
    pub name: String,
    pub launch: Map<String, Value>,
    pub settings: Values,
}

fn setups_path(base: &Path) -> PathBuf {
    base.join("setups.json")
}

pub fn load_setups(base: &Path) -> Result<Vec<Setup>> {
    let path = setups_path(base);
    let text = settings::read_optional(&path)?;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&text).with_context(|| format!("Reading {}", path.display()))
}

pub fn save_setups(base: &Path, setups: &[Setup]) -> Result<()> {
    ensure!(setups.len() <= 40, "There is room for 40 setups. Delete one first.");
    for setup in setups {
        ensure!(!setup.name.trim().is_empty() && setup.name.chars().count() <= 40, "Give the setup a name of at most 40 letters");
    }
    if load_setups(base).is_err() {
        settings::keep_copy(&setups_path(base), "broken")?;
    }
    settings::atomic_write(&setups_path(base), serde_json::to_string_pretty(setups)?.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// Some seconds as the native program says them.
    fn seconds(second: u32, fps: f64, draws: u32, empty: f64) -> String {
        let at = format!("2026-12-26T11:{:02}:{:02}.500000Z  INFO", second / 60, second % 60);
        let ms = 1000.0 / fps;
        format!(
            "{at} hustler_pc::render::frames: {fps:.1} fps, {ms:.1} ms a frame, the longest 43.8 ms; 10359 of 15235 MiB on the card, 1830 beside it\n\
             {at} hustler_pc::render::frames: game ticks, paced by the driver: 152 hand-overs; 22.66 ms waited before a tick; then the update thread stood 0.01 ms \
             for the render thread, and the render thread 19.52 ms for the update thread (over 1 ms in 152) and 0.29 ms for the card; the card's graphics queue stood \
             empty {empty:.2} ms, had 0.95 ms left to run at a frame's tightest submission (152 frames), and was through with a frame 49.87 ms after its tick began\n\
             {at} larp_gpu::host: times between presents over 152 frames: shortest 31.2 ms, median 32.7, 95th percentile 34.9, 99th {:.1}, longest 43.8; 2 took over 1.5 times the median\n\
             {at} larp_gpu::host: {fps:.1} fps, {ms:.1} ms/frame, {draws} draws/frame\n\
             {at} larp_gpu::host: card memory: the card's own in use {} MB of a budget of 15235 MB, the PC's shared with the card in use 1830 MB\n",
            ms * 1.25,
            10_000 + second
        )
    }

    fn session(fps: f64) -> String {
        let mut text = format!("{PLAY} C:\\NEAT\\neat.exe\n[launcher] Game started; closing launcher to free memory.\n");
        text += "console        Xbox Series X\n";
        text += "settings       C:\\Data\\settings.ini: 3 of 121 options set: frame_rate=60, upscaler=dlss; not in this program yet: beer_rr=on\n";
        // (A menu, then the world: the first of it is still loading.)
        text += &seconds(0, 60.0, 13, 10.0);
        text += &(1..=3).map(|n| seconds(n * 5, 12.0, 6000, 0.0)).collect::<String>();
        text + &(4..=13).map(|n| seconds(n * 5, fps, 6000, 5.0)).collect::<String>()
    }

    fn all(text: &str) -> (u64, Vec<Session>) {
        sessions(text.as_bytes(), 0).unwrap()
    }

    #[test]
    fn a_session_is_what_the_log_says_of_the_world() {
        let (last, found) = all(&session(40.0));
        assert_eq!((last, found.len()), (0, 1));
        let one = &found[0];
        assert_eq!((one.began, one.seconds, one.played, one.end), (1_798_282_800_500, 65, 65, End::Ended));
        assert_eq!((one.fps, one.low.round(), one.longest, one.long_frames), (40.0, 32.0, 43.8, Some(20)));
        assert_eq!((one.card, one.memory), (Some(0.8), Some([10_065, 15_235, 1830])));
        assert_eq!((one.curve.as_slice(), &one.launch), ([40.0; 10].as_slice(), &None));
        assert_eq!(one.settings, Values::from([("frame_rate", "60"), ("upscaler", "dlss"), ("beer_rr", "on")].map(|(k, v)| (k.to_owned(), v.to_owned()))));
    }

    #[test]
    fn sessions_of_the_program_before_hustler_count_too() {
        let seconds = |second: u32, fps: &str, draws: u32| {
            let at = format!("2026-12-15T13:{:02}:{:02}.766026Z  INFO larp_gpu::host:", second / 60, second % 60);
            format!(
                "{at} times between presents over 130 frames: shortest 36.6 ms, median 39.4, 95th percentile 41.6, 99th 40.0, longest 43.3; change from one to \
                 the next: median 0.6 ms, 95th percentile 2.1, largest 2.6; total interval 5131613 us\n\
                 {at} {fps} fps, 38.0 ms/frame (4.8 ms preparing: copies 0.0 ms 1.0 MB; 10.0 ms on the GPU; 0.0 ms copying back 0.0 MB), {draws} draws/frame; \
                 dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions; window totals missing_draws=0 missing_indirect=0\n"
            )
        };
        let text = format!("{PLAY} x\n{}", (0..12).map(|n| seconds(n * 5, "26.3", if n < 2 { 13 } else { 4104 })).collect::<String>());
        let (_, found) = all(&text);
        assert_eq!((found.len(), found[0].played, found[0].fps, found[0].low.round()), (1, 50, 26.3, 25.0));
        assert_eq!((found[0].longest, found[0].long_frames, found[0].older, all(&session(40.0)).1[0].older), (43.3, None, true, false));

        // A journal that did not understand them yet reads what there is once more, the full log too, and has nothing twice.
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        fs::create_dir(base.join("logs")).unwrap();
        fs::write(log_before(base), &text).unwrap();
        fs::write(log_path(base), session(40.0)).unwrap();
        let old = Book { size: session(40.0).len() as u64, sessions: all(&session(40.0)).1, ..Default::default() };
        fs::write(book_path(base), serde_json::to_string(&old).unwrap()).unwrap();
        let now = read(base).unwrap();
        assert_eq!(now.iter().map(|one| one.fps).collect::<Vec<_>>(), [26.3, 40.0]);
        // From then on only what is new. A log that was deleted takes nothing with it.
        fs::remove_file(log_before(base)).unwrap();
        assert_eq!(read(base).unwrap(), now);
        fs::remove_file(log_path(base)).unwrap();
        assert_eq!(read(base).unwrap(), now);
    }

    #[test]
    fn what_broke_off_is_kept_however_short() {
        let begun = format!("{PLAY} x\n2026-12-26T11:00:00.000000Z  INFO a: b\n");
        assert_eq!(all(&begun).1, []);
        let lost = begun.clone() + "2026-12-26T11:00:09.000000Z ERROR hustler_pc::system::ending: host GPU device removed: hung\nlarp: host GPU failure: hung\n";
        assert_eq!(all(&lost).1.iter().map(|one| (one.end, one.seconds)).collect::<Vec<_>>(), [(End::Card, 9)]);
        let broke = begun + "larp: unhandled exception 0xC0000005 at +0x10\n";
        assert_eq!(all(&broke).1[0].end, End::Crash);
    }

    #[test]
    fn the_launcher_says_what_was_set() {
        let launch = LaunchOptions { anisotropy: 8, ..Default::default() };
        let settings = Values::from([("upscaler", "dlss"), ("taa", "default")].map(|(k, v)| (k.to_owned(), v.to_owned())));
        let line = told(&launch, settings).unwrap();
        let text = session(40.0).replacen("\n", &format!("\n{line}\n"), 1);
        let one = all(&text).1.remove(0);
        assert!(one.began > 1_798_282_800_500 / 2 && one.launch == Some(Map::from_iter([("anisotropy".to_owned(), 8.into())])));
        // (The game's own list says no more then.)
        assert_eq!(one.settings, Values::from([("path_tracing", "normal"), ("upscaler", "dlss")].map(|(k, v)| (k.to_owned(), v.to_owned()))));
    }

    #[test]
    fn the_journal_goes_on_where_it_stopped() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        assert_eq!(read(base).unwrap(), []);
        fs::create_dir(base.join("logs")).unwrap();
        let text = session(40.0);
        let (some, rest) = text.split_at(text.len() * 2 / 3);
        let write = |text: &str| fs::OpenOptions::new().create(true).append(true).open(log_path(base)).unwrap().write_all(text.as_bytes()).unwrap();
        write(some);
        let before = read(base).unwrap();
        // The rest of a session that was still going on, and another: the first is not there twice.
        write(rest);
        write(&session(50.0).replace("T11:", "T12:"));
        let now = read(base).unwrap();
        assert!(before.len() == 1 && now.len() == 2 && before[0].played < now[0].played && now[1].fps == 50.0);
        assert_eq!(read(base).unwrap(), now);
        // The log starts anew when it is full, and only then.
        turn(base).unwrap();
        assert!(log_path(base).exists());
        write(&"x\n".repeat(FULL as usize / 2));
        turn(base).unwrap();
        assert!(!log_path(base).exists() && read(base).unwrap() == now);
        write(&session(60.0).replace("T11:", "T13:"));
        assert_eq!(read(base).unwrap().iter().map(|one| one.fps).collect::<Vec<_>>(), [40.0, 50.0, 60.0]);
    }

    #[test]
    fn what_cannot_be_understood_is_kept_before_it_is_written_anew() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        fs::create_dir(base.join("logs")).unwrap();
        fs::write(log_path(base), session(40.0)).unwrap();
        fs::write(book_path(base), "{\"sessions\": [").unwrap();
        assert_eq!(read(base).unwrap().len(), 1);
        assert_eq!(fs::read_to_string(base.join("sessions.json.broken")).unwrap(), "{\"sessions\": [");
        fs::write(setups_path(base), "[{").unwrap();
        assert!(load_setups(base).is_err());
        save_setups(base, &[]).unwrap();
        assert_eq!((fs::read_to_string(base.join("setups.json.broken")).unwrap(), load_setups(base).unwrap()), ("[{".to_owned(), Vec::new()));
        // A new one is no broken one.
        assert!(!base.join("sessions.json.broken2").exists());
        save_setups(base, &[]).unwrap();
        assert!(!base.join("setups.json.broken2").exists());
    }

    #[test]
    fn setups_come_back_as_they_were() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(load_setups(temp.path()).unwrap(), []);
        let one = Setup { name: "Night drive".into(), launch: Map::from_iter([("vsync".to_owned(), true.into())]), settings: Values::new() };
        save_setups(temp.path(), std::slice::from_ref(&one)).unwrap();
        assert_eq!(load_setups(temp.path()).unwrap(), [one.clone()]);
        assert!(save_setups(temp.path(), &[Setup { name: " ".into(), ..one }]).is_err());
    }
}
