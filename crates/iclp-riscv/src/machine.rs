// SPDX-License-Identifier: GPL-2.0-or-later
//! A processor that runs a program, one instruction at a time.

use crate::{DATA, Instruction, MEMORY, Op, Program, REGISTERS};
use std::collections::VecDeque;
use std::fmt;

/// How many steps can be taken back.
const MOST_BACK: usize = 100_000;
/// The most text that a program can print.
const MOST_OUTPUT: usize = 100_000;

/// Why a program doesn't go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// It got to its end.
    End,
    /// It asked to stop, with this number. 0 means that all is well.
    Exit(i32),
    /// It jumps to itself. Without an operating system, programs end like that.
    Forever,
    /// `ebreak`. Going on is possible.
    Break,
    /// Something that doesn't work.
    Fault(String),
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stop::End => f.write_str("Finished: the program got to its end."),
            Stop::Exit(0) => f.write_str("Finished."),
            Stop::Exit(code) => write!(f, "Finished, with the number {code}."),
            Stop::Forever => f.write_str("Finished: it jumps to itself from here on."),
            Stop::Break => f.write_str("Paused by ebreak."),
            Stop::Fault(why) => f.write_str(why),
        }
    }
}

/// Bytes in memory: where, how many, and their value.
type Bytes = (u32, u32, u32);

/// What one instruction did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effect {
    /// Where it is.
    pub pc: u32,
    /// The instruction.
    pub instruction: Instruction,
    /// The register that it wrote, with the number from before.
    pub register: Option<(u8, u32)>,
    /// What it read from memory.
    pub loaded: Option<Bytes>,
    /// Where it wrote to memory, with the number from before.
    pub stored: Option<Bytes>,
    /// How much was printed before it.
    printed: usize,
}

/// A processor with its registers and its memory, and a program in it.
///
/// The program is at address 0, and its data at [`DATA`]. The stack begins at
/// the end of the memory and grows down. `ra` begins with the end of the
/// program, so that a last `ret` ends it.
#[derive(Debug, Clone)]
pub struct Machine {
    registers: [u32; 32],
    pc: u32,
    memory: Vec<u8>,
    /// How many bytes the program takes.
    size: u32,
    output: String,
    stop: Option<Stop>,
    back: VecDeque<Effect>,
    steps: u64,
}

impl Machine {
    /// Loads a program.
    pub fn new(program: &Program) -> Machine {
        let mut memory = vec![0; MEMORY as usize];
        for p in &program.code {
            let at = p.address as usize;
            memory[at..at + 4].copy_from_slice(&p.word.to_le_bytes());
        }
        let data = DATA as usize;
        memory[data..data + program.data.len()].copy_from_slice(&program.data);
        let size = 4 * program.code.len() as u32;
        let mut registers = [0; 32];
        registers[1] = size;
        registers[2] = MEMORY;
        let mut out = Machine {
            registers,
            pc: 0,
            memory,
            size,
            output: String::new(),
            stop: None,
            back: VecDeque::new(),
            steps: 0,
        };
        out.stop = out.next_stop();
        out
    }

    /// The address of the next instruction.
    pub fn pc(&self) -> u32 {
        self.pc
    }

    /// What is in a register, by number.
    pub fn register(&self, number: u8) -> u32 {
        self.registers[usize::from(number)]
    }

    /// Changes a register. x0 stays 0.
    pub fn set_register(&mut self, number: u8, value: u32) {
        if number > 0 {
            self.registers[usize::from(number)] = value;
        }
    }

    /// Goes to an address, such as the beginning of a function. What was run before
    /// can't be taken back any more.
    pub fn go_to(&mut self, address: u32) {
        self.pc = address;
        self.back.clear();
        self.stop = self.next_stop();
    }

    /// Changes up to 4 bytes of memory, the lowest first. Returns false if there
    /// is no memory, or if the program is there.
    pub fn set_memory(&mut self, address: u32, bytes: u32, value: u32) -> bool {
        let end = address.checked_add(bytes).filter(|e| *e <= MEMORY);
        let Some(end) = end.filter(|_| address >= self.size) else {
            return false;
        };
        let all = &mut self.memory[address as usize..end as usize];
        for (byte, new) in all.iter_mut().zip(value.to_le_bytes()) {
            *byte = new;
        }
        true
    }

    /// Up to 4 bytes of memory, the lowest first. None if there is no memory.
    pub fn read(&self, address: u32, bytes: u32) -> Option<u32> {
        let end = address.checked_add(bytes).filter(|e| *e <= MEMORY)?;
        let all = &self.memory[address as usize..end as usize];
        Some(all.iter().rev().fold(0, |n, b| n << 8 | u32::from(*b)))
    }

