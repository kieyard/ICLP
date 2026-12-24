// SPDX-License-Identifier: GPL-2.0-or-later
//! Draws parts of a layout from a few numbers: transistors, blocks of contacts
//! or vias, and taps.
//!
//! Every distance comes from the technology's design rules, so what is drawn
//! passes them, and gets smaller or bigger with the process.
//!
//! ```
//! use iclp_gen::Part;
//!
//! let tech = iclp_tech::bundled("iclp-edu").unwrap();
//! let part = Part::Transistor {
//!     device: "nmos".into(),
//!     width: 800,
//!     length: 200,
//!     fingers: 2,
//! };
//! let shapes = part.draw(&tech).unwrap();
//! assert_eq!(shapes.iter().filter(|(layer, _)| layer == "ndiff").count(), 1);
//! ```

mod block;
mod rules;
mod transistor;

use iclp_db::Generated;
use iclp_geom::{Coord, Rect};
use iclp_tech::Technology;
use std::collections::BTreeMap;

/// Goes up when a generator starts to draw something else for the same numbers.
const VERSION: u32 = 1;
/// The most fingers, rows or columns.
pub const MOST: u32 = 64;
/// The most shapes in one part.
const MOST_SHAPES: Coord = 5000;

/// Something that can be drawn from a few numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// A transistor with contacts and metal on its source and drain, in a well
    /// if it needs one.
    Transistor {
        /// The kind, e.g. `nmos`.
        device: String,
        /// Width of each finger, in database units.
        width: Coord,
        /// Length of the channel, in database units.
        length: Coord,
        /// How many gates side by side share the work. They are wired together
        /// as one transistor.
        fingers: u32,
    },
    /// Rows and columns of contacts or vias, with the layers they join.
    Holes {
        /// The layer of the holes, e.g. `contact`.
        via: String,
        /// The lower of the two layers that they join.
        on: String,
        /// How many side by side.
        columns: u32,
        /// How many above each other.
        rows: u32,
    },
    /// Joins the silicon under a kind of transistor to its supply.
    Tap {
        /// The kind of transistor, e.g. `pmos` for a tap in an n-well.
        device: String,
        /// How many contacts side by side.
        columns: u32,
        /// How many contacts above each other.
        rows: u32,
    },
}

/// Rectangles, with the names of their layers.
pub type Shapes = Vec<(String, Rect)>;

impl Part {
    /// Draws the part around the origin, or says why it can't be made.
    pub fn draw(&self, tech: &Technology) -> Result<Shapes, String> {
        if !can_draw(tech) {
            return Err(format!("ICLP can't draw parts for {} yet.", tech.name));
        }
        let mut shapes = match self {
            Part::Transistor {
                device,
                width,
                length,
                fingers,
            } => transistor::draw(tech, device, *width, *length, *fingers)?,
            Part::Holes {
                via,
                on,
                columns,
                rows,
            } => block::holes(tech, via, on, *columns, *rows)?,
            Part::Tap {
                device,
                columns,
                rows,
            } => block::tap(tech, device, *columns, *rows)?,
        };
        // Move the middle to the origin, but keep to the lambda grid.
        let Some(all) = shapes
            .iter()
            .map(|(_, r)| *r)
            .reduce(|a, b| a.union_bbox(&b))
        else {
            return Ok(shapes);
        };
        let step = tech.lambda.unwrap_or(1).max(1);
        let middle = |a: Coord, b: Coord| (a + b).div_euclid(2 * step) * step;
        let (dx, dy) = (middle(all.x0, all.x1), middle(all.y0, all.y1));
        for (_, r) in &mut shapes {
            *r = Rect::new(r.x0 - dx, r.y0 - dy, r.x1 - dx, r.y1 - dy);
        }
        Ok(shapes)
    }

    /// A name for a cell that holds the part, with its sizes in database units.
    pub fn cell_name(&self) -> String {
        match self {
            Part::Transistor {
                device,
                width,
                length,
                fingers,
            } => format!("{device}_w{width}_l{length}_x{fingers}"),
            Part::Holes {
                via,
                on,
                columns,
                rows,
            } => format!("{via}_{on}_{columns}x{rows}"),
            Part::Tap {
                device,
                columns,
                rows,
            } => format!("{device}_tap_{columns}x{rows}"),
        }
    }

