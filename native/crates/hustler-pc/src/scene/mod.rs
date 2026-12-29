//! A scene: a short file of steps run once the world is up (go to a place, set
//! the clock and the weather, wait, take a named shot), for a view that is the
//! same before and after a change: a visual bug becomes a file anyone reruns.
//! `LARP_SCENE=<file>` runs it; the grammar is at the top of
//! `docs/scenes/test-spot.txt`. It is a test harness, off unless asked for.
//!
//! Ported from PengVIn, GPL-3, crates/pengvin-loader/src/route/scene.rs (and
//! its scene/tests.rs), and from tour.rs for the number and height readers.
//! The pieces: `natives.rs` (the title's script natives and the tick they run
//! on), `world.rs` (what a scene asks of the world), `hold.rs` (the world held
//! still), `go.rs` (one `go`), `camera.rs` (a camera that stands where the
//! scene says), `things.rs` (what the title makes there, and when), `models.rs` (what it knows of a model, and since when),
//! `rooms.rs` (how far it is with the rooms).
//!
//! A shot is asked for here on the script tick and taken from a frame the window shows a little later
//! ([`crate::render::pictures`]), at full size; the scene waits for the file before its next step, so a
//! step after a shot never runs before the picture exists. The shots go to
//! `LARP_SCENE_SHOTS`, else the folder of `LARP_LOG_FILE`, else a `scenes`
//! folder beside the title's temp folder.
//!
//! With each shot goes a contact sheet ([`crate::render::contact_sheet`]), some 90 MB in files. Who only wants the pictures says
//! `LARP_SCENE_SHEETS=none`, and who reads the lists of draws alone `lists`: that leaves out the pictures of the targets, nine tenths of it.
//!
//! `LARP_SCENE_END=quit` ends the title after the last step (as on a close);
//! the default, `stay`, lets the run go on with the world as it was before the
//! scene's holds.
//!
//! `LARP_SCENE_THINGS=<metres>` also writes to the log what the title makes and gives up within so many metres of the scene's place (`things.rs`).
//! `LARP_SCENE_THINGS_MODEL=<number>[,...]` besides says since when the title knows these models and has their files, and `LARP_SCENE_THINGS_ASK=1` asks for
//! them from the first frame on (`models.rs`).
//!
//! `LARP_SCENE_PACE=<frames a second>` lets the title have no more frames than that, from its start on: what it gives up after so many frames, and
//! not after so much time, it gives up as late as on a console with 30.
//!
//! **Whoever sits there can take over at any time.** Pads, keys and mouse reach
//! the title while a scene runs as they always do. From the first touch to ten
//! seconds after the last one the scene lets go of the camera, of time and of
//! the player, does not mind where they are, and says so in the log: a picture
//! from then shows their view. It goes on with its steps, but the title does
//! not end under their hands: not before a minute without a touch.

mod camera;
mod go;
mod hold;
mod models;
mod natives;
mod rooms;
mod things;
mod world;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use camera::Pose;
use go::{CAMERA_M, Go, Height, Stop};
use hold::Hold;
use models::Models;
use rooms::Rooms;
use things::{Process, Things};
use world::{World, camera_away};

use crate::render::paths::capture::{self, Turn};

/// A shot not written in this long loses the run: the presenter stopped
/// presenting, or the picture was never read back.
const SHOT_MOST_MS: u128 = 30_000;
/// So much longer than a scene says it waits for path tracing's programs.
const OURS_MOST_MS: u128 = 240_000;
/// The reference of path tracing has its first frame by then, or the run is lost: a picture without one would be ours under its name.
const REFERENCE_MOST_MS: u128 = 180_000;
/// A film has one frame of so many at the least: with 120 frames it is over in time then, at 30 a second too.
const FILM_EVERY: u32 = 6;
/// No pipeline may be asked for in this long before the PC renderer counts as ready.
const STILL_MS: u128 = 3_000;
/// Ticks the player ped must be there, and then ticks of the world after
/// that, before the first step (about eight seconds of frames).
const READY_TICKS: u32 = 60;
const AFTER_TICKS: u32 = 500;
/// The player has the controls until this long after the last touch ([`hustler_input::untouched_for`]).
const THEIRS: Duration = Duration::from_secs(10);
/// A title they have played does not end by itself before this long after it.
const STAYS: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq)]
enum Step {
    Go(Stop),
    Clock(u32, u32),
    Weather(String),
    Wait(u128),
    Ready(u128),
    Shot(String),
    /// So many frames of a stretch, none left out, or one of so many of them ([`crate::render::pictures`]).
    Film(String, u32, u32),
    /// The player's head from many sides and the light on it, by each of these rules (`path_order`; none: the one that is set): [`crate::render::paths::capture`].
    Capture(String, Vec<u32>),
    Freeze(bool),
    Empty(bool),
    HidePlayer(bool),
    /// Pictures are taken from there; none: from the title's camera, as after every `go`.
    Camera(Option<Pose>),
    /// The same, from so far east, north and up of where the player is then: for places whose height nobody has measured.
    Near(Pose),
    /// The scene's camera travels there in so many milliseconds, at one speed, while the scene goes on with its next steps. (Its field of view stays.)
    /// `by`: the place is counted from where the camera is.
    Fly { to: Pose, ms: u128, by: bool },
    /// The pad's left or (true) right stick is held there until the next one of these, the next `go` or the end: the player walks, or looks round.
    Stick(bool, Option<(f32, f32)>),
    /// The pad's left or (true) right trigger is held there as long as a stick is: the player drives.
    Trigger(bool, Option<f32>),
    /// A button of the pad is held for so many milliseconds, while the scene goes on.
    Button(String, u128),
    /// A key is pressed so many times, as if the player did (for our panels, which keep it from the title once they are open).
    Key(u8, u32),
    /// One of the player's settings gets another value; their file does not hear of it.
    Set(String, String),
}

/// What `set` takes besides the player's settings.
const MIRRORS: &str = "mirror_levels";
const MIRROR_TREES: &str = "mirror_trees";
const TIMECYCLE: &str = "timecycle";
const WET: &str = "wet";
const DOTS: &str = "dots";
const NEAR_MIRRORS: &str = "near_mirrors";
const BRIGHT_MASK: &str = "bright_mask";
const CALM_MIRRORS: &str = "calm_mirrors";
const RAW_SHADOWS: &str = "raw_shadows";
const LAMP_RAYS: &str = "lamp_rays";
const LAMP_HOUSING: &str = "lamp_housing";
const CHECK: &str = "check";
const STEADY_LIGHT: &str = "steady_light";
const RAIN_VECTORS: &str = "rain_vectors";
const QUICKNESS: &str = "quickness";
const RR_INPUTS: &str = "rr_inputs";
const HAZE_GUIDES: &str = "haze_guides";
const LEAF_RECORDS: &str = "leaf_records";
const HAIR_NOISE: &str = "hair_noise";
const FIRST_FRAMES: &str = "first_frames";
const MIRRORS_ASK: &str = "mirrors_ask_picture";
const ASK_LIGHT: &str = "ask_light";

/// The keys a scene can press, by name.
const KEYS: [(&str, u8); 12] = [
    ("up", 0x26),
    ("down", 0x28),
    ("left", 0x25),
    ("right", 0x27),
    ("enter", 0x0d),
    ("escape", 0x1b),
    ("tab", 0x09),
    ("pageup", 0x21),
    ("pagedown", 0x22),
    ("delete", 0x2e),
    ("f9", 0x78),
    ("f10", 0x79),
];

/// How a scene ended.
#[derive(Debug, Clone, PartialEq)]
enum End {
    Done,
    Lost(String),
}

/// Where in the run a line of the log is, for reading it against the title's.
fn stamp(frame: u32) -> String {
    format!("title frame {frame}")
}

fn process_ms() -> u128 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis()
}

/// The number of a name, by which the title knows weathers and cameras (Jenkins' "one at a time", of small letters).
fn joaat(name: &str) -> u32 {
    let mut n = name.bytes().fold(0u32, |n, b| {
        let n = n.wrapping_add(b.to_ascii_lowercase().into());
        let n = n.wrapping_add(n << 10);
        n ^ n >> 6
    });
    n = n.wrapping_add(n << 3);
    n ^= n >> 11;
    n.wrapping_add(n << 15)
}

fn number(s: &str, what: &str) -> Result<f32, String> {
    s.trim().parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("{what} `{s}` is not a number"))
}

fn height(s: &str) -> Result<Height, String> {
    let s = s.trim();
    match s.strip_prefix("air") {
        Some("") => Ok(Height::Air(None)),
        Some(h) => Ok(Height::Air(Some(number(h.trim_start_matches(':'), "air height")?))),
        None => Ok(Height::Feet(number(s, "z")?)),
    }
}

fn heading(s: &str) -> Result<Option<f32>, String> {
    if s.trim() == "-" {
        Ok(None)
    } else {
        number(s, "heading").map(Some)
    }
}

/// `X Y Z PITCH HEADING`.
fn pose(of: [&str; 5], fov: f32) -> Result<Pose, String> {
    let [x, y, z, pitch, heading] = of;
    Ok(Pose { at: [number(x, "x")?, number(y, "y")?, number(z, "z")?], pitch: number(pitch, "pitch")?, heading: number(heading, "heading")?, fov })
}

