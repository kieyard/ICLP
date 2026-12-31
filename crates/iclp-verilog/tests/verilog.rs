// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{CellId, Library};
use iclp_extract::Netlist;
use iclp_sim::{Bus, Level};
use iclp_tech::Technology;
use iclp_verilog::{Direction, Flat, Gate, Kind, Model, netlist, read, simulate, wanted, write};
use proptest::prelude::*;
use std::path::Path;

fn edu() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn example(name: &str) -> (Library, CellId) {
    let path = format!("../../examples/{name}.iclp");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    let lib = iclp_io::native::load(&path).unwrap().library;
    let top = lib.top_cells()[0];
    (lib, top)
}

fn flat(text: &str) -> Flat {
    read(text).unwrap().flatten(None).unwrap()
}

/// The output of a circuit of gates, with its inputs as one number. The first
/// pin has the lowest bit, in both.
fn run(c: &Flat, inputs: u64) -> u64 {
    let mut level = vec![false; c.nets.len()];
    c.high.iter().for_each(|h| level[*h] = true);
    let pins = |d| c.pins.iter().filter(move |p| p.2 == d);
    for (i, (_, net, _)) in pins(Direction::Input).enumerate() {
        level[*net] = inputs >> i & 1 == 1;
    }
    loop {
        let before = level.clone();
        for p in &c.parts {
            let Kind::Gate(gate) = p.kind else {
                panic!("{p:?}")
            };
            let on: Vec<bool> = p.joins[1..].iter().map(|w| level[*w]).collect();
            let (all, any) = (on.iter().all(|b| *b), on.contains(&true));
            let odd = on.iter().filter(|b| **b).count() % 2 == 1;
            level[p.joins[0]] = match gate {
                Gate::And => all,
                Gate::Nand => !all,
                Gate::Or => any,
                Gate::Nor => !any,
                Gate::Xor => odd,
                Gate::Xnor => !odd,
                Gate::Buf => on[0],
                Gate::Not => !on[0],
                Gate::Mux => on[if on[0] { 1 } else { 2 }],
                g => panic!("{g:?}"),
            };
        }
        if level == before {
            break;
        }
    }
    let out = pins(Direction::Output).enumerate();
    out.map(|(i, (_, net, _))| u64::from(level[*net]) << i)
        .sum()
}

/// Icarus Verilog gets the same number for the same file.
#[test]
fn values_mean_what_verilog_says() {
    let c = flat(include_str!("files/values.v"));
    let mut sum = 0;
    for i in 0..512 {
        let out = run(&c, i);
        let w = |n: u64| out >> (7 * n) & 0x7f;
        let all = (w(0) * 3 + w(1) * 5 + w(2) * 7) + (w(3) * 11 + w(4) * 13 + w(5) * 17);
        sum = (sum * 31 + all) % 1_000_003;
    }
    assert_eq!(sum, 141_809);
    // Seven bits come from four, more than once.
    assert!(c.notes[0].contains("assigned to 7 wires"), "{:?}", c.notes);
}

#[test]
fn what_yosys_writes_can_be_read() {
    let c = flat(include_str!("files/from_yosys.v"));
    assert_eq!(c.notes, [""; 0]);
    for i in 0..512u64 {
        let (a, b, s) = (i & 15, i >> 4 & 15, i >> 8 == 1);
        let sum = if s { a.wrapping_sub(b) } else { a + b } & 31;
        let signed = |n: u64| (n as i64 ^ 8) - 8;
        let less = u64::from(signed(a) < signed(b));
        assert_eq!(run(&c, i), sum | less << 5, "{a} {b} {s}");
    }
}

/// Sets a number and says when nothing changes any more.
fn set(m: &mut Model, name: &str, number: u64) {
    for bus in Bus::with_bits(&m.pins.inputs, 1..=64) {
        if bus.name == name {
            for (bit, pin) in bus.pins.iter().enumerate() {
                let level = number >> bit & 1 == 1;
                m.sim.set(m.pins.inputs[*pin].nets[0], Some(level));
            }
            return;
        }
    }
    let pin = m.pins.inputs.iter().find(|p| p.name == name).unwrap();
    m.sim.set(pin.nets[0], Some(number == 1));
}

