// SPDX-License-Identifier: GPL-2.0-or-later
//! Schematics with other cells in them.

use iclp_db::{CellId, Document, EditError, Library, Schematic, SchematicPart, Segment, Symbol};
use iclp_extract::compare;
use iclp_geom::{Orientation, Point, Transform};
use iclp_schematic::{Piece, Wiring, circuit, outdated, pins, starting_layout, symbol_of};
use iclp_tech::Technology;

fn tech() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn example(name: &str) -> Library {
    let path = format!("{}/../../examples/{name}.iclp", env!("CARGO_MANIFEST_DIR"));
    iclp_io::native::load(path.as_ref()).unwrap().library
}

fn part(symbol: Symbol, x: i64, y: i64) -> SchematicPart {
    SchematicPart {
        symbol,
        place: Transform::translate(x, y),
    }
}

/// An AND made of the NAND and the inverter of the examples. Names join all.
fn and2() -> (Document, CellId) {
    let tech = tech();
    let mut doc = Document::new(Library::new("and", 1000));
    let mut ed = doc.edit("draw");
    let mut s = Schematic::default();
    for (file, x) in [("nand2", 0), ("inverter", 20)] {
        let lib = example(file);
        let cell = ed.import(&lib, lib.top_cells()[0]).unwrap();
        let symbol = symbol_of(ed.library(), cell, &tech).unwrap();
        s.parts.push(part(symbol, x, 0));
    }
    let at: Vec<Vec<Point>> = s.parts.iter().map(pins).collect();
    let on = |name: Symbol, p: Point| part(name, p.x, p.y);
    s.parts.push(on(Symbol::Pin("A".into()), at[0][0]));
    s.parts.push(on(Symbol::Pin("B".into()), at[0][1]));
    s.parts.push(on(Symbol::Pin("Y".into()), at[1][1]));
    s.wires
        .push(Segment::new(at[0][2], Point::new(at[0][2].x + 1, at[0][2].y)).unwrap());
    let end = s.wires[0].ends()[1];
    s.parts.push(on(Symbol::Name("n".into()), end));
    s.parts.push(on(Symbol::Name("n".into()), at[1][0]));
    let top = ed.create_cell("and2").unwrap();
    ed.set_schematic(top, Some(s)).unwrap();
    ed.commit();
    (doc, top)
}

#[test]
fn a_symbol_has_inputs_on_the_left_and_no_supplies() {
    let lib = example("nand2");
    let cell = lib.top_cells()[0];
    let from_schematic = symbol_of(&lib, cell, &tech()).unwrap();
    let Symbol::Cell { left, right, .. } = &from_schematic else {
        panic!("not a cell");
    };
    assert_eq!(
        (left.join(" "), right.join(" ")),
        ("A B".into(), "Y".into())
    );
    // The layout says the same.
    let mut doc = Document::new(lib);
    let mut ed = doc.edit("no schematic");
    ed.set_schematic(cell, None).unwrap();
    ed.commit();
    let from_layout = symbol_of(doc.library(), cell, &tech()).unwrap();
    assert_eq!(from_layout, from_schematic);

    let adder = example("full_adder");
    let symbol = symbol_of(&adder, adder.find_cell("full_adder").unwrap(), &tech()).unwrap();
    let Symbol::Cell { left, right, .. } = symbol else {
        panic!("not a cell");
    };
    assert_eq!(left, ["A", "B", "CIN"]);
    assert_eq!(right, ["COUT", "S"]);
}

#[test]
fn a_circuit_goes_down_into_its_cells() {
    let (doc, top) = and2();
    let tech = tech();
    let w = Wiring::new(doc.library().cell(top).unwrap().schematic().unwrap(), &tech);
    assert_eq!(w.problems, []);
    assert_eq!(&w.names[..2], ["X1", "X2"]);
    let drawn = circuit(doc.library(), top, &tech).unwrap();
    assert_eq!(drawn.parts, [0, 0, 0, 0, 1, 1]);
    let own: Vec<&String> = w.nets.iter().map(|n| &n.name).collect();
    let first: Vec<&String> = drawn.netlist.nets.iter().take(own.len()).collect();
    assert_eq!(first, own);

    // The supplies are joined by name, and it works like an AND.
    let and = "
        .subckt and2 A B Y VDD GND
        M1 n A VDD VDD pmos
        M2 n B VDD VDD pmos
        M3 n A x GND nmos
        M4 x B GND GND nmos
        M5 Y n VDD VDD pmos
        M6 Y n GND GND nmos
        .ends";
    let wanted = iclp_extract::Netlist::from_spice(and, None, &tech).unwrap();
    let text = drawn.netlist.to_spice(&tech);
    let read = iclp_extract::Netlist::from_spice(&text, None, &tech).unwrap();
    assert_eq!(read.parts.len(), wanted.parts.len());
    assert_eq!(read.pins.len(), wanted.pins.len(), "{text}");
    for n in ["VDD", "GND"] {
        assert_eq!(read.nets.iter().filter(|x| *x == n).count(), 1, "{text}");
    }

    // The example's layout is the same circuit.
    let lib = example("and2");
    let layout = iclp_extract::circuit(&lib, lib.top_cells()[0], &tech);
    let c = compare(&layout, &drawn.netlist, &tech);
    let other = |d: &&iclp_extract::Difference| d.kind != iclp_extract::Kind::Size;
    let titles: Vec<&String> = c
        .differences
        .iter()
        .filter(other)
        .map(|d| &d.title)
        .collect();
    assert!(titles.is_empty(), "{titles:?}");

    // Cells without a schematic are taken from their layout.
    let mut doc = doc;
    let nand = doc.library().find_cell("nand2").unwrap();
    let mut ed = doc.edit("no schematic");
    ed.set_schematic(nand, None).unwrap();
    ed.commit();
    let again = circuit(doc.library(), top, &tech).unwrap();
    assert_eq!(again.parts, drawn.parts);
}

