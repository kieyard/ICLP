// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]
use iclp_geom::*;

#[test]
fn rect_is_normalised_and_measured() {
    let r = Rect::new(10, 20, 0, 5);
    assert_eq!((r.x0, r.y0, r.x1, r.y1), (0, 5, 10, 20));
    assert_eq!((r.width(), r.height(), r.area()), (10, 15, 150));
    assert!(Rect::new(0, 0, 0, 10).is_empty());
}

#[test]
fn touching_rects_touch_but_do_not_overlap() {
    let a = Rect::new(0, 0, 10, 10);
    let b = Rect::new(10, 0, 20, 10);
    assert!(a.touches(&b));
    assert!(!a.overlaps(&b));
    assert_eq!(a.intersection(&b), None);
    assert_eq!(
        a.intersection(&Rect::new(5, 5, 15, 15)),
        Some(Rect::new(5, 5, 10, 10))
    );
}

#[test]
fn orientations_map_points_as_documented() {
    let p = Point::new(2, 1);
    let expect = [
        (Orientation::R0, (2, 1)),
        (Orientation::R90, (-1, 2)),
        (Orientation::R180, (-2, -1)),
        (Orientation::R270, (1, -2)),
        (Orientation::MX, (2, -1)),
        (Orientation::MXR90, (1, 2)),
        (Orientation::MY, (-2, 1)),
        (Orientation::MYR90, (-1, -2)),
    ];
    for (o, (x, y)) in expect {
        assert_eq!(o.apply(p), Point::new(x, y), "{o:?}");
    }
}

#[test]
fn mirrored_orientations_are_reported() {
    use Orientation::*;
    for o in [R0, R90, R180, R270] {
        assert!(!o.is_mirrored());
    }
    for o in [MX, MXR90, MY, MYR90] {
        assert!(o.is_mirrored());
    }
}

#[test]
fn orientation_composition_and_inverse_are_consistent() {
    let p = Point::new(3, 7);
    for a in Orientation::ALL {
        assert_eq!(a.compose(a.inverse()), Orientation::R0);
        for b in Orientation::ALL {
            assert_eq!(a.compose(b).apply(p), a.apply(b.apply(p)));
        }
    }
}

#[test]
fn transform_composition_and_inverse_are_consistent() {
    let p = Point::new(-4, 9);
    for (i, a) in Orientation::ALL.into_iter().enumerate() {
        for b in Orientation::ALL {
            let ta = Transform::new(a, Point::new(100, -30 * i as i64));
            let tb = Transform::new(b, Point::new(7, 11));
            assert_eq!(ta.compose(&tb).apply(p), ta.apply(tb.apply(p)));
            assert_eq!(ta.inverse().apply(ta.apply(p)), p);
        }
    }
}

#[test]
fn transformed_rect_matches_transformed_corners() {
    let r = Rect::new(1, 2, 5, 9);
    for o in Orientation::ALL {
        let t = Transform::new(o, Point::new(10, 20));
        let tr = t.apply_rect(&r);
        assert_eq!(tr.area(), r.area());
        let corners = [
            r.min(),
            r.max(),
            Point::new(r.x0, r.y1),
            Point::new(r.x1, r.y0),
        ];
        assert_eq!(Rect::bounding(corners.map(|c| t.apply(c))), Some(tr));
    }
}

#[test]
fn polygon_area_and_manhattan_check() {
    // An L shape: 10x10 square with a 5x5 bite out of the top-right corner.
    let l = Polygon::new(vec![
        Point::new(0, 0),
        Point::new(10, 0),
        Point::new(10, 5),
        Point::new(5, 5),
        Point::new(5, 10),
        Point::new(0, 10),
    ])
    .unwrap();
    assert_eq!(l.area(), 75);
    assert!(l.is_manhattan());
    let region = l.to_region().unwrap();
    assert_eq!(region.area(), 75);
    assert!(region.contains(Point::new(2, 8)));
    assert!(!region.contains(Point::new(8, 8)));

    let tri = Polygon::new(vec![Point::new(0, 0), Point::new(10, 0), Point::new(0, 10)]).unwrap();
    assert!(!tri.is_manhattan());
    assert_eq!(tri.area(), 50);
    assert!(tri.to_region().is_none());
}

