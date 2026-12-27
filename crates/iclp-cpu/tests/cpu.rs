// SPDX-License-Identifier: GPL-2.0-or-later
//! Runs programs on whole processors: good ones, and ones with a mistake in them.

use iclp_cpu::{Circuit, Cpu, Mistake, Outcome};
use iclp_riscv::{Machine, Program, Stop, assemble};
use std::fmt::Write as _;
use std::path::Path;

const VERILOG: &str = include_str!("../../../examples/verilog/riscv32.v");

fn program(text: &str) -> Program {
    assemble(text).unwrap_or_else(|p| panic!("{p:?}\n{text}"))
}

fn example(name: &str) -> Program {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/programs");
    let file = Path::new(folder).join(name).with_extension("s");
    program(&std::fs::read_to_string(file).unwrap())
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

fn schematic() -> Circuit {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/riscv32.iclp");
    let lib = iclp_io::native::load(file.as_ref()).unwrap().library;
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let drawn = iclp_schematic::circuit(&lib, lib.find_cell("riscv32").unwrap(), &tech).unwrap();
    assert!(drawn.netlist.parts.len() > 25_000);
    Circuit::from_netlist(&drawn.netlist, &tech)
}

/// The example with some of its text replaced.
fn changed(changes: &[(&str, &str)]) -> Circuit {
    let mut text = VERILOG.replace("\r\n", "\n");
    for (from, to) in changes {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text = text.replace(from, to);
    }
    verilog(&text)
}

/// A processor that fetches an instruction while it does the one before it.
fn pipelined() -> Circuit {
    changed(&[
        (
            ".A(PC), .I(I));",
            ".A(PC), .I(IN));
             wire [31:0] IN, HERE, AFTER, CA;
             wire GO = JALR | JAL | TAKEN;
             reg_bit ir[31:0](.D(GO ? 32'h13 : IN), .EN(1'b1), .RST(RST), .CLK(CLK), .Q(I));
             reg_bit at[31:0](.D(PC), .EN(1'b1), .RST(RST), .CLK(CLK), .Q(HERE));
             full_adder a[31:0](.A(HERE), .B(32'd4), .CIN({CA[30:0], 1'b0}), .S(AFTER), .COUT(CA));",
        ),
        ("AUIPC ? PC", "AUIPC ? HERE"),
        ("far[31:0](.A(PC)", "far[31:0](.A(HERE)"),
        ("JALR ? PC4 : Y", "JALR ? AFTER : Y"),
    ])
}

/// Runs a program to its end, and checks that the reference agrees.
fn right(circuit: Circuit, p: &Program) -> Cpu {
    let mut cpu = Cpu::new(circuit, p).unwrap();
    let end = cpu.run(50_000).cloned();
    let Some(Outcome::Done(_)) = end else {
        panic!("{end:?}");
    };
    let mut alone = Machine::new(p);
    alone.run(50_000);
    assert_eq!(cpu.reference().steps(), alone.steps());
    assert_eq!(cpu.reference().output(), alone.output());
    cpu
}

fn wrong(circuit: Circuit, p: &Program) -> Mistake {
    let mut cpu = Cpu::new(circuit, p).unwrap();
    match cpu.run(50_000) {
        Some(Outcome::Wrong(m)) => m.clone(),
        other => panic!("{other:?}"),
    }
}

/// A program with every instruction there is, on numbers that are hard.
fn everything(mut seed: u64) -> Program {
    let mut random = move |below: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 20) % below
    };
    let mut out = String::from(".data\nroom: .space 64\n.text\nla s0, room\n");
    let register = |n: u64| format!("x{}", [5, 6, 7, 10, 11, 28, 31, 0][n as usize]);
    for r in 0..7 {
        let n = [0, 1, -1, i32::MIN, i32::MAX][random(5) as usize];
        let _ = writeln!(out, "li {}, {n}", register(r));
    }
    let three = "add sub sll slt sltu xor srl sra or and";
    let number = "addi slti sltiu xori ori andi";
    let shift = "slli srli srai";
    let branch = "beq bne blt bge bltu bgeu";
    let memory = "lb lh lw lbu lhu sb sh sw";
    let all = [
        three,
        number,
        shift,
        branch,
        memory,
        "lui auipc",
        "jal jalr",
    ];
    for i in 0..120 {
        for (kind, ops) in all.iter().enumerate() {
            let ops: Vec<&str> = ops.split(' ').collect();
            let op = ops[(i + random(2) as usize) % ops.len()];
            let [d, a, b] = [0; 3].map(|_| register(random(8)));
            let n = random(4096) as i64 - 2048;
            let _ = match kind {
                0 => writeln!(out, "{op} {d}, {a}, {b}"),
                1 => writeln!(out, "{op} {d}, {a}, {n}"),
                2 => writeln!(out, "{op} {d}, {a}, {}", random(32)),
                3 => writeln!(out, "{op} {a}, {b}, b{i}\naddi {d}, {d}, 1\nb{i}:"),
                4 => {
                    let size = match op.as_bytes()[1] {
                        b'b' => 1,
                        b'h' => 2,
                        _ => 4,
                    };
                    writeln!(out, "{op} {d}, {}(s0)", random(64 / size) * size)
                }
                5 => writeln!(out, "{op} {d}, {}", random(1 << 20)),
                _ if op == "jal" => writeln!(out, "jal {d}, j{i}\nxori {a}, {a}, 7\nj{i}:"),
                // One more than the address, as the lowest bit doesn't count.
                _ => writeln!(out, "la x9, j{i}\njalr {d}, 1(x9)\nxori {a}, {a}, 7\nj{i}:"),
            };
        }
    }
    program(&out)
}

