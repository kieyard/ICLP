// SPDX-License-Identifier: GPL-2.0-or-later
//! Writes OASIS files.

use super::code::{MAGIC, Writer, crc32, in_reach, rt};
use crate::Error;
use crate::gds::LayerMap;
use iclp_db::{Array, Cell, CellId, LayerId, Library, Shape};
use iclp_geom::{Orientation, PathEnd, Point};
use std::collections::{BTreeMap, HashMap};

/// The numbers of a layer and those of its labels.
type Numbers = ((u16, u16), (u16, u16));

/// Encodes a library as OASIS bytes. The same design always gives the same
/// bytes, as the format has no dates.
///
/// Fails, listing every problem layer at once, if a layer has no numbers in
/// `map`.
pub fn write(lib: &Library, map: &LayerMap) -> Result<Vec<u8>, Error> {
    let mut numbers: BTreeMap<LayerId, Numbers> = BTreeMap::new();
    let mut unmapped = Vec::new();
    for (_, cell) in lib.cells() {
        for l in cell.layers().chain(cell.labels().map(|(_, l)| l.layer)) {
            let name = lib.layer_name(l).unwrap_or("?");
            match map.numbers(name) {
                Some(n) => {
                    numbers.insert(l, (n, map.label_numbers(name).unwrap_or(n)));
                }
                None => unmapped.push(name.to_owned()),
            }
        }
    }
    if !unmapped.is_empty() {
        unmapped.sort();
        unmapped.dedup();
        return Err(Error::OasisExport(format!(
            "no layer numbers for {}; add them to the technology file",
            unmapped.join(", ")
        )));
    }

    let mut w = Writer::default();
    w.buf.extend_from_slice(MAGIC);
    w.number(rt::START);
    w.string("1.0");
    // The type of number (a whole one), then units per micrometre.
    w.number(0);
    w.number(u64::from(lib.dbu_per_micron()));
    // Six tables could say here where the names are. Zeros mean that readers
    // have to look, which takes them no time as the names come next.
    for _ in 0..13 {
        w.number(0);
    }
    let order = crate::bottom_up(lib);
    let mut cells = HashMap::new();
    for (i, &id) in order.iter().enumerate() {
        w.number(rt::CELLNAME);
        w.string(lib.cell(id).expect("listed cells exist").name());
        cells.insert(id, i as u64);
    }
    let mut named: Vec<_> = numbers.iter().collect();
    named.sort_by_key(|(_, n)| **n);
    for (&l, ((layer, datatype), _)) in named {
        // Names that are only numbers say nothing new.
        let name = lib.layer_name(l).unwrap_or("?");
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        w.number(rt::LAYERNAME);
        w.string(name);
        for n in [layer, datatype] {
            // An interval with one number in it.
            w.number(3);
            w.number(u64::from(*n));
        }
    }
    for id in order {
        let cell = lib.cell(id).expect("listed cells exist");
        w.number(rt::CELL_NUMBERED);
        w.number(cells[&id]);
        let mut inside = CellWriter::new(cell.name());
        inside.cell(cell, &numbers, &cells)?;
        let plain = inside.w.buf;
        let small = miniz_oxide::deflate::compress_to_vec(&plain, 9);
        if small.len() + 8 < plain.len() {
            w.number(rt::CBLOCK);
            w.number(0);
            w.number(plain.len() as u64);
            w.number(small.len() as u64);
            w.buf.extend_from_slice(&small);
        } else {
            w.buf.extend_from_slice(&plain);
        }
    }
    // The last record has 256 bytes, so that a reader can find it from the end.
    w.number(rt::END);
    w.number(248);
    w.buf.extend_from_slice(&[0; 248]);
    w.number(1);
    let sum = crc32(&w.buf);
    w.buf.extend_from_slice(&sum.to_le_bytes());
    Ok(w.buf)
}

/// Writes the contents of one cell. A record leaves out whatever is the same as
/// in the one before.
struct CellWriter<'a> {
    w: Writer,
    name: &'a str,
    layer: Option<(u16, u16)>,
    size: Option<(i64, i64)>,
    /// Where the last shape, placed cell and label were.
    shape_at: Point,
    cell_at: Point,
    label_at: Point,
    placed: Option<u64>,
    label_layer: Option<(u16, u16)>,
}

impl<'a> CellWriter<'a> {
    fn new(name: &'a str) -> Self {
        let zero = Point::new(0, 0);
        CellWriter {
            w: Writer::default(),
            name,
            layer: None,
            size: None,
            shape_at: zero,
            cell_at: zero,
            label_at: zero,
            placed: None,
            label_layer: None,
        }
    }

