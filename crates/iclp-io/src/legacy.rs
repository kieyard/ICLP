// SPDX-License-Identifier: GPL-2.0-or-later
//! Import of files saved by the original Python/Tkinter ICLP (kept on the
//! `archive/python-original` branch).
//!
//! Those files are plain text. Four header lines give the canvas height,
//! canvas width, grid size and zoom scale, and every following line is one
//! rectangle in unzoomed canvas pixels followed by its material:
//!
//! ```text
//! 1080.0
//! 1920.0
//! 20.0
//! 1.0
//! [160, 300, 360, 340]n+
//! [240, 100, 280, 380]Poly
//! ```
//!
//! The old program drew everything on its grid, so one grid square becomes
//! one lambda of the chosen technology (100 nm in `iclp-edu`). Canvas y
//! grows downwards while layout y grows upwards, so y is flipped. The
//! materials map onto layers like this:
//!
//! | Old material | Layer |
//! |---|---|
//! | `n-Well` | `nwell` |
//! | `n+` | `ndiff` |
//! | `p+` | `pdiff` |
//! | `Poly` | `poly` |
//! | `Contact` | `contact` |
//! | `Metal 1` | `metal1` |
//! | `P-substrate` | skipped with a warning: the substrate is the wafer itself, not a drawn layer |

use crate::build::{RawCell, RawLibrary, build};
use crate::{Error, Loaded};
use iclp_db::Shape;
use iclp_geom::Rect;
use iclp_tech::Technology;

/// Old material names and the layers they become. `None` means the material
/// is not drawn in modern layout.
pub const MATERIALS: [(&str, Option<&str>); 7] = [
    ("n-Well", Some("nwell")),
    ("n+", Some("ndiff")),
    ("p+", Some("pdiff")),
    ("Poly", Some("poly")),
    ("Contact", Some("contact")),
    ("Metal 1", Some("metal1")),
    ("P-substrate", None),
];

fn parse_number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Imports the text of a legacy file as one cell named `cell_name`, using
/// the technology's lambda as the size of one grid square.
pub fn import(text: &str, cell_name: &str, tech: &Technology) -> Result<Loaded, Error> {
    let err = |line: usize, message: String| Error::Legacy { line, message };
    let lambda = tech.lambda.ok_or_else(|| {
        err(
            0,
            format!(
                "old ICLP files are drawn on a lambda grid, but technology {:?} has no lambda; \
                 import with iclp-edu instead",
                tech.name
            ),
        )
    })?;
    let missing: Vec<&str> = MATERIALS
        .iter()
        .filter_map(|(_, l)| *l)
        .filter(|l| tech.layer(l).is_none())
        .collect();
    if !missing.is_empty() {
        return Err(err(
            0,
            format!(
                "technology {:?} has no layer named {}",
                tech.name,
                missing.join(", ")
            ),
        ));
    }

    let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim()));
    let mut header = [0.0; 4];
    let names = ["canvas height", "canvas width", "grid size", "zoom scale"];
    for (slot, name) in header.iter_mut().zip(names) {
        let (n, line) = lines
            .next()
            .ok_or_else(|| err(0, format!("the file ends before the {name} line")))?;
        *slot = parse_number(line).ok_or_else(|| {
            err(
                n,
                format!("expected the {name} as a number, found {line:?}"),
            )
        })?;
    }
    let grid = header[2];
    if grid < 1.0 || grid.fract() != 0.0 || grid > 1e6 {
        return Err(err(
            3,
            format!("grid size {grid} is not a positive whole number"),
        ));
    }
    let grid = grid as i64;

    // pixel × lambda / grid must be a whole number of database units. Off-grid
    // pixels are fine as long as they have an exact size.
    let to_dbu = |n: usize, px: &str| -> Result<i64, Error> {
        let v = parse_number(px)
            .filter(|v| v.fract() == 0.0 && v.abs() < 1e12)
            .ok_or_else(|| err(n, format!("{px:?} is not a whole number of pixels")))?
            as i64;
        let scaled = v * lambda;
        if scaled % grid != 0 {
            return Err(err(
                n,
                format!(
                    "coordinate {v} is {v}/{grid} of a lambda, which is not a whole number of \
                     database units"
                ),
            ));
        }
        Ok(scaled / grid)
    };

    let mut cell = RawCell {
        name: cell_name.to_owned(),
        ..RawCell::default()
    };
    let mut substrate = 0usize;
    for (n, line) in lines {
        if line.is_empty() {
            continue;
        }
        let rest = line.strip_prefix('[').ok_or_else(|| {
            err(
                n,
                format!("expected a line like \"[x1, y1, x2, y2]Material\", found {line:?}"),
            )
        })?;
        let (coords, material) = rest
            .split_once(']')
            .ok_or_else(|| err(n, "missing ']' after the coordinates".into()))?;
        let values: Vec<&str> = coords.split(',').collect();
        let [x1, y1, x2, y2] = values[..] else {
            return Err(err(
                n,
                format!("expected 4 coordinates, found {}", values.len()),
            ));
        };
        let (_, layer) = MATERIALS
            .iter()
            .find(|(m, _)| *m == material.trim())
            .ok_or_else(|| err(n, format!("unknown material {material:?}")))?;
        let rect = Rect::new(
            to_dbu(n, x1)?,
            -to_dbu(n, y1)?,
            to_dbu(n, x2)?,
            -to_dbu(n, y2)?,
        );
        match layer {
            Some(layer) => cell.shapes.push(((*layer).to_owned(), Shape::Rect(rect))),
            None => substrate += 1,
        }
    }

    let mut warnings = Vec::new();
    if substrate > 0 {
        warnings.push(format!(
            "skipped {substrate} P-substrate rectangle{}: in modern layout the p-type \
             substrate is the wafer itself, so it is never drawn",
            if substrate == 1 { "" } else { "s" }
        ));
    }
    // Layers in the technology's display order, so ids are predictable.
    let layers = tech
        .layers
        .iter()
        .map(|l| l.name.clone())
        .filter(|l| cell.shapes.iter().any(|(s, _)| s == l))
        .collect();
    let library = build(RawLibrary {
        name: cell_name.to_owned(),
        dbu_per_micron: tech.dbu_per_micron,
        technology: Some(tech.name.clone()),
        layers,
        cells: vec![cell],
    })?;
    Ok(Loaded { library, warnings })
}

/// Imports a legacy file. The cell is named after the file, with spaces and
/// other unusual characters replaced by `_` (so `FULL_ADDER(messy).txt`
/// becomes `FULL_ADDER_messy_`).
pub fn load(path: &std::path::Path, tech: &Technology) -> Result<Loaded, Error> {
    let text = std::fs::read_to_string(path)?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported");
    let name: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let name = if name.is_empty() {
        "imported".to_owned()
    } else {
        name
    };
    import(&text, &name, tech)
}
