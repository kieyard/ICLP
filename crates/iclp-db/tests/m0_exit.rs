// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]
//! Milestone 0 exit criteria (planning/07-roadmap.md): headless code creates
//! a hierarchical design, undoes and redoes it, and queries it spatially.
//!
//! The design is a real CMOS inverter drawn on the bundled `iclp-edu`
//! technology's layers, placed in a chain of four, two chains in a top cell.

use iclp_db::*;
use iclp_geom::{Orientation, Point, Rect, Region, Transform};
use iclp_tech::bundled;

/// Lambda in DBU for iclp-edu.
const L: i64 = 100;

fn lr(x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape::Rect(Rect::new(x0 * L, y0 * L, x1 * L, y1 * L))
}

struct Layers {
    nwell: LayerId,
    ndiff: LayerId,
    pdiff: LayerId,
    poly: LayerId,
    contact: LayerId,
    metal1: LayerId,
}

fn setup() -> (Document, Layers) {
    let tech = bundled("iclp-edu").unwrap();
    assert_eq!(tech.lambda, Some(L));
    let mut doc = Document::new(Library::new("m0", tech.dbu_per_micron));
    // Intern every technology layer, in palette order.
    for layer in &tech.layers {
        doc.layer(&layer.name);
    }
    let lib = doc.library();
    let get = |n: &str| lib.find_layer(n).unwrap();
    let layers = Layers {
        nwell: get("nwell"),
        ndiff: get("ndiff"),
        pdiff: get("pdiff"),
        poly: get("poly"),
        contact: get("contact"),
        metal1: get("metal1"),
    };
    (doc, layers)
}

/// Draws an inverter: NMOS (W=4λ) at the bottom, PMOS (W=8λ) in an n-well on
/// top, a shared vertical poly gate (L=2λ), contacts and metal1.
fn draw_inverter(ed: &mut Editor<'_>, l: &Layers) -> CellId {
    let inv = ed.create_cell("inv").unwrap();
    let shapes = [
        (l.ndiff, lr(2, 2, 14, 6)),
        (l.nwell, lr(-3, 13, 19, 31)),
        (l.pdiff, lr(2, 18, 14, 26)),
        (l.poly, lr(7, 0, 9, 28)),
        (l.contact, lr(3, 3, 5, 5)),
        (l.contact, lr(11, 3, 13, 5)),
        (l.contact, lr(3, 21, 5, 23)),
        (l.contact, lr(11, 21, 13, 23)),
        (l.metal1, lr(2, 2, 6, 6)),    // VSS connection
        (l.metal1, lr(2, 20, 6, 24)),  // VDD connection
        (l.metal1, lr(10, 2, 14, 24)), // output Y joins both drains
    ];
    for (layer, shape) in shapes {
        ed.add_shape(inv, layer, shape).unwrap();
    }
    inv
}

/// Transistor gates are where poly crosses diffusion: gate = poly AND (ndiff OR pdiff).
fn gate_region(lib: &Library, top: CellId, l: &Layers) -> Region {
    let poly = lib.region(top, l.poly).unwrap();
    let diff = lib
        .region(top, l.ndiff)
        .unwrap()
        .union(&lib.region(top, l.pdiff).unwrap());
    poly.intersection(&diff)
}

