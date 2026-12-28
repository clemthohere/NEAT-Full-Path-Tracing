// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Finds places in the title's code (build 1.0.2.1) for whoever looks for the cause of a fault. It only reads the program's file.
//!
//! ```text
//! title-code waits <exe> [frame=<rva>,...] [near=<rva>,...] [steps=2]
//!                                                          where the title counts frames until it gives up or goes on
//! title-code counters <exe>                                variables that go up by one, and how many functions read each: its counts of frames
//! title-code refs <exe> <rva> ...                          who calls a function, reads or writes a variable, or holds its address
//! title-code show <exe> <rva> ...                          the function around an address
//! ```
//!
//! `waits` follows the numbers of the frame ([`FRAMES`], or those named) through each function, also where another function hands one over: `frame + 100`
//! that is kept or compared, and `frame - then` that is compared with a number. Where the frames to wait are a variable, all who call that function are told
//! with the numbers they give it. On a console a frame is a thirtieth of a second; at 90 frames a second such a wait is over in a third of the time.
//! (Known: the memory of a save, `engine/save_wait.rs`.) `near` keeps those that are at most so many calls away from code that touches one of the addresses.
//!
//! It follows the code from top to bottom and not its jumps, so it may miss a place or tell one too many.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

use iced_x86::{Decoder, DecoderOptions, FlowControl, Formatter, Instruction, InstructionInfoFactory, Mnemonic, NasmFormatter, OpAccess, OpKind, Register};

/// The numbers of the frame that are known: the one most of the title goes by, and the one that the wait for the memory of a save goes by.
const FRAMES: [u32; 2] = [0xA94_37AC, 0xABB_EF44];

struct Section {
    rva: u32,
    bytes: Vec<u8>,
    code: bool,
}

struct Title {
    base: u64,
    sections: Vec<Section>,
    /// Where each function begins and ends. What lies between two of them (functions that keep nothing on the stack) counts as one more.
    functions: Vec<(u32, u32)>,
}

fn dword(of: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(of.get(at..at + 4)?.try_into().ok()?))
}

impl Title {
    fn read(file: &[u8]) -> Option<Title> {
        let head = dword(file, 0x3C)? as usize;
        let word = |at: usize| Some(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?));
        if file.get(head..head + 4)? != b"PE\0\0" {
            return None;
        }
        let (count, optional) = (word(head + 6)? as usize, head + 24);
        let base = u64::from_le_bytes(file.get(optional + 24..optional + 32)?.try_into().ok()?);
        let table = optional + word(head + 20)? as usize;
        let mut sections = Vec::new();
        for at in (0..count).map(|n| table + n * 40) {
            let (size, rva, stored, from, flags) = (dword(file, at + 8)?, dword(file, at + 12)?, dword(file, at + 16)?, dword(file, at + 20)?, dword(file, at + 36)?);
            let bytes = file.get(from as usize..)?;
            let bytes = &bytes[..bytes.len().min(stored.min(size) as usize)];
            sections.push(Section { rva, bytes: bytes.to_vec(), code: flags & 0x2000_0000 != 0 });
        }
        let mut title = Title { base, sections, functions: Vec::new() };
        // (The list for unwinding, the fourth directory.)
        let (list, bytes) = (dword(file, optional + 112 + 3 * 8)?, dword(file, optional + 112 + 3 * 8 + 4)?);
        let mut known: Vec<(u32, u32)> = title.at(list)?.get(..bytes as usize)?.chunks_exact(12).filter_map(|e| Some((dword(e, 0)?, dword(e, 4)?))).filter(|(from, to)| from < to).collect();
        known.sort_unstable();
        for section in title.sections.iter().filter(|s| s.code) {
            let (mut at, end) = (section.rva, section.rva + section.bytes.len() as u32);
            for &(from, to) in known.iter().filter(|(from, _)| (section.rva..end).contains(from)) {
                if from > at {
                    title.functions.push((at, from));
                }
                title.functions.push((from.max(at), to.max(at)));
                at = at.max(to);
            }
            if at < end {
                title.functions.push((at, end));
            }
        }
        title.functions.sort_unstable();
        Some(title)
    }

    /// The bytes from an address to the end of its section.
    fn at(&self, rva: u32) -> Option<&[u8]> {
        self.sections.iter().find_map(|s| s.bytes.get(rva.checked_sub(s.rva)? as usize..)).filter(|b| !b.is_empty())
    }

    fn function(&self, rva: u32) -> Option<(u32, u32)> {
        let n = self.functions.partition_point(|&(from, _)| from <= rva).checked_sub(1)?;
        self.functions.get(n).copied().filter(|&(_, to)| rva < to)
    }

    fn code(&self, (from, to): (u32, u32)) -> impl Iterator<Item = Instruction> + '_ {
        let bytes = self.at(from).map_or(&[][..], |b| &b[..b.len().min((to - from) as usize)]);
        Decoder::with_ip(64, bytes, u64::from(from), DecoderOptions::NONE).into_iter()
    }
}

