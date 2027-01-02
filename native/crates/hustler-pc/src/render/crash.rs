//! What is known of a card that stopped answering: why, and with `LARP_D3D12_DRED=1` the address it could not read, what lies there, and what
//! it was at. (`LARP_D3D12_DRED=faults`: the address alone, which costs next to nothing.)
//!
//! The runtime then keeps the kinds of the commands of each list and how many of them the card has finished, but not whose they are. So each
//! piece of our work has a marker in front of it, and what the markers stand for is kept here: the n-th marker in what the runtime kept of a
//! list is the n-th name of ours.
use std::collections::BTreeMap;
use std::fmt::Write;
use std::panic::Location;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::recorder::Open;

/// So many names are told of a list that stopped, from the last one before the commands the card was at.
const NAMES: usize = 40;

/// The names of the markers of each list, by the list's address, from when it was recorded last.
static LISTS: Mutex<BTreeMap<usize, Vec<String>>> = Mutex::new(BTreeMap::new());

fn lists() -> MutexGuard<'static, BTreeMap<usize, Vec<String>>> {
    LISTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the runtime keeps the commands. (`super::card` switches it on, before there is a device.)
pub(crate) fn on() -> bool {
    kept()[1]
}

/// Whether it keeps what it can say of an address the card could not read.
pub(crate) fn watched() -> bool {
    kept()[0]
}

fn kept() -> [bool; 2] {
    static KEPT: OnceLock<[bool; 2]> = OnceLock::new();
    *KEPT.get_or_init(|| {
        let Some(what) = std::env::var_os("LARP_D3D12_DRED") else { return [false, false] };
        let kept = asked(&what.to_string_lossy());
        match kept {
            Some([true, true]) => tracing::warn!(?what, "PC renderer: the full crash record is on (LARP_D3D12_DRED): it costs many frames a second"),
            Some([true, false]) => tracing::info!(?what, "PC renderer: crash record (LARP_D3D12_DRED)"),
            Some([false, false]) => {}
            Some([false, true]) => {}
            None => tracing::warn!(?what, "PC renderer: LARP_D3D12_DRED is 1, faults or 0: the crash record stays off"),
        }
        kept.unwrap_or_default()
    })
}

/// What a value of `LARP_D3D12_DRED` asks for, `None` for one that is not known (Tequila v2.0.0 `597fa1aa`, napfkuchen1).
fn asked(what: &str) -> Option<[bool; 2]> {
    match what.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" => Some([true, true]),
        "faults" | "hw" => Some([true, false]),
        "" | "0" | "off" | "false" | "no" => Some([false, false]),
        _ => None,
    }
}

/// What follows in the list is this.
pub(super) fn mark(open: &mut Open, name: String) {
    // (A text nobody reads, as the runtime wants one: two letters of 16 bits, the second its end.)
    const TEXT: [u16; 2] = [b'.' as u16, 0];
    // SAFETY: a list that is being recorded; the text is copied.
    unsafe { open.list.SetMarker(0, Some(TEXT.as_ptr().cast()), 4) };
    open.crumbs.push(name);
}

/// The list is about to run.
pub(super) fn sent(open: &mut Open) {
    // (With a card that is lost every fence says it is through. Then lists are begun anew that it stopped in, and their names have to stay.)
    // SAFETY: a plain query.
    if on() && super::card::get().is_none_or(|card| unsafe { card.device.GetDeviceRemovedReason() }.is_ok()) {
        lists().insert(open.list.as_raw() as usize, std::mem::take(&mut open.crumbs));
    }
}

/// Who can say what lies at one of the card's addresses.
type Where = Box<dyn Fn(u64) -> Option<String> + Send + Sync>;
static WHERE: OnceLock<Where> = OnceLock::new();

/// `says` is asked what lies at the address a card could not read.
pub(crate) fn ask(says: Where) {
    let _ = WHERE.set(says);
}

/// Buffers of ours by where they begin: how long they are, and who made them. (The big ones stay; of one that went the line says no more than that it
/// was there.)
static OURS: Mutex<BTreeMap<u64, (u64, &'static Location<'static>)>> = Mutex::new(BTreeMap::new());

/// A buffer of ours lies there from now on.
pub(super) fn lies(va: u64, bytes: u64, whose: &'static Location<'static>) {
    if watched() {
        OURS.lock().unwrap_or_else(PoisonError::into_inner).insert(va, (bytes, whose));
    }
}

