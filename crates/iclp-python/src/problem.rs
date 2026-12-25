// SPDX-License-Identifier: GPL-2.0-or-later
//! What a check finds.

use crate::region::Region;
use crate::units::{Corners, show};
use pyo3::prelude::*;

/// Something that a check found.
///
/// `cell.check()` and `cell.circuit_problems()` give these, and your own checks
/// can make them too.
#[pyclass(frozen, module = "iclp")]
#[derive(Clone)]
pub struct Problem {
    /// The rule that is broken, such as `metal1.width`.
    #[pyo3(get)]
    pub rule: String,
    /// What is wrong.
    #[pyo3(get)]
    pub text: String,
    /// Why it matters.
    #[pyo3(get)]
    pub why: String,
    /// How to put it right.
    #[pyo3(get)]
    pub fix: String,
    /// Whether it is only advice, and not a mistake.
    #[pyo3(get)]
    pub advice: bool,
    /// Where it is, or `None`.
    #[pyo3(get, name = "where")]
    pub place: Option<Region>,
}

#[pymethods]
impl Problem {
    #[new]
    #[pyo3(signature = (rule, text, *, why="", fix="", advice=false, r#where=None))]
    fn new(
        rule: String,
        text: String,
        why: &str,
        fix: &str,
        advice: bool,
        r#where: Option<&Bound<'_, Region>>,
    ) -> Problem {
        Problem {
            rule,
            text,
            why: why.to_owned(),
            fix: fix.to_owned(),
            advice,
            place: r#where.map(|r| r.get().clone()),
        }
    }

    /// The smallest box around it, as `(x0, y0, x1, y1)`, or `None`.
    #[getter]
    fn r#box(&self) -> Option<Corners> {
        let place = self.place.as_ref()?;
        place.area.bbox().map(|b| place.unit.corners(b))
    }

    fn __str__(&self) -> String {
        match self.r#box() {
            Some(b) => format!("{}: {} At {}.", self.rule, self.text, show(&b)),
            None => format!("{}: {}", self.rule, self.text),
        }
    }

    fn __repr__(&self) -> String {
        format!("<Problem {self}>", self = self.__str__())
    }
}
