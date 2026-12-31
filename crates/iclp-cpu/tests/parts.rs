// SPDX-License-Identifier: GPL-2.0-or-later
//! Tests of the parts of a processor, with good ones and with mistakes.

use iclp_cpu::Circuit;
use iclp_cpu::parts::{PROGRAMS, controls, fetches, immediate, runs, signals};
use iclp_db::Document;
use iclp_riscv::{Format, Op};
use iclp_schematic::{Logic, Table, gate_cells};

const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/riscv32.iclp");

/// A cell of the example.
fn cell(name: &str) -> Circuit {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let lib = iclp_io::native::load(EXAMPLE.as_ref()).unwrap().library;
    let n = iclp_schematic::netlist(&lib, lib.find_cell(name).unwrap(), &tech).unwrap();
    Circuit::from_netlist(&n, &tech)
}

fn verilog(text: &str) -> Circuit {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let model = iclp_verilog::simulate(text, None, &tech, &|_| None).unwrap();
    Circuit {
        sim: model.sim,
        pins: model.pins,
        parts: model.blocks,
    }
}

fn riscv32(from: &str, to: &str) -> Circuit {
    let text = include_str!("../../../examples/verilog/riscv32.v").replace("\r\n", "\n");
    assert_eq!(text.matches(from).count(), 1, "{from}");
    verilog(&text.replace(from, to))
}

#[test]
fn the_example_does_every_program() {
    let c = cell("riscv32");
    for (name, _) in PROGRAMS {
        assert_eq!(runs(&c, name), Ok(()), "{name}");
    }
}

#[test]
fn each_program_finds_what_it_is_about() {
    for (from, to, name, message) in [
        (
            "I[30] & (OP",
            "I[30] & (OPIMM | OP",
            "numbers",
            "addi t1, zero, -1",
        ),
        (
            "I[30] & (OP",
            "1'b0 & (OP",
            "registers",
            "sub a1, t0, t1: It should",
        ),
        (
            ".D(RS2), .F(F3)",
            ".D(RS2), .F(3'b010)",
            "memory",
            "sb t1, 1(s0)",
        ),
        (" ^ F3[0]", "", "branches", "bne"),
        ("{Y[31:1], 1'b0}", "Y", "jumps", "should be 0x30 after jalr"),
        ("AUIPC ? PC :", "1'b0 ? PC :", "upper", "auipc a2, 0"),
    ] {
        let c = riscv32(from, to);
        for (other, _) in PROGRAMS {
            match runs(&c, other) {
                Ok(()) => assert_ne!(other, name),
                Err(e) if other == name => assert!(e.contains(message), "{name}: {e}"),
                Err(_) => {}
            }
        }
    }
}

