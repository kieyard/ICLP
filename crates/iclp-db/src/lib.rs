// SPDX-License-Identifier: GPL-2.0-or-later
//! The ICLP design database.
//!
//! A [`Library`] holds [`Cell`]s. A cell contains [`Shape`]s on layers and
//! [`Instance`]s of other cells, and [`Label`]s that name its wires, so designs form a hierarchy (a transistor
//! inside a gate inside an adder...). A cell can also have a [`Schematic`]: a drawing of
//! the circuit that its layout should be. Editing the master cell updates every
//! instance automatically, because instances only *refer* to it.
//!
//! The library is never changed directly. All edits go through a
//! [`Document`]: open an [`Editor`] transaction, make changes, and commit.
//! Every committed transaction can be undone and redone. An editor dropped
//! without committing rolls its changes back.
//!
//! ```
//! use iclp_db::{Document, Library, Shape};
//! use iclp_geom::Rect;
//!
//! let mut doc = Document::new(Library::new("demo", 1000));
//! let poly = doc.layer("poly");
//! let mut ed = doc.edit("Draw gate");
//! let inv = ed.create_cell("inverter").unwrap();
//! ed.add_shape(inv, poly, Shape::Rect(Rect::new(0, 0, 150, 1000))).unwrap();
//! ed.commit();
//!
//! assert_eq!(doc.library().cell(inv).unwrap().shape_count(), 1);
//! doc.undo();
//! assert!(doc.library().cell(inv).is_none());
//! ```

mod adopt;
mod bus;
mod cell;
mod copy;
mod edit;
mod label;
mod library;
mod pins;
mod schematic;
mod shape;

pub use bus::{MOST_WIRES, clean_wire_name, is_wire_name, short_name, wire_key, wire_names};
pub use cell::{Array, Cell, Generated, Instance};
pub use edit::{Change, Document, EditError, Editor};
pub use label::Label;
pub use library::{FlatShape, Library, NonManhattanShape};
pub use pins::Pin;
pub use schematic::{Schematic, SchematicPart, Segment, Symbol};
pub use shape::Shape;

/// Identifies a cell within a [`Library`]. Never reused, even after deletion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellId(pub(crate) u32);

/// Identifies a shape within its cell. Never reused within that cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShapeId(pub(crate) u64);

/// Identifies an instance within its parent cell. Never reused within that cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(pub(crate) u64);

/// Identifies a label within its cell. Never reused within that cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LabelId(pub(crate) u64);

/// Identifies a layer within a [`Library`]. Layers are interned by name with
/// [`Library::layer`]; their meaning (colour, rules, GDS numbers) comes from
/// the technology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId(pub(crate) u16);