    /// What it printed.
    pub fn output(&self) -> &str {
        &self.output
    }

    /// Why it doesn't go on, if it doesn't.
    pub fn stop(&self) -> Option<&Stop> {
        self.stop.as_ref()
    }

    /// How many instructions it has run.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// What the last instruction did.
    pub fn last(&self) -> Option<&Effect> {
        self.back.back()
    }

    /// The instruction that comes next.
    pub fn next(&self) -> Option<Instruction> {
        let inside = self.pc < self.size && self.pc.is_multiple_of(4);
        let word = self.read(self.pc, 4).filter(|_| inside)?;
        Instruction::decode(word)
    }

    /// Whether it stops before the next instruction, wherever it is now.
    fn next_stop(&self) -> Option<Stop> {
        if self.pc == self.size {
            return Some(Stop::End);
        }
        if self.pc > self.size || !self.pc.is_multiple_of(4) {
            return Some(Stop::Fault(format!(
                "It went to 0x{:X}, where there is no instruction. The program is from 0x0 to \
                 0x{:X}.",
                self.pc, self.size
            )));
        }
        if self.next().is_none() {
            let word = self.read(self.pc, 4).unwrap_or(0);
            return Some(Stop::Fault(format!(
                "0x{word:08X} at 0x{:X} is not an instruction.",
                self.pc
            )));
        }
        None
    }

    /// Runs up to `most` instructions. Returns true if it stopped.
    pub fn run(&mut self, most: u64) -> bool {
        (0..most).any(|_| !self.step())
    }

    /// Runs one instruction. Returns false if it doesn't go on after it.
    pub fn step(&mut self) -> bool {
        if self.stop == Some(Stop::Break) {
            self.stop = None;
        }
        if self.stop.is_some() {
            return false;
        }
        let Some(i) = self.next() else {
            self.stop = self.next_stop();
            return false;
        };
        let mut effect = Effect {
            pc: self.pc,
            instruction: i,
            register: None,
            loaded: None,
            stored: None,
            printed: self.output.len(),
        };
        let (a, b) = (self.register(i.rs1), self.register(i.rs2));
        let imm = i.imm as u32;
        let after = self.pc + 4;
        let place = a.wrapping_add(imm);
        let far = self.pc.wrapping_add(imm);
        let (mut next, mut result) = (after, None);
        let signed = |n: u32| n as i32;
        let mut branch = |yes: bool| {
            if yes {
                next = far;
            }
        };
        match i.op {
            Op::Lui => result = Some(imm),
            Op::Auipc => result = Some(far),
            Op::Jal => {
                result = Some(after);
                next = far;
            }
            Op::Jalr => {
                result = Some(after);
                next = place & !1;
            }
            Op::Beq => branch(a == b),
            Op::Bne => branch(a != b),
            Op::Blt => branch(signed(a) < signed(b)),
            Op::Bge => branch(signed(a) >= signed(b)),
            Op::Bltu => branch(a < b),
            Op::Bgeu => branch(a >= b),
            Op::Lb | Op::Lbu | Op::Lh | Op::Lhu | Op::Lw => {
                let bytes = match i.op {
                    Op::Lb | Op::Lbu => 1,
                    Op::Lh | Op::Lhu => 2,
                    _ => 4,
                };
                let n = match self.look_up(place, bytes, "read") {
                    Ok(n) => n,
                    Err(why) => return self.fault(why),
                };
                effect.loaded = Some((place, bytes, n));
                result = Some(match i.op {
                    Op::Lb => n as i8 as u32,
                    Op::Lh => n as i16 as u32,
                    _ => n,
                });
            }
            Op::Sb | Op::Sh | Op::Sw => {
                let bytes = match i.op {
                    Op::Sb => 1,
                    Op::Sh => 2,
                    _ => 4,
                };
                let before = match self.look_up(place, bytes, "write") {
                    Ok(n) => n,
                    Err(why) => return self.fault(why),
                };
                if place < self.size {
                    return self.fault(format!(
                        "It tried to write to 0x{place:X}, which is where the program itself is. \
                         Is the address in {} right?",
                        REGISTERS[usize::from(i.rs1)]
                    ));
                }
                effect.stored = Some((place, bytes, before));
                self.write(place, bytes, b);
            }
            Op::Addi => result = Some(a.wrapping_add(imm)),
            Op::Slti => result = Some((signed(a) < i.imm).into()),
            Op::Sltiu => result = Some((a < imm).into()),
            Op::Xori => result = Some(a ^ imm),
            Op::Ori => result = Some(a | imm),
            Op::Andi => result = Some(a & imm),
            Op::Slli => result = Some(a << imm),
            Op::Srli => result = Some(a >> imm),
            Op::Srai => result = Some((signed(a) >> imm) as u32),
            Op::Add => result = Some(a.wrapping_add(b)),
            Op::Sub => result = Some(a.wrapping_sub(b)),
            Op::Sll => result = Some(a << (b & 31)),
            Op::Slt => result = Some((signed(a) < signed(b)).into()),
            Op::Sltu => result = Some((a < b).into()),
            Op::Xor => result = Some(a ^ b),
            Op::Srl => result = Some(a >> (b & 31)),
            Op::Sra => result = Some((signed(a) >> (b & 31)) as u32),
            Op::Or => result = Some(a | b),
            Op::And => result = Some(a & b),
            Op::Fence => {}
            Op::Ebreak => self.stop = Some(Stop::Break),
            Op::Ecall => match self.call() {
                Ok(stop) => self.stop = stop,
                Err(why) => return self.fault(why),
            },
        }
        if let Some(n) = result.filter(|_| i.rd > 0) {
            effect.register = Some((i.rd, self.register(i.rd)));
            self.set_register(i.rd, n);
        }
        if next == self.pc && effect.register.is_none() {
            self.stop = Some(Stop::Forever);
        }
        self.pc = next;
        self.steps += 1;
        if self.back.len() == MOST_BACK {
            self.back.pop_front();
        }
        self.back.push_back(effect);
        if matches!(self.stop, None | Some(Stop::Break)) {
            self.stop = self.next_stop().or(self.stop.take());
        }
        self.stop.is_none()
    }

