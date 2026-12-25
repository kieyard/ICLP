// SPDX-License-Identifier: GPL-2.0-or-later
//! Areas, for scripts that measure a layout or check it in their own way.

use crate::units::{Corners, Number, Unit, show};
use iclp_geom::{Coord, Point, Rect};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

/// An area of the chip: any number of pieces, with holes or without.
///
/// Get one from `cell.region("metal1")` or `design.region([(0, 0, 4, 2)])`.
/// Combine them with `a & b` (in both), `a | b` (in either), `a - b` (in `a`
/// but not in `b`) and `a ^ b` (in just one). A region never changes: each of
/// these gives a new one. `if region:` asks whether there is anything in it.
#[pyclass(frozen, eq, module = "iclp")]
#[derive(Clone, PartialEq)]
pub struct Region {
    pub area: iclp_geom::Region,
    pub unit: Unit,
}

impl Region {
    fn like(&self, area: iclp_geom::Region) -> Region {
        Region {
            area,
            unit: self.unit,
        }
    }

    /// The other region, if its numbers mean the same.
    fn same<'a>(&self, other: &'a Region) -> PyResult<&'a iclp_geom::Region> {
        match self.unit.per_micron == other.unit.per_micron {
            true => Ok(&other.area),
            false => Err(PyValueError::new_err(
                "these regions are from technologies with different smallest steps",
            )),
        }
    }

    /// What `f` does with a square of just under half of `d`: big enough to
    /// lose what is narrower than `d`, and small enough to keep what isn't. That
    /// needs half steps, so everything is twice as big for a moment.
    fn nearly_half(
        &self,
        d: Coord,
        f: impl Fn(&iclp_geom::Region, Coord) -> iclp_geom::Region,
    ) -> Region {
        let scaled = |r: Rect| Rect::new(r.x0 * 2, r.y0 * 2, r.x1 * 2, r.y1 * 2);
        let back = |r: Rect| Rect::new(r.x0 / 2, r.y0 / 2, r.x1 / 2, r.y1 / 2);
        let double = iclp_geom::Region::from_rects(self.area.rects().map(scaled));
        let out = f(&double, d - 1);
        self.like(iclp_geom::Region::from_rects(out.rects().map(back)))
    }
}

#[pymethods]
impl Region {
    fn __and__(&self, other: &Region) -> PyResult<Region> {
        Ok(self.like(self.area.intersection(self.same(other)?)))
    }

    fn __or__(&self, other: &Region) -> PyResult<Region> {
        Ok(self.like(self.area.union(self.same(other)?)))
    }

    fn __sub__(&self, other: &Region) -> PyResult<Region> {
        Ok(self.like(self.area.difference(self.same(other)?)))
    }

    fn __xor__(&self, other: &Region) -> PyResult<Region> {
        Ok(self.like(self.area.xor(self.same(other)?)))
    }

    fn __bool__(&self) -> bool {
        !self.area.is_empty()
    }

    fn __repr__(&self) -> String {
        match self.r#box() {
            None => "<Region: empty>".into(),
            Some(b) => format!("<Region: area {} in {}>", self.area(), show(&b)),
        }
    }

    /// How much it covers, in square units.
    #[getter]
    fn area(&self) -> Number {
        self.unit.area(self.area.area())
    }

    /// The smallest box around it, as `(x0, y0, x1, y1)`, or `None` if it is
    /// empty.
    #[getter]
    fn r#box(&self) -> Option<Corners> {
        self.area.bbox().map(|b| self.unit.corners(b))
    }

    /// Boxes that cover it without overlapping.
    fn boxes(&self) -> Vec<Corners> {
        self.area.rects().map(|r| self.unit.corners(r)).collect()
    }

    /// The same in database units, for the console of the app.
    fn _steps(&self) -> Vec<(i64, i64, i64, i64)> {
        let rects = self.area.rects();
        rects.map(|r| (r.x0, r.y0, r.x1, r.y1)).collect()
    }

    /// The separate pieces. Pieces that only touch at a corner are separate.
    fn pieces(&self) -> Vec<Region> {
        let all = self.area.components();
        all.into_iter().map(|r| self.like(r)).collect()
    }

    /// Whether a place is in it.
    fn contains(&self, x: f64, y: f64) -> PyResult<bool> {
        Ok(self.area.contains(self.unit.point((x, y))?))
    }

    /// The region with every edge moved out by `by`, or in if it is less than 0.
    fn grow(&self, py: Python<'_>, by: f64) -> PyResult<Region> {
        let by = self.unit.length(by)?;
        Ok(py.detach(|| self.like(self.area.sized(by))))
    }

    /// The region with every edge moved in by `by`. Parts that aren't more than
    /// twice as wide as that disappear.
    fn shrink(&self, py: Python<'_>, by: f64) -> PyResult<Region> {
        self.grow(py, -by)
    }

    /// The region moved right by `dx` and up by `dy`.
    fn moved(&self, dx: f64, dy: f64) -> PyResult<Region> {
        let by: Point = self.unit.point((dx, dy))?;
        Ok(self.like(self.area.translated(by)))
    }

    /// The parts that are narrower than `width`.
    fn narrower_than(&self, py: Python<'_>, width: f64) -> PyResult<Region> {
        let d = self.unit.size_of("width", width)?;
        Ok(py.detach(|| self.nearly_half(d, |r, d| r.difference(&r.sized(-d).sized(d)))))
    }

    /// The gaps that are narrower than `width`: between two pieces, or in a
    /// notch of one. It measures straight across, not from corner to corner.
    fn gaps_narrower_than(&self, py: Python<'_>, width: f64) -> PyResult<Region> {
        let d = self.unit.size_of("width", width)?;
        Ok(py.detach(|| self.nearly_half(d, |r, d| r.sized(d).sized(-d).difference(r))))
    }

    /// The pieces that share any area with `other`, whole.
    fn touching(&self, py: Python<'_>, other: &Region) -> PyResult<Region> {
        let other = self.same(other)?;
        let shares = |p: &iclp_geom::Region| !p.intersection(other).is_empty();
        Ok(py.detach(|| {
            let pieces = self.area.components().into_iter().filter(shares);
            let rects = pieces.flat_map(|p| p.rects().collect::<Vec<_>>());
            self.like(rects.collect())
        }))
    }
}
