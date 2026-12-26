// SPDX-License-Identifier: GPL-2.0-or-later
//! Real voltages and currents, worked out by ngspice.
//!
//! ngspice is a separate program that the user installs. [`Bench::deck`] writes
//! the circuit in a layout for it, together with what to put on the inputs,
//! [`Ngspice`] finds and runs it, and [`Curves`] has the result. [`changes`]
//! and [`thresholds`] measure that.
//!
//! What is left out: the resistance of the wires, and the capacitance between
//! one wire and another. Each wire has a capacitance to the silicon under it.

mod curves;
mod deck;
mod run;

pub use curves::{
    Change, Curves, Reading, Threshold, changes, readings, supplied, thresholds, unsettled,
};
pub use deck::{Bench, Drive, EDGE, Kind, LOAD_FF, STEP_NS, every_combination};
pub use run::{Ngspice, RunError};
