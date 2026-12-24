// SPDX-License-Identifier: GPL-2.0-or-later
//! Cuts through layouts, compared with the layouts themselves.

use iclp_db::{CellId, Document, Library, Shape};
use iclp_extract::{Block, Cut, Material, Section, section};
use iclp_geom::{Point, Rect, Region};
use iclp_tech::{LayerIndex, Technology};
use proptest::prelude::*;

fn edu() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

/// A cell with these rectangles, in lambda.
fn draw(shapes: &[(&str, [i64; 4])]) -> (Library, CellId) {
    let mut doc = Document::new(Library::new("t", 1000));
    let mut ed = doc.edit("Draw");
    let cell = ed.create_cell("top").unwrap();
    for (layer, r) in shapes {
        let [x0, y0, x1, y1] = r.map(|v| v * 100);
        let l = ed.layer(layer);
        ed.add_shape(cell, l, Shape::Rect(Rect::new(x0, y0, x1, y1)))
            .unwrap();
    }
    ed.commit();
    (doc.into_library(), cell)
}

fn level(y: i64, from: i64, to: i64) -> Cut {
    Cut::between(
        Point::new(from * 100, y * 100),
        Point::new(to * 100, y * 100),
    )
    .unwrap()
}

/// The blocks by name, with places in lambda and heights in database units.
fn blocks(s: &Section, tech: &Technology) -> Vec<(String, [i64; 2], [i64; 2])> {
    let name = |b: &Block| match b.material {
        Material::Layer(l) => tech.layer_name(l).to_owned(),
        other => format!("{other:?}").split('(').next().unwrap().to_owned(),
    };
    let all = s.blocks.iter();
    all.map(|b| (name(b), [b.from / 100, b.to / 100], [b.bottom, b.top]))
        .collect()
}

#[test]
fn a_transistor_from_the_side() {
    let tech = edu();
    let (lib, cell) = draw(&[
        ("ndiff", [0, 0, 12, 8]),
        ("poly", [5, -2, 7, 10]),
        ("contact", [1, 3, 3, 5]),
        ("metal1", [0, 2, 4, 6]),
    ]);
    let s = section(&lib, cell, &tech, level(4, -2, 14));
    let at = |n: &str, a, b, low, high| (n.to_owned(), [a, b], [low, high]);
    assert_eq!(
        blocks(&s, &tech),
        [
            at("Trench", -2, 0, -300, 0),
            at("Trench", 12, 14, -300, 0),
            at("ndiff", 0, 5, -150, 0),
            at("ndiff", 7, 12, -150, 0),
            at("Channel", 5, 7, -150, 0),
            at("GateOxide", 5, 7, 0, 20),
            at("poly", 5, 7, 20, 220),
            at("metal1", 0, 4, 600, 900),
            at("contact", 1, 3, 0, 600),
        ]
    );
    assert_eq!(s.heights, (-300, 900));
    // Past the end of the diffusion there is only poly on glass.
    let s = section(&lib, cell, &tech, level(9, 4, 8));
    assert_eq!(
        blocks(&s, &tech),
        [at("Trench", 4, 8, -300, 0), at("poly", 5, 7, 20, 220)]
    );
}

#[test]
fn holes_stop_at_what_they_land_on() {
    let tech = edu();
    let (lib, cell) = draw(&[
        ("ndiff", [0, 0, 10, 4]),
        ("poly", [6, 0, 10, 4]),
        // Half on diffusion and half on poly, on poly, and on nothing.
        ("contact", [5, 1, 7, 3]),
        ("contact", [8, 1, 9, 3]),
        ("contact", [20, 1, 22, 3]),
        ("via1", [30, 1, 32, 3]),
    ]);
    let s = section(&lib, cell, &tech, level(2, 0, 40));
    let holes: Vec<_> = blocks(&s, &tech)
        .into_iter()
        .filter(|b| b.0 == "contact" || b.0 == "via1")
        .map(|b| (b.1, b.2))
        .collect();
    assert_eq!(
        holes,
        [
            ([5, 6], [0, 600]),
            ([6, 7], [220, 600]),
            ([8, 9], [220, 600]),
            ([20, 22], [0, 600]),
            // Nothing stops it on the way down.
            ([30, 32], [0, 1300]),
        ]
    );
}

#[test]
fn a_cut_is_level_or_upright() {
    let p = |x, y| Point::new(x, y);
    let c = Cut::between(p(10, 20), p(0, 25)).unwrap();
    assert_eq!((c.upright, c.at, c.from, c.to), (false, 20, 0, 10));
    assert_eq!((c.point(3), c.along(p(3, 99))), (p(3, 20), 3));
    let c = Cut::between(p(10, 20), p(12, 90)).unwrap();
    assert_eq!((c.upright, c.at, c.from, c.to), (true, 10, 20, 90));
    assert_eq!((c.point(30), c.along(p(99, 30))), (p(10, 30), 30));
    assert_eq!(Cut::between(p(1, 1), p(1, 1)), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// At every place along the cut, the blocks are what is drawn there.
    #[test]
    fn the_slice_matches_the_layout(
        shapes in proptest::collection::vec(
            (0usize..9, 0i64..20, 0i64..20, 1i64..12, 1i64..12), 0..25),
        upright in any::<bool>(),
        at in 0i64..30,
    ) {
        let tech = edu();
        let shapes: Vec<(&str, [i64; 4])> = shapes
            .iter()
            .map(|&(l, x, y, w, h)| (tech.layers[l].name.as_str(), [x, y, x + w, y + h]))
            .collect();
        let (lib, cell) = draw(&shapes);
        let cut = Cut { upright, at: at * 100, from: -100, to: 3300 };
        let s = section(&lib, cell, &tech, cut);
        let regions: Vec<Region> = tech
            .layers
            .iter()
            .map(|l| lib.find_layer(&l.name).map_or(Region::new(), |id| lib.region(cell, id).unwrap()))
            .collect();
        for along in (-50..3300).step_by(100) {
            let p = cut.point(along);
            let has = |material| {
                let n = s.blocks.iter().filter(|b| {
                    b.material == material && b.from <= along && along < b.to
                }).count();
                assert!(n <= 1, "{material:?} is there twice");
                n == 1
            };
            let drawn = |name: &str| regions[tech.layer(name).unwrap().0].contains(p);
            let mut active = false;
            for (i, l) in tech.layers.iter().enumerate() {
                let i = LayerIndex(i);
                let here = regions[i.0].contains(p);
                let cut = l.cut_by.is_some() && drawn("poly");
                prop_assert_eq!(has(Material::Layer(i)), here && !cut, "{} at {}", l.name, along);
                prop_assert_eq!(has(Material::Channel(i)), here && cut);
                active |= here && ["ndiff", "pdiff", "tap"].contains(&l.name.as_str());
            }
            prop_assert_eq!(has(Material::Trench), !active);
            prop_assert_eq!(has(Material::GateOxide), active && drawn("poly"));
        }
        for b in &s.blocks {
            prop_assert!(b.from < b.to && b.bottom < b.top);
        }
    }
}
