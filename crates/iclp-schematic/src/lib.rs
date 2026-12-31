// SPDX-License-Identifier: GPL-2.0-or-later
//! Schematics: what the symbols look like, what the wires join, and how they
//! are edited. The drawing itself is an [`iclp_db::Schematic`], which belongs
//! to a cell like its layout does.
//!
//! [`Wiring`] works out what is joined, and [`circuit()`] the whole circuit with
//! the cells in it, which a layout can be compared with. [`Editor`] does the editing,
//! without any windows or pictures.

mod circuit;
mod editor;
mod memories;
mod moving;
mod start;
mod symbol;
mod wiring;

pub use circuit::{
    Drawn, Placed, circuit, insert, is_supply, laid_out, netlist, outdated, symbol_of, wires_inside,
};
pub use editor::{Edit, Editor, Item, Tool};
pub use memories::memories;
pub use start::{Piece, starting_layout};
pub use symbol::{Stroke, area, is_high, name_at, pin_names, pins, strokes, stubs};
pub use wiring::{Net, Problem, Wiring, share};
