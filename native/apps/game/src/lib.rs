//! The library the game's PC program begins in (`hustler_pc::system::program`, docs/PC_SYSTEM.md): Windows starts the program, whose first
//! instruction jumps to [`hustler_start`].

use hustler_pc::system::own_heap::{self, Counted};

/// Memory for our own code: every thread takes it from a store of its own, so the threads that record, read files and make pipelines do not wait for
/// each other. (The engine has its own ways; what it asks the C library for is Windows'.)
#[global_allocator]
static MEMORY: Counted<mimalloc::MiMalloc> = Counted(mimalloc::MiMalloc);

unsafe extern "C" {
    // (Of the library the crate brings along, which has no name for it. The numbers are those of its version 3: look at them with every new one.)
    fn mi_option_set_default(option: i32, value: std::ffi::c_long);
}

/// Windows calls this while it starts the program, before any thread the imported libraries made can run: VISE's, which `xinput1_4.dll` starts,
/// reads the title's `SizeOfImage` from the headers once.
/// Ported from Tequila v1.1.0 (`native/apps/game/src/lib.rs`, GPL-3.0-or-later).
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(_module: *mut std::ffi::c_void, reason: u32, _reserved: *mut std::ffi::c_void) -> i32 {
    const PROCESS_ATTACH: u32 = 1;
    if reason == PROCESS_ATTACH {
        hustler_pc::mods::title_size_at_load();
    }
    1
}

/// The program's beginning: ours is set up on this thread, then it goes on at the game's own beginning, with the stack as Windows gave it.
///
/// # Safety
/// Only the program's first instruction may go here.
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub unsafe extern "system" fn hustler_start() {
    core::arch::naked_asm!("sub rsp, 40", "call {begin}", "add rsp, 40", "jmp rax", begin = sym begin)
}

extern "system" fn begin() -> usize {
    /// After how many milliseconds memory given back goes back to Windows, and that a page of it only counts once it is used.
    const GOES_BACK_AFTER: i32 = 15;
    const ONLY_WHEN_USED: i32 = 40;
    // SAFETY: two options that this version has, set before anything else is asked of it.
    unsafe {
        mi_option_set_default(GOES_BACK_AFTER, hustler_pc::large_pages::mimalloc_purge_delay_ms());
        mi_option_set_default(ONLY_WHEN_USED, 1);
    }
    own_heap::begin();
    hustler_pc::start::begin()
}
