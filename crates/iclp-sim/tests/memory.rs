// SPDX-License-Identifier: GPL-2.0-or-later
//! Latches, flip-flops and what is made of them.

mod common;

use common::{named, tech};
use iclp_extract::Circuit;
use iclp_sim::{Bus, Formula, Level, Memory, Next, Pins, Simulator, TruthTable, When};

const GND: usize = 0;
const VDD: usize = 1;

/// Puts a circuit together, gate by gate.
#[derive(Default)]
struct Kit {
    fets: Vec<(char, usize, usize, usize)>,
    names: Vec<Option<String>>,
}

impl Kit {
    fn new() -> Kit {
        Kit {
            names: vec![None, None],
            ..Kit::default()
        }
    }

    fn wire(&mut self) -> usize {
        self.names.push(None);
        self.names.len() - 1
    }

    fn pin(&mut self, name: impl Into<String>) -> usize {
        self.names.push(Some(name.into()));
        self.names.len() - 1
    }

    fn not_to(&mut self, a: usize, y: usize) {
        self.fets.extend([('n', a, GND, y), ('p', a, VDD, y)]);
    }

    fn not(&mut self, a: usize) -> usize {
        let y = self.wire();
        self.not_to(a, y);
        y
    }

    fn nand_to(&mut self, a: usize, b: usize, y: usize) {
        let mid = self.wire();
        self.fets.extend([('n', a, GND, mid), ('n', b, mid, y)]);
        self.fets.extend([('p', a, VDD, y), ('p', b, VDD, y)]);
    }

    fn nand(&mut self, a: usize, b: usize) -> usize {
        let y = self.wire();
        self.nand_to(a, b, y);
        y
    }

    fn and(&mut self, a: usize, b: usize) -> usize {
        let y = self.nand(a, b);
        self.not(y)
    }

    fn xor(&mut self, a: usize, b: usize) -> usize {
        let c = self.nand(a, b);
        let (d, e) = (self.nand(a, c), self.nand(b, c));
        self.nand(d, e)
    }

    /// Joins two wires while `on` is 1. `off` is the opposite.
    fn pass(&mut self, a: usize, b: usize, on: usize, off: usize) {
        self.fets.extend([('n', on, a, b), ('p', off, a, b)]);
    }

    /// A latch of transmission gates, open while `on` is 1. Its output is the
    /// other way round.
    fn latch(&mut self, d: usize, on: usize, off: usize) -> usize {
        let (inside, back) = (self.wire(), self.wire());
        self.pass(d, inside, on, off);
        let y = self.not(inside);
        self.not_to(y, back);
        self.pass(back, inside, off, on);
        y
    }

    /// A flip-flop of two such latches, as in a real cell library.
    fn flip_flop(&mut self, d: usize, clock: usize, q: usize) {
        let off = self.not(clock);
        let on = self.not(off);
        let first = self.latch(d, off, on);
        let last = self.latch(first, on, off);
        // Each latch turns it round, so what comes out is D again.
        let back = self.not(last);
        self.not_to(back, q);
    }

    /// The same, of NAND gates alone.
    fn flip_flop_of_nands(&mut self, d: usize, clock: usize, q: usize) {
        let off = self.not(clock);
        let first = self.wire();
        for (d, open, q) in [(d, off, first), (first, clock, q)] {
            let set = self.nand(d, open);
            let reset = self.nand(set, open);
            let other = self.wire();
            self.nand_to(set, other, q);
            self.nand_to(reset, q, other);
        }
    }

    fn circuit(&self) -> Circuit {
        named(self.names.len(), &self.fets, &|i| self.names[i].clone())
    }
}

fn memory(wire: &str, bits: Option<usize>, when: When, next: &str) -> Memory {
    Memory {
        wire: wire.into(),
        bits,
        when,
        next: Next::Formula(Formula::parse(next).unwrap()),
    }
}

fn rises() -> When {
    When::Rises("CLK".into())
}

fn test(kit: &Kit, memory: &Memory) -> Result<(), String> {
    let c = kit.circuit();
    let start = Simulator::new(&c, &tech());
    memory.test(&start, &Pins::new(&c, &start), c.transistors.len())
}

