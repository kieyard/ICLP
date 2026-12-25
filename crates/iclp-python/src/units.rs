// SPDX-License-Identifier: GPL-2.0-or-later
//! The numbers that scripts use.

use iclp_geom::{Area, Coord, Point, Rect};
use iclp_tech::Technology;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

/// The furthest that anything can be from the origin: what GDSII can hold.
const FURTHEST: f64 = i32::MAX as f64;

/// A number for Python: a whole one if it can be, as those are easier to read.
#[derive(Debug, Clone, Copy, PartialEq, IntoPyObject)]
pub enum Number {
    Whole(i64),
    Part(f64),
}

impl std::fmt::Display for Number {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Number::Whole(n) => n.fmt(f),
            Number::Part(n) => n.fmt(f),
        }
    }
}

impl From<f64> for Number {
    fn from(v: f64) -> Number {
        // Past this, not every whole number has an `f64`.
        match v.fract() == 0.0 && v.abs() < 9e15 {
            true => Number::Whole(v as i64),
            false => Number::Part(v),
        }
    }
}

/// A place, as `(x, y)`.
pub type At = (Number, Number);
/// A rectangle, as `(x0, y0, x1, y1)`.
pub type Corners = (Number, Number, Number, Number);

/// What 1 means in a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit {
    /// Its size, in database units.
    pub size: Coord,
    /// The database units in a micrometre.
    pub per_micron: u32,
    /// Its name: `lambda` or `um`.
    pub name: &'static str,
}

impl Unit {
    /// The unit that was asked for, or the usual one of a technology.
    pub fn new(wanted: Option<&str>, tech: &Technology) -> PyResult<Unit> {
        let per_micron = tech.dbu_per_micron;
        let lambda = tech.lambda.filter(|l| *l > 0).map(|size| Unit {
            size,
            per_micron,
            name: "lambda",
        });
        let um = Unit {
            size: Coord::from(per_micron),
            per_micron,
            name: "um",
        };
        match wanted {
            None => Ok(lambda.unwrap_or(um)),
            Some("um") => Ok(um),
            Some("lambda") => lambda.ok_or_else(|| {
                PyValueError::new_err(format!("{} has no lambda, so use \"um\"", tech.name))
            }),
            Some(other) => Err(PyValueError::new_err(format!(
                "the unit can be \"lambda\" or \"um\", not {other:?}"
            ))),
        }
    }

    /// A length from a script. It has to be a whole number of database units.
    pub fn length(&self, v: f64) -> PyResult<Coord> {
        let exact = v * self.size as f64;
        if !exact.is_finite() || exact.abs() > FURTHEST {
            return Err(PyValueError::new_err(format!("{v} is too big for a chip")));
        }
        let whole = exact.round();
        // Sums such as 0.1 + 0.2 are a little out, which is fine.
        if (whole - exact).abs() > 1e-3 {
            return Err(PyValueError::new_err(format!(
                "{v} {} isn't a whole number of steps of {} um, the smallest there is",
                self.name,
                1.0 / f64::from(self.per_micron)
            )));
        }
        Ok(whole as Coord)
    }

    /// A length that has to be more than nothing.
    pub fn size_of(&self, what: &str, v: f64) -> PyResult<Coord> {
        match self.length(v)? {
            d if d > 0 => Ok(d),
            _ => Err(PyValueError::new_err(format!(
                "the {what} has to be more than 0, not {v}"
            ))),
        }
    }

    pub fn point(&self, (x, y): (f64, f64)) -> PyResult<Point> {
        Ok(Point::new(self.length(x)?, self.length(y)?))
    }

    /// Opposite corners, in any order.
    pub fn rect(&self, (xa, ya, xb, yb): (f64, f64, f64, f64)) -> PyResult<Rect> {
        let r = Rect::from_points(self.point((xa, ya))?, self.point((xb, yb))?);
        match r.is_empty() {
            true => Err(PyValueError::new_err(format!(
                "a box from ({xa}, {ya}) to ({xb}, {yb}) has nothing in it"
            ))),
            false => Ok(r),
        }
    }

    pub fn number(&self, d: Coord) -> Number {
        self.real(d as f64)
    }

    /// A length that may be between two database units.
    pub fn real(&self, d: f64) -> Number {
        (d / self.size as f64).into()
    }

    pub fn area(&self, a: Area) -> Number {
        (a as f64 / (self.size as f64 * self.size as f64)).into()
    }

    pub fn at(&self, p: Point) -> At {
        (self.number(p.x), self.number(p.y))
    }

    pub fn corners(&self, r: Rect) -> Corners {
        let n = |v| self.number(v);
        (n(r.x0), n(r.y0), n(r.x1), n(r.y1))
    }
}

/// `(x0, y0, x1, y1)`, for messages.
pub fn show(c: &Corners) -> String {
    format!("({}, {}, {}, {})", c.0, c.1, c.2, c.3)
}