#[test]
fn milestone_0_exit_criteria() {
    let (mut doc, l) = setup();

    // 1. Draw the inverter.
    let mut ed = doc.edit("Draw inverter");
    let inv = draw_inverter(&mut ed, &l);
    ed.commit();
    let one_gate_area = gate_region(doc.library(), inv, &l).area();
    assert_eq!(
        one_gate_area,
        i128::from((2 * 4 + 2 * 8) * L * L),
        "NMOS 2λ×4λ + PMOS 2λ×8λ"
    );

    // 2. A chain of four inverters, alternate ones mirrored so they share edges.
    let mut ed = doc.edit("Build chain");
    let chain = ed.create_cell("chain4").unwrap();
    for i in 0..4 {
        let orient = if i % 2 == 0 {
            Orientation::R0
        } else {
            Orientation::MY
        };
        let x = if i % 2 == 0 {
            i * 24 * L
        } else {
            (i * 24 + 16) * L
        };
        ed.add_instance(
            chain,
            Instance::new(inv, Transform::new(orient, Point::new(x, 0))),
        )
        .unwrap();
    }
    ed.commit();

    // 3. A top cell with two chains, the second rotated 90°.
    let mut ed = doc.edit("Build top");
    let top = ed.create_cell("top").unwrap();
    ed.add_instance(top, Instance::new(chain, Transform::IDENTITY))
        .unwrap();
    ed.add_instance(
        top,
        Instance::new(
            chain,
            Transform::new(Orientation::R90, Point::new(0, 100 * L)),
        ),
    )
    .unwrap();
    ed.commit();

    let lib = doc.library();
    assert_eq!(lib.top_cells(), vec![top]);
    assert_eq!(lib.flat_shape_count(top), 8 * 11, "8 inverters × 11 shapes");
    let gates = gate_region(lib, top, &l);
    assert_eq!(
        gates.area(),
        8 * one_gate_area,
        "16 transistors, none merged"
    );

    // 4. Spatial query: find the poly gate of the first inverter in the rotated
    //    chain. Its gate was at x 7..9λ, y 0..28λ; rotated by 90° about the
    //    origin and moved up by 100λ, that is x -28..0λ, y 107..109λ.
    let probe = Rect::new(-20 * L, 107 * L + 10, -19 * L, 107 * L + 20);
    let hits = lib.query(top, l.poly, probe);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].cell, inv);
    assert_eq!(hits[0].path.len(), 2, "top → chain → inverter");
    assert_eq!(
        hits[0].shape.bbox(),
        Rect::new(-28 * L, 107 * L, 0, 109 * L)
    );
    // Nothing on metal1 there: the probe is on the poly between the transistors.
    assert!(lib.query(top, l.metal1, probe).is_empty());

    // 5. Undo everything, then redo everything.
    let before = (lib.flat_shape_count(top), gates.clone());
    assert_eq!(doc.undo().as_deref(), Some("Build top"));
    assert_eq!(doc.undo().as_deref(), Some("Build chain"));
    assert_eq!(doc.undo().as_deref(), Some("Draw inverter"));
    assert_eq!(doc.library().cells().count(), 0);
    assert!(!doc.can_undo());
    while doc.redo().is_some() {}
    let lib = doc.library();
    assert_eq!(
        (lib.flat_shape_count(top), gate_region(lib, top, &l)),
        before
    );

    // 6. Editing the master inverter changes all eight copies: lengthen the
    //    gate from 2λ to 3λ.
    let poly_id = lib
        .cell(inv)
        .unwrap()
        .shapes()
        .find(|(_, layer, _)| *layer == l.poly)
        .map(|(id, _, _)| id)
        .unwrap();
    let mut ed = doc.edit("Lengthen gate");
    ed.replace_shape(inv, poly_id, lr(7, 0, 10, 28)).unwrap();
    ed.commit();
    let longer = gate_region(doc.library(), top, &l).area();
    assert_eq!(longer, 8 * i128::from((3 * 4 + 3 * 8) * L * L));
    doc.undo();
    assert_eq!(gate_region(doc.library(), top, &l), before.1);
}

#[test]
fn large_array_queries_stay_local() {
    let (mut doc, l) = setup();
    let mut ed = doc.edit("Array");
    let inv = draw_inverter(&mut ed, &l);
    let top = ed.create_cell("array").unwrap();
    const N: i64 = 40;
    for row in 0..N {
        for col in 0..N {
            let t = Transform::translate(col * 24 * L, row * 40 * L);
            ed.add_instance(top, Instance::new(inv, t)).unwrap();
        }
    }
    ed.commit();
    let lib = doc.library();
    assert_eq!(lib.flat_shape_count(top), (N * N * 11) as u64);
    // A probe inside one inverter's NMOS diffusion finds exactly that diffusion.
    let probe = Rect::new(
        (17 * 24 + 3) * L,
        (23 * 40 + 3) * L,
        (17 * 24 + 4) * L,
        (23 * 40 + 4) * L,
    );
    let hits = lib.query(top, l.ndiff, probe);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].shape.bbox(),
        Rect::new(
            (17 * 24 + 2) * L,
            (23 * 40 + 2) * L,
            (17 * 24 + 14) * L,
            (23 * 40 + 6) * L
        )
    );
}