#[test]
fn latches_hold() {
    let mut k = Kit::new();
    let (s, r) = (k.pin("SN"), k.pin("RN"));
    let (q, other) = (k.pin("Q"), k.wire());
    k.nand_to(s, other, q);
    k.nand_to(r, q, other);
    let open = When::While(Formula::parse("(not SN) or (not RN)").unwrap());
    test(&k, &memory("Q", None, open, "not SN")).unwrap();
    // Letting go of both at once never settles.
    let c = k.circuit();
    let mut sim = Simulator::new(&c, &tech());
    for level in [false, true] {
        sim.set(s, Some(level));
        sim.set(r, Some(level));
        sim.settle();
        let want = if level { Level::Unknown } else { Level::One };
        assert_eq!(sim.level(q), want);
    }

    let mut k = Kit::new();
    let (d, en) = (k.pin("D"), k.pin("EN"));
    let off = k.not(en);
    let y = k.latch(d, en, off);
    let q = k.pin("Q");
    k.not_to(y, q);
    let open = || When::While(Formula::parse("EN").unwrap());
    test(&k, &memory("Q", None, open(), "D")).unwrap();
    let why = test(&k, &memory("Q", None, open(), "not D")).unwrap_err();
    assert!(
        why.starts_with("With D = ") && why.contains("Q should be"),
        "{why}"
    );
    // It isn't a flip-flop.
    let clocked = memory("Q", None, When::Rises("EN".into()), "D");
    let why = test(&k, &clocked).unwrap_err();
    assert!(why.contains("while the clock was 1"), "{why}");
}

#[test]
fn flip_flops_pass_a_bit_along() {
    // Of both kinds, in any order.
    let kinds = [[false; 4], [true; 4], [true, false, false, true]];
    let [_, _, k] = kinds.map(|of_nands| {
        let mut k = Kit::new();
        let (d, clock) = (k.pin("D"), k.pin("CLK"));
        let mut last = d;
        for (i, nands) in of_nands.into_iter().enumerate() {
            let q = k.pin(format!("Q{i}"));
            match nands {
                true => k.flip_flop_of_nands(last, clock, q),
                false => k.flip_flop(last, clock, q),
            }
            last = q;
        }
        test(&k, &memory("Q0", None, rises(), "D")).unwrap();
        for i in 1..4 {
            let before = format!("Q{}", i - 1);
            test(&k, &memory(&format!("Q{i}"), None, rises(), &before)).unwrap();
        }
        k
    });
    let why = test(&k, &memory("Q3", None, rises(), "Q1")).unwrap_err();
    assert!(why.contains("fter the clock rises, Q3 should be"), "{why}");
    let why = test(&k, &memory("Q3", None, rises(), "EN")).unwrap_err();
    assert_eq!(why, "There is no pin called EN yet.");
}

/// A counter, with a reset or without.
fn counter(bits: usize, by: u64, with_reset: bool) -> Kit {
    let mut k = Kit::new();
    let (clock, reset) = (k.pin("CLK"), k.pin("RST"));
    let go = k.not(reset);
    let pins: Vec<usize> = (0..bits).map(|i| k.pin(format!("PC{i}"))).collect();
    let mut carry = GND;
    for (i, q) in pins.into_iter().enumerate() {
        let one = if by >> i & 1 == 1 { VDD } else { GND };
        let half = k.xor(q, one);
        let sum = k.xor(half, carry);
        let (a, b) = (k.nand(q, one), k.nand(half, carry));
        carry = k.nand(a, b);
        let next = if with_reset { k.and(sum, go) } else { sum };
        k.flip_flop(next, clock, q);
    }
    k
}

