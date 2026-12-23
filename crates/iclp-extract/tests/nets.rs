// SPDX-License-Identifier: GPL-2.0-or-later
//! Which shapes are joined, and what is odd about their names.

use iclp_db::{CellId, Document, Label, Library, Shape};
use iclp_extract::{Nets, Problem, nets};
use iclp_geom::{Point, Rect};

type Wire<'a> = (&'a str, [i64; 4]);
type Name<'a> = (&'a str, &'a str, [i64; 2]);

fn design(shapes: &[Wire], labels: &[Name]) -> (Library, CellId) {
    let mut doc = Document::new(Library::new("t", 1000));
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("top").unwrap();
    for (layer, [x0, y0, x1, y1]) in shapes {
        let layer = ed.layer(layer);
        let shape = Shape::Rect(Rect::new(*x0, *y0, *x1, *y1));
        ed.add_shape(cell, layer, shape).unwrap();
    }
    for (text, layer, [x, y]) in labels {
        let layer = ed.layer(layer);
        let label = Label {
            layer,
            text: (*text).into(),
            at: Point::new(*x, *y),
            pin: true,
        };
        ed.add_label(cell, label).unwrap();
    }
    ed.commit();
    (doc.library().clone(), cell)
}

fn find(shapes: &[Wire], labels: &[Name]) -> Nets {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let (lib, cell) = design(shapes, labels);
    nets(&lib, cell, &tech)
}

fn titles(n: &Nets) -> Vec<String> {
    n.problems().iter().map(|p| p.title(n)).collect()
}

#[test]
fn a_shared_edge_joins_but_a_shared_corner_does_not() {
    let a = ("metal1", [0, 0, 100, 100]);
    assert_eq!(find(&[a, ("metal1", [100, 50, 200, 150])], &[]).len(), 1);
    assert_eq!(find(&[a, ("metal1", [50, 100, 150, 200])], &[]).len(), 1);
    assert_eq!(find(&[a, ("metal1", [100, 100, 200, 200])], &[]).len(), 2);
    assert_eq!(find(&[a, ("metal1", [101, 0, 200, 100])], &[]).len(), 2);
}

#[test]
fn layers_are_joined_only_where_a_hole_is_over_them() {
    let wires = [("metal1", [0, 0, 1000, 300]), ("metal2", [0, 0, 300, 1000])];
    let with = |hole| find(&[wires[0], wires[1], hole], &[]).len();
    assert_eq!(find(&wires, &[]).len(), 2);
    assert_eq!(with(("via1", [50, 50, 250, 250])), 1);
    // The wrong kind of hole: a contact doesn't reach metal2.
    assert_eq!(with(("contact", [50, 50, 250, 250])), 2);
    // Along the edge of metal2, touching it but not over it.
    assert_eq!(with(("via1", [300, 50, 500, 250])), 2);
}

#[test]
fn a_gate_cuts_diffusion_in_two() {
    let n = find(
        &[
            ("ndiff", [0, 0, 1000, 300]),
            ("poly", [400, -200, 600, 500]),
        ],
        &[],
    );
    assert_eq!(n.len(), 3);
    // Only the gate conducts across the channel.
    assert_eq!(n.at(Point::new(500, 100)).len(), 1);
    assert_ne!(n.at(Point::new(100, 100)), n.at(Point::new(900, 100)));
}

#[test]
fn names_that_meet_come_with_the_way_between_them() {
    let shapes = [
        ("metal1", [0, 0, 2000, 300]),
        ("via1", [1750, 50, 1950, 250]),
        ("metal2", [1700, 0, 2000, 2000]),
    ];
    let n = find(
        &shapes,
        &[("A", "metal1", [100, 100]), ("B", "metal2", [1800, 1900])],
    );
    assert_eq!(titles(&n), ["A and B are joined together"]);
    let [Problem::Joined { net, a, b }] = n.problems()[..] else {
        panic!("one problem expected");
    };
    let route = n.route(a, b);
    assert_eq!(route.first(), Some(&Point::new(100, 100)));
    assert_eq!(route.last(), Some(&Point::new(1800, 1900)));
    // Every part of it is on the net.
    let covered: Vec<_> = n.regions(net).into_values().collect();
    for w in route.windows(2) {
        for i in 0..=20 {
            let along = |a: i64, b: i64| a + (b - a) * i / 20;
            let p = Point::new(along(w[0].x, w[1].x), along(w[0].y, w[1].y));
            assert!(
                covered.iter().any(|r| r.contains(p)),
                "{p:?} is off the net"
            );
        }
    }
}

#[test]
fn one_name_on_two_wires_and_labels_on_nothing_are_noticed() {
    let shapes = [
        ("metal1", [0, 0, 1000, 300]),
        ("metal1", [0, 1000, 1000, 1300]),
    ];
    let n = find(
        &shapes,
        &[
            ("GND", "metal1", [100, 100]),
            ("GND", "metal1", [100, 1100]),
            ("A", "metal1", [100, 600]),
            // There is metal1 here, but no poly.
            ("B", "poly", [500, 100]),
        ],
    );
    assert_eq!(
        titles(&n),
        [
            "GND is in 2 separate parts",
            "The label A isn't on a wire",
            "The label B isn't on a wire"
        ]
    );
    // The same name twice on one wire is fine.
    let twice = [("A", "metal1", [100, 100]), ("A", "metal1", [900, 100])];
    assert!(find(&shapes, &twice).problems().is_empty());
}

#[test]
fn a_label_on_the_very_edge_still_counts() {
    let wire = [("metal1", [0, 0, 1000, 300])];
    for at in [[0, 0], [1000, 300], [1000, 0], [500, 300]] {
        let n = find(&wire, &[("A", "metal1", at)]);
        assert!(n.problems().is_empty(), "{at:?}");
    }
}

#[test]
fn the_adder_has_no_problems_and_every_pin_is_a_wire_of_its_own() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/adder2.iclp");
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let n = nets(&lib, lib.top_cells()[0], &tech);
    assert_eq!(titles(&n), [""; 0]);
    let mut names: Vec<_> = n.iter().flat_map(|n| &n.names).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "A0", "A1", "B0", "B1", "CIN", "COUT", "GND", "S0", "S1", "VDD"
        ]
    );
}
