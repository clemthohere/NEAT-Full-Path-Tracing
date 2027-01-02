use super::*;
use crate::render::bindings::tests::{COMPUTE, Data};
use crate::render::broken;
use crate::render::compiled::Compiled;
use crate::render::compiled::tests::folder as test_folder;
use crate::render::desc::Stage;
use crate::render::pack::{name, tests::real};
use crate::render::pipelines::tests::compiled as program;
use crate::render::testgpu::Gpu;

/// The other process of [`another_process_compiles_what_is_missing`]: its folder.
const OTHER: &str = "HUSTLER_TEST_COMPILES";

#[test]
fn nothing_is_missing_only_for_what_was_looked_at() {
    let folder = test_folder("ready");
    std::fs::create_dir_all(&folder).unwrap();
    let file = |name: &str, bytes: usize| {
        let path = folder.join(name);
        std::fs::write(&path, vec![1; bytes]).unwrap();
        path
    };
    let (pack, list, kept) = (file("render.pack", 100), file("render.pipelines", 50), file(compiled::LIST, 64 + 48));
    let from = |program: &str, head: &[u8]| Ready::new(&folder, Path::new(program), head, &[pack.clone(), list.clone(), folder.join("not there")]);
    let ready = |head: &[u8]| from(r"D:\Games\VI\larp.exe", head);
    assert!(!ready(b"a card").is(), "nobody looked yet");
    ready(b"a card").say(None).unwrap();
    assert!(ready(b"a card").is() && !ready(b"another driver").is());
    // Windows keeps its half for one path, however that is written.
    assert!(from(r"d:\games\vi\LARP.exe", b"a card").is() && !from(r"D:\Games\Other\larp.exe", b"a card").is());
    // More is kept than then: that is as good. Less: somebody deleted it.
    file(compiled::LIST, 64 + 2 * 48);
    assert!(ready(b"a card").is());
    file(compiled::LIST, 64);
    assert!(!ready(b"a card").is());
    std::fs::remove_file(&kept).unwrap();
    assert!(!ready(b"a card").is());
    file(compiled::LIST, 64 + 48);
    assert!(ready(b"a card").is());
    // Another list, or the same one as another file.
    file("render.pipelines", 51);
    assert!(!ready(b"a card").is());
    ready(b"a card").say(None).unwrap();
    let other = std::time::SystemTime::now() + Duration::from_secs(100);
    std::fs::File::options().write(true).open(&list).unwrap().set_modified(other).unwrap();
    assert!(!ready(b"a card").is());
    ready(b"a card").say(None).unwrap();
    assert!(ready(b"a card").is());
    ready(b"a card").no_longer();
    assert!(!ready(b"a card").is());
    // Where Windows keeps its half there is nothing any more.
    ready(b"a card").say(Some(&Place { name: "0".into(), made: 5, bytes: 7 })).unwrap();
    assert!(!ready(b"a card").is());
    // Cut short, or something else.
    let name = ready(b"a card").file.file_name().unwrap().to_string_lossy().into_owned();
    for bytes in [0, 8, 24, 47, 49] {
        file(&name, bytes);
        assert!(!ready(b"a card").is(), "{bytes} bytes");
    }
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_few_that_cannot_be_do_not_keep_what_is_old() {
    assert!(few(0, 0) && few(6, 99_168) && few(991, 99_168));
    assert!(!few(992, 99_168) && !few(1, 99));
}

#[test]
fn both_see_the_same_sheet() {
    let one = Shared::new().unwrap();
    // (The other process has a handle of its own for the same memory.)
    let mut same = HANDLE::default();
    // SAFETY: plain calls about this process.
    unsafe {
        use windows::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle};
        use windows::Win32::System::Threading::GetCurrentProcess;
        let own = GetCurrentProcess();
        DuplicateHandle(own, one.memory.0, own, &mut same, 0, false, DUPLICATE_SAME_ACCESS).unwrap();
    }
    let other = Shared::of(Owned(same)).unwrap();
    assert_eq!((other.far(), other.names()), (Far::default(), Vec::new()));
    let far = Far { looked: 20, missing: 9, made: 3, work: 700, done: 500 };
    other.is(far);
    let names = [r"NVIDIA\DXCache\0002a91ab3aa6b95.nvph", r"D3DSCache\c20a976f3ebf293a\A.dxcache-shm"].map(str::to_owned);
    other.write(&names);
    assert_eq!((one.far(), one.names()), (far, names.to_vec()));
    // More than there is room for: whole names, as many as fit.
    let many: Vec<String> = (0..1000).map(|i| format!("a file with number {i:04}")).collect();
    other.write(&many);
    let read = one.names();
    assert_eq!(read, many[..read.len()]);
    assert_eq!(read.len(), (16 << 10) / (many[0].len() + 1));
}

