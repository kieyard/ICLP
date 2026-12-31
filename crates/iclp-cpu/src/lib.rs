// SPDX-License-Identifier: GPL-2.0-or-later
//! Runs RISC-V programs on the circuit of a processor.
//!
//! The circuit can be anything that [`GateSim`](iclp_sim::GateSim) can simulate.
//! It needs a clock CLK, a reset RST, the two memories, and registers with a pin
//! for what is written to them. [`Cpu`] plays the memories, and watches what the
//! circuit writes. The reference processor of [`iclp_riscv`] runs the same program
//! beside it, so the first thing that is different is found at once.
//!
//! A processor may take several clock cycles for one instruction, as long as it
//! finishes them in order. How many it takes is measured before the program starts,
//! while the registers get the values that they begin with.
//!
//! [`parts`] tests what isn't a whole processor yet. [`Debugger`] goes through a program one clock cycle at a time, and back again.

mod circuit;
mod cpu;
mod debugger;
mod expect;
pub mod parts;
mod ports;

pub use circuit::Circuit;
pub use cpu::{Cpu, Cycle, Outcome};
pub use debugger::Debugger;
pub use expect::Mistake;
