//! The game's trophies (`list.txt`), and the file that says how far the player is with each of them: `trophies.txt` in the player's folder.
//!
//! The launcher compiles this very file for its own page, so there is one list and one reader of the player's file: nothing here is Windows' or the
//! game's.
//!
//! What a report changes (a percentage never goes back, and what the save had already is not news) is as Darner and Tequila 0.7.2 have it
//! (GPL-3.0-or-later).
use std::io::Write as _;
use std::path::Path;
use std::sync::OnceLock;

/// One of the game's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trophy {
    pub name: &'static str,
    /// What to do for it.
    pub about: &'static str,
    /// In G; all together are 1000.
    pub worth: u32,
    /// The game does not say what to do until it is got.
    pub secret: bool,
}

impl Trophy {
    /// One of the few worth most.
    pub fn golden(&self) -> bool {
        self.worth >= 50
    }

    /// Its name and what to do for it, as a player may read them.
    pub fn told(&self, state: State) -> (&'static str, &'static str) {
        if self.secret && !state.got() { ("Secret trophy", "What it is for shows when you have it.") } else { (self.name, self.about) }
    }
}

/// All of them; the first is number 1.
pub fn list() -> &'static [Trophy] {
    static LIST: OnceLock<Vec<Trophy>> = OnceLock::new();
    LIST.get_or_init(|| include_str!("list.txt").lines().filter_map(trophy).collect())
}

fn trophy(line: &'static str) -> Option<Trophy> {
    let mut parts = line.strip_prefix('#').is_none().then(|| line.split('|').map(str::trim))?;
    let worth = parts.next()?;
    let (worth, secret) = worth.strip_suffix('*').map_or((worth, false), |worth| (worth, true));
    Some(Trophy { worth: worth.parse().ok()?, secret, name: parts.next()?, about: parts.next()? })
}

/// How far the player is with one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub percent: u8,
    /// When it was got, in seconds since 1970; nought: not yet, or before anybody counted.
    pub at: u64,
}

impl State {
    pub fn got(self) -> bool {
        self.percent >= 100
    }
}

/// What a report of the game's changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    Further,
    Got,
    /// This was the last one.
    All,
}

/// The first line of the file.
const HEAD: &str = "# NEAT trophies: number, percent, when it was got (seconds since 1970)";

/// How far the player is with all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept(Vec<State>);

impl Default for Kept {
    fn default() -> Self {
        Kept(vec![State::default(); list().len()])
    }
}

impl Kept {
    /// By number less one, as in [`list`].
    pub fn states(&self) -> &[State] {
        &self.0
    }

    /// The game says that `number` is at `percent`; `at`: what to write down as the time, if that means it is got.
    pub fn report(&mut self, number: u32, percent: u32, at: u64) -> Option<News> {
        let state = self.0.get_mut((number as usize).checked_sub(1)?)?;
        let percent = u8::try_from(percent).ok().filter(|percent| (state.percent + 1..=100).contains(percent))?;
        state.percent = percent;
        if !state.got() {
            return Some(News::Further);
        }
        state.at = at;
        Some(if self.0.iter().all(|state| state.got()) { News::All } else { News::Got })
    }

    /// None: this is no such file.
    fn of(text: &str) -> Option<Kept> {
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        lines.next()?.starts_with(&HEAD[..HEAD.find(':')?]).then_some(())?;
        let mut kept = Kept::default();
        for line in lines {
            let mut numbers = line.split_whitespace().map_while(|word| word.parse::<u64>().ok());
            let (Some(number), Some(percent)) = (numbers.next(), numbers.next()) else { continue };
            let state = usize::try_from(number).ok().and_then(|n| kept.0.get_mut(n.checked_sub(1)?));
            if let Some(state) = state {
                *state = State { percent: percent.min(100) as u8, at: numbers.next().filter(|_| percent >= 100).unwrap_or(0) };
            }
        }
        Some(kept)
    }

