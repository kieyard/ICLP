// SPDX-License-Identifier: GPL-2.0-or-later
//! The native half of the `iclp` Python package (ADR-019).
//!
//! It wraps the headless crates, so a script can do what the app does: draw,
//! check, extract, compare, simulate and save. `python/iclp` is the other half,
//! which gives everything here its public name.
//!
//! - A `design::Design` is shared by the handles that came from it, such as
//!   `cell::Cell`. They hold an id, and look things up when they are asked.
//! - Numbers are in lambda if the technology has one and otherwise in
//!   micrometres, as in lessons and rules: see `units::Unit`.
//! - The design is behind a lock. Code that holds the lock never calls into
//!   Python, so it can't wait for a thread that is waiting for it.

mod cell;
mod circuit;
mod design;
mod parts;
mod problem;
mod region;
mod simulate;
mod units;

use pyo3::exceptions::{PyException, PyUserWarning};
use pyo3::prelude::*;
use std::ffi::CString;

pyo3::create_exception!(
    iclp,
    Error,
    PyException,
    "Something in a design that can't be done, with the reason."
);

/// A Python error from a message.
fn error(message: impl std::fmt::Display) -> PyErr {
    Error::new_err(message.to_string())
}

/// Shows a Python warning, which points at the line of the script.
fn warn(py: Python<'_>, message: &str) -> PyResult<()> {
    let text = CString::new(message.replace('\0', " "))?;
    PyErr::warn(py, &py.get_type::<PyUserWarning>(), &text, 1)
}

/// The native half of the `iclp` package. Use `import iclp`.
#[pymodule(gil_used = false)]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("Error", m.py().get_type::<Error>())?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(design::open, m)?)?;
    m.add_function(wrap_pyfunction!(design::technologies, m)?)?;
    m.add_function(wrap_pyfunction!(circuit::circuits, m)?)?;
    m.add_class::<design::Design>()?;
    m.add_class::<cell::Cell>()?;
    m.add_class::<parts::Shape>()?;
    m.add_class::<parts::Label>()?;
    m.add_class::<parts::Placed>()?;
    m.add_class::<region::Region>()?;
    m.add_class::<problem::Problem>()?;
    m.add_class::<circuit::Net>()?;
    m.add_class::<circuit::Transistor>()?;
    m.add_class::<circuit::Comparison>()?;
    m.add_class::<simulate::TruthTable>()?;
    m.add_class::<simulate::Speed>()?;
    m.add_class::<simulate::Simulator>()?;
    m.add_class::<simulate::Delay>()
}