/// The variable an instruction names by its distance from itself.
fn variable(of: &Instruction) -> Option<u32> {
    of.is_ip_rel_memory_operand().then(|| of.ip_rel_memory_address() as u32)
}

/// The function it calls, or goes to for good.
fn goes_to(of: &Instruction) -> Option<u32> {
    let direct = matches!(of.flow_control(), FlowControl::Call | FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch);
    (direct && of.op0_kind() == OpKind::NearBranch64).then(|| of.near_branch64() as u32)
}

/// What a register holds, as far as the frame's number is concerned.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Holds {
    /// The number and so many more.
    Frame(i64),
    /// How long ago something was, or how long until then.
    Since,
}

/// The registers that a function's arguments come in, but for the fifth and more.
const GIVEN: [Register; 4] = [Register::RCX, Register::RDX, Register::R8, Register::R9];

const HANDED: &str = "frame + a variable";

/// The variables that are numbers of the frame, and the functions that do nothing but hand one over.
struct Frames {
    variables: HashSet<u32>,
    given_by: HashSet<u32>,
}

impl Frames {
    fn new(title: &Title, variables: HashSet<u32>) -> Frames {
        let mut given_by = HashSet::new();
        for &function in &title.functions {
            // (They keep nothing on the stack, so several may stand in one gap: `mov eax,[frame]`, `ret`.)
            let mut last = None;
            for of in title.code(function) {
                if of.mnemonic() == Mnemonic::Ret
                    && let Some(from) = last
                {
                    given_by.insert(from);
                }
                let loads = of.mnemonic() == Mnemonic::Mov && of.op0_register() == Register::EAX && variable(&of).is_some_and(|v| variables.contains(&v));
                last = loads.then(|| of.ip() as u32);
            }
        }
        Frames { variables, given_by }
    }
}

