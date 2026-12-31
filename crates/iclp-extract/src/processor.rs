// SPDX-License-Identifier: GPL-2.0-or-later
//! The parts of a processor that a program needs to run on it.

use iclp_db::wire_key;

/// What a [`CpuPart`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CpuPartKind {
    /// The memory with the program. I is the instruction at address A.
    Program,
    /// The memory with the data. Q is what is at address A. When CLK rises, D
    /// goes there if WE is 1. F says how many bytes there are, and what comes
    /// before them, with the same numbers as funct3 of an instruction.
    Data,
    /// The registers. When CLK rises, D goes into register RD if WE is 1.
    Registers,
}

/// A part of a circuit that has something to do with a program. There is nothing
/// inside a memory, as it is only modelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuPart {
    /// What it is.
    pub kind: CpuPartKind,
    /// Its name in the circuit.
    pub name: String,
    /// The names of its pins, and the wires that they are on.
    pub pins: Vec<(String, usize)>,
}

impl CpuPartKind {
    /// What a cell is, going by its name and its pins.
    pub fn of<'a>(name: &str, pins: impl IntoIterator<Item = &'a str>) -> Option<CpuPartKind> {
        let memory = [CpuPartKind::Program, CpuPartKind::Data];
        if let Some(kind) = memory.into_iter().find(|k| k.is_called(name)) {
            return Some(kind);
        }
        let pins: Vec<String> = pins.into_iter().map(wire_key).collect();
        let wanted = ["WE", "CLK", "RD4", "RD0", "D31", "D0", "RA0", "RB0"];
        let has = |n: &&str| pins.contains(&wire_key(n));
        wanted.iter().all(has).then_some(CpuPartKind::Registers)
    }

    fn is_called(self, name: &str) -> bool {
        self.cell().is_some_and(|c| c.eq_ignore_ascii_case(name))
    }

    /// The name that a cell must have to be this memory. Registers can have any.
    pub fn cell(self) -> Option<&'static str> {
        match self {
            CpuPartKind::Program => Some("instruction_memory"),
            CpuPartKind::Data => Some("data_memory"),
            CpuPartKind::Registers => None,
        }
    }

    /// Whether it is one of the memories, which ICLP simulates by itself.
    pub fn is_memory(self) -> bool {
        self != CpuPartKind::Registers
    }

    /// The pins of a memory that go in, and those that come out.
    pub fn pins(self) -> [&'static [&'static str]; 2] {
        match self {
            CpuPartKind::Program => [&["A[31:0]"], &["I[31:0]"]],
            CpuPartKind::Data => [&["A[31:0]", "D[31:0]", "F[2:0]", "WE", "CLK"], &["Q[31:0]"]],
            CpuPartKind::Registers => [&[], &[]],
        }
    }

    /// Whether a pin of a memory is one that it drives.
    pub fn drives(self, pin: &str) -> bool {
        let out = self.pins()[1].iter().flat_map(|p| iclp_db::wire_names(p));
        out.into_iter().any(|p| wire_key(&p) == wire_key(pin))
    }
}

impl CpuPart {
    /// The same part, seen from outside of the cell that it is in. `place` says
    /// which wire there each wire of the cell is.
    pub fn inside(&self, title: &str, place: &[usize]) -> CpuPart {
        let pins = self.pins.iter().map(|(n, w)| (n.clone(), place[*w]));
        CpuPart {
            kind: self.kind,
            name: format!("{title}.{}", self.name),
            pins: pins.collect(),
        }
    }

    /// The wire that a pin is on.
    pub fn pin(&self, name: &str) -> Option<usize> {
        let mut all = self.pins.iter();
        all.find(|(n, _)| wire_key(n) == wire_key(name))
            .map(|p| p.1)
    }

    /// The wires that a memory drives.
    pub fn driven(&self) -> impl Iterator<Item = usize> + '_ {
        let pins = self.pins.iter();
        pins.filter(|(n, _)| self.kind.drives(n)).map(|p| p.1)
    }

    /// The wires of a number, from bit 0. `None` if one of them is missing.
    pub fn bus(&self, name: &str, bits: usize) -> Option<Vec<usize>> {
        (0..bits).map(|i| self.pin(&format!("{name}{i}"))).collect()
    }
}

/// Says that the memories among some parts are left out, one line for each.
pub fn left_out(parts: &[CpuPart]) -> Vec<String> {
    let memories = parts.iter().filter(|b| b.kind.is_memory());
    let text = |b: &CpuPart| {
        format!(
            "{} is a memory that ICLP plays by itself, so there is nothing to compare in it",
            b.name
        )
    };
    memories.map(text).collect()
}