fn word_name(word: &str) -> bool {
    !word.is_empty() && !word.starts_with('.') && word.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn step(words: &[&str]) -> Result<Step, String> {
    let (&verb, rest) = words.split_first().ok_or("no step")?;
    let one = |what: &str| match rest {
        [word] => Ok(*word),
        _ => Err(format!("`{verb}` takes {what}, got {} words", rest.len())),
    };
    match verb {
        "go" => {
            if !(4..=5).contains(&rest.len()) {
                return Err(format!("`go` takes NAME X Y Z [HEADING|-], got {} words", rest.len()));
            }
            Ok(Step::Go(Stop {
                name: rest[0].into(),
                x: number(rest[1], "x")?,
                y: number(rest[2], "y")?,
                z: height(rest[3])?,
                heading: rest.get(4).map(|h| heading(h)).transpose()?.flatten(),
            }))
        }
        "clock" => {
            let text = one("H:MM")?;
            let (h, m) = text.split_once(':').unwrap_or((text, "0"));
            match (h.parse::<u32>(), m.parse::<u32>()) {
                (Ok(h), Ok(m)) if h < 24 && m < 60 => Ok(Step::Clock(h, m)),
                _ => Err(format!("clock `{text}` is not H:MM from 0:00 to 23:59")),
            }
        }
        "weather" => {
            let name = one("a weather's name")?;
            if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return Err(format!("weather `{name}` is not a name"));
            }
            Ok(Step::Weather(name.to_ascii_lowercase()))
        }
        "wait" => {
            let seconds = number(one("SECONDS")?, "seconds")?;
            if !(0.0..=3600.0).contains(&seconds) {
                return Err(format!("wait {seconds}: want 0 to 3600 seconds"));
            }
            Ok(Step::Wait((f64::from(seconds) * 1000.0).round() as u128))
        }
        "ready" => {
            let seconds = number(one("SECONDS")?, "seconds")?;
            if !(0.0..=3600.0).contains(&seconds) {
                return Err(format!("ready {seconds}: want 0 to 3600 seconds"));
            }
            Ok(Step::Ready((f64::from(seconds) * 1000.0).round() as u128))
        }
        "shot" => {
            let name = one("NAME")?;
            if !word_name(name) {
                return Err(format!("shot `{name}`: a name is letters, digits, `_`, `-` and `.`, not first"));
            }
            Ok(Step::Shot(name.into()))
        }
        "film" => match rest {
            [name, frames, every @ ..] if word_name(name) && every.len() < 2 => {
                let most = crate::render::pictures::FILM_MOST;
                let frames = frames.parse().ok().filter(|n| (2..=most).contains(n)).ok_or_else(|| format!("film {name}: want 2 to {most} frames, not `{frames}`"))?;
                let every = every.first().map_or(Some(1), |n| n.parse().ok()).filter(|n| (1..=FILM_EVERY).contains(n)).ok_or_else(|| format!("film {name}: want each frame or one of up to {FILM_EVERY}"))?;
                Ok(Step::Film((*name).into(), frames, every))
            }
            _ => Err("`film` takes NAME FRAMES [EVERY]".into()),
        },
        "capture" => match rest {
            [name, rules @ ..] if word_name(name) && rules.len() <= 4 => {
                let rule = |rule: &&str| rule.parse().ok().filter(|&n: &u32| n < 1 << 15).ok_or_else(|| format!("capture {name}: `{rule}` is no `path_order`"));
                let rules: Vec<u32> = rules.iter().map(rule).collect::<Result<_, _>>()?;
                if (1..rules.len()).any(|i| rules[..i].contains(&rules[i])) {
                    return Err(format!("capture {name}: the same `path_order` twice"));
                }
                Ok(Step::Capture((*name).into(), rules))
            }
            _ => Err("`capture` takes NAME [PATH_ORDER ...], up to four of them".into()),
        },
        "freeze" => match rest {
            [] | ["on"] => Ok(Step::Freeze(true)),
            ["off"] => Ok(Step::Freeze(false)),
            _ => Err("`freeze` takes nothing, on or off".into()),
        },
        "player" => match rest {
            ["hide"] => Ok(Step::HidePlayer(true)),
            ["show"] => Ok(Step::HidePlayer(false)),
            _ => Err("`player` takes hide or show".into()),
        },
        "camera" => {
            let (near, of) = if let ["near", of @ ..] = rest { (true, of) } else { (false, rest) };
            match of {
                ["off"] if !near => Ok(Step::Camera(None)),
                [x, y, z, pitch, heading, fov @ ..] if fov.len() <= 1 => {
                    let from = pose([x, y, z, pitch, heading], fov.first().map_or(Ok(50.0), |f| number(f, "field of view"))?)?;
                    Ok(if near { Step::Near(from) } else { Step::Camera(Some(from)) })
                }
                _ => Err("`camera` takes [near] X Y Z PITCH HEADING [FIELD-OF-VIEW], or off".into()),
            }
        }
        "fly" => {
            let (by, of) = if let ["by", of @ ..] = rest { (true, of) } else { (false, rest) };
            match of {
                [x, y, z, pitch, heading, seconds] => {
                    let to = pose([x, y, z, pitch, heading], 0.0)?;
                    let seconds = number(seconds, "seconds")?;
                    if !(0.1..=600.0).contains(&seconds) {
                        return Err(format!("fly {seconds}: want 0.1 to 600 seconds"));
                    }
                    Ok(Step::Fly { to, ms: (f64::from(seconds) * 1000.0).round() as u128, by })
                }
                _ => Err("`fly` takes [by] X Y Z PITCH HEADING SECONDS".into()),
            }
        }
        "stick" => match rest {
            [side @ ("l" | "r"), x, y] => {
                let (x, y) = (number(x, "x")?, number(y, "y")?);
                if !(-1.0..=1.0).contains(&x) || !(-1.0..=1.0).contains(&y) {
                    return Err(format!("stick {side} {x} {y}: want -1 to 1"));
                }
                Ok(Step::Stick(*side == "r", (x != 0.0 || y != 0.0).then_some((x, y))))
            }
            _ => Err("`stick` takes l or r, X and Y".into()),
        },
        "trigger" => match rest {
            [side @ ("l" | "r"), v] => {
                let v = number(v, "how far")?;
                if !(0.0..=1.0).contains(&v) {
                    return Err(format!("trigger {side} {v}: want 0 to 1"));
                }
                Ok(Step::Trigger(*side == "r", (v != 0.0).then_some(v)))
            }
            _ => Err("`trigger` takes l or r, and how far".into()),
        },
        "button" => {
            let (&name, held) = rest.split_first().ok_or("`button` takes NAME [SECONDS]")?;
            if name.eq_ignore_ascii_case("view") {
                // (It turns the view from behind the player into theirs, and that is saved: whoever plays next has it too.)
                return Err("`button view` changes the player's own view: no scene does that".into());
            }
            if !hustler_input::is_button(name) {
                return Err(format!("no button is called `{name}` here"));
            }
            let seconds = match held {
                [] => 0.15,
                [s] => number(s, "seconds")?,
                _ => return Err("`button` takes NAME [SECONDS]".into()),
            };
            if !(0.05..=60.0).contains(&seconds) {
                return Err(format!("button {name} {seconds}: want 0.05 to 60 seconds"));
            }
            Ok(Step::Button(name.to_string(), (f64::from(seconds) * 1000.0).round() as u128))
        }
        "empty" => match rest {
            [] | ["on"] => Ok(Step::Empty(true)),
            ["off"] => Ok(Step::Empty(false)),
            _ => Err("`empty` takes nothing, on or off".into()),
        },
        "key" => {
            let (&name, times) = rest.split_first().ok_or("`key` takes NAME [TIMES]")?;
            let vk = KEYS.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).ok_or_else(|| format!("no key is called `{name}` here"))?.1;
            let times = match times {
                [] => 1,
                [n] => n.parse().ok().filter(|n| (1..=100).contains(n)).ok_or_else(|| format!("key {name}: want 1 to 100 times, not `{n}`"))?,
                _ => return Err("`key` takes NAME [TIMES]".into()),
            };
            Ok(Step::Key(vk, times))
        }
        "set" => match rest {
            // (Some values are of several words: "2 levels down".)
            [key, value @ ..] if !value.is_empty() => Ok(Step::Set((*key).into(), value.join(" "))),
            _ => Err("`set` takes KEY VALUE, as in settings.ini".into()),
        },
        _ => Err(format!("`{verb}` is not a step: go, clock, weather, wait, ready, shot, film, capture, camera, fly, stick, freeze, empty, player, key or set")),
    }
}

fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    let mut names = std::collections::HashSet::new();
    // (A flight begins where the scene's camera is, and a `go` hands the picture back to the title's.)
    let mut camera = false;
    for (n, line) in text.lines().enumerate() {
        let words: Vec<&str> = line.split('#').next().unwrap_or_default().split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        let at = |e: String| format!("line {}: {e}", n + 1);
        let step = step(&words).map_err(at)?;
        if let Step::Shot(name) | Step::Film(name, ..) = &step
            && !names.insert(name.clone())
        {
            return Err(at(format!("a second shot named `{name}`")));
        }
        if let Step::Capture(name, _) = &step
            && !names.insert(format!("capture {name}"))
        {
            return Err(at(format!("a second capture named `{name}`")));
        }
        match &step {
            Step::Camera(from) => camera = from.is_some(),
            Step::Near(_) => camera = true,
            Step::Go(_) => camera = false,
            Step::Fly { .. } if !camera => return Err(at("`fly` begins where a `camera` stands, and there is none here".into())),
            _ => {}
        }
        steps.push(step);
    }
    if steps.is_empty() {
        return Err("no steps".into());
    }
    Ok(steps)
}

/// The presenter's side of a shot: asked for by path, answered when the file
/// is written.
trait Pictures: Send {
    fn ask(&mut self, path: &Path);
    /// The same for a film of so many frames.
    fn film(&mut self, path: &Path, frames: u32, every: u32);
    /// `None` while the picture is not written; then how it went, once.
    fn answer(&mut self, path: &Path) -> Option<Result<(), String>>;
    /// Wants the contact sheet that goes with a picture: files whose names begin with `path`.
    fn sheet(&mut self, path: &Path);
    fn sheet_under_way(&self) -> bool;
    /// Wants the player's head and its light in that folder ([`Step::Capture`]); `player`: the middle of their body.
    fn capture(&mut self, folder: &Path, rules: &[u32], player: [f32; 3]);
    /// Each tick until it is over: where the scene's camera is to stand for it.
    fn captured(&mut self) -> Turn;
    /// It is wanted no more.
    fn no_capture(&mut self);
}

/// What the window shows ([`crate::render::pictures`]).
struct Screen;

