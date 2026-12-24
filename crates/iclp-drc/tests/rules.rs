// SPDX-License-Identifier: GPL-2.0-or-later
//! Every `iclp-edu` rule, with a layout that just passes and one that just
//! fails. Coordinates are in tenths of a lambda, so 20 is 2λ and 19 is 1.9λ.
#![allow(missing_docs)]

use iclp_db::{CellId, Document, Instance, Library, Shape};
use iclp_drc::what_happens::Story;
use iclp_drc::{DrcError, Measured, Report, Violation, check, describe, what_happens};
use iclp_geom::{Orientation, Point, Polygon, Rect, Transform};
use iclp_tech::{LayerIndex, RuleCheck, Technology};
use std::collections::BTreeSet;

type Shapes<'a> = &'a [(&'a str, [i64; 4])];

fn edu() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn design(shapes: Shapes) -> (Document, CellId) {
    let mut doc = Document::new(Library::new("test", 1000));
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("top").unwrap();
    for (layer, [x0, y0, x1, y1]) in shapes {
        let l = ed.layer(layer);
        let r = Rect::new(x0 * 10, y0 * 10, x1 * 10, y1 * 10);
        ed.add_shape(cell, l, Shape::Rect(r)).unwrap();
    }
    ed.commit();
    (doc, cell)
}

fn run(shapes: Shapes) -> Report {
    let (doc, cell) = design(shapes);
    check(doc.library(), cell, &edu()).unwrap()
}

fn of(report: &Report, id: &str) -> Vec<Violation> {
    let tech = edu();
    let mine = |v: &&Violation| tech.rules[v.rule].id == id;
    report.violations.iter().filter(mine).cloned().collect()
}

/// The layout must break `id` exactly once in `bad`, not at all in `good`,
/// and the same after turning or mirroring it any way round.
fn at_the_limit(id: &str, good: Shapes, bad: Shapes) {
    for o in Orientation::ALL {
        let t = Transform::new(o, Point::new(30, -70));
        let turn = |shapes: Shapes| {
            let turned: Vec<(&str, [i64; 4])> = shapes
                .iter()
                .map(|(l, [a, b, c, d])| {
                    let r = t.apply_rect(&Rect::new(*a, *b, *c, *d));
                    (*l, [r.x0, r.y0, r.x1, r.y1])
                })
                .collect();
            of(&run(&turned), id)
        };
        assert_eq!(turn(good), [], "{id} should pass at the limit ({o:?})");
        assert_eq!(turn(bad).len(), 1, "{id} should fail once ({o:?})");
    }
}

/// Breaking a rule must look bad in the factory, and just keeping it mustn't.
#[test]
fn what_happens_agrees_with_the_rules() {
    let tech = edu();
    let mut wrong = Vec::new();
    for (id, good, bad) in cases() {
        for o in Orientation::ALL {
            let t = Transform::new(o, Point::new(30, -70));
            let turn = |shapes: Shapes| {
                let turned: Vec<(&str, [i64; 4])> = shapes
                    .iter()
                    .map(|(l, [a, b, c, d])| {
                        let r = t.apply_rect(&Rect::new(*a, *b, *c, *d));
                        (*l, [r.x0, r.y0, r.x1, r.y1])
                    })
                    .collect();
                design(&turned)
            };
            let (bad, bad_cell) = turn(bad);
            let (good, good_cell) = turn(good);
            let report = check(bad.library(), bad_cell, &tech).unwrap();
            let v = &of(&report, id)[0];
            let w = what_happens(v, bad.library(), bad_cell, &tech).unwrap();
            // Only 5% short, a blurred shape may well survive.
            if !w.fails && !matches!(w.story, Story::Blur(_)) {
                wrong.push(format!("{id} {o:?}: breaking it does no harm"));
            }
            // A hole of the wrong size or in the wrong place always fails.
            let hole = matches!(w.story, Story::Hole(_));
            let w = what_happens(v, good.library(), good_cell, &tech).unwrap();
            if w.fails && !hole {
                wrong.push(format!("{id} {o:?}: keeping it still does harm"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A shape or gap two thirds of what it should be doesn't print.
#[test]
fn blur_ruins_what_is_well_below_the_limit() {
    let tech = edu();
    let width = |l: LayerIndex| {
        let mine = |c: &RuleCheck| match c {
            RuleCheck::Width { layer, min, .. } if *layer == l => Some(*min),
            RuleCheck::ExactSize { layer, size } if *layer == l => Some(*size),
            _ => None,
        };
        tech.rules.iter().find_map(|r| mine(&r.check)).unwrap()
    };
    let mut tried = BTreeSet::new();
    for rule in &tech.rules {
        let (layer, shapes) = match rule.check {
            RuleCheck::Width { layer, min, .. } => {
                (layer, vec![Rect::new(0, 0, min * 2 / 3, min * 12)])
            }
            RuleCheck::Spacing {
                layer,
                other: None,
                min,
                ..
            } => {
                let (w, gap) = (width(layer), min * 2 / 3);
                let hole = rule.id.starts_with("contact") || rule.id.starts_with("via");
                let h = if hole { w } else { min * 12 };
                let second = Rect::new(w + gap, 0, 2 * w + gap, h);
                (layer, vec![Rect::new(0, 0, w, h), second])
            }
            _ => continue,
        };
        let name = &tech.layers[layer.0].name;
        let shapes: Vec<(&str, [i64; 4])> = shapes
            .iter()
            .map(|r| (name.as_str(), [r.x0 / 10, r.y0 / 10, r.x1 / 10, r.y1 / 10]))
            .collect();
        let (doc, cell) = design(&shapes);
        let report = check(doc.library(), cell, &tech).unwrap();
        let v = &of(&report, &rule.id)[0];
        let w = what_happens(v, doc.library(), cell, &tech).unwrap();
        assert!(w.fails, "{}: {}", rule.id, w.result);
        tried.insert(rule.id.as_str());
    }
    assert_eq!(tried.len(), 16, "{tried:?}");
}

/// Cases for all the rules. The first layout passes the rule, the second fails.
fn cases() -> Vec<(&'static str, Shapes<'static>, Shapes<'static>)> {
    vec![
        (
            "nwell.width",
            &[("nwell", [0, 0, 100, 300])],
            &[("nwell", [0, 0, 99, 300])],
        ),
        (
            "nwell.spacing",
            &[("nwell", [0, 0, 200, 200]), ("nwell", [260, 0, 460, 200])],
            &[("nwell", [0, 0, 200, 200]), ("nwell", [259, 0, 460, 200])],
        ),
        (
            "nwell.enclosure.pdiff",
            &[("nwell", [0, 0, 200, 200]), ("pdiff", [50, 50, 150, 150])],
            &[("nwell", [0, 0, 200, 200]), ("pdiff", [49, 50, 150, 150])],
        ),
        (
            "nwell.spacing.ndiff",
            &[("nwell", [0, 0, 200, 200]), ("ndiff", [250, 0, 300, 200])],
            &[("nwell", [0, 0, 200, 200]), ("ndiff", [249, 0, 300, 200])],
        ),
        (
            "tap.width",
            &[("tap", [0, 0, 30, 200])],
            &[("tap", [0, 0, 29, 200])],
        ),
        (
            "tap.spacing",
            &[("tap", [0, 0, 50, 50]), ("tap", [80, 0, 130, 50])],
            &[("tap", [0, 0, 50, 50]), ("tap", [79, 0, 130, 50])],
        ),
        (
            "tap.spacing.ndiff",
            &[("tap", [0, 0, 50, 50]), ("ndiff", [80, 0, 130, 50])],
            &[("tap", [0, 0, 50, 50]), ("ndiff", [79, 0, 130, 50])],
        ),
        (
            "tap.spacing.pdiff",
            &[("tap", [0, 0, 50, 50]), ("pdiff", [80, 0, 130, 50])],
            &[("tap", [0, 0, 50, 50]), ("pdiff", [79, 0, 130, 50])],
        ),
        (
            "tap.spacing.poly",
            &[("tap", [0, 0, 50, 50]), ("poly", [70, 0, 90, 50])],
            &[("tap", [0, 0, 50, 50]), ("poly", [69, 0, 90, 50])],
        ),
        (
            "nwell.enclosure.tap",
            &[("nwell", [0, 0, 100, 100]), ("tap", [30, 30, 70, 70])],
            &[("nwell", [0, 0, 100, 100]), ("tap", [29, 30, 70, 70])],
        ),
        (
            "nwell.spacing.tap",
            &[("nwell", [0, 0, 100, 100]), ("tap", [130, 30, 170, 70])],
            &[("nwell", [0, 0, 100, 100]), ("tap", [129, 30, 170, 70])],
        ),
        (
            "contact.enclosure.tap",
            &[("contact", [10, 10, 30, 30]), ("tap", [0, 0, 40, 40])],
            &[("contact", [10, 10, 30, 30]), ("tap", [1, 0, 40, 40])],
        ),
        (
            "ndiff.width",
            &[("ndiff", [0, 0, 30, 200])],
            &[("ndiff", [0, 0, 29, 200])],
        ),
        (
            "ndiff.spacing",
            &[("ndiff", [0, 0, 50, 50]), ("ndiff", [80, 0, 130, 50])],
            &[("ndiff", [0, 0, 50, 50]), ("ndiff", [79, 0, 130, 50])],
        ),
        (
            "pdiff.width",
            &[("pdiff", [0, 0, 30, 200])],
            &[("pdiff", [0, 0, 29, 200])],
        ),
        (
            "pdiff.spacing",
            &[("pdiff", [0, 0, 50, 50]), ("pdiff", [80, 0, 130, 50])],
            &[("pdiff", [0, 0, 50, 50]), ("pdiff", [79, 0, 130, 50])],
        ),
        (
            "poly.width",
            &[("poly", [0, 0, 20, 200])],
            &[("poly", [0, 0, 19, 200])],
        ),
        (
            "poly.spacing",
            &[("poly", [0, 0, 20, 200]), ("poly", [40, 0, 60, 200])],
            &[("poly", [0, 0, 20, 200]), ("poly", [39, 0, 60, 200])],
        ),
        (
            "poly.endcap.ndiff",
            &[("ndiff", [0, 0, 120, 60]), ("poly", [50, -20, 70, 80])],
            &[("ndiff", [0, 0, 120, 60]), ("poly", [50, -20, 70, 79])],
        ),
        (
            "poly.endcap.pdiff",
            &[("pdiff", [0, 0, 120, 60]), ("poly", [50, -20, 70, 80])],
            &[("pdiff", [0, 0, 120, 60]), ("poly", [50, -20, 70, 79])],
        ),
        (
            "ndiff.extension.poly",
            &[("ndiff", [0, 0, 100, 60]), ("poly", [50, -20, 70, 80])],
            &[("ndiff", [0, 0, 99, 60]), ("poly", [50, -20, 70, 80])],
        ),
        (
            "pdiff.extension.poly",
            &[("pdiff", [0, 0, 100, 60]), ("poly", [50, -20, 70, 80])],
            &[("pdiff", [0, 0, 99, 60]), ("poly", [50, -20, 70, 80])],
        ),
        (
            "contact.size",
            &[("contact", [0, 0, 20, 20])],
            &[("contact", [0, 0, 20, 21])],
        ),
        (
            "contact.spacing",
            &[("contact", [0, 0, 20, 20]), ("contact", [40, 0, 60, 20])],
            &[("contact", [0, 0, 20, 20]), ("contact", [39, 0, 59, 20])],
        ),
        (
            "contact.landing",
            &[("contact", [10, 10, 30, 30]), ("poly", [0, 0, 40, 40])],
            &[("contact", [10, 10, 30, 30]), ("metal1", [0, 0, 40, 40])],
        ),
        (
            "contact.spacing.poly",
            &[("contact", [0, 0, 20, 20]), ("poly", [40, -50, 60, 50])],
            &[("contact", [0, 0, 20, 20]), ("poly", [39, -50, 60, 50])],
        ),
        (
            "contact.enclosure.ndiff",
            &[("contact", [10, 10, 30, 30]), ("ndiff", [0, 0, 40, 40])],
            &[("contact", [10, 10, 30, 30]), ("ndiff", [1, 1, 39, 39])],
        ),
        (
            "contact.enclosure.pdiff",
            &[("contact", [10, 10, 30, 30]), ("pdiff", [0, 0, 40, 40])],
            &[("contact", [10, 10, 30, 30]), ("pdiff", [0, 1, 40, 40])],
        ),
        (
            "contact.enclosure.poly",
            &[("contact", [10, 10, 30, 30]), ("poly", [0, 0, 40, 40])],
            &[("contact", [10, 10, 30, 30]), ("poly", [0, 0, 39, 40])],
        ),
        (
            "contact.enclosure.metal1",
            &[("contact", [10, 10, 30, 30]), ("metal1", [0, 0, 40, 40])],
            &[("contact", [10, 10, 30, 30])],
        ),
        (
            "metal1.width",
            &[("metal1", [0, 0, 30, 200])],
            &[("metal1", [0, 0, 29, 200])],
        ),
        (
            "metal1.spacing",
            &[("metal1", [0, 0, 50, 50]), ("metal1", [80, 0, 130, 50])],
            &[("metal1", [0, 0, 50, 50]), ("metal1", [79, 0, 130, 50])],
        ),
        (
            "metal1.area",
            &[("metal1", [0, 0, 40, 40])],
            &[("metal1", [0, 0, 40, 39])],
        ),
        (
            "via1.size",
            &[("via1", [0, 0, 20, 20])],
            &[("via1", [0, 0, 19, 20])],
        ),
        (
            "via1.spacing",
            &[("via1", [0, 0, 20, 20]), ("via1", [50, 0, 70, 20])],
            &[("via1", [0, 0, 20, 20]), ("via1", [49, 0, 69, 20])],
        ),
        (
            "via1.enclosure.metal1",
            &[("via1", [10, 10, 30, 30]), ("metal1", [0, 0, 40, 40])],
            &[("via1", [10, 10, 30, 30]), ("metal1", [0, 0, 40, 39])],
        ),
        (
            "via1.enclosure.metal2",
            &[("via1", [10, 10, 30, 30]), ("metal2", [0, 0, 40, 40])],
            &[("via1", [10, 10, 30, 30]), ("metal2", [0, 0, 40, 39])],
        ),
        (
            "metal2.width",
            &[("metal2", [0, 0, 30, 200])],
            &[("metal2", [0, 0, 29, 200])],
        ),
        (
            "metal2.spacing",
            &[("metal2", [0, 0, 50, 50]), ("metal2", [90, 0, 140, 50])],
            &[("metal2", [0, 0, 50, 50]), ("metal2", [89, 0, 140, 50])],
        ),
    ]
}

#[test]
fn each_rule_passes_at_its_limit_and_fails_just_below() {
    for (id, good, bad) in cases() {
        at_the_limit(id, good, bad);
    }
}

#[test]
fn no_rule_is_left_untested() {
    let tested: BTreeSet<String> = cases().iter().map(|c| c.0.to_owned()).collect();
    let all: BTreeSet<String> = edu().rules.into_iter().map(|r| r.id).collect();
    assert_eq!(tested, all);
}

#[test]
fn violations_say_what_was_found_and_where() {
    let r = run(&[("poly", [0, 0, 20, 200]), ("poly", [35, 0, 55, 200])]);
    let [v] = &r.violations[..] else {
        panic!("{r:?}")
    };
    assert_eq!(v.measured, Some(Measured::Length(150)));
    assert_eq!(v.bbox(), Rect::new(200, 0, 350, 2000));
    let (a, b) = v.between.unwrap();
    assert_eq!((b.x - a.x).abs() + (b.y - a.y).abs(), 150);
    assert_eq!(
        describe(v, &edu()),
        "gap in poly is 0.15 µm (1.5λ); needs at least 0.2 µm (2λ)"
    );
}

#[test]
fn a_wire_drawn_in_pieces_is_one_wire() {
    // Two 1λ strips side by side make a 2λ wire.
    let r = run(&[("poly", [0, 0, 10, 200]), ("poly", [10, 0, 20, 200])]);
    assert_eq!(r.violations, []);
}

#[test]
fn corners_are_measured_in_a_straight_line() {
    // 2λ right and 2λ up is 2.83λ apart: too close for metal1's 3λ.
    let r = run(&[("metal1", [0, 0, 50, 50]), ("metal1", [70, 70, 120, 120])]);
    assert_eq!(r.violations[0].measured, Some(Measured::Length(282)));
    // 2.2λ each way is 3.11λ.
    let r = run(&[("metal1", [0, 0, 50, 50]), ("metal1", [72, 72, 122, 122])]);
    assert_eq!(r.violations, []);
    // Touching at one point is neither joined nor apart.
    let r = run(&[("metal1", [0, 0, 50, 50]), ("metal1", [50, 50, 100, 100])]);
    assert_eq!(r.violations.len(), 1);
    assert!(describe(&r.violations[0], &edu()).contains("touch at a corner"));
}

#[test]
fn a_thin_neck_between_two_fat_shapes_is_found() {
    let r = run(&[("metal1", [0, 0, 50, 50]), ("metal1", [40, 40, 90, 90])]);
    let found = of(&r, "metal1.width");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].measured, Some(Measured::Length(141)));
}

#[test]
fn a_notch_counts_as_spacing() {
    // A U shape whose arms are 2λ apart.
    let r = run(&[
        ("metal1", [0, 0, 80, 30]),
        ("metal1", [0, 0, 30, 100]),
        ("metal1", [50, 0, 80, 100]),
    ]);
    assert_eq!(of(&r, "metal1.spacing").len(), 1);
}

const DIFF: (&str, [i64; 4]) = ("ndiff", [0, 0, 120, 60]);

#[test]
fn a_gate_that_stops_inside_the_diffusion_is_found() {
    let r = run(&[DIFF, ("poly", [50, -20, 70, 40])]);
    let found = of(&r, "poly.endcap.ndiff");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].measured, Some(Measured::Length(0)));
    // Stopping exactly at the edge is no better.
    let r = run(&[DIFF, ("poly", [50, -20, 70, 60])]);
    assert_eq!(of(&r, "poly.endcap.ndiff").len(), 1);
    // The diffusion is fine in both.
    assert_eq!(of(&r, "ndiff.extension.poly"), []);
}

#[test]
fn a_transistor_without_a_drain_is_found() {
    let r = run(&[DIFF, ("poly", [100, -20, 140, 80])]);
    assert_eq!(of(&r, "ndiff.extension.poly").len(), 1);
    assert_eq!(of(&r, "poly.endcap.ndiff"), []);
}

#[test]
fn flush_edges_blame_the_right_layer() {
    // The diffusion ends exactly at the gate's edge: no drain.
    let r = run(&[DIFF, ("poly", [100, -20, 120, 80])]);
    assert_eq!(of(&r, "ndiff.extension.poly").len(), 1);
    assert_eq!(of(&r, "poly.endcap.ndiff"), []);
}

#[test]
fn bent_and_shared_gates_are_allowed() {
    // A gate that bends in the middle of the diffusion.
    let r = run(&[
        ("ndiff", [0, 0, 200, 100]),
        ("poly", [50, -20, 70, 60]),
        ("poly", [50, 40, 120, 60]),
        ("poly", [100, 40, 120, 120]),
    ]);
    assert_eq!(r.violations, []);
    // Two gates in series over one diffusion, 2λ apart.
    let r = run(&[
        DIFF,
        ("poly", [40, -20, 60, 80]),
        ("poly", [80, -20, 90, 80]),
        ("poly", [80, -20, 100, 80]),
    ]);
    assert_eq!(of(&r, "poly.endcap.ndiff"), []);
}

#[test]
fn contacts_must_land_on_one_layer() {
    let contact = ("contact", [50, 20, 70, 40]);
    let metal = ("metal1", [40, 10, 80, 50]);
    // On the gate, with poly wide enough to enclose it.
    let r = run(&[DIFF, ("poly", [40, -20, 80, 80]), contact, metal]);
    assert_eq!(of(&r, "contact.landing").len(), 1);
    assert_eq!(r.violations.len(), 1, "{r:?}");
    // Half on, half off the diffusion.
    let r = run(&[("ndiff", [0, 0, 60, 60]), contact, metal]);
    assert_eq!(of(&r, "contact.landing").len(), 1);
}

#[test]
fn a_badly_placed_contact_is_one_problem() {
    // No margin on any of the four sides.
    let r = run(&[
        ("contact", [0, 0, 20, 20]),
        ("poly", [0, 0, 20, 20]),
        ("metal1", [-10, -10, 30, 30]),
    ]);
    assert_eq!(r.violations.len(), 1, "{r:?}");
    assert_eq!(of(&r, "contact.enclosure.poly").len(), 1);
}

#[test]
fn diffusion_partly_in_a_well_is_found_but_a_well_tap_is_not() {
    let well = ("nwell", [0, 0, 300, 300]);
    let r = run(&[well, ("ndiff", [250, 100, 350, 200])]);
    assert_eq!(of(&r, "nwell.spacing.ndiff").len(), 1);
    let r = run(&[well, ("ndiff", [100, 100, 200, 200])]);
    assert_eq!(r.violations, []);
}

#[test]
fn mistakes_between_neighbouring_cells_are_found() {
    let (mut doc, wire) = design(&[("metal1", [0, 0, 50, 50])]);
    let mut ed = doc.edit("place");
    let top = ed.create_cell("pair").unwrap();
    for x in [0, 700] {
        ed.add_instance(top, Instance::new(wire, Transform::translate(x, 0)))
            .unwrap();
    }
    ed.commit();
    let tech = edu();
    assert!(check(doc.library(), wire, &tech).unwrap().is_clean(&tech));
    let r = check(doc.library(), top, &tech).unwrap();
    assert_eq!(of(&r, "metal1.spacing").len(), 1);
    assert!(!r.is_clean(&tech));
}

#[test]
fn diagonal_shapes_are_reported_as_unchecked() {
    let (mut doc, cell) = design(&[("poly", [0, 0, 10, 100])]);
    let mut ed = doc.edit("triangle");
    let m1 = ed.layer("metal1");
    let points = [(0, 0), (100, 0), (0, 100)];
    let triangle = Polygon::new(points.map(|(x, y)| Point::new(x, y)).to_vec()).unwrap();
    ed.add_shape(cell, m1, Shape::Polygon(triangle)).unwrap();
    ed.commit();
    let tech = edu();
    let r = check(doc.library(), cell, &tech).unwrap();
    assert_eq!(r.unchecked, [tech.layer("metal1").unwrap()]);
    // The other layers are still checked.
    assert_eq!(of(&r, "poly.width").len(), 1);
    assert_eq!(r.violations.len(), 1);
}

#[test]
fn empty_cells_are_clean_and_units_must_match() {
    let tech = edu();
    assert!(run(&[]).is_clean(&tech));
    let mut doc = Document::new(Library::new("coarse", 100));
    let mut ed = doc.edit("cell");
    let cell = ed.create_cell("c").unwrap();
    ed.commit();
    assert!(matches!(
        check(doc.library(), cell, &tech),
        Err(DrcError::UnitsDiffer { .. })
    ));
}

#[test]
fn the_examples_are_clean() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "iclp") {
            let lib = iclp_io::native::load(&path).unwrap().library;
            let tech = iclp_tech::bundled(lib.technology().unwrap()).unwrap();
            for cell in lib.top_cells() {
                let r = check(&lib, cell, &tech).unwrap();
                assert_eq!(r, Report::default(), "{}", path.display());
            }
            seen += 1;
        }
    }
    assert!(seen >= 10);
}

#[test]
fn rules_on_derived_layers() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/my-tech.toml");
    let tech = Technology::from_toml(&std::fs::read_to_string(base).unwrap()).unwrap();
    assert!(tech.warnings.is_empty(), "{:?}", tech.warnings);
    let id = "contact.spacing.gate";
    let found = |shapes: Shapes| {
        let (doc, cell) = design(shapes);
        let report = check(doc.library(), cell, &tech).unwrap();
        for v in &report.violations {
            let w = what_happens(v, doc.library(), cell, &tech);
            assert!(w.is_some_and(|w| w.fails));
        }
        let at = tech.rules.iter().position(|r| r.id == id).unwrap();
        report
            .violations
            .iter()
            .filter(|v| v.rule == at)
            .map(|v| describe(v, &tech))
            .collect::<Vec<_>>()
    };
    // 2λ from a gate is too close, but 2λ from a poly wire is fine.
    let near_gate: Shapes = &[
        ("ndiff", [0, 0, 100, 40]),
        ("poly", [30, -20, 50, 60]),
        ("contact", [70, 10, 90, 30]),
        ("metal1", [60, 0, 100, 40]),
    ];
    assert_eq!(
        found(near_gate),
        ["contact is 0.2 µm (2λ) from gate; needs at least 0.3 µm (3λ)"]
    );
    let near_wire: Shapes = &[
        ("ndiff", [60, 0, 100, 40]),
        ("poly", [30, -20, 50, 60]),
        ("contact", [70, 10, 90, 30]),
        ("metal1", [60, 0, 100, 40]),
    ];
    assert!(found(near_wire).is_empty());
}