#[test]
fn a_second_process_goes_on_where_the_first_one_ended() {
    let first = Far { looked: 100, missing: 80, made: 80, work: 1200, done: 1000 };
    let second = |work, done| Far { looked: 100, missing: 80, made: 0, work, done }.behind(first);
    // It counts its own work its own way, and does not know it at first.
    assert_eq!([second(0, 0), second(400, 0), second(400, 100), second(400, 400)].map(|far| far.done), [1000, 1000, 1050, 1200]);
    assert_eq!(second(400, 100), Far { done: 1050, ..first });
    // More than there are numbers for, on the way.
    let long = Far { work: 4_000_000_000, done: 0, ..first };
    assert_eq!(Far { work: 3_000_000, done: 1_500_000, ..first }.behind(long).done, 2_000_000_000);
}

/// Ours and many of the engine's are not compiled in one process, for what the driver keeps of those goes, and all that lies beside it.
#[test]
fn ours_wait_for_a_process_behind_which_nothing_is_deleted() {
    let sheet = |ours| {
        let sheet = Shared::new().unwrap();
        sheet.ours.store(ours, Release);
        sheet
    };
    assert_eq!([(true, 0), (true, MANY), (true, MANY + 1), (false, 99_000)].map(|(any, missing)| sheet(0).ours_go(any, missing)), [HERE, HERE, LATER, NONE]);
    // One that goes on behind a crash finds less missing, and the driver's file is the same.
    let first = sheet(0);
    assert_eq!([90_000, 10].map(|missing| first.ours_go(true, missing)), [LATER, LATER]);
    assert_eq!(sheet(HERE).ours_go(true, 90_000), HERE, "whoever started it wants them now");

    // What each process says (whole, something made from nothing, ours left), and whether it was told to make ours.
    let runs = |says: &[(bool, bool, bool)]| {
        let mut told = Vec::new();
        let came = one_after_another(&mut |ours| {
            let (whole, halves, later) = says[told.len()];
            told.push(ours);
            Ok(Came { far: Far::default(), whole, halves, later, names: Vec::new() })
        });
        (told, came.unwrap().whole)
    };
    let (nothing, made, left) = ((true, false, false), (true, true, false), (true, false, true));
    assert_eq!(runs(&[nothing]), (vec![false], true));
    assert_eq!(runs(&[made, nothing]), (vec![false; 2], true));
    // (What never stays is not made for ever.)
    assert_eq!(runs(&[made, made]), (vec![false; 2], true));
    // Everything anew: the engine's, its other halves, ours, and ours from disk.
    assert_eq!(runs(&[(true, true, true), left, made, nothing]), (vec![false, false, true, true], true));
    assert_eq!(runs(&[left, made, nothing]), (vec![false; 3], true));
    // The player quit.
    assert_eq!(runs(&[(false, true, true)]), (vec![false], false));
}

#[test]
fn how_long_it_takes_follows_the_last_half_minute() {
    let (mut speed, began) = (Speed::default(), Instant::now());
    let far = |done, work| Far { looked: 7, missing: 5, made: 1, work, done };
    let mut at = |s: u64, done| speed.left(began + Duration::from_secs(s), far(done, 10_000)).map(|l| l.as_secs());
    assert_eq!((at(0, 0), at(3, 300)), (None, None), "too early to say");
    assert_eq!(at(10, 1000), Some(90));
    // From here on it is ten times slower; half a minute later nothing of the first is counted any more.
    for s in 11..=60 {
        at(s, 1000 + 10 * (s as u32 - 10));
    }
    assert_eq!(at(61, 1510), Some(849));
    assert_eq!(at(62, 10_000), Some(0));
    // Nothing done for long: nobody knows.
    let mut speed = Speed::default();
    assert_eq!((speed.left(began, far(5, 10)), speed.left(began + Duration::from_secs(9), far(5, 10))), (None, None));
}

#[test]
fn work_is_shared_and_can_be_broken_off() {
    let done = Mutex::new(Vec::new());
    let mut looked = 0;
    let whole = each(100, 4, &mut |n| {
        looked = n;
        true
    }, &|i| lock(&done).push(i));
    let mut all = lock(&done).clone();
    all.sort_unstable();
    assert_eq!((whole, all, looked), (true, (0..100).collect(), 100));
    // What is begun is brought to its end, and no more is begun.
    let count = AtomicUsize::new(0);
    let whole = each(1_000_000, 4, &mut |_| false, &|_| {
        std::thread::sleep(Duration::from_millis(1));
        count.fetch_add(1, Relaxed);
    });
    assert!(!whole && count.load(Relaxed) < 1000, "{}", count.load(Relaxed));
    assert!(each(0, 4, &mut |_| true, &|_| unreachable!()));
}