impl Pictures for Screen {
    fn ask(&mut self, path: &Path) {
        let frame = crate::render::pictures::want(path);
        tracing::info!("scene: the picture will be of frame {frame}");
    }

    fn film(&mut self, path: &Path, frames: u32, every: u32) {
        let first = crate::render::pictures::film(path, frames, every);
        tracing::info!("scene: the film will be of {frames} frames from {first} on");
    }

    fn answer(&mut self, path: &Path) -> Option<Result<(), String>> {
        crate::render::pictures::there(path)
    }

    fn sheet(&mut self, path: &Path) {
        // (What `LARP_PC_RENDER_LOOK` asks for comes with the lists.)
        let looks = std::env::var_os("LARP_PC_RENDER_LOOK").is_some_and(|v| !v.is_empty());
        match larp_core::switch::word("LARP_SCENE_SHEETS", &["all", "lists", "none"]) {
            Some("none") if !looks => {}
            which => crate::render::contact_sheet(path, !matches!(which, Some("lists" | "none"))),
        }
    }

    fn sheet_under_way(&self) -> bool {
        crate::render::contact_sheet_under_way()
    }

    fn capture(&mut self, folder: &Path, rules: &[u32], player: [f32; 3]) {
        capture::begin(folder, rules, player);
    }

    fn captured(&mut self) -> Turn {
        capture::turn()
    }

    fn no_capture(&mut self) {
        capture::give_up();
    }
}

enum Doing {
    /// The player ped is up; the world gets `AFTER_TICKS` more.
    World(u32),
    Next,
    Go(Box<Go>),
    Wait { until_ms: u128 },
    /// Until the PC renderer has every pipeline it asked for, and path tracing its programs if it is on, for [`STILL_MS`] together (`since_ms`),
    /// or that long.
    Ready { until_ms: u128, since_ms: Option<u128> },
    /// Until path tracing's reference, just asked for, has a frame.
    Reference { since_ms: u128 },
    Shot { name: String, path: PathBuf, since_ms: u128 },
    Film { name: String, path: PathBuf, since_ms: u128 },
    /// `back`: where the scene's camera stood before.
    Capture { name: String, back: Option<Pose>, since_ms: u128 },
    /// The picture is there, its contact sheet not yet.
    Sheet { since_ms: u128 },
    Done,
}

/// A camera on its way: from where, to where, since when and for how long.
struct Flight {
    from: Pose,
    to: Pose,
    since_ms: u128,
    ms: u128,
}

impl Flight {
    /// Where it is, and whether it has arrived. It turns the shorter way round.
    fn at(&self, now: u128) -> (Pose, bool) {
        let gone = now.saturating_sub(self.since_ms);
        let part = (gone as f64 / self.ms as f64).min(1.0) as f32;
        let (from, to) = (&self.from, &self.to);
        let between = |a: f32, b: f32| a + (b - a) * part;
        let turn = (to.heading - from.heading + 180.0).rem_euclid(360.0) - 180.0;
        let pose = Pose {
            at: std::array::from_fn(|i| between(from.at[i], to.at[i])),
            pitch: between(from.pitch, to.pitch),
            heading: from.heading + turn * part,
            fov: from.fov,
        };
        (pose, gone >= self.ms)
    }
}

struct Scene {
    steps: Vec<Step>,
    next: usize,
    doing: Doing,
    ready: u32,
    shots: PathBuf,
    pictures: Box<dyn Pictures>,
    ms: fn() -> u128,
    hold: Hold,
    flight: Option<Flight>,
    /// The scene holds the left stick, and the right one.
    sticks: [bool; 2],
    /// The same of the triggers; and it has pressed buttons.
    triggers: [bool; 2],
    buttons: bool,
    /// A `go` of this scene has put the player somewhere.
    went: bool,
    /// Where the scene is, by its last `go`, and what time it is there.
    place: Option<go::Stop>,
    clock: Option<(u32, u32)>,
    /// The player had the controls since the scene was last at its place; and it is on its way back there.
    strayed: bool,
    returns: bool,
    /// How long ago the player last touched the controls.
    touched: fn() -> Option<Duration>,
    /// They have them.
    theirs: bool,
    /// A shot has just been asked for: the things there are listed ([`things`]).
    list: Option<String>,
}

impl Scene {
    fn new(steps: Vec<Step>, shots: &Path, pictures: Box<dyn Pictures>, ms: fn() -> u128, touched: fn() -> Option<Duration>) -> Self {
        let shots = shots.to_path_buf();
        Scene { steps, next: 0, doing: Doing::World(0), ready: 0, shots, pictures, ms, hold: Hold::default(), flight: None, sticks: [false; 2], triggers: [false; 2], buttons: false, went: false, place: None, clock: None, strayed: false, returns: false, touched, theirs: false, list: None }
    }

    /// The scene is over, and nobody plays.
    fn may_end(&self) -> bool {
        matches!(self.doing, Doing::Done) && (self.touched)().is_none_or(|ago| ago >= STAYS)
    }

    /// One script tick. Gives how the scene ended, once, on the tick it ends.
    fn tick(&mut self, frame: u32, ped_exists: bool, world: &dyn World) -> Option<End> {
        // (The scripts that start tests read these two lines: a game that is played in is not closed.)
        let theirs = (self.touched)().is_some_and(|ago| ago < THEIRS);
        if theirs != self.theirs {
            tracing::info!("scene: the player {} the controls, {}", if theirs { "takes" } else { "has left" }, stamp(frame));
            self.theirs = theirs;
        }
        self.strayed |= theirs;
        if matches!(self.doing, Doing::Done) {
            return None;
        }
        if !ped_exists {
            if self.ready >= READY_TICKS {
                tracing::info!("scene: the player ped is gone, {}; waiting for it again", stamp(frame));
            }
            self.ready = 0;
            return None;
        }
        self.ready = self.ready.saturating_add(1);
        if self.ready < READY_TICKS {
            return None;
        }
        self.come_back(frame, world);
        self.hold.set_theirs(theirs || self.returns);
        if let Some((pose, there)) = self.flight.as_ref().map(|f| f.at((self.ms)())) {
            self.hold.set_camera(Some(pose));
            if there {
                self.flight = None;
            }
        }
        let held = self.hold.tick(world);
        let end = held.map_or_else(|why| Some(End::Lost(why)), |()| self.step(frame, world));
        if end.is_some() {
            self.hold.release(world);
            self.let_go(world);
            crate::engine::weather::keep_for_a_scene(false);
            // (What was tried out goes with the scene. Without the engine there was nothing.)
            let _ = crate::engine::timecycle::try_out("off");
            let _ = crate::engine::mirror_trees::try_out("default");
            let _ = crate::render::mirror_leaves::try_out("default");
            let _ = crate::render::rrdecode::try_out("off");
            let _ = crate::render::rrdecode::try_near_mirrors("on");
            let _ = crate::render::rrmask::try_out("off");
            let _ = crate::render::rrdecode::try_calm_mirrors("on");
            let _ = crate::render::raw_shadows::try_out("on");
            let _ = crate::render::views::structures::try_out("on");
            let _ = crate::render::steady_light::try_out("on");
            let _ = crate::render::drops::try_out("after");
            let _ = crate::render::rrdecode::try_quickness("off");
            let _ = crate::render::rrdecode::try_inputs("all");
            let _ = crate::render::clear_air::try_out("on");
            let _ = crate::render::micromaps::try_out("on");
            let _ = crate::render::even_noise::try_out("on");
            let _ = crate::render::rrhit::try_out("off");
            let _ = crate::render::paths::try_out("on");
            let _ = crate::render::paths::ask("off");
            crate::render::paths::as_usual();
            let at = world.coords(world.player());
            tracing::info!("scene: the player ends at x={:.3} y={:.3} z={:.3}, {}", at[0], at[1], at[2], stamp(frame));
            self.doing = Doing::Done;
        }
        end
    }

    /// What the scene holds of the pad is let go.
    fn let_go(&mut self, world: &dyn World) {
        for (right, held) in [false, true].into_iter().zip(std::mem::take(&mut self.sticks)) {
            if held {
                world.stick(right, None);
            }
        }
        for (right, held) in [false, true].into_iter().zip(std::mem::take(&mut self.triggers)) {
            if held {
                world.trigger(right, None);
            }
        }
        if std::mem::take(&mut self.buttons) {
            world.buttons_up();
        }
    }

    /// A player who has left the controls may be anywhere, and the title's camera with them, or still where the save was loaded: the scene goes to
    /// its place again, by the title's own time and camera, before it goes on. (A wait begins again there.)
    fn come_back(&mut self, frame: u32, world: &dyn World) {
        if !self.strayed || self.theirs {
            return;
        }
        match self.doing {
            Doing::Wait { .. } | Doing::Ready { .. } | Doing::Reference { .. } if self.place.is_some() => self.next -= 1,
            Doing::Next | Doing::Wait { .. } | Doing::Ready { .. } | Doing::Reference { .. } => {}
            // (A `go` under way is done first, and a picture.)
            _ => return,
        }
        self.strayed = false;
        let Some(stop) = self.place.clone() else { return };
        tracing::info!("scene: back to {}, {}", stop.name, stamp(frame));
        if let Some((h, m)) = self.clock {
            world.set_clock(h, m);
        }
        self.returns = true;
        self.let_go(world);
        self.doing = Doing::Go(Box::new(Go::new(stop, self.ms)));
    }

