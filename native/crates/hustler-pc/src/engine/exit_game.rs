//! The pause menu's Exit Game item, shown and ending the title, built in.
//!
//! From Geofferey in skuza-oss/vodka#2857
//! (https://github.com/skuza-oss/vodka/pull/2857), which ported it from
//! ReVIctory, and that from gamingwithhomie/larp#613 (all
//! GPL-3.0-or-later), as packaged by the standalone larp-exit-game mod.
//! On this build (RVAs from preferred base `0x140000000`):
//!
//! - **Quit, not reload.** Slot 8 of `StateDispatchScriptEvent`'s vtable
//!   is replaced with a function that ends the title for
//!   `joaat("exit_game")` and calls the title's function for every other
//!   event. Ending is our own end path (`crate::system::end`): the
//!   window-close path, saves settled first.
//! - **Shown.** The call to `SetExitGameVisible` that builds the pause
//!   menu's Game page passes 0 on this build; it is redirected (by
//!   `larp_loader::callhook`, as the view angle's publisher call is)
//!   through a routine that makes the flag 1. Only once the quit path
//!   is in place: shown without it, Exit Game would reload the last save.
//!
//! The setting `exit_game_menu` (on unless asked off) is asked by both
//! hooks as they run. If the slot already holds an executable function
//! outside the title's image — the runner patched Exit Game itself, or
//! the standalone mod in `bin\mods` loaded before this install — that
//! function is kept and chained onto, exactly as the mod chains onto a
//! runner's: our hook forwards everything to it, and an `EXIT_GAME`
//! event reaches it unchanged for it to end the title its own way.
//! A call site already redirected (the mod's thunk) is likewise left:
//! `redirect_call` refuses it, and the item is already shown.
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};

use larp_loader::callhook::Regs;

/// Slot 8 of `StateDispatchScriptEvent`'s vtable.
const SLOT_AT: usize = 0x062f_1010;
/// The enter function the slot holds, `0x1427dd320`.
const ENTER_AT: usize = 0x027d_d320;
/// push rsi; push rdi; sub rsp, 38h; lea rdi, [rsp+20h].
const ENTER_PROLOGUE: [u8; 11] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x8D, 0x7C, 0x24, 0x20];
/// The size of this build's image, for telling the title's own functions
/// from a hook outside it.
const IMAGE_SIZE: usize = 0x0B06_D000;

/// Where the state keeps the event's hash.
const HASH_AT: usize = 0x20;
/// `joaat("exit_game")` (RAGE hashes are lower-case).
const EXIT_GAME: u32 = 0xF352_993A;

/// `0x142356cc5: call SetExitGameVisible` (after `mov rcx, rsi; mov edx, r14d`).
const SHOW_CALL_SITE: usize = 0x0235_6cc5;
const SET_EXIT_GAME_VISIBLE: usize = 0x023a_d380;

/// The enter function reads only rcx (the state) and passes back what the
/// script event dispatch it ends with returns (1 once queued).
type Enter = unsafe extern "system" fn(*mut u8) -> usize;
type End = extern "system" fn();
/// What the enter function returns for an event it has dealt with.
const HANDLED: usize = 1;

static ON: AtomicBool = AtomicBool::new(true);
/// The function the slot held: the title's enter function, or the hook
/// outside the image that was chained onto.
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// The slot was already hooked outside the image.
static CHAINED: AtomicBool = AtomicBool::new(false);
/// What ends the title (0: the slot hook is not in place).
static END: AtomicUsize = AtomicUsize::new(0);

pub fn set(on: bool) {
    ON.store(on, Release);
}

pub fn on() -> bool {
    ON.load(Acquire)
}

/// The flag the pause menu is told, with this feature on or off.
fn shown_flag(on: bool, visible: u64) -> u64 {
    if on { 1 } else { visible }
}

/// Whether an `EXIT_GAME` event ends the title here, forwarded to the
/// chained hook, or is not this feature's at all.
fn ends_here(hash: u32, on: bool, chained: bool) -> bool {
    hash == EXIT_GAME && on && !chained
}