#[test]
fn a_program_counter_counts() {
    let counts = |by| Memory {
        wire: "PC".into(),
        bits: Some(12),
        when: rises(),
        next: Next::Count {
            by,
            reset: "RST".into(),
        },
    };
    let k = counter(12, 4, true);
    test(&k, &counts(4)).unwrap();
    assert!(test(&k, &counts(1)).is_err());
    // Without a reset nobody knows where it starts.
    let why = test(&counter(12, 4, false), &counts(4)).unwrap_err();
    assert!(why.contains("should be 0, but it is X"), "{why}");

    let c = k.circuit();
    let mut sim = Simulator::new(&c, &tech());
    let pins = Pins::new(&c, &sim);
    assert_eq!(pins.inputs[pins.clock().unwrap()].name, "CLK");
    let buses = Bus::all(&pins.outputs);
    assert_eq!((buses.len(), buses[0].pins.len()), (1, 12));
    let mut seen = Vec::new();
    for time in 0..5 {
        sim.set(3, Some(time == 0));
        for level in [false, true] {
            sim.set(2, Some(level));
            sim.settle();
        }
        let number = buses[0].number(|p| sim.pin_level(&pins.outputs[p]).bit());
        seen.push(buses[0].text(number.unwrap()));
    }
    assert_eq!(seen, ["0x000", "0x004", "0x008", "0x00C", "0x010"]);
}

#[test]
fn a_register_with_an_enable() {
    let mut k = Kit::new();
    let (clock, en) = (k.pin("CLK"), k.pin("EN"));
    let off = k.not(en);
    for i in 0..4 {
        let (d, q) = (k.pin(format!("D{i}")), k.pin(format!("Q{i}")));
        let next = k.wire();
        k.pass(d, next, en, off);
        k.pass(q, next, off, en);
        k.flip_flop(next, clock, q);
    }
    let keeps = memory("Q", Some(4), rises(), "(EN and D) or ((not EN) and Q)");
    test(&k, &keeps).unwrap();
    assert!(test(&k, &memory("Q", Some(4), rises(), "D")).is_err());
}

#[test]
fn a_wire_that_is_let_go_floats() {
    // A latch that relies on charge alone. That holds for a moment only.
    let mut k = Kit::new();
    let (d, en, q) = (k.pin("D"), k.pin("EN"), k.pin("Q"));
    let (off, inside) = (k.not(en), k.wire());
    k.pass(d, inside, en, off);
    k.not_to(inside, q);
    let c = k.circuit();
    let mut sim = Simulator::new(&c, &tech());
    sim.set(d, Some(true));
    for (level, want) in [
        (true, (Level::One, Level::Zero)),
        (false, (Level::Floating, Level::Unknown)),
    ] {
        sim.set(en, Some(level));
        sim.settle();
        assert_eq!((sim.level(inside), sim.level(q)), want);
    }
}
#[test]
fn a_multiplexer_knows_its_inputs() {
    let mut k = Kit::new();
    let pins: Vec<usize> = ["A", "B", "C", "S0", "S1"].map(|n| k.pin(n)).into();
    let (middle, y) = (k.wire(), k.pin("Y"));
    let (off0, off1) = (k.not(pins[3]), k.not(pins[4]));
    k.pass(pins[0], middle, off0, pins[3]);
    k.pass(pins[1], middle, pins[3], off0);
    k.pass(middle, y, off1, pins[4]);
    k.pass(pins[2], y, pins[4], off1);
    let table = TruthTable::new(&k.circuit(), &tech()).unwrap();
    let names = |all: &[iclp_sim::Pin]| all.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&table.pins.inputs), ["A", "B", "C", "S0", "S1"]);
    assert_eq!(names(&table.pins.outputs), ["Y"]);
    let is = "(S1 and C) or ((not S1) and ((S0 and B) or ((not S0) and A)))";
    let want = table.expected(&Formula::parse(is).unwrap()).unwrap();
    let got = table.rows.iter().map(|r| r.outputs[0].bit().unwrap());
    assert!(got.eq(want));

    // What comes out of a gate through a switch is an output.
    let mut k = Kit::new();
    let (a, en, y) = (k.pin("A"), k.pin("EN"), k.pin("Y"));
    let (off, b) = (k.not(en), k.not(a));
    k.pass(b, y, en, off);
    let c = k.circuit();
    let pins = Pins::new(&c, &Simulator::new(&c, &tech()));
    assert_eq!(names(&pins.outputs), ["Y"]);
}
