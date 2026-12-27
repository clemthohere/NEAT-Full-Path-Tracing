//! What files that grow from run to run have in common (docs/PC_SYSTEM.md, "Files"): how they begin, and room on the disk.
//!
//! Where little is added again and again, Windows gives a file its room in as many pieces, between those of the others that grow at the same time: 12
//! for every 24 MiB of compiled pipelines. Once a month it tidies such files up, and writes all of what is in small pieces once more for that. So room is
//! asked for ahead, a large piece at a time: that writes nothing, and what is over goes back when the file is closed.
use std::fs::File;
use std::io;
use std::os::windows::fs::{FileExt, MetadataExt};
use std::os::windows::io::AsRawHandle;

use windows_sys::Win32::Storage::FileSystem::{FILE_ALLOCATION_INFO, FILE_ATTRIBUTE_SPARSE_FILE, FileAllocationInfo, SetFileInformationByHandle};

use super::Patience;

/// Whether a file begins with these bytes, which say what it is of use for: with others, or where it is shorter, it starts anew. An error: it cannot be
/// read just now, so nobody knows, and it has to stay as it is.
pub(crate) fn begins(file: &File, with: &[u8], patience: &Patience) -> io::Result<bool> {
    let read = || {
        let (mut have, mut done) = (vec![0; with.len()], 0);
        while done < have.len() {
            match file.seek_read(&mut have[done..], done as u64)? {
                0 => return Ok(false),
                n => done += n,
            }
        }
        Ok(have == with)
    };
    patience.with(read)
}

/// (Windows leaves pieces of 64 MiB and more where they are when it tidies up.)
const PIECE: u64 = 128 << 20;

/// How far there is room for one file.
pub(crate) struct Room {
    to: u64,
    /// It has holes: then it is given more pieces by this, not fewer.
    holes: bool,
}

impl Room {
    pub(crate) fn of(file: &File) -> Room {
        Room { to: 0, holes: file.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_SPARSE_FILE != 0) }
    }

    /// Something is about to be written behind all that is in the file, and ends at `end`. (Without room ahead it is written as well.)
    pub(crate) fn until(&mut self, file: &File, end: u64) {
        if !self.holes && end > self.to {
            self.to = end.next_multiple_of(PIECE);
            self.has(file, self.to);
        }
    }

    /// Nothing more comes: gives back what is over.
    pub(crate) fn enough(&mut self, file: &File) {
        if std::mem::take(&mut self.to) > 0 {
            self.has(file, 0);
        }
    }

    /// (Windows cuts a file off that is longer than what it is to have room for: so it is never less than its length.)
    fn has(&self, file: &File, bytes: u64) {
        let Ok(there) = file.metadata() else { return };
        let room = FILE_ALLOCATION_INFO { AllocationSize: bytes.max(there.len()) as i64 };
        // SAFETY: an open file, and a structure that lives for the call.
        unsafe { SetFileInformationByHandle(file.as_raw_handle(), FileAllocationInfo, (&raw const room).cast(), size_of_val(&room) as u32) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows_sys::Win32::Storage::FileSystem::{FILE_STANDARD_INFO, FileStandardInfo, GetFileInformationByHandleEx};

    /// The room it has and how long it is.
    fn sizes(file: &File) -> [u64; 2] {
        let mut is = FILE_STANDARD_INFO::default();
        // SAFETY: an open file, and a structure of the length that is said.
        let ok = unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileStandardInfo, (&raw mut is).cast(), size_of_val(&is) as u32) };
        assert_ne!(ok, 0);
        [is.AllocationSize as u64, is.EndOfFile as u64]
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_one_that_begins_otherwise() {
        let path = std::env::temp_dir().join(format!("hustler_pc_begins-{}.bin", std::process::id()));
        std::fs::write(&path, b"mark and more").unwrap();
        let file = File::open(&path).unwrap();
        let begins = |file: &File, with: &[u8]| begins(file, with, &Patience::of(Duration::from_millis(50)));
        assert!(begins(&file, b"mark").unwrap() && begins(&file, b"mark and more").unwrap());
        assert!(!begins(&file, b"other").unwrap() && !begins(&file, b"mark and more than that").unwrap());
        // (A handle that is only for writing.)
        assert!(begins(&File::options().write(true).open(&path).unwrap(), b"mark").is_err());
        drop(file);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_file_has_room_ahead_until_it_is_closed_and_loses_nothing() {
        let path = std::env::temp_dir().join(format!("hustler_pc_room-{}.bin", std::process::id()));
        let open = || File::options().read(true).write(true).create(true).truncate(false).open(&path).unwrap();
        let file = open();
        file.seek_write(&[1; 100_000], 0).unwrap();
        let mut room = Room::of(&file);
        room.until(&file, 200_000);
        assert_eq!(sizes(&file), [PIECE, 100_000]);
        file.seek_write(&[2; 100_000], 100_000).unwrap();
        // There is enough, up to the last byte of it; then there is one more piece.
        room.until(&file, PIECE);
        assert_eq!(sizes(&file), [PIECE, 200_000]);
        room.until(&file, PIECE + 1);
        assert_eq!(sizes(&file), [2 * PIECE, 200_000]);
        // Closed without a word, as by a program that is ended.
        drop(file);
        let file = open();
        assert!(sizes(&file)[0] < 1 << 20 && sizes(&file)[1] == 200_000);
        // Somebody wrote more than was said: that stays.
        let mut room = Room::of(&file);
        file.seek_write(&[3; 10], PIECE + 500_000).unwrap();
        room.until(&file, 300_000);
        assert_eq!(sizes(&file)[1], PIECE + 500_010);
        room.enough(&file);
        assert_eq!(sizes(&file)[1], PIECE + 500_010);
        file.set_len(200_000).unwrap();
        room.until(&file, 300_000);
        assert_eq!(sizes(&file), [PIECE, 200_000]);
        room.enough(&file);
        assert!(sizes(&file)[0] < 1 << 20 && sizes(&file)[1] == 200_000);
        let mut have = vec![0; 200_000];
        file.seek_read(&mut have, 0).unwrap();
        assert!(have[..100_000].iter().all(|&b| b == 1) && have[100_000..].iter().all(|&b| b == 2));
        drop(file);
        let _ = std::fs::remove_file(&path);
    }
}
