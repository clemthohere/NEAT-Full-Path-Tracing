// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Finds places in the title's code (build 1.0.2.1) for whoever looks for the cause of a fault. It only reads the program's file.
//!
//! ```text
//! title-code waits <exe> [near=<rva>,<rva>...] [steps=2]   where the title counts frames until it gives up or goes on
//! title-code refs <exe> <rva> ...                          who calls a function, reads or writes a variable, or holds its address
//! title-code show <exe> <rva> ...                          the function around an address
//! ```
//!
//! `waits` follows the frame's number ([`FRAME`]) through each function: `frame + 100` that is kept or compared, and `frame - then` that is compared with
//! a number. On a console a frame is a thirtieth of a second; at 90 frames a second such a wait is over in a third of the time. (Known: the memory of a
//! save, `engine/save_wait.rs`.) `near` keeps those that are at most so many calls away from code that touches one of the addresses.
//!
//! It follows the code from top to bottom and not its jumps, so it may miss a place or tell one too many.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

use iced_x86::{Decoder, DecoderOptions, FlowControl, Formatter, Instruction, InstructionInfoFactory, Mnemonic, NasmFormatter, OpAccess, OpKind, Register};

/// The number of the frame, and the title's clock in milliseconds beside it.
const FRAME: u32 = 0xA94_37AC;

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

/// Follows the frame's number through one function, and gives where it is used to wait: the address, and what is done.
fn waits(code: impl Iterator<Item = Instruction>, info: &mut InstructionInfoFactory) -> Vec<(u32, String)> {
    let mut found = Vec::new();
    let mut held: HashMap<Register, Holds> = HashMap::new();
    let full = |r: Register| if r.is_gpr32() || r.is_gpr64() { r.full_register() } else { Register::None };
    for of in code {
        let at = of.ip() as u32;
        let is_frame = variable(&of) == Some(FRAME);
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
                        found.push((at, "frame + a variable".into()));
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
                        found.push((at, "frame + a variable".into()));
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

fn show(title: &Title, rva: u32) -> String {
    let Some(function) = title.function(rva) else { return format!("title+{rva:#x} is in no function") };
    let mut text = format!("title+{:#x} to {:#x}:\n", function.0, function.1);
    let mut nasm = NasmFormatter::new();
    nasm.options_mut().set_rip_relative_addresses(false);
    for of in title.code(function) {
        let mut line = String::new();
        nasm.format(&of, &mut line);
        let name = match variable(&of) {
            Some(FRAME) => "   ; the frame's number",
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
    let [what, exe, rest @ ..] = &all[..] else { return Err("title-code waits|refs|show <exe> ...".into()) };
    let title = Title::read(&std::fs::read(exe).map_err(|e| format!("{exe}: {e}"))?).ok_or("not a program of this kind")?;
    match what.as_str() {
        "show" => rest.iter().filter_map(|a| address(a)).for_each(|rva| println!("{}", show(&title, rva))),
        "refs" => {
            for (target, lines) in refs(&title, &rest.iter().filter_map(|a| address(a)).collect()) {
                println!("title+{target:#x}: {}", lines.len());
                lines.iter().for_each(|line| println!("  {line}"));
            }
        }
        "waits" => {
            let named = |name: &str| rest.iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('='));
            let near: Option<HashSet<u32>> = named("near").map(|list| list.split(',').filter_map(address).collect());
            let steps = named("steps").and_then(|n| n.parse().ok()).unwrap_or(2);
            let away = near.map(|near| away(&title, &near, steps));
            let mut info = InstructionInfoFactory::new();
            let (mut functions, mut places) = (0, 0);
            for &function in &title.functions {
                let found: Vec<_> = waits(title.code(function), &mut info).into_iter().filter(|(_, what)| number_in(what) > 2).collect();
                if found.is_empty() || away.as_ref().is_some_and(|away| !away.contains_key(&function.0)) {
                    continue;
                }
                functions += 1;
                places += found.len();
                let far = away.as_ref().and_then(|away| away.get(&function.0)).map_or(String::new(), |n| format!(", {n} calls away"));
                println!("title+{:#x}{far}: {}", function.0, found.iter().map(|(at, what)| format!("{at:#x} {what}")).collect::<Vec<_>>().join("; "));
            }
            println!("{places} places in {functions} functions of {}", title.functions.len());
        }
        _ => return Err(format!("`{what}`: waits, refs or show")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FRAME` as the distance from the end of an instruction of so many bytes at `at`.
    fn frame(at: u32, bytes: u32) -> [u8; 4] {
        FRAME.wrapping_sub(at + bytes).to_le_bytes()
    }

    fn told(code: &[u8]) -> Vec<String> {
        let code = Decoder::with_ip(64, code, 0x1000, DecoderOptions::NONE).into_iter().collect::<Vec<_>>();
        waits(code.into_iter(), &mut InstructionInfoFactory::new()).into_iter().map(|(at, what)| format!("{at:#x} {what}")).collect()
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
}
