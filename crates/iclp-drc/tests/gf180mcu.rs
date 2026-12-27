// SPDX-License-Identifier: GPL-2.0-or-later
//! The kinds of rule that only `gf180mcu` uses, each with a layout that just
//! passes and one that just fails. Coordinates are in nanometres.
//! `scripts/check_gf180mcu.py` compares every rule with the official checker.
#![allow(missing_docs)]

use iclp_db::{Document, Library, Shape};
use iclp_drc::{Violation, check, describe, what_happens};
use iclp_geom::{Orientation, Point, Rect, Transform};
use iclp_tech::Technology;

type Shapes<'a> = &'a [(&'a str, [i64; 4])];

fn gf() -> Technology {
    iclp_tech::bundled("gf180mcu").unwrap()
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
    let tech = gf();
    for o in Orientation::ALL {
        let none: [&str; 0] = [];
        assert_eq!(found(&tech, id, good, o), none, "{id} should pass ({o:?})");
        assert_eq!(found(&tech, id, bad, o), [says], "{id} ({o:?})");
    }
}

#[test]
fn wells_need_more_space_if_they_are_separate_or_for_6_v() {
    let left = ("nwell", [0, 0, 1000, 4000]);
    let right = |gap: i64| ("nwell", [1000 + gap, 0, 2000 + gap, 4000]);
    let says = "gap in nwell is 1.395 µm; needs at least 1.4 µm";
    at_the_limit(
        "nwell.spacing",
        &[left, right(1400)],
        &[left, right(1395)],
        says,
    );
    // The same gap within one well only has to be printed.
    let bridge = |gap: i64| ("nwell", [0, 3000, 2000 + gap, 4000]);
    let notch = |gap: i64| [left, right(gap), bridge(gap)];
    let (tech, none): (_, [&str; 0]) = (gf(), []);
    for o in Orientation::ALL {
        assert_eq!(found(&tech, "nwell.spacing", &notch(600), o), none);
    }
    at_the_limit(
        "nwell.notch",
        &notch(600),
        &notch(595),
        "gap in nwell is 0.595 µm; needs at least 0.6 µm",
    );
    // With thick glass on one of the two, both are too close.
    let glass = ("dualgate", [100, 100, 900, 900]);
    at_the_limit(
        "nwell.spacing.thick",
        &[left, right(1700), glass],
        &[left, right(1695), glass],
        "gap beside nwell with dualgate on it is 1.695 µm; needs at least 1.7 µm",
    );
    for (id, shapes) in [
        ("nwell.spacing.thick", vec![left, right(1400)]),
        ("nwell.notch.thick", notch(600).to_vec()),
    ] {
        assert_eq!(found(&tech, id, &shapes, Orientation::R0), none);
    }
}

#[test]
fn more_on_two_sides_or_a_little_all_round() {
    let hole = ("contact", [0, 0, 220, 220]);
    let id = "metal1.enclosure.contact.two";
    let says = "metal1 surrounds contact by only 0.035 µm; needs at least 0.06 µm left and right, or \
         above and below, or 0.04 µm on all sides";
    at_the_limit(
        id,
        &[hole, ("metal1", [-40, -40, 260, 260])],
        &[hole, ("metal1", [-35, -40, 260, 260])],
        says,
    );
    let (tech, none): (_, [&str; 0]) = (gf(), []);
    let two = [hole, ("metal1", [-60, -5, 280, 225])];
    // A side is only as good as its shortest part.
    let step = [
        hole,
        ("metal1", [-60, -5, 280, 100]),
        ("metal1", [-5, 100, 280, 225]),
    ];
    for o in Orientation::ALL {
        assert_eq!(found(&tech, id, &two, o), none);
        assert_eq!(found(&tech, id, &step, o).len(), 1);
    }
}

#[test]
fn comp_needs_exactly_one_implant() {
    let comp = ("comp", [0, 0, 1000, 600]);
    let (n, p) = (
        ("nplus", [-200, -200, 500, 800]),
        ("pplus", [500, -200, 1200, 800]),
    );
    let (tech, none): (_, [&str; 0]) = (gf(), []);
    let count = |shapes: Shapes| found(&tech, "comp.implant", shapes, Orientation::R0).len();
    assert_eq!(count(&[comp, n, p]), 0);
    assert_eq!(count(&[comp, n]), 1);
    assert_eq!(count(&[comp]), 1);
    assert_eq!(count(&[comp, n, p, ("nplus", [500, 0, 700, 600])]), 1);
    // Side by side, each carries on where the other ends.
    for id in ["nplus.enclosure.comp", "pplus.enclosure.comp"] {
        let nwell = ("nwell", [-700, -700, 1900, 1500]);
        for around in [&[comp, n, p][..], &[comp, n, p, nwell]] {
            assert_eq!(found(&tech, id, around, Orientation::R0), none);
        }
    }
}

#[test]
fn a_gate_is_as_long_as_its_voltage_asks_for() {
    let part = |length: i64, more: Shapes<'static>| {
        let mut all = vec![
            ("comp", [-500, 0, 500 + length, 600]),
            ("poly2", [0, -300, length, 900]),
        ];
        all.extend(more);
        all
    };
    let n = ("nplus", [-900, -400, 2200, 1000]);
    let p = ("pplus", [-900, -400, 2200, 1000]);
    let well = ("nwell", [-1500, -1200, 2800, 1800]);
    let glass = ("dualgate", [-1000, -800, 2300, 1400]);
    let five = ("v5_xtor", [-1000, -800, 2300, 1400]);
    for (id, least, around) in [
        ("gate.length", 280, &[n][..]),
        ("gate.length", 280, &[p, well]),
        ("gate.length.n.6v", 700, &[n, glass]),
        ("gate.length.p.6v", 550, &[p, well, glass]),
        ("gate.length.n.5v", 600, &[n, glass, five]),
        ("gate.length.p.5v", 500, &[p, well, glass, five]),
    ] {
        let tech = gf();
        for o in [Orientation::R0, Orientation::R90] {
            let count = |length: i64| {
                let mut shapes = part(length, &[]);
                shapes.extend(around);
                let all = tech
                    .rules
                    .iter()
                    .filter(|r| r.id.starts_with("gate.length"));
                let broken = all.filter(|r| !found(&tech, &r.id, &shapes, o).is_empty());
                broken.map(|r| r.id.clone()).collect::<Vec<_>>()
            };
            assert_eq!(count(least), [""; 0], "{id}");
            assert_eq!(count(least - 5), [id], "{id}");
        }
    }
}

/// Nine contacts may be closer than sixteen, which ICLP can't tell apart. Place
/// keeps the larger distance, so what it draws is right either way.
#[test]
fn rules_that_cannot_be_checked_are_left_out() {
    let tech = gf();
    let block = tech.rules.iter().find(|r| r.id == "contact.spacing.block");
    assert!(!block.unwrap().checked);
    let mut shapes = vec![
        ("poly2", [-100, -100, 1800, 1800]),
        ("metal1", [-100, -100, 1800, 1800]),
    ];
    for i in 0..16 {
        let (x, y) = (i % 4 * 470, i / 4 * 470);
        shapes.push(("contact", [x, y, x + 220, y + 220]));
    }
    let none: [&str; 0] = [];
    for r in &tech.rules {
        assert_eq!(
            found(&tech, &r.id, &shapes, Orientation::R0),
            none,
            "{}",
            r.id
        );
    }
}
