// SPDX-License-Identifier: GPL-2.0-or-later
//! What a program should do, one instruction after the other, and what is
//! different.

use crate::ports::Seen;
use iclp_riscv::{Effect, Machine, REGISTERS, Stop};
use std::collections::VecDeque;

/// Something that the circuit did, or should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Write {
    /// The register, or the address in memory.
    pub place: Seen,
    /// How many bytes, in memory.
    pub bytes: Option<u32>,
    pub value: Seen,
}

/// The first thing that a circuit did differently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    /// The clock cycle, counted from 1.
    pub cycle: u64,
    /// The address of the instruction that should have been done.
    pub pc: u32,
    /// That instruction.
    pub instruction: String,
    /// What should have happened and what did, in sentences.
    pub what: String,
}

impl std::fmt::Display for Mistake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Mistake {
            cycle,
            pc,
            instruction,
            what,
        } = self;
        write!(
            f,
            "Something is different in cycle {cycle}, at 0x{pc:X}: {instruction}\n{what}"
        )
    }
}

/// What the instruction at an address writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Due {
    pub pc: u32,
    pub instruction: String,
    pub write: Write,
}

/// The reference processor, which runs ahead as far as it is needed.
#[derive(Debug, Clone)]
pub(crate) struct Reference {
    pub machine: Machine,
    /// What the circuit has yet to write to the registers and to memory.
    due: [VecDeque<Due>; 2],
}

fn clear(value: u32) -> Seen {
    Seen { value, unclear: 0 }
}

/// What an instruction wrote: to a register, and to memory.
pub(crate) fn writes(machine: &Machine, e: &Effect) -> [Option<Write>; 2] {
    let register = e.register.map(|(r, _)| Write {
        place: clear(r.into()),
        bytes: None,
        value: clear(machine.register(r)),
    });
    let memory = e.stored.map(|(at, bytes, _)| Write {
        place: clear(at),
        bytes: Some(bytes),
        value: clear(machine.read(at, bytes).unwrap_or(0)),
    });
    [register, memory]
}

impl Reference {
    pub fn new(machine: Machine) -> Reference {
        Reference {
            machine,
            due: Default::default(),
        }
    }

    /// Whether the program goes no further.
    pub fn is_over(&self) -> bool {
        self.machine.stop().is_some()
    }

    /// Runs one instruction. `None` if it doesn't work, or if there is none.
    pub fn step(&mut self) -> Option<Effect> {
        let before = self.machine.steps();
        self.machine.step();
        (self.machine.steps() > before)
            .then(|| self.machine.last().cloned())
            .flatten()
    }

    /// The next thing that has to be written, to a register (0) or to memory (1).
    pub fn next(&mut self, to: usize) -> Option<&Due> {
        // A loop that writes nothing can go on forever.
        for _ in 0..100_000 {
            if !self.due[to].is_empty() || self.is_over() {
                break;
            }
            let Some(e) = self.step() else { break };
            for (due, write) in self.due.iter_mut().zip(writes(&self.machine, &e)) {
                due.extend(write.map(|write| Due {
                    pc: e.pc,
                    instruction: e.instruction.to_string(),
                    write,
                }));
            }
        }
        self.due[to].front()
    }

    pub fn done(&mut self, to: usize) {
        self.due[to].pop_front();
    }

    /// Whether everything is written that the program writes.
    pub fn is_finished(&self) -> bool {
        self.is_over() && self.due.iter().all(VecDeque::is_empty)
    }

    /// Whether it ends because of something that doesn't work.
    pub fn fault(&self) -> Option<&str> {
        match self.machine.stop() {
            Some(Stop::Fault(why)) => Some(why),
            _ => None,
        }
    }
}

/// A number in words, with those of its bits that have no clear level.
fn number(n: Seen) -> String {
    match n.known() {
        Some(v) if v < 10 => v.to_string(),
        Some(v) => format!("0x{v:X} ({})", v as i32),
        None if n.unclear == u32::MAX => "a number whose bits are neither 0 nor 1".into(),
        None => {
            let bit = |i: u32| match (n.unclear >> i & 1, n.value >> i & 1) {
                (1, _) => 'X',
                (_, 1) => '1',
                _ => '0',
            };
            let bits: String = (0..32).rev().map(bit).collect();
            format!("{bits}, where X is neither 0 nor 1")
        }
    }
}

fn place(w: &Write) -> String {
    match (w.bytes, w.place.known()) {
        (None, Some(r)) => {
            let name = REGISTERS.get(r as usize).copied().unwrap_or("?");
            format!("register x{r} ({name})")
        }
        (None, None) => "a register whose number isn't clear".into(),
        (Some(_), Some(at)) => format!("memory at 0x{at:X}"),
        (Some(_), None) => "memory, at an address that isn't clear".into(),
    }
}

/// What a write did, in words.
fn what(w: &Write) -> String {
    let bytes = match w.bytes {
        Some(1) => "1 byte, ".into(),
        Some(n) => format!("{n} bytes, "),
        None => String::new(),
    };
    format!("{bytes}{} to {}", number(w.value), place(w))
}

/// The difference between what should be written and what is, in sentences.
pub(crate) fn difference(want: Option<&Write>, got: Option<&Write>) -> Option<String> {
    match (want, got) {
        (None, None) => None,
        (Some(w), Some(g)) if w == g => None,
        (Some(w), None) => Some(format!(
            "It should write {}, but the circuit writes nothing. Is WE 1?",
            what(w)
        )),
        (None, Some(g)) => {
            let kind = if g.bytes.is_some() {
                "memory"
            } else {
                "a register"
            };
            Some(format!(
                "It should write nothing to {kind}, but the circuit writes {}. WE should be 0.",
                what(g)
            ))
        }
        (Some(w), Some(g)) if w.place == g.place && w.bytes == g.bytes => Some(format!(
            "It should write {} to {}, but the circuit writes {}.",
            number(w.value),
            place(w),
            number(g.value)
        )),
        (Some(w), Some(g)) => Some(format!(
            "It should write {}, but the circuit writes {}.",
            what(w),
            what(g)
        )),
    }
}