/// Whether a slot holding `held` means "chain onto an existing hook":
/// `Ok(false)` pristine (the title's own enter function), `Ok(true)`
/// chained (a callable function outside the image — a runner or the
/// standalone mod patched Exit Game before us), `Err` anything else.
fn chain_decision(held: usize, enter: usize, base: usize, bound: usize, held_executable: bool) -> Result<bool, String> {
    if held == enter {
        Ok(false)
    } else if held != 0 && (held < base || held >= base.saturating_add(bound)) && held_executable {
        Ok(true)
    } else {
        Err("the slot holds neither the title's enter function nor a hook outside the image".into())
    }
}

/// Whether `at` is in committed executable memory.
fn is_executable(at: usize) -> bool {
    use windows::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut info = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: VirtualQuery only probes the address.
    let written = unsafe { VirtualQuery(Some(at as *const c_void), &mut info, std::mem::size_of_val(&info)) };
    // PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY.
    let executable = matches!(info.Protect.0 & 0xFF, 0x10 | 0x20 | 0x40 | 0x80);
    written != 0 && info.State == MEM_COMMIT && executable
}

/// Slot 8 of the state's vtable: ends the title for `EXIT_GAME` here, and
/// calls the function the slot held for every other event.
unsafe extern "system" fn entered(state: *mut u8) -> usize {
    // SAFETY: the title calls slot 8 with its state object, which holds the event's hash at HASH_AT.
    let hash = unsafe { (state.add(HASH_AT) as *const u32).read_unaligned() };
    let end = END.load(Acquire);
    if ends_here(hash, on(), CHAINED.load(Acquire)) && end != 0 {
        // SAFETY: what install stored, a function of that signature.
        unsafe { std::mem::transmute::<usize, End>(end)() };
        return HANDLED;
    }
    let original = ORIGINAL.load(Acquire);
    if original == 0 {
        return HANDLED;
    }
    // SAFETY: the function the slot held, called as the title would have.
    unsafe { std::mem::transmute::<usize, Enter>(original)(state) }
}

/// Ends the title as closing its window does.
extern "system" fn end() {
    crate::system::end("Exit Game was chosen in the pause menu");
}

/// Before the pause menu's call to `SetExitGameVisible`: make its flag 1
/// while this feature is on. The title's call then runs as written.
unsafe extern "C" fn before_show(regs: *mut Regs) {
    // SAFETY: the callhook thunk calls this with a pointer to the saved registers.
    let regs = unsafe { &mut *regs };
    regs.rdx = shown_flag(on(), regs.rdx);
}

/// # Safety
/// See [`super::install`]. Never fails the start: this is an optional
/// feature, and the standalone mod may already have done it.
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    let enter = base + ENTER_AT;
    // SAFETY: by contract; the enter function's entry is read before anything is written.
    let prologue = unsafe { std::slice::from_raw_parts(enter as *const u8, ENTER_PROLOGUE.len()) };
    if prologue != ENTER_PROLOGUE {
        tracing::warn!("the engine: Exit Game: this build's enter function is not as expected; not installed");
        return Ok(());
    }
    // SAFETY: by contract; the slot is inside the mapped image.
    let held = unsafe { ((base + SLOT_AT) as *const usize).read_unaligned() };
    if held == entered as *const () as usize {
        tracing::warn!("the engine: Exit Game: the slot already holds this hook; nothing done");
        return Ok(());
    }
    let held_executable = held != enter && held != 0 && is_executable(held);
    let chained = match chain_decision(held, enter, base, IMAGE_SIZE, held_executable) {
        Ok(chained) => chained,
        Err(why) => {
            tracing::warn!("the engine: Exit Game: {why}; not installed");
            return Ok(());
        }
    };
    ORIGINAL.store(held, Release);
    CHAINED.store(chained, Release);
    END.store(end as End as usize, Release);
    if chained {
        tracing::info!("the engine: Exit Game: the slot was already hooked outside the title; chaining onto that handler");
    }
    // The quit path first: shown without it, Exit Game would reload the last save.
    // SAFETY: by contract; the slot's current pointer was just read, and nothing of the title runs yet.
    unsafe {
        let ours = entered as *const () as usize;
        if let Err(why) = super::change(base, SLOT_AT, &held.to_le_bytes(), &ours.to_le_bytes(), "the pause menu's Exit Game slot") {
            tracing::warn!("the engine: Exit Game: {why}; not installed, and the item is not shown");
            return Ok(());
        }
        // SAFETY: verified idle image; redirect_call also checks the call target.
        // A refusal here means the call was already redirected (the standalone
        // mod's thunk): the item is already shown, by it.
        match larp_loader::callhook::redirect_call(base + SHOW_CALL_SITE, base + SET_EXIT_GAME_VISIBLE, before_show) {
            Ok(()) => tracing::info!("the engine: Exit Game is shown under Pause > Game and ends the title (exit_game_menu)"),
            Err(why) => tracing::warn!("the engine: Exit Game: ends the title, but the item could not be shown by us ({why}); a mod in bin\\mods may already show it"),
        }
        quit_text::install(base);
    }
    Ok(())
}

