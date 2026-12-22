// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]
use iclp_db::*;
use iclp_geom::{Orientation, Point, Rect, Transform};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape::Rect(Rect::new(x0, y0, x1, y1))
}

#[test]
fn layers_are_interned_by_name() {
    let mut lib = Library::new("l", 1000);
    let a = lib.layer("poly");
    let b = lib.layer("metal1");
    assert_ne!(a, b);
    assert_eq!(lib.layer("poly"), a);
    assert_eq!(lib.layer_name(b), Some("metal1"));
    assert_eq!(lib.find_layer("nope"), None);
}

#[test]
fn spatial_query_finds_only_nearby_shapes() {
    let mut doc = Document::new(Library::new("l", 1000));
    let m1 = doc.layer("metal1");
    let poly = doc.layer("poly");
    let mut ed = doc.edit("draw");
    let c = ed.create_cell("c").unwrap();
    let near = ed.add_shape(c, m1, rect(0, 0, 10, 10)).unwrap();
    ed.add_shape(c, m1, rect(1000, 1000, 1010, 1010)).unwrap();
    ed.add_shape(c, poly, rect(0, 0, 10, 10)).unwrap();
    ed.commit();

    let cell = doc.library().cell(c).unwrap();
    let found: Vec<ShapeId> = cell
        .shapes_touching(m1, Rect::new(5, 5, 20, 20))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(found, vec![near]);
    // Touching edges count as touching.
    assert_eq!(
        cell.shapes_touching(m1, Rect::new(10, 10, 12, 12)).count(),
        1
    );
    assert_eq!(cell.layers().count(), 2);
}

#[test]
fn replace_and_transform_shape_keep_id_and_update_index() {
    let mut doc = Document::new(Library::new("l", 1000));
    let m1 = doc.layer("metal1");
    let mut ed = doc.edit("draw");
    let c = ed.create_cell("c").unwrap();
    let s = ed.add_shape(c, m1, rect(0, 0, 10, 10)).unwrap();
    ed.transform_shape(c, s, &Transform::translate(500, 0))
        .unwrap();
    ed.commit();

    let cell = doc.library().cell(c).unwrap();
    assert_eq!(cell.shape(s).unwrap().1, &rect(500, 0, 510, 10));
    assert_eq!(cell.shapes_touching(m1, Rect::new(0, 0, 10, 10)).count(), 0);
    assert_eq!(
        cell.shapes_touching(m1, Rect::new(500, 0, 501, 1)).count(),
        1
    );

    doc.undo();
    let cell = doc.library().cell(c);
    assert!(
        cell.is_none(),
        "whole transaction undone, including the cell"
    );
}

/// Builds: `nand` (two shapes) ← placed twice in `adder` (once rotated) ← placed in `top`.
fn hierarchy() -> (Document, LayerId, CellId, CellId, CellId) {
    let mut doc = Document::new(Library::new("l", 1000));
    let poly = doc.layer("poly");
    let mut ed = doc.edit("build");
    let nand = ed.create_cell("nand").unwrap();
    ed.add_shape(nand, poly, rect(0, 0, 10, 100)).unwrap();
    ed.add_shape(nand, poly, rect(40, 0, 50, 100)).unwrap();
    let adder = ed.create_cell("adder").unwrap();
    ed.add_instance(adder, Instance::new(nand, Transform::IDENTITY))
        .unwrap();
    ed.add_instance(
        adder,
        Instance::new(nand, Transform::new(Orientation::R90, Point::new(300, 0))),
    )
    .unwrap();
    let top = ed.create_cell("top").unwrap();
    ed.add_instance(top, Instance::new(adder, Transform::translate(1000, 1000)))
        .unwrap();
    ed.commit();
    (doc, poly, nand, adder, top)
}

#[test]
fn hierarchy_bbox_and_flat_counts() {
    let (doc, poly, nand, adder, top) = hierarchy();
    let lib = doc.library();
    assert_eq!(lib.bbox(nand), Some(Rect::new(0, 0, 50, 100)));
    // The rotated copy covers x 200..300, y 0..50.
    assert_eq!(lib.bbox(adder), Some(Rect::new(0, 0, 300, 100)));
    assert_eq!(lib.bbox(top), Some(Rect::new(1000, 1000, 1300, 1100)));
    assert_eq!(lib.flat_shape_count(top), 4);
    assert_eq!(lib.top_cells(), vec![top]);
    assert_eq!(lib.parents_of(nand), vec![adder]);
    assert!(lib.contains_cell(top, nand));
    assert!(!lib.contains_cell(nand, top));
    // Region merges everything: four 10x100 / 100x10 bars, no overlaps.
    assert_eq!(lib.region(top, poly).unwrap().area(), 4 * 1000);
}

