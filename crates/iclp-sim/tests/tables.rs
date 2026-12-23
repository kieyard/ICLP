// SPDX-License-Identifier: GPL-2.0-or-later
//! Truth tables, formulas and state-flow diagrams of the example cells.

use iclp_extract::{Circuit, circuit};
use iclp_sim::{Formula, Level, Simulator, TruthTable, explain, flow_diagram};
use iclp_tech::Technology;

fn tech() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn example(name: &str) -> Circuit {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/");
    let path = format!("{folder}{name}.iclp");
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    circuit(&lib, lib.top_cells()[0], &tech())
}

fn table(name: &str) -> TruthTable {
    TruthTable::new(&example(name), &tech()).unwrap()
}

/// Whether an output of a cell follows a formula in every row.
fn follows(table: &TruthTable, output: &str, formula: &str) -> bool {
    let mut outputs = table.pins.outputs.iter();
    let i = outputs.position(|p| p.name == output).unwrap();
    let want = table.expected(&Formula::parse(formula).unwrap()).unwrap();
    let mut rows = table.rows.iter().zip(want);
    rows.all(|(r, want)| r.outputs[i].bit() == Some(want))
}

#[test]
fn every_example_is_recognised() {
    for (cell, gate, formula) in [
        ("inverter", "NOT", "not A"),
        ("nand2", "NAND", "not (A and B)"),
        ("nor2", "NOR", "not (A or B)"),
        ("and2", "AND", "A and B"),
        ("or2", "OR", "a OR b"),
        ("xor2", "XOR", "(A and not B) or (B and not A)"),
    ] {
        let t = table(cell);
        assert_eq!(t.gate(0), Some(gate), "{cell}");
        assert!(follows(&t, "Y", formula), "{cell}");
        assert!(!follows(&t, "Y", &format!("not ({formula})")), "{cell}");
    }
    let t = table("full_adder");
    assert_eq!(t.header(), "A B CIN | COUT S");
    assert_eq!(t.line(6), "1 1 0   | 1    0");
    assert_eq!((t.gate(0), t.gate(1)), (Some("majority"), Some("XOR")));
    assert!(follows(&t, "S", "A xor B xor CIN"));
    assert!(follows(&t, "COUT", "(A and B) or (CIN and (A or B))"));
    assert_eq!(table("adder2").rows.len(), 32);
}

#[test]
fn a_cell_without_supplies_gives_no_levels() {
    let t = table("nmos");
    assert_eq!(t.gate(0), None);
    let mut levels = t.rows.iter().flat_map(|r| &r.outputs);
    assert!(levels.all(|l| *l == Level::Floating));
    let mut c = example("inverter");
    c.transistors.clear();
    assert!(
        TruthTable::new(&c, &tech())
            .unwrap_err()
            .contains("no inputs")
    );
}

#[test]
fn formulas_say_what_is_wrong_with_them() {
    let read = |t: &str| Formula::parse(t).map(|f| f.to_string());
    assert_eq!(read("NOT(a  and b) or 1").unwrap(), "not (a and b) or 1");
    for (text, why) in [
        ("", "stops too soon"),
        ("A and", "stops too soon"),
        ("A and B or C", "use brackets"),
        ("(A or B", "a ( without a )"),
        ("A or B)", "a ) without a ("),
        ("A B", "expected and, or or xor before \"B\""),
        ("and A", "expected a signal before \"and\""),
    ] {
        let e = read(text).unwrap_err();
        assert!(e.contains(why), "{text}: {e}");
    }
    let t = table("inverter");
    let unknown = t.expected(&Formula::parse("not C").unwrap());
    assert_eq!(unknown.unwrap_err(), "there is no input called C");
    assert!(Formula::parse_assignment("not A").is_err());
    assert!(Formula::parse_assignment("= A").is_err());
}

#[test]
fn an_explanation_says_what_keeps_the_other_level_away() {
    // A NAND's PMOS are side by side, so both have to be off, but one NMOS off
    // is enough.
    let c = example("nand2");
    let mut sim = Simulator::new(&c, &tech());
    let net = |name: &str| c.nets.iter().position(|n| n.names == [name]).unwrap();
    let y = net("Y");
    for (a, b, off) in [(true, true, 2), (true, false, 1), (false, true, 1)] {
        sim.set(net("A"), Some(a));
        sim.set(net("B"), Some(b));
        sim.settle();
        let one = sim.level(y) == Level::One;
        let blockers = sim.blockers(y, !one);
        assert_eq!(blockers.len(), off, "{a} {b}");
        let gate = if one { "NMOS" } else { "PMOS" };
        let last = explain(&sim, y, &c, &tech()).pop().unwrap();
        assert!(last.starts_with("Nothing joins it to a"), "{last}");
        for t in blockers {
            let t = &c.transistors[t];
            assert!(tech().devices[t.device].name.eq_ignore_ascii_case(gate));
        }
    }
}

#[test]
fn a_diagram_shows_everything_for_the_inputs_asked_for() {
    let c = example("xor2");
    let draw = |levels: &str, show| flow_diagram("xor2", &c, &tech(), levels, show);
    let svg = draw("a=1, B=0", None).unwrap();
    for part in [
        "xor2 with A = 1, B = 0",
        ">VDD = 1<",
        ">Y = 1<",
        ">ON<",
        "So Y is 1.",
    ] {
        assert!(svg.contains(part), "{part}");
    }
    assert_eq!(
        svg.matches(">ON<").count() + svg.matches(">OFF<").count(),
        10
    );
    assert!(draw("", None).unwrap().contains("A = 0, B = 0"));
    assert!(draw("", Some("GND")).unwrap().contains("GND is a supply"));
    assert!(draw("C=1", None).unwrap_err().contains("no input called C"));
    assert!(draw("A=2", None).unwrap_err().contains("0 or 1"));
    assert!(draw("A", None).is_err() && draw("", Some("Q")).is_err());
}