/// Appends the last autosave time to the game's native "QUIT GAME?" confirmation warning
/// (`"Any unsaved progress will be lost."`) via the title's text lookup (`+0x0375_D280`).
///
/// Ported from Tequila v1.1.0 (`recompdev/tequila`, `1d20470c` by SkullboyNL and `9e7d92bf`
/// `quit_text.rs`, GPL-3.0-or-later). Chains cleanly onto any existing jump at `+0x0375_D280`.
mod quit_text {
    use std::collections::HashMap;
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::sync::atomic::{AtomicUsize, Ordering::*};
    use std::sync::{Mutex, OnceLock, PoisonError};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx};

    /// The text lookup `(context, key, flag) -> UTF-8 text`, and the displaced prologue
    /// (`push rsi; push rdi; push rbx; sub rsp, 40h`).
    const TEXT_RVA: usize = 0x0375_D280;
    const TEXT_CODE: [u8; 12] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x45, 0x31, 0xC9, 0x31, 0xF6];
    const TEXT_DISPLACED: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40];

    /// The English body of the game's native Quit Game confirmation screen.
    const WARNING: &[u8] = b"Any unsaved progress will be lost.";

    type TextFn = unsafe extern "system" fn(*mut c_void, u32, u32) -> *const c_char;
    static ORIGINAL_TEXT: AtomicUsize = AtomicUsize::new(0);

    #[derive(Default)]
    struct Text {
        checked: Option<Instant>,
        current: Option<String>,
        /// The title may retain a returned pointer after the lookup.
        strings: HashMap<String, CString>,
    }

    static TEXT: OnceLock<Mutex<Text>> = OnceLock::new();

    fn local_clock(at: SystemTime) -> Option<String> {
        const UNIX_START: u64 = 116_444_736_000_000_000;
        let since = at.duration_since(UNIX_EPOCH).ok()?;
        let ticks = UNIX_START.checked_add(u64::try_from(since.as_nanos() / 100).ok()?)?;
        let file_time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        // SAFETY: local structures; null time zone selects the system local time zone.
        unsafe {
            if FileTimeToSystemTime(&file_time, &mut utc) == 0
                || SystemTimeToTzSpecificLocalTimeEx(std::ptr::null(), &utc, &mut local) == 0
            {
                return None;
            }
        }
        Some(format!("{:02}:{:02}", local.wHour, local.wMinute))
    }

    pub(super) fn autosave_text(saved: Option<(SystemTime, u64)>) -> String {
        let Some((clock, minutes)) = saved.and_then(|(at, minutes)| Some((local_clock(at)?, minutes))) else {
            return "Last autosave: unavailable".to_owned();
        };
        let age = match minutes {
            0 => "just now".to_owned(),
            1..60 => format!("{minutes} min ago"),
            60..1440 => format!("{} hr ago", minutes / 60),
            _ => format!("{} d ago", minutes / 1440),
        };
        format!("Last autosave: {clock} ({age})")
    }

    pub(super) fn with_autosave(warning: &CStr, autosave: &str) -> Option<CString> {
        (warning.to_bytes() == WARNING)
            .then(|| CString::new(format!("{}\n{autosave}", warning.to_string_lossy())).ok())
            .flatten()
    }

    unsafe fn append(original: *const c_char) -> *const c_char {
        if original.is_null() || !super::on() {
            return original;
        }
        // SAFETY: the title's text lookup returns either null or a NUL-terminated string.
        let warning = unsafe { CStr::from_ptr(original) };
        if warning.to_bytes() != WARNING {
            return original;
        }
        let mut text = TEXT.get_or_init(|| Mutex::new(Text::default())).lock().unwrap_or_else(PoisonError::into_inner);
        if text.checked.is_none_or(|at| at.elapsed() >= Duration::from_secs(30)) {
            let saved = crate::system::last_autosave().map(|at| (at, at.elapsed().unwrap_or_default().as_secs() / 60));
            text.current = Some(autosave_text(saved));
            text.checked = Some(Instant::now());
        }
        let Text { current, strings, .. } = &mut *text;
        let Some(autosave) = current.as_ref() else { return original };
        if let Some(combined) = strings.get(autosave) {
            return combined.as_ptr();
        }
        let Some(combined) = with_autosave(warning, autosave) else { return original };
        if strings.is_empty() {
            tracing::info!("the engine: Exit Game: added last autosave time to the native QUIT GAME? dialog");
        }
        let result = combined.as_ptr();
        strings.insert(autosave.clone(), combined);
        result
    }

    unsafe extern "system" fn text_lookup(ctx: *mut c_void, key: u32, flag: u32) -> *const c_char {
        // SAFETY: the detour's trampoline or chained target.
        let f: TextFn = unsafe { std::mem::transmute(ORIGINAL_TEXT.load(Acquire)) };
        // SAFETY: forwarded arguments of the title's text lookup.
        let original = unsafe { f(ctx, key, flag) };
        // SAFETY: NUL-terminated string or null returned by the title.
        unsafe { append(original) }
    }

    /// Installs the `text_lookup` hook before the title runs, chaining onto any existing `E9` jump.
    ///
    /// # Safety
    /// The verified retail build is mapped at `base` and no thread is running yet.
    pub(super) unsafe fn install(base: usize) {
        let at = base + TEXT_RVA;
        let hook = text_lookup as TextFn as usize;
        // SAFETY: inside the mapped title image.
        let head = unsafe { std::slice::from_raw_parts(at as *const u8, TEXT_CODE.len()) };
        if head[0] == 0xE9 {
            let entry: [u8; 5] = head[..5].try_into().unwrap();
            let to = (at + 5).wrapping_add_signed(i32::from_le_bytes([entry[1], entry[2], entry[3], entry[4]]) as isize);
            if !super::is_executable(to) {
                tracing::warn!("the engine: Exit Game: text_lookup jump leads nowhere; autosave line skipped");
                return;
            }
            ORIGINAL_TEXT.store(to, Release);
            // SAFETY: verified 5-byte jump while idle.
            if let Err(why) = unsafe { larp_loader::jmp_site(at, &entry, hook) } {
                tracing::warn!("the engine: Exit Game: could not chain text_lookup ({why}); autosave line skipped");
            }
            return;
        }
        if head != TEXT_CODE {
            tracing::warn!("the engine: Exit Game: text_lookup bytes differ at +{TEXT_RVA:#x}; autosave line skipped");
            return;
        }
        // SAFETY: verified prologue while idle.
        if let Err(why) = unsafe { larp_loader::detour(at, &TEXT_DISPLACED, &[], hook, &ORIGINAL_TEXT) } {
            tracing::warn!("the engine: Exit Game: could not hook text_lookup ({why}); autosave line skipped");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// (The switches and hooks are the whole program's.)
    static ONE: Mutex<()> = Mutex::new(());

    /// `joaat` (RAGE's lower-case Jenkins one-at-a-time), as the title hashes event names.
    fn joaat(s: &str) -> u32 {
        let mut h = 0u32;
        for b in s.bytes() {
            h = h.wrapping_add(u32::from(b));
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h.wrapping_add(h << 15)
    }

    #[test]
    fn the_event_hash_is_joaat_of_the_lower_case_name() {
        assert_eq!(joaat("exit_game"), EXIT_GAME);
    }

    #[test]
    fn chaining_accepts_only_an_outside_executable_hook() {
        let (base, bound, enter) = (0x1_0000usize, IMAGE_SIZE, 0x1_0000 + ENTER_AT);
        // Pristine: the title's own enter function.
        assert_eq!(chain_decision(enter, enter, base, bound, false), Ok(false));
        // A hook outside the image in executable memory: chain.
        assert_eq!(chain_decision(0x7FF0_0000, enter, base, bound, true), Ok(true));
        assert_eq!(chain_decision(base - 0x1000, enter, base, bound, true), Ok(true));
        // Inside the image but not the enter function: refused.
        assert!(chain_decision(base + 0x1234, enter, base, bound, true).is_err());
        // Outside but not executable, or null: refused.
        assert!(chain_decision(0x7FF0_0000, enter, base, bound, false).is_err());
        assert!(chain_decision(0, enter, base, bound, true).is_err());
    }

    #[test]
    fn the_item_is_shown_only_while_the_feature_is_on() {
        assert_eq!(shown_flag(true, 0), 1);
        assert_eq!(shown_flag(true, 7), 1);
        assert_eq!(shown_flag(false, 0), 0);
        assert_eq!(shown_flag(false, 7), 7);
        // And `EXIT_GAME` ends here only on, unchained.
        assert!(ends_here(EXIT_GAME, true, false));
        assert!(!ends_here(EXIT_GAME, false, false));
        assert!(!ends_here(EXIT_GAME, true, true));
        assert!(!ends_here(0x1234_5678, true, false));
    }

    static END_CALLED: AtomicU32 = AtomicU32::new(0);
    static ORIGINAL_CALLED: AtomicU32 = AtomicU32::new(0);

    extern "system" fn counting_end() {
        END_CALLED.fetch_add(1, Ordering::SeqCst);
    }

    /// What the stand-in for the function the slot held returns.
    const ORIGINAL_RESULT: usize = 0x5EED;

    unsafe extern "system" fn counting_original(_: *mut u8) -> usize {
        ORIGINAL_CALLED.fetch_add(1, Ordering::SeqCst);
        ORIGINAL_RESULT
    }

    /// `EXIT_GAME` ends the title here (unless chained, or off), and every
    /// other event reaches the function the slot held.
    #[test]
    fn exit_game_ends_the_title_and_other_events_reach_the_title() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        ORIGINAL.store(counting_original as Enter as usize, Release);
        // The test's own end: the real one would end this process.
        END.store(counting_end as End as usize, Release);
        CHAINED.store(false, Release);
        set(true);

        let mut state = [0u8; HASH_AT + 4];
        state[HASH_AT..].copy_from_slice(&EXIT_GAME.to_le_bytes());
        // SAFETY: a state of ours with the hash where the title keeps it.
        assert_eq!(unsafe { entered(state.as_mut_ptr()) }, HANDLED);
        assert_eq!(END_CALLED.load(Ordering::SeqCst), 1);
        assert_eq!(ORIGINAL_CALLED.load(Ordering::SeqCst), 0);

        state[HASH_AT..].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        // SAFETY: as above.
        assert_eq!(unsafe { entered(state.as_mut_ptr()) }, ORIGINAL_RESULT);
        assert_eq!(END_CALLED.load(Ordering::SeqCst), 1);
        assert_eq!(ORIGINAL_CALLED.load(Ordering::SeqCst), 1);

        // Off, or chained onto another handler: `EXIT_GAME` reaches it unchanged.
        set(false);
        state[HASH_AT..].copy_from_slice(&EXIT_GAME.to_le_bytes());
        // SAFETY: as above.
        assert_eq!(unsafe { entered(state.as_mut_ptr()) }, ORIGINAL_RESULT);
        CHAINED.store(true, Release);
        set(true);
        // SAFETY: as above.
        assert_eq!(unsafe { entered(state.as_mut_ptr()) }, ORIGINAL_RESULT);
        assert_eq!(END_CALLED.load(Ordering::SeqCst), 1);
        assert_eq!(ORIGINAL_CALLED.load(Ordering::SeqCst), 3);

        // Leave the globals as a fresh install would find them.
        ORIGINAL.store(0, Release);
        END.store(0, Release);
        CHAINED.store(false, Release);
        set(true);
    }

    #[test]
    fn only_the_native_quit_warning_gets_an_autosave_line() {
        let original = c"Any unsaved progress will be lost.";
        let text = quit_text::with_autosave(original, "Last autosave: 02:32 (12 min ago)").unwrap();
        assert_eq!(text.as_c_str(), c"Any unsaved progress will be lost.\nLast autosave: 02:32 (12 min ago)");
        assert!(quit_text::with_autosave(c"QUIT GAME?", "Last autosave: unavailable").is_none());
        assert_eq!(quit_text::autosave_text(None), "Last autosave: unavailable");
    }
}