/// Follows the frame's number through one function, and gives where it is used to wait: the address, and what is done.
fn waits(code: impl Iterator<Item = Instruction>, frames: &Frames, info: &mut InstructionInfoFactory) -> Vec<(u32, String)> {
    let mut found = Vec::new();
    let mut held: HashMap<Register, Holds> = HashMap::new();
    let full = |r: Register| if r.is_gpr32() || r.is_gpr64() { r.full_register() } else { Register::None };
    for of in code {
        let at = of.ip() as u32;
        let is_frame = variable(&of).is_some_and(|v| frames.variables.contains(&v));
        let number = |n: u32| (n < of.op_count() && matches!(of.op_kind(n), OpKind::Immediate8 | OpKind::Immediate8to32 | OpKind::Immediate8to64 | OpKind::Immediate32 | OpKind::Immediate32to64)).then(|| i64::from(of.immediate(n) as u32 as i32));
        let holds = |n: u32| match of.op_kind(n) {
            OpKind::Register => held.get(&full(of.op_register(n))).copied(),
            OpKind::Memory if is_frame => Some(Holds::Frame(0)),
            _ => None,
        };
        let to = if of.op_count() > 0 && of.op0_kind() == OpKind::Register { full(of.op0_register()) } else { Register::None };
        let mut then = None;
        match of.mnemonic() {
            Mnemonic::Mov => {
                then = holds(1);
                if of.op0_kind() == OpKind::Memory
                    && let Some(Holds::Frame(more)) = then
                    && more != 0
                {
                    found.push((at, format!("keeps frame + {more}")));
                }
            }
            Mnemonic::Add | Mnemonic::Sub => {
                let minus = of.mnemonic() == Mnemonic::Sub;
                then = match (holds(0), holds(1), number(1)) {
                    (Some(Holds::Frame(a)), None, Some(b)) => Some(Holds::Frame(if minus { a - b } else { a + b })),
                    (Some(Holds::Frame(_)), ..) | (_, Some(Holds::Frame(_)), _) if minus => Some(Holds::Since),
                    (Some(Holds::Frame(_)), ..) | (_, Some(Holds::Frame(_)), _) => {
                        found.push((at, HANDED.into()));
                        None
                    }
                    (Some(Holds::Since), _, Some(b)) => {
                        // (`frame - then - 100`, whose sign is asked next.)
                        found.push((at, format!("frames since, less {b}")));
                        Some(Holds::Since)
                    }
                    _ => None,
                };
            }
            Mnemonic::Lea => {
                let part = |r: Register| held.get(&full(r)).copied();
                then = match (part(of.memory_base()), part(of.memory_index())) {
                    (Some(Holds::Frame(a)), None) if of.memory_index() == Register::None => Some(Holds::Frame(a + i64::from(of.memory_displacement64() as i32))),
                    (Some(Holds::Frame(_)), None) | (None, Some(Holds::Frame(_))) => {
                        found.push((at, HANDED.into()));
                        None
                    }
                    _ => None,
                };
            }
            Mnemonic::Cmp => match (holds(0), holds(1), number(1)) {
                (Some(Holds::Since), _, Some(b)) => found.push((at, format!("frames since against {b}"))),
                (Some(Holds::Frame(a)), None, _) | (None, Some(Holds::Frame(a)), _) if a != 0 => found.push((at, format!("frame + {a} against something"))),
                _ => {}
            },
            _ => {}
        }
        for used in info.info(&of).used_registers() {
            if matches!(used.access(), OpAccess::Write | OpAccess::ReadWrite | OpAccess::CondWrite | OpAccess::ReadCondWrite) {
                held.remove(&used.register().full_register());
            }
        }
        if of.flow_control() == FlowControl::Call || of.flow_control() == FlowControl::IndirectCall {
            for lost in [Register::RAX, Register::RCX, Register::RDX, Register::R8, Register::R9, Register::R10, Register::R11] {
                held.remove(&lost);
            }
            if goes_to(&of).is_some_and(|to| frames.given_by.contains(&to)) {
                held.insert(Register::RAX, Holds::Frame(0));
            }
        }
        if let Some(then) = then.filter(|_| to != Register::None) {
            held.insert(to, then);
        }
    }
    found
}

/// The numbers a wait is by; those of one or two frames are how the title hands things from one frame to the next.
fn number_in(what: &str) -> i64 {
    what.split(' ').find_map(|word| word.parse::<i64>().ok()).unwrap_or(i64::MAX).abs()
}

/// Who calls these functions, and the numbers each gives them: by registers, and by where on the stack.
fn callers(title: &Title, of_these: &HashSet<u32>, info: &mut InstructionInfoFactory) -> BTreeMap<u32, Vec<String>> {
    let mut found: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for &function in &title.functions {
        let mut given: BTreeMap<String, i64> = BTreeMap::new();
        for of in title.code(function) {
            if let Some(to) = goes_to(&of).filter(|to| of_these.contains(to) && *to != function.0) {
                let with: Vec<_> = given.iter().map(|(place, n)| format!("{place}={n}")).collect();
                found.entry(to).or_default().push(format!("title+{:#x} (in {:#x}) {}", of.ip(), function.0, with.join(" ")));
            }
            if of.flow_control() == FlowControl::Call || of.flow_control() == FlowControl::IndirectCall {
                given.clear();
                continue;
            }
            for used in info.info(&of).used_registers() {
                if matches!(used.access(), OpAccess::Write | OpAccess::ReadWrite | OpAccess::CondWrite | OpAccess::ReadCondWrite) {
                    given.remove(&name(used.register()));
                }
            }
            let number = (of.op_count() == 2 && matches!(of.op1_kind(), OpKind::Immediate32 | OpKind::Immediate32to64)).then(|| i64::from(of.immediate(1) as u32 as i32));
            let stack = of.op_count() > 0 && of.op0_kind() == OpKind::Memory && of.memory_base() == Register::RSP && of.memory_index() == Register::None;
            let place = format!("[rsp+{:#x}]", of.memory_displacement64());
            match (of.mnemonic(), number) {
                (Mnemonic::Mov, Some(n)) if stack => drop(given.insert(place, n)),
                (Mnemonic::Mov, Some(n)) if of.op0_kind() == OpKind::Register && GIVEN.contains(&of.op0_register().full_register()) => drop(given.insert(name(of.op0_register()), n)),
                (Mnemonic::Xor, _) if of.op1_kind() == OpKind::Register && of.op0_register() == of.op1_register() && GIVEN.contains(&of.op0_register().full_register()) => {
                    given.insert(name(of.op0_register()), 0);
                }
                _ if stack => drop(given.remove(&place)),
                _ => {}
            }
        }
    }
    found
}

