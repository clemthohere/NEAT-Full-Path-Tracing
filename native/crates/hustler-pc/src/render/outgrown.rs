//! What Windows keeps of programs there are no longer (`docs/PC_RENDER.md`, "Pipelines before play").
//!
//! The file in which Windows keeps the finished code of our pipelines ([`Place`](super::driver::Place)) only grows: with a version whose programs are
//! others it has the code of theirs behind that of the last ones, one or two GB each time, and nothing can be taken out of it again. But where nearly all
//! programs are others, nearly all pipelines are compiled anew, whatever is there. So the file goes before that, and Windows makes a new one.
//!
//! That can only be while nobody has it open, so before there is a device. No pipeline has a name by then. What is compared are the programs of the pack,
//! by a number for each ([`Pack::numbers`]), with those of the last start, which are written down for that: half a MB, when the pack is another one.
use std::collections::HashSet;
use std::path::Path;

use super::pack::Pack;
use super::start::{Places, folder};
use super::{driver, finished, prepare};

const TAG: &[u8; 8] = b"HPCSEEN1";
/// The mark, the pack's length and time, how many numbers there are.
const HEAD: usize = 8 + 16 + 8;

/// Looks whether the programs are others than those of the last start from this path, and whether what Windows has of them is to go for that.
pub fn before_card(places: &Places) {
    // (Where a start does not look for what is missing, it would be compiled while somebody plays.)
    let Some(folder) = folder(places).filter(|_| prepare::looks()) else { return };
    let (Ok(program), Some(local)) = (std::env::current_exe(), driver::local()) else { return };
    match look(&folder, &program, &places.programs, &local) {
        Ok(None) => {}
        Ok(Some(bytes)) => {
            tracing::info!("PC renderer: the programs are others than in the last start: what Windows had kept of those is deleted, {} MiB", bytes >> 20);
        }
        Err(why) => tracing::info!("PC renderer: what Windows keeps of programs there are no longer stays: {why}"),
    }
}

/// How many bytes went, if any did.
fn look(folder: &Path, program: &Path, pack: &Path, local: &Path) -> std::io::Result<Option<u64>> {
    let is = pack.metadata()?;
    let time = is.modified()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos() as u64);
    let file = folder.join(format!("seen-{:016x}.bin", prepare::number(program)));
    let (key, have) = ([is.len(), time].map(u64::to_le_bytes).concat(), std::fs::read(&file).unwrap_or_default());
    let before = have.strip_prefix(TAG);
    if before.is_some_and(|before| before.starts_with(&key)) {
        return Ok(None);
    }
    let now = Pack::numbers(pack)?;
    let before = before.and_then(|before| {
        let numbers = before.get(HEAD - TAG.len()..)?.as_chunks::<8>().0;
        // (One that was cut short does not say what was there.)
        (have.len() == HEAD + 8 * numbers.len() && have[HEAD - 8..HEAD] == (numbers.len() as u64).to_le_bytes()).then_some(numbers)
    });
    let others = before.is_some_and(|before| nearly_all(&now, &before.iter().map(|n| u64::from_le_bytes(*n)).collect()));
    // First this: a start that is broken off behind it leaves a large file, not one that goes again when half of it is made anew.
    let numbers = now.iter().flat_map(|n| n.to_le_bytes()).collect();
    std::fs::create_dir_all(folder)?;
    std::fs::write(&file, [TAG.to_vec(), key, (now.len() as u64).to_le_bytes().to_vec(), numbers].concat())?;
    let Some(name) = prepare::windows_folder(folder, program).filter(|_| others) else { return Ok(None) };
    let bytes = driver::empty(local, &name)?;
    // (It says for which file of Windows' it is by the time that was made, and one made anew right behind may have the same.)
    for kind in [finished::ENGINES, finished::OURS] {
        let _ = std::fs::remove_file(folder.join(finished::file(kind, &name)));
    }
    Ok(Some(bytes))
}

/// Whether fewer than one in four of the programs are those there were. (Most pipelines have two, so then nine in ten are compiled anew.)
fn nearly_all(now: &[u64], before: &HashSet<u64>) -> bool {
    now.iter().filter(|n| before.contains(n)).count() * 4 < now.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::compiled::tests::folder as test_folder;
    use crate::render::pack::tests::written;

    #[test]
    fn what_windows_keeps_goes_when_nearly_all_programs_are_others() {
        let all = test_folder("outgrown");
        let (kept, local) = (all.join("kept"), all.join("local"));
        let windows = local.join(r"D3DSCache\5b2c");
        let program = Path::new(r"D:\Games\VI\larp.exe");
        std::fs::create_dir_all(&kept).unwrap();
        // Forty programs, the first `same` of them as they always are. (Others are longer, so every place behind them is another one.)
        let pack = |same: u64, version: u8| {
            let one = |n: u64| (n, 2, 0, vec![1; 4], vec![if n < same { 0 } else { version }; 20 + if n < same { 0 } else { usize::from(version) }]);
            let path = all.join("render.pack");
            let mut bytes = written(&(0..40).rev().map(one).collect::<Vec<_>>());
            // (What a pack says of its programs' code.)
            for (n, e) in (0..40u64).rev().zip(bytes[16..].chunks_exact_mut(56)) {
                e[40..48].copy_from_slice(&(if n < same { 0 } else { u64::from(version) }).to_le_bytes());
            }
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let fill = || {
            std::fs::create_dir_all(&windows).unwrap();
            std::fs::write(windows.join("A.dxcache"), [1; 300]).unwrap();
            std::fs::write(kept.join("finished-5b2c.bin"), [1; 30]).unwrap();
            std::fs::write(kept.join("ours-5b2c.bin"), [1; 30]).unwrap();
        };
        let look = |pack: &Path| look(&kept, program, pack, &local);
        fill();
        prepare::say(&kept, Path::new(r"d:\games\vi\LARP.exe"), "5b2c");
        // Nobody knows what was there before; then it is the same; then one in four is.
        assert_eq!(look(&pack(40, 1)).unwrap(), None);
        assert_eq!(look(&all.join("render.pack")).unwrap(), None);
        assert_eq!(look(&pack(10, 2)).unwrap(), None);
        assert!(windows.join("A.dxcache").is_file());
        // One less.
        assert_eq!(look(&pack(9, 3)).unwrap(), Some(300));
        assert!(!windows.exists() && !kept.join("finished-5b2c.bin").exists() && !kept.join("ours-5b2c.bin").exists());
        // Broken off behind that, the next start leaves what was made meanwhile.
        fill();
        assert_eq!(look(&all.join("render.pack")).unwrap(), None);
        // What was cut short says nothing. Neither does a start of which nobody knows where Windows keeps its half.
        let seen = kept.join(format!("seen-{:016x}.bin", prepare::number(program)));
        std::fs::write(&seen, &std::fs::read(&seen).unwrap()[..100]).unwrap();
        assert_eq!(look(&pack(0, 4)).unwrap(), None);
        prepare::say(&kept, program, "");
        assert_eq!(look(&pack(0, 5)).unwrap(), None);
        assert!(windows.join("A.dxcache").is_file() && kept.join("finished-5b2c.bin").is_file());
        // No pack is no reason either.
        std::fs::write(all.join("render.pack"), b"nothing of the kind").unwrap();
        assert!(look(&all.join("render.pack")).is_err() && windows.is_dir());
        let _ = std::fs::remove_dir_all(&all);
    }
}
