// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Area, Coord, Point};

/// An axis-aligned rectangle. Always normalised so that `x0 <= x1` and
/// `y0 <= y1`. A rectangle with zero width or height is *empty*: it has no
/// area, but still has a position (useful as a bounding box of a point).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    /// Left edge.
    pub x0: Coord,
    /// Bottom edge.
    pub y0: Coord,
    /// Right edge.
    pub x1: Coord,
    /// Top edge.
    pub y1: Coord,
}

impl Rect {
    /// Creates a rectangle from any two opposite corners' coordinates.
    pub fn new(xa: Coord, ya: Coord, xb: Coord, yb: Coord) -> Self {
        Rect {
            x0: xa.min(xb),
            y0: ya.min(yb),
            x1: xa.max(xb),
            y1: ya.max(yb),
        }
    }

    /// Creates a rectangle from two opposite corners.
    pub fn from_points(a: Point, b: Point) -> Self {
        Rect::new(a.x, a.y, b.x, b.y)
    }

    /// Width (x extent).
    pub fn width(&self) -> Coord {
        self.x1 - self.x0
    }

    /// Height (y extent).
    pub fn height(&self) -> Coord {
        self.y1 - self.y0
    }

    /// Area in square DBU.
    pub fn area(&self) -> Area {
        Area::from(self.width()) * Area::from(self.height())
    }

    /// True if the rectangle has zero area.
    pub fn is_empty(&self) -> bool {
        self.x0 == self.x1 || self.y0 == self.y1
    }

    /// Bottom-left corner.
    pub fn min(&self) -> Point {
        Point::new(self.x0, self.y0)
    }

    /// Top-right corner.
    pub fn max(&self) -> Point {
        Point::new(self.x1, self.y1)
    }

    /// True if the two rectangles share interior area (touching edges do not count).
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }

    /// True if the two closed rectangles meet at all, including touching edges or corners.
    pub fn touches(&self, o: &Rect) -> bool {
        self.x0 <= o.x1 && o.x0 <= self.x1 && self.y0 <= o.y1 && o.y0 <= self.y1
    }

    /// True if `o` lies entirely inside this rectangle (edges may coincide).
    pub fn contains_rect(&self, o: &Rect) -> bool {
        self.x0 <= o.x0 && o.x1 <= self.x1 && self.y0 <= o.y0 && o.y1 <= self.y1
    }

    /// True if the point lies inside or on the boundary.
    pub fn contains_point(&self, p: Point) -> bool {
        self.x0 <= p.x && p.x <= self.x1 && self.y0 <= p.y && p.y <= self.y1
    }

    /// The overlapping part of two rectangles, if they share interior area.
    pub fn intersection(&self, o: &Rect) -> Option<Rect> {
        self.overlaps(o).then(|| Rect {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        })
    }

    /// The smallest rectangle containing both.
    pub fn union_bbox(&self, o: &Rect) -> Rect {
        Rect {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    /// Moves the rectangle by `d`.
    pub fn translated(&self, d: Point) -> Rect {
        Rect {
            x0: self.x0 + d.x,
            y0: self.y0 + d.y,
            x1: self.x1 + d.x,
            y1: self.y1 + d.y,
        }
    }

    /// Grows the rectangle by `d` on every side (shrinks if `d` is negative).
    /// Returns `None` if shrinking would make it inside-out.
    pub fn expanded(&self, d: Coord) -> Option<Rect> {
        let r = Rect {
            x0: self.x0 - d,
            y0: self.y0 - d,
            x1: self.x1 + d,
            y1: self.y1 + d,
        };
        (r.x0 <= r.x1 && r.y0 <= r.y1).then_some(r)
    }

    /// The smallest rectangle containing all the points, or `None` if there are none.
    pub fn bounding<I: IntoIterator<Item = Point>>(points: I) -> Option<Rect> {
        let mut it = points.into_iter();
        let first = it.next()?;
        let mut r = Rect::from_points(first, first);
        for p in it {
            r = r.union_bbox(&Rect::from_points(p, p));
        }
        Some(r)
    }
}
