// SPDX-License-Identifier: GPL-2.0-or-later
//! The kinds of rule that only `sky130` uses, each with a layout that just
//! passes and one that just fails. Coordinates are in nanometres.
//! `scripts/check_sky130.py` compares every rule with the official checkers.
#![allow(missing_docs)]

use iclp_db::{Document, Library, Shape};
use iclp_drc::{Violation, check, describe, what_happens};
use iclp_geom::{Orientation, Point, Rect, Transform};
use iclp_tech::Technology;

type Shapes<'a> = &'a [(&'a str, [i64; 4])];

fn sky() -> Technology {
    iclp_tech::bundled("sky130").unwrap()
}

/// What breaks rule `id`, in words, after turning the layout by `o`.
fn found(tech: &Technology, id: &str, shapes: Shapes, o: Orientation) -> Vec<String> {
    let t = Transform::new(o, Point::new(35, -70));
    let mut doc = Document::new(Library::new("test", 1000));
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("top").unwrap();
    for (layer, [x0, y0, x1, y1]) in shapes {
        let l = ed.layer(layer);
        let r = t.apply_rect(&Rect::new(*x0, *y0, *x1, *y1));
        ed.add_shape(cell, l, Shape::Rect(r)).unwrap();
    }
    ed.commit();
    let report = check(doc.library(), cell, tech).unwrap();
    let of = |v: &&Violation| tech.rules[v.rule].id == id;
    let found: Vec<&Violation> = report.violations.iter().filter(of).collect();
    for v in &found {
        // Only checks that it copes with every kind of rule and layer.
        what_happens(v, doc.library(), cell, tech);
    }
    found.iter().map(|v| describe(v, tech)).collect()
}

fn at_the_limit(id: &str, good: Shapes, bad: Shapes, says: &str) {
    let tech = sky();
    for o in Orientation::ALL {
        let none: [&str; 0] = [];
        assert_eq!(found(&tech, id, good, o), none, "{id} should pass ({o:?})");
        assert_eq!(found(&tech, id, bad, o), [says], "{id} ({o:?})");
    }
}

#[test]
fn wide_metal_needs_more_space() {
    let thin = ("met1", [3280, 0, 3480, 1000]);
    at_the_limit(
        "met1.spacing.wide",
        &[
            ("met1", [0, 0, 3000, 5000]),
            ("met1", [3140, 0, 3340, 1000]),
        ],
        &[
            ("met1", [-5, 0, 3000, 5000]),
            ("met1", [3275, 0, 3475, 1000]),
        ],
        "gap beside wide met1 is 0.275 µm; needs at least 0.28 µm where a shape is wider than 3 µm",
    );
    let wide = ("met1", [-5, 0, 3000, 5000]);
    // A thin arm of a wide shape isn't wide.
    let arm = [
        wide,
        ("met1", [3000, 4000, 3480, 4500]),
        ("met1", [3300, 3000, 3480, 3860]),
    ];
    for shapes in [&[wide, thin][..], &arm] {
        let none: [&str; 0] = [];
        let o = Orientation::R0;
        assert_eq!(found(&sky(), "met1.spacing.wide", shapes, o), none);
    }
}

#[test]
fn two_opposite_sides_are_enough() {
    let hole = ("licon1", [0, 0, 170, 170]);
    let says = "li1 surrounds licon1 by only 0.075 µm; needs at least 0.08 µm left and right, or above \
         and below";
    at_the_limit(
        "li1.enclosure.licon1",
        &[hole, ("li1", [-80, 0, 250, 170])],
        &[hole, ("li1", [-75, 0, 250, 170])],
        says,
    );
    // Not two sides that meet.
    at_the_limit(
        "li1.enclosure.licon1",
        &[hole, ("li1", [-80, -80, 250, 170])],
        &[hole, ("li1", [-80, -80, 245, 245])],
        says,
    );
}

#[test]
fn holes_in_metal_have_a_smallest_size() {
    // 0.35 × 0.4 µm is exactly 0.14 µm².
    let ring = |w: i64| {
        [
            ("met1", [0, 0, 200, 800]),
            ("met1", [200 + w, 0, 400 + w, 800]),
            ("met1", [0, 0, 400 + w, 200]),
            ("met1", [0, 600, 400 + w, 800]),
        ]
    };
    at_the_limit(
        "met1.hole",
        &ring(350),
        &ring(345),
        "hole in met1 has an area of 0.138 µm²; needs at least 0.14 µm²",
    );
}

#[test]
fn gates_are_straight() {
    let diff = ("diff", [0, 0, 1000, 600]);
    let poly = ("poly", [400, -200, 550, 800]);
    at_the_limit(
        "gate.shape",
        &[diff, poly, ("poly", [550, 600, 700, 800])],
        &[diff, poly, ("poly", [550, 595, 700, 800])],
        "gate has a bend; must be a rectangle",
    );
}

#[test]
fn the_width_of_a_transistor_is_measured_along_the_gate() {
    // The gate is 0.15 µm long, which is fine.
    let poly = ("poly", [400, -200, 550, 800]);
    at_the_limit(
        "gate.width",
        &[("diff", [0, 0, 1000, 420]), poly],
        &[("diff", [0, 0, 1000, 415]), poly],
        "gate_not_in_cell is 0.415 µm wide here; needs at least 0.42 µm",
    );
    let cell = ("areaid_sc", [0, -200, 1000, 800]);
    at_the_limit(
        "gate.width.cell",
        &[("diff", [0, 0, 1000, 360]), poly, cell],
        &[("diff", [0, 0, 1000, 355]), poly, cell],
        "gate_in_cell is 0.355 µm wide here; needs at least 0.36 µm",
    );
}

#[test]
fn poly_may_cross_diffusion_but_not_run_close_beside_it() {
    let diff = ("diff", [0, 0, 1000, 600]);
    let gate = ("poly", [400, -200, 550, 1000]);
    at_the_limit(
        "poly.spacing.diff",
        &[diff, gate, ("poly", [550, 675, 900, 1000])],
        &[diff, gate, ("poly", [550, 670, 900, 1000])],
        "diff is 0.07 µm from poly; needs at least 0.075 µm",
    );
    // Beside a gate, where the diffusion gets wider.
    let step = [diff, gate, ("diff", [550, 600, 1000, 900])];
    let o = Orientation::R0;
    let touching = "diff touches or overlaps poly; needs a gap of at least 0.075 µm";
    assert_eq!(found(&sky(), "poly.spacing.diff", &step, o), [touching]);
}

#[test]
fn some_things_are_wrong_inside_a_layer_too() {
    let hole = ("licon1", [0, 0, 170, 170]);
    let diff = ("diff", [-100, -100, 270, 270]);
    at_the_limit(
        "npc.spacing.licon1",
        &[hole, diff, ("npc", [260, -100, 600, 270])],
        &[hole, diff, ("npc", [-100, -100, 270, 270])],
        "licon_active touches or overlaps npc; needs a gap of at least 0.09 µm",
    );
}

#[test]
fn corners_are_on_the_grid() {
    // The other orientations move it by a multiple of the grid.
    at_the_limit(
        "grid.met2",
        &[("met2", [0, 0, 300, 1005])],
        &[("met2", [0, 0, 300, 1003])],
        "a corner of met2 isn't on the 0.005 µm grid",
    );
}