fn name(of: Register) -> String {
    format!("{:?}", of.full_register()).to_lowercase()
}

/// The variables that go up by one, and how many functions read each.
fn counters(title: &Title) -> Vec<(u32, usize)> {
    let mut up: HashSet<u32> = HashSet::new();
    let mut read: HashMap<u32, HashSet<u32>> = HashMap::new();
    let one = |of: &Instruction| of.mnemonic() == Mnemonic::Inc || of.mnemonic() == Mnemonic::Add && of.op1_kind() != OpKind::Register && of.op1_kind() != OpKind::Memory && of.immediate(1) == 1;
    for &function in &title.functions {
        // (In place, or `mov eax,[it]`, `inc eax`, `mov [it],eax`, or `lea ecx,[rax+1]` for the second.)
        let mut last: HashMap<Register, (u32, bool)> = HashMap::new();
        for of in title.code(function) {
            let to = of.op0_register().full_register();
            match variable(&of) {
                Some(v) if of.op0_kind() == OpKind::Memory => {
                    let kept = of.op_count() > 1 && of.op1_kind() == OpKind::Register && last.get(&of.op1_register().full_register()) == Some(&(v, true));
                    if one(&of) || of.mnemonic() == Mnemonic::Mov && kept {
                        up.insert(v);
                    } else if of.mnemonic() != Mnemonic::Mov {
                        read.entry(v).or_default().insert(function.0);
                    }
                    continue;
                }
                Some(v) if of.mnemonic() != Mnemonic::Lea => {
                    read.entry(v).or_default().insert(function.0);
                    if of.mnemonic() == Mnemonic::Mov && of.op0_register().is_gpr32() {
                        last.insert(to, (v, false));
                        continue;
                    }
                }
                _ => {}
            }
            if of.op_count() == 0 || of.op0_kind() != OpKind::Register {
                continue;
            }
            let from = last.get(&of.memory_base().full_register()).copied();
            match last.get(&to).copied() {
                Some((v, false)) if one(&of) => drop(last.insert(to, (v, true))),
                _ if of.mnemonic() == Mnemonic::Lea && of.memory_displacement64() == 1 && of.memory_index() == Register::None && from.is_some_and(|(_, up)| !up) => {
                    from.map(|(v, _)| last.insert(to, (v, true)));
                }
                _ if !matches!(of.mnemonic(), Mnemonic::Cmp | Mnemonic::Test) => drop(last.remove(&to)),
                _ => {}
            }
        }
    }
    let mut all: Vec<_> = up.into_iter().map(|v| (v, read.get(&v).map_or(0, HashSet::len))).collect();
    all.sort_unstable_by_key(|&(v, readers)| (std::cmp::Reverse(readers), v));
    all
}

fn show(title: &Title, rva: u32) -> String {
    let Some(function) = title.function(rva) else { return format!("title+{rva:#x} is in no function") };
    let mut text = format!("title+{:#x} to {:#x}:\n", function.0, function.1);
    let mut nasm = NasmFormatter::new();
    nasm.options_mut().set_rip_relative_addresses(false);
    for of in title.code(function) {
        let mut line = String::new();
        nasm.format(&of, &mut line);
        let name = match variable(&of) {
            Some(v) if FRAMES.contains(&v) => "   ; the frame's number",
            _ => "",
        };
        let _ = writeln!(text, "{}{:08x}  {line}{name}", if of.ip() as u32 == rva { ">" } else { " " }, of.ip());
    }
    text
}

