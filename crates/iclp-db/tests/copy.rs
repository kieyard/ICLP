// SPDX-License-Identifier: GPL-2.0-or-later
//! Copying cells between designs.

use iclp_db::{
    CellId, Document, EditError, Instance, Label, Library, Schematic, SchematicPart, Shape, Symbol,
};
use iclp_geom::{Point, Rect, Transform};

/// `gate` holds two of `switch`, `width` wide, and a label. `extra` is a layer
/// that shifts the numbers of the others.
fn design(width: i64, extra: Option<&str>) -> (Document, CellId) {
    let mut doc = Document::new(Library::new("d", 1000).with_technology("iclp-edu"));
    if let Some(l) = extra {
        doc.layer(l);
    }
    let (poly, metal) = (doc.layer("poly"), doc.layer("metal1"));
    let mut ed = doc.edit("Make");
    let gate = ed.create_cell("gate").unwrap();
    let switch = ed.create_cell("switch").unwrap();
    ed.add_shape(switch, poly, Shape::Rect(Rect::new(0, 0, width, 100)))
        .unwrap();
    for x in [0, 1000] {
        let there = Instance::new(switch, Transform::translate(x, 0));
        ed.add_instance(gate, there).unwrap();
    }
    let name = Label {
        layer: metal,
        text: "A".into(),
        at: Point::new(5, 5),
        pin: true,
    };
    ed.add_label(gate, name).unwrap();
    ed.commit();
    (doc, gate)
}

fn names(lib: &Library) -> Vec<&str> {
    let mut names: Vec<&str> = lib.cells().map(|(_, c)| c.name()).collect();
    names.sort_unstable();
    names
}

#[test]
fn cells_are_the_same_whatever_their_layers_are_numbered() {
    let (a, ga) = design(200, None);
    let (b, gb) = design(200, Some("metal2"));
    let (c, gc) = design(300, None);
    assert!(a.library().same_cell(ga, b.library(), gb));
    assert!(
        !a.library().same_cell(ga, c.library(), gc),
        "a placed cell differs"
    );
}

#[test]
fn a_cell_is_copied_once_and_a_different_one_gets_a_number() {
    let (from, gate) = design(200, Some("metal2"));
    let (mut to, old) = design(300, None);
    let before = to.library().clone();

    let mut ed = to.edit("Import");
    let copy = ed.import(from.library(), gate).unwrap();
    assert_eq!(ed.import(from.library(), gate), Ok(copy), "nothing new");
    ed.commit();
    assert_eq!(
        names(to.library()),
        ["gate", "gate_2", "switch", "switch_2"]
    );
    assert!(to.library().same_cell(copy, from.library(), gate));
    assert!(to.library().same_cell(old, &before, old), "left alone");

    to.undo();
    assert_eq!(names(to.library()), ["gate", "switch"]);
}

#[test]
fn a_cell_can_become_a_design_of_its_own() {
    let (from, gate) = design(200, None);
    let lib = from.library().extract(gate, "my_gate").unwrap();
    assert_eq!(names(&lib), ["my_gate", "switch"]);
    assert_eq!(lib.technology(), Some("iclp-edu"));
    let top = lib.top_cells();
    assert_eq!(top.len(), 1);
    assert!(lib.same_cell(top[0], from.library(), gate));
    // A cell can't have the name of one inside it.
    assert_eq!(
        from.library().extract(gate, "switch").unwrap_err(),
        EditError::DuplicateCellName("switch".into())
    );
}

#[test]
fn a_schematic_goes_along_with_its_cell() {
    let (mut from, gate) = design(200, None);
    let (mut to, old) = design(200, None);
    let drawn = Schematic {
        parts: vec![SchematicPart {
            symbol: Symbol::Pin("A".into()),
            place: Transform::translate(1, 2),
        }],
        wires: Vec::new(),
    };
    let mut ed = from.edit("Draw");
    ed.set_schematic(gate, Some(drawn.clone())).unwrap();
    ed.commit();
    assert!(!to.library().same_cell(old, from.library(), gate));

    let mut ed = to.edit("Keep");
    let copy = ed.import(from.library(), gate).unwrap();
    ed.commit();
    assert_ne!(copy, old, "it isn't the same cell");
    assert_eq!(to.library().cell(copy).unwrap().schematic(), Some(&drawn));
    let mut ed = to.edit("Update");
    ed.replace_contents(old, from.library(), gate).unwrap();
    ed.commit();
    assert_eq!(to.library().cell(old).unwrap().schematic(), Some(&drawn));

    let mut ed = to.edit("Clear");
    ed.clear_cell(old).unwrap();
    ed.commit();
    assert_eq!(to.library().cell(old).unwrap().schematic(), None);
    to.undo();
    assert_eq!(to.library().cell(old).unwrap().schematic(), Some(&drawn));
}

#[test]
fn replacing_what_is_in_a_cell_keeps_it_where_it_is() {
    let (from, gate) = design(200, None);
    let (mut to, old) = design(300, None);
    let mut ed = to.edit("Update");
    ed.replace_contents(old, from.library(), gate).unwrap();
    ed.commit();
    assert!(to.library().same_cell(old, from.library(), gate));
    assert_eq!(to.library().cell(old).unwrap().name(), "gate");
}