#[test]
fn only_so_many_are_at_the_first_row_and_the_others_at_the_next() {
    let (at, most, done) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(Vec::new()));
    let does = |i: usize| {
        if i < 20 {
            most.fetch_max(at.fetch_add(1, Relaxed) + 1, Relaxed);
            std::thread::sleep(Duration::from_millis(5));
            at.fetch_sub(1, Relaxed);
        }
        lock(&done).push(i);
    };
    assert!(each_of(&[(20, 2), (300, usize::MAX)], 8, &mut |_| true, &does));
    let all = std::mem::take(&mut *lock(&done));
    assert_eq!(most.load(Relaxed), 2);
    assert!(all.iter().position(|&i| i == 319) < all.iter().position(|&i| i == 19), "nobody waited: {all:?}");
    let mut all = all;
    all.sort_unstable();
    assert_eq!(all, (0..320).collect::<Vec<_>>());
    // One thread does all of it, too, and a row may be empty.
    assert!(each_of(&[(0, 2), (3, 1), (2, usize::MAX)], 1, &mut |_| true, &does));
    assert_eq!(*lock(&done), [0, 1, 2, 3, 4]);
}

#[test]
fn of_ours_what_is_not_finished_is_made_the_longest_first() {
    let one = |name: Name, work: u32, lacks: bool| Ours { what: name.to_string(), name, work, lacks, make: Box::new(|| Ok(())) };
    let ours = [one(1, 5, false), one(2, 90, false), one(3, 40, true), one(4, 60, false)];
    let turn = |finished: &[Name]| {
        let mut turn: Vec<_> = ours.iter().collect();
        ours_in_turn(&mut turn, &|name| finished.contains(&name));
        turn.iter().map(|one| one.name).collect::<Vec<_>>()
    };
    assert_eq!(turn(&[]), [2, 4, 3, 1]);
    // (What the third needs of somebody else than the driver is gone.)
    assert_eq!(turn(&[2, 3]), [4, 3, 1]);
    assert_eq!(turn(&[1, 2, 3, 4]), [3]);
}

#[test]
fn what_is_wanted_most_goes_first_and_the_same_programs_not_at_once() {
    // A pipeline of a mesh and a pixel program, which cost as much as their sum.
    let of = |mesh: u64, pixel: u64| Pipeline { compute: None, mesh: Some(mesh), vertex: None, pixel: Some(pixel), graphics: None };
    let wanted = [
        (0, (of(1, 5), false)),
        (0, (of(1, 5), false)),
        (0, (of(90, 5), false)),
        // (Another form of the pixel program: the driver does not know that one.)
        (0, (of(1, 5), true)),
        (2, (of(1, 5), false)),
        (2, (of(1, 60), false)),
        (2, (of(300, 60), false)),
        (2, (of(1, 60), false)),
    ];
    let work = |p: &Pipeline| (p.mesh.unwrap() + p.pixel.unwrap()) as u32;
    let whole = |all: &[usize]| all.iter().map(|&i| (i, Missing::Whole)).collect::<Vec<_>>();
    let all = whole(&(0..wanted.len()).collect::<Vec<_>>());
    assert_eq!(in_turn(&wanted, &all, &work), [(2, 95), (0, 6), (3, 6), (1, AGAIN), (6, 360), (5, 61), (4, AGAIN), (7, AGAIN)]);
    // What was compiled in an earlier start is nothing the driver still knows.
    assert_eq!(in_turn(&wanted, &whole(&[1, 4, 7]), &work), [(1, 6), (7, 61), (4, AGAIN)]);
    assert!(in_turn(&wanted, &[], &work).is_empty());
    // Where the first half is kept, there is less to do.
    let some = [(5, Missing::Rest), (6, Missing::Rest), (7, Missing::Whole)];
    assert_eq!(in_turn(&wanted, &some, &work), [(6, 60), (5, 11), (7, AGAIN)]);
}

/// The largest of ours takes the driver a minute or two and is there within a second when it is on disk; a small one is there at once either way.
#[test]
fn one_of_ours_is_finished_when_it_came_from_disk() {
    assert_eq!([(400, 57_000), (43_000, 57_000), (90, 300), (300, 300)].map(|(ms, work)| from_disk(ms, work)), [true, false, true, false]);
}

/// Some pipelines of the engine's own list, as a list of its own.
fn some_of(list: &Path, every: usize, most: usize, to: &Path) -> usize {
    let have = std::fs::read(list).unwrap();
    let mut rest = &have[8..];
    let (mut out, mut n, mut taken) = (have[..8].to_vec(), 0, 0);
    while let Some((len, _)) = rest.split_first_chunk::<4>() {
        let (record, more) = rest.split_at(4 + u32::from_le_bytes(*len) as usize);
        if n % every == 0 && taken < most {
            out.extend(record);
            taken += 1;
        }
        (rest, n) = (more, n + 1);
    }
    std::fs::write(to, out).unwrap();
    taken
}

