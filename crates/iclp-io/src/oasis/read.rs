// SPDX-License-Identifier: GPL-2.0-or-later
//! Reads OASIS files.

use super::code::{FURTHEST, MAGIC, Reader, checked_add, crc32, in_reach, rt};
use crate::build::{RawCell, RawInstance, RawLabel, RawLibrary, area, build};
use crate::gds::LayerMap;
use crate::{Error, Loaded};
use iclp_db::{Array, Label, Shape};
use iclp_geom::{Orientation, Path, PathEnd, Point, Rect, Transform};
use std::collections::HashMap;
use std::rc::Rc;

/// The most corners all shapes can have together, with every copy counted. A few
/// bytes can ask for a million copies, so a damaged or hostile file could
/// otherwise fill the memory.
const MOST_CORNERS: usize = 100_000_000;

/// The most copies that one record can ask for.
const MOST_COPIES: u64 = MOST_CORNERS as u64 / 4;

/// The most bytes that one compressed block can turn into.
const MOST_UNPACKED: u64 = 1 << 30;

/// A name, or the number of a name that can come later in the file.
#[derive(Debug, Clone)]
enum Name {
    Text(String),
    Number(u64),
}

/// A table of names. They are numbered in order, unless they say otherwise.
#[derive(Default)]
struct Names {
    names: HashMap<u64, String>,
    next: u64,
}

impl Names {
    fn add(&mut self, r: &mut Reader<'_>, numbered: bool) -> Result<(), String> {
        let name = r.string()?;
        let number = if numbered {
            r.number()?
        } else {
            self.next += 1;
            self.next - 1
        };
        match self.names.insert(number, name) {
            None => Ok(()),
            Some(old) => Err(format!(
                "name number {number} is given twice, first to {old:?}"
            )),
        }
    }

    fn get(&self, name: Name) -> Result<String, String> {
        match name {
            Name::Text(t) => Ok(t),
            Name::Number(n) => {
                let found = self.names.get(&n).cloned();
                found.ok_or_else(|| format!("name number {n} is missing"))
            }
        }
    }
}

/// Where the copies of something are.
#[derive(Debug)]
enum Copies {
    /// Counts and steps in two directions.
    Grid([(u64, Point); 2]),
    /// Relative to the first, which is included.
    List(Vec<Point>),
}

impl Copies {
    fn len(&self) -> usize {
        match self {
            Copies::Grid([(a, _), (b, _)]) => (a * b) as usize,
            Copies::List(l) => l.len(),
        }
    }

    fn all(&self) -> Result<Vec<Point>, String> {
        let steps = match self {
            Copies::List(l) => return Ok(l.clone()),
            Copies::Grid(steps) => steps,
        };
        let [(columns, across), (rows, up)] = *steps;
        // Each step is as large as a coordinate at most, so this fits.
        let far = |n: u64, d: Point| Point::new(n as i64 * d.x, n as i64 * d.y);
        Ok((0..rows)
            .flat_map(|r| (0..columns).map(move |c| far(c, across) + far(r, up)))
            .collect())
    }
}

/// What a record can leave out, if it is the same as in the last one that had it.
#[derive(Default)]
struct Last {
    relative: bool,
    cell_at: Point0,
    shape_at: Point0,
    text_at: Point0,
    copies: Option<Rc<Copies>>,
    cell: Option<Name>,
    layer: Option<u64>,
    datatype: Option<u64>,
    text: Option<Name>,
    text_layer: Option<u64>,
    text_type: Option<u64>,
    width: Option<i64>,
    height: Option<i64>,
    polygon: Option<Rc<Vec<Point>>>,
    half_width: Option<i64>,
    /// How far a wire goes on at its start and end.
    ends: [Option<i64>; 2],
    path: Option<Rc<Vec<Point>>>,
    trapezoid: Option<u64>,
}

/// A position that starts at the origin.
#[derive(Clone, Copy)]
struct Point0(Point);

impl Default for Point0 {
    fn default() -> Self {
        Point0(Point::new(0, 0))
    }
}

struct ReadCell {
    name: Name,
    raw: RawCell,
    /// The cells of the instances and the texts of the labels.
    placed: Vec<Name>,
    texts: Vec<Name>,
}

struct File<'m> {
    map: &'m LayerMap,
    dbu_per_micron: Option<u32>,
    tables_at_end: bool,
    ended: bool,
    cell_names: Names,
    text_strings: Names,
    cells: Vec<ReadCell>,
    layers: Vec<String>,
    last: Last,
    corners: usize,
    /// Whether the last record was something in a cell, which properties after
    /// it belong to.
    in_element: bool,
    properties: usize,
    degenerate: usize,
    extensions: usize,
}

