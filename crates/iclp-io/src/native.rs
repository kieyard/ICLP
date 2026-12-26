// SPDX-License-Identifier: GPL-2.0-or-later
//! The native `.iclp` format.
//!
//! An `.iclp` file is plain text in [RON](https://github.com/ron-rs/ron)
//! (Rusty Object Notation), so it can be read, diffed and fixed by hand.
//! Coordinates are integer database units; cells and layers are referred to
//! by name. A small example:
//!
//! ```text
//! (
//!     format: "iclp-layout",
//!     format_version: 2,
//!     name: "demo",
//!     technology: Some("iclp-edu"),
//!     dbu_per_micron: 1000,
//!     layers: ["poly", "metal1"],
//!     cells: [
//!         (
//!             name: "gate",
//!             shapes: [
//!                 Rect(layer: "poly", rect: (0, 0, 200, 1000)),
//!             ],
//!             instances: [],
//!             labels: [
//!                 (text: "A", layer: "poly", at: (100, 500), pin: true),
//!             ],
//!         ),
//!         (
//!             name: "top",
//!             shapes: [],
//!             instances: [
//!                 (cell: "gate", name: Some("U1"), orient: R90, at: (5000, 0)),
//!             ],
//!         ),
//!     ],
//! )
//! ```
//!
//! `format_version` changes only when old readers could misread a new file.
//! A reader refuses versions newer than it understands rather than guessing.
//! Version 2 added labels, and version 3 cells drawn by a generator, which look
//! like this and keep their shapes as well:
//!
//! ```text
//! generated: Some((
//!     generator: "transistor",
//!     version: 1,
//!     params: {"device": "nmos", "fingers": "2", "length": "200", "width": "800"},
//! )),
//! ```
//!
//! Version 4 added arrays: an instance with `array: Some((columns: 8, rows: 2,
//! pitch: (2200, 5000)))`.
//!
//! Version 5 added schematics, as two more lists in a cell. Positions are in
//! steps of the drawing's own grid:
//!
//! ```text
//! symbols: [
//!     (symbol: Transistor(device: "nmos", width: 800, length: 200), at: (0, 0)),
//!     (symbol: Pin("A"), orient: R0, at: (-4, 0)),
//!     (symbol: Cell(cell: "nand2", left: ["A", "B"], right: ["Y"]), at: (9, 0)),
//! ],
//! wires: [
//!     ((-4, 0), (-2, 0)),
//! ],
//! ```
//!
//! Version 6 added names that stand for several wires, as in `Pin("A[7:0]")`,
//! and symbols that stand for several cells, as in `Cell(cell: "inv", left:
//! ["A"], right: ["Y"], copies: 8)`.
//!
//! A design is saved as the oldest version that can hold it.

use crate::build::{RawCell, RawInstance, RawLabel, RawLibrary, RawSymbol, build};
use crate::{Error, Loaded};
use iclp_db::{Array, Generated, Library, SchematicPart, Segment, Shape, Symbol, wire_names};
use iclp_geom::{Orientation, Path, PathEnd, Point, Polygon, Rect, Transform};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The value of the `format` field in every `.iclp` file.
pub const FORMAT_NAME: &str = "iclp-layout";

/// The newest `format_version` this build reads. It writes the oldest one that
/// can hold the design.
pub const FORMAT_VERSION: u32 = 6;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeFile {
    format: String,
    format_version: u32,
    name: String,
    #[serde(default)]
    technology: Option<String>,
    dbu_per_micron: u32,
    #[serde(default)]
    layers: Vec<String>,
    #[serde(default)]
    cells: Vec<FileCell>,
}

