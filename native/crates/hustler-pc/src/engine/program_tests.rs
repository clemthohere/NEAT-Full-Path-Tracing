// SPDX-License-Identifier: GPL-3.0-or-later
//! Minimal PE test image loader for ignored retail-binary parity tests (`TEQUILA_TEST_PROGRAM`).
//! Ported from Tequila v1.1.0 (`recompdev/tequila`, `156812b6`, GPL-3.0-or-later).
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

/// A program laid out in memory, for good (what is put into it stays reachable).
#[allow(dead_code)]
pub(crate) struct Laid {
    pub(super) info: larp_pe::ImageInfo,
    pub base: usize,
}

#[allow(dead_code)]
impl Laid {
    /// The program's code as it is now.
    pub(super) fn code(&self) -> &[u8] {
        let text = self.text();
        // SAFETY: the section lies in the program, which stays.
        unsafe { std::slice::from_raw_parts((self.base + text.start) as *const u8, text.len()) }
    }

    fn text(&self) -> std::ops::Range<usize> {
        let text = self.info.sections.iter().find(|s| s.name.starts_with(".text")).expect("it has code");
        text.rva as usize..(text.rva + text.virtual_size) as usize
    }

    /// Something in `place` is not as it was in `before` ([`Self::code`]), and nothing outside of it.
    pub(super) fn assert_changed_only_in(&self, before: &[u8], place: std::ops::Range<usize>) {
        let first = self.text().start;
        let changed: Vec<usize> = self.code().iter().zip(before).enumerate().filter(|(_, (now, was))| now != was).map(|(at, _)| first + at).collect();
        assert!(!changed.is_empty(), "nothing was changed in {place:x?}");
        assert!(changed.iter().all(|at| place.contains(at)), "changed outside of {place:x?}: {changed:x?}");
    }
}

#[allow(dead_code)]
pub(crate) fn lay_out() -> Laid {
    let file = std::fs::read(std::env::var_os("TEQUILA_TEST_PROGRAM").expect("TEQUILA_TEST_PROGRAM")).unwrap();
    assert_eq!(blake3::hash(&file).to_hex().as_str(), crate::title::BUILD, "another build of the game");
    laid_out(&file)
}

#[allow(dead_code)]
pub(super) fn laid_out(file: &[u8]) -> Laid {
    let info = larp_pe::ImageInfo::parse(file).unwrap();
    let bytes = info.size_of_image as usize;
    // SAFETY: memory of the test's own, as large as the program says.
    let base = unsafe { VirtualAlloc(std::ptr::null(), bytes, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) } as usize;
    assert_ne!(base, 0);
    // SAFETY: the headers lie in front of the first section.
    unsafe { std::ptr::copy_nonoverlapping(file.as_ptr(), base as *mut u8, 0x400.min(file.len())) };
    for section in &info.sections {
        let n = section.file_size.min(section.virtual_size) as usize;
        let from = &file[section.file_offset as usize..][..n];
        // SAFETY: the section lies in the program.
        unsafe { std::ptr::copy_nonoverlapping(from.as_ptr(), (base + section.rva as usize) as *mut u8, n) };
    }
    relocate(file, &info, base);
    Laid { info, base }
}

/// The program's own addresses, for where it lies now.
fn relocate(file: &[u8], info: &larp_pe::ImageInfo, base: usize) {
    const PREFERRED: u64 = 0x1_4000_0000;
    let table = info.sections.iter().find(|s| s.name.starts_with(".reloc")).expect("it can be moved");
    let blocks = &file[table.file_offset as usize..][..table.file_size.min(table.virtual_size) as usize];
    let u32_at = |at: usize| u32::from_le_bytes(blocks[at..at + 4].try_into().unwrap());
    let mut at = 0;
    while at + 8 <= blocks.len() && u32_at(at + 4) >= 8 {
        let (page, bytes) = (u32_at(at) as usize, u32_at(at + 4) as usize);
        for entry in blocks[at + 8..at + bytes].chunks_exact(2).map(|e| u16::from_le_bytes([e[0], e[1]])) {
            if entry >> 12 == 10 {
                let place = (base + page + usize::from(entry & 0xFFF)) as *mut u64;
                // SAFETY: the table names places in the program.
                unsafe { place.write_unaligned(place.read_unaligned() - PREFERRED + base as u64) };
            }
        }
        at += bytes;
    }
}