    fn step(&mut self, frame: u32, world: &dyn World) -> Option<End> {
        loop {
            match &mut self.doing {
                Doing::World(ticks) => {
                    *ticks += 1;
                    if *ticks < AFTER_TICKS {
                        return None;
                    }
                    world.max_wanted_level(0);
                    tracing::info!("scene: the world is up, {} step(s), {}", self.steps.len(), stamp(frame));
                    self.doing = Doing::Next;
                }
                Doing::Next => {
                    let Some(step) = self.steps.get(self.next).cloned() else {
                        tracing::info!("scene: done, {}", stamp(frame));
                        return Some(End::Done);
                    };
                    self.next += 1;
                    let now = (self.ms)();
                    match step {
                        Step::Go(stop) => {
                            self.let_go(world);
                            // (A `go` waits for the title's camera to come along.)
                            self.hold.set_camera(None);
                            self.flight = None;
                            self.place = Some(stop.clone());
                            self.doing = Doing::Go(Box::new(Go::new(stop, self.ms)));
                        }
                        Step::Camera(from) => {
                            self.flight = None;
                            self.hold.set_camera(from);
                        }
                        Step::Near(mut from) => {
                            let player = world.coords(world.player());
                            (0..3).for_each(|i| from.at[i] += player[i]);
                            tracing::info!("scene: the camera stands at {:.2} {:.2} {:.2}, {}", from.at[0], from.at[1], from.at[2], stamp(frame));
                            self.flight = None;
                            self.hold.set_camera(Some(from));
                        }
                        // (One flight after the other.)
                        Step::Fly { .. } if self.flight.is_some() => {
                            self.next -= 1;
                            return None;
                        }
                        Step::Fly { mut to, ms, by } => {
                            let Some(from) = self.hold.camera() else { return Some(End::Lost("fly: the scene has no camera of its own now".into())) };
                            if by {
                                (0..3).for_each(|i| to.at[i] += from.at[i]);
                            }
                            let away = (0..3).map(|i| (to.at[i] - from.at[i]).powi(2)).sum::<f32>().sqrt();
                            tracing::info!("scene: the camera flies {away:.0} m at {:.1} m/s, {}", away * 1000.0 / ms as f32, stamp(frame));
                            self.flight = Some(Flight { from, to, since_ms: now, ms });
                        }
                        Step::Stick(right, at) => {
                            self.sticks[usize::from(right)] = at.is_some();
                            world.stick(right, at);
                        }
                        Step::Trigger(right, at) => {
                            self.triggers[usize::from(right)] = at.is_some();
                            world.trigger(right, at);
                        }
                        Step::Button(name, ms) => {
                            tracing::info!("scene: button {name} for {ms} ms, {}", stamp(frame));
                            self.buttons = true;
                            world.button(&name, Duration::from_millis(ms as u64));
                        }
                        Step::Key(vk, times) => (0..times).for_each(|_| crate::system::window::press(vk)),
                        Step::Set(key, value) => {
                            // (No settings of a player's: what a mirror shows and the engine's numbers for light and weather, for tests.)
                            let tried = match key.as_str() {
                                MIRRORS => crate::render::mirror_leaves::try_out(&value),
                                MIRROR_TREES => crate::engine::mirror_trees::try_out(&value),
                                TIMECYCLE => crate::engine::timecycle::try_out(&value),
                                WET => crate::engine::wet_ground::try_out(&value),
                                DOTS => crate::render::rrdecode::try_out(&value),
                                NEAR_MIRRORS => crate::render::rrdecode::try_near_mirrors(&value),
                                BRIGHT_MASK => crate::render::rrmask::try_out(&value),
                                CALM_MIRRORS => crate::render::rrdecode::try_calm_mirrors(&value),
                                RAW_SHADOWS => crate::render::raw_shadows::try_out(&value),
                                LAMP_RAYS => crate::render::views::structures::try_out(&value),
                                LAMP_HOUSING => crate::engine::lamp_shadows::try_out(&value),
                                CHECK => crate::render::whole::try_out(&value),
                                STEADY_LIGHT => crate::render::steady_light::try_out(&value),
                                RAIN_VECTORS => crate::render::drops::try_out(&value),
                                QUICKNESS => crate::render::rrdecode::try_quickness(&value),
                                RR_INPUTS => crate::render::rrdecode::try_inputs(&value),
                                HAZE_GUIDES => crate::render::clear_air::try_out(&value),
                                LEAF_RECORDS => crate::render::micromaps::try_out(&value),
                                HAIR_NOISE => crate::render::even_noise::try_out(&value),
                                FIRST_FRAMES => crate::render::rrhit::try_out(&value),
                                MIRRORS_ASK => crate::render::paths::try_out(&value),
                                ASK_LIGHT => crate::render::paths::ask(&value),
                                _ => crate::render::paths::try_part(&key, &value).unwrap_or_else(|| crate::settings::try_out(&key, &value)),
                            };
                            if let Err(why) = tried {
                                return Some(End::Lost(format!("set {key} {value}: {why}")));
                            }
                            if crate::render::paths::reference_frames() == Some(0) {
                                self.doing = Doing::Reference { since_ms: now };
                            }
                        }
                        Step::Clock(h, m) => {
                            world.set_clock(h, m);
                            self.clock = Some((h, m));
                            let (nh, nm) = world.clock();
                            tracing::info!("scene: clock set to {h:02}:{m:02}, reads {nh:02}:{nm:02}, {}", stamp(frame));
                        }
                        Step::Weather(name) => {
                            crate::engine::weather::keep_for_a_scene(true);
                            world.set_weather(joaat(&name));
                            tracing::info!("scene: weather {name}, {}", stamp(frame));
                        }
                        Step::Wait(ms) => self.doing = Doing::Wait { until_ms: now + ms },
                        Step::Ready(ms) => self.doing = Doing::Ready { until_ms: now + ms, since_ms: None },
                        // (A save that time stands still in does not come to its end, and the title says so in front of everything.)
                        Step::Freeze(true) if world.saving() => {
                            self.next -= 1;
                            return None;
                        }
                        Step::Freeze(on) => {
                            self.hold.set_frozen(on);
                            tracing::info!("scene: freeze {on}, {}", stamp(frame));
                        }
                        Step::HidePlayer(on) => {
                            self.hold.set_hidden(on);
                            tracing::info!("scene: player hidden {on}, {}", stamp(frame));
                        }
                        Step::Empty(on) => {
                            self.hold.set_empty(on);
                            tracing::info!("scene: empty streets {on}, {}", stamp(frame));
                        }
                        Step::Film(name, frames, every) => {
                            let path = self.shots.join(format!("{name}.png"));
                            tracing::info!("scene: film {name} asked for, {}", stamp(frame));
                            self.pictures.film(&path, frames, every);
                            self.doing = Doing::Film { name, path, since_ms: now };
                        }
                        Step::Capture(name, rules) => {
                            let folder = self.shots.join(format!("capture-{name}"));
                            tracing::info!("scene: capture {name} asked for, by path_order {rules:?}, {}", stamp(frame));
                            self.flight = None;
                            self.pictures.capture(&folder, &rules, world.coords(world.player()));
                            self.doing = Doing::Capture { name, back: self.hold.camera(), since_ms: now };
                        }
                        Step::Shot(name) => {
                            if let Some(m) = camera_away(world) {
                                let whose = if self.theirs { " (the player's own view)" } else { "" };
                                tracing::info!("scene: shot {name}: the camera is {m:.1} m from the player{whose}, {}", stamp(frame));
                                // A picture of another place than the one the scene went to measures nothing. (The scene's own camera is where the scene says.)
                                if self.went && m > CAMERA_M && !self.theirs && self.hold.camera().is_none() {
                                    return Some(End::Lost(format!("shot {name}: the camera is {m:.1} m from the player")));
                                }
                            }
                            let path = self.shots.join(format!("{name}.png"));
                            tracing::info!("scene: shot {name} asked for {}, {}", path.display(), stamp(frame));
                            self.pictures.ask(&path);
                            self.list = Some(name.clone());
                            self.doing = Doing::Shot { name, path, since_ms: now };
                        }
                    }
                }
                Doing::Go(go) => match go.tick(frame, world, self.theirs) {
                    None => return None,
                    Some(Ok(())) => {
                        self.went = true;
                        self.returns = false;
                        self.doing = Doing::Next;
                    }
                    Some(Err(why)) if self.theirs => {
                        tracing::info!("scene: {why}: the player has the controls, so on with the next step, {}", stamp(frame));
                        self.returns = false;
                        self.doing = Doing::Next;
                    }
                    Some(Err(why)) => return Some(End::Lost(why)),
                },
                Doing::Wait { until_ms } => {
                    if (self.ms)() < *until_ms {
                        return None;
                    }
                    self.doing = Doing::Next;
                }
                Doing::Ready { until_ms, since_ms } => {
                    let ours = crate::render::paths::being_made();
                    let (now, waiting) = ((self.ms)(), crate::render::pipelines_waiting() + u64::from(ours));
                    let since = if waiting == 0 { *since_ms.get_or_insert(now) } else { now };
                    if waiting != 0 {
                        *since_ms = None;
                    }
                    // (Path tracing's own programs take a new build or driver two minutes: a picture before that has the title's light, whatever it is called.)
                    if now < *until_ms + if ours { OURS_MOST_MS } else { 0 } && now - since < STILL_MS {
                        return None;
                    }
                    tracing::info!("scene: {waiting} pipelines still to be made, {}", stamp(frame));
                    self.doing = Doing::Next;
                }
                Doing::Reference { since_ms } => {
                    let ms = (self.ms)().saturating_sub(*since_ms);
                    if crate::render::paths::reference_frames() == Some(0) {
                        if ms >= REFERENCE_MOST_MS {
                            return Some(End::Lost(format!("the reference has no frame after {} s", REFERENCE_MOST_MS / 1000)));
                        }
                        return None;
                    }
                    tracing::info!("scene: the reference began after {ms} ms, {}", stamp(frame));
                    self.doing = Doing::Next;
                }
                Doing::Shot { name, path, since_ms } => match self.pictures.answer(path) {
                    Some(Ok(())) => {
                        tracing::info!("scene: shot {name} written to {}, {}", path.display(), stamp(frame));
                        tracing::info!("scene: shot {name}: {}", crate::render::detail());
                        if let Some(frames) = crate::render::paths::reference_frames() {
                            tracing::info!("scene: shot {name}: the reference, of {frames} frames");
                        }
                        // (Not before: the sheet holds the frame up for a second or two. After a second DLSS begins anew, and a picture of the first
                        // frames after that has half the detail.)
                        self.pictures.sheet(&path.with_extension(""));
                        self.doing = Doing::Sheet { since_ms: (self.ms)() };
                    }
                    Some(Err(why)) => return Some(End::Lost(format!("shot {name}: {why}"))),
                    None if (self.ms)().saturating_sub(*since_ms) >= SHOT_MOST_MS => {
                        return Some(End::Lost(format!("shot {name}: not written in {} s", SHOT_MOST_MS / 1000)));
                    }
                    None => return None,
                },
                Doing::Film { name, path, since_ms } => match self.pictures.answer(path) {
                    Some(Ok(())) => {
                        tracing::info!("scene: film {name} written, {}", stamp(frame));
                        self.doing = Doing::Next;
                    }
                    Some(Err(why)) => return Some(End::Lost(format!("film {name}: {why}"))),
                    None if (self.ms)().saturating_sub(*since_ms) >= SHOT_MOST_MS => {
                        return Some(End::Lost(format!("film {name}: not written in {} s", SHOT_MOST_MS / 1000)));
                    }
                    None => return None,
                },
                // (A capture that fails is no lost run: what else the scene is for goes on.)
                Doing::Capture { name, back, since_ms } => {
                    let how = if self.theirs {
                        self.pictures.no_capture();
                        Err("the player has the controls".to_owned())
                    } else {
                        match self.pictures.captured() {
                            Turn::Stand(at) => {
                                self.hold.set_camera(at.map(|s| Pose { at: s.at, pitch: s.pitch, heading: s.heading, fov: s.fov }).or(*back));
                                return None;
                            }
                            Turn::Over(how) => how,
                        }
                    };
                    let seconds = (self.ms)().saturating_sub(*since_ms) / 1000;
                    match how {
                        Ok(what) => tracing::info!("scene: capture {name} written after {seconds} s: {what}, {}", stamp(frame)),
                        Err(why) => tracing::warn!("scene: capture {name}: nothing after {seconds} s: {why}, {}", stamp(frame)),
                    }
                    self.hold.set_camera(*back);
                    self.doing = Doing::Next;
                }
                Doing::Sheet { since_ms } => {
                    if self.pictures.sheet_under_way() && (self.ms)().saturating_sub(*since_ms) < SHOT_MOST_MS {
                        return None;
                    }
                    self.doing = Doing::Next;
                }
                Doing::Done => return None,
            }
        }
    }
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);
/// `LARP_SCENE_END=quit`: the title ends after the scene does.
static QUIT: AtomicBool = AtomicBool::new(false);