    /// Checks that something isn't further out than ICLP itself would read.
    fn near(&self, points: impl IntoIterator<Item = Point>) -> Result<(), Error> {
        match points.into_iter().find(|p| !in_reach(*p)) {
            None => Ok(()),
            Some(p) => Err(Error::OasisExport(format!(
                "cell {:?} has something at {}, {}, which is too far from the origin",
                self.name, p.x, p.y
            ))),
        }
    }

    fn cell(
        &mut self,
        cell: &Cell,
        numbers: &BTreeMap<LayerId, Numbers>,
        cells: &HashMap<CellId, u64>,
    ) -> Result<(), Error> {
        // Positions are relative to the last one, as small numbers are shorter.
        self.w.number(rt::XYRELATIVE);

        let mut by_layer: BTreeMap<(u16, u16), Vec<&Shape>> = BTreeMap::new();
        for (_, layer, shape) in cell.shapes() {
            by_layer.entry(numbers[&layer].0).or_default().push(shape);
        }
        for (layer, shapes) in by_layer {
            let mut sizes: BTreeMap<(i64, i64), Vec<Point>> = BTreeMap::new();
            for shape in shapes {
                match shape {
                    Shape::Rect(r) => {
                        self.near([Point::new(r.x0, r.y0), Point::new(r.x1, r.y1)])?;
                        if r.is_empty() {
                            return Err(Error::OasisExport(format!(
                                "cell {:?} has a rectangle with zero width or height",
                                self.name
                            )));
                        }
                        let size = (r.x1 - r.x0, r.y1 - r.y0);
                        sizes.entry(size).or_default().push(Point::new(r.x0, r.y0));
                    }
                    Shape::Polygon(p) => {
                        let points = p.points();
                        self.near(points.iter().copied())?;
                        self.shape(rt::POLYGON, 0x20, layer, points[0], |w| {
                            w.points(points, true);
                        });
                    }
                    Shape::Path(p) => {
                        self.near(p.points.iter().copied())?;
                        self.near([Point::new(p.width, 0)])?;
                        self.shape(rt::PATH, 0xE0, layer, p.points[0], |w| {
                            w.number(p.width as u64 / 2);
                            // The same at both ends: flush, or half the width.
                            w.number(match p.end {
                                PathEnd::Flush => 0b0101,
                                PathEnd::Square => 0b1010,
                            });
                            w.points(&p.points, false);
                        });
                    }
                }
            }
            for (size, mut places) in sizes {
                places.sort_by_key(|p| (p.y, p.x));
                // Copies in the same place go in another record, as some
                // programs keep only one of them.
                while !places.is_empty() {
                    let mut again = Vec::new();
                    places.dedup_by(|b, a| {
                        let same = a == b;
                        again.extend(same.then_some(*b));
                        same
                    });
                    self.rectangles(layer, size, &places);
                    places = again;
                }
            }
        }

        for (_, l) in cell.labels() {
            self.near([l.at])?;
            let layer = numbers[&l.layer].1;
            let known = self.label_layer.replace(layer) == Some(layer);
            self.w.number(rt::TEXT);
            self.w.byte(if known { 0x58 } else { 0x5B });
            self.w.string(&l.text);
            if !known {
                self.w.number(u64::from(layer.0));
                self.w.number(u64::from(layer.1));
            }
            self.w.signed(l.at.x - self.label_at.x);
            self.w.signed(l.at.y - self.label_at.y);
            self.label_at = l.at;
        }

        for (_, i) in cell.instances() {
            let at = i.transform.offset;
            self.near([at])?;
            if let Some(a) = i.array {
                let last = |from: i64, n: u32, pitch: i64| {
                    from.saturating_add(i64::from(n - 1).saturating_mul(pitch))
                };
                self.near([Point::new(
                    last(at.x, a.columns, a.pitch.x),
                    last(at.y, a.rows, a.pitch.y),
                )])?;
            }
            let id = cells[&i.cell];
            let known = self.placed.replace(id) == Some(id);
            // Bit 0 flips the cell, before the quarter turns in the next two.
            let turned = match i.transform.orient {
                Orientation::R0 => 0,
                Orientation::R90 => 0x02,
                Orientation::R180 => 0x04,
                Orientation::R270 => 0x06,
                Orientation::MX => 0x01,
                Orientation::MXR90 => 0x03,
                Orientation::MY => 0x05,
                Orientation::MYR90 => 0x07,
            };
            let info = 0x30 | turned | if known { 0 } else { 0xC0 };
            self.w.number(rt::PLACEMENT);
            self.w.byte(info | if i.array.is_some() { 0x08 } else { 0 });
            if !known {
                self.w.number(id);
            }
            self.w.signed(at.x - self.cell_at.x);
            self.w.signed(at.y - self.cell_at.y);
            self.cell_at = at;
            if let Some(a) = i.array {
                array(&mut self.w, &a);
            }
        }
        Ok(())
    }