#[test]
fn polygon_rejects_degenerate_input() {
    assert!(Polygon::new(vec![Point::new(0, 0), Point::new(1, 1)]).is_none());
    let closed = Polygon::new(vec![
        Point::new(0, 0),
        Point::new(4, 0),
        Point::new(4, 4),
        Point::new(0, 0),
    ])
    .unwrap();
    assert_eq!(closed.points().len(), 3);
}

#[test]
fn polygon_region_matches_rect_for_either_winding() {
    let r = Rect::new(0, 0, 30, 20);
    let ccw = Polygon::from_rect(&r);
    let cw = Polygon::new(ccw.points().iter().rev().copied().collect()).unwrap();
    assert_eq!(ccw.to_region(), Some(Region::from_rect(r)));
    assert_eq!(cw.to_region(), Some(Region::from_rect(r)));
}

#[test]
fn path_corners_are_filled_and_ends_respected() {
    // An L-shaped wire, width 4, from (0,0) to (20,0) to (20,20).
    let pts = vec![Point::new(0, 0), Point::new(20, 0), Point::new(20, 20)];
    let flush = Path::new(pts.clone(), 4, PathEnd::Flush)
        .unwrap()
        .to_region()
        .unwrap();
    // Horizontal leg 0..22 x -2..2 plus vertical leg 18..22 x -2..20, overlapping 4x4.
    assert_eq!(flush.area(), 22 * 4 + 4 * 22 - 4 * 4);
    assert!(flush.contains(Point::new(21, -2)), "outer corner is filled");
    assert!(
        !flush.contains(Point::new(-1, 0)),
        "flush end stops at the point"
    );

    let square = Path::new(pts, 4, PathEnd::Square)
        .unwrap()
        .to_region()
        .unwrap();
    assert!(
        square.contains(Point::new(-2, 0)),
        "square end extends half a width"
    );
    assert_eq!(square.area(), flush.area() + 2 * (2 * 4));
}

#[test]
fn path_bbox_is_exact() {
    // A U with ends on the outside, which stick out in different directions.
    let points = [(0, 0), (0, 20), (10, 20), (10, 6)];
    let points: Vec<Point> = points.iter().map(|p| Point::new(p.0, p.1)).collect();
    for end in [PathEnd::Flush, PathEnd::Square] {
        for n in 2..=points.len() {
            let p = Path::new(points[..n].to_vec(), 4, end).unwrap();
            assert_eq!(Some(p.bbox()), p.to_region().unwrap().bbox());
        }
    }
    let flush = Path::new(points[..2].to_vec(), 4, PathEnd::Flush).unwrap();
    assert_eq!(flush.bbox(), Rect::new(-2, 0, 2, 20));
}

#[test]
fn path_requires_even_positive_width() {
    let pts = vec![Point::new(0, 0), Point::new(10, 0)];
    assert!(Path::new(pts.clone(), 3, PathEnd::Flush).is_none());
    assert!(Path::new(pts.clone(), 0, PathEnd::Flush).is_none());
    assert!(Path::new(vec![Point::new(0, 0)], 2, PathEnd::Flush).is_none());
    assert!(Path::new(pts, 2, PathEnd::Flush).is_some());
}

#[test]
fn polygons_lose_corners_that_do_nothing() {
    let poly = |points: &[(i64, i64)]| {
        Polygon::new(points.iter().map(|&(x, y)| Point::new(x, y)).collect()).unwrap()
    };
    // A corner half way along an edge, and one that starts half way along too.
    let square = poly(&[(5, 0), (10, 0), (10, 4), (10, 10), (0, 10), (0, 0)]);
    let tidy = square.simplified().unwrap();
    assert_eq!(tidy.points().len(), 4);
    assert!(tidy.is_simple());
    assert_eq!(tidy.to_region(), square.to_region());
    // An edge that goes out and back.
    let spike = poly(&[(0, 0), (10, 0), (10, 10), (15, 10), (0, 10)]);
    assert_eq!(spike.simplified().unwrap().bbox(), Rect::new(0, 0, 10, 10));
    assert_eq!(poly(&[(0, 0), (10, 0), (20, 0)]).simplified(), None);
    // A figure of eight, and two squares that share a corner.
    let eight = [(0, 0), (4, 0), (4, 4), (2, 4), (2, -4), (0, -4)];
    assert!(!poly(&eight).is_simple());
    let corner = [(0, 0), (2, 0), (2, 4), (4, 4), (4, 2), (0, 2)];
    assert!(!poly(&corner).is_simple());
}
