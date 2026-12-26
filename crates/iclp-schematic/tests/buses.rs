// SPDX-License-Identifier: GPL-2.0-or-later
//! Lines that stand for several wires, and symbols that stand for several cells.

use iclp_db::{CellId, Document, Library, Schematic, SchematicPart, Segment, Symbol};
use iclp_extract::Netlist;
use iclp_geom::{Point, Transform};
use iclp_schematic::{Wiring, circuit, outdated, pins, starting_layout, symbol_of};
use iclp_tech::Technology;

fn tech() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn pin(name: &str) -> Symbol {
    Symbol::Pin(name.into())
}

fn name(name: &str) -> Symbol {
    Symbol::Name(name.into())
}

/// A design with the inverter of the examples in it, and that cell.
fn inverter() -> (Document, CellId) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/inverter.iclp");
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let mut doc = Document::new(Library::new("test", 1000));
    let mut ed = doc.edit("import");
    let cell = ed.import(&lib, lib.top_cells()[0]).unwrap();
    ed.commit();
    (doc, cell)
}

fn copies(symbol: Symbol, n: u32) -> Symbol {
    match symbol {
        Symbol::Cell {
            cell, left, right, ..
        } => Symbol::Cell {
            cell,
            left,
            right,
            copies: n,
        },
        other => other,
    }
}

/// A row of symbols, with a line from each to the next: the last pin of one to
/// the first of the other.
fn row(symbols: Vec<Symbol>) -> Schematic {
    let mut s = Schematic::default();
    for (i, symbol) in symbols.into_iter().enumerate() {
        let part = SchematicPart {
            symbol,
            place: Transform::translate(20 * i as i64, 0),
        };
        if let Some(last) = s.parts.last() {
            let (from, to) = (*pins(last).last().unwrap(), pins(&part)[0]);
            s.wires.push(Segment::new(from, to).unwrap());
        }
        s.parts.push(part);
    }
    s
}

fn texts(s: &Schematic) -> Vec<String> {
    let problems = Wiring::new(s, &tech()).problems;
    problems.into_iter().map(|p| p.text).collect()
}

fn netlist(doc: &mut Document, s: Schematic) -> Result<Netlist, String> {
    let mut ed = doc.edit("draw");
    let lib = ed.library();
    let top = match lib.find_cell("top") {
        Some(c) => c,
        None => ed.create_cell("top").unwrap(),
    };
    ed.set_schematic(top, Some(s)).unwrap();
    ed.commit();
    circuit(doc.library(), top, &tech()).map(|d| d.netlist)
}

/// The transistors by what they join. A wire without a name is called after the
/// gate that drives it.
fn joins(list: &Netlist) -> Vec<[String; 3]> {
    let called = |n: usize| match list.pins.contains(&n) {
        true => list.nets[n].clone(),
        false => {
            let drives = list.parts.iter().find(|p| p.ends.contains(&n)).unwrap();
            format!("not {}", list.nets[drives.gate])
        }
    };
    let parts = list.parts.iter();
    let mut out: Vec<[String; 3]> = parts
        .map(|p| [called(p.gate), called(p.ends[0]), called(p.ends[1])])
        .collect();
    out.sort();
    out
}

#[test]
fn one_symbol_and_one_line_stand_for_eight() {
    let (mut doc, inv) = inverter();
    let symbol = symbol_of(doc.library(), inv, &tech()).unwrap();
    let many = |n| copies(symbol.clone(), n);
    // The line between the two rows of inverters has no name.
    let s = row(vec![pin("A[7:0]"), many(8), many(8), pin("Y[7:0]")]);
    let w = Wiring::new(&s, &tech());
    assert_eq!(w.problems, []);
    assert_eq!(w.nets.len(), 24);
    assert_eq!(w.title(&w.wires[0]), "A[7:0]");
    assert_eq!(w.title(&w.wires[1]), "n1[7:0]");
    let lowest = |i: usize| w.nets[w.wires[i][0]].name.as_str();
    assert_eq!([lowest(0), lowest(1), lowest(2)], ["A0", "n1[0]", "Y0"]);

    // It is the same as drawing every one of them.
    let mut each = Schematic::default();
    for i in 0..8 {
        let (a, y) = (pin(&format!("A{i}")), pin(&format!("Y{i}")));
        let one = row(vec![a, many(1), many(1), y]);
        let up = Point::new(0, 10 * i);
        each.parts
            .extend(one.parts.into_iter().map(|p| SchematicPart {
                place: Transform::translate(p.place.offset.x, up.y),
                ..p
            }));
        let wires = one.wires.iter().map(|w| w.ends().map(|p| p + up));
        each.wires
            .extend(wires.filter_map(|[a, b]| Segment::new(a, b)));
    }
    let (short, long) = (
        netlist(&mut doc, s.clone()).unwrap(),
        netlist(&mut doc, each).unwrap(),
    );
    assert_eq!((short.parts.len(), short.pins.len()), (32, 18));
    assert_eq!(joins(&short), joins(&long));
    assert!(short.parts.iter().any(|p| p.name.starts_with("X1[7].")));

    let pieces = starting_layout(&s, doc.library(), &tech()).unwrap();
    assert_eq!(pieces.len(), 16);
}