/// The buffers of ours that begin next before and next behind an address: programs reach some of them by their address alone, and what is read
/// beyond the end of such a one is found at no place anybody knows.
fn beside(ours: &BTreeMap<u64, (u64, &'static Location<'static>)>, va: u64) -> String {
    let name = |(bytes, whose): &(u64, &Location)| format!("the buffer of {:#x} bytes of {}:{}", bytes, whose.file().rsplit(['/', '\\']).next().unwrap_or(""), whose.line());
    let before = ours.range(..=va).next_back().map(|(at, of)| format!("{:#x} behind the begin of {}", va - at, name(of)));
    let behind = ours.range(va + 1..).next().map(|(at, of)| format!("{:#x} before {}", at - va, name(of)));
    [before, behind].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// All that is known of a device that is gone, for the end of a message.
pub(crate) fn told(device: &ID3D12Device) -> String {
    let mut text = String::new();
    // SAFETY: a plain query.
    if let Err(why) = unsafe { device.GetDeviceRemovedReason() } {
        let _ = write!(text, "; the card's device is gone: {why}");
    }
    if watched() {
        text += &fault(device);
    }
    if on() {
        text += &lists_of(device);
    }
    text
}

/// The address the card could not read, what is there now, and what was there and went lately.
fn fault(device: &ID3D12Device) -> String {
    let Ok(kept) = device.cast::<ID3D12DeviceRemovedExtendedData>() else { return "; the runtime keeps nothing".into() };
    // SAFETY: what the runtime kept is there as long as the device; the nodes are walked as they are linked, their names end with a nought.
    unsafe {
        let found = match kept.GetPageFaultAllocationOutput() {
            Ok(found) if found.PageFaultVA != 0 => found,
            Ok(_) => return "; no address it could not read".into(),
            Err(e) => return format!("; nothing of an address it could not read ({e})"),
        };
        let mut text = format!("; it could not read {:#x}", found.PageFaultVA);
        if let Some(what) = WHERE.get().and_then(|says| says(found.PageFaultVA)) {
            let _ = write!(text, ": {what}");
        }
        let _ = write!(text, "; it is {}", beside(&OURS.lock().unwrap_or_else(PoisonError::into_inner), found.PageFaultVA));
        for (what, mut node) in [("there now", found.pHeadExistingAllocationNode), ("gone lately", found.pHeadRecentFreedAllocationNode)] {
            let mut all = Vec::new();
            while let Some(n) = node.as_ref()
                && all.len() < 12
            {
                let name = if n.ObjectNameW.is_null() { "without a name".into() } else { n.ObjectNameW.to_string().unwrap_or_default() };
                all.push(format!("{name} (kind {})", n.AllocationType.0));
                node = n.pNext;
            }
            let _ = write!(text, "; {what}: {}", if all.is_empty() { "nothing".into() } else { all.join(", ") });
        }
        text
    }
}

/// Pictures of the engine's that went for good a moment ago: their numbers, and what they were.
static WENT: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

/// A picture of the engine's of a megabyte and more goes for good.
pub(super) fn goes(id: u32, bytes: u64, what: impl FnOnce() -> String) {
    if watched() && bytes >= 1 << 20 {
        WENT.lock().unwrap_or_else(PoisonError::into_inner).push((id, what()));
    }
}

/// Tells of those that went, and in which slots their views still stand (`shows`): programs that read such a slot lose the card.
pub(super) fn tell_of_those_that_went(frame: u64, shows: &dyn Fn(u32) -> Vec<u32>) {
    const MOST: u32 = 200;
    static TOLD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if !watched() {
        return;
    }
    for (id, what) in std::mem::take(&mut *WENT.lock().unwrap_or_else(PoisonError::into_inner)) {
        if TOLD.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < MOST {
            let slots = shows(id);
            tracing::info!("PC renderer: picture {id} went in frame {frame}: {what}; {} slots still show it: {:?}", slots.len(), &slots[..slots.len().min(12)]);
        }
    }
}

/// What the runtime kept of the lists the card did not finish: of ours by the names of their pieces, of every other by the kinds of its commands.
fn lists_of(device: &ID3D12Device) -> String {
    /// So many lists are told of.
    const MOST: usize = 12;
    let mut text = String::new();
    let Ok(kept) = device.cast::<ID3D12DeviceRemovedExtendedData>() else { return text };
    // SAFETY: what the runtime kept is there as long as the device; the nodes are walked as they are linked, each record has its count.
    unsafe {
        let Ok(crumbs) = kept.GetAutoBreadcrumbsOutput() else { return text };
        let lists = lists();
        let mut node = crumbs.pHeadAutoBreadcrumbNode;
        let mut told = 0;
        while let Some(n) = node.as_ref() {
            node = n.pNext;
            let done = n.pLastBreadcrumbValue.as_ref().map_or(0, |&d| d as usize);
            if done >= n.BreadcrumbCount as usize || n.pCommandHistory.is_null() {
                continue;
            }
            told += 1;
            if told > MOST {
                continue;
            }
            let history = std::slice::from_raw_parts(n.pCommandHistory, n.BreadcrumbCount as usize);
            let queue = n.pCommandQueue.as_ref().map_or(0, |q| q.as_raw() as usize);
            let _ = write!(text, "; on queue {queue:#x} ");
            let names = n.pCommandList.as_ref().and_then(|l| lists.get(&(l.as_raw() as usize))).filter(|names| !names.is_empty());
            let marks = history.iter().filter(|op| **op == D3D12_AUTO_BREADCRUMB_OP_SETMARKER).count();
            if let Some(names) = names.filter(|names| names.len() != marks) {
                let _ = write!(text, "({} names for {marks} markers) ", names.len());
            }
            match names {
                Some(names) if done != 0 => {
                    let _ = write!(text, "a list of the PC renderer stopped at command {done} of {}: {}", history.len(), at(history, names, done));
                }
                Some(names) => {
                    let _ = write!(text, "a list of the PC renderer of {} commands has not begun: \"{}\"", history.len(), names[0]);
                }
                None => {
                    let near: Vec<String> = history[done.saturating_sub(4)..(done + 5).min(history.len())].iter().map(|op| op.0.to_string()).collect();
                    let _ = write!(text, "a list without names stopped at command {done} of {}, the ones around it: {}", history.len(), near.join(" "));
                }
            }
        }
        if told > MOST {
            let _ = write!(text, "; and {} lists more", told - MOST);
        }
    }
    text
}

/// The work between the barriers around command `done`, which may all have been under way: nothing there waits for another.
fn at(history: &[D3D12_AUTO_BREADCRUMB_OP], names: &[String], done: usize) -> String {
    let barrier = |op: &D3D12_AUTO_BREADCRUMB_OP| *op == D3D12_AUTO_BREADCRUMB_OP_RESOURCEBARRIER || *op == D3D12_AUTO_BREADCRUMB_OP_BARRIER;
    let marker = |op: &&D3D12_AUTO_BREADCRUMB_OP| **op == D3D12_AUTO_BREADCRUMB_OP_SETMARKER;
    let from = history[..done].iter().rposition(barrier).map_or(0, |b| b + 1);
    let to = history[done..].iter().position(barrier).map_or(history.len(), |b| (done + b).max(done + 1));
    // The marker in front of the first of them stands for it, wherever it is.
    let first = history[..from].iter().filter(marker).count().saturating_sub(1);
    let here = history[..=done].iter().filter(marker).count().saturating_sub(1);
    let last = history[..to].iter().filter(marker).count();
    // (Ray Reconstruction puts markers of its own into the list it is given: then there are more than names, and it is behind our last one.)
    let name = names.get(here).map_or_else(|| format!("{}\" or what it calls, \"", names.last().map_or("?", |n| n)), Clone::clone);
    let near: Vec<String> = history[from.max(done.saturating_sub(6))..to.min(done + 7)].iter().map(|op| op.0.to_string()).collect();
    let mut text = format!("commands {from} to {to} between barriers ({}), it was at op {} of \"{name}\"; there:", near.join(" "), history[done].0);
    for (i, name) in names.iter().enumerate().take(last).skip(first.max(here.saturating_sub(NAMES / 2))).take(NAMES) {
        let _ = write!(text, " [{i}{} {name}]", if i == here { " HERE" } else { "" });
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_nobody_has_is_told_by_the_buffers_beside_it() {
        let here = Location::caller();
        let ours = BTreeMap::from([(0x1000, (0x800, here)), (0x9000, (0x100, here))]);
        let one = format!("0x3000 behind the begin of the buffer of 0x800 bytes of crash.rs:{}", here.line());
        let other = format!("0x5000 before the buffer of 0x100 bytes of crash.rs:{}", here.line());
        assert_eq!(beside(&ours, 0x4000), format!("{one}, {other}"));
        assert_eq!(beside(&ours, 0x1000), format!("0x0 behind the begin of the buffer of 0x800 bytes of crash.rs:{0}, 0x8000 before the buffer of 0x100 bytes of crash.rs:{0}", here.line()));
        assert_eq!(beside(&BTreeMap::new(), 0x4000), "");
    }

    #[test]
    fn the_name_of_the_command_the_card_was_at_is_found() {
        const M: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_SETMARKER;
        const D: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_DISPATCH;
        const B: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_BARRIER;
        let names: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        let history = [M, D, B, M, D, M, D, D, B, M, D];
        // At the second dispatch of "c", which "b" may still run beside; the markers' own places count as what they stand for.
        for done in [6, 7] {
            let says = at(&history, &names, done);
            assert!(says.contains("commands 3 to 8") && says.contains("of \"c\"") && says.contains("[1 b] [2 HERE c]") && !says.contains(" d]"), "{says}");
        }
        assert!(at(&history, &names, 10).contains("[3 HERE d]"));
        // A barrier between a marker and its command: the name is still told.
        assert!(at(&[M, B, D, D], &names, 2).contains("[0 HERE a]"));
    }

    #[test]
    fn dred_env_handles_disabled_faults_and_enabled_values() {
        for off in ["", "   ", "0", "off", "OFF", " false ", "No"] {
            assert_eq!(asked(off), Some([false, false]), "{off:?}");
        }
        for faults in ["faults", " FAULTS ", "faults\r", "hw"] {
            assert_eq!(asked(faults), Some([true, false]), "{faults:?}");
        }
        for on in ["1", "on", "TRUE", " 1\r"] {
            assert_eq!(asked(on), Some([true, true]), "{on:?}");
        }
        for unknown in ["fault", "all", "yes"] {
            assert_eq!(asked(unknown), None, "{unknown:?}");
        }
    }
}