/// Both sides, with the game's own programs and the card: the other process compiles what is missing, says how far it is, ends when it is stopped (as
/// quitting in the window stops it), and the next one goes on there. What Windows has of it is known for as long as it is there.
#[test]
fn another_process_compiles_what_is_missing() {
    let Some(gpu) = Gpu::get() else { return };
    let pack = real();
    let engine = pack.with_extension("pipelines");
    let work_in = |folder: &Path| (folder.join("kept"), folder.join("some.pipelines"));
    let open = |folder: &Path| Compiled::open(folder, compiled::card(&gpu.device).unwrap());
    if let Some(folder) = std::env::var_os(OTHER).map(PathBuf::from) {
        let (kept, list) = work_in(&folder);
        let pipelines = Pipelines::with(&gpu.device, Arc::new(Pack::open(&pack).unwrap()), 0, Some(open(&kept).unwrap())).unwrap();
        let pipelines = pipelines.finishing(finished(&gpu.device, Some(&kept)).map(|[engines, _]| engines));
        let ended = work(pipelines, &[list], Vec::new(), &OfOurs { all: Vec::new(), finished: None }, 4, ByGame::handed());
        gone(if ended.is_ok() { 0 } else { 5 });
    }
    if !pack.is_file() || !engine.is_file() {
        eprintln!("the game's programs are not here: {}", pack.display());
        return;
    }
    let folder = test_folder("another");
    let (kept, list) = work_in(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let half = some_of(&engine, 1500, 24, &list) as u32;
    let other = || {
        let mut other = Command::new(std::env::current_exe().unwrap());
        other.args(["--exact", "render::prepare::tests::another_process_compiles_what_is_missing", "--test-threads=1"]).env(OTHER, &folder);
        other.stdout(std::process::Stdio::null());
        other
    };
    // Stopped at once, as quitting does: what is begun is ended and kept, and the next start below goes on there.
    assert!(!by_another(other(), false, &mut |_| false).unwrap().whole);
    let first = open(&kept).unwrap().len() as u32;
    assert!(first <= half);
    // The next one has the rest to do, one with a longer list what is new in it; what they compiled from nothing the one behind them finishes, and then
    // there is nothing left.
    let mut last = Far::default();
    let mut whole = |halves: bool| {
        let look = &mut |far| {
            last = far;
            true
        };
        let came = by_another(other(), false, look).unwrap();
        assert!(came.whole);
        assert_eq!((came.far, came.halves), (last, halves));
        assert_eq!(last.done < last.work, halves, "{last:?}: what is left for the next one is work, too");
        assert!(last.work >= last.missing * AGAIN.div_ceil(REST));
        (last, came.names)
    };
    let made = |far: Far| (far.made, far.missing);
    assert_eq!(made(whole(true).0), (half, half));
    assert_eq!(open(&kept).unwrap().len() as u32, half);
    assert_eq!(made(whole(false).0), (half - first, half - first));
    let n = some_of(&engine, 1500, 48, &list) as u32;
    assert_eq!(made(whole(true).0), (n - half, n - half));
    assert_eq!(open(&kept).unwrap().len() as u32, n);
    assert_eq!(made(whole(false).0), (n - half, n - half));
    let (far, names) = whole(false);
    // (Also then it says that it is at work.)
    assert_eq!((made(far), far.looked), ((0, 0), n));
    // Somebody emptied Windows' folder, as far as this knows: the other half is made of all of them, and no first one.
    if let Some(place) = Place::among(&names) {
        assert!(place.is_there() && place.bytes > 0);
        let list = || std::fs::read_dir(&kept).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|f| f.starts_with("finished-"));
        assert_eq!(list().collect::<Vec<_>>(), [format!("finished-{}.bin", place.name)]);
        std::fs::remove_file(kept.join(list().next().unwrap())).unwrap();
        assert_eq!(made(whole(false).0), (n, n));
        assert_eq!(open(&kept).unwrap().len() as u32, n);
        assert_eq!(made(whole(false).0), (0, 0));
    }
    // One that cannot do it says so: here somebody else writes the files.
    let held = open(&kept).unwrap();
    let why = by_another(other(), false, &mut |_| true).unwrap_err();
    assert!(why.contains("ended with"), "{why}");
    drop(held);
    // And one that is not there.
    assert!(by_another(Command::new(folder.join("nobody.exe")), false, &mut |_| true).is_err());
    let _ = std::fs::remove_dir_all(&folder);
}

