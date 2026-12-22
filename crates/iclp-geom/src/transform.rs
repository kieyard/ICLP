// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Coord, Point, Rect};

/// One of the eight orientations reachable with 90° rotations and mirroring.
///
/// Following the GDSII convention, a mirrored orientation reflects about the
/// x axis *first* and then rotates counter-clockwise. For example
/// [`Orientation::MXR90`] means "mirror in x, then rotate 90°".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Orientation {
    /// No rotation.
    #[default]
    R0,
    /// Rotate 90° counter-clockwise.
    R90,
    /// Rotate 180°.
    R180,
    /// Rotate 270° counter-clockwise.
    R270,
    /// Mirror about the x axis (y → −y).
    MX,
    /// Mirror about the x axis, then rotate 90°.
    MXR90,
    /// Mirror about the y axis (x → −x). Equivalent to MX then R180.
    MY,
    /// Mirror about the y axis, then rotate 90°. Equivalent to MX then R270.
    MYR90,
}

/// Row-major 2×2 integer matrix `[a, b, c, d]` meaning `x' = a·x + b·y`, `y' = c·x + d·y`.
type Matrix = [Coord; 4];

impl Orientation {
    /// All eight orientations.
    pub const ALL: [Orientation; 8] = [
        Orientation::R0,
        Orientation::R90,
        Orientation::R180,
        Orientation::R270,
        Orientation::MX,
        Orientation::MXR90,
        Orientation::MY,
        Orientation::MYR90,
    ];

    fn matrix(self) -> Matrix {
        match self {
            Orientation::R0 => [1, 0, 0, 1],
            Orientation::R90 => [0, -1, 1, 0],
            Orientation::R180 => [-1, 0, 0, -1],
            Orientation::R270 => [0, 1, -1, 0],
            Orientation::MX => [1, 0, 0, -1],
            Orientation::MXR90 => [0, 1, 1, 0],
            Orientation::MY => [-1, 0, 0, 1],
            Orientation::MYR90 => [0, -1, -1, 0],
        }
    }

    fn from_matrix(m: Matrix) -> Orientation {
        Orientation::ALL
            .into_iter()
            .find(|o| o.matrix() == m)
            .expect("product of orientation matrices is always an orientation")
    }

    /// True if this orientation includes a mirror (flips handedness).
    pub fn is_mirrored(self) -> bool {
        let [a, b, c, d] = self.matrix();
        a * d - b * c < 0
    }

    /// Applies the orientation to a point (about the origin).
    pub fn apply(self, p: Point) -> Point {
        let [a, b, c, d] = self.matrix();
        Point::new(a * p.x + b * p.y, c * p.x + d * p.y)
    }

    /// The orientation equivalent to applying `inner` first and then `self`.
    pub fn compose(self, inner: Orientation) -> Orientation {
        let [a, b, c, d] = self.matrix();
        let [e, f, g, h] = inner.matrix();
        Orientation::from_matrix([a * e + b * g, a * f + b * h, c * e + d * g, c * f + d * h])
    }

    /// The orientation that undoes this one.
    pub fn inverse(self) -> Orientation {
        // Orientation matrices are orthogonal, so the inverse is the transpose.
        let [a, b, c, d] = self.matrix();
        Orientation::from_matrix([a, c, b, d])
    }
}

/// An orientation followed by a translation: `p' = orient(p) + offset`.
///
/// This is how a cell instance is placed inside its parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Transform {
    /// Rotation/mirroring, applied first.
    pub orient: Orientation,
    /// Translation, applied second.
    pub offset: Point,
}

impl Transform {
    /// The identity transform.
    pub const IDENTITY: Transform = Transform {
        orient: Orientation::R0,
        offset: Point::ORIGIN,
    };

    /// Creates a transform.
    pub fn new(orient: Orientation, offset: Point) -> Self {
        Transform { orient, offset }
    }

    /// A pure translation.
    pub fn translate(dx: Coord, dy: Coord) -> Self {
        Transform::new(Orientation::R0, Point::new(dx, dy))
    }

    /// Applies the transform to a point.
    pub fn apply(&self, p: Point) -> Point {
        self.orient.apply(p) + self.offset
    }

    /// Applies the transform to a rectangle. Exact, because all orientations
    /// map axis-aligned rectangles to axis-aligned rectangles.
    pub fn apply_rect(&self, r: &Rect) -> Rect {
        Rect::from_points(self.apply(r.min()), self.apply(r.max()))
    }

    /// The transform equivalent to applying `inner` first and then `self`.
    ///
    /// Used to flatten hierarchy: an instance's transform composed with its
    /// parent's gives its placement in the grandparent.
    pub fn compose(&self, inner: &Transform) -> Transform {
        Transform {
            orient: self.orient.compose(inner.orient),
            offset: self.orient.apply(inner.offset) + self.offset,
        }
    }

    /// The transform that undoes this one.
    pub fn inverse(&self) -> Transform {
        let inv = self.orient.inverse();
        Transform {
            orient: inv,
            offset: -inv.apply(self.offset),
        }
    }
}