#[test]
fn copies_share_a_single_wire() {
    let (mut doc, inv) = inverter();
    let symbol = symbol_of(doc.library(), inv, &tech()).unwrap();
    let s = row(vec![pin("A"), copies(symbol.clone(), 4), pin("Y[3:0]")]);
    assert_eq!(texts(&s), [""; 0]);
    let list = netlist(&mut doc, s).unwrap();
    let a = list.nets.iter().position(|n| n == "A").unwrap();
    assert!(list.parts.iter().all(|p| p.gate == a));

    // One without a name, from a single cell to four.
    let s = row(vec![
        pin("A"),
        symbol.clone(),
        copies(symbol, 4),
        pin("Y[3:0]"),
    ]);
    let w = Wiring::new(&s, &tech());
    assert_eq!((w.problems.len(), w.wires[1].len()), (0, 1));
}

#[test]
fn single_wires_and_parts_of_a_bus_are_joined_by_name() {
    let (mut doc, inv) = inverter();
    let symbol = symbol_of(doc.library(), inv, &tech()).unwrap();
    // Y is A moved up by one bit, and a 0 comes in.
    let mut s = row(vec![
        name("A[2:0],GND"),
        copies(symbol.clone(), 4),
        pin("Y[3:0]"),
    ]);
    let more = row(vec![
        pin("A[3:0]"),
        copies(symbol.clone(), 4),
        pin("Z[3:0]"),
    ]);
    let last = row(vec![name("A[3]"), symbol, pin("TOP")]);
    for (i, r) in [more, last].into_iter().enumerate() {
        let up = Point::new(0, 10 * (i as i64 + 1));
        s.parts.extend(r.parts.into_iter().map(|p| SchematicPart {
            place: Transform::translate(p.place.offset.x, up.y),
            ..p
        }));
        let wires = r.wires.iter().map(|w| w.ends().map(|p| p + up));
        s.wires
            .extend(wires.filter_map(|[a, b]| Segment::new(a, b)));
    }
    assert_eq!(texts(&s), [""; 0]);
    let list = netlist(&mut doc, s).unwrap();
    let gate_of = |out: &str| {
        let n = list.nets.iter().position(|n| n == out).unwrap();
        let part = list.parts.iter().find(|p| p.ends.contains(&n)).unwrap();
        list.nets[part.gate].as_str()
    };
    let gates = ["Y0", "Y1", "Y3", "Z0", "TOP"].map(gate_of);
    assert_eq!(gates, ["GND", "A0", "A2", "A0", "A3"]);
}

#[test]
fn lines_with_the_wrong_number_of_wires_are_told() {
    let (mut doc, inv) = inverter();
    let symbol = symbol_of(doc.library(), inv, &tech()).unwrap();
    let s = row(vec![
        pin("A[7:0]"),
        copies(symbol.clone(), 4),
        pin("Y[3:0]"),
    ]);
    assert_eq!(
        texts(&s),
        ["Pin A of X1 takes 1 wire, or 4 for all copies, but the line on it has 8."]
    );
    assert!(netlist(&mut doc, s).unwrap_err().contains("has 8 wires"));
    let s = row(vec![pin("A[3:0]"), symbol, pin("Y")]);
    assert_eq!(
        texts(&s),
        ["Pin A of X1 takes 1 wire, but the line on it has 4."]
    );
    let s = row(vec![pin("A[3:0]"), pin("B[7:0]")]);
    assert_eq!(
        texts(&s)[0],
        "B[7:0] is 8 wires, but it is on a line for 4 wires."
    );
    // Two names of the same size are told once, not four times.
    let s = row(vec![pin("A[3:0]"), pin("B[3:0]")]);
    assert_eq!(texts(&s), ["A[3:0] and B[3:0] are on the same wire."]);
}

#[test]
fn numbered_pins_become_one_on_a_symbol() {
    let (mut doc, inv) = inverter();
    let symbol = symbol_of(doc.library(), inv, &tech()).unwrap();
    let s = row(vec![
        pin("A[7:0]"),
        copies(symbol.clone(), 8),
        pin("Y[7:0]"),
    ]);
    netlist(&mut doc, s.clone()).unwrap();
    let top = doc.library().find_cell("top").unwrap();
    let eight = symbol_of(doc.library(), top, &tech()).unwrap();
    let Symbol::Cell { left, right, .. } = &eight else {
        panic!("not a cell");
    };
    assert_eq!(
        (&left[..], &right[..]),
        (&["A[7:0]".into()][..], &["Y[7:0]".into()][..])
    );
    assert!(!outdated(doc.library(), &eight, &tech()));

    // Two of them take sixteen wires, the lower half each first.
    let mut ed = doc.edit("more");
    let more = ed.create_cell("more").unwrap();
    let s = row(vec![
        pin("A[15:0]"),
        copies(eight.clone(), 2),
        pin("Y[15:0]"),
    ]);
    ed.set_schematic(more, Some(s)).unwrap();
    ed.commit();
    let list = circuit(doc.library(), more, &tech()).unwrap().netlist;
    assert_eq!(list.parts.len(), 32);
    let of = |x: &str, gate: &str| {
        let mut parts = list.parts.iter().filter(|p| p.name.starts_with(x));
        parts.any(|p| list.nets[p.gate] == gate)
    };
    assert!(of("X1[0].", "A7") && of("X1[1].", "A8") && !of("X1[0].", "A8"));

    // Only two or three wires stay as they are.
    let s = row(vec![pin("A[2:0]"), copies(symbol, 3), pin("Y[2:0]")]);
    netlist(&mut doc, s).unwrap();
    let three = symbol_of(doc.library(), top, &tech()).unwrap();
    assert_eq!(
        pins(&SchematicPart {
            symbol: three,
            place: Transform::IDENTITY
        })
        .len(),
        6
    );
    assert!(outdated(doc.library(), &eight, &tech()));
}