/// Decodes OASIS bytes.
pub fn read(bytes: &[u8], map: &LayerMap) -> Result<Loaded, Error> {
    if !bytes.starts_with(MAGIC) {
        return Err(Error::Oasis {
            offset: 0,
            message: "this is not an OASIS file (it doesn't start with \"%SEMI-OASIS\")".into(),
        });
    }
    let mut file = File {
        map,
        dbu_per_micron: None,
        tables_at_end: false,
        ended: false,
        cell_names: Names::default(),
        text_strings: Names::default(),
        cells: Vec::new(),
        layers: Vec::new(),
        last: Last::default(),
        corners: 0,
        in_element: false,
        properties: 0,
        degenerate: 0,
        extensions: 0,
    };
    let mut r = Reader {
        bytes,
        pos: MAGIC.len(),
    };
    file.records(&mut r, None)?;
    if !file.ended {
        return Err(Error::Oasis {
            offset: bytes.len() as u64,
            message: "the file ends without an END record; it may be truncated".into(),
        });
    }
    file.finish()
}

/// Whether a bit is set in the byte that says what a record has.
fn has(info: u8, bit: u8) -> bool {
    info & bit != 0
}

/// Checks that a size or distance is one that a design can have.
fn length(v: u64) -> Result<i64, String> {
    let small = i64::try_from(v).ok().filter(|v| *v <= FURTHEST);
    small.ok_or_else(|| format!("a size of {v} is too large"))
}

fn step(p: Point) -> Result<Point, String> {
    checked_add(p, Point::new(0, 0)).ok_or_else(|| "a step is too large".into())
}

fn missing(what: &str) -> String {
    format!("a record leaves out its {what}, but there is none before it")
}

/// Reads something if the record has it, and keeps it for the records after.
/// Otherwise it is the same as in the last one.
fn or_last<T: Clone>(last: &mut Option<T>, new: Option<T>, what: &str) -> Result<T, String> {
    if new.is_some() {
        *last = new;
    }
    last.clone().ok_or_else(|| missing(what))
}

