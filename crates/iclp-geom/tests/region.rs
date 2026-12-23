// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]
use iclp_geom::*;
use proptest::prelude::*;

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

#[test]
fn overlapping_rects_merge() {
    let reg = Region::from_rects([r(0, 0, 10, 10), r(5, 5, 15, 15)]);
    assert_eq!(reg.area(), 100 + 100 - 25);
    assert_eq!(reg.bbox(), Some(r(0, 0, 15, 15)));
}

#[test]
fn abutting_rects_form_one_canonical_region() {
    let split = Region::from_rects([r(0, 0, 5, 10), r(5, 0, 10, 10)]);
    assert_eq!(split, Region::from_rect(r(0, 0, 10, 10)));
    assert_eq!(split.rects().count(), 1);
}

#[test]
fn boolean_ops_on_two_squares() {
    let a = Region::from_rect(r(0, 0, 10, 10));
    let b = Region::from_rect(r(5, 0, 15, 10));
    assert_eq!(a.intersection(&b), Region::from_rect(r(5, 0, 10, 10)));
    assert_eq!(a.difference(&b), Region::from_rect(r(0, 0, 5, 10)));
    assert_eq!(a.union(&b), Region::from_rect(r(0, 0, 15, 10)));
    assert_eq!(a.xor(&b).area(), 100);
}

#[test]
fn empty_region_behaves() {
    let e = Region::new();
    let a = Region::from_rect(r(0, 0, 4, 4));
    assert!(e.is_empty());
    assert_eq!(e.bbox(), None);
    assert_eq!(a.union(&e), a);
    assert!(a.intersection(&e).is_empty());
    assert!(e.sized(-3).is_empty());
    assert!(Region::from_rect(r(0, 0, 0, 10)).is_empty());
}

#[test]
fn sizing_grows_and_shrinks() {
    let a = Region::from_rect(r(0, 0, 10, 4));
    assert_eq!(a.sized(2), Region::from_rect(r(-2, -2, 12, 6)));
    assert_eq!(a.sized(-1), Region::from_rect(r(1, 1, 9, 3)));
    // A 4-wide line disappears when shrunk by 2: the basis of a minimum-width check.
    assert!(a.sized(-2).is_empty());
}

#[test]
fn shrink_of_l_shape_is_exact() {
    let l = Region::from_rects([r(0, 0, 10, 4), r(0, 0, 4, 10)]);
    let expect = Region::from_rects([r(1, 1, 9, 3), r(1, 1, 3, 9)]);
    assert_eq!(l.sized(-1), expect);
}

#[test]
fn transform_rotates_region() {
    let a = Region::from_rect(r(0, 0, 10, 2));
    let t = Transform::new(Orientation::R90, Point::new(0, 0));
    assert_eq!(a.transformed(&t), Region::from_rect(r(-2, 0, 0, 10)));
    assert_eq!(
        a.translated(Point::new(3, 4)),
        Region::from_rect(r(3, 4, 13, 6))
    );
}

// ---------- property tests against a brute-force grid ----------

const N: i64 = 12;

fn arb_rect() -> impl Strategy<Value = Rect> {
    (0..N, 0..N, 0..N, 0..N).prop_map(|(a, b, c, d)| Rect::new(a, b, c, d))
}

fn arb_rects() -> impl Strategy<Value = Vec<Rect>> {
    prop::collection::vec(arb_rect(), 0..6)
}

/// Unit cell (x, y) is covered if its centre lies in some rectangle.
fn grid(rects: &[Rect]) -> Vec<bool> {
    let mut g = vec![false; (N * N) as usize];
    for x in 0..N {
        for y in 0..N {
            g[(x * N + y) as usize] = rects
                .iter()
                .any(|r| r.x0 <= x && x < r.x1 && r.y0 <= y && y < r.y1);
        }
    }
    g
}

fn region_grid(reg: &Region) -> Vec<bool> {
    let mut g = vec![false; (N * N) as usize];
    for x in 0..N {
        for y in 0..N {
            g[(x * N + y) as usize] = reg.contains(Point::new(x, y));
        }
    }
    g
}