/// Only the identifying fields, read first so that a file from a newer ICLP
/// gets a clear message instead of a confusing parse error.
#[derive(Deserialize)]
struct Header {
    format: String,
    format_version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileCell {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    generated: Option<FileGenerated>,
    #[serde(default)]
    shapes: Vec<FileShape>,
    #[serde(default)]
    instances: Vec<FileInstance>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    labels: Vec<FileLabel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    symbols: Vec<FilePart>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    wires: Vec<(Xy, Xy)>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePart {
    symbol: FileSymbol,
    #[serde(default)]
    orient: FileOrient,
    at: Xy,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum FileSymbol {
    Transistor {
        device: String,
        width: i64,
        length: i64,
    },
    Cell {
        cell: String,
        left: Vec<String>,
        right: Vec<String>,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        copies: u32,
    },
    Supply(String),
    Pin(String),
    Name(String),
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

impl FileSymbol {
    /// Whether one name or symbol in it stands for several.
    fn is_many(&self) -> bool {
        let many = |n: &String| wire_names(n).as_slice() != std::slice::from_ref(n);
        match self {
            FileSymbol::Transistor { .. } => false,
            FileSymbol::Cell {
                left,
                right,
                copies,
                ..
            } => *copies > 1 || left.iter().chain(right).any(many),
            FileSymbol::Supply(n) | FileSymbol::Pin(n) | FileSymbol::Name(n) => many(n),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileGenerated {
    generator: String,
    version: u32,
    params: BTreeMap<String, String>,
}

type Xy = (i64, i64);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum FileShape {
    Rect {
        layer: String,
        rect: (i64, i64, i64, i64),
    },
    Polygon {
        layer: String,
        points: Vec<Xy>,
    },
    Path {
        layer: String,
        width: i64,
        #[serde(default)]
        end: FileEnd,
        points: Vec<Xy>,
    },
}

#[derive(Serialize, Deserialize, Default, Clone, Copy)]
enum FileEnd {
    #[default]
    Flush,
    Square,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileInstance {
    cell: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    orient: FileOrient,
    at: Xy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    array: Option<FileArray>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileArray {
    columns: u32,
    rows: u32,
    pitch: Xy,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLabel {
    text: String,
    layer: String,
    at: Xy,
    pin: bool,
}

#[derive(Serialize, Deserialize, Default, Clone, Copy)]
enum FileOrient {
    #[default]
    R0,
    R90,
    R180,
    R270,
    MX,
    MXR90,
    MY,
    MYR90,
}

impl From<Orientation> for FileOrient {
    fn from(o: Orientation) -> Self {
        match o {
            Orientation::R0 => FileOrient::R0,
            Orientation::R90 => FileOrient::R90,
            Orientation::R180 => FileOrient::R180,
            Orientation::R270 => FileOrient::R270,
            Orientation::MX => FileOrient::MX,
            Orientation::MXR90 => FileOrient::MXR90,
            Orientation::MY => FileOrient::MY,
            Orientation::MYR90 => FileOrient::MYR90,
        }
    }
}

impl From<FileOrient> for Orientation {
    fn from(o: FileOrient) -> Self {
        match o {
            FileOrient::R0 => Orientation::R0,
            FileOrient::R90 => Orientation::R90,
            FileOrient::R180 => Orientation::R180,
            FileOrient::R270 => Orientation::R270,
            FileOrient::MX => Orientation::MX,
            FileOrient::MXR90 => Orientation::MXR90,
            FileOrient::MY => Orientation::MY,
            FileOrient::MYR90 => Orientation::MYR90,
        }
    }
}

fn xy(p: Point) -> Xy {
    (p.x, p.y)
}

fn pt((x, y): Xy) -> Point {
    Point::new(x, y)
}

fn write_symbol(lib: &Library, p: &SchematicPart) -> FilePart {
    FilePart {
        symbol: match p.symbol.clone() {
            Symbol::Transistor {
                device,
                width,
                length,
            } => FileSymbol::Transistor {
                device,
                width,
                length,
            },
            Symbol::Cell {
                cell,
                left,
                right,
                copies,
            } => FileSymbol::Cell {
                copies,
                cell: lib.cell(cell).map_or("", |c| c.name()).to_owned(),
                left,
                right,
            },
            Symbol::Supply(n) => FileSymbol::Supply(n),
            Symbol::Pin(n) => FileSymbol::Pin(n),
            Symbol::Name(n) => FileSymbol::Name(n),
        },
        orient: p.place.orient.into(),
        at: xy(p.place.offset),
    }
}

fn read_symbol(p: FilePart) -> (RawSymbol, Transform) {
    let symbol = match p.symbol {
        FileSymbol::Transistor {
            device,
            width,
            length,
        } => RawSymbol::Other(Symbol::Transistor {
            device,
            width,
            length,
        }),
        FileSymbol::Cell {
            cell,
            left,
            right,
            copies,
        } => RawSymbol::Cell {
            cell,
            left,
            right,
            copies,
        },
        FileSymbol::Supply(n) => RawSymbol::Other(Symbol::Supply(n)),
        FileSymbol::Pin(n) => RawSymbol::Other(Symbol::Pin(n)),
        FileSymbol::Name(n) => RawSymbol::Other(Symbol::Name(n)),
    };
    (symbol, Transform::new(p.orient.into(), pt(p.at)))
}

/// Writes a library as `.iclp` text.
pub fn to_string(lib: &Library) -> String {
    let layer_name = |l| lib.layer_name(l).unwrap_or("?").to_owned();
    let cells: Vec<FileCell> = lib
        .cells()
        .map(|(_, cell)| FileCell {
            name: cell.name().to_owned(),
            generated: cell.generated().map(|g| FileGenerated {
                generator: g.generator.clone(),
                version: g.version,
                params: g.params.clone(),
            }),
            shapes: cell
                .shapes()
                .map(|(_, l, s)| {
                    let layer = layer_name(l);
                    match s {
                        Shape::Rect(r) => FileShape::Rect {
                            layer,
                            rect: (r.x0, r.y0, r.x1, r.y1),
                        },
                        Shape::Polygon(p) => FileShape::Polygon {
                            layer,
                            points: p.points().iter().copied().map(xy).collect(),
                        },
                        Shape::Path(p) => FileShape::Path {
                            layer,
                            width: p.width,
                            end: match p.end {
                                PathEnd::Flush => FileEnd::Flush,
                                PathEnd::Square => FileEnd::Square,
                            },
                            points: p.points.iter().copied().map(xy).collect(),
                        },
                    }
                })
                .collect(),
            instances: cell
                .instances()
                .map(|(_, i)| FileInstance {
                    cell: lib.cell(i.cell).map_or("?", |c| c.name()).to_owned(),
                    name: i.name.clone(),
                    orient: i.transform.orient.into(),
                    at: xy(i.transform.offset),
                    array: i.array.map(|a| FileArray {
                        columns: a.columns,
                        rows: a.rows,
                        pitch: xy(a.pitch),
                    }),
                })
                .collect(),
            labels: cell
                .labels()
                .map(|(_, l)| FileLabel {
                    text: l.text.clone(),
                    layer: layer_name(l.layer),
                    at: xy(l.at),
                    pin: l.pin,
                })
                .collect(),
            symbols: cell.schematic().map_or_else(Vec::new, |s| {
                let symbols = s.parts.iter();
                symbols.map(|p| write_symbol(lib, p)).collect()
            }),
            wires: cell.schematic().map_or_else(Vec::new, |s| {
                let ends = s.wires.iter().map(Segment::ends);
                ends.map(|[a, b]| (xy(a), xy(b))).collect()
            }),
        })
        .collect();
    let file = NativeFile {
        format: FORMAT_NAME.to_owned(),
        format_version: if cells
            .iter()
            .flat_map(|c| &c.symbols)
            .any(|p| p.symbol.is_many())
        {
            6
        } else if cells
            .iter()
            .any(|c| !(c.symbols.is_empty() && c.wires.is_empty()))
        {
            5
        } else if cells
            .iter()
            .flat_map(|c| &c.instances)
            .any(|i| i.array.is_some())
        {
            4
        } else if cells.iter().any(|c| c.generated.is_some()) {
            3
        } else if cells.iter().any(|c| !c.labels.is_empty()) {
            2
        } else {
            1
        },
        name: lib.name().to_owned(),
        technology: lib.technology().map(str::to_owned),
        dbu_per_micron: lib.dbu_per_micron(),
        layers: lib.layer_names().map(|(_, n)| n.to_owned()).collect(),
        cells,
    };
    // Depth 4 puts each shape and instance on one line: compact, but still
    // one change per line in a diff. RON defaults to "\r\n" on Windows; a
    // fixed "\n" makes the same design save to the same bytes everywhere.
    let config = ron::ser::PrettyConfig::new()
        .new_line("\n")
        .depth_limit(4)
        .indentor("    ")
        .struct_names(false);
    let mut text = ron::ser::to_string_pretty(&file, config)
        .expect("serialising plain data to a string cannot fail");
    text.push('\n');
    text
}

/// Reads `.iclp` text.
pub fn from_str(text: &str) -> Result<Loaded, Error> {
    let header: Header = ron::from_str(text).map_err(|e| Error::Native(e.to_string()))?;
    if header.format != FORMAT_NAME {
        return Err(Error::Native(format!(
            "the format field is {:?}, expected {FORMAT_NAME:?}",
            header.format
        )));
    }
    if header.format_version > FORMAT_VERSION {
        return Err(Error::Native(format!(
            "this file was saved by a newer ICLP (format version {}); \
             this version reads up to format version {FORMAT_VERSION}. Please update ICLP",
            header.format_version
        )));
    }
    let file: NativeFile = ron::from_str(text).map_err(|e| Error::Native(e.to_string()))?;

    let mut cells = Vec::with_capacity(file.cells.len());
    for c in file.cells {
        let bad = |what: &str| Error::Native(format!("cell {:?}: {what}", c.name));
        let mut shapes = Vec::with_capacity(c.shapes.len());
        for s in c.shapes {
            shapes.push(match s {
                FileShape::Rect {
                    layer,
                    rect: (x0, y0, x1, y1),
                } => (layer, Shape::Rect(Rect::new(x0, y0, x1, y1))),
                FileShape::Polygon { layer, points } => {
                    let p = Polygon::new(points.into_iter().map(pt).collect())
                        .ok_or_else(|| bad("a polygon needs at least three distinct corners"))?;
                    (layer, Shape::Polygon(p))
                }
                FileShape::Path {
                    layer,
                    width,
                    end,
                    points,
                } => {
                    let end = match end {
                        FileEnd::Flush => PathEnd::Flush,
                        FileEnd::Square => PathEnd::Square,
                    };
                    let p = Path::new(points.into_iter().map(pt).collect(), width, end)
                        .ok_or_else(|| {
                            bad("a path needs at least two points and a positive, even width")
                        })?;
                    (layer, Shape::Path(p))
                }
            });
        }
        let mut instances = Vec::with_capacity(c.instances.len());
        for i in c.instances {
            let array = match i.array {
                None => None,
                Some(a) => Some(
                    Array::new(a.columns, a.rows, pt(a.pitch))
                        .ok_or_else(|| bad("an array needs from 2 to a million copies"))?,
                ),
            };
            instances.push(RawInstance {
                cell: i.cell,
                transform: Transform::new(i.orient.into(), pt(i.at)),
                name: i.name,
                array,
            });
        }
        let labels = c
            .labels
            .into_iter()
            .map(|l| RawLabel {
                layer: l.layer,
                text: l.text,
                at: pt(l.at),
                pin: l.pin,
            })
            .collect();
        let wires = c.wires.into_iter();
        let wires: Option<Vec<Segment>> = wires.map(|(a, b)| Segment::new(pt(a), pt(b))).collect();
        let wires = wires.ok_or_else(|| bad("a wire in its schematic must be level or upright"))?;
        cells.push(RawCell {
            symbols: c.symbols.into_iter().map(read_symbol).collect(),
            wires,
            name: c.name,
            shapes,
            instances,
            labels,
            generated: c.generated.map(|g| Generated {
                generator: g.generator,
                version: g.version,
                params: g.params,
            }),
        });
    }
    let library = build(RawLibrary {
        name: file.name,
        dbu_per_micron: file.dbu_per_micron,
        technology: file.technology,
        layers: file.layers,
        cells,
    })?;
    Ok(Loaded {
        library,
        warnings: Vec::new(),
    })
}

/// Saves a library to an `.iclp` file. The file is written to a temporary
/// name first and then renamed, so a crash never leaves half a file behind.
pub fn save(lib: &Library, path: &std::path::Path) -> Result<(), Error> {
    crate::replace_file(path, to_string(lib).as_bytes())
}

/// Loads an `.iclp` file.
pub fn load(path: &std::path::Path) -> Result<Loaded, Error> {
    from_str(&std::fs::read_to_string(path)?)
}