#[test]
fn hierarchical_query_transforms_shapes_and_reports_paths() {
    let (doc, poly, nand, _adder, top) = hierarchy();
    let lib = doc.library();
    // Look only at the rotated nand: x 1200..1300 in top coordinates.
    let found = lib.query(top, poly, Rect::new(1200, 1000, 1300, 1100));
    assert_eq!(found.len(), 2);
    for f in &found {
        assert_eq!(f.cell, nand);
        assert_eq!(f.path.len(), 2, "top → adder instance → nand instance");
        let b = f.shape.bbox();
        assert!(b.x0 >= 1200 && b.x1 <= 1300, "{b:?}");
    }
    let bars: Vec<Rect> = found.iter().map(|f| f.shape.bbox()).collect();
    assert!(bars.contains(&Rect::new(1200, 1000, 1300, 1010)));
    assert!(bars.contains(&Rect::new(1200, 1040, 1300, 1050)));
}

#[test]
fn editing_a_master_updates_every_instance() {
    let (mut doc, poly, nand, _adder, top) = hierarchy();
    let mut ed = doc.edit("widen");
    ed.add_shape(nand, poly, rect(20, 0, 30, 100)).unwrap();
    ed.commit();
    assert_eq!(doc.library().flat_shape_count(top), 6);
}

#[test]
fn recursive_instances_are_refused() {
    let (mut doc, _poly, nand, adder, top) = hierarchy();
    let mut ed = doc.edit("bad");
    assert_eq!(
        ed.add_instance(nand, Instance::new(nand, Transform::IDENTITY)),
        Err(EditError::RecursiveInstance {
            parent: nand,
            child: nand
        })
    );
    assert_eq!(
        ed.add_instance(nand, Instance::new(top, Transform::IDENTITY)),
        Err(EditError::RecursiveInstance {
            parent: nand,
            child: top
        })
    );
    assert!(
        ed.add_instance(nand, Instance::new(adder, Transform::IDENTITY))
            .is_err()
    );
}

#[test]
fn cells_in_use_cannot_be_deleted() {
    let (mut doc, _poly, nand, adder, top) = hierarchy();
    let mut ed = doc.edit("delete");
    assert_eq!(
        ed.delete_cell(nand),
        Err(EditError::CellInUse {
            cell: nand,
            used_by: vec![adder]
        })
    );
    ed.delete_cell(top).unwrap();
    ed.delete_cell(adder).unwrap();
    ed.delete_cell(nand).unwrap();
    ed.commit();
    assert_eq!(doc.library().cells().count(), 0);
    doc.undo();
    assert_eq!(
        doc.library().flat_shape_count(top),
        4,
        "everything restored"
    );
}

#[test]
fn cell_names_are_validated() {
    let mut doc = Document::new(Library::new("l", 1000));
    let mut ed = doc.edit("names");
    let a = ed.create_cell("inv").unwrap();
    assert_eq!(
        ed.create_cell("inv"),
        Err(EditError::DuplicateCellName("inv".into()))
    );
    assert!(matches!(
        ed.create_cell(""),
        Err(EditError::InvalidCellName(_))
    ));
    assert!(matches!(
        ed.create_cell("my inv"),
        Err(EditError::InvalidCellName(_))
    ));
    ed.rename_cell(a, "my_inv").unwrap();
    ed.rename_cell(a, "my_inv").unwrap(); // renaming to the same name is a no-op
    ed.commit();
    assert_eq!(doc.library().find_cell("my_inv"), Some(a));
    doc.undo();
    assert_eq!(doc.library().find_cell("my_inv"), None);
}

