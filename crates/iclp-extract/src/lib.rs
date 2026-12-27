// SPDX-License-Identifier: GPL-2.0-or-later
//! Works out the circuit in a layout.
//!
//! So far that is its *nets*: everything joined together electrically is one
//! net, whichever layers it runs on. Shapes on one layer are joined if they
//! overlap or share an edge, and layers are joined by contacts and vias, as the
//! technology's `[[connect]]` entries say. Diffusion stops at a transistor's
//! gate.
//!
//! [`circuit`] also finds the transistors, wherever poly cuts diffusion in two,
//! and [`spice`] writes the result for circuit simulators. [`compare`] checks
//! that it is the circuit that was meant, which is called LVS: layout versus
//! schematic.
//!
//! ```
//! use iclp_db::{Document, Library, Shape};
//! use iclp_geom::{Point, Rect};
//!
//! let tech = iclp_tech::bundled("iclp-edu").unwrap();
//! let mut doc = Document::new(Library::new("demo", 1000));
//! let mut ed = doc.edit("draw");
//! let cell = ed.create_cell("top").unwrap();
//! for (layer, r) in [
//!     ("poly", Rect::new(0, 0, 400, 400)),
//!     ("contact", Rect::new(100, 100, 300, 300)),
//!     ("metal1", Rect::new(0, 0, 2000, 400)),
//! ] {
//!     let layer = ed.layer(layer);
//!     ed.add_shape(cell, layer, Shape::Rect(r)).unwrap();
//! }
//! ed.commit();
//!
//! let nets = iclp_extract::nets(doc.library(), cell, &tech);
//! assert_eq!(nets.len(), 1); // the contact joins the poly to the metal
//! assert_eq!(nets.at(Point::new(1900, 200)), [0]);
//! ```

mod devices;
mod inputs;
mod known;
mod lvs;
mod netlist;
mod nets;
mod processor;
mod section;
mod spice;

pub use devices::{BadGate, Circuit, Transistor, circuit};
pub use inputs::{Joins, inputs};
pub use known::{KNOWN, Known};
pub use lvs::{Comparison, Difference, Kind, Pairs, Wanted, compare};
pub use netlist::{Netlist, Part};
pub use nets::{Net, Nets, Problem, nets};
pub use processor::{CpuPart, CpuPartKind, left_out};
pub use section::{Block, Cut, Material, Section, section};
pub use spice::{net_names, spice};
