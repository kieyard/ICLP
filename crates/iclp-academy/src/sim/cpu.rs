// SPDX-License-Identifier: GPL-2.0-or-later
//! Which parts of a processor each instruction uses.

/// The instructions in the [`Datapath`](super::SimKind::Datapath) simulation.
pub const NAMES: [&str; 6] = [
    "add a0, a1, a2",
    "addi a0, a1, 5",
    "lw a0, 8(a1)",
    "sw a0, 8(a1)",
    "beq a0, a1, loop",
    "jal ra, sort",
];
/// The place of the one that reads memory.
pub const LOAD: usize = 2;
/// The place of the one that writes to memory.
pub const STORE: usize = 3;

/// A part of a processor that does one instruction in every clock cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Block {
    /// The program counter.
    Pc,
    /// The adder for the next address.
    Four,
    /// The instruction memory.
    Program,
    /// The control unit.
    Control,
    /// The registers.
    Registers,
    /// What finds the number in an instruction.
    Immediate,
    /// The ALU.
    Alu,
    /// The data memory.
    Data,
    /// The way back to the registers.
    Back,
    /// The adder for the address to jump to.
    Target,
}

impl Block {
    /// All of them.
    pub const ALL: [Block; 10] = [
        Block::Pc,
        Block::Four,
        Block::Program,
        Block::Control,
        Block::Registers,
        Block::Immediate,
        Block::Alu,
        Block::Data,
        Block::Back,
        Block::Target,
    ];

    /// Its name, and the module that it is from.
    pub fn title(self) -> (&'static str, &'static str) {
        match self {
            Block::Pc => ("PC", "E10"),
            Block::Four => ("+ 4", "D09"),
            Block::Program => ("Instruction memory", "E12"),
            Block::Control => ("Control unit", "new"),
            Block::Registers => ("Registers", "E12"),
            Block::Immediate => ("Number", "new"),
            Block::Alu => ("ALU", "E11"),
            Block::Data => ("Data memory", "E12"),
            Block::Back => ("Result", "E11"),
            Block::Target => ("PC + number", "D09"),
        }
    }
}

/// The parts whose result matters for an instruction.
pub fn used(instruction: usize) -> Vec<Block> {
    use Block::{Alu, Back, Control, Data, Four, Immediate, Pc, Program, Registers, Target};
    let own: &[Block] = match instruction {
        0 => &[Registers, Alu, Back],
        1 => &[Registers, Immediate, Alu, Back],
        LOAD => &[Registers, Immediate, Alu, Data, Back],
        STORE => &[Registers, Immediate, Alu, Data],
        4 => &[Registers, Immediate, Alu, Target],
        _ => &[Immediate, Target, Back],
    };
    [Pc, Four, Program, Control]
        .iter()
        .chain(own)
        .copied()
        .collect()
}