impl File<'_> {
    /// Reads records until the end of the file or of a compressed block, whose
    /// place in the file is `block`.
    fn records(&mut self, r: &mut Reader<'_>, block: Option<u64>) -> Result<(), Error> {
        while !self.ended && !r.is_done() {
            let offset = block.unwrap_or(r.pos as u64);
            let err = |message: String| Error::Oasis { offset, message };
            let id = r.number().map_err(err)?;
            if id == rt::CBLOCK {
                if block.is_some() {
                    return Err(err("a compressed block is inside another".into()));
                }
                let plain = unpack(r).map_err(err)?;
                let mut inner = Reader {
                    bytes: &plain,
                    pos: 0,
                };
                self.records(&mut inner, Some(offset))?;
                continue;
            }
            if block.is_some() && matches!(id, rt::START | rt::END) {
                return Err(err("the file starts or ends in a compressed block".into()));
            }
            if (id == rt::START) == self.dbu_per_micron.is_some() && id != rt::PAD {
                return Err(err(match id {
                    rt::START => "the file starts twice".into(),
                    _ => "the file has no START record".into(),
                }));
            }
            self.record(r, id).map_err(|m| {
                err(match self.cells.last().filter(|_| self.in_element) {
                    Some(c) => match self.cell_names.get(c.name.clone()) {
                        Ok(name) => format!("in cell {name:?}: {m}"),
                        Err(_) => m,
                    },
                    None => m,
                })
            })?;
        }
        Ok(())
    }

    fn record(&mut self, r: &mut Reader<'_>, id: u64) -> Result<(), String> {
        let element = (rt::PLACEMENT..=rt::CIRCLE).contains(&id) || id == rt::XGEOMETRY;
        if element && self.cells.is_empty() {
            return Err("there is a shape outside a cell".into());
        }
        if !matches!(id, rt::PAD | rt::PROPERTY | rt::PROPERTY_AGAIN) {
            self.in_element = element;
        }
        match id {
            rt::PAD => {}
            rt::START => self.start(r)?,
            rt::END => self.end(r)?,
            rt::CELLNAME | rt::CELLNAME_NUMBERED => {
                self.cell_names.add(r, id == rt::CELLNAME_NUMBERED)?;
            }
            rt::TEXTSTRING | rt::TEXTSTRING_NUMBERED => {
                self.text_strings.add(r, id == rt::TEXTSTRING_NUMBERED)?;
            }
            // Names and values of properties, which ICLP has no use for.
            rt::PROPNAME | rt::PROPSTRING => {
                r.string()?;
            }
            rt::PROPNAME_NUMBERED | rt::PROPSTRING_NUMBERED => {
                r.string()?;
                r.number()?;
            }
            // Names of layers come from the technology.
            rt::LAYERNAME | rt::LAYERNAME_TEXT => {
                r.string()?;
                for _ in 0..2 {
                    let bounds = match r.number()? {
                        0 => 0,
                        1..=3 => 1,
                        4 => 2,
                        k => return Err(format!("unknown type of interval {k}")),
                    };
                    for _ in 0..bounds {
                        r.number()?;
                    }
                }
            }
            rt::CELL | rt::CELL_NUMBERED => {
                let name = if id == rt::CELL {
                    Name::Text(r.string()?)
                } else {
                    Name::Number(r.number()?)
                };
                self.cells.push(ReadCell {
                    name,
                    raw: RawCell::default(),
                    placed: Vec::new(),
                    texts: Vec::new(),
                });
                self.last = Last::default();
            }
            rt::XYABSOLUTE => self.last.relative = false,
            rt::XYRELATIVE => self.last.relative = true,
            rt::PLACEMENT | rt::PLACEMENT_TURNED => self.placement(r, id)?,
            rt::TEXT => self.text(r)?,
            rt::RECTANGLE => self.rectangle(r)?,
            rt::POLYGON => self.polygon(r)?,
            rt::PATH => self.path(r)?,
            rt::TRAPEZOID | rt::TRAPEZOID_A | rt::TRAPEZOID_B => self.trapezoid(r, id)?,
            rt::CTRAPEZOID => self.ready_trapezoid(r)?,
            rt::CIRCLE => return Err("circles are not supported".into()),
            rt::PROPERTY => {
                property(r)?;
                self.properties += usize::from(self.in_element);
            }
            rt::PROPERTY_AGAIN => self.properties += usize::from(self.in_element),
            rt::XNAME | rt::XNAME_NUMBERED => {
                r.number()?;
                r.string()?;
                if id == rt::XNAME_NUMBERED {
                    r.number()?;
                }
            }
            rt::XELEMENT => {
                r.number()?;
                r.string()?;
                self.extensions += 1;
            }
            rt::XGEOMETRY => {
                let info = r.byte()?;
                r.number()?;
                self.layer(r, info)?;
                r.string()?;
                self.position(r, info, [0x10, 0x08, 0x04], |l| &mut l.shape_at)?;
                self.extensions += 1;
            }
            _ => return Err(format!("unknown type of record {id}")),
        }
        Ok(())
    }

    fn start(&mut self, r: &mut Reader<'_>) -> Result<(), String> {
        let version = r.string()?;
        if version != "1.0" {
            return Err(format!(
                "the file has version {version:?}, but ICLP knows only \"1.0\""
            ));
        }
        let unit = r.real()?;
        let whole = unit.round();
        if !(1.0..=f64::from(u32::MAX)).contains(&whole) || (unit - whole).abs() > whole * 1e-6 {
            return Err(format!(
                "the file has {unit} database units per micrometre; ICLP needs a whole number"
            ));
        }
        self.dbu_per_micron = Some(whole as u32);
        self.tables_at_end = r.number()? == 1;
        if !self.tables_at_end {
            tables(r)?;
        }
        Ok(())
    }

    /// The end of the file, which can have a checksum of everything before it.
    fn end(&mut self, r: &mut Reader<'_>) -> Result<(), String> {
        if self.tables_at_end {
            tables(r)?;
        }
        let padding = r.number()?;
        r.take(padding)?;
        let scheme = r.number()?;
        let covered = &r.bytes[..r.pos];
        let sum = match scheme {
            0 => None,
            1 => Some(crc32(covered)),
            2 => Some(
                covered
                    .iter()
                    .fold(0u32, |s, &b| s.wrapping_add(u32::from(b))),
            ),
            k => return Err(format!("unknown type of checksum {k}")),
        };
        if let Some(sum) = sum
            && r.take(4)? != sum.to_le_bytes()
        {
            return Err(
                "the checksum doesn't match what is in the file, so the file is damaged".into(),
            );
        }
        if !r.is_done() {
            return Err("there is more after the end, so the file is damaged".into());
        }
        self.ended = true;
        Ok(())
    }

    /// Reads the position and copies of a shape, placed cell or label, given the
    /// bits for its x, its y and its copies.
    fn position(
        &mut self,
        r: &mut Reader<'_>,
        info: u8,
        bits: [u8; 3],
        of: fn(&mut Last) -> &mut Point0,
    ) -> Result<(Point, Option<Rc<Copies>>), String> {
        let relative = self.last.relative;
        let old = of(&mut self.last).0;
        let mut at = old;
        let mut axis = |bit: u8, old: i64| -> Result<i64, String> {
            Ok(match has(info, bit) {
                false => old,
                true if relative => r.signed()?.saturating_add(old),
                true => r.signed()?,
            })
        };
        at.x = axis(bits[0], old.x)?;
        at.y = axis(bits[1], old.y)?;
        if !in_reach(at) {
            return Err("a position is too far from the origin".into());
        }
        of(&mut self.last).0 = at;
        let copies = match has(info, bits[2]) {
            true => Some(self.copies(r)?),
            false => None,
        };
        Ok((at, copies))
    }

    fn copies(&mut self, r: &mut Reader<'_>) -> Result<Rc<Copies>, String> {
        let kind = r.number()?;
        // Counts leave out the two copies that there are at least.
        let count = |r: &mut Reader<'_>| -> Result<u64, String> {
            let n = r.number()?;
            if n > MOST_COPIES - 2 {
                return Err(format!(
                    "there are more than {} copies of something",
                    MOST_COPIES
                ));
            }
            Ok(n + 2)
        };
        let across = |d: i64| Point::new(d, 0);
        let up = |d: i64| Point::new(0, d);
        let one = (1, Point::new(0, 0));
        let copies = match kind {
            0 => return self.last.copies.clone().ok_or_else(|| missing("copies")),
            1 => {
                let (columns, rows) = (count(r)?, count(r)?);
                let (x, y) = (length(r.number()?)?, length(r.number()?)?);
                Copies::Grid([(columns, across(x)), (rows, up(y))])
            }
            2 => Copies::Grid([(count(r)?, across(length(r.number()?)?)), one]),
            3 => Copies::Grid([one, (count(r)?, up(length(r.number()?)?))]),
            8 => {
                let (n, m) = (count(r)?, count(r)?);
                Copies::Grid([(n, step(r.step()?)?), (m, step(r.step()?)?)])
            }
            9 => Copies::Grid([(count(r)?, step(r.step()?)?), one]),
            4..=7 | 10 | 11 => {
                let n = count(r)?;
                let unit = match kind {
                    5 | 7 | 11 => length(r.number()?)?,
                    _ => 1,
                };
                let mut at = Point::new(0, 0);
                let mut list = vec![at];
                for _ in 1..n {
                    let d = match kind {
                        4 | 5 => across(length(r.number()?)?),
                        6 | 7 => up(length(r.number()?)?),
                        _ => step(r.step()?)?,
                    };
                    let d = Point::new(d.x.saturating_mul(unit), d.y.saturating_mul(unit));
                    at = checked_add(at, d).ok_or("a copy is too far away")?;
                    list.push(at);
                }
                Copies::List(list)
            }
            k => return Err(format!("unknown type of repetition {k}")),
        };
        if let Copies::Grid([(a, _), (b, _)]) = &copies
            && a * b > MOST_COPIES
        {
            return Err(format!(
                "there are {a} × {b} copies of something (the limit is {})",
                MOST_COPIES
            ));
        }
        let copies = Rc::new(copies);
        self.last.copies = Some(copies.clone());
        Ok(copies)
    }

    /// Reads the layer of a shape, and gives its name.
    fn layer(&mut self, r: &mut Reader<'_>, info: u8) -> Result<String, String> {
        let layer = has(info, 0x01).then(|| r.number()).transpose()?;
        let layer = or_last(&mut self.last.layer, layer, "layer")?;
        let datatype = has(info, 0x02).then(|| r.number()).transpose()?;
        let datatype = or_last(&mut self.last.datatype, datatype, "datatype")?;
        let (l, d) = layer_numbers(layer, datatype)?;
        Ok(self.map.name(l, d))
    }

    fn know_layer(&mut self, name: &str) {
        if !self.layers.iter().any(|l| l == name) {
            self.layers.push(name.to_owned());
        }
    }

    fn cell(&mut self) -> &mut ReadCell {
        self.cells.last_mut().expect("elements are in cells")
    }

    /// Adds to what the file has altogether.
    fn count(&mut self, corners: usize, copies: usize) -> Result<(), String> {
        self.corners = self.corners.saturating_add(corners.saturating_mul(copies));
        if self.corners > MOST_CORNERS {
            return Err("the design is too large, once all copies are counted".into());
        }
        Ok(())
    }

    /// Reads where a shape is, and adds it there.
    fn add(
        &mut self,
        r: &mut Reader<'_>,
        info: u8,
        layer: String,
        shape: Option<Shape>,
    ) -> Result<(), String> {
        let (at, copies) = self.position(r, info, [0x10, 0x08, 0x04], |l| &mut l.shape_at)?;
        let Some(shape) = shape else {
            self.degenerate += 1;
            return Ok(());
        };
        let corners = match &shape {
            Shape::Rect(_) => 4,
            Shape::Polygon(p) => p.points().len(),
            Shape::Path(p) => p.points.len(),
        };
        self.count(corners, copies.as_ref().map_or(1, |c| c.len()))?;
        self.know_layer(&layer);
        let places = all_places(at, copies.as_deref())?;
        let bbox = shape.bbox();
        for at in places {
            let near = |p: Point| checked_add(p, at).is_some_and(in_reach);
            if !near(Point::new(bbox.x0, bbox.y0)) || !near(Point::new(bbox.x1, bbox.y1)) {
                return Err("a shape is too far from the origin".into());
            }
            let moved = shape.transformed(&Transform::new(Orientation::R0, at));
            self.cell().raw.shapes.push((layer.clone(), moved));
        }
        Ok(())
    }

    fn sizes(&mut self, r: &mut Reader<'_>, info: u8) -> Result<(), String> {
        if has(info, 0x40) {
            self.last.width = Some(length(r.number()?)?);
        }
        if has(info, 0x20) {
            self.last.height = Some(length(r.number()?)?);
        }
        Ok(())
    }

    fn width(&self) -> Result<i64, String> {
        self.last.width.ok_or_else(|| missing("width"))
    }

    fn height(&self) -> Result<i64, String> {
        self.last.height.ok_or_else(|| missing("height"))
    }

    fn rectangle(&mut self, r: &mut Reader<'_>) -> Result<(), String> {
        let info = r.byte()?;
        let layer = self.layer(r, info)?;
        self.sizes(r, info)?;
        if has(info, 0x80) {
            if has(info, 0x20) {
                return Err("a square has a height of its own".into());
            }
            self.last.height = self.last.width;
        }
        let (w, h) = (self.width()?, self.height()?);
        let shape = (w > 0 && h > 0).then_some(Shape::Rect(Rect::new(0, 0, w, h)));
        self.add(r, info, layer, shape)
    }

    fn polygon(&mut self, r: &mut Reader<'_>) -> Result<(), String> {
        let info = r.byte()?;
        let layer = self.layer(r, info)?;
        let new = has(info, 0x20).then(|| r.points(true).map(Rc::new));
        let points = or_last(&mut self.last.polygon, new.transpose()?, "corners")?;
        self.count(points.len(), 1)?;
        self.add(r, info, layer, area(points.to_vec()))
    }

    fn path(&mut self, r: &mut Reader<'_>) -> Result<(), String> {
        let info = r.byte()?;
        let layer = self.layer(r, info)?;
        let half = has(info, 0x40).then(|| r.number().and_then(length));
        let half = or_last(&mut self.last.half_width, half.transpose()?, "width")?;
        if has(info, 0x80) {
            let ends = r.number()?;
            for (i, shift) in [(0, 2), (1, 0)] {
                self.last.ends[i] = match ends >> shift & 3 {
                    0 => self.last.ends[i],
                    1 => Some(0),
                    2 => Some(half),
                    _ => Some(r.signed()?),
                };
            }
        }
        let new = has(info, 0x20).then(|| r.points(false).map(Rc::new));
        let points = or_last(&mut self.last.path, new.transpose()?, "points")?;
        self.count(points.len(), 1)?;
        let [Some(start), Some(end)] = self.last.ends else {
            return Err(missing("ends"));
        };
        let mut shape = None;
        if half > 0 && points.len() > 1 {
            let end = match (start, end) {
                (0, 0) => PathEnd::Flush,
                (a, b) if a == half && b == half => PathEnd::Square,
                (a, b) => {
                    return Err(format!(
                        "paths with custom end extensions ({a} and {b}) are not supported"
                    ));
                }
            };
            shape = Path::new(points.to_vec(), half * 2, end).map(Shape::Path);
        }
        self.add(r, info, layer, shape)
    }

    /// A shape with two parallel sides, and a box around it that touches all four
    /// of its corners.
    fn trapezoid(&mut self, r: &mut Reader<'_>, id: u64) -> Result<(), String> {
        let info = r.byte()?;
        let layer = self.layer(r, info)?;
        self.sizes(r, info)?;
        let mut delta = |known: bool| if known { r.signed() } else { Ok(0) };
        let a = delta(id != rt::TRAPEZOID_B)?;
        let b = delta(id != rt::TRAPEZOID_A)?;
        let (w, h) = (self.width()?, self.height()?);
        let upright = has(info, 0x80);
        // The sides that are parallel are as long as this at most.
        let long = if upright { h } else { w };
        if a.saturating_abs() > long || b.saturating_abs() > long {
            return Err("a trapezoid doesn't fit in its box".into());
        }
        // Where the two sides start and end.
        let (one, other) = ((a.max(0), long + b.min(0)), ((-a).max(0), long - b.max(0)));
        if one.0 > one.1 || other.0 > other.1 {
            return Err("a trapezoid has sides that cross".into());
        }
        let p = Point::new;
        let corners = if upright {
            vec![p(0, one.0), p(0, one.1), p(w, other.1), p(w, other.0)]
        } else {
            vec![p(one.0, h), p(one.1, h), p(other.1, 0), p(other.0, 0)]
        };
        self.add(r, info, layer, area(corners))
    }

    /// One of 26 shapes with a number, whose slanted sides all have 45°.
    fn ready_trapezoid(&mut self, r: &mut Reader<'_>) -> Result<(), String> {
        let info = r.byte()?;
        let layer = self.layer(r, info)?;
        let kind = has(info, 0x80).then(|| r.number()).transpose()?;
        let kind = or_last(&mut self.last.trapezoid, kind, "kind of trapezoid")?;
        self.sizes(r, info)?;
        // Some have only one size.
        match kind {
            16..=19 | 25 => self.last.height = Some(self.width()?),
            20 | 21 => self.last.width = Some(length(2 * self.height()? as u64)?),
            22 | 23 => self.last.height = Some(length(2 * self.width()? as u64)?),
            _ => {}
        }
        let (w, h) = (self.width()?, self.height()?);
        let fits = match kind {
            0..=3 | 6 | 7 => w >= h,
            4 | 5 => w >= 2 * h,
            8..=11 | 14 | 15 => h >= w,
            12 | 13 => h >= 2 * w,
            _ => true,
        };
        if !fits {
            return Err("a trapezoid doesn't fit in its box".into());
        }
        let corners: &[(i64, i64)] = match kind {
            0 => &[(0, 0), (0, h), (w - h, h), (w, 0)],
            1 => &[(0, 0), (0, h), (w, h), (w - h, 0)],
            2 => &[(0, 0), (h, h), (w, h), (w, 0)],
            3 => &[(h, 0), (0, h), (w, h), (w, 0)],
            4 => &[(0, 0), (h, h), (w - h, h), (w, 0)],
            5 => &[(h, 0), (0, h), (w, h), (w - h, 0)],
            6 => &[(0, 0), (h, h), (w, h), (w - h, 0)],
            7 => &[(h, 0), (0, h), (w - h, h), (w, 0)],
            8 => &[(0, 0), (0, h), (w, h - w), (w, 0)],
            9 => &[(0, 0), (0, h - w), (w, h), (w, 0)],
            10 => &[(0, 0), (0, h), (w, h), (w, w)],
            11 => &[(0, w), (0, h), (w, h), (w, 0)],
            12 => &[(0, 0), (0, h), (w, h - w), (w, w)],
            13 => &[(0, w), (0, h - w), (w, h), (w, 0)],
            14 => &[(0, 0), (0, h - w), (w, h), (w, w)],
            15 => &[(0, w), (0, h), (w, h - w), (w, 0)],
            16 => &[(0, 0), (0, w), (w, 0)],
            17 => &[(0, 0), (0, w), (w, w)],
            18 => &[(0, 0), (w, w), (w, 0)],
            19 => &[(0, w), (w, w), (w, 0)],
            20 => &[(0, 0), (h, h), (w, 0)],
            21 => &[(0, h), (w, h), (h, 0)],
            22 => &[(0, 0), (0, h), (w, w)],
            23 => &[(w, 0), (0, w), (w, h)],
            24 | 25 => &[(0, 0), (0, h), (w, h), (w, 0)],
            k => return Err(format!("unknown kind of trapezoid {k}")),
        };
        let corners = corners.iter().map(|&(x, y)| Point::new(x, y)).collect();
        self.add(r, info, layer, area(corners))
    }

    fn text(&mut self, r: &mut Reader<'_>) -> Result<(), String> {
        let info = r.byte()?;
        let text = has(info, 0x40).then(|| name(r, has(info, 0x20)));
        let text = or_last(&mut self.last.text, text.transpose()?, "text")?;
        let layer = has(info, 0x01).then(|| r.number()).transpose()?;
        let layer = or_last(&mut self.last.text_layer, layer, "layer")?;
        let kind = has(info, 0x02).then(|| r.number()).transpose()?;
        let kind = or_last(&mut self.last.text_type, kind, "text type")?;
        let (layer, kind) = layer_numbers(layer, kind)?;
        let (at, copies) = self.position(r, info, [0x10, 0x08, 0x04], |l| &mut l.text_at)?;
        self.count(1, copies.as_ref().map_or(1, |c| c.len()))?;
        let layer = self.map.label_name(layer, kind);
        for at in all_places(at, copies.as_deref())? {
            let cell = self.cell();
            cell.texts.push(text.clone());
            cell.raw.labels.push(RawLabel {
                layer: layer.clone(),
                text: String::new(),
                at,
                pin: true,
            });
        }
        Ok(())
    }

    fn placement(&mut self, r: &mut Reader<'_>, id: u64) -> Result<(), String> {
        let info = r.byte()?;
        let placed = has(info, 0x80).then(|| name(r, has(info, 0x40)));
        let placed = or_last(&mut self.last.cell, placed.transpose()?, "cell")?;
        let quarters = if id == rt::PLACEMENT {
            info >> 1 & 3
        } else {
            let scale = if has(info, 0x04) { r.real()? } else { 1.0 };
            if scale.is_nan() || (scale - 1.0).abs() > 1e-12 {
                return Err(format!(
                    "a placed cell is magnified ×{scale}; ICLP does not support scaling"
                ));
            }
            let angle = if has(info, 0x02) { r.real()? } else { 0.0 };
            let turns = (angle.rem_euclid(360.0) / 90.0).round();
            let off = (angle.rem_euclid(360.0) - turns * 90.0).abs();
            if off.is_nan() || off > 1e-9 {
                return Err(format!(
                    "a placed cell is rotated {angle}°; only multiples of 90° are supported"
                ));
            }
            turns as u8 % 4
        };
        let orient = match (has(info, 0x01), quarters) {
            (false, 0) => Orientation::R0,
            (false, 1) => Orientation::R90,
            (false, 2) => Orientation::R180,
            (false, _) => Orientation::R270,
            (true, 0) => Orientation::MX,
            (true, 1) => Orientation::MXR90,
            (true, 2) => Orientation::MY,
            (true, _) => Orientation::MYR90,
        };
        let (at, copies) = self.position(r, info, [0x20, 0x10, 0x08], |l| &mut l.cell_at)?;
        let array = copies.as_deref().and_then(straight);
        let copies = copies.as_deref();
        self.count(1, copies.filter(|_| array.is_none()).map_or(1, Copies::len))?;
        let mut places = all_places(at, copies)?;
        if array.is_some() {
            places.truncate(1);
        }
        for at in places {
            let cell = self.cell();
            cell.placed.push(placed.clone());
            cell.raw.instances.push(RawInstance {
                cell: String::new(),
                transform: Transform::new(orient, at),
                name: None,
                array,
            });
        }
        Ok(())
    }

    /// Fills in the names, and builds the design.
    fn finish(mut self) -> Result<Loaded, Error> {
        let mut warnings = Vec::new();
        let mut cells = Vec::new();
        let mut blank = 0;
        for c in std::mem::take(&mut self.cells) {
            let mut raw = c.raw;
            raw.name = self.cell_names.get(c.name).map_err(Error::Design)?;
            let inside = |m: String| Error::Design(format!("in cell {:?}: {m}", raw.name));
            for (i, name) in raw.instances.iter_mut().zip(c.placed) {
                i.cell = self.cell_names.get(name).map_err(inside)?;
            }
            for (mut label, text) in std::mem::take(&mut raw.labels).into_iter().zip(c.texts) {
                let given = self.text_strings.get(text).map_err(inside)?;
                let Some(text) = Label::clean(&given) else {
                    blank += 1;
                    continue;
                };
                if text != given {
                    warnings.push(format!("changed the label {given:?} to {text:?}"));
                }
                self.know_layer(&label.layer);
                label.text = text;
                raw.labels.push(label);
            }
            cells.push(raw);
        }
        for (n, before, one, many, after) in [
            (
                blank,
                "skipped",
                "text label",
                "text labels",
                " with nothing in them",
            ),
            (
                self.properties,
                "ignored",
                "element property",
                "element properties",
                "",
            ),
            (
                self.degenerate,
                "skipped",
                "shape",
                "shapes",
                " with no area",
            ),
            (
                self.extensions,
                "skipped",
                "record",
                "records",
                " that only some other program understands",
            ),
        ] {
            if n > 0 {
                let what = if n == 1 { one } else { many };
                warnings.push(format!("{before} {n} {what}{after}"));
            }
        }
        let library = build(RawLibrary {
            // The format has no name for the whole design.
            name: "library".into(),
            dbu_per_micron: self.dbu_per_micron.expect("read at the start"),
            technology: self.map.technology().map(str::to_owned),
            layers: self.layers,
            cells,
        })?;
        Ok(Loaded { library, warnings })
    }
}

