// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_geom::{Path, Polygon, Rect, Region, Transform};

/// A drawn shape on one layer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Shape {
    /// An axis-aligned rectangle (by far the most common shape in layout).
    Rect(Rect),
    /// A general polygon.
    Polygon(Polygon),
    /// A wire with a centre line and width.
    Path(Path),
}

impl Shape {
    /// Bounding box.
    pub fn bbox(&self) -> Rect {
        match self {
            Shape::Rect(r) => *r,
            Shape::Polygon(p) => p.bbox(),
            Shape::Path(p) => p.bbox(),
        }
    }

    /// The shape after applying a transform.
    pub fn transformed(&self, t: &Transform) -> Shape {
        match self {
            Shape::Rect(r) => Shape::Rect(t.apply_rect(r)),
            Shape::Polygon(p) => Shape::Polygon(p.transformed(t)),
            Shape::Path(p) => Shape::Path(p.transformed(t)),
        }
    }

    /// The covered area as a [`Region`], or `None` if the shape has diagonal
    /// edges (not yet supported by the region engine).
    pub fn to_region(&self) -> Option<Region> {
        match self {
            Shape::Rect(r) => Some(Region::from_rect(*r)),
            Shape::Polygon(p) => p.to_region(),
            Shape::Path(p) => p.to_region(),
        }
    }
}
