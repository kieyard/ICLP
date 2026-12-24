// SPDX-License-Identifier: GPL-2.0-or-later
//! An array is the same as placing every copy by itself.

use iclp_db::{Array, CellId, Document, Instance, Label, LayerId, Library, Shape};
use iclp_geom::{Orientation, Point, Rect, Transform};
use proptest::prelude::*;

const TURNS: [Orientation; 8] = [
    Orientation::R0,
    Orientation::R90,
    Orientation::R180,
    Orientation::R270,
    Orientation::MX,
    Orientation::MXR90,
    Orientation::MY,
    Orientation::MYR90,
];

/// A cell `top` that places a lopsided cell like this.
fn design(placed: impl Fn(CellId) -> Vec<Instance>) -> (Library, CellId, LayerId) {
    let mut doc = Document::new(Library::new("t", 1000));
    let poly = doc.layer("poly");
    let mut ed = doc.edit("Make");
    let top = ed.create_cell("top").unwrap();
    let cell = ed.create_cell("cell").unwrap();
    for r in [Rect::new(0, 0, 30, 10), Rect::new(0, 0, 5, 40)] {
        ed.add_shape(cell, poly, Shape::Rect(r)).unwrap();
    }
    for i in placed(cell) {
        ed.add_instance(top, i).unwrap();
    }
    ed.commit();
    (doc.into_library(), top, poly)
}

fn found(d: &(Library, CellId, LayerId), area: Rect) -> Vec<(i64, i64, i64, i64)> {
    let shapes = d.0.query(d.1, d.2, area);
    let mut out: Vec<_> = shapes
        .iter()
        .map(|f| f.shape.bbox())
        .map(|b| (b.x0, b.y0, b.x1, b.y1))
        .collect();
    out.sort_unstable();
    out
}

proptest! {
    #[test]
    fn arrays_are_like_single_cells(
        turn in 0..8usize, around in 0..8usize,
        columns in 1..6u32, rows in 1..6u32,
        px in -60..60i64, py in -60..60i64,
        x in -200..200i64, y in -200..200i64, w in 0..150i64, h in 0..150i64,
    ) {
        let make = |cell| {
            let mut i = Instance::new(cell, Transform::new(TURNS[turn], Point::new(7, -3)));
            i.array = Array::new(columns, rows, Point::new(px, py));
            i
        };
        let around = Transform::new(TURNS[around], Point::new(-11, 5));
        let array = design(|c| vec![make(c).transformed(&around)]);
        let single = design(|c| {
            make(c).places().map(|t| Instance::new(c, around.compose(&t))).collect()
        });
        let area = Rect::new(x, y, x + w, y + h);
        prop_assert_eq!(found(&array, area), found(&single, area));
        prop_assert_eq!(array.0.bbox(array.1), single.0.bbox(single.1));
        prop_assert_eq!(array.0.flat_shape_count(array.1), single.0.flat_shape_count(single.1));
    }
}

#[test]
fn a_huge_array_is_quick_to_look_into() {
    let n = 1000;
    let d = design(|c| {
        let mut i = Instance::new(c, Transform::IDENTITY);
        i.array = Array::new(n, n, Point::new(50, 60));
        vec![i]
    });
    let start = std::time::Instant::now();
    for k in 0..100 {
        let at = Rect::new(k * 50 + 1, k * 60 + 1, k * 50 + 2, k * 60 + 2);
        assert_eq!(d.0.query(d.1, d.2, at).len(), 2);
    }
    assert!(start.elapsed().as_secs_f64() < 1.0);
    let cell = d.0.find_cell("cell").unwrap();
    assert!(
        d.0.query_open(d.1, d.2, d.0.bbox(d.1).unwrap(), &|c| c != cell)
            .is_empty()
    );
    assert!(Array::new(n, n + 1, Point::ORIGIN).is_none(), "too many");
    assert!(Array::new(1, 1, Point::ORIGIN).is_none(), "not an array");
}

#[test]
fn pins_come_with_the_wire_they_are_on() {
    let mut doc = Document::new(Library::new("t", 1000));
    let (poly, metal) = (doc.layer("poly"), doc.layer("metal1"));
    let mut ed = doc.edit("Make");
    let c = ed.create_cell("cell").unwrap();
    let boxes = [(0, 0, 100, 40), (60, 40, 100, 90), (200, 0, 300, 40)];
    for (x0, y0, x1, y1) in boxes {
        ed.add_shape(c, metal, Shape::Rect(Rect::new(x0, y0, x1, y1)))
            .unwrap();
    }
    for (text, layer, x, pin) in [
        ("A", metal, 10, true),
        ("n1", metal, 250, false),
        ("B", poly, 10, true),
    ] {
        let at = Point::new(x, 10);
        ed.add_label(
            c,
            Label {
                layer,
                text: text.into(),
                at,
                pin,
            },
        )
        .unwrap();
    }
    ed.commit();
    let pins = doc.library().pins(c);
    assert_eq!(pins.len(), 2);
    let a = pins.iter().find(|p| p.name == "A").unwrap();
    let area: i64 = a.metal.iter().map(|r| r.width() * r.height()).sum();
    assert_eq!(
        area,
        100 * 40 + 40 * 50,
        "both boxes, but not the other wire"
    );
    let b = pins.iter().find(|p| p.name == "B").unwrap();
    assert!(b.metal.is_empty(), "nothing is drawn there");
}