/// What `LARP_SCENE_THINGS` asks for: the image's base, the parts of it the title writes to, and how many metres.
static WATCH: std::sync::OnceLock<(usize, Vec<(usize, usize)>, f32)> = std::sync::OnceLock::new();
static THINGS: Mutex<Option<Things<Process>>> = Mutex::new(None);
/// The models `LARP_SCENE_THINGS_MODEL` names.
static MODELS: Mutex<Option<Models>> = Mutex::new(None);
static ROOMS: Mutex<Option<Rooms>> = Mutex::new(None);

impl models::Title for &dyn World {
    fn there(&self, streamed: u32) -> Option<bool> {
        self.model_there(streamed)
    }
    fn addition(&self, described: u64) -> Option<u64> {
        self.sets_aside(described)
    }
    fn described_by(&self, model: u64) -> Option<models::File> {
        World::described_by(*self, model)
    }
    fn streams(&self) -> Option<u64> {
        World::streams(*self)
    }
    fn ask_for(&self, model: u64) {
        self.ask_for_model(model);
    }
}

/// One frame of the watch on the title's things ([`things`]).
fn watch(frame: u32, scene: &mut Scene, world: &dyn World) {
    let Some((base, data, metres)) = WATCH.get() else { return };
    let Ok(mut things) = THINGS.try_lock() else { return };
    let things = things.get_or_insert_with(|| Things::new(Process, *base, data.clone(), *metres));
    let player = world.coords(world.player());
    let at = scene.place.as_ref().map_or(player, |to| [to.x, to.y, if let Height::Feet(z) = to.z { z } else { player[2] }]);
    let tell = |lines: Vec<String>| lines.iter().for_each(|line| tracing::info!("things: {line}, {}", stamp(frame)));
    if let Ok(mut models) = MODELS.try_lock()
        && let Some(models) = models.as_mut()
    {
        tell(models.tick(&Process, frame, &world, scene.list.is_some()));
    }
    if let Ok(mut rooms) = ROOMS.try_lock() {
        tell(rooms.get_or_insert_with(|| Rooms::new(*base)).tick(&Process, frame, at));
    }
    tell(things.tick(frame, at, world.room(at)));
    if let Some(shot) = scene.list.take() {
        tracing::info!("things: shot {shot}, within {metres} m of {at:.2?}, {}", stamp(frame));
        tell(things.all(at, &|thing| world.held(thing)));
    }
}

/// The parts of the image the title writes to: from where, and how many bytes.
fn written(info: &larp_pe::ImageInfo) -> Vec<(usize, usize)> {
    const WRITTEN: u32 = 0x8000_0000;
    info.sections.iter().filter(|s| s.characteristics & WRITTEN != 0).map(|s| (s.rva as usize, s.virtual_size as usize)).collect()
}

/// How long a frame is at least (`LARP_SCENE_PACE`).
static PACE: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();

/// Waits on the title's update thread until the frame has been as long as it has to be.
fn pace() {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let (Some(&frame), Ok(mut last)) = (PACE.get(), LAST.lock()) else { return };
    if let Some(left) = last.and_then(|last| frame.checked_sub(last.elapsed())) {
        std::thread::sleep(left);
    }
    *last = Some(std::time::Instant::now());
}

/// What `LARP_SCENE_PACE` says, as the time of a frame.
fn frame_time(text: &str) -> Option<Duration> {
    let frames = text.trim().parse::<f64>().ok().filter(|n| (1.0..=1000.0).contains(n))?;
    Some(Duration::from_secs_f64(1.0 / frames))
}

/// One tick on the title's script thread (`natives.rs`).
fn tick(frame: u32, ped_exists: bool, world: &dyn World) {
    pace();
    let may_end = {
        let Ok(mut scene) = SCENE.try_lock() else { return };
        let Some(scene) = scene.as_mut() else { return };
        match scene.tick(frame, ped_exists, world) {
            Some(End::Done) => tracing::info!("scene: finished"),
            Some(End::Lost(why)) => tracing::error!("scene: lost: {why}"),
            None => {}
        }
        if ped_exists {
            watch(frame, scene, world);
        }
        scene.may_end()
    };
    if may_end && QUIT.swap(false, Ordering::Relaxed) {
        tracing::info!("scene: the title ends (LARP_SCENE_END=quit)");
        crate::system::end("the scene has ended");
    }
}

/// The scene file, read (at most 1 MiB) and parsed.
fn read(file: &Path) -> Result<Vec<Step>, String> {
    use std::io::Read;
    let mut content = String::new();
    std::fs::File::open(file).map_err(|e| e.to_string())?.take(1_048_577).read_to_string(&mut content).map_err(|e| e.to_string())?;
    if content.len() > 1_048_576 {
        return Err("the scene is over 1 MiB".into());
    }
    parse(&content)
}

/// Where the shots go: `LARP_SCENE_SHOTS`; else the folder of the run's log
/// file (`LARP_LOG_FILE`); else `scenes` in `fallback`.
fn shots_folder(shots: Option<std::ffi::OsString>, log_file: Option<std::ffi::OsString>, fallback: &Path) -> PathBuf {
    if let Some(shots) = shots.filter(|s| !s.is_empty()) {
        return PathBuf::from(shots);
    }
    if let Some(parent) = log_file.as_deref().map(Path::new).and_then(Path::parent).filter(|p| !p.as_os_str().is_empty()) {
        return parent.to_path_buf();
    }
    fallback.join("scenes")
}

/// Whether the title ends with the scene: the words of `LARP_SCENE_END`.
fn quits(end: Option<&str>) -> bool {
    end == Some("quit")
}

