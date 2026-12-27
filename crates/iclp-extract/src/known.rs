// SPDX-License-Identifier: GPL-2.0-or-later
use crate::Netlist;
use iclp_tech::Technology;

/// A common circuit to compare a layout with, without having a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known {
    /// What it is, in words.
    pub title: &'static str,
    /// The name of its subcircuit.
    pub name: &'static str,
    /// The SPICE netlist.
    pub text: &'static str,
}

macro_rules! known {
    ($($title:literal $name:literal),* $(,)?) => {
        &[$(Known {
            title: $title,
            name: $name,
            text: include_str!(concat!("../../../examples/netlists/", $name, ".sp")),
        }),*]
    };
}

/// The circuits there are.
pub const KNOWN: &[Known] = known![
    "Inverter (NOT)" "inverter",
    "Inverter, W = 0.6 and 0.8 µm" "inverter_sized",
    "NAND, 2 inputs" "nand2",
    "NOR, 2 inputs" "nor2",
    "AND, 2 inputs" "and2",
    "OR, 2 inputs" "or2",
    "XOR, 2 inputs" "xor2",
    "Half adder" "half_adder",
    "Full adder" "full_adder",
    "Full adder, of two half adders" "full_adder_ha",
    "Adder, 2 bits" "adder2",
    "Adder, 2 bits, of half adders" "adder2_ha",
    "Adder, 8 bits" "adder8",
    "SR latch" "sr_latch",
    "D latch, of NANDs" "d_latch_nands",
    "D latch, with transmission gates" "d_latch",
    "D flip-flop" "dff",
    "Register, 1 bit, with enable and reset" "reg_bit",
    "Traffic lights" "traffic_lights",
    "Multiplexer, 4 to 1" "mux4",
    "Multiplexer, 8 to 1" "mux8",
    "AND, OR and XOR, 1 bit" "logic_bit",
    "AND, OR and XOR, 32 bits" "logic32",
    "Is it zero? 4 bits" "zero4",
    "Is it zero? 32 bits" "zero32",
    "Less than, from the top bits" "less",
    "Shifter to the right, 8 bits" "shift8",
    "Shifter, 32 bits" "shifter32",
    "ALU, 32 bits" "alu32",
    "Memory cell" "sram_bit",
    "Row selector of a memory" "row_select",
    "Memory, 8 words of 8 bits" "sram8x8",
    "Register, one bit with two ways out" "reg_cell",
    "Registers of RISC-V, 32 of 32 bits" "regfile32",
];

impl Known {
    /// The circuit with this subcircuit name.
    pub fn find(name: &str) -> Option<&'static Known> {
        KNOWN.iter().find(|k| k.name == name)
    }

    /// The circuit, for [`compare`](crate::compare).
    pub fn netlist(&self, tech: &Technology) -> Result<Netlist, String> {
        Netlist::from_spice(self.text, Some(self.name), tech)
    }
}