    fn fault(&mut self, why: String) -> bool {
        self.stop = Some(Stop::Fault(why));
        false
    }

    /// Takes the last instruction back. Returns false if there is none.
    pub fn step_back(&mut self) -> bool {
        let Some(e) = self.back.pop_back() else {
            return false;
        };
        if let Some((r, before)) = e.register {
            self.set_register(r, before);
        }
        if let Some((at, bytes, before)) = e.stored {
            self.write(at, bytes, before);
        }
        self.output.truncate(e.printed);
        self.pc = e.pc;
        self.steps -= 1;
        self.stop = None;
        true
    }

    fn write(&mut self, address: u32, bytes: u32, value: u32) {
        let at = address as usize;
        let all = value.to_le_bytes();
        self.memory[at..at + bytes as usize].copy_from_slice(&all[..bytes as usize]);
    }

    /// Reads memory for an instruction, which can go wrong.
    fn look_up(&self, address: u32, bytes: u32, what: &str) -> Result<u32, String> {
        if !address.is_multiple_of(bytes) {
            return Err(format!(
                "It tried to {what} {bytes} bytes at 0x{address:X}. Such an address has to be a \
                 multiple of {bytes}."
            ));
        }
        self.read(address, bytes).ok_or_else(|| {
            format!(
                "It tried to {what} at 0x{address:X}, but there is no memory there. The last byte \
                 is at 0x{:X}.",
                MEMORY - 1
            )
        })
    }

    /// `ecall`: a7 says what to do, and a0 is what to do it with. The numbers
    /// are those of other RISC-V simulators.
    fn call(&mut self) -> Result<Option<Stop>, String> {
        let a0 = self.register(10);
        match self.register(17) {
            1 => self.output += &(a0 as i32).to_string(),
            4 => {
                let bytes = (a0..MEMORY).map(|at| self.memory[at as usize]);
                let text: Vec<u8> = bytes.take_while(|b| *b != 0).collect();
                self.output += &String::from_utf8_lossy(&text);
            }
            10 => return Ok(Some(Stop::Exit(0))),
            11 => self.output.push(char::from_u32(a0 & 0xff).unwrap_or('?')),
            34 => self.output += &format!("0x{a0:08x}"),
            93 => return Ok(Some(Stop::Exit(a0 as i32))),
            n => {
                return Err(format!(
                    "a7 is {n}, but the system doesn't know that one. 1 prints a number, 4 a \
                     text, 11 a character, and 10 ends the program."
                ));
            }
        }
        match self.output.len() > MOST_OUTPUT {
            true => Err("It printed too much. Is there a loop that never ends?".into()),
            false => Ok(None),
        }
    }
}
