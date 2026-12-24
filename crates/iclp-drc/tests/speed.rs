// SPDX-License-Identifier: GPL-2.0-or-later
//! How long checks take. Run with
//! `cargo test --release -p iclp-drc --test speed -- --ignored --nocapture`.
#![allow(missing_docs)]

use iclp_db::{Array, CellId, Document, Instance, Shape};
use iclp_drc::{Memory, check, check_again};
use iclp_geom::{Point, Rect, Transform};
use std::time::Instant;

/// 8-bit adders, `side` by `side`, of 256 transistors each.
fn adders(side: u32) -> (Document, CellId) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/adder8.iclp");
    let mut doc = Document::new(iclp_io::native::load(path.as_ref()).unwrap().library);
    let adder = doc.library().find_cell("adder8").unwrap();
    let mut ed = doc.edit("place");
    let top = ed.create_cell("many").unwrap();
    let mut placed = Instance::new(adder, Transform::IDENTITY);
    placed.array = Array::new(side, side, Point::new(70_000, 60_000));
    ed.add_instance(top, placed).unwrap();
    ed.commit();
    (doc, top)
}

#[test]
#[ignore = "takes a while, and is only useful in a release build"]
fn speed() {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    for side in [4, 8, 16] {
        let (mut doc, top) = adders(side);
        let mut memory = Memory::default();
        let mut time = |doc: &Document| {
            let start = Instant::now();
            let report = check_again(&mut memory, doc.library(), top, &tech).unwrap();
            (start.elapsed(), report)
        };
        let (first, report) = time(&doc);
        assert!(report.violations.is_empty());
        let mut ed = doc.edit("a wire that is too thin");
        let metal = ed.layer("metal1");
        let r = Rect::new(66_000, 1000, 66_200, 9000);
        ed.add_shape(top, metal, Shape::Rect(r)).unwrap();
        ed.commit();
        let (again, report) = time(&doc);
        assert_eq!(report, check(doc.library(), top, &tech).unwrap());
        assert!(!report.violations.is_empty());
        println!(
            "{:6} transistors: {first:?}, then {again:?} after a small change",
            side * side * 256
        );
    }
}
