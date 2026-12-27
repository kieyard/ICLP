// SPDX-License-Identifier: GPL-2.0-or-later
//! RISC-V for the Academy: the 40 instructions of RV32I, an assembler that
//! explains what is wrong, and a processor that runs one instruction at a time,
//! forwards and backwards.
//!
//! ```
//! let program = iclp_riscv::assemble("li a0, 6\nslli a0, a0, 2").unwrap();
//! let mut cpu = iclp_riscv::Machine::new(&program);
//! cpu.run(100);
//! assert_eq!(cpu.register(10), 24);
//! ```

mod asm;
mod instruction;
mod machine;

pub use asm::{Placed, Problem, Program, assemble};
pub use instruction::{Field, Format, Instruction, Op, Part, REGISTERS, register};
pub use machine::{Effect, Machine, Stop};

/// How many bytes of memory there are.
pub const MEMORY: u32 = 0x1_0000;
/// Where `.data` begins. The program itself begins at 0.
pub const DATA: u32 = 0x2000;