    /// The part as it is recorded in a design.
    pub fn record(&self) -> Generated {
        let (generator, params) = match self {
            Part::Transistor {
                device,
                width,
                length,
                fingers,
            } => (
                "transistor",
                vec![
                    ("device", device.clone()),
                    ("width", width.to_string()),
                    ("length", length.to_string()),
                    ("fingers", fingers.to_string()),
                ],
            ),
            Part::Holes {
                via,
                on,
                columns,
                rows,
            } => (
                "holes",
                vec![
                    ("via", via.clone()),
                    ("on", on.clone()),
                    ("columns", columns.to_string()),
                    ("rows", rows.to_string()),
                ],
            ),
            Part::Tap {
                device,
                columns,
                rows,
            } => (
                "tap",
                vec![
                    ("device", device.clone()),
                    ("columns", columns.to_string()),
                    ("rows", rows.to_string()),
                ],
            ),
        };
        Generated {
            generator: generator.into(),
            version: VERSION,
            params: params.into_iter().map(|(k, v)| (k.into(), v)).collect(),
        }
    }

    /// Reads back what [`record`](Self::record) wrote. `None` if it is from a
    /// generator, or a newer version of one, that this ICLP doesn't have.
    pub fn from_record(g: &Generated) -> Option<Part> {
        if g.version > VERSION {
            return None;
        }
        fn number<T: std::str::FromStr>(p: &BTreeMap<String, String>, key: &str) -> Option<T> {
            p.get(key)?.parse().ok()
        }
        let p = &g.params;
        let text = |key: &str| p.get(key).cloned();
        let part = match g.generator.as_str() {
            "transistor" => Part::Transistor {
                device: text("device")?,
                width: number(p, "width")?,
                length: number(p, "length")?,
                fingers: number(p, "fingers")?,
            },
            "holes" => Part::Holes {
                via: text("via")?,
                on: text("on")?,
                columns: number(p, "columns")?,
                rows: number(p, "rows")?,
            },
            "tap" => Part::Tap {
                device: text("device")?,
                columns: number(p, "columns")?,
                rows: number(p, "rows")?,
            },
            _ => return None,
        };
        // Anything it doesn't know about would be lost by drawing it again.
        (part.record().params == *p).then_some(part)
    }
}

/// Checks a number of fingers, rows or columns.
fn count(what: &str, n: u32) -> Result<Coord, String> {
    if (1..=MOST).contains(&n) {
        Ok(n.into())
    } else {
        Err(format!("The number of {what} must be from 1 to {MOST}."))
    }
}

/// A length for people to read.
fn microns(tech: &Technology, v: Coord) -> String {
    format!("{} µm", tech.to_microns(v))
}

/// Whether parts can be drawn in a technology. The ones that tell transistors
/// apart by the implants around them can't be used yet.
pub fn can_draw(tech: &Technology) -> bool {
    tech.devices.iter().all(|d| d.inside.is_none())
}

/// The smallest width and length of a kind of transistor, in database units.
pub fn smallest(tech: &Technology, device: &str) -> Option<(Coord, Coord)> {
    let d = transistor::device(tech, device).ok()?;
    Some(transistor::smallest(tech, d))
}

/// The layers that a kind of contact or via can join to the one above it, not
/// counting the ones for taps.
pub fn lower_layers<'a>(tech: &'a Technology, via: &str) -> Vec<&'a str> {
    let mut all = tech.connections.iter();
    let Some(c) = all.find(|c| tech.layer_name(c.via) == via) else {
        return Vec::new();
    };
    let is_tap = |l| tech.devices.iter().any(|d| d.tap == Some(l));
    c.between
        .iter()
        .filter(|l| block::top(c) != Some(**l) && !is_tap(**l))
        .map(|l| tech.layer_name(*l))
        .collect()
}
