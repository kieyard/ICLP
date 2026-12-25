// SPDX-License-Identifier: GPL-2.0-or-later
//! One version of a design can take the place of another, as one step.

use iclp_db::{Document, Library};
use iclp_geom::{Point, Transform};
use iclp_io::native;
use std::path::Path;

fn example(name: &str) -> Library {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    native::load(&folder.join(name)).unwrap().library
}

/// Everything in the cells of a design, whatever order it is in.
fn contents(lib: &Library) -> Vec<String> {
    let text = native::to_string(lib);
    let cells = text.lines().filter(|l| l.starts_with("            "));
    let mut lines: Vec<String> = cells.map(str::to_owned).collect();
    lines.sort();
    lines
}

fn adopt(doc: &mut Document, to: &Library) {
    let mut ed = doc.edit("Script");
    ed.adopt(to).unwrap();
    ed.commit();
}

#[test]
fn any_design_can_become_any_other() {
    let names = ["adder8", "and2", "full_adder", "inverter", "nand2", "xor2"];
    let all = names.map(|n| example(&format!("{n}.iclp")));
    for from in &all {
        for to in &all {
            let mut doc = Document::new(from.clone());
            adopt(&mut doc, to);
            assert_eq!(contents(doc.library()), contents(to));
            let mut again = doc.edit("again");
            again.adopt(to).unwrap();
            assert!(again.is_unchanged());
            drop(again);
            doc.undo();
            assert_eq!(contents(doc.library()), contents(from));
        }
    }
}

#[test]
fn what_stays_the_same_keeps_its_id() {
    let mut doc = Document::new(example("and2.iclp"));
    let other = native::from_str(&native::to_string(doc.library())).unwrap();
    let mut other = Document::new(other.library);
    let top = other.library().top_cells()[0];
    let nand = other.library().find_cell("nand2").unwrap();
    let mut ed = other.edit("draw");
    ed.rename_cell(nand, "gate").unwrap();
    let (moved, _, _) = ed.library().cell(top).unwrap().shapes().next().unwrap();
    let by = Transform::new(Default::default(), Point::new(100, 0));
    ed.transform_shape(top, moved, &by).unwrap();
    ed.commit();

    let before = doc.library().clone();
    adopt(&mut doc, other.library());
    let (old, new) = (before.find_cell("nand2"), doc.library().find_cell("gate"));
    assert!(old.is_some() && old == new, "it has a new name");
    let top = before.top_cells()[0];
    let (was, now) = (before.cell(top).unwrap(), doc.library().cell(top).unwrap());
    let kept = was.shapes().filter(|(id, ..)| now.shape(*id).is_some());
    assert_eq!(kept.count(), was.shape_count() - 1);
    assert_eq!(now.instances().count(), was.instances().count());
    assert!(was.instances().all(|(id, i)| now.instance(id) == Some(i)));
}

#[test]
fn cells_can_change_places() {
    // In one version a is inside b, and in the other b is inside a.
    let make = |outer: &str, inner: &str| {
        let mut doc = Document::new(Library::new("test", 1000));
        let mut ed = doc.edit("draw");
        let ids = [outer, inner].map(|n| ed.create_cell(n).unwrap());
        let placed = iclp_db::Instance::new(ids[1], Transform::IDENTITY);
        ed.add_instance(ids[0], placed).unwrap();
        ed.commit();
        doc
    };
    let mut doc = make("a", "b");
    let to = make("b", "a");
    adopt(&mut doc, to.library());
    assert_eq!(contents(doc.library()), contents(to.library()));
}
