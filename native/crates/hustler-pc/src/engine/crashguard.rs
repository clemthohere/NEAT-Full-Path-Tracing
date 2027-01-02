//! A guard for the supported build against a child entity that no longer exists.
//!
//! From Tequila (`crates/larp-hle/src/crashguard.rs`), adapted from larp-more-better v0.6.3 (`af6892c`, GPL-3.0-or-later).
//!
//! The title's composite entity (children in an array at `+0x170`, their
//! count at `+0x16c`) passes its state on to each child with a virtual call
//! (`+0xdab0f1: call [rax+0x28]`, `rax = [child]`), and later asks each
//! child what it is (`+0xdab162`, `call [rax+0x90]`). When the child's
//! first eight bytes are zero (the object is gone and its memory has been
//! given back or cleared, which the console, where freed memory keeps its
//! contents, never shows), both read a null vtable and the title faults with
//! `0xc0000005 (read 0x28)`.
//!
//! This skips such a child instead: nothing is called on it and nothing is
//! written to it. Off with `LARP_CHILD_GUARD=0`. RVAs are from the preferred
//! base `0x140000000`; the image's BLAKE3 hash is checked, and the bytes of
//! each site before anything is written.

/// The first 16 hex digits of the supported build's BLAKE3 hash.
const KNOWN_BUILD: &str = "b99f876b74d4a77f";

/// `mov rax, [r15]` / `call [rax+0x28]`, in the loop that passes state on.
const PASS_ON: usize = 0x00da_b0ee;
const PASS_ON_OLD: [u8; 6] = [0x49, 0x8b, 0x07, 0xff, 0x50, 0x28];
/// Stand-in: a null vtable skips the child (the return goes on to the loop's
/// test, `+0xdab11f`, past the copy of the state into the child); any other
/// child gets the call as before (a jump, so the callee returns where the
/// call would have).
///
/// ```text
/// mov rax, [r15]; test rax, rax; jz skip
/// jmp [rax+0x28]
/// skip: add qword [rsp], 0x2c; ret
/// ```
const PASS_ON_STUB: [u8; 17] = [
    0x49, 0x8b, 0x07, 0x48, 0x85, 0xc0, 0x74, 0x03, 0xff, 0x60, 0x28, 0x48, 0x83, 0x04, 0x24, 0x2c,
    0xc3,
];

/// `mov edx, 0x1d458290`, the first of the three type questions asked of each
/// child (`+0xdab162` and on).
const ASK: usize = 0x00da_b157;
const ASK_OLD: [u8; 5] = [0xba, 0x90, 0x82, 0x45, 0x1d];
/// Stand-in: a null vtable skips the child (the return goes on to
/// `+0xdab196`, the next child).
///
/// ```text
/// cmp qword [rdi], 0; je skip
/// mov edx, 0x1d458290; ret
/// skip: add qword [rsp], 0x3a; ret
/// ```
const ASK_STUB: [u8; 18] = [
    0x48, 0x83, 0x3f, 0x00, 0x74, 0x06, 0xba, 0x90, 0x82, 0x45, 0x1d, 0xc3, 0x48, 0x83, 0x04, 0x24,
    0x3a, 0xc3,
];

/// A query that resolves the player handle and reads `[rax+0x2b8]` without checking for NULL
/// (can fire before the world spawns when a host runs script hooks on the first tick).
/// Ported from Tequila v1.0.0 (`native/crates/tequila-pc/src/engine/guards.rs`, commit `2560917`, GPL-3.0-or-later).
const PED_FIELD_AT: usize = 0x020F_36D9;
const PED_FIELD_HAS: [u8; 23] = [
    0x8B, 0x80, 0xB8, 0x02, 0x00, 0x00, // mov eax, [rax+2b8h]
    0x48, 0x83, 0xC4, 0x30, // add rsp, 30h
    0x5E, // pop rsi
    0xC3, // ret
    0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC,
];
const PED_FIELD_GETS: [u8; 23] = [
    0x48, 0x85, 0xC0, // test rax, rax
    0x74, 0x06, // jz done (returns 0)
    0x8B, 0x80, 0xB8, 0x02, 0x00, 0x00, // mov eax, [rax+2b8h]
    0x48, 0x83, 0xC4, 0x30, // done: add rsp, 30h
    0x5E, // pop rsi
    0xC3, // ret
    0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC,
];

/// `test rax, rax` / `je +0x0f`, in a loop over the parts of an object: where a part is gone the title leaves out one test of it and then reads
/// `[rax+0x58]` all the same (`0xc0000005`, read 0x58, right after the trainer's "clear wanted" and "heal"). From Tequila v1.1.0 (`2bbae26`, #455).
const PART: usize = 0x00f4_e6fd;
const PART_OLD: [u8; 5] = [0x48, 0x85, 0xc0, 0x74, 0x0f];
/// Stand-in: with no part the return goes on to the next one (`+0xf4e887`, where the title goes when the part's entity is gone).
///
/// ```text
/// test rax, rax; je skip; ret
/// skip: add qword [rsp], 0x185; ret
/// ```
const PART_STUB: [u8; 15] = [0x48, 0x85, 0xc0, 0x74, 0x01, 0xc3, 0x48, 0x81, 0x04, 0x24, 0x85, 0x01, 0x00, 0x00, 0xc3];