/// How far several processes are together: what one that crashed had made counts, and nothing goes back while the next looks for what is missing.
#[test]
fn the_next_process_goes_on_where_one_crashed() {
    let far = |looked, missing, made, work, done| Far { looked, missing, made, work, done };
    let mut runs = Runs::default();
    assert_eq!(runs.far(far(100, 12, 5, 120, 50), false), far(100, 12, 5, 120, 50));
    assert!(runs.again(far(100, 12, 5, 120, 50), 0));
    assert_eq!(runs.far(far(40, 0, 0, 0, 0), false), far(100, 12, 5, 120, 50));
    assert_eq!(runs.far(far(100, 7, 1, 70, 10), false), far(100, 12, 6, 120, 60));
    // It came to its end, and one was left out.
    assert!(runs.again(far(100, 7, 6, 70, 60), 1));
    assert_eq!(runs.far(far(100, 0, 0, 0, 0), true), far(100, 11, 11, 110, 110));
    // Three that brought nothing are the last; one that found a pipeline out in between is none of them.
    let nothing = far(100, 7, 0, 70, 0);
    assert_eq!([1, 1, 2, 2, 2, 2].map(|listed| runs.again(nothing, listed)), [true, true, true, true, true, false]);
    // One that hands on because the memory gets short is no crash, however many do.
    let mut runs = Runs::default();
    assert!((1..HANDS_ON).all(|_| runs.hands_on(far(100, 90, 3, 900, 30))));
    assert_eq!(runs.far(far(40, 0, 0, 0, 0), false), Far::default());
    let (made, done) = ((HANDS_ON - 1) * 3, (HANDS_ON - 1) * 30);
    assert_eq!(runs.far(far(100, 7, 1, 70, 10), false), far(100, made + 7, made + 1, done + 70, done + 10));
    assert!(runs.again(far(100, 7, 1, 70, 10), 0));
    // But so many of them come to no end.
    assert!(!runs.hands_on(far(100, 7, 1, 70, 10)));
    let mut runs = Runs::default();
    assert_eq!((0..).take_while(|_| runs.again(far(9, 9, 1, 9, 1), 0)).count() as u32, Runs::MOST - 1);
    use std::os::windows::process::ExitStatusExt;
    assert_eq!([0xc000_0005, 0xc000_0017, 0xc000_013a, 1, 0].map(|code| crashed(ExitStatus::from_raw(code))), [true, true, false, false, false]);
}

/// The two processes alone, without a card: what crashes is found and left out, and what it had in hand beside that is made after all. The other process
/// goes through its numbers as [`all`] does through pipelines.
#[test]
fn a_process_that_crashes_has_one_behind_it() {
    use crate::render::broken::tests::{CRASHES, ONCE, crash_on_purpose};
    const OF: &str = "HUSTLER_TEST_CRASHING_ALONE";
    const FEW: &str = "HUSTLER_TEST_HANDS_ON";
    let read = |file: &Path| -> Vec<Name> { std::fs::read_to_string(file).unwrap_or_default().lines().map(|line| line.parse().unwrap()).collect() };
    if let Some(folder) = std::env::var_os(OF).map(PathBuf::from) {
        let game = ByGame::handed().expect("somebody started this");
        crash_on_purpose(&"the start");
        let (made, broken, writes) = (folder.join("made"), folder.join("broken"), Mutex::new(()));
        let add = |file: &Path, name: Name| {
            let _one = lock(&writes);
            std::fs::write(file, std::fs::read_to_string(file).unwrap_or_default() + &format!("{name}\n")).unwrap();
        };
        let hand = &game.sheet.hand;
        let suspects = hand.left(&mut |name, _| {
            add(&broken, name);
            game.sheet.listed.fetch_add(1, Release);
        });
        let (gone_before, out) = (read(&made), read(&broken));
        let mut left: Vec<Name> = (1..=20).filter(|name| !gone_before.contains(name) && !out.contains(name)).collect();
        left.sort_by_key(|name| !suspects.contains_key(name));
        let make = |n: usize| {
            let (name, of) = (left[n], format!("number {}.", left[n]));
            let at = suspects.get(&name).copied();
            at.inspect(|&at| hand.alone(at));
            let at = at.or_else(|| hand.begins(name, &of)).unwrap();
            crash_on_purpose(&of);
            add(&made, name);
            hand.ends(at);
        };
        let far = |made: usize| Far { looked: 20, missing: left.len() as u32, made: made as u32, work: left.len() as u32, done: made as u32 };
        let alone = suspects.len();
        each(alone, 1, &mut |made| game.goes_on(far(made)), &make);
        // (As one whose memory gets short.)
        let few = std::env::var(FEW).unwrap().parse().unwrap();
        let n = (left.len() - alone).min(few);
        each(n, 4, &mut |made| game.goes_on(far(alone + made)), &|n| make(alone + n));
        game.sheet.full.store((alone + n < left.len()).into(), Release);
        game.sheet.whole.store((alone + n == left.len()).into(), Release);
        gone(0);
    }
    let folder = test_folder("crashing-alone");
    std::fs::create_dir_all(&folder).unwrap();
    let start = |crashes: &str, few: usize| {
        let mut other = Command::new(std::env::current_exe().unwrap());
        other.args(["--exact", "render::prepare::tests::a_process_that_crashes_has_one_behind_it", "--test-threads=1"]);
        other.env(OF, &folder).env(CRASHES, crashes).env(ONCE, folder.join("crashed")).env(FEW, few.to_string()).stdout(std::process::Stdio::null());
        let mut all = Vec::new();
        let came = by_another(other, false, &mut |far| (all.push(far), true).1);
        assert!(all.is_sorted_by_key(|far| far.done), "{all:?}");
        (came.map(|came| came.whole), *all.last().unwrap())
    };
    let (came, far) = start("number 3.,number 11.,number 7.?", 20);
    assert_eq!((came, far.made, far.missing), (Ok(true), 18, 18));
    let sorted = |file: &str| {
        let mut all = read(&folder.join(file));
        all.sort_unstable();
        all
    };
    assert_eq!((sorted("broken"), sorted("made")), (vec![3, 11], (1..=20).filter(|n| ![3, 11].contains(n)).collect()));
    // One after another makes no more than six and hands on; the one crash in between is found out as before.
    ["broken", "made", "crashed"].iter().for_each(|file| drop(std::fs::remove_file(folder.join(file))));
    let (came, far) = start("number 11.", 6);
    assert_eq!((came, far.made, far.missing), (Ok(true), 19, 19));
    assert_eq!((sorted("broken"), sorted("made")), (vec![11], (1..=20).filter(|n| *n != 11).collect()));
    // Where it crashes whatever it does it is over after a few, and says so.
    let (came, _) = start("the start", 20);
    assert!(came.is_err_and(|why| why.contains("ended with")));
    assert_eq!(sorted("broken").len(), 1);
    let _ = std::fs::remove_dir_all(&folder);
}

