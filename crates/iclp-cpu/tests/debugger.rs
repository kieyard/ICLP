// SPDX-License-Identifier: GPL-2.0-or-later
//! Goes through programs forwards and backwards.

use iclp_cpu::{Circuit, Cpu, Cycle, Debugger, Outcome};
use iclp_riscv::{Program, assemble};
use iclp_sim::Level;

fn processor(text: &str) -> Circuit {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let model = iclp_verilog::simulate(text, None, &tech, &|_| None).unwrap();
    Circuit {
        sim: model.sim,
        pins: model.pins,
        parts: model.blocks,
    }
}

fn example() -> String {
    include_str!("../../../examples/verilog/riscv32.v").replace("\r\n", "\n")
}

fn start(circuit: Circuit, program: &Program) -> Debugger {
    Debugger::new(Cpu::new(circuit, program).unwrap())
}

/// Everything there is to see in a cycle.
#[derive(Debug, PartialEq)]
struct Seen {
    present: Option<Cycle>,
    last: Option<Cycle>,
    registers: Vec<Option<u32>>,
    stack: Option<u8>,
    levels: Vec<Option<Level>>,
    changed: usize,
    outcome: Option<Outcome>,
}

fn look(d: &Debugger) -> Seen {
    let (cpu, wires) = (d.cpu(), d.cpu().circuit().wires());
    Seen {
        present: cpu.present(),
        last: d.last().cloned(),
        registers: (0..32).map(|r| cpu.register(r)).collect(),
        stack: cpu.read(0xFFFC),
        levels: (0..wires).map(|w| cpu.circuit().level(w)).collect(),
        changed: (0..wires).filter(|w| d.has_changed(*w)).count(),
        outcome: d.outcome().cloned(),
    }
}

const LOOP: &str = "li a0, 0\nli a1, 60\nl: add a0, a0, a1\nsw a0, -4(sp)\n\
                    addi a1, a1, -1\nbnez a1, l\n";

#[test]
fn a_cycle_is_shown_before_it_ends() {
    let p = assemble("li a0, 5\nadd a1, a0, a0\nsw a1, -4(sp)\n").unwrap();
    let mut d = start(processor(&example()), &p);
    let now = d.cpu().present().unwrap();
    assert_eq!(
        (now.number, now.pc, now.register),
        (1, Some(0), Some((10, 5)))
    );
    // It isn't written yet.
    assert_ne!(d.cpu().register(10), Some(5));
    assert_eq!(d.cpu().register(20), None, "nothing is known about it");
    assert!(!d.step_back() && d.last().is_none());
    assert!(d.step());
    assert_eq!(d.last(), Some(&now));
    assert_eq!(d.cpu().register(10), Some(5));
    assert_eq!(d.cpu().present().unwrap().register, Some((11, 10)));
    assert!(d.step());
    let now = d.cpu().present().unwrap();
    assert_eq!(now.stored, Some((0xFFFC, 4, 10)));
    assert_eq!(d.cpu().read(0xFFFC), Some(0));
    assert!(d.step());
    assert_eq!(d.cpu().read(0xFFFC), Some(10));
    assert!(matches!(d.outcome(), Some(Outcome::Done(_))));
    assert!(d.cpu().present().is_none() && !d.step());
    d.restart();
    assert_eq!((d.cpu().cycles(), d.cpu().read(0xFFFC)), (0, Some(0)));
}

#[test]
fn the_way_back_is_the_same() {
    let p = assemble(LOOP).unwrap();
    let mut d = start(processor(&example()), &p);
    let mut all = vec![look(&d)];
    while d.step() {
        all.push(look(&d));
    }
    assert_eq!(all.len(), 2 + 4 * 60 + 1);
    // Something changes in every cycle, but never everything.
    let wires = d.cpu().circuit().wires();
    let few = |s: &Seen| s.changed > 0 && s.changed < wires / 2;
    assert!(all[0].changed == 0 && all[1..].iter().all(few));
    for (i, was) in all.iter().enumerate().rev().skip(1) {
        assert!(d.step_back());
        assert!(look(&d) == *was, "cycle {i}");
    }
    assert!(!d.step_back());
    // And forwards again.
    for was in &all[1..] {
        assert!(d.step() && look(&d) == *was);
    }
}

#[test]
fn a_mistake_can_be_looked_at() {
    let text = example();
    let broken = text.replace("AUIPC ? PC", "AUIPC ? 32'd0");
    assert_ne!(text, broken);
    let p = assemble("li a0, 5\nauipc a1, 1\nli a2, 6\n").unwrap();
    let mut d = start(processor(&broken), &p);
    while d.step() {}
    let Some(Outcome::Wrong(m)) = d.outcome().cloned() else {
        panic!("{:?}", d.outcome());
    };
    // The wires are still those of the cycle that went wrong.
    let now = d.cpu().present().unwrap();
    assert_eq!((now.number, now.pc), (m.cycle, Some(m.pc)));
    assert_eq!(now.register, Some((11, 0x1000)));
    // What led to it is still there, and it wasn't written.
    assert!(look(&d).changed > 0);
    assert_eq!(d.last().unwrap().register, Some((10, 5)));
    assert_eq!(d.cpu().register(11), None);
    let was = look(&d);
    assert!(d.step_back());
    assert_eq!((d.outcome(), d.cpu().present().unwrap().number), (None, 1));
    assert!(!d.step_back());
    assert!(d.step() && d.outcome().is_none() && d.step());
    assert!(look(&d) == was);
    assert!(matches!(d.outcome(), Some(Outcome::Wrong(n)) if *n == m));
}