fn refs(title: &Title, wanted: &HashSet<u32>) -> BTreeMap<u32, Vec<String>> {
    let mut found: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for &function in &title.functions {
        for of in title.code(function) {
            let (what, target) = match (goes_to(&of), variable(&of)) {
                (Some(target), _) => (if of.flow_control() == FlowControl::Call { "calls it" } else { "goes there" }, target),
                (_, Some(target)) => (if of.mnemonic() == Mnemonic::Lea { "takes its address" } else if of.op0_kind() == OpKind::Memory && !matches!(of.mnemonic(), Mnemonic::Cmp | Mnemonic::Test) { "writes it" } else { "reads it" }, target),
                _ => continue,
            };
            // (A function's own jumps to its beginning are not told.)
            if wanted.contains(&target) && !(what == "goes there" && (function.0..function.1).contains(&target)) {
                found.entry(target).or_default().push(format!("title+{:#x} (in {:#x}) {what}", of.ip(), function.0));
            }
        }
    }
    for section in title.sections.iter().filter(|s| !s.code) {
        for (n, word) in section.bytes.chunks_exact(8).enumerate() {
            let word = u64::from_le_bytes(word.try_into().unwrap_or_default());
            if let Some(target) = word.checked_sub(title.base).and_then(|rva| u32::try_from(rva).ok()).filter(|rva| wanted.contains(rva)) {
                found.entry(target).or_default().push(format!("title+{:#x} holds its address", section.rva as usize + n * 8));
            }
        }
    }
    found
}

/// How many calls each function is away from those that touch one of `near`, callers and called alike, up to `steps`.
fn away(title: &Title, near: &HashSet<u32>, steps: u32) -> HashMap<u32, u32> {
    let mut beside: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut away: HashMap<u32, u32> = HashMap::new();
    for &function in &title.functions {
        for of in title.code(function) {
            if variable(&of).is_some_and(|v| near.contains(&v)) {
                away.insert(function.0, 0);
            }
            if let Some(target) = goes_to(&of).and_then(|t| title.function(t)).filter(|t| t.0 != function.0) {
                if near.contains(&target.0) {
                    away.insert(target.0, 0);
                }
                beside.entry(function.0).or_default().push(target.0);
                beside.entry(target.0).or_default().push(function.0);
            }
        }
    }
    let mut last: Vec<u32> = away.keys().copied().collect();
    for step in 1..=steps {
        let mut next = Vec::new();
        for function in last {
            // (What everybody calls, a lock or an allocator, says nothing.)
            for &other in beside.get(&function).filter(|all| all.len() <= 60).into_iter().flatten() {
                if let std::collections::hash_map::Entry::Vacant(new) = away.entry(other) {
                    new.insert(step);
                    next.push(other);
                }
            }
        }
        last = next;
    }
    away
}

fn address(text: &str) -> Option<u32> {
    u32::from_str_radix(text.trim().trim_start_matches("title+").trim_start_matches("0x"), 16).ok()
}