    fn text(&self) -> String {
        let line = |(i, state): (usize, &State)| match *state {
            State { percent: 0, .. } => None,
            State { percent, at: 0 } => Some(format!("{} {percent}\n", i + 1)),
            State { percent, at } => Some(format!("{} {percent} {at}\n", i + 1)),
        };
        let lines: String = self.0.iter().enumerate().filter_map(line).collect();
        format!("{HEAD}\n{lines}")
    }

    /// `Ok(None)`: there is no file yet, or one that is none of these (`Err` if it could not be read: then it may well be one, and must not be
    /// written over).
    pub fn read(file: &Path) -> std::io::Result<Option<Kept>> {
        match std::fs::read(file) {
            Ok(bytes) => Ok(Kept::of(&String::from_utf8_lossy(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Either all of it is there afterwards, or what was there before.
    pub fn write(&self, file: &Path) -> std::io::Result<()> {
        let new = file.with_extension("new");
        let written = std::fs::File::create(&new).and_then(|mut to| {
            to.write_all(self.text().as_bytes())?;
            to.sync_all()
        });
        written.and_then(|()| std::fs::rename(&new, file)).inspect_err(|_| _ = std::fs::remove_file(&new))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_whole() {
        let list = list();
        assert_eq!((list.len(), list.iter().map(|t| t.worth).sum::<u32>()), (54, 1000));
        assert!(list.iter().all(|t| !t.name.is_empty() && !t.about.is_empty()));
        let numbers = |of: fn(&Trophy) -> bool| list.iter().enumerate().filter(|(_, t)| of(t)).map(|(i, _)| i + 1).collect::<Vec<_>>();
        assert_eq!((numbers(|t| t.secret), numbers(Trophy::golden)), (vec![46, 47, 48, 49], vec![6, 13]));
        assert!(include_str!("list.txt").lines().all(|line| line.starts_with('#') || trophy(line).is_some()));
    }

    #[test]
    fn a_report_counts_once_and_never_goes_back() {
        let mut kept = Kept::default();
        assert_eq!([(34, 74), (34, 20), (34, 74), (34, 100), (34, 100)].map(|(n, p)| kept.report(n, p, 9)), [Some(News::Further), None, None, Some(News::Got), None]);
        assert_eq!(kept.states()[33], State { percent: 100, at: 9 });
        let secret = &list()[45];
        assert_eq!([State::default(), kept.states()[33]].map(|state| secret.told(state).0 == secret.name), [false, true]);
        // What there is none of, or no percentage.
        assert!([(0, 100), (55, 100), (u32::MAX, 100), (3, 0), (3, 101), (3, 356)].iter().all(|&(n, p)| kept.report(n, p, 9).is_none()));
        let last = (1..=54).filter_map(|n| kept.report(n, 100, 10)).collect::<Vec<_>>();
        assert_eq!((last.len(), last.iter().filter(|n| **n == News::All).count(), last.last()), (53, 1, Some(&News::All)));
    }

    #[test]
    fn it_is_written_and_read_again() {
        let folder = std::env::temp_dir().join(format!("neat-trophies-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("trophies.txt");
        assert_eq!(Kept::read(&file).unwrap(), None);
        let mut kept = Kept::default();
        kept.write(&file).unwrap();
        assert_eq!(Kept::read(&file).unwrap(), Some(kept.clone()), "nothing yet is something to know, too");
        (kept.report(1, 100, 0), kept.report(14, 40, 5), kept.report(54, 100, 1_797_494_461));
        kept.write(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("{HEAD}\n1 100\n14 40\n54 100 1797494461\n"));
        assert_eq!(Kept::read(&file).unwrap(), Some(kept));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing is left over");
        // What somebody wrote into it by hand does no harm.
        let odd = Kept::of(&format!("\u{feff}{HEAD}\r\n\r\n7 30\r\nx 3\n0 100\n99 100 1\n8 900 5 6\n9 -1\n10 50 77")).unwrap();
        assert_eq!([7, 8, 9, 10].map(|n| odd.states()[n - 1]).map(|s| (s.percent, s.at)), [(30, 0), (100, 5), (0, 0), (50, 0)]);
        assert_eq!((Kept::of(""), Kept::of("{ \"schema\": 1 }")), (None, None));
        // One that cannot be read is no empty one.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(Kept::read(&file).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
