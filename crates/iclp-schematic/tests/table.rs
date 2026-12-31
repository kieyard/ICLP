// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{CellId, Document, Library};
use iclp_schematic::TableRow;
use iclp_schematic::{Logic, Table, circuit, gate_cells, simple_gates};
use proptest::prelude::*;

/// Checks the gates against every row of the table.
fn right(table: &Table) -> Logic {
    let logic = Logic::new(table).unwrap_or_else(|e| panic!("{e}\n{table}"));
    for inputs in 0..1_usize << table.inputs.len() {
        for (o, got) in logic.outputs(inputs).into_iter().enumerate() {
            let want = table.wanted(o, inputs);
            assert!(
                want.is_none_or(|w| w == got),
                "{} for {inputs:b}\n{table}{logic:?}",
                table.outputs[o]
            );
        }
    }
    logic
}

fn table(text: &str) -> Table {
    let t = Table::parse(text).unwrap();
    assert_eq!(Table::parse(&t.to_string()).unwrap(), t);
    t
}

#[test]
fn small_tables_need_few_gates() {
    for (text, count) in [
        ("A B | Y\n11 | 1\nothers: 0", [0, 1, 0]),
        ("A B | Y\n00 | 0\nothers: 1", [0, 0, 1]),
        ("A B | Y\n01 | 1\n10 | 1\nothers: 0", [2, 2, 1]),
        // With what doesn't matter, A alone is enough.
        ("A B | Y\n01 | 0\n10 | 1\nothers: -", [0, 0, 1]),
        ("A | Y\n0 | 1\n1 | 0", [1, 0, 0]),
        // The same for both outputs, which still need a gate each.
        ("A B | Y Z\n11 | 11\nothers: 0", [0, 1, 1]),
        ("A B | Y\nothers: 1", [1, 0, 1]),
        ("A B | Y\nothers: 0", [1, 1, 0]),
        ("A B | Y\nothers: -", [1, 1, 0]),
        // The carry of an adder.
        ("A B C | Y\n11- | 1\n1-1 | 1\n-11 | 1\nothers: 0", [0, 3, 2]),
    ] {
        assert_eq!(right(&table(text)).count(), count, "{text}");
    }
}

#[test]
fn mistakes_in_a_table_are_explained() {
    for (text, message) in [
        ("A B", "then | and the outputs"),
        ("A B | Y\n1 | 1", "one level for each name"),
        ("A B | Y\n12 | 1", "should be 0, 1 or -"),
        ("A B | Y\n11", "there is no |"),
    ] {
        let e = Table::parse(text).unwrap_err();
        assert!(e.contains(message), "{text}: {e}");
    }
    for (text, message) in [
        ("| Y", "at least one input"),
        ("A a | Y", "two wires called a"),
        ("A VDD | Y", "is a supply"),
        ("A[3:0] | Y", "can't be the name"),
        ("A B C D E F G H I J K L M | Y", "up to 12 inputs"),
        (
            "A B | Y Z\none: 1- | 10\n-1 | 11",
            "one and row 2 can have the same inputs, but they don't agree about Z",
        ),
    ] {
        let e = Logic::new(&table(text)).unwrap_err();
        assert!(e.contains(message), "{text}: {e}");
    }
}

/// Draws the gates in a design, with cells for them if there are none.
fn drawn(logic: &Logic, name: &str) -> (Library, CellId, iclp_tech::Technology) {
    let tech = iclp_tech::bundled(name).unwrap();
    let lib = Library::new("t", tech.dbu_per_micron).with_technology(name);
    assert_eq!(simple_gates(&lib, &tech), [None; 3]);
    let (from, cells) = gate_cells(&lib, &tech).unwrap();
    assert_eq!(simple_gates(&from, &tech), cells.map(Some));
    let mut doc = Document::new(lib);
    let mut edit = doc.edit("Draw");
    let cells = cells.map(|c| edit.import(&from, c).unwrap());
    edit.commit();
    let s = logic.draw(doc.library(), cells, &tech).unwrap();
    let mut edit = doc.edit("Draw");
    let cell = edit.create_cell("logic").unwrap();
    edit.set_schematic(cell, Some(s)).unwrap();
    edit.commit();
    (doc.into_library(), cell, tech)
}

#[test]
fn the_drawing_is_the_circuit() {
    let xor = right(&table("A B | Y\n01 | 1\n10 | 1\nothers: 0"));
    for name in ["iclp-edu", "sky130", "gf180mcu"] {
        let (lib, cell, tech) = drawn(&xor, name);
        let n = circuit(&lib, cell, &tech).unwrap().netlist;
        assert_eq!(n.parts.len(), 2 * 2 + 2 * 6 + 6);
        let mut pins: Vec<&str> = n.pins.iter().map(|p| n.nets[*p].as_str()).collect();
        pins.sort_unstable();
        assert_eq!(pins, ["A", "B", "GND", "VDD", "Y"]);
        assert!(n.nets.iter().all(|n| !n.is_empty()));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn gates_do_what_the_table_says(
        inputs in 1_usize..7,
        outputs in 1_usize..5,
        levels in prop::collection::vec(prop::collection::vec(0_u8..3, 5), 64),
        others in 0_u8..3,
    ) {
        let level = |l: u8| [Some(false), Some(true), None][usize::from(l)];
        let mut t = Table {
            inputs: (0..inputs).map(|i| format!("I{i}")).collect(),
            outputs: (0..outputs).map(|i| format!("O{i}")).collect(),
            rows: Vec::new(),
            others: level(others),
        };
        // Every other combination, so that some are left for `others`.
        for m in (0..1_usize << inputs).step_by(2) {
            t.rows.push(iclp_schematic::TableRow {
                name: String::new(),
                inputs: (0..inputs).map(|i| Some((m * 5) >> i & 1 == 1)).collect(),
                outputs: levels[m][..outputs].iter().map(|l| level(*l)).collect(),
            });
        }
        t.rows.dedup_by(|a, b| a.inputs == b.inputs);
        if t.problem().is_none() {
            right(&t);
        }
    }
}

/// As large as a table can be.
#[test]
fn a_large_table_is_right() {
    let mut n = 1_u32;
    let mut bits = |count: usize| -> Vec<Option<bool>> {
        let one = |_| {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
            Some(n >> 16 & 1 == 1)
        };
        (0..count).map(one).collect()
    };
    let names = |c: char, n: usize| (0..n).map(|i| format!("{c}{i}")).collect();
    let rows = (0..40).map(|_| TableRow {
        name: String::new(),
        inputs: bits(12),
        outputs: bits(32),
    });
    let mut t = Table {
        rows: rows.collect(),
        inputs: names('A', 12),
        outputs: names('Y', 32),
        others: Some(false),
    };
    t.rows.sort_by(|a, b| a.inputs.cmp(&b.inputs));
    t.rows.dedup_by(|a, b| a.inputs == b.inputs);
    let logic = Logic::new(&t).unwrap();
    for r in &t.rows {
        let on = |i: usize, l: &Option<bool>| usize::from(*l == Some(true)) << (11 - i);
        let at = r.inputs.iter().enumerate().map(|(i, l)| on(i, l)).sum();
        let want: Vec<bool> = r.outputs.iter().map(|l| *l == Some(true)).collect();
        assert_eq!(logic.outputs(at), want);
    }
}