fn layer_numbers(layer: u64, datatype: u64) -> Result<(u16, u16), String> {
    match (u16::try_from(layer), u16::try_from(datatype)) {
        (Ok(l), Ok(d)) => Ok((l, d)),
        _ => Err(format!(
            "layer {layer}/{datatype} has a number above 65535, which ICLP doesn't support"
        )),
    }
}

fn name(r: &mut Reader<'_>, numbered: bool) -> Result<Name, String> {
    Ok(if numbered {
        Name::Number(r.number()?)
    } else {
        Name::Text(r.string()?)
    })
}

/// Where something and all its copies are.
fn all_places(at: Point, copies: Option<&Copies>) -> Result<Vec<Point>, String> {
    let Some(copies) = copies else {
        return Ok(vec![at]);
    };
    let all = copies.all()?.into_iter();
    all.map(|d| {
        let place = checked_add(at, d).filter(|p| in_reach(*p));
        place.ok_or_else(|| "a copy is too far from the origin".into())
    })
    .collect()
}

/// The copies as an array, which has straight columns and rows.
fn straight(copies: &Copies) -> Option<Array> {
    let Copies::Grid([(a, across), (b, up)]) = *copies else {
        return None;
    };
    let (a, b) = (a as u32, b as u32);
    if across.y == 0 && up.x == 0 {
        Array::new(a, b, Point::new(across.x, up.y))
    } else if across.x == 0 && up.y == 0 {
        Array::new(b, a, Point::new(up.x, across.y))
    } else {
        None
    }
}