/// A number, or a single wire.
fn get(m: &Model, name: &str) -> Option<u64> {
    let bit = |p: usize| m.sim.level(m.pins.outputs[p].nets[0]).unwrap().bit();
    let buses = Bus::with_bits(&m.pins.outputs, 1..=64);
    match buses.iter().find(|b| b.name == name) {
        Some(bus) => bus.number(bit),
        None => bit(m.pins.outputs.iter().position(|p| p.name == name).unwrap()).map(u64::from),
    }
}

fn model(text: &str) -> Model {
    simulate(text, None, &edu(), &|_| None).unwrap()
}

/// As in `values_mean_what_verilog_says`.
#[test]
fn gates_are_simulated() {
    let mut m = model(include_str!("files/values.v"));
    let mut sum = 0;
    for i in 0..512 {
        set(&mut m, "a", i & 15);
        set(&mut m, "b", i >> 4 & 15);
        set(&mut m, "s", i >> 8);
        assert!(m.sim.settle());
        // Pin 3 of w1 is w13.
        let w = |n: u64| -> u64 {
            let bit = |b: u64| {
                let name = format!("w{n}{b}");
                let pin = m.pins.outputs.iter().find(|p| p.name == name).unwrap();
                u64::from(m.sim.level(pin.nets[0]) == Some(Level::One)) << b
            };
            (0..7).map(bit).sum()
        };
        let all = (w(0) * 3 + w(1) * 5 + w(2) * 7) + (w(3) * 11 + w(4) * 13 + w(5) * 17);
        sum = (sum * 31 + all) % 1_000_003;
    }
    assert_eq!(sum, 141_809);
}

/// The carry goes through every bit, and each takes as long as the file says.
#[test]
fn delays_add_up() {
    let mut m = model(ADDER);
    for name in ["A", "B", "CIN"] {
        set(&mut m, name, 0);
    }
    assert!(m.sim.settle());
    set(&mut m, "A", 255);
    assert!(m.sim.settle());
    let start = m.sim.now();
    set(&mut m, "CIN", 1);
    assert!(m.sim.settle());
    assert_eq!((get(&m, "S"), get(&m, "COUT")), (Some(0), Some(1)));
    // Seven carries of 20 ps, and an xor that falls in 40 ps.
    let took = (m.sim.last_change() - start) * 1e12;
    assert!((took - 180.0).abs() < 1e-3, "{took}");
}

