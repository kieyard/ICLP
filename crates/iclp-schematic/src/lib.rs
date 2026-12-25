// SPDX-License-Identifier: GPL-2.0-or-later
//! Schematics: what the symbols look like, what the wires join, and how they
//! are edited. The drawing itself is an [`iclp_db::Schematic`], which belongs
//! to a cell like its layout does.
//!
//! [`Wiring`] works out the circuit, which [`Wiring::netlist`] turns into
//! something that a layout can be compared with. [`Editor`] does the editing,
//! without any windows or pictures.

mod editor;
mod moving;
mod symbol;
mod wiring;

pub use editor::{Edit, Editor, Item, Tool};
pub use symbol::{Stroke, area, is_high, name_at, pins, strokes};
pub use wiring::{Net, Problem, Wiring};
