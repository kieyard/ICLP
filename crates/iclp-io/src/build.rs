// SPDX-License-Identifier: GPL-2.0-or-later
//! Turns a flat, name-based description of a design (what every file format
//! stores) into a [`Library`].

use crate::Error;
use iclp_db::{
    Array, CellId, Document, Generated, Instance, Label, Library, Schematic, SchematicPart,
    Segment, Shape, Symbol,
};
use iclp_geom::{Point, Polygon, Transform};
use std::collections::HashMap;

/// A cell as read from a file: everything refers to other cells and layers
/// by name.
#[derive(Debug, Default)]
pub(crate) struct RawCell {
    pub name: String,
    pub shapes: Vec<(String, Shape)>,
    pub instances: Vec<RawInstance>,
    pub labels: Vec<RawLabel>,
    pub generated: Option<Generated>,
    pub symbols: Vec<(RawSymbol, Transform)>,
    pub wires: Vec<Segment>,
}

/// A symbol of a schematic.
#[derive(Debug)]
pub(crate) enum RawSymbol {
    Cell {
        cell: String,
        left: Vec<String>,
        right: Vec<String>,
        copies: u32,
    },
    Other(Symbol),
}

#[derive(Debug)]
pub(crate) struct RawLabel {
    pub layer: String,
    pub text: String,
    pub at: Point,
    pub pin: bool,
}

#[derive(Debug)]
pub(crate) struct RawInstance {
    pub cell: String,
    pub transform: Transform,
    pub name: Option<String>,
    pub array: Option<Array>,
}

/// Library-wide settings read from a file.
pub(crate) struct RawLibrary {
    pub name: String,
    pub dbu_per_micron: u32,
    pub technology: Option<String>,
    /// Layer names to intern first, so layer ids follow the file's order.
    pub layers: Vec<String>,
    pub cells: Vec<RawCell>,
}

/// The shape with these corners: a rectangle, if it is one. `None` if it has no
/// area.
pub(crate) fn area(corners: Vec<Point>) -> Option<Shape> {
    let p = Polygon::new(corners).filter(|p| p.area() != 0)?;
    let bbox = p.bbox();
    Some(if p.points().len() == 4 && p.area() == bbox.area() {
        Shape::Rect(bbox)
    } else {
        Shape::Polygon(p)
    })
}

/// Builds the library. Cells may be instanced before they are defined.
pub(crate) fn build(raw: RawLibrary) -> Result<Library, Error> {
    if raw.dbu_per_micron == 0 {
        return Err(Error::Design(
            "database units per micron must be positive".into(),
        ));
    }
    let mut lib = Library::new(raw.name, raw.dbu_per_micron);
    if let Some(t) = raw.technology {
        lib = lib.with_technology(t);
    }
    let mut doc = Document::new(lib);
    for l in &raw.layers {
        doc.layer(l);
    }
    let mut ed = doc.edit("Load");
    let design = |e: iclp_db::EditError| Error::Design(e.to_string());

    let mut ids: HashMap<String, CellId> = HashMap::new();
    for c in &raw.cells {
        if ids.contains_key(&c.name) {
            return Err(Error::Design(format!(
                "two cells are both named {:?}",
                c.name
            )));
        }
        let id = ed.create_cell(&c.name).map_err(design)?;
        ids.insert(c.name.clone(), id);
    }
    for c in raw.cells {
        let id = ids[&c.name];
        ed.set_generated(id, c.generated).map_err(design)?;
        let inside = |e: iclp_db::EditError, inner: &str| match e {
            iclp_db::EditError::RecursiveInstance { .. } => Error::Design(format!(
                "cell {:?} would end up containing itself through {inner:?}",
                c.name
            )),
            other => design(other),
        };
        let missing = |inner: &str| {
            Error::Design(format!(
                "cell {:?} places cell {inner:?}, which is not in the file",
                c.name
            ))
        };
        let mut parts = Vec::new();
        for (symbol, place) in c.symbols {
            let symbol = match symbol {
                RawSymbol::Other(s) => s,
                RawSymbol::Cell {
                    cell,
                    left,
                    right,
                    copies,
                } => Symbol::Cell {
                    cell: *ids.get(&cell).ok_or_else(|| missing(&cell))?,
                    left,
                    right,
                    copies,
                },
            };
            parts.push(SchematicPart { symbol, place });
        }
        let drawn = Schematic {
            parts,
            wires: c.wires,
        };
        ed.set_schematic(id, Some(drawn))
            .map_err(|e| inside(e, "its schematic"))?;
        for (layer, shape) in c.shapes {
            let l = ed.layer(&layer);
            ed.add_shape(id, l, shape).map_err(design)?;
        }
        for l in c.labels {
            let label = Label {
                layer: ed.layer(&l.layer),
                text: l.text,
                at: l.at,
                pin: l.pin,
            };
            ed.add_label(id, label).map_err(design)?;
        }
        for inst in c.instances {
            let Some(&master) = ids.get(&inst.cell) else {
                return Err(missing(&inst.cell));
            };
            let mut i = Instance::new(master, inst.transform);
            i.name = inst.name;
            i.array = inst.array;
            ed.add_instance(id, i).map_err(|e| inside(e, &inst.cell))?;
        }
    }
    ed.commit();
    Ok(doc.into_library())
}