/// Transistors, gates and cells of the design in one file.
#[test]
fn transistors_and_cells_are_simulated() {
    let text = "`timescale 1ns/1ns
        module latch(input D, input EN, output Q, output [1:0] K);
        wire off, x, qn;
        not (off, EN);
        nmos #2 (x, D, EN);
        pmos #2 (x, D, off);
        tranif1 (x, Q, off);
        tranif0 (x, Q, EN);
        INVERTER a(.A(x), .Y(qn)), b(.A(qn), .Y(Q));
        bufif1 (K[0], D, EN);
        bufif1 (K[0], 1'b0, off);
        endmodule";
    let mut m = model(text);
    let mut step = |d, en| {
        let start = m.sim.now();
        set(&mut m, "D", d);
        set(&mut m, "EN", en);
        assert!(m.sim.settle());
        let k = m.pins.outputs.iter().find(|p| p.name == "K1").unwrap();
        assert_eq!(m.sim.level(k.nets[0]), Some(Level::Floating));
        let took = ((m.sim.last_change() - start) * 1e9).round();
        (get(&m, "Q"), get(&m, "K0"), took)
    };
    assert_eq!(step(1, 0).0, None);
    assert_eq!(step(1, 1), (Some(1), Some(1), 2.0));
    assert_eq!(step(1, 0), (Some(1), Some(0), 0.0));
    assert_eq!(step(0, 0), (Some(1), Some(0), 0.0));
    assert_eq!(step(0, 1), (Some(0), Some(0), 2.0));
    let wrong = text.replace("b(.A(qn)", "b(.B(qn)");
    let e = simulate(&wrong, None, &edu(), &|_| None).unwrap_err();
    assert!(e.contains("line 9: INVERTER has no pin B"), "{e}");
}

const ADDER: &str = "
`timescale 1ps/1ps
module half_adder(input a, b, output s, c);
    xor #(30, 40) x(s, a, b);
    and #20 (c, a, b);
endmodule

/* The older way
   to list the pins. */
module full_adder(a, b, cin, s, cout);
    input a, b, cin;
    output s, cout;
    wire half, c1, c2; // inside
    half_adder h1(a, b, half, c1), h2(.b(cin), .a(half), .s(s), .c(c2));
    or (cout, c1, c2);
endmodule

module adder(input [7:0] A, B, input CIN, output [7:0] S, output COUT);
    wire [6:0] c;
    full_adder bits [7:0] (A, B, {c, CIN}, S, {COUT, c});
endmodule
";

#[test]
fn modules_are_opened() {
    let c = flat(ADDER);
    assert_eq!((c.name.as_str(), c.parts.len()), ("adder", 40));
    let names: Vec<&str> = c.pins.iter().map(|p| p.0.as_str()).collect();
    assert_eq!((names[0], names[15], names[16]), ("A0", "B7", "CIN"));
    // The top bit is the last one of the list, as it is written first.
    let last = c.parts.iter().find(|p| p.name == "bits[7].h1.x").unwrap();
    assert_eq!(c.nets[last.joins[1]], "A7");
    let delay = last.delay.unwrap().map(|d| (d * 1e12).round());
    assert_eq!((delay, last.line), ([30.0, 40.0, 30.0], 4));
    // The names from further out win.
    assert!(c.nets.contains(&"c6".to_owned()));
    for (a, b, cin) in [(0, 0, 0), (255, 1, 0), (170, 85, 1), (200, 100, 1)] {
        assert_eq!(run(&c, a | b << 8 | cin << 16), a + b + cin);
    }
}

#[test]
fn a_layout_is_compared_with_gates() {
    let (lib, top) = example("adder2");
    let tech = edu();
    let mine = iclp_schematic::laid_out(&lib, top, &tech);
    let text = "
        module full_adder(input A, B, CIN, output S, COUT);
          wire h, g, p;
          xor (h, A, B), (S, h, CIN);
          nand (g, A, B), (p, h, CIN), (COUT, g, p);
        endmodule
        module adder2(input A0, A1, B0, B1, CIN, output S0, S1, COUT);
          full_adder low(A0, B0, CIN, S0, c), high(A1, B1, c, S1, COUT);
        endmodule";
    let right = wanted(text, "adder2", &lib, &tech).unwrap();
    assert!(right.notes[0].contains("c wasn't declared"));
    let result = iclp_extract::compare(&mine, &right, &tech);
    assert_eq!(result.differences, []);
    // Two wires the wrong way round.
    let wrong = text.replace("c, S1, COUT", "c, COUT, S1");
    let wrong = wanted(&wrong, "adder2", &lib, &tech).unwrap();
    let result = iclp_extract::compare(&mine, &wrong, &tech);
    assert!(!result.differences.is_empty());
}

#[test]
fn cells_that_are_not_in_the_file_come_from_the_design() {
    let (lib, top) = example("nand2");
    let tech = edu();
    let read = |text: &str| wanted(text, "x", &lib, &tech);
    let two = "module x(input [1:0] A, output Y);
        wire n;
        NAND2 G1(.A(A[1]), .B(A[0]), .Y(n));
        inverter G2(.A(n), .Y(Y));
        endmodule";
    let n = read(two).unwrap();
    assert_eq!((n.parts.len(), n.parts[0].line), (6, 3));
    assert!(n.pins.iter().any(|p| n.nets[*p] == "A1"));
    let supplies = n.nets.iter().filter(|n| *n == "VDD" || *n == "GND");
    assert_eq!(supplies.count(), 2);
    for (text, about) in [
        (two.replace(".B(", ".C("), "line 3: NAND2 has no pin C"),
        (
            two.replace("inverter G2", "invertor G2"),
            "line 4: invertor: there is no module",
        ),
        (
            two.replace(".A(n)", "n").replace(".Y(Y)", "Y"),
            "need their names",
        ),
        (
            "module x(input a, b, c, output y); and #1 (y, a, b, c); endmodule".into(),
            "no transistors for and with 3 inputs",
        ),
    ] {
        let e = read(&text).unwrap_err();
        assert!(e.contains(about), "{e}");
    }
    assert_eq!(lib.cell(top).unwrap().name(), "nand2");
}

#[test]
fn constants_are_the_supplies() {
    let text = "module x(input A, output Y, Z);
        supply1 power;
        tranif0 (* W=\"0.8\" *) P(Y, power, A);
        endmodule";
    // Notes come before what they are about.
    assert!(read(text).is_err());
    let text = "module x(input A, output Y, Z);
        supply1 power;
        (* W=\"0.8\", L = 0.2 *) tranif0 P(Y, power, A);
        nmos N(Y, 1'b0, A);
        pmos (Z, 1'b1, 1'b0);
        endmodule";
    let n = netlist(text, None, &edu(), &|_| None).unwrap();
    let mut names = n.nets.clone();
    names.sort();
    assert_eq!(names, ["A", "GND", "VDD", "Y", "Z"]);
    let p = &n.parts[0];
    assert_eq!((p.width, p.length), (Some(800.0), Some(200.0)));
    assert_eq!(n.nets[p.ends[1]], "VDD");
    assert_eq!(n.nets[n.parts[2].gate], "GND");
    assert_eq!(n.bodies.len(), 2);
}

#[test]
fn examples_are_the_same_when_read_back() {
    let tech = edu();
    for name in ["inverter", "xor2", "full_adder", "counter4", "adder8"] {
        let (lib, top) = example(name);
        let text = write(&lib, top, &tech).unwrap();
        assert!(!text.contains("wire A"), "{text}");
        let read = netlist(&text, None, &tech, &|_| None).unwrap();
        let mine = iclp_schematic::laid_out(&lib, top, &tech);
        let result = iclp_extract::compare(&mine, &read, &tech);
        assert_eq!(result.differences, [], "{name}");
        let pins = |n: &Netlist| {
            let mut out: Vec<String> = n.pins.iter().map(|p| n.nets[*p].clone()).collect();
            out.sort();
            out
        };
        assert_eq!(
            pins(&read),
            pins(&Netlist::from_circuit(&mine, name, &tech))
        );
    }
    let (lib, top) = example("adder8");
    let text = write(&lib, top, &tech).unwrap();
    assert!(text.contains("input [7:0] A,"), "{text}");
    assert!(text.contains("output [7:0] S"), "{text}");
}

#[test]
fn memories_are_only_modelled() {
    let tech = edu();
    let (lib, _) = example("riscv32");
    let top = lib.find_cell("riscv32").unwrap();
    let text = write(&lib, top, &tech).unwrap();
    let port = "module instruction_memory(\n    input [31:0] A,\n    output [31:0] I\n);";
    assert!(text.contains(port), "{text}");
    let read = netlist(&text, None, &tech, &|_| None).unwrap();
    let drawn = iclp_schematic::circuit(&lib, top, &tech).unwrap().netlist;
    assert_eq!(read.parts.len(), drawn.parts.len());
    let kinds = |n: &Netlist| {
        let mut out: Vec<_> = n.blocks.iter().map(|b| format!("{:?}", b.kind)).collect();
        out.sort();
        out
    };
    assert_eq!(kinds(&read), ["Data", "Program", "Registers"]);
    assert_eq!(kinds(&read), kinds(&drawn));
    assert_eq!(read.notes.len(), 2, "{:?}", read.notes);
}

/// The source is the end nearer to the supply. Whether that works is checked
/// with `check_verilog_with_icarus.py`.
#[test]
fn transistors_say_which_way_they_work() {
    let (lib, top) = example("nand2");
    let text = write(&lib, top, &edu()).unwrap();
    for line in [
        "pmos M1(Y, VDD, A);",
        "nmos M3(Y, n1, A);",
        "nmos M4(n1, GND, B);",
    ] {
        assert!(text.contains(line), "{text}");
    }
    assert!(!text.contains("tranif"), "{text}");
}

#[test]
fn mistakes_are_explained() {
    for (inside, about) in [
        (
            "always @(a) y = a;",
            "line 2: always describes what a circuit does",
        ),
        ("reg q;", "reg describes"),
        ("parameter N = 8;", "parameter can't be read"),
        ("assign y = a + b;", "+ says what to work out"),
        (
            "assign y = a\n;assign y = (b;",
            "line 3: there should be a )",
        ),
        (
            "wire z\nand (y, a, b);",
            "line 2: there should be a ; before and",
        ),
        ("assign ~y = a;", "should be here"),
        ("assign {y, 1'b0} = a;", "only wires can be on the left"),
        ("assign y = v[4];", "v only goes from 3 to 0"),
        ("assign y = v[0:1];", "v goes the other way round"),
        ("assign y = a[0];", "a is a single wire"),
        (
            "m2 x(.p(v));",
            "p of m2 takes 1 wire, but 4 wires are there",
        ),
        ("m2 x(.q(a));", "m2 has no pin q"),
        ("m2 x(a, b);", "m2 has 1 pins, but 2 are there"),
        ("m2 x [2:0] (v);", "takes 1 wire, or 3 for all copies"),
        ("m2 #(3) x(a);", "settings with #"),
        ("and g(y);", "and can't have 1 pins"),
        ("and g(.a(y));", "the pins of and have no names"),
        ("wire a;\nwire z, z;", "line 3: z is there twice"),
        ("t x(a, b, v, y);", "every module is inside another"),
        ("assign y = 9'q3;", "'q3 isn't a number"),
        ("assign y = \"a;", "this text has no end"),
        ("/* wire", "this comment has no end"),
        ("`include \"x.v\"", "other files aren't read"),
        ("supply0 g; assign g = 1'b1;", "always 1 is joined"),
        ("assign y = {99999{v}};", "too many wires"),
        ("m3 x(a);", "m3 isn't in the file"),
    ] {
        let text = format!(
            "module t(input a, b, input [3:0] v, output y);\n{inside}\nendmodule\n\
             module m2(input p); endmodule"
        );
        let result = read(&text).and_then(|s| s.flatten(Some("t")));
        let result = match inside.starts_with("t x") {
            true => read(&text.replace("module m2(input p); endmodule", ""))
                .and_then(|s| s.flatten(None)),
            false => result,
        };
        let e = result.expect_err(inside);
        assert!(e.contains(about), "{inside}: {e}");
    }
    let own = read("module t; t x(); endmodule").unwrap();
    assert!(
        own.flatten(Some("t"))
            .unwrap_err()
            .contains("inside itself")
    );
    let e = read("module a; endmodule module b; endmodule").unwrap();
    assert!(e.flatten(None).unwrap_err().contains("a, b"));
    let e = read("`default_nettype none\nmodule a; not (x, y); endmodule").unwrap();
    assert!(e.flatten(None).unwrap_err().contains("no wire called x"));
    assert!(read("").unwrap_err().contains("no module"));
}

proptest! {
    /// Whatever is in a file, reading it never goes wrong.
    #[test]
    fn nothing_makes_the_reader_panic(
        words in proptest::collection::vec(prop::sample::select(vec![
            "module", "endmodule", "input", "output", "wire", "assign", "a", "b", "t", "m",
            "[", "]", "3", "0", ":", "(", ")", "{", "}", ",", ";", "=", "~", "&", "^", "?",
            "4'bx1", "8'hF", "1'b", ".", "#", "nand", "tranif1", "supply0", "(*", "*)", "\\x ",
            "`timescale 1ns/1ps\n", "always", "//", "\n", "\"", "==", "µ",
        ]), 0..60),
        inside in any::<bool>(),
    ) {
        let mut text = words.join(" ");
        if inside {
            text = format!("module t(input a, b, output [3:0] m);\n{text}\nendmodule");
        }
        if let Ok(source) = read(&text) {
            let _ = source.flatten(None);
            let _ = netlist(&text, None, &edu(), &|_| None);
            if let Ok(mut model) = simulate(&text, None, &edu(), &|_| None) {
                for pin in &model.pins.inputs {
                    model.sim.set(pin.nets[0], Some(true));
                }
                model.sim.settle();
            }
        }
    }
}