/// With `LARP_SCENE=<file>`, puts the scene's hook in the title image at
/// `base` (of the build with this BLAKE3 hash) and starts the scene; says on
/// the log why not if it cannot (the build is not the one the addresses are
/// for, the file is not a scene). Without it nothing at all is done. Call
/// before the title runs.
pub fn install(base: usize, info: &larp_pe::ImageInfo, fallback: &Path) {
    let Some(file) = std::env::var_os("LARP_SCENE").filter(|v| !v.is_empty()).map(PathBuf::from) else {
        return;
    };
    let steps = match read(&file) {
        Ok(steps) => steps,
        Err(why) => {
            tracing::error!("scene: not run: {}: {why}", file.display());
            return;
        }
    };
    let camera = || if steps.iter().any(|s| matches!(s, Step::Camera(Some(_)) | Step::Near(_) | Step::Capture(..))) { camera::install(base, info.size_of_image as usize) } else { Ok(()) };
    if let Err(why) = natives::install(crate::title::BUILD, base, info).and_then(|()| camera()) {
        tracing::error!("scene: refused, not run: {why}");
        return;
    }
    if steps.iter().any(|s| matches!(s, Step::Capture(..))) {
        capture::expect();
    }
    let shots = shots_folder(std::env::var_os("LARP_SCENE_SHOTS"), std::env::var_os("LARP_LOG_FILE"), fallback);
    if let Err(why) = std::fs::create_dir_all(&shots) {
        tracing::warn!("scene: the shots folder {}: {why}", shots.display());
    }
    let end = larp_core::switch::word("LARP_SCENE_END", &["quit", "stay"]);
    QUIT.store(quits(end), Ordering::Relaxed);
    if let Some(metres) = std::env::var("LARP_SCENE_THINGS").ok().and_then(|v| v.trim().parse::<f32>().ok()).filter(|&m| m > 0.0) {
        let _ = WATCH.set((base, written(info), metres));
        tracing::info!("scene: what the title makes within {metres} m of each place is told (LARP_SCENE_THINGS)");
        let models = models::numbers(&std::env::var("LARP_SCENE_THINGS_MODEL").unwrap_or_default());
        if !models.is_empty() {
            let ask = std::env::var("LARP_SCENE_THINGS_ASK").is_ok_and(|v| v.trim() == "1");
            tracing::info!("scene: {} model(s) are watched{} (LARP_SCENE_THINGS_MODEL)", models.len(), if ask { " and asked for from the start" } else { "" });
            *MODELS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Models::new(base, &models, ask));
        }
    }
    if let Some(frame) = std::env::var("LARP_SCENE_PACE").ok().as_deref().and_then(frame_time) {
        let _ = PACE.set(frame);
        tracing::info!("scene: a frame takes {frame:?} at least (LARP_SCENE_PACE)");
    }
    process_ms();
    tracing::info!(
        "scene: {} step(s) from {}, shots to {}, then {}",
        steps.len(),
        file.display(),
        shots.display(),
        if quits(end) { "the title ends" } else { "the run goes on" }
    );
    *SCENE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Scene::new(steps, &shots, Box::new(Screen), process_ms, hustler_input::untouched_for));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Arc;

    use super::world::Fake;
    use super::*;

    thread_local! {
        static NOW_MS: Cell<u128> = const { Cell::new(0) };
        /// When the player last touched the controls.
        static TOUCH_MS: Cell<Option<u128>> = const { Cell::new(None) };
    }

    fn now() -> u128 {
        NOW_MS.with(Cell::get)
    }

    fn touched() -> Option<Duration> {
        TOUCH_MS.with(Cell::get).map(|at| Duration::from_millis((now() - at) as u64))
    }

    /// A presenter that writes a picture `take` asks of the scene (its polls) after it is asked for, or
    /// fails it, and keeps what it was asked.
    struct Camera {
        take: u32,
        fails: bool,
        waited: u32,
        pending: Option<PathBuf>,
        asked: Arc<Mutex<Vec<PathBuf>>>,
        /// Looks until the contact sheet is written.
        sheet: Cell<u32>,
    }

    impl Pictures for Camera {
        fn ask(&mut self, path: &Path) {
            self.asked.lock().unwrap().push(path.to_path_buf());
            self.pending = Some(path.to_path_buf());
            self.waited = 0;
        }

        fn film(&mut self, path: &Path, _: u32, _: u32) {
            self.ask(path);
        }

        fn answer(&mut self, path: &Path) -> Option<Result<(), String>> {
            if self.pending.as_deref() != Some(path) {
                return None;
            }
            self.waited = self.waited.saturating_add(1);
            if self.waited < self.take {
                return None;
            }
            self.pending = None;
            Some(if self.fails { Err("disk full".into()) } else { Ok(()) })
        }

        fn sheet(&mut self, _: &Path) {
            assert!(self.pending.is_none(), "a sheet holds the frame up before the picture is taken");
            self.sheet.set(5);
        }

        fn sheet_under_way(&self) -> bool {
            self.sheet.set(self.sheet.get().saturating_sub(1));
            self.sheet.get() != 0
        }

        fn capture(&mut self, folder: &Path, rules: &[u32], player: [f32; 3]) {
            self.ask(&folder.join(format!("{rules:?} of {player:?}")));
        }

        /// Looks from one other place, and is written.
        fn captured(&mut self) -> Turn {
            let path = self.pending.clone().unwrap();
            match self.answer(&path) {
                None if self.waited == 2 => Turn::Stand(Some(capture::Stand { at: [7.0, 8.0, 9.0], pitch: 0.0, heading: 0.0, fov: 40.0 })),
                None => Turn::Stand(None),
                Some(how) => Turn::Over(how.map(|()| "all of it".into())),
            }
        }

        fn no_capture(&mut self) {
            self.pending = None;
        }
    }

    fn scene(text: &str, take: u32, fails: bool) -> (Scene, Arc<Mutex<Vec<PathBuf>>>) {
        NOW_MS.with(|c| c.set(0));
        TOUCH_MS.with(|c| c.set(None));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let camera = Camera { take, fails, waited: 0, pending: None, asked: asked.clone(), sheet: Cell::new(0) };
        (Scene::new(parse(text).unwrap(), Path::new("/shots"), Box::new(camera), now, touched), asked)
    }

    /// Ticks at 100 ms a frame until the scene ends. Gives the end, the steps the world saw and the shots asked, in order.
    fn run(text: &str, take: u32, fails: bool) -> (End, Vec<String>, Vec<PathBuf>) {
        let (mut scene, asked) = scene(text, take, fails);
        let world = Fake::default();
        for frame in 0..10_000 {
            NOW_MS.with(|c| c.set(c.get() + 100));
            if let Some(end) = scene.tick(frame, true, &world) {
                return (end, world.did.take(), asked.lock().unwrap().clone());
            }
        }
        panic!("the scene never ended");
    }

    #[test]
    fn the_pace_is_a_number_of_frames_a_second() {
        assert_eq!(frame_time(" 30 "), Some(Duration::from_nanos(33_333_333)));
        assert!(["", "0", "-5", "fast", "NaN"].iter().all(|text| frame_time(text).is_none()));
    }

    #[test]
    fn a_scene_runs_its_steps_in_order_and_ends_after_its_last_shot_is_written() {
        let text = "go dock 10 20 3 90\nclock 21:30\nweather am_rain\nwait 2\nshot dock-night\nfilm dock 60\ngo pier 40 50 air\nshot pier";
        let (end, did, shots) = run(text, 3, false);
        assert_eq!(end, End::Done);
        let rain = joaat("am_rain");
        assert_eq!(did, ["go 10 20".to_owned(), "clock 21:30".into(), format!("weather {rain:#x}"), "go 40 50".into()]);
        assert_eq!(shots, ["dock-night.png", "dock.png", "pier.png"].map(|name| Path::new("/shots").join(name)));
    }

    /// The camera goes where a capture wants it and then back, whether it comes to anything or not: the scene goes on.
    #[test]
    fn a_capture_turns_the_camera_and_puts_it_back() {
        assert_eq!(parse("capture late\ncapture noon 0 8704 16384").unwrap(), [Step::Capture("late".into(), vec![]), Step::Capture("noon".into(), vec![0, 8704, 16384])]);
        for fails in [false, true] {
            let (end, mut did, asked) = run("camera 1 2 3 0 90\ncapture late 0 512\nwait 1\nshot after", 4, fails);
            assert_eq!(end, if fails { End::Lost("shot after: disk full".into()) } else { End::Done });
            let player = Fake::default().coords([1, 0]);
            assert_eq!(asked, [PathBuf::from("/shots/capture-late").join(format!("[0, 512] of {player:?}")), "/shots/after.png".into()]);
            did.dedup();
            assert_eq!(did, ["from 1 2 3", "from 7 8 9", "from 1 2 3", "title cameras"]);
        }
        // Whoever takes the controls has them at once.
        let (mut scene, _) = scene("capture late\nwait 1", u32::MAX, false);
        let world = Fake::default();
        for frame in 0..700 {
            NOW_MS.with(|c| c.set(c.get() + 100));
            assert_eq!(scene.tick(frame, true, &world), None);
        }
        assert!(matches!(scene.doing, Doing::Capture { .. }));
        TOUCH_MS.with(|c| c.set(Some(NOW_MS.with(Cell::get))));
        assert_eq!(scene.tick(700, true, &world), None);
        assert!(!matches!(scene.doing, Doing::Capture { .. }));
    }

    #[test]
    fn a_stick_is_held_until_the_next_place_or_the_end() {
        let (end, did, _) = run("go dock 10 20 3\nstick l 0 0.5\nstick r 1 0\nwait 1\nstick r 0 0\ngo pier 40 50 6\nstick l 0 -1\nwait 1", 1, false);
        assert_eq!(end, End::Done);
        let walk = |what: &str| format!("stick {what}");
        assert_eq!(did, ["go 10 20".into(), walk("false Some((0.0, 0.5))"), walk("true Some((1.0, 0.0))"), walk("true None"), walk("false None"), "go 40 50".into(), walk("false Some((0.0, -1.0))"), walk("false None")]);
        for wrong in ["stick l 0", "stick x 0 1", "stick l 0 1.5", "stick r a 0"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_drive_is_a_button_and_a_trigger_and_never_changes_the_view() {
        let (end, did, _) = run("go dock 10 20 3\nbutton y 0.4\ntrigger r 0.6\nwait 1\ntrigger r 0\ntrigger l 1\nwait 1", 1, false);
        assert_eq!(end, End::Done);
        assert_eq!(did, ["go 10 20", "button y 400ms", "trigger true Some(0.6)", "trigger true None", "trigger false Some(1.0)", "trigger false None", "buttons up"]);
        for wrong in ["trigger r", "trigger x 1", "trigger r -1", "button", "button q", "button y 0", "button VIEW", "button view 1"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_weather_is_the_joaat_hash_of_its_lower_case_name() {
        // The title's own hash of its clear-weather name.
        assert_eq!(joaat("AM_Sunny"), joaat("am_sunny"));
        assert_ne!(joaat("am_sunny"), joaat("am_rain"));
        assert_eq!(joaat(""), 0);
    }

    #[test]
    fn a_shot_from_elsewhere_than_the_place_gone_to_loses_the_run() {
        let far = |text: &str| {
            let (mut scene, asked) = scene(text, 1, false);
            let world = Fake::default();
            world.camera.set(Some([900.0, 0.0, 0.0]));
            for frame in 0..10_000 {
                NOW_MS.with(|c| c.set(c.get() + 100));
                // The camera follows at first, and stays behind from the wait on.
                world.follows_after.set(if matches!(scene.doing, Doing::Wait { .. }) { u32::MAX } else { world.follows_after.get() });
                if let Some(end) = scene.tick(frame, true, &world) {
                    return (end, asked.lock().unwrap().len());
                }
            }
            panic!("the scene never ended");
        };
        let (end, shots) = far("go dock 10 20 3\nwait 1\nshot a");
        assert!(matches!(&end, End::Lost(m) if m.starts_with("shot a: the camera is ")), "{end:?}");
        assert_eq!(shots, 0, "no picture of the wrong place");
        // With no `go` the view is the save's own, wherever its camera stands.
        assert_eq!(far("wait 1\nshot a"), (End::Done, 1));
    }

    #[test]
    fn a_step_after_a_shot_waits_for_the_file() {
        let (mut scene, asked) = scene("shot a\nclock 6:00", 200, false);
        let world = Fake::default();
        let mut frame = 0;
        while asked.lock().unwrap().is_empty() {
            frame += 1;
            assert!(frame < 2_000, "no shot asked");
            NOW_MS.with(|c| c.set(c.get() + 100));
            assert_eq!(scene.tick(frame, true, &world), None);
        }
        for _ in 0..50 {
            frame += 1;
            NOW_MS.with(|c| c.set(c.get() + 100));
            assert_eq!(scene.tick(frame, true, &world), None);
        }
        assert!(world.did.borrow().is_empty(), "a step ran before the shot was written: {:?}", world.did.borrow());
        let end = loop {
            frame += 1;
            assert!(frame < 5_000);
            NOW_MS.with(|c| c.set(c.get() + 100));
            if let Some(end) = scene.tick(frame, true, &world) {
                break end;
            }
        };
        assert_eq!(end, End::Done);
        assert_eq!(*world.did.borrow(), ["clock 6:0"]);
    }

    #[test]
    fn a_shot_that_fails_or_never_comes_loses_the_run() {
        for (name, take, fails, why) in [("failed", 2, true, "disk full"), ("never written", u32::MAX, false, "not written in 30 s")] {
            let (end, did, _) = run("shot a\nclock 6:00", take, fails);
            assert!(matches!(&end, End::Lost(m) if m.contains(why)), "case {name}: {end:?}");
            assert!(!did.iter().any(|d| d.starts_with("clock")), "case {name}: ran on after the shot: {did:?}");
        }
    }

    #[test]
    fn the_scene_waits_for_the_world_and_holds_while_the_ped_is_gone() {
        let (mut scene, _) = scene("clock 7:00", 1, false);
        let world = Fake::default();
        let up = READY_TICKS + AFTER_TICKS;
        for frame in 0..up - 2 {
            assert_eq!(scene.tick(frame, true, &world), None);
        }
        // The ped going away restarts its readiness, not the scene.
        assert_eq!(scene.tick(0, false, &world), None);
        for frame in 0..READY_TICKS - 1 {
            assert_eq!(scene.tick(frame, true, &world), None);
        }
        assert!(world.did.borrow().is_empty());
        assert_eq!(scene.tick(0, true, &world), Some(End::Done));
        assert_eq!(*world.did.borrow(), ["clock 7:0"]);
    }

    #[test]
    fn freeze_empty_and_hide_hold_the_world_until_the_scene_ends() {
        let text = "freeze on\nempty on\nplayer hide\nwait 1\nshot held";
        let (mut scene, _) = scene(text, 1, false);
        let world = Fake::default();
        let mut seen = Vec::new();
        for frame in 0..5_000 {
            NOW_MS.with(|c| c.set(c.get() + 100));
            let end = scene.tick(frame, true, &world);
            seen.extend(world.did.take());
            if end.is_some() {
                break;
            }
        }
        let order = |what: &str| seen.iter().position(|d| d == what).unwrap_or_else(|| panic!("no {what}: {seen:?}"));
        assert!(order("wind 0") < order("scale 0"));
        assert!(seen.contains(&"visible false".to_owned()));
        assert!(seen.contains(&"no population".to_owned()));
        // The end gives time and wind back and shows the player again.
        assert!(seen.contains(&"scale 1".to_owned()) && seen.contains(&"wind -1".to_owned()), "{seen:?}");
        assert!(world.hidings.get() <= 1);
    }

    #[test]
    fn whoever_takes_the_controls_keeps_them_and_the_game_does_not_end_under_their_hands() {
        let text = "go dock 10 20 3 90\ncamera 1 2 3 -4 90\nfreeze on\nwait 30\ngo pier 40 50 6 90\nshot pier";
        let (mut scene, asked) = scene(text, 1, false);
        let world = Fake::default();
        let tick = |scene: &mut Scene, touches: bool| {
            NOW_MS.with(|c| c.set(c.get() + 100));
            if touches {
                TOUCH_MS.with(|c| c.set(Some(now())));
            }
            let end = scene.tick(1, true, &world);
            (end, world.did.take())
        };
        while !matches!(scene.doing, Doing::Wait { .. }) {
            assert_eq!(tick(&mut scene, false).0, None);
        }
        tick(&mut scene, false);
        assert_eq!(tick(&mut scene, false).1, ["from 1 2 3", "scale 0"], "the scene has the camera, and time stands still");
        // One touch, and all of it is theirs. (The camera they turn is far off by the scene's lights.)
        assert_eq!(tick(&mut scene, true).1, ["title cameras", "scale 1", "wind -1"]);
        world.camera.set(Some([900.0, 0.0, 0.0]));
        world.follows_after.set(u32::MAX);
        let (mut end, mut did) = (None, Vec::new());
        for n in 0..1_000 {
            let (now, more) = tick(&mut scene, n % 50 == 0);
            did.extend(more);
            end = end.or(now);
        }
        // It went on with its steps, but nobody walked them, turned their camera or stopped time, and their view lost nothing.
        assert_eq!((end, asked.lock().unwrap().len()), (Some(End::Done), 1));
        assert_eq!(did, ["go 40 50"]);
        // The title stays as long as they play, and for a minute after.
        assert!(!scene.may_end());
        for _ in 0..590 - 50 {
            tick(&mut scene, false);
        }
        assert!(!scene.may_end());
        for _ in 0..60 {
            tick(&mut scene, false);
        }
        assert!(scene.may_end());
    }

    #[test]
    fn a_player_who_lets_go_of_the_controls_is_brought_back_and_the_wait_begins_again() {
        let (mut scene, asked) = scene("clock 12:00\ngo dock 10 20 3\ncamera 1 2 3 -4 90\nwait 30\nshot dock", 1, false);
        let world = Fake::default();
        let tick = |scene: &mut Scene, touches: bool| {
            NOW_MS.with(|c| c.set(c.get() + 100));
            if touches {
                TOUCH_MS.with(|c| c.set(Some(now())));
            }
            let end = scene.tick(1, true, &world);
            (end, world.did.take())
        };
        while !matches!(scene.doing, Doing::Wait { .. }) {
            assert_eq!(tick(&mut scene, false).0, None);
        }
        // They play for a while, and walk off.
        for _ in 0..100 {
            assert_eq!(tick(&mut scene, true).0, None);
        }
        world.at.set([500.0, 600.0, 3.0]);
        // Ten seconds after the last touch the scene goes back to its place and its time, by the title's camera, and only then takes its own again and
        // waits as long as it was to.
        let (mut end, mut did, mut ticks) = (None, Vec::new(), 0);
        while end.is_none() && ticks < 2_000 {
            let (now, more) = tick(&mut scene, false);
            did.extend(more);
            end = now;
            ticks += 1;
        }
        did.dedup();
        assert_eq!((end, asked.lock().unwrap().len()), (Some(End::Done), 1));
        assert_eq!(did, ["clock 12:0", "go 10 20", "from 1 2 3", "title cameras"]);
        assert!((400..500).contains(&ticks), "{ticks}");
    }

    #[test]
    fn a_camera_stays_until_the_next_go_and_a_scene_without_the_one_it_wants_is_lost() {
        let text = "go dock 10 20 3\ncamera 1 2 3 -4 90\nwait 1\nshot a\ngo pier 40 50 6\nwait 1\nshot b";
        let (end, mut did, shots) = run(text, 1, false);
        assert_eq!((end, shots.len()), (End::Done, 2));
        did.dedup();
        assert_eq!(did, ["go 10 20", "from 1 2 3", "go 40 50", "title cameras"].map(str::to_owned));
        let (mut scene, asked) = scene(text, 1, false);
        let world = Fake::default();
        world.no_camera.set(true);
        let end = (0..10_000).find_map(|frame| {
            NOW_MS.with(|c| c.set(c.get() + 100));
            scene.tick(frame, true, &world)
        });
        assert_eq!((end, asked.lock().unwrap().len()), (Some(End::Lost("no camera".into())), 0));
        assert_eq!(
            parse("camera 1 2 3 -4 90 35\ncamera off").unwrap(),
            [Step::Camera(Some(Pose { at: [1.0, 2.0, 3.0], pitch: -4.0, heading: 90.0, fov: 35.0 })), Step::Camera(None)]
        );
        for text in ["camera", "camera on", "camera 1 2 3 4", "camera 1 2 3 4 5 6 7", "camera 1 2 3 4 north"] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_camera_stands_by_the_player_and_flies_on_from_there() {
        let (end, did, _) = run("go dock 10 20 3\ncamera near 0 -5 2 -10 90\nwait 1\nfly by 0 100 0 0 90 1\nwait 2", 1, false);
        assert_eq!(end, End::Done);
        let first = did.iter().find(|d| d.starts_with("from ")).unwrap();
        let last = did.iter().rfind(|d| d.starts_with("from ")).unwrap();
        let [first, last] = [first, last].map(|d| d.split(' ').skip(1).map(|n| n.parse().unwrap()).collect::<Vec<f32>>());
        assert_eq!((first[0], first[1]), (10.0, 15.0));
        assert_eq!([last[0] - first[0], last[1] - first[1], last[2] - first[2]], [0.0, 100.0, 0.0]);
        for text in ["camera near", "camera near off", "camera near 1 2 3 4", "camera 1 2 3 4 5\nfly by 1 2 3 4 5"] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_camera_flies_while_the_scene_goes_on() {
        let pose = |x: f32, pitch: f32, heading: f32| Pose { at: [x, 2.0, 3.0], pitch, heading, fov: 35.0 };
        let flight = Flight { from: pose(0.0, -6.0, 350.0), to: Pose { fov: 0.0, ..pose(100.0, 6.0, 30.0) }, since_ms: 1000, ms: 5000 };
        assert_eq!(flight.at(1000), (pose(0.0, -6.0, 350.0), false));
        assert_eq!(flight.at(3500), (pose(50.0, 0.0, 370.0), false), "the shorter way round, by the same field of view");
        assert_eq!(flight.at(9000), (pose(100.0, 6.0, 390.0), true));
        // A picture on the way, far from the player; the second flight waits for the first, a `camera` does not.
        let (end, mut did, shots) = run("go dock 10 20 3\ncamera 0 0 0 0 0\nfly 100 0 0 0 0 10\nwait 5\nshot a\nfly 0 0 0 0 0 1\nwait 0.5\ncamera 7 7 7 0 0\nwait 1", 1, false);
        assert_eq!((end, shots.len()), (End::Done, 1));
        did.dedup();
        let at = |x: &str| did.iter().position(|d| d == &format!("from {x} 0 0"));
        assert!(at("50") < at("100") && at("99").is_some() && at("50").is_some(), "{did:?}");
        assert!(!did.contains(&"from 0 0 0".to_owned()) && did.ends_with(&["from 50 0 0", "from 7 7 7", "title cameras"].map(str::to_owned)), "{did:?}");
        for text in ["fly 1 2 3 4 5 6", "camera 1 2 3 4 5\nfly 1 2 3 4 5", "camera 1 2 3 4 5\nfly 1 2 3 4 5 0", "camera 1 2 3 4 5\ngo a 1 2 3\nfly 1 2 3 4 5 6"] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_scene_presses_keys_and_changes_settings() {
        let set = |key: &str, value: &str| Step::Set(key.into(), value.into());
        assert_eq!(
            parse("key F9\nkey down 7\nset taa off\nset panel_scale 150%\nset texture_detail 2 levels  down # words").unwrap(),
            [Step::Key(0x78, 1), Step::Key(0x28, 7), set("taa", "off"), set("panel_scale", "150%"), set("texture_detail", "2 levels down")]
        );
        // A setting that is none loses the run: the picture after it would show something else than it says. (Without a window keys go nowhere.)
        let (end, _, shots) = run("key f9\nset no_such_thing 1\nshot a", 1, false);
        assert!(matches!(&end, End::Lost(why) if why.contains("no_such_thing")), "{end:?}");
        assert!(shots.is_empty());
    }

    #[test]
    fn parse_reads_each_step_and_names_the_line_it_refuses() {
        let steps = parse(
            "# a comment\n\ngo dock 1 2 air:50 -  # trailing\nclock 9\nwait 0.25\nready 2\nweather AM_Fog\nshot dock.1\nfreeze\nfreeze off\nempty\nempty off\nplayer hide\nplayer show",
        )
        .unwrap();
        assert_eq!(
            steps,
            [
                Step::Go(Stop { name: "dock".into(), x: 1.0, y: 2.0, z: Height::Air(Some(50.0)), heading: None }),
                Step::Clock(9, 0),
                Step::Wait(250),
                Step::Ready(2000),
                Step::Weather("am_fog".into()),
                Step::Shot("dock.1".into()),
                Step::Freeze(true),
                Step::Freeze(false),
                Step::Empty(true),
                Step::Empty(false),
                Step::HidePlayer(true),
                Step::HidePlayer(false),
            ]
        );
        let refused = [
            ("go 1 2 3", 1),
            ("go a 1 2 north", 1),
            ("clock 6:00\nclock 24:00", 2),
            ("clock 6:60", 1),
            ("wait -1", 1),
            ("wait soon", 1),
            ("ready", 1),
            ("weather am-rain", 1),
            ("shot ../escape", 1),
            ("shot a/b", 1),
            ("shot", 1),
            ("shot a\nshot a", 2),
            ("shot a\nfilm a 60", 2),
            ("film a", 1),
            ("capture", 1),
            ("capture .a", 1),
            ("capture a many", 1),
            ("capture a 32768", 1),
            ("capture a 0 512 0", 1),
            ("capture a 1 2 3 4 5", 1),
            ("capture a\nshot a\ncapture a 0", 3),
            ("film a 1000", 1),
            ("film a 10 0", 1),
            ("film a 10 7", 1),
            ("film a 10 2 2", 1),
            ("jump 3", 1),
            ("freeze now", 1),
            ("empty yes", 1),
            ("freeze pause", 1),
            ("player", 1),
            ("key", 1),
            ("key f1", 1),
            ("key up 0", 1),
            ("key up 2 3", 1),
            ("set taa", 1),
        ];
        for (text, line) in refused {
            let why = parse(text).expect_err(text);
            assert!(why.starts_with(&format!("line {line}:")), "{text:?}: {why}");
        }
        assert!(parse("# only a comment\n").is_err());
    }

    /// A run whose scene cannot be read is a run for nothing: `HUSTLER_TEST_SCENES` is the folder of those to look at.
    #[test]
    #[ignore = "needs a folder of scenes"]
    fn the_scenes_of_a_folder_can_be_read() {
        let folder = std::env::var_os("HUSTLER_TEST_SCENES").expect("HUSTLER_TEST_SCENES");
        let mut wrong = Vec::new();
        for file in std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()) {
            let is = file.file_name().is_some_and(|name| name.to_string_lossy().starts_with("scene-")) && file.extension().is_some_and(|e| e == "txt");
            if !is {
                continue;
            }
            match parse(&std::fs::read_to_string(&file).unwrap()) {
                Err(why) => wrong.push(format!("{}: {why}", file.display())),
                Ok(steps) => wrong.extend(steps.iter().filter_map(|step| match step {
                    Step::Set(key, value) if key == MIRRORS => crate::render::mirror_leaves::levels(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == MIRROR_TREES && value == "default" => None,
                    Step::Set(key, value) if key == MIRROR_TREES => crate::engine::mirror_trees::times(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == TIMECYCLE => (!crate::engine::timecycle::can_be(value)).then(|| format!("{}: {value}", file.display())),
                    Step::Set(key, value) if key == WET => crate::engine::wet_ground::wet(value).is_none().then(|| format!("{}: {value}", file.display())),
                    Step::Set(key, value) if key == RAW_SHADOWS => crate::render::raw_shadows::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == CHECK => crate::render::whole::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == LAMP_RAYS => crate::render::views::structures::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == LAMP_HOUSING => crate::engine::lamp_shadows::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == STEADY_LIGHT => crate::render::steady_light::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == RAIN_VECTORS => crate::render::drops::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == QUICKNESS => crate::render::rrdecode::try_quickness(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == RR_INPUTS => crate::render::rrdecode::try_inputs(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == HAZE_GUIDES => crate::render::clear_air::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == LEAF_RECORDS => crate::render::micromaps::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == HAIR_NOISE => crate::render::even_noise::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == FIRST_FRAMES => crate::render::rrhit::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == MIRRORS_ASK => crate::render::paths::asks(value).is_none().then(|| format!("{}: {value}", file.display())),
                    Step::Set(key, value) if crate::render::paths::part(key, value).is_some() => {
                        crate::render::paths::part(key, value).and_then(Result::err).map(|why| format!("{}: {key}: {why}", file.display()))
                    }
                    Step::Set(key, value) if key == ASK_LIGHT => crate::render::paths::ask(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == BRIGHT_MASK => crate::render::rrmask::try_out(value).err().map(|why| format!("{}: {why}", file.display())),
                    Step::Set(key, value) if key == CALM_MIRRORS => crate::render::rrdecode::calm_mirrors(value).is_none().then(|| format!("{}: {value}", file.display())),
                    Step::Set(key, value) if key == NEAR_MIRRORS => crate::render::rrdecode::near_mirrors(value).is_none().then(|| format!("{}: {value}", file.display())),
                    Step::Set(key, value) if key == DOTS => crate::render::rrdecode::dots(value).is_none().then(|| format!("{}: {value}", file.display())),
                    Step::Set(key, value) => Some(format!("{}: {}", file.display(), crate::settings::named(key, value).err()?)),
                    _ => None,
                })),
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_go_reads_its_heading_and_its_height() {
        let steps = parse("go a 1 2 3 90\ngo b 4 5 air\ngo c 6 7 -8.5 -").unwrap();
        let [Step::Go(a), Step::Go(b), Step::Go(c)] = &steps[..] else { panic!("{steps:?}") };
        assert_eq!((a.heading, a.z), (Some(90.0), Height::Feet(3.0)));
        assert_eq!((b.heading, b.z), (None, Height::Air(None)));
        assert_eq!((c.heading, c.z), (None, Height::Feet(-8.5)));
    }

    #[test]
    fn the_test_spot_scene_parses_and_does_what_the_owner_asked() {
        let steps = parse(include_str!("../../../../docs/scenes/test-spot.txt")).unwrap();
        assert!(matches!(steps[..2], [Step::Empty(true), Step::Go(_)]), "the streets first, then there: {steps:?}");
        for want in [
            Step::Clock(12, 0),
            Step::Weather("sunny".into()),
            Step::HidePlayer(true),
            Step::Freeze(true),
            Step::Wait(5000),
        ] {
            assert!(steps.contains(&want), "{want:?} is not in {steps:?}");
        }
        assert!(matches!(steps.last(), Some(Step::Shot(_))), "the shot comes last: {steps:?}");
    }

    #[test]
    fn the_shots_go_where_asked_else_beside_the_log_else_beside_the_temp_folder() {
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        let temp = Path::new("data").join("temp");
        assert_eq!(shots_folder(os("shots"), os("logs/run.log"), &temp), Path::new("shots"));
        assert_eq!(shots_folder(os(""), os("logs/run.log"), &temp), Path::new("logs"));
        assert_eq!(shots_folder(None, os("logs/run.log"), &temp), Path::new("logs"));
        assert_eq!(shots_folder(None, os("run.log"), &temp), temp.join("scenes"), "a bare file name has no folder");
        assert_eq!(shots_folder(None, None, &temp), temp.join("scenes"));
    }

    #[test]
    fn the_title_ends_only_when_asked_to() {
        assert!(quits(Some("quit")));
        assert!(!quits(Some("stay")));
        assert!(!quits(None));
    }
}
