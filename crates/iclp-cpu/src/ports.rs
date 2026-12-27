// SPDX-License-Identifier: GPL-2.0-or-later
//! Where a circuit has what a program needs.

use iclp_extract::{CpuPart, CpuPartKind};
use iclp_sim::{GateSim, Level, Pins};

/// Wires that are a number together, from bit 0.
pub(crate) type Bus = Vec<usize>;

/// The wires of a processor that are watched or set from outside.
#[derive(Debug, Clone)]
pub(crate) struct Ports {
    pub clock: Vec<usize>,
    pub reset: Vec<usize>,
    /// The address of the instruction, and the instruction.
    pub fetch: [Bus; 2],
    pub data: Data,
    pub registers: Registers,
}

/// The pins of the memory for data.
#[derive(Debug, Clone)]
pub(crate) struct Data {
    pub address: Bus,
    pub write: Bus,
    pub size: Bus,
    pub enable: usize,
    pub read: Bus,
}

/// How something gets into a register.
#[derive(Debug, Clone)]
pub(crate) struct Registers {
    pub number: Bus,
    pub value: Bus,
    pub enable: usize,
}

impl Ports {
    pub fn new(pins: &Pins, blocks: &[CpuPart]) -> Result<Ports, String> {
        let input = |name: &str, what: &str| {
            let mut all = pins.inputs.iter();
            let found = all.find(|p| p.name.eq_ignore_ascii_case(name));
            let found = found.ok_or_else(|| {
                format!("A processor needs an input called {name}, {what}. This circuit has none.")
            });
            found.map(|p| p.nets.clone())
        };
        // Registers can be a cell in another one with the same pins.
        let is_inside = |b: &CpuPart| {
            let mut others = blocks.iter().filter(|o| o.kind == b.kind);
            others.any(|o| {
                b.name
                    .strip_prefix(&o.name)
                    .is_some_and(|n| n.starts_with('.'))
            })
        };
        let only = |kind: CpuPartKind, what: &str| {
            let mut all = blocks.iter().filter(|b| b.kind == kind && !is_inside(b));
            match (all.next(), all.next()) {
                (Some(b), None) => Ok(b),
                (None, _) => Err(format!("There is no {what} in this circuit.")),
                (Some(a), Some(b)) => Err(format!(
                    "There can be only one {what}, but {} and {} are both one.",
                    a.name, b.name
                )),
            }
        };
        let bus = |b: &CpuPart, name: &str, bits: usize| {
            b.bus(name, bits).ok_or_else(|| {
                let last = bits - 1;
                format!("{} needs all {bits} wires {name}[{last}:0].", b.name)
            })
        };
        let pin = |b: &CpuPart, name: &str| {
            let found = b.pin(name);
            found.ok_or_else(|| format!("Nothing is on {name} of {}.", b.name))
        };
        let clock = input("CLK", "for the clock")?;
        let reset = input("RST", "which sets the program counter to 0")?;
        let program = only(
            CpuPartKind::Program,
            "instruction memory (instruction_memory)",
        )?;
        let data = only(CpuPartKind::Data, "data memory (data_memory)")?;
        let registers = only(
            CpuPartKind::Registers,
            "register file, with the pins RA, RB, RD, D, WE and CLK",
        )?;
        Ok(Ports {
            clock,
            reset,
            fetch: [bus(program, "A", 32)?, bus(program, "I", 32)?],
            data: Data {
                address: bus(data, "A", 32)?,
                write: bus(data, "D", 32)?,
                size: bus(data, "F", 3)?,
                enable: pin(data, "WE")?,
                read: bus(data, "Q", 32)?,
            },
            registers: Registers {
                number: bus(registers, "RD", 5)?,
                value: bus(registers, "D", 32)?,
                enable: pin(registers, "WE")?,
            },
        })
    }
}

/// A number on some wires, of which some may have no clear level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seen {
    pub value: u32,
    /// The bits that are neither 0 nor 1.
    pub unclear: u32,
}

impl Seen {
    pub fn known(self) -> Option<u32> {
        (self.unclear == 0).then_some(self.value)
    }

    /// Only the lowest bits.
    pub fn low(self, bits: u32) -> Seen {
        let mask = u32::MAX.checked_shr(32 - bits).unwrap_or(0);
        Seen {
            value: self.value & mask,
            unclear: self.unclear & mask,
        }
    }
}

pub(crate) fn see(sim: &GateSim, bus: &[usize]) -> Seen {
    let mut out = Seen {
        value: 0,
        unclear: 0,
    };
    for (i, net) in bus.iter().enumerate() {
        match sim.level(*net) {
            Some(Level::One) => out.value |= 1 << i,
            Some(Level::Zero) => {}
            _ => out.unclear |= 1 << i,
        }
    }
    out
}

pub(crate) fn drive(sim: &mut GateSim, bus: &[usize], value: u32) {
    for (i, net) in bus.iter().enumerate() {
        sim.set(*net, Some(value >> i & 1 == 1));
    }
}
