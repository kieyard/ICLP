// SPDX-License-Identifier: GPL-2.0-or-later
//! The memories that a processor needs, as cells to place in a schematic.

use iclp_db::{CellId, Document, EditError, Library, Schematic, SchematicPart, Symbol};
use iclp_extract::CpuPartKind;
use iclp_geom::{Orientation, Point, Transform};

/// A design with only the two memories in it, and which cells they are.
/// `like` is the design that they will be used in.
///
/// There is nothing inside them but their pins, as ICLP plays them while a
/// program runs.
pub fn memories(like: &Library) -> Result<(Library, [CellId; 2]), EditError> {
    let mut lib = Library::new("memories", like.dbu_per_micron());
    if let Some(tech) = like.technology() {
        lib = lib.with_technology(tech);
    }
    let mut doc = Document::new(lib);
    let mut edit = doc.edit("Memories");
    let mut make = |kind: CpuPartKind| {
        let cell = edit.create_cell(kind.cell().unwrap_or("memory"))?;
        let mut s = Schematic::default();
        for (x, pins) in [0, 20].into_iter().zip(kind.pins()) {
            for (i, pin) in pins.iter().enumerate() {
                let at = Point::new(x, -4 * i as i64);
                s.parts.push(SchematicPart {
                    symbol: Symbol::Pin((*pin).to_owned()),
                    place: Transform::new(Orientation::R0, at),
                });
            }
        }
        edit.set_schematic(cell, Some(s))?;
        Ok(cell)
    };
    let out = [make(CpuPartKind::Program)?, make(CpuPartKind::Data)?];
    edit.commit();
    Ok((doc.into_library(), out))
}