/// A driver whose compiler crashes on one pipeline, takes memory without end over another, and crashes once on a third: all others are made, the two are
/// on the list, and the next start does not come near them. (Programs of our own: the game's are not needed.)
#[test]
fn a_pipeline_the_driver_crashes_on_does_not_stop_the_others() {
    use crate::render::broken::tests::{CRASHES, ONCE, TAKEN, crash_on_purpose};
    const OF: &str = "HUSTLER_TEST_CRASHING";
    const ALL: u64 = 12;
    let Some(gpu) = Gpu::get() else { return };
    let open = |folder: &Path| Compiled::open(folder, compiled::card(&gpu.device).unwrap()).unwrap();
    let files = |folder: &Path| (folder.join("kept"), folder.join("some.pack"), folder.join("some.pipelines"), folder.join("starts"));
    let one = |n: u32, name| Ours { what: format!("one of ours, {n}"), name, work: n, lacks: false, make: Box::new(move || (crash_on_purpose(&format!("ours {n}")), Ok(())).1) };
    if let Some(folder) = std::env::var_os(OF).map(PathBuf::from) {
        let (kept, pack, list, starts) = files(&folder);
        let before = std::fs::read(&starts).unwrap_or_default();
        std::fs::write(&starts, [&before[..], b"x"].concat()).unwrap();
        larp_core::logging::init();
        crash_on_purpose(&"the start");
        let before = Memory::now().unwrap().own;
        filling::watch(move |now| now.own > before + 6 * TAKEN as u64);
        let pack = Arc::new(Pack::open(&pack).unwrap());
        let pipelines = Pipelines::with(&gpu.device, pack, 0, Some(open(&kept))).unwrap();
        let [engines, ours] = finished(&gpu.device, Some(&kept)).map_or([None, None], |both| both.map(Some));
        let pipelines = pipelines.finishing(engines).without(broken(&gpu.device, Some(&kept)));
        let ended = work(pipelines, &[list], Vec::new(), &OfOurs { all: vec![one(1, 101), one(2, 102)], finished: ours }, 4, ByGame::handed());
        gone(if ended.is_ok() { 0 } else { 5 });
    }
    let folder = test_folder("crashing");
    std::fs::create_dir_all(folder.join("kept")).unwrap();
    let (kept, pack, list, starts) = files(&folder);
    let mut programs = Vec::new();
    for hash in 1..=ALL {
        let Some(code) = program("cs_6_0", &format!("[numthreads({hash}, 1, 1)] void main() {{}}")) else { return };
        programs.push((hash, 3, 0, Data::of(COMPUTE).written(), code));
    }
    std::fs::write(&pack, crate::render::pack::tests::written(&programs)).unwrap();
    let words = |hash: u64| [&[1, 5][..], &hash.to_le_bytes(), &[0]].concat();
    let records = (1..=ALL).flat_map(|hash| [&(words(hash).len() as u32).to_le_bytes()[..], &words(hash)].concat());
    std::fs::write(&list, created::TAG.iter().copied().chain(records).collect::<Vec<u8>>()).unwrap();
    // (From a place of its own, always the same: Windows' file of finished code belongs to the path, and the tests beside this one use it, too.)
    let program = folder.with_file_name("crashing.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    let start = |crashes: &str| {
        let mut other = Command::new(&program);
        other.args(["--exact", "render::prepare::tests::a_pipeline_the_driver_crashes_on_does_not_stop_the_others", "--test-threads=1"]);
        other.env(OF, &folder).env(CRASHES, crashes).env(ONCE, folder.join("crashed")).stdout(std::process::Stdio::null());
        let _ = std::fs::remove_file(&starts);
        let mut all = Vec::new();
        let came = by_another(other, false, &mut |far| (all.push(far), true).1).map(|came| came.whole);
        (came, *all.last().unwrap(), std::fs::read(&starts).unwrap().len(), all.is_sorted_by_key(|far| far.done))
    };
    let named = || {
        let text = std::fs::read_to_string(kept.join(broken::FILE)).unwrap_or_default();
        let mut all: Vec<String> = text.lines().skip(1).map(|line| line.split_once(' ').unwrap().1.to_owned()).collect();
        all.sort();
        all
    };
    const CRASHING: &str = "0000000000000003,0000000000000008!,0000000000000005?,ours 2";
    let (came, far, count, forward) = start(CRASHING);
    println!("{came:?}, {far:?}, {count} starts");
    assert_eq!(came, Ok(true));
    assert!(forward && far.made == far.missing, "{far:?}");
    assert_eq!(named(), ["compute 0000000000000003", "compute 0000000000000008", "one of ours, 2"]);
    assert_eq!(open(&kept).len() as u64, ALL - 2);
    // Each of the three crashed twice, among others or alone; the fourth once at the most by itself.
    assert!((5..=8).contains(&count), "{count} starts");
    // The next start leaves them alone.
    let (came, far, count, _) = start(CRASHING);
    assert_eq!((came, far.looked as u64, count), (Ok(true), ALL, 1));
    assert_eq!(named().len(), 3);
    // In play their draws have nothing to wait for, and the reason has the name; the others come from disk.
    {
        let pack = Arc::new(Pack::open(&pack).unwrap());
        let pipelines = Pipelines::with(&gpu.device, pack, 2, Some(open(&kept))).unwrap().without(broken(&gpu.device, Some(&kept)));
        let of = |hash| Pipeline { compute: Some(hash), mesh: None, vertex: None, pixel: None, graphics: None };
        let made = [3, 4, 5].map(|hash| pipelines.get(&of(hash), false));
        let there = made.each_ref().map(|made| made.wait(Duration::from_secs(20)).is_some());
        assert_eq!((there, pipelines.stats().from_disk), ([false, true, true], 2));
        let why = made[0].failed().unwrap();
        println!("{why}");
        assert!(why.starts_with("compute 0000000000000003: this driver's compiler crashes on it"), "{why}");
        assert_eq!(pipelines.keep(&of(3), false), Ok(false));
    }
    // Where it crashes whatever it does, it ends after a few tries, and no pipeline is blamed.
    let (came, _, count, _) = start("the start");
    assert!(came.is_err_and(|why| why.contains("ended with")) && count == Runs::IDLE as usize, "{count} starts");
    assert_eq!(named().len(), 3);
    let _ = std::fs::remove_file(&program);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_driver_that_refuses_everything_is_noticed() {
    use windows::Win32::Foundation::{E_INVALIDARG, E_OUTOFMEMORY};
    let why = |of: windows::core::HRESULT| format!("mesh 1 with pixel 2: the card refuses it: {}", windows::core::Error::from_hresult(of));
    assert!(for_memory(&why(E_OUTOFMEMORY)) && !for_memory(&why(E_INVALIDARG)));
    assert!(refuses(REFUSED, false, || true));
    // A few of them, one that was made, or a PC that has none left.
    assert!(!refuses(REFUSED - 1, false, || true) && !refuses(5000, true, || true) && !refuses(5000, false, || false));
}

/// The process that compiles ends because the driver refuses everything: nobody starts another, and the reason is said. (It needs no card.)
#[test]
fn nobody_goes_on_where_the_driver_refuses_everything() {
    const REFUSED_AT: &str = "HUSTLER_TEST_REFUSES";
    if let Some(starts) = std::env::var_os(REFUSED_AT) {
        let before = std::fs::read(&starts).unwrap_or_default();
        std::fs::write(&starts, [&before[..], b"x"].concat()).unwrap();
        ByGame::handed().unwrap().goes_on(Far { looked: 200, missing: 150, made: 130, ..Far::default() });
        gone(REFUSES);
    }
    let folder = test_folder("refuses");
    std::fs::create_dir_all(&folder).unwrap();
    let starts = folder.join("starts");
    let mut other = Command::new(std::env::current_exe().unwrap());
    other.args(["--exact", "render::prepare::tests::nobody_goes_on_where_the_driver_refuses_everything", "--test-threads=1"]);
    other.env(REFUSED_AT, &starts).stdout(std::process::Stdio::null());
    let why = by_another(other, false, &mut |_| true).map(|came| came.whole).unwrap_err();
    assert!(why.contains("clean installation"), "{why}");
    assert_eq!(std::fs::read(&starts).unwrap(), b"x");
    let _ = std::fs::remove_dir_all(&folder);
}

/// What it costs to have the engine's pipelines compiled: one line for each of some of them, in the file `HUSTLER_TEST_COSTS`. For the order they are
/// compiled in, and for saying how long it takes. It tells nothing in a program the driver already keeps something for: start it under a new name.
/// `HUSTLER_TEST_HOW`: `random` (so many as `HUSTLER_TEST_COUNT`), or `same` (some of each pixel program's, one after another).
#[test]
#[ignore = "a measurement"]
fn what_a_pipeline_costs() {
    let Some(gpu) = Gpu::get() else { return };
    let variable = |name: &str| std::env::var(name).ok();
    let pack = Arc::new(Pack::open(&real()).unwrap());
    let all = created::pipelines(&real().with_extension("pipelines")).unwrap();
    let count = |of: &dyn Fn(&Pipeline) -> Option<(u64, u64)>| all.iter().filter_map(of).collect::<std::collections::HashSet<_>>().len();
    println!(
        "{} pipelines: {} of compute ({} programs), {} without a pixel program ({} programs before it), {} pixel programs, {} pairs with one",
        all.len(),
        all.iter().filter(|p| p.compute.is_some()).count(),
        count(&|p| p.compute.map(|c| (c, 0))),
        all.iter().filter(|p| p.compute.is_none() && p.pixel.is_none()).count(),
        count(&|p| if p.compute.is_none() && p.pixel.is_none() { p.mesh.or(p.vertex).map(|v| (v, 0)) } else { None }),
        count(&|p| p.pixel.map(|p| (p, 0))),
        count(&|p| p.pixel.map(|x| (x, p.mesh.or(p.vertex).unwrap_or(0)))),
    );
    // (A plain row of numbers that looks like chance, the same every time.)
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut chance = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let most: usize = variable("HUSTLER_TEST_COUNT").and_then(|n| n.parse().ok()).unwrap_or(1500);
    // Groups: the pipelines of one are compiled one after another.
    let groups: Vec<Vec<usize>> = if variable("HUSTLER_TEST_HOW").as_deref() == Some("same") {
        let mut of = std::collections::BTreeMap::<u64, Vec<usize>>::new();
        all.iter().enumerate().filter_map(|(i, p)| Some((p.pixel?, i))).for_each(|(p, i)| of.entry(p).or_default().push(i));
        let mut many: Vec<_> = of.into_values().filter(|g| g.len() >= 6).collect();
        (0..most.min(many.len())).map(|_| many.swap_remove(chance(many.len()))).map(|g| g.into_iter().take(6).collect()).collect()
    } else {
        (0..most).map(|_| vec![chance(all.len())]).collect()
    };
    let folder = test_folder("costs");
    let kept = Compiled::open(&folder, compiled::card(&gpu.device).unwrap()).unwrap();
    let pipelines = Pipelines::with(&gpu.device, pack.clone(), 0, Some(kept)).unwrap();
    let lines = Mutex::new(vec!["group,place,index,kind,first,pixel,first_bytes,pixel_bytes,ms".to_owned()]);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() - 2);
    let began = Instant::now();
    each(groups.len(), threads, &mut |_| true, &|g| {
        for (place, &i) in groups[g].iter().enumerate() {
            let p = &all[i];
            let (first, stage) = if let Some(c) = p.compute { (c, Stage::Compute) } else if let Some(m) = p.mesh { (m, Stage::Mesh) } else { (p.vertex.unwrap_or(0), Stage::Vertex) };
            let bytes = |hash: u64, stage| pack.find(hash, stage).map_or(0, |f| f.code.len());
            let pixel = p.pixel.map_or(0, |h| bytes(h, Stage::Pixel));
            let began = Instant::now();
            let made = pipelines.keep(p, false);
            let ms = began.elapsed().as_secs_f64() * 1000.0;
            if made == Ok(true) {
                let line = format!("{g},{place},{i},{},{first:x},{:x},{},{pixel},{ms:.2}", name(stage), p.pixel.unwrap_or(0), bytes(first, stage));
                lock(&lines).push(line);
            }
        }
    });
    let lines = lock(&lines).join("\n");
    println!("{} compiled in {:.1} s with {threads} threads", lines.lines().count() - 1, began.elapsed().as_secs_f64());
    if let Some(file) = variable("HUSTLER_TEST_COSTS") {
        std::fs::write(file, lines).unwrap();
    }
    println!("kept beside it: {:?}", driver::files());
    drop(pipelines);
    let _ = std::fs::remove_dir_all(&folder);
}