fn main() -> Result<(), String> {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let [what, exe, rest @ ..] = &all[..] else { return Err("title-code waits|counters|refs|show <exe> ...".into()) };
    let title = Title::read(&std::fs::read(exe).map_err(|e| format!("{exe}: {e}"))?).ok_or("not a program of this kind")?;
    match what.as_str() {
        "show" => rest.iter().filter_map(|a| address(a)).for_each(|rva| println!("{}", show(&title, rva))),
        "refs" => {
            for (target, lines) in refs(&title, &rest.iter().filter_map(|a| address(a)).collect()) {
                println!("title+{target:#x}: {}", lines.len());
                lines.iter().for_each(|line| println!("  {line}"));
            }
        }
        "counters" => {
            // (What two or three functions read is some count of their own.)
            for (rva, readers) in counters(&title).into_iter().filter(|&(_, readers)| readers >= 5).take(200) {
                println!("title+{rva:#x} is read by {readers} functions{}", if FRAMES.contains(&rva) { ", known" } else { "" });
            }
        }
        "waits" => {
            let named = |name: &str| rest.iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('='));
            let near: Option<HashSet<u32>> = named("near").map(|list| list.split(',').filter_map(address).collect());
            let steps = named("steps").and_then(|n| n.parse().ok()).unwrap_or(2);
            let away = near.map(|near| away(&title, &near, steps));
            let frames = Frames::new(&title, named("frame").map_or_else(|| FRAMES.into(), |list| list.split(',').filter_map(address).collect()));
            let mut info = InstructionInfoFactory::new();
            let (mut functions, mut places, mut handed) = (0, 0, HashSet::new());
            for &function in &title.functions {
                let found: Vec<_> = waits(title.code(function), &frames, &mut info).into_iter().filter(|(_, what)| number_in(what) > 2).collect();
                if found.is_empty() || away.as_ref().is_some_and(|away| !away.contains_key(&function.0)) {
                    continue;
                }
                if found.iter().any(|(_, what)| what == HANDED) {
                    handed.insert(function.0);
                }
                functions += 1;
                places += found.len();
                let far = away.as_ref().and_then(|away| away.get(&function.0)).map_or(String::new(), |n| format!(", {n} calls away"));
                println!("title+{:#x}{far}: {}", function.0, found.iter().map(|(at, what)| format!("{at:#x} {what}")).collect::<Vec<_>>().join("; "));
            }
            println!("{places} places in {functions} functions of {}; the number is handed over by {} functions", title.functions.len(), frames.given_by.len());
            for (function, all) in callers(&title, &handed, &mut info) {
                println!("title+{function:#x} waits as long as it is told, by {}:", all.len());
                all.iter().for_each(|line| println!("  {line}"));
            }
        }
        _ => return Err(format!("`{what}`: waits, counters, refs or show")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first of [`FRAMES`] as the distance from the end of an instruction of so many bytes at `at`.
    fn frame(at: u32, bytes: u32) -> [u8; 4] {
        FRAMES[0].wrapping_sub(at + bytes).to_le_bytes()
    }

    fn told(code: &[u8]) -> Vec<String> {
        let code = Decoder::with_ip(64, code, 0x1000, DecoderOptions::NONE).into_iter().collect::<Vec<_>>();
        let frames = Frames { variables: FRAMES.into(), given_by: [0x2000].into() };
        waits(code.into_iter(), &frames, &mut InstructionInfoFactory::new()).into_iter().map(|(at, what)| format!("{at:#x} {what}")).collect()
    }

    #[test]
    fn a_frame_to_give_up_at_is_found() {
        // mov eax,[FRAME]; add eax,100; mov [rcx+4],eax
        let mut code = vec![0x8B, 0x05];
        code.extend(frame(0x1000, 6));
        code.extend([0x83, 0xC0, 0x64, 0x89, 0x41, 0x04]);
        assert_eq!(told(&code), ["0x1009 keeps frame + 100"]);
        // mov eax,[FRAME]; lea edx,[rax+96h]; cmp edx,[rcx]
        let mut code = vec![0x8B, 0x05];
        code.extend(frame(0x1000, 6));
        code.extend([0x8D, 0x90, 0x96, 0, 0, 0, 0x3B, 0x11]);
        assert_eq!(told(&code), ["0x100c frame + 150 against something"]);
    }

    #[test]
    fn frames_since_something_are_found_and_lost_with_the_register() {
        // mov eax,[FRAME]; sub eax,[rcx]; cmp eax,60
        let mut code = vec![0x8B, 0x05];
        code.extend(frame(0x1000, 6));
        code.extend([0x2B, 0x01, 0x83, 0xF8, 0x3C]);
        assert_eq!(told(&code), ["0x1008 frames since against 60"]);
        // mov eax,[FRAME]; call; add eax,100; mov [rcx],eax
        let mut code = vec![0x8B, 0x05];
        code.extend(frame(0x1000, 6));
        code.extend([0xE8, 0, 0, 0, 0, 0x83, 0xC0, 0x64, 0x89, 0x01]);
        assert!(told(&code).is_empty());
        // mov ecx,[rdx]; sub ecx,[FRAME]; cmp ecx,30
        let mut code = vec![0x8B, 0x0A, 0x2B, 0x0D];
        code.extend(frame(0x1002, 6));
        code.extend([0x83, 0xF9, 0x1E]);
        assert_eq!(told(&code), ["0x1008 frames since against 30"]);
    }

    /// The memory of a save, as the title has it (`engine/save_wait.rs`): the frames come from whoever asks.
    #[test]
    fn frames_that_are_handed_over_are_told_too() {
        // add ebx,[FRAME]; mov [rsi+4],ebx
        let mut code = vec![0x03, 0x1D];
        code.extend(frame(0x1000, 6));
        code.extend([0x89, 0x5E, 0x04]);
        assert_eq!(told(&code), ["0x1000 frame + a variable"]);
    }

    /// The title's own function at title+0x1420E90 ends like this, and goes by the other number.
    #[test]
    fn the_wait_for_the_memory_of_a_save_is_found() {
        // mov eax,[ABBEF44]; add eax,ebp; test ebp,ebp; cmove eax,ebp; mov [rsi+4],eax
        let mut code = vec![0x8B, 0x05];
        code.extend(FRAMES[1].wrapping_sub(0x1006).to_le_bytes());
        code.extend([0x01, 0xE8, 0x85, 0xED, 0x0F, 0x44, 0xC5, 0x89, 0x46, 0x04]);
        assert_eq!(told(&code), ["0x1006 frame + a variable"]);
    }

    #[test]
    fn a_number_that_another_function_hands_over_counts_too() {
        // call 2000h; add eax,100; mov [rcx],eax
        let mut code = vec![0xE8];
        code.extend((0x2000u32 - 0x1005).to_le_bytes());
        code.extend([0x83, 0xC0, 0x64, 0x89, 0x01]);
        assert_eq!(told(&code), ["0x1008 keeps frame + 100"]);
    }

    /// A title of these functions, one behind the other from 1000h on.
    fn title(code: &[&[u8]]) -> Title {
        let (mut functions, mut bytes) = (Vec::new(), Vec::new());
        for of in code {
            let from = 0x1000 + bytes.len() as u32;
            bytes.extend_from_slice(of);
            functions.push((from, 0x1000 + bytes.len() as u32));
        }
        Title { base: 0x1_4000_0000, sections: vec![Section { rva: 0x1000, bytes, code: true }], functions }
    }

    #[test]
    fn who_calls_is_told_with_the_numbers_it_gives() {
        // ret | mov r8d,100; xor edx,edx; mov dword [rsp+20h],30; call 1000h; mov ecx,5; mov ecx,eax; call 1000h
        let title = title(&[&[0xC3], &[0x41, 0xB8, 100, 0, 0, 0, 0x31, 0xD2, 0xC7, 0x44, 0x24, 0x20, 30, 0, 0, 0, 0xE8, 0xEA, 0xFF, 0xFF, 0xFF, 0xB9, 5, 0, 0, 0, 0x89, 0xC1, 0xE8, 0xDE, 0xFF, 0xFF, 0xFF]]);
        let found = callers(&title, &[0x1000].into(), &mut InstructionInfoFactory::new());
        assert_eq!(found[&0x1000], ["title+0x1011 (in 0x1001) [rsp+0x20]=30 r8=100 rdx=0", "title+0x101d (in 0x1001) "]);
    }

    #[test]
    fn what_goes_up_by_one_is_a_counter_and_what_hands_it_over_is_known() {
        let far = |at: u32, bytes: u32| 0x5000u32.wrapping_sub(at + bytes).to_le_bytes();
        // mov eax,[5000h]; ret | mov eax,[5000h]; inc eax; mov [5000h],eax; ret | mov eax,[5100h]; mov [5100h],eax; ret
        let mut first = vec![0x8B, 0x05];
        first.extend(far(0x1000, 6));
        first.push(0xC3);
        let mut second = vec![0x8B, 0x05];
        second.extend(far(0x1007, 6));
        second.extend([0xFF, 0xC0, 0x89, 0x05]);
        second.extend(far(0x100F, 6));
        second.push(0xC3);
        let mut third = vec![0x8B, 0x05];
        third.extend(far(0x1016, 6).map(|b| b));
        third[3] = third[3].wrapping_add(1);
        third.extend([0x89, 0x05]);
        third.extend(far(0x101C, 6));
        let n = third.len() - 3;
        third[n] = third[n].wrapping_add(1);
        third.push(0xC3);
        let title = title(&[&first, &second, &third]);
        assert_eq!(counters(&title), [(0x5000, 2)]);
        assert_eq!(Frames::new(&title, [0x5000].into()).given_by, [0x1000].into());
    }
}