#[test]
fn the_examples_run_on_every_processor() {
    let texts = [
        ("sum", ""),
        ("hello", "Hello from RISC-V!\n"),
        ("multiply", "5535"),
        ("sort", "-3 0 5 7 19 23 42 88 "),
    ];
    for circuit in [verilog(VERILOG), schematic()] {
        for (name, printed) in texts {
            let cpu = right(circuit.clone(), &example(name));
            assert_eq!(cpu.depth(), 0);
            assert_eq!(cpu.cycles(), cpu.reference().steps());
            assert_eq!(cpu.reference().output(), printed);
        }
    }
}

#[test]
fn every_instruction_works() {
    right(verilog(VERILOG), &everything(1));
    right(schematic(), &everything(2));
}

#[test]
fn a_pipeline_is_compared_by_what_it_writes() {
    for p in [example("sort"), example("multiply"), everything(3)] {
        let cpu = right(pipelined(), &p);
        assert_eq!(cpu.depth(), 1);
        // Every jump loses a cycle.
        assert!(cpu.cycles() > cpu.reference().steps());
    }
}

#[test]
fn a_cycle_says_what_happened() {
    let p = program("li a0, 7\nsw a0, -4(sp)\nlb a1, -4(sp)\n");
    let mut cpu = Cpu::new(verilog(VERILOG), &p).unwrap();
    let c = cpu.step().unwrap();
    assert_eq!((c.number, c.pc, c.register), (1, Some(0), Some((10, 7))));
    let c = cpu.step().unwrap();
    assert_eq!((c.register, c.stored), (None, Some((0xFFFC, 4, 7))));
    let c = cpu.step().unwrap();
    assert_eq!(c.instruction.unwrap().to_string(), "lb a1, -4(sp)");
    assert_eq!(c.register, Some((11, 7)));
    assert_eq!(cpu.step(), None);
    assert_eq!(cpu.outcome(), Some(&Outcome::Done(Stop::End)));
}