#[test]
fn a_symbol_whose_cell_has_other_pins_needs_an_update() {
    let (mut doc, top) = and2();
    let tech = tech();
    let nand = doc.library().find_cell("nand2").unwrap();
    let symbol = |doc: &Document| {
        let s = doc.library().cell(top).unwrap().schematic().unwrap();
        s.parts[0].symbol.clone()
    };
    assert!(!outdated(doc.library(), &symbol(&doc), &tech));
    let mut s = doc
        .library()
        .cell(nand)
        .unwrap()
        .schematic()
        .unwrap()
        .clone();
    for p in &mut s.parts {
        if p.symbol == Symbol::Pin("A".into()) {
            p.symbol = Symbol::Pin("C".into());
        }
    }
    let mut ed = doc.edit("rename");
    ed.set_schematic(nand, Some(s)).unwrap();
    ed.commit();
    assert!(outdated(doc.library(), &symbol(&doc), &tech));
    let e = circuit(doc.library(), top, &tech).unwrap_err();
    assert!(e.contains("X1 has a pin A, but nand2 doesn't"), "{e}");
}

#[test]
fn cells_in_a_schematic_are_kept_saved_copied_and_never_inside_themselves() {
    let (mut doc, top) = and2();
    let nand = doc.library().find_cell("nand2").unwrap();
    assert_eq!(doc.library().top_cells(), [top]);
    assert_eq!(doc.library().parents_of(nand), [top]);

    let text = iclp_io::native::to_string(doc.library());
    let read = iclp_io::native::from_str(&text).unwrap().library;
    assert_eq!(iclp_io::native::to_string(&read), text);

    let mut other = Document::new(Library::new("other", 1000));
    let mut ed = other.edit("copy");
    let copy = ed.import(&read, read.find_cell("and2").unwrap()).unwrap();
    assert_eq!(
        ed.import(doc.library(), top).unwrap(),
        copy,
        "it is the same"
    );
    ed.commit();
    assert_eq!(other.library().cells().count(), 3);
    let tech = tech();
    assert_eq!(
        circuit(other.library(), copy, &tech).unwrap(),
        circuit(doc.library(), top, &tech).unwrap()
    );

    let inside = doc.library().cell(top).unwrap().schematic().cloned();
    let mut ed = doc.edit("wrong");
    assert!(ed.delete_cell(nand).is_err());
    let e = ed.set_schematic(nand, inside).unwrap_err();
    assert!(matches!(e, EditError::RecursiveInstance { .. }), "{e}");
    // Nor by a layout inside a schematic.
    let there = iclp_db::Instance::new(top, Transform::new(Orientation::R0, Point::ORIGIN));
    assert!(ed.add_instance(nand, there).is_err());
}

/// Places the pieces and gives back the document with the layout in `cell`.
fn lay_out(doc: &mut Document, cell: CellId, tech: &Technology) {
    let s = doc
        .library()
        .cell(cell)
        .unwrap()
        .schematic()
        .unwrap()
        .clone();
    let pieces = starting_layout(&s, doc.library(), tech).unwrap();
    let mut ed = doc.edit("start");
    for (piece, at) in pieces {
        match piece {
            Piece::Cell(c) => {
                let there = Transform::new(Orientation::R0, at);
                ed.add_instance(cell, iclp_db::Instance::new(c, there))
                    .unwrap();
            }
            Piece::Transistor(p) => {
                for (layer, r) in p.draw(tech).unwrap() {
                    let layer = ed.layer(&layer);
                    let r = r.translated(at);
                    ed.add_shape(cell, layer, iclp_db::Shape::Rect(r)).unwrap();
                }
            }
        }
    }
    ed.commit();
}

#[test]
fn a_started_layout_has_every_part_and_breaks_no_rules() {
    for name in ["iclp-edu", "sky130"] {
        let tech = iclp_tech::bundled(name).unwrap();
        let mut s = Schematic::default();
        for (i, d) in tech.devices.iter().enumerate() {
            let (width, length) = iclp_gen::smallest(&tech, &d.name).unwrap();
            for k in 0..3 {
                let symbol = Symbol::Transistor {
                    device: d.name.clone(),
                    width: width * (k + 1),
                    length,
                };
                s.parts.push(part(symbol, 10 * k, 10 * i as i64));
            }
        }
        let mut doc = Document::new(Library::new("t", 1000));
        let mut ed = doc.edit("draw");
        let cell = ed.create_cell("top").unwrap();
        ed.set_schematic(cell, Some(s.clone())).unwrap();
        ed.commit();
        lay_out(&mut doc, cell, &tech);
        let found = iclp_extract::circuit(doc.library(), cell, &tech);
        assert_eq!(found.transistors.len(), s.parts.len(), "{name}");
        assert!(found.bad_gates.is_empty());
        let report = iclp_drc::check(doc.library(), cell, &tech).unwrap();
        // What the transistors need from outside, like taps, is for later.
        let bad: Vec<_> = report
            .violations
            .iter()
            .map(|v| iclp_drc::describe(v, &tech))
            .collect();
        assert!(bad.is_empty(), "{name}: {bad:?}");
    }

    let (mut doc, top) = and2();
    let tech = tech();
    lay_out(&mut doc, top, &tech);
    let drawn = circuit(doc.library(), top, &tech).unwrap().netlist;
    let found = iclp_extract::circuit(doc.library(), top, &tech);
    assert_eq!(found.transistors.len(), 6);
    // Nothing is joined up yet, so it can't be the same circuit.
    assert!(!compare(&found, &drawn, &tech).differences.is_empty());
}
