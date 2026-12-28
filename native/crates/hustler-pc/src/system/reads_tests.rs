use super::super::files::tests::{Folder, bytes, stream, threads};
use super::*;

fn read_from(from: Source, stored: usize, packing: Packing, out: &mut [u8]) -> Read {
    Read { from, stored: stored as u32, packing, to: out.as_mut_ptr() as usize, bytes: out.len() as u32 }
}

/// What is urgent goes first, and nothing waits for ever.
#[test]
fn every_kind_gets_its_share() {
    let mut lanes = Lanes::default();
    let mut there = [0; 64];
    let left = Arc::new(Left::default());
    let mut add = |lanes: &mut Lanes, lane: usize, n: usize| {
        let read = read_from(Source::Memory(lane + 1), 64, Packing::None, &mut there);
        lanes.add(lane, (0..n).map(|_| Underway::new(read, left.clone())));
    };
    for lane in [SOMETIME, SOON, URGENT] {
        add(&mut lanes, lane, 100);
    }
    let next = |lanes: &mut Lanes| match lanes.next()?.read.from {
        Source::Memory(at) => Some(at - 1),
        Source::File(..) => None,
    };
    assert_eq!(next(&mut lanes), Some(URGENT));
    let mut taken = [1, 0, 0];
    for _ in 1..42 {
        taken[next(&mut lanes).unwrap()] += 1;
    }
    assert!((30..=33).contains(&taken[URGENT]) && (7..=9).contains(&taken[SOON]) && (2..=3).contains(&taken[SOMETIME]), "{taken:?}");
    // Whoever comes back after a while has not saved up for it.
    while next(&mut lanes).is_some() {}
    add(&mut lanes, SOMETIME, 50);
    for _ in 0..40 {
        next(&mut lanes);
    }
    add(&mut lanes, URGENT, 50);
    let first: Vec<_> = (0..12).filter_map(|_| next(&mut lanes)).collect();
    assert!(first.iter().filter(|&&lane| lane == URGENT).count() >= 10 && first.contains(&SOMETIME) || first.iter().all(|&lane| lane == URGENT), "{first:?}");
}

/// What was paid while nobody else waited is not held against anybody later.
#[test]
fn a_kind_that_has_loaded_much_does_not_wait_for_the_others_to_have_loaded_as_much() {
    let mut lanes = Lanes::default();
    let mut there = [0; 64];
    let left = Arc::new(Left::default());
    let mut add = |lanes: &mut Lanes, lane: usize, n: usize| {
        let read = read_from(Source::Memory(lane + 1), 64, Packing::None, &mut there);
        lanes.add(lane, (0..n).map(|_| Underway::new(read, left.clone())));
    };
    let taken = |lanes: &mut Lanes, n: usize| {
        let mut taken = [0; 3];
        for _ in 0..n {
            if let Some(Underway { read: Read { from: Source::Memory(at), .. }, .. }) = lanes.next() {
                taken[at - 1] += 1;
            }
        }
        taken
    };
    // The game starts: 5000 urgent reads, alone.
    add(&mut lanes, URGENT, 5000);
    assert_eq!(taken(&mut lanes, 5001), [5000, 0, 0]);
    // Then the player is somewhere else: a little later than the others come urgent ones.
    add(&mut lanes, SOMETIME, 1000);
    add(&mut lanes, SOON, 1000);
    assert_eq!(taken(&mut lanes, 5), [0, 4, 1]);
    add(&mut lanes, URGENT, 100);
    let [urgent, soon, sometime] = taken(&mut lanes, 42);
    assert!((30..=34).contains(&urgent) && (6..=9).contains(&soon) && (1..=3).contains(&sometime), "{urgent} {soon} {sometime}");
}

