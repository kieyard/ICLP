// SPDX-License-Identifier: GPL-2.0-or-later
//! Geometry for ICLP.
//!
//! All coordinates are integers in *database units* (DBU). By convention one
//! DBU is one nanometre, matching GDSII. Floating-point coordinates are never
//! used: they drift when shapes are moved, scaled or saved.
//!
//! The crate provides:
//! - [`Point`], [`Rect`], [`Polygon`] and [`Path`] primitives,
//! - [`Transform`]: translation plus the eight 90°-rotation/mirror
//!   [`Orientation`]s used by layout hierarchies,
//! - [`Region`]: a canonical set of Manhattan (axis-aligned) areas with boolean
//!   operations (union, intersection, difference, xor) and sizing. This is the
//!   foundation of design rule checking and extraction.

mod path;
mod point;
mod polygon;
mod rect;
mod region;
mod transform;

pub use path::{Path, PathEnd};
pub use point::Point;
pub use polygon::Polygon;
pub use rect::Rect;
pub use region::Region;
pub use transform::{Orientation, Transform};

/// A coordinate in database units (1 DBU = 1 nm by convention).
pub type Coord = i64;

/// An area in square database units. Wider than [`Coord`] so that products of
/// two coordinates can never overflow.
pub type Area = i128;