proptest! {
    #[test]
    fn from_rects_matches_grid(rs in arb_rects()) {
        let reg = Region::from_rects(rs.clone());
        let g = grid(&rs);
        prop_assert_eq!(region_grid(&reg), g.clone());
        prop_assert_eq!(reg.area(), g.iter().filter(|&&c| c).count() as i128);
    }

    #[test]
    fn booleans_match_grid(a in arb_rects(), b in arb_rects()) {
        let (ra, rb) = (Region::from_rects(a.clone()), Region::from_rects(b.clone()));
        let (ga, gb) = (grid(&a), grid(&b));
        let check = |reg: Region, f: fn(bool, bool) -> bool| {
            let want: Vec<bool> = ga.iter().zip(&gb).map(|(&x, &y)| f(x, y)).collect();
            region_grid(&reg) == want
        };
        prop_assert!(check(ra.union(&rb), |x, y| x || y));
        prop_assert!(check(ra.intersection(&rb), |x, y| x && y));
        prop_assert!(check(ra.difference(&rb), |x, y| x && !y));
        prop_assert!(check(ra.xor(&rb), |x, y| x != y));
    }

    #[test]
    fn representation_is_canonical(a in arb_rects()) {
        // Rebuilding from the region's own rectangles gives an identical region.
        let reg = Region::from_rects(a);
        prop_assert_eq!(Region::from_rects(reg.rects()), reg);
    }

    #[test]
    fn boolean_identities_hold(a in arb_rects(), b in arb_rects()) {
        let (ra, rb) = (Region::from_rects(a), Region::from_rects(b));
        prop_assert_eq!(ra.union(&rb), rb.union(&ra));
        prop_assert_eq!(ra.intersection(&rb), rb.intersection(&ra));
        prop_assert_eq!(ra.xor(&rb), ra.difference(&rb).union(&rb.difference(&ra)));
        prop_assert_eq!(
            ra.union(&rb).area() + ra.intersection(&rb).area(),
            ra.area() + rb.area()
        );
    }

    #[test]
    fn shrink_undoes_grow_of_single_rect(rect in arb_rect(), d in 1i64..4) {
        let reg = Region::from_rect(rect);
        prop_assert_eq!(reg.sized(d).sized(-d), reg);
    }

    #[test]
    fn grow_then_shrink_contains_original(a in arb_rects(), d in 1i64..4) {
        // Morphological closing is extensive: it never loses area.
        let reg = Region::from_rects(a);
        let closed = reg.sized(d).sized(-d);
        prop_assert!(reg.difference(&closed).is_empty());
    }

    #[test]
    fn shrink_then_grow_is_contained_in_original(a in arb_rects(), d in 1i64..4) {
        // Morphological opening is anti-extensive: it never adds area.
        let reg = Region::from_rects(a);
        let opened = reg.sized(-d).sized(d);
        prop_assert!(opened.difference(&reg).is_empty());
    }

    #[test]
    fn transform_preserves_area_and_round_trips(a in arb_rects(), oi in 0usize..8, dx in -20i64..20) {
        let reg = Region::from_rects(a);
        let t = Transform::new(Orientation::ALL[oi], Point::new(dx, 3));
        let moved = reg.transformed(&t);
        prop_assert_eq!(moved.area(), reg.area());
        prop_assert_eq!(moved.transformed(&t.inverse()), reg);
    }
}

#[test]
fn pieces_joined_by_an_edge_are_one_component() {
    let l = [r(0, 0, 10, 2), r(0, 2, 2, 10)];
    let reg = Region::from_rects(l.into_iter().chain([r(2, 2, 5, 5), r(20, 0, 30, 5)]));
    assert_eq!(reg.components().len(), 2);
    // Corner to corner is not joined.
    let reg = Region::from_rects([r(0, 0, 5, 5), r(5, 5, 9, 9)]);
    assert_eq!(reg.components().len(), 2);
}

#[test]
fn convex_corners_of_an_l_shape() {
    let reg = Region::from_rects([r(0, 0, 10, 2), r(0, 2, 2, 10)]);
    let mut corners = reg.convex_corners();
    corners.sort_by_key(|c| (c.0.x, c.0.y));
    let at = |x, y| Point::new(x, y);
    // Five corners stick out; (2, 2) points inwards.
    assert_eq!(
        corners,
        [
            (at(0, 0), (1, 1)),
            (at(0, 10), (1, -1)),
            (at(2, 10), (-1, -1)),
            (at(10, 0), (-1, 1)),
            (at(10, 2), (-1, -1)),
        ]
    );
}

proptest! {
    #[test]
    fn components_are_the_region_taken_apart(
        rects in prop::collection::vec((0i64..30, 0i64..30, 1i64..10, 1i64..10), 0..14)
    ) {
        let reg = Region::from_rects(rects.iter().map(|&(x, y, w, h)| r(x, y, x + w, y + h)));
        let parts = reg.components();
        prop_assert_eq!(parts.iter().map(Region::area).sum::<i128>(), reg.area());
        let all: Region = parts.iter().flat_map(|p| p.rects().collect::<Vec<_>>()).collect();
        prop_assert_eq!(&all, &reg);
        // Each part is in one piece, and no two share an edge: growing one by a
        // unit sideways or up never reaches another.
        for (i, p) in parts.iter().enumerate() {
            prop_assert_eq!(p.components().len(), 1);
            for q in &parts[i + 1..] {
                for d in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let moved = p.translated(Point::new(d.0, d.1));
                    prop_assert!(moved.intersection(q).is_empty());
                }
            }
        }
        prop_assert_eq!(reg.transposed().transposed(), reg);
    }
}

#[test]
fn outline_goes_once_round_the_edge() {
    // An L made of two overlapping boxes: 30 along each long side.
    let r = Region::from_rects([Rect::new(0, 0, 10, 30), Rect::new(0, 0, 30, 10)]);
    let length: i64 = r
        .outline()
        .iter()
        .map(|(a, b)| (b.x - a.x).abs() + (b.y - a.y).abs())
        .sum();
    assert_eq!(length, 120);
    assert!(Region::new().outline().is_empty());
}

#[test]
fn contours_are_closed_loops_of_corners() {
    let ell = Region::from_rects([Rect::new(0, 0, 10, 30), Rect::new(0, 0, 30, 10)]);
    assert_eq!(ell.contours().len(), 1);
    assert_eq!(ell.contours()[0].len(), 6, "only the real corners");

    let ring = Region::from_rect(Rect::new(0, 0, 30, 30))
        .difference(&Region::from_rect(Rect::new(10, 10, 20, 20)));
    let mut sizes: Vec<_> = ring.contours().iter().map(Vec::len).collect();
    sizes.sort();
    assert_eq!(sizes, [4, 4], "the edge and the hole");

    // Two squares that only touch at a corner. Filled by the even-odd rule,
    // the loops still cover both.
    let pair = Region::from_rects([Rect::new(0, 0, 10, 10), Rect::new(10, 10, 20, 20)]);
    let corners: usize = pair.contours().iter().map(Vec::len).sum();
    assert_eq!(corners, 8);
    assert!(Region::new().contours().is_empty());
}
