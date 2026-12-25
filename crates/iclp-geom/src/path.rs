// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Coord, Point, Rect, Region, Transform};

/// How a [`Path`] ends at its first and last points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PathEnd {
    /// The wire stops exactly at the end point (GDSII path type 0).
    #[default]
    Flush,
    /// The wire extends half its width past the end point (GDSII path type 2).
    Square,
}

/// A wire: a centre line with a width, as drawn by a wire/path tool.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Path {
    /// Centre-line vertices, at least two.
    pub points: Vec<Point>,
    /// Total wire width. Must be positive and even, so the half-width is a whole DBU.
    pub width: Coord,
    /// End style.
    pub end: PathEnd,
}

impl Path {
    /// Creates a path. Returns `None` if it has fewer than two points or the
    /// width is not a positive even number.
    pub fn new(points: Vec<Point>, width: Coord, end: PathEnd) -> Option<Self> {
        (points.len() >= 2 && width > 0 && width % 2 == 0).then_some(Path { points, width, end })
    }

    /// True if every segment is horizontal or vertical.
    pub fn is_manhattan(&self) -> bool {
        self.points
            .windows(2)
            .all(|w| w[0].x == w[1].x || w[0].y == w[1].y)
    }

    /// Bounding box of the drawn wire, including width and end extensions. With
    /// diagonal segments, it can be a little too big.
    pub fn bbox(&self) -> Rect {
        let exact = || self.rects().reduce(|a, b| a.union_bbox(&b));
        self.is_manhattan()
            .then(exact)
            .flatten()
            .unwrap_or_else(|| {
                let c = Rect::bounding(self.points.iter().copied()).expect("path has points");
                c.expanded(self.width / 2).expect("non-negative expansion")
            })
    }

    /// Applies a transform to the centre line.
    pub fn transformed(&self, t: &Transform) -> Path {
        Path {
            points: self.points.iter().map(|&p| t.apply(p)).collect(),
            width: self.width,
            end: self.end,
        }
    }

    /// The area covered by the wire. Interior corners are filled by extending
    /// each segment half a width past its joints. Returns `None` for paths with
    /// diagonal segments, which are not yet supported.
    pub fn to_region(&self) -> Option<Region> {
        self.is_manhattan()
            .then(|| Region::from_rects(self.rects()))
    }

    /// A rectangle for each segment of a Manhattan path.
    fn rects(&self) -> impl Iterator<Item = Rect> + '_ {
        let h = self.width / 2;
        let end_ext = match self.end {
            PathEnd::Flush => 0,
            PathEnd::Square => h,
        };
        let n = self.points.len() - 1;
        self.points
            .windows(2)
            .enumerate()
            .filter_map(move |(i, w)| {
                let (a, b) = (w[0], w[1]);
                if a == b {
                    return None;
                }
                let ext_a = if i == 0 { end_ext } else { h };
                let ext_b = if i == n - 1 { end_ext } else { h };
                Some(if a.y == b.y {
                    let (lo, hi, ext_lo, ext_hi) = if a.x < b.x {
                        (a.x, b.x, ext_a, ext_b)
                    } else {
                        (b.x, a.x, ext_b, ext_a)
                    };
                    Rect::new(lo - ext_lo, a.y - h, hi + ext_hi, a.y + h)
                } else {
                    let (lo, hi, ext_lo, ext_hi) = if a.y < b.y {
                        (a.y, b.y, ext_a, ext_b)
                    } else {
                        (b.y, a.y, ext_b, ext_a)
                    };
                    Rect::new(a.x - h, lo - ext_lo, a.x + h, hi + ext_hi)
                })
            })
    }
}