const FETCH: &str = "
module fetch(input CLK, input RST);
  wire [31:0] PC, NEXT, C, I;
  reg_bit r[31:0](.D(NEXT), .EN(1'b1), .RST(RST), .CLK(CLK), .Q(PC));
  full_adder a[31:0](.A(PC), .B(32'd4), .CIN({C[30:0], 1'b0}), .S(NEXT), .COUT(C));
  instruction_memory m(.A(PC), .I(I));
endmodule
";

#[test]
fn fetching_goes_through_the_program() {
    // The modules inside the example, without its first one.
    let all = include_str!("../../../examples/verilog/riscv32.v").replace("\r\n", "\n");
    let rest = &all[all.find("endmodule").unwrap() + 9..];
    let with = |from: &str, to: &str| verilog(&(FETCH.replace(from, to) + rest));
    assert_eq!(fetches(&with("", "")), Ok(()));
    for (from, to, message) in [
        (
            "32'd4",
            "32'd1",
            "After address 0, the address should be 4, but it is 1.",
        ),
        (
            ".RST(RST)",
            ".RST(1'b0)",
            "After a reset, the address should be 0",
        ),
        (
            ".A(PC), .I(I)",
            ".A(NEXT), .I(I)",
            "should be 0, but it is 4",
        ),
    ] {
        let e = fetches(&with(from, to)).unwrap_err();
        assert!(e.contains(message), "{e}");
    }
    assert!(
        fetches(&cell("alu32"))
            .unwrap_err()
            .contains("no instruction memory")
    );
}

const ALL: [Format; 5] = [Format::I, Format::S, Format::B, Format::J, Format::U];

#[test]
fn numbers_in_instructions_are_put_together() {
    assert_eq!(immediate(&cell("immediate"), &ALL), Ok(()));
    let small = |bits: &str| {
        verilog(&format!(
            "module imm(input [31:7] I, output [31:0] IMM);
               buf b[31:0](IMM, {bits});
             endmodule"
        ))
    };
    let c = small("{{20{I[31]}}, I[31:20]}");
    assert_eq!(immediate(&c, &ALL[..1]), Ok(()));
    let e = immediate(&c, &ALL).unwrap_err();
    assert_eq!(e, "There is no pin STORE.");
    let e = immediate(&small("{20'b0, I[31:20]}"), &ALL[..1]).unwrap_err();
    assert!(
        e.contains("IMM should be 0xFFFFFFFF, which is -1, but it is 0x00000FFF, which is 4095"),
        "{e}"
    );
}

/// Everything that a processor has to know about an instruction.
const CONTROL: &str = "
I6 I5 I4 I3 I2 I14 I13 I12 I30 | LOAD STORE BRANCH JAL JALR AUIPC LUI UPPER WE USE_RS2 MATHS F2 F1 F0 ALT
load:   00000 ----  | 10000000 100 0000
store:  01000 ----  | 01000000 000 0000
less:   11000 -0--  | 00100000 010 010-
below:  11000 -1--  | 00100000 010 011-
jal:    11011 ----  | 00010000 1-0 ----
jalr:   11001 ----  | 00001000 100 0000
auipc:  00101 ----  | 00000101 100 0000
lui:    01101 ----  | 00000011 100 0000
others: 0
";

/// The rows for calculations, where the ALU does what funct3 says.
fn control(immediate_alt: bool) -> Table {
    let mut text = CONTROL.replace("others: 0\n", "");
    for f in 0..8 {
        for alt in 0..2 {
            let own = |yes: bool| if yes { alt } else { 0 };
            text += &format!("01100 {f:03b} {alt} | 00000000 111 {f:03b} {alt}\n");
            let a = own(f == 5 || immediate_alt);
            text += &format!("00100 {f:03b} {alt} | 00000000 101 {f:03b} {a}\n");
        }
    }
    Table::parse(&(text + "others: 0")).unwrap()
}

fn drawn(table: &Table) -> Circuit {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let logic = Logic::new(table).unwrap();
    let like = iclp_db::Library::new("t", tech.dbu_per_micron);
    let (lib, cells) = gate_cells(&like, &tech).unwrap();
    let s = logic.draw(&lib, cells, &tech).unwrap();
    let mut doc = Document::new(lib);
    let mut edit = doc.edit("Draw");
    let cell = edit.create_cell("control").unwrap();
    edit.set_schematic(cell, Some(s)).unwrap();
    edit.commit();
    let n = iclp_schematic::netlist(doc.library(), cell, &tech).unwrap();
    Circuit::from_netlist(&n, &tech)
}

const SIGNALS: [&str; 15] = iclp_cpu::parts::SIGNALS;

#[test]
fn a_control_unit_can_be_made_from_a_table() {
    let t = control(false);
    let count = Logic::new(&t).unwrap().count();
    assert!(count.iter().sum::<usize>() < 60, "{count:?}");
    assert_eq!(controls(&drawn(&t), &SIGNALS), Ok(()));
    // The highest bits of a number aren't part of the instruction's name.
    let e = controls(&drawn(&control(true)), &SIGNALS).unwrap_err();
    assert!(
        e.starts_with("For addi ") && e.ends_with("ALT should be 0, but it is 1."),
        "{e}"
    );
    let e = controls(&drawn(&t), &["WE", "WRITE"]).unwrap_err();
    assert_eq!(e, "There is no signal called WRITE.");
    let e = controls(&cell("alu32"), &["WE"]).unwrap_err();
    assert_eq!(e, "There is no pin WE.");
}

#[test]
fn the_signals_agree_with_the_instructions() {
    for op in Op::ALL {
        let s = signals(*op);
        if let Some((_, f, alt)) = op.alu() {
            // Those of a branch or an address don't say it with funct3.
            let got = [s[11], s[12], s[13]].map(|b| b.map(u32::from));
            if s[10] == Some(true) {
                assert_eq!(got, [Some(f >> 2 & 1), Some(f >> 1 & 1), Some(f & 1)]);
                assert_eq!(s[14], Some(alt), "{op:?}");
            }
        }
    }
}