#[test]
fn mistakes_are_found_where_they_happen() {
    // What is changed, a program, and the address and the words of the mistake.
    let nop = "nop\n";
    let cases = [
        (
            ("I[30] & (OP", "1'b0 & (OP"),
            "li a0, 9\nli a1, 2\nsub a2, a0, a1",
            (
                8,
                "should write 7 to register x12 (a2), but the circuit writes 0xB (11)",
            ),
        ),
        (
            (" ^ F3[0]", ""),
            "li a0, 1\nbne a0, zero, on\nnop\non: nop",
            (12, "should be 0xC after bne a0, zero, .+8, but it is 0x8"),
        ),
        (
            ("LOAD | OPIMM | OP;", "OPIMM | OP;"),
            "li a0, 3\nlw a1, -4(sp)",
            (4, "but the circuit writes nothing. Is WE 1?"),
        ),
        (
            ("wire WE = LUI", "wire WE = BRANCH | LUI"),
            "beq zero, zero, on\non: nop",
            (0, "should write nothing to a register"),
        ),
        (
            (".WE(STORE)", ".WE(1'b0)"),
            "li a0, 5\nsb a0, -1(sp)",
            (
                4,
                "should write 1 byte, 5 to memory at 0xFFFF, but the circuit writes nothing",
            ),
        ),
        (
            (".D(RS2), .F(F3)", ".D(RS2), .F(3'b010)"),
            "li a0, 5\nsb a0, -4(sp)",
            (
                4,
                "1 byte, 5 to memory at 0xFFFC, but the circuit writes 4 bytes, 5 to",
            ),
        ),
        (
            ("{Y[31:1], 1'b0}", "Y"),
            "li a0, 9\njalr ra, 0(a0)\non: nop",
            (8, "should be 0x8 after jalr"),
        ),
        (
            ("AUIPC ? PC :", "AUIPC ? 32'bz :"),
            "nop\nauipc a0, 1",
            (4, "neither 0 nor 1"),
        ),
    ];
    for ((from, to), text, (pc, what)) in cases {
        let circuit = changed(&[(from, to)]);
        let m = wrong(circuit, &program(&format!("{text}\n{nop}")));
        assert!(m.pc == pc && m.what.contains(what), "{from}: {m:?}");
        // A good circuit has no trouble with it.
        right(verilog(VERILOG), &program(&format!("{text}\n{nop}")));
    }
}

#[test]
fn a_pipeline_that_goes_wrong_or_stops_is_found() {
    let p = program("li a0, 1\nli a1, 2\nj on\nli a0, 3\non: li a2, 4\n");
    // Without clearing the instruction after a jump.
    let mut text = VERILOG.replace("\r\n", "\n");
    text = text.replace(
        ".A(PC), .I(I));",
        ".A(PC), .I(IN)); wire [31:0] IN;
         reg_bit ir[31:0](.D(IN), .EN(1'b1), .RST(RST), .CLK(CLK), .Q(I));",
    );
    let m = wrong(verilog(&text), &p);
    assert!(m.what.contains("(a0)") || m.what.contains("(a2)"), "{m:?}");
    // One whose program counter stands still.
    let stuck = text.replace(".D(NEXT), .EN(1'b1)", ".D(NEXT), .EN(1'b0)");
    let m = wrong(verilog(&stuck), &program("nop\nli a0, 1\n"));
    assert!(m.what.contains("waiting"), "{m:?}");
}

#[test]
fn what_is_missing_is_said() {
    let p = example("sum");
    let error = |changes: &[(&str, &str)]| Cpu::new(changed(changes), &p).unwrap_err();
    let e = error(&[("input RST", "input RESET"), (".RST(RST)", ".RST(RESET)")]);
    assert!(e.contains("an input called RST"), "{e}");
    let e = error(&[("  instruction_memory imem(.A(PC), .I(I));", "")]);
    assert!(e.contains("no instruction memory"), "{e}");
    let e = error(&[(
        "  instruction_memory imem",
        "  instruction_memory two(.A(PC), .I()); instruction_memory imem",
    )]);
    assert!(e.contains("only one") && e.contains("two and imem"), "{e}");
    let e = error(&[(".F(F3), .WE(STORE)", ".F(F3)")]);
    assert!(e.contains("Nothing is on WE of dmem"), "{e}");
    let e = error(&[(".WE(WE)", ".WE(1'b0)")]);
    assert!(e.contains("nothing was written to a register"), "{e}");
    let e = error(&[(".RST(RST)", ".RST(1'b0)")]);
    assert!(e.contains("After a reset"), "{e}");
}

#[test]
fn programs_that_do_not_work_are_not_the_circuits_fault() {
    let p = program("li a0, 1\nlw a0, 0(a0)\n");
    let mut cpu = Cpu::new(verilog(VERILOG), &p).unwrap();
    assert!(matches!(cpu.run(100), Some(Outcome::Fault(_))));
    // One that never ends can be stopped at any time.
    let p = program("a: addi a0, a0, 1\nj a\n");
    let mut cpu = Cpu::new(verilog(VERILOG), &p).unwrap();
    assert_eq!(cpu.run(20), None);
    assert_eq!((cpu.cycles(), cpu.reference().register(10)), (20, 10));
    // And an empty one has nothing to do.
    let mut cpu = Cpu::new(verilog(VERILOG), &program("")).unwrap();
    assert_eq!(cpu.step(), None);
}