    /// A polygon or a wire. `parts` are the bits for what `rest` writes.
    fn shape(
        &mut self,
        record: u64,
        parts: u8,
        layer: (u16, u16),
        at: Point,
        rest: impl FnOnce(&mut Writer),
    ) {
        self.w.number(record);
        self.start(parts | 0x18, layer);
        rest(&mut self.w);
        self.place(at);
    }

    /// The bits that say what is in a record, and its layer if that is new.
    fn start(&mut self, parts: u8, layer: (u16, u16)) {
        let known = self.layer.replace(layer) == Some(layer);
        self.w.byte(parts | if known { 0 } else { 0x03 });
        if !known {
            self.w.number(u64::from(layer.0));
            self.w.number(u64::from(layer.1));
        }
    }

    fn place(&mut self, at: Point) {
        self.w.signed(at.x - self.shape_at.x);
        self.w.signed(at.y - self.shape_at.y);
        self.shape_at = at;
    }

    /// Rectangles with one size on a layer, as one record.
    fn rectangles(&mut self, layer: (u16, u16), size: (i64, i64), at: &[Point]) {
        let known = self.size.replace(size) == Some(size);
        let square = size.0 == size.1;
        let sized = match (known, square) {
            (true, _) => 0,
            (false, true) => 0xC0,
            (false, false) => 0x60,
        };
        let repeated = if at.len() > 1 { 0x04 } else { 0 };
        self.w.number(rt::RECTANGLE);
        self.start(sized | repeated | 0x18, layer);
        if !known {
            self.w.number(size.0 as u64);
            if !square {
                self.w.number(size.1 as u64);
            }
        }
        self.place(at[0]);
        if at.len() > 1 {
            repeat(&mut self.w, at);
        }
    }
}

/// Says where all the copies are, of which there are at least two. They are in
/// order, from the bottom up and then from the left.
fn repeat(w: &mut Writer, at: &[Point]) {
    let n = at.len();
    let columns = at.iter().take_while(|p| p.y == at[0].y).count();
    let rows = n / columns;
    let across = if columns > 1 { at[1].x - at[0].x } else { 0 };
    let up = if rows > 1 { at[columns].y - at[0].y } else { 0 };
    let grid = n == columns * rows
        && at.iter().enumerate().all(|(i, p)| {
            let (c, r) = ((i % columns) as i64, (i / columns) as i64);
            *p == Point::new(at[0].x + c * across, at[0].y + r * up)
        });
    let even = Array::new(columns as u32, rows as u32, Point::new(across, up));
    if let Some(a) = even.filter(|_| grid) {
        array(w, &a);
        return;
    }
    // Anywhere: each step from one copy to the next.
    w.number(10);
    w.number(n as u64 - 2);
    for pair in at.windows(2) {
        w.step(pair[1] - pair[0]);
    }
}

/// Copies in straight columns and rows.
fn array(w: &mut Writer, a: &Array) {
    let (columns, rows) = (u64::from(a.columns), u64::from(a.rows));
    match (columns, rows) {
        (_, 1) if a.pitch.x >= 0 => {
            w.number(2);
            w.number(columns - 2);
            w.number(a.pitch.x as u64);
        }
        (1, _) if a.pitch.y >= 0 => {
            w.number(3);
            w.number(rows - 2);
            w.number(a.pitch.y as u64);
        }
        (_, 1) | (1, _) => {
            w.number(9);
            w.number(columns.max(rows) - 2);
            w.step(if rows == 1 {
                Point::new(a.pitch.x, 0)
            } else {
                Point::new(0, a.pitch.y)
            });
        }
        _ if a.pitch.x >= 0 && a.pitch.y >= 0 => {
            w.number(1);
            w.number(columns - 2);
            w.number(rows - 2);
            w.number(a.pitch.x as u64);
            w.number(a.pitch.y as u64);
        }
        _ => {
            w.number(8);
            w.number(columns - 2);
            w.number(rows - 2);
            w.step(Point::new(a.pitch.x, 0));
            w.step(Point::new(0, a.pitch.y));
        }
    }
}