/// Where the tables of names are, which isn't needed to read a file in order.
fn tables(r: &mut Reader<'_>) -> Result<(), String> {
    for _ in 0..12 {
        r.number()?;
    }
    Ok(())
}

/// Skips a property.
fn property(r: &mut Reader<'_>) -> Result<(), String> {
    let info = r.byte()?;
    if has(info, 0x04) {
        name(r, has(info, 0x02))?;
    }
    if has(info, 0x08) {
        return Ok(());
    }
    let values = match u64::from(info >> 4) {
        15 => r.number()?,
        n => n,
    };
    for _ in 0..values {
        match r.number()? {
            kind @ 0..=7 => {
                r.real_of(kind)?;
            }
            8 | 9 | 13..=15 => {
                r.number()?;
            }
            10..=12 => {
                r.string()?;
            }
            k => return Err(format!("unknown type of property value {k}")),
        }
    }
    Ok(())
}

/// Reads a compressed block.
fn unpack(r: &mut Reader<'_>) -> Result<Vec<u8>, String> {
    let kind = r.number()?;
    if kind != 0 {
        return Err(format!("unknown type of compression {kind}"));
    }
    let (size, packed) = (r.number()?, r.number()?);
    let packed = r.take(packed)?;
    if size > MOST_UNPACKED {
        return Err("a compressed block is too large".into());
    }
    let plain = miniz_oxide::inflate::decompress_to_vec_with_limit(packed, size as usize)
        .map_err(|_| "a compressed block is damaged")?;
    if plain.len() as u64 != size {
        return Err("a compressed block doesn't have the size that it says".into());
    }
    Ok(plain)
}
