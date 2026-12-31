// SPDX-License-Identifier: GPL-2.0-or-later
//! The two memories of a processor, which are cells with nothing inside.

use iclp_db::{Document, Library, Schematic, SchematicPart, Symbol};
use iclp_extract::CpuPartKind;
use iclp_geom::{Orientation, Point, Transform};
use iclp_schematic::{circuit, memories, outdated, pins, starting_layout, symbol_of};

fn part(symbol: Symbol, x: i64) -> SchematicPart {
    SchematicPart {
        symbol,
        place: Transform::new(Orientation::R0, Point::new(x, 0)),
    }
}

/// Both memories, with a name on every pin, and an inverter from I0 to A0.
fn design(tech: &iclp_tech::Technology) -> (Library, iclp_db::CellId) {
    let like = Library::new("top", tech.dbu_per_micron).with_technology(&tech.name);
    let (lib, cells) = memories(&like).unwrap();
    let mut s = Schematic::default();
    for (i, cell) in cells.into_iter().enumerate() {
        let symbol = symbol_of(&lib, cell, tech).unwrap();
        assert!(!outdated(&lib, &symbol, tech));
        let Symbol::Cell { left, right, .. } = &symbol else {
            panic!("{symbol:?}");
        };
        let shown = [left.join(" "), right.join(" ")];
        let wanted = [
            ["A[31:0]", "I[31:0]"],
            ["A[31:0] CLK D[31:0] F0 F1 F2 WE", "Q[31:0]"],
        ];
        assert_eq!(shown, wanted[i]);
        let names: Vec<String> = left.iter().chain(right).cloned().collect();
        let p = part(symbol, 100 * i as i64);
        for (name, at) in names.into_iter().zip(pins(&p)) {
            let place = Transform::new(Orientation::R0, at);
            let symbol = Symbol::Name(name);
            s.parts.push(SchematicPart { symbol, place });
        }
        s.parts.push(p);
    }
    for (x, device, supply) in [(300, 0, "GND"), (400, 1, "VDD")] {
        let device = &tech.devices[device];
        let p = part(
            Symbol::Transistor {
                device: device.name.clone(),
                width: 1000,
                length: 500,
            },
            x,
        );
        let ends = ["I0", "A0", supply].into_iter().zip(pins(&p));
        for (name, at) in ends {
            let place = Transform::new(Orientation::R0, at);
            let symbol = Symbol::Name(name.into());
            s.parts.push(SchematicPart { symbol, place });
        }
        s.parts.push(p);
    }
    let mut doc = Document::new(lib);
    let mut edit = doc.edit("Top");
    let top = edit.create_cell("top").unwrap();
    edit.set_schematic(top, Some(s)).unwrap();
    edit.commit();
    (doc.into_library(), top)
}

#[test]
fn memories_are_carried_along_in_a_circuit() {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let (lib, top) = design(&tech);
    let n = circuit(&lib, top, &tech).unwrap().netlist;
    assert_eq!(n.parts.len(), 2);
    let kinds: Vec<_> = n.blocks.iter().map(|b| (b.kind, b.name.as_str())).collect();
    assert_eq!(
        kinds,
        [(CpuPartKind::Program, "X1"), (CpuPartKind::Data, "X2")]
    );
    // They hang on the same wires as the rest.
    let (program, data) = (&n.blocks[0], &n.blocks[1]);
    assert_eq!(program.pin("A0"), data.pin("A0"));
    assert_eq!(program.pin("I0"), Some(n.parts[0].gate));
    assert_eq!(n.nets[data.pin("WE").unwrap()], "WE");
    assert_eq!(data.bus("Q", 32).unwrap().len(), 32);
    assert_eq!(n.notes.len(), 2);
    let inputs = n.inputs(&tech);
    assert!(inputs[program.pin("I0").unwrap()] && !inputs[program.pin("A0").unwrap()]);
}

#[test]
fn memories_are_not_in_a_layout() {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let (lib, top) = design(&tech);
    let s = lib.cell(top).unwrap().schematic().unwrap();
    assert_eq!(starting_layout(s, &lib, &tech).unwrap().len(), 2);
}