fn guard_enabled(raw: Option<&str>) -> bool {
    !raw.is_some_and(|v| v.trim() == "0")
}

fn build_matches(blake3_hex: &str) -> bool {
    blake3_hex.to_ascii_lowercase().starts_with(KNOWN_BUILD)
}

/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub(super) unsafe fn install(blake3_hex: &str, base: usize) {
    if !build_matches(blake3_hex) {
        return;
    }
    if guard_enabled(std::env::var("LARP_CHILD_GUARD").ok().as_deref()) {
        // SAFETY: the caller's promise; `call_stub` checks the bytes of each site
        // against the disassembly before it writes anything.
        let first = unsafe { larp_loader::call_stub(base + PASS_ON, &PASS_ON_OLD, &PASS_ON_STUB) };
        // SAFETY: as above.
        let second = unsafe { larp_loader::call_stub(base + ASK, &ASK_OLD, &ASK_STUB) };
        // SAFETY: as above.
        match unsafe { larp_loader::call_stub(base + PART, &PART_OLD, &PART_STUB) } {
            Ok(()) => tracing::info!("part guard: a part of an object that is gone is skipped (LARP_CHILD_GUARD=0 turns it off)"),
            Err(why) => tracing::warn!(?why, "part guard: not installed"),
        }
        match (first, second) {
            (Ok(()), Ok(())) => tracing::info!(
                "child guard: a child entity with no vtable is skipped (LARP_CHILD_GUARD=0 turns it off)"
            ),
            (a, b) => tracing::warn!(pass_on = ?a, ask = ?b, "child guard: not fully installed"),
        }
    }
    if guard_enabled(std::env::var("LARP_PED_FIELD_GUARD").ok().as_deref()) {
        // SAFETY: by contract, before the title starts; `patch` verifies all 23 original bytes first.
        match unsafe { larp_loader::patch(base + PED_FIELD_AT, &PED_FIELD_HAS, &PED_FIELD_GETS) } {
            Ok(()) => tracing::info!("entity field guard: null-checked read at +{PED_FIELD_AT:#x} in place (LARP_PED_FIELD_GUARD=0 turns it off)"),
            Err(error) => tracing::warn!(%error, "entity field guard: skipped"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ASK, ASK_OLD, ASK_STUB, KNOWN_BUILD, PASS_ON, PASS_ON_OLD, PASS_ON_STUB, PED_FIELD_GETS,
        build_matches, guard_enabled,
    };

    #[test]
    fn ped_field_patch_returns_zero_on_null_and_field_otherwise() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
        };
        let mut code = vec![0x56, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0xC8];
        code.extend(PED_FIELD_GETS);
        let mut obj = vec![0u8; 0x2C0];
        obj[0x2B8..0x2BC].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), code.len(), MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
            assert!(!page.is_null());
            page.cast::<u8>().copy_from_nonoverlapping(code.as_ptr(), code.len());
            let f: extern "system" fn(*const u8) -> u32 = std::mem::transmute(page);
            assert_eq!(f(std::ptr::null()), 0);
            assert_eq!(f(obj.as_ptr()), 0x1234_5678);
            VirtualFree(page, 0, MEM_RELEASE);
        }
    }

    #[test]
    fn child_guard_defaults_on_and_disables_only_on_zero() {
        assert!(guard_enabled(None));
        assert!(guard_enabled(Some("")));
        assert!(guard_enabled(Some("1")));
        assert!(!guard_enabled(Some("0")));
        assert!(!guard_enabled(Some(" 0 ")));
    }

    #[test]
    fn site_expectations_exceed_call_instruction_length() {
        assert!(PASS_ON_OLD.len() >= 5);
        assert!(ASK_OLD.len() >= 5);
        assert_eq!(PASS_ON_STUB.last(), Some(&0xc3));
        assert_eq!(ASK_STUB.last(), Some(&0xc3));
        assert_eq!(PASS_ON, 0x00da_b0ee);
        assert_eq!(ASK, 0x00da_b157);
    }

    #[test]
    fn build_hash_matches_known_retail_build_case_insensitively() {
        assert!(build_matches(KNOWN_BUILD));
        assert!(build_matches(&KNOWN_BUILD.to_ascii_uppercase()));
        assert!(build_matches("b99f876b74d4a77f0123456789abcdef"));
        assert!(!build_matches("0000000000000000"));
        assert!(!build_matches(""));
    }
}
