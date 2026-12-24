// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Area, Point, Rect, Region, Transform};

/// A simple polygon given by its vertices in order (either winding).
/// The closing edge from the last vertex back to the first is implicit.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Polygon {
    points: Vec<Point>,
}

impl Polygon {
    /// Creates a polygon. Consecutive duplicate vertices are removed. Returns
    /// `None` if fewer than three distinct vertices remain.
    pub fn new(points: Vec<Point>) -> Option<Self> {
        let mut pts: Vec<Point> = Vec::with_capacity(points.len());
        for p in points {
            if pts.last() != Some(&p) {
                pts.push(p);
            }
        }
        while pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
        }
        (pts.len() >= 3).then_some(Polygon { points: pts })
    }

    /// The polygon covering a rectangle (counter-clockwise from bottom-left).
    pub fn from_rect(r: &Rect) -> Self {
        Polygon {
            points: vec![
                Point::new(r.x0, r.y0),
                Point::new(r.x1, r.y0),
                Point::new(r.x1, r.y1),
                Point::new(r.x0, r.y1),
            ],
        }
    }

    /// The vertices.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Iterates over the edges as (start, end) pairs, including the closing edge.
    pub fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let n = self.points.len();
        (0..n).map(move |i| (self.points[i], self.points[(i + 1) % n]))
    }

    /// Bounding box.
    pub fn bbox(&self) -> Rect {
        Rect::bounding(self.points.iter().copied()).expect("polygon has at least three points")
    }

    /// Unsigned area (shoelace formula).
    pub fn area(&self) -> Area {
        let twice: Area = self
            .edges()
            .map(|(a, b)| Area::from(a.x) * Area::from(b.y) - Area::from(b.x) * Area::from(a.y))
            .sum();
        twice.abs() / 2
    }

    /// True if every edge is horizontal or vertical.
    pub fn is_manhattan(&self) -> bool {
        self.edges().all(|(a, b)| a.x == b.x || a.y == b.y)
    }

    /// The same area without corners in the middle of a straight edge, and
    /// without edges that go back over themselves. `None` if nothing is left.
    /// Only for polygons whose edges are horizontal or vertical.
    pub fn simplified(&self) -> Option<Polygon> {
        let mut points = self.points.clone();
        let straight = |a: Point, b: Point, c: Point| {
            a == b || (a.x == b.x && b.x == c.x) || (a.y == b.y && b.y == c.y)
        };
        loop {
            let n = points.len();
            if n < 4 {
                return None;
            }
            let extra =
                (0..n).find(|&i| straight(points[(i + n - 1) % n], points[i], points[(i + 1) % n]));
            match extra {
                Some(i) => points.remove(i),
                None => return Some(Polygon { points }),
            };
        }
    }

    /// True if no two edges cross or touch, apart from neighbours at the corner
    /// they share. Only for simplified polygons whose edges are horizontal or
    /// vertical.
    pub fn is_simple(&self) -> bool {
        let edges: Vec<Rect> = self.edges().map(|(a, b)| Rect::from_points(a, b)).collect();
        let n = edges.len();
        (0..n).all(|i| {
            (i + 2..n)
                .filter(|&j| !(i == 0 && j == n - 1))
                .all(|j| !edges[i].touches(&edges[j]))
        })
    }

    /// Applies a transform to every vertex.
    pub fn transformed(&self, t: &Transform) -> Polygon {
        Polygon {
            points: self.points.iter().map(|&p| t.apply(p)).collect(),
        }
    }

    /// Converts a Manhattan polygon into a [`Region`] (even-odd fill).
    /// Returns `None` for polygons with diagonal edges, which are not yet supported.
    pub fn to_region(&self) -> Option<Region> {
        self.is_manhattan()
            .then(|| Region::from_manhattan_polygon(self))
    }
}
