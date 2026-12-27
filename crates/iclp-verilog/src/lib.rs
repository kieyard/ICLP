// SPDX-License-Identifier: GPL-2.0-or-later
//! Structural Verilog: circuits as text, made of gates, transistors and other
//! modules.
//!
//! [`read`] takes a file apart, and [`Source::flatten`] puts one module of it
//! together, with everything that is inside. [`netlist`] goes on down to the
//! transistors, so that a layout can be compared with it. [`write()`] writes a
//! cell's schematic or layout.
//!
//! Verilog can also describe what a circuit *does*, with `always` and the like.
//! That has to be turned into gates first, which is what Yosys is for. The
//! reader says so where it finds any.

mod flat;
mod lex;
mod netlist;
mod parse;
mod simulate;
mod write;

use iclp_db::Library;
use iclp_extract::Netlist;
use iclp_tech::Technology;
use std::path::Path;

pub use flat::{Flat, Kind, Part};
pub use netlist::netlist;
pub use parse::{Direction, Gate, Source, read};
pub use simulate::{Model, simulate};
pub use write::write;

/// Whether a file should be Verilog, going by its name.
pub fn is_verilog(path: &Path) -> bool {
    let end = path.extension().and_then(|e| e.to_str());
    end.is_some_and(|e| ["v", "sv"].iter().any(|v| e.eq_ignore_ascii_case(v)))
}

/// Reads the circuit that a cell should be, from Verilog or from SPICE, down to
/// its transistors. If there are several modules or subcircuits, the one called
/// `name` is taken.
///
/// Modules that a Verilog file uses but doesn't have can be cells of the design,
/// or one of the [ready-made circuits](iclp_extract::KNOWN).
pub fn wanted(text: &str, name: &str, lib: &Library, tech: &Technology) -> Result<Netlist, String> {
    // Every module ends with it, and nothing in SPICE is called that.
    if !text.contains("endmodule") {
        return Netlist::from_spice(text, Some(name), tech);
    }
    let find = |name: &str| {
        let mut cells = lib.cells();
        let cell = cells.find(|(_, c)| c.name().eq_ignore_ascii_case(name))?;
        Some(iclp_schematic::netlist(lib, cell.0, tech))
    };
    netlist(text, Some(name), tech, &find)
}