#[test]
fn undo_redo_walks_the_history() {
    let mut doc = Document::new(Library::new("l", 1000));
    let m1 = doc.layer("metal1");
    let mut ed = doc.edit("Create cell");
    let c = ed.create_cell("c").unwrap();
    ed.commit();
    for i in 0..3 {
        let mut ed = doc.edit(format!("Draw {i}"));
        ed.add_shape(c, m1, rect(i * 20, 0, i * 20 + 10, 10))
            .unwrap();
        ed.commit();
    }
    let count = |d: &Document| d.library().cell(c).map_or(0, |c| c.shape_count());
    assert_eq!(count(&doc), 3);
    assert_eq!(doc.undo_label(), Some("Draw 2"));
    assert_eq!(doc.undo().as_deref(), Some("Draw 2"));
    assert_eq!(doc.undo().as_deref(), Some("Draw 1"));
    assert_eq!(count(&doc), 1);
    assert_eq!(doc.redo_label(), Some("Draw 1"));
    doc.redo();
    assert_eq!(count(&doc), 2);

    // A new edit discards the redo history.
    let mut ed = doc.edit("Draw other");
    ed.add_shape(c, m1, rect(0, 50, 10, 60)).unwrap();
    ed.commit();
    assert!(!doc.can_redo());
    assert_eq!(count(&doc), 3);
}

#[test]
fn ids_are_stable_across_undo_and_redo() {
    let mut doc = Document::new(Library::new("l", 1000));
    let m1 = doc.layer("metal1");
    let mut ed = doc.edit("draw");
    let c = ed.create_cell("c").unwrap();
    let s = ed.add_shape(c, m1, rect(0, 0, 10, 10)).unwrap();
    ed.commit();
    let mut ed = doc.edit("delete");
    ed.remove_shape(c, s).unwrap();
    ed.commit();
    assert!(doc.library().cell(c).unwrap().shape(s).is_none());
    doc.undo();
    assert!(doc.library().cell(c).unwrap().shape(s).is_some());
    // New shapes never reuse the id.
    let mut ed = doc.edit("draw again");
    let s2 = ed.add_shape(c, m1, rect(0, 0, 5, 5)).unwrap();
    ed.commit();
    assert_ne!(s, s2);
}

#[test]
fn dropped_editor_rolls_back() {
    let mut doc = Document::new(Library::new("l", 1000));
    let m1 = doc.layer("metal1");
    {
        let mut ed = doc.edit("abandoned");
        let c = ed.create_cell("c").unwrap();
        ed.add_shape(c, m1, rect(0, 0, 10, 10)).unwrap();
        assert_eq!(
            ed.library().cells().count(),
            1,
            "visible during the transaction"
        );
        ed.rollback();
    }
    assert_eq!(doc.library().cells().count(), 0);
    assert!(!doc.can_undo());
}

#[test]
fn empty_transactions_are_not_recorded() {
    let mut doc = Document::new(Library::new("l", 1000));
    doc.edit("nothing").commit();
    assert!(!doc.can_undo());
}

#[test]
fn failed_steps_change_nothing() {
    let mut doc = Document::new(Library::new("l", 1000));
    let m1 = doc.layer("metal1");
    let mut ed = doc.edit("draw");
    let c = ed.create_cell("c").unwrap();
    let bogus = {
        let s = ed.add_shape(c, m1, rect(0, 0, 1, 1)).unwrap();
        ed.remove_shape(c, s).unwrap();
        s
    };
    assert_eq!(
        ed.remove_shape(c, bogus),
        Err(EditError::NoSuchShape {
            cell: c,
            shape: bogus
        })
    );
    ed.commit();
    assert_eq!(doc.library().cell(c).unwrap().shape_count(), 0);
}

#[test]
fn instances_can_be_moved_and_removed() {
    let (mut doc, poly, _nand, adder, top) = hierarchy();
    let iid = doc
        .library()
        .cell(top)
        .unwrap()
        .instances()
        .next()
        .unwrap()
        .0;
    let mut ed = doc.edit("move");
    ed.set_instance_transform(top, iid, Transform::translate(0, 0))
        .unwrap();
    ed.commit();
    assert_eq!(doc.library().bbox(top), Some(Rect::new(0, 0, 300, 100)));
    let mut ed = doc.edit("remove");
    ed.remove_instance(top, iid).unwrap();
    ed.commit();
    assert_eq!(doc.library().bbox(top), None);
    assert!(doc.library().region(top, poly).unwrap().is_empty());
    assert_eq!(doc.library().top_cells(), vec![adder, top]);
    doc.undo();
    doc.undo();
    assert_eq!(
        doc.library().bbox(top),
        Some(Rect::new(1000, 1000, 1300, 1100))
    );
}