/// While urgent reads keep coming one thread stays free for the next of them; else all of them do what is wanted sometime.
#[test]
fn one_thread_stays_free_while_urgent_reads_come() {
    assert_eq!([1, 2, 3, 6].map(kept_free), [None, None, Some(2), Some(5)]);
    let mut there = [0; 64];
    let left = Arc::new(Left::default());
    let mut add = |lanes: &mut Lanes, lane: usize, n: usize| {
        let read = read_from(Source::Memory(1), 64, Packing::None, &mut there);
        lanes.add(lane, (0..n).map(|_| Underway { lane, ..Underway::new(read, left.clone()) }));
    };
    let next = |lanes: &mut Lanes| lanes.next().map(|next| next.lane);
    let mut lanes = Lanes { most: Some(2), ..Lanes::default() };
    // Nothing urgent came yet, as while the game loads.
    add(&mut lanes, SOMETIME, 12);
    for _ in 0..4 {
        assert_eq!((next(&mut lanes), lanes.spare()), (Some(SOMETIME), true));
    }
    for urgent in [URGENT, SOON] {
        add(&mut lanes, urgent, 1);
        assert_eq!((lanes.spare(), next(&mut lanes), next(&mut lanes)), (false, Some(urgent), None));
        // The next one finds a thread.
        add(&mut lanes, urgent, 1);
        assert_eq!(next(&mut lanes), Some(urgent));
    }
    lanes.over(URGENT);
    assert_eq!((next(&mut lanes), lanes.sometime), (None, 4));
    (0..3).for_each(|_| lanes.over(SOMETIME));
    assert_eq!((lanes.spare(), next(&mut lanes), lanes.spare(), next(&mut lanes)), (true, Some(SOMETIME), false, None));
    // None of the urgent ones for a while: whoever comes back wakes the one that sleeps.
    lanes.pressed = Instant::now().checked_sub(Lanes::PRESSED);
    assert_eq!((lanes.spare(), next(&mut lanes)), (true, Some(SOMETIME)));
}

#[test]
fn it_knows_what_is_being_read_into() {
    let mut places = Places::default();
    places.add(0x10_0000, 1, 0x1000);
    places.add(0x10_0000, 2, 0x100);
    places.add(0x100_0000, 3, 5 << 20);
    let any = |places: &Places, at: usize, bytes: usize| places.any_in(at, bytes);
    assert!(any(&places, 0x10_0FFF, 1) && any(&places, 0xF_FFFF, 2) && any(&places, 0, 0x200_0000));
    assert!(!any(&places, 0x10_1000, 0x1000) && !any(&places, 0xF_0000, 0x1_0000));
    assert!(any(&places, 0x14F_FFFF, 1) && !any(&places, 0x150_0000, 0x1000));
    places.remove(0x10_0000, 1);
    assert!(any(&places, 0x10_00FF, 1) && !any(&places, 0x10_0100, 0xF00));
    places.remove(0x10_0000, 2);
    places.remove(0x100_0000, 3);
    assert!(!any(&places, 0, usize::MAX));
}

/// Bytes come from files and from memory, packed or not, and what is behind the end of a stream is nought.
#[test]
fn reads_end_up_in_their_places() {
    threads();
    let folder = Folder::new("reads");
    let says = bytes(50_000, 11);
    let mut all = bytes(333, 12);
    all.extend(stream(&says));
    let n = all.len() - 333;
    let file = folder.file("a.bin", &all).file();
    let (mut a, mut b, mut c, mut d) = (vec![1; 50_000], vec![1; 60_000], vec![1; 50_000], vec![1; 333]);
    let packed = stream(&says);
    let good = now(vec![
        read_from(Source::File(file, 333), n, Packing::Stream, &mut a),
        read_from(Source::File(file, 333), n, Packing::Stream, &mut b),
        read_from(Source::Memory(packed.as_ptr() as usize), packed.len(), Packing::Stream, &mut c),
        read_from(Source::File(file, 0), 333, Packing::None, &mut d),
    ]);
    assert!(good && a == says && c == says && d == all[..333]);
    assert!(b[..50_000] == says && b[50_000..].iter().all(|&byte| byte == 0));
    // One or two are read by whoever asks.
    a.fill(0);
    assert!(now(vec![read_from(Source::File(file, 333), n, Packing::Stream, &mut a)]) && a == says);
}

/// What cannot be read is nought, whoever waits goes on, and it is counted.
#[test]
fn a_read_that_fails_ends_too() {
    threads();
    let folder = Folder::new("fails");
    let mut all = stream(&bytes(5000, 13));
    all[2000] ^= 0x40;
    let file = folder.file("a.bin", &all).file();
    for ask in [1, 5] {
        let mut out = vec![vec![1; 5000]; ask];
        assert!(!now(out.iter_mut().map(|out| read_from(Source::File(file, 0), all.len(), Packing::Stream, out)).collect()));
        assert!(out.iter().flatten().all(|&byte| byte == 0));
    }
    let mut out = vec![1; 100];
    assert!(!now(vec![read_from(Source::File(file, all.len() as u64 - 50), 100, Packing::None, &mut out)]));
    assert!(out.iter().all(|&byte| byte == 0));
}

/// What cannot be read for a moment is read a moment later.
#[test]
fn a_file_that_is_out_of_reach_for_a_moment_is_read_all_the_same() {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LockFileEx, UnlockFile};
    threads();
    let folder = Folder::new("moment");
    let all = bytes(20_000, 14);
    let file = folder.file("a.bin", &all).file();
    // Another one's lock on some of it: reads of that fail, others do not.
    let other = std::fs::File::open(folder.0.join("a.bin")).unwrap();
    let locked = std::thread::scope(|s| {
        // SAFETY: a file that is open, and a structure of numbers.
        unsafe {
            let mut place = std::mem::zeroed();
            assert!(LockFileEx(other.as_raw_handle(), LOCKFILE_EXCLUSIVE_LOCK, 0, 10_000, 0, &mut place) != 0);
        }
        let before = crate::system::files::AGAIN.load(Relaxed);
        let mut out = vec![1; 1000];
        assert!(now(vec![read_from(Source::File(file, 15_000), 1000, Packing::None, &mut out)]) && out == all[15_000..16_000]);
        let (tells, begins) = std::sync::mpsc::channel();
        let reader = s.spawn(move || {
            let began = Instant::now();
            tells.send(()).unwrap();
            let mut out = vec![1; 20_000];
            let ok = now(vec![read_from(Source::File(file, 0), 20_000, Packing::None, &mut out)]);
            (ok, out, began.elapsed())
        });
        begins.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(60));
        // SAFETY: as above.
        assert!(unsafe { UnlockFile(other.as_raw_handle(), 0, 0, 10_000, 0) } != 0);
        let (ok, out, took) = reader.join().unwrap();
        assert!(ok && out == all, "it was given up");
        assert!(crate::system::files::AGAIN.load(Relaxed) >= before + 2);
        took
    });
    assert!(locked >= std::time::Duration::from_millis(60), "{locked:?}");
}

/// Many at once from many threads: all of them right, and nothing is left on the way.
#[test]
fn many_threads_ask_at_once() {
    threads();
    let folder = Folder::new("crowd");
    let says = bytes(1 << 20, 14);
    let file = folder.file("a.bin", &says).file();
    std::thread::scope(|scope| {
        for t in 0..6u32 {
            let says = &says;
            scope.spawn(move || {
                let mut out = vec![0u8; 64 * 3000];
                for round in 0..20u32 {
                    out.fill(0);
                    let from = |i: usize| (bytes(4, t * 1000 + round * 70 + i as u32)[1] as usize * 3989 + i * 7) % ((1 << 20) - 3000);
                    let left = Arc::new(Left::default());
                    let reads: Vec<_> = out.chunks_mut(3000).enumerate().map(|(i, out)| read_from(Source::File(file, from(i) as u64), 3000, Packing::None, out)).collect();
                    left.add(reads.len());
                    let first = reads[0].to;
                    start((t % 3) as usize, reads.into_iter().map(|read| Underway::new(read, left.clone())).collect());
                    left.wait();
                    assert!(!into(first, 64 * 3000), "round {round}");
                    for (i, out) in out.chunks(3000).enumerate() {
                        assert!(out == &says[from(i)..from(i) + 3000], "thread {t}, round {round}, read {i}");
                    }
                }
            });
        }
    });
}
