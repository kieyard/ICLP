// SPDX-License-Identifier: GPL-2.0-or-later
//! GDSII stream format, the industry's standard for exchanging layout.
//!
//! Foundries, KLayout, Magic and every commercial tool read GDSII. A GDSII
//! file knows layers only by number (layer 66, datatype 20, …), so reading
//! and writing need a [`LayerMap`], normally built from the technology with
//! [`LayerMap::from_technology`].
//!
//! Supported: boundaries, boxes, paths with flush or square ends, cell
//! references (SREF) and arrays (AREF), with
//! any of the eight Manhattan orientations. Text becomes labels. GDSII has no
//! way to say which labels are pins, so all are read as pins. Nodes are skipped
//! with a warning. Magnified or off-angle references, round path ends and
//! odd path widths are refused, because ICLP cannot represent them exactly.

mod record;

use crate::build::{RawCell, RawInstance, RawLabel, RawLibrary, area, build};
use crate::{Error, Loaded};
use iclp_db::{Array, Label, Library, Shape};
use iclp_geom::{Orientation, Path, PathEnd, Point, Transform};
use iclp_tech::Technology;
use record::{RecordReader, RecordWriter, rt};
use std::collections::HashMap;

/// Maps ICLP layer names to GDSII layer and datatype numbers.
///
/// A layer name that is not in the map is written using its own name if it
/// looks like `"66/20"` or `"66"`; anything else is an error. GDSII numbers
/// not in the map are read as layers named `"layer/datatype"`, so nothing is
/// lost.
#[derive(Debug, Clone, Default)]
pub struct LayerMap {
    technology: Option<String>,
    by_name: HashMap<String, (u16, u16)>,
    by_number: HashMap<(u16, u16), String>,
    /// Layers whose labels have numbers of their own.
    labels: HashMap<String, (u16, u16)>,
}

impl LayerMap {
    /// An empty map: every layer is known only by its numbers.
    pub fn new() -> Self {
        LayerMap::default()
    }

    /// The map defined by a technology's `gds` entries. Libraries read with
    /// it are marked as drawn in that technology.
    pub fn from_technology(tech: &Technology) -> Self {
        let mut map = LayerMap {
            technology: Some(tech.name.clone()),
            ..LayerMap::default()
        };
        for l in &tech.layers {
            map.insert(&l.name, l.gds.layer, l.gds.datatype);
            if let Some(t) = l.label {
                map.labels.insert(l.name.clone(), (t.layer, t.datatype));
            }
        }
        map
    }

    /// Adds or replaces one mapping.
    pub fn insert(&mut self, name: &str, layer: u16, datatype: u16) {
        self.by_name.insert(name.to_owned(), (layer, datatype));
        self.by_number.insert((layer, datatype), name.to_owned());
    }

    /// The GDSII numbers for a layer name.
    pub fn numbers(&self, name: &str) -> Option<(u16, u16)> {
        if let Some(&n) = self.by_name.get(name) {
            return Some(n);
        }
        match name.split_once('/') {
            Some((l, d)) => Some((l.parse().ok()?, d.parse().ok()?)),
            None => Some((name.parse().ok()?, 0)),
        }
    }

    /// The layer name for GDSII numbers.
    pub fn name(&self, layer: u16, datatype: u16) -> String {
        self.by_number
            .get(&(layer, datatype))
            .cloned()
            .unwrap_or_else(|| format!("{layer}/{datatype}"))
    }

    /// The numbers that labels on a layer are written with, if they have their own.
    pub fn label_numbers(&self, layer: &str) -> Option<(u16, u16)> {
        self.labels.get(layer).copied()
    }

    /// The technology that the map is from.
    pub(crate) fn technology(&self) -> Option<&str> {
        self.technology.as_deref()
    }

    /// The layer a label belongs to. Text often has a number of its own next
    /// to that of the wire it names, so if only one known layer has the same
    /// layer number, it is that one.
    pub(crate) fn label_name(&self, layer: u16, texttype: u16) -> String {
        let mut own = self.labels.iter();
        if let Some((name, _)) = own.find(|(_, n)| **n == (layer, texttype)) {
            return name.clone();
        }
        if !self.by_number.contains_key(&(layer, texttype)) {
            let mut same = self.by_number.iter().filter(|(n, _)| n.0 == layer);
            if let (Some((_, name)), None) = (same.next(), same.next()) {
                return name.clone();
            }
        }
        self.name(layer, texttype)
    }
}

/// A date and time stored in GDSII headers (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timestamp {
    /// Full year, e.g. 2026.
    pub year: u16,
    /// 1–12.
    pub month: u16,
    /// 1–31.
    pub day: u16,
    /// 0–23.
    pub hour: u16,
    /// 0–59.
    pub minute: u16,
    /// 0–59.
    pub second: u16,
}

impl Timestamp {
    /// The current time, from the system clock.
    pub fn now() -> Self {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self::from_unix(secs)
    }

    /// Converts seconds since 1970-01-01 00:00 UTC.
    pub fn from_unix(secs: u64) -> Self {
        let days = (secs / 86_400) as i64;
        let rem = secs % 86_400;
        // Howard Hinnant's days-to-civil algorithm.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Timestamp {
            year: year as u16,
            month: month as u16,
            day: day as u16,
            hour: (rem / 3600) as u16,
            minute: (rem / 60 % 60) as u16,
            second: (rem % 60) as u16,
        }
    }

    fn fields(&self) -> [i16; 6] {
        [
            self.year as i16,
            self.month as i16,
            self.day as i16,
            self.hour as i16,
            self.minute as i16,
            self.second as i16,
        ]
    }
}

/// Settings for [`write()`].
#[derive(Debug, Clone)]
pub struct WriteOptions {
    /// Stored as the creation and modification time of the library and of
    /// every cell. Set a fixed value for byte-for-byte reproducible files.
    pub timestamp: Timestamp,
}

impl Default for WriteOptions {
    fn default() -> Self {
        WriteOptions {
            timestamp: Timestamp::now(),
        }
    }
}

/// Largest GDSII array (AREF) the reader accepts. A damaged or hostile file
/// could otherwise ask for a billion copies.
const MAX_ARRAY_MEMBERS: i64 = Array::MOST as i64;

/// Most columns or rows one AREF can have.
const MAX_AREF_SIDE: u32 = i16::MAX as u32;

/// Most points one XY record can hold (the record length is 16 bits).
const MAX_XY_POINTS: usize = (u16::MAX as usize - 4) / 8;

fn coord(v: i64, what: &dyn Fn() -> String) -> Result<i32, Error> {
    i32::try_from(v).map_err(|_| {
        Error::GdsExport(format!(
            "{} has a coordinate ({v}) too large for GDSII, which stores 32-bit numbers",
            what()
        ))
    })
}

fn orientation_to_gds(o: Orientation) -> (bool, i16) {
    match o {
        Orientation::R0 => (false, 0),
        Orientation::R90 => (false, 90),
        Orientation::R180 => (false, 180),
        Orientation::R270 => (false, 270),
        Orientation::MX => (true, 0),
        Orientation::MXR90 => (true, 90),
        Orientation::MY => (true, 180),
        Orientation::MYR90 => (true, 270),
    }
}

fn orientation_from_gds(reflect: bool, angle: i64) -> Orientation {
    match (reflect, angle) {
        (false, 0) => Orientation::R0,
        (false, 90) => Orientation::R90,
        (false, 180) => Orientation::R180,
        (false, _) => Orientation::R270,
        (true, 0) => Orientation::MX,
        (true, 90) => Orientation::MXR90,
        (true, 180) => Orientation::MY,
        (true, _) => Orientation::MYR90,
    }
}

/// Encodes a library as GDSII bytes.
///
/// Fails, listing every problem layer at once, if a layer has no GDSII
/// numbers in `map`.
pub fn write(lib: &Library, map: &LayerMap, options: &WriteOptions) -> Result<Vec<u8>, Error> {
    let mut numbers = HashMap::new();
    let mut unmapped = Vec::new();
    for (_, cell) in lib.cells() {
        for l in cell.layers().chain(cell.labels().map(|(_, l)| l.layer)) {
            let name = lib.layer_name(l).unwrap_or("?");
            match map.numbers(name) {
                Some(n) => {
                    numbers.insert(l, n);
                }
                None => unmapped.push(name.to_owned()),
            }
        }
    }
    if !unmapped.is_empty() {
        unmapped.sort();
        unmapped.dedup();
        return Err(Error::GdsExport(format!(
            "no GDSII layer numbers for {}; add them to the technology file",
            unmapped.join(", ")
        )));
    }

    let dbu = f64::from(lib.dbu_per_micron());
    let time = options.timestamp.fields();
    let mut w = RecordWriter::default();
    w.i16s(rt::HEADER, &[600]);
    w.i16s(rt::BGNLIB, &[time, time].concat());
    w.string(rt::LIBNAME, lib.name());
    // Size of one database unit in user units (micrometres), then in metres.
    // Written as 1/x so each is the correctly rounded value (1e-6 / 1000.0
    // is not quite the same number as 1e-9).
    w.reals(rt::UNITS, &[1.0 / dbu, 1.0 / (dbu * 1e6)]);

    for id in crate::bottom_up(lib) {
        let cell = lib.cell(id).expect("listed cells exist");
        w.i16s(rt::BGNSTR, &[time, time].concat());
        w.string(rt::STRNAME, cell.name());
        let cell_name = cell.name();

        for (_, layer, shape) in cell.shapes() {
            let (gl, gd) = numbers[&layer];
            let what = || format!("a shape in cell {cell_name:?}");
            match shape {
                Shape::Rect(r) if r.is_empty() => {
                    return Err(Error::GdsExport(format!(
                        "cell {cell_name:?} has a rectangle with zero width or height"
                    )));
                }
                Shape::Rect(r) => {
                    let (x0, y0, x1, y1) = (
                        coord(r.x0, &what)?,
                        coord(r.y0, &what)?,
                        coord(r.x1, &what)?,
                        coord(r.y1, &what)?,
                    );
                    w.none(rt::BOUNDARY);
                    w.i16s(rt::LAYER, &[gl as i16]);
                    w.i16s(rt::DATATYPE, &[gd as i16]);
                    w.i32s(rt::XY, &[x0, y0, x1, y0, x1, y1, x0, y1, x0, y0]);
                    w.none(rt::ENDEL);
                }
                Shape::Polygon(p) => {
                    let pts = p.points();
                    if pts.len() + 1 > MAX_XY_POINTS {
                        return Err(Error::GdsExport(format!(
                            "cell {cell_name:?} has a polygon with {} corners; GDSII allows at most {}",
                            pts.len(),
                            MAX_XY_POINTS - 1
                        )));
                    }
                    let mut xy = Vec::with_capacity(pts.len() * 2 + 2);
                    for q in pts.iter().chain(std::iter::once(&pts[0])) {
                        xy.push(coord(q.x, &what)?);
                        xy.push(coord(q.y, &what)?);
                    }
                    w.none(rt::BOUNDARY);
                    w.i16s(rt::LAYER, &[gl as i16]);
                    w.i16s(rt::DATATYPE, &[gd as i16]);
                    w.i32s(rt::XY, &xy);
                    w.none(rt::ENDEL);
                }
                Shape::Path(p) => {
                    if p.points.len() > MAX_XY_POINTS {
                        return Err(Error::GdsExport(format!(
                            "cell {cell_name:?} has a path with {} points; GDSII allows at most {MAX_XY_POINTS}",
                            p.points.len()
                        )));
                    }
                    let mut xy = Vec::with_capacity(p.points.len() * 2);
                    for q in &p.points {
                        xy.push(coord(q.x, &what)?);
                        xy.push(coord(q.y, &what)?);
                    }
                    w.none(rt::PATH);
                    w.i16s(rt::LAYER, &[gl as i16]);
                    w.i16s(rt::DATATYPE, &[gd as i16]);
                    w.i16s(
                        rt::PATHTYPE,
                        &[match p.end {
                            PathEnd::Flush => 0,
                            PathEnd::Square => 2,
                        }],
                    );
                    w.i32s(rt::WIDTH, &[coord(p.width, &what)?]);
                    w.i32s(rt::XY, &xy);
                    w.none(rt::ENDEL);
                }
            }
        }

        for (_, label) in cell.labels() {
            let name = lib.layer_name(label.layer);
            let own = name.and_then(|n| map.label_numbers(n));
            let (gl, gd) = own.unwrap_or(numbers[&label.layer]);
            let what = || format!("the label {:?} in cell {cell_name:?}", label.text);
            w.none(rt::TEXT);
            w.i16s(rt::LAYER, &[gl as i16]);
            w.i16s(rt::TEXTTYPE, &[gd as i16]);
            w.i32s(
                rt::XY,
                &[coord(label.at.x, &what)?, coord(label.at.y, &what)?],
            );
            w.string(rt::STRING, &label.text);
            w.none(rt::ENDEL);
        }

        for (_, inst) in cell.instances() {
            let master = lib
                .cell(inst.cell)
                .expect("instances refer to existing cells");
            let what = || format!("an instance of {:?} in cell {cell_name:?}", master.name());
            let (reflect, angle) = orientation_to_gds(inst.transform.orient);
            let start = |w: &mut RecordWriter, kind| {
                w.none(kind);
                w.string(rt::SNAME, master.name());
                if reflect || angle != 0 {
                    w.bits(rt::STRANS, if reflect { 0x8000 } else { 0 });
                    if angle != 0 {
                        w.reals(rt::ANGLE, &[f64::from(angle)]);
                    }
                }
            };
            let at = inst.transform.offset;
            let Some(a) = inst.array else {
                start(&mut w, rt::SREF);
                w.i32s(rt::XY, &[coord(at.x, &what)?, coord(at.y, &what)?]);
                w.none(rt::ENDEL);
                continue;
            };
            // Counts are 16-bit numbers, so a huge array is written in parts.
            let side = MAX_AREF_SIDE as usize;
            for r in (0..a.rows).step_by(side) {
                for c in (0..a.columns).step_by(side) {
                    let (columns, rows) = (
                        (a.columns - c).min(MAX_AREF_SIDE),
                        (a.rows - r).min(MAX_AREF_SIDE),
                    );
                    let x = at.x + i64::from(c) * a.pitch.x;
                    let y = at.y + i64::from(r) * a.pitch.y;
                    start(&mut w, rt::AREF);
                    w.i16s(rt::COLROW, &[columns as i16, rows as i16]);
                    let xy = [
                        (x, y),
                        (x + i64::from(columns) * a.pitch.x, y),
                        (x, y + i64::from(rows) * a.pitch.y),
                    ];
                    let mut points = Vec::new();
                    for (x, y) in xy {
                        points.extend([coord(x, &what)?, coord(y, &what)?]);
                    }
                    w.i32s(rt::XY, &points);
                    w.none(rt::ENDEL);
                }
            }
        }
        w.none(rt::ENDSTR);
    }
    w.none(rt::ENDLIB);
    Ok(w.buf)
}

/// Writes a library to a GDSII file.
pub fn save(lib: &Library, map: &LayerMap, path: &std::path::Path) -> Result<(), Error> {
    let bytes = write(lib, map, &WriteOptions::default())?;
    crate::replace_file(path, &bytes)
}

/// Reads a GDSII file.
pub fn load(path: &std::path::Path, map: &LayerMap) -> Result<Loaded, Error> {
    read(&std::fs::read(path)?, map)
}

/// Reads a GDSII file without knowing what it was made for. The layer numbers in
/// it show which of the technologies that come with ICLP fits best; `first` wins
/// if several do.
pub fn load_matching(
    path: &std::path::Path,
    first: &Technology,
) -> Result<(Loaded, Technology), Error> {
    let bytes = std::fs::read(path)?;
    best_match(first, &|map| read(&bytes, map))
}

/// Reads a file, which only has numbers for its layers, with the technology
/// that knows the most of them.
pub(crate) fn best_match(
    first: &Technology,
    read: &dyn Fn(&LayerMap) -> Result<Loaded, Error>,
) -> Result<(Loaded, Technology), Error> {
    let known = |tech: Technology| -> Result<(usize, Loaded, Technology), Error> {
        let loaded = read(&LayerMap::from_technology(&tech))?;
        let names = loaded.library.layer_names().map(|(_, name)| name);
        let known = names.filter(|n| tech.layer(n).is_some()).count();
        Ok((known, loaded, tech))
    };
    let mut best = known(first.clone())?;
    let all = best.1.library.layer_names().count();
    for name in iclp_tech::BUNDLED {
        if best.0 == all || *name == first.name {
            continue;
        }
        if let Some(tech) = iclp_tech::bundled(name) {
            let other = known(tech)?;
            if other.0 > best.0 {
                best = other;
            }
        }
    }
    Ok((best.1, best.2))
}

/// The records of one element (BOUNDARY … ENDEL), gathered before conversion.
#[derive(Default)]
struct Element {
    kind: u8,
    offset: u64,
    layer: u16,
    datatype: u16,
    xy: Vec<i32>,
    width: Option<i32>,
    pathtype: i16,
    bgnextn: Option<i32>,
    endextn: Option<i32>,
    sname: Option<String>,
    text: Option<String>,
    strans: u16,
    mag: Option<f64>,
    angle: Option<f64>,
    colrow: Option<(i16, i16)>,
}

#[derive(Default)]
struct Skipped {
    texts: usize,
    renamed: Vec<String>,
    nodes: usize,
    properties: usize,
    degenerate: usize,
    arrays: usize,
    array_members: usize,
}

/// Decodes GDSII bytes.
pub fn read(bytes: &[u8], map: &LayerMap) -> Result<Loaded, Error> {
    let gds_err = |offset: u64, message: String| Error::Gds { offset, message };
    let mut rd = RecordReader::new(bytes);
    let mut next = || rd.next_record().map_err(|(o, m)| gds_err(o, m));

    let first = next()?.ok_or_else(|| gds_err(0, "the file is empty".into()))?;
    if first.rtype != rt::HEADER {
        return Err(gds_err(
            0,
            "this is not a GDSII file (no HEADER record)".into(),
        ));
    }

    let mut lib_name = String::from("library");
    let mut dbu_per_micron: Option<u32> = None;
    let mut cells: Vec<RawCell> = Vec::new();
    let mut current: Option<RawCell> = None;
    let mut element: Option<Element> = None;
    let mut skipped = Skipped::default();
    let mut layer_order: Vec<String> = Vec::new();
    let mut ended = false;

    while let Some(rec) = next()? {
        let o = rec.offset;
        if let Some(el) = element.as_mut() {
            match rec.rtype {
                rt::ENDEL => {
                    let el = element.take().expect("checked above");
                    let cell = current
                        .as_mut()
                        .ok_or_else(|| gds_err(o, "element outside a cell".into()))?;
                    convert_element(el, cell, map, &mut skipped, &mut layer_order)?;
                }
                rt::LAYER => el.layer = *rec.i16s().first().unwrap_or(&0) as u16,
                rt::DATATYPE | rt::TEXTTYPE | 0x2A /* NODETYPE */ | 0x2E /* BOXTYPE */ => {
                    el.datatype = *rec.i16s().first().unwrap_or(&0) as u16
                }
                rt::XY => el.xy = rec.i32s(),
                rt::WIDTH => el.width = rec.i32s().first().copied(),
                rt::PATHTYPE => el.pathtype = *rec.i16s().first().unwrap_or(&0),
                rt::BGNEXTN => el.bgnextn = rec.i32s().first().copied(),
                rt::ENDEXTN => el.endextn = rec.i32s().first().copied(),
                rt::SNAME => el.sname = Some(rec.string()),
                rt::STRING => el.text = Some(rec.string()),
                rt::STRANS => el.strans = rec.bits(),
                rt::MAG => el.mag = rec.reals().first().copied(),
                rt::ANGLE => el.angle = rec.reals().first().copied(),
                rt::COLROW => {
                    let v = rec.i16s();
                    if v.len() >= 2 {
                        el.colrow = Some((v[0], v[1]));
                    }
                }
                rt::PROPATTR => skipped.properties += 1,
                _ => {} // ELFLAGS, PLEX, PRESENTATION, PROPVALUE…
            }
            continue;
        }
        match rec.rtype {
            rt::LIBNAME => lib_name = rec.string(),
            rt::UNITS => {
                let v = rec.reals();
                let meters = *v
                    .get(1)
                    .ok_or_else(|| gds_err(o, "UNITS record is too short".into()))?;
                let per_micron = 1e-6 / meters;
                let rounded = per_micron.round();
                if !(1.0..=f64::from(u32::MAX)).contains(&rounded)
                    || (per_micron - rounded).abs() > rounded * 1e-6
                {
                    return Err(gds_err(
                        o,
                        format!(
                            "the database unit is {meters:e} m, which is not a whole fraction \
                             of a micrometre; ICLP needs a whole number of units per micrometre"
                        ),
                    ));
                }
                dbu_per_micron = Some(rounded as u32);
            }
            rt::BGNSTR => {
                if current.is_some() {
                    return Err(gds_err(
                        o,
                        "a cell starts before the previous one ended".into(),
                    ));
                }
                current = Some(RawCell::default());
            }
            rt::STRNAME => {
                let c = current
                    .as_mut()
                    .ok_or_else(|| gds_err(o, "cell name outside a cell".into()))?;
                c.name = rec.string();
            }
            rt::ENDSTR => {
                let c = current
                    .take()
                    .ok_or_else(|| gds_err(o, "cell end without a cell start".into()))?;
                cells.push(c);
            }
            rt::BOUNDARY | rt::PATH | rt::SREF | rt::AREF | rt::TEXT | rt::NODE | rt::BOX => {
                if current.is_none() {
                    return Err(gds_err(o, "element outside a cell".into()));
                }
                element = Some(Element {
                    kind: rec.rtype,
                    offset: o,
                    ..Element::default()
                });
            }
            rt::ENDLIB => {
                ended = true;
                break;
            }
            _ => {} // BGNLIB, REFLIBS, FONTS, GENERATIONS, FORMAT, …
        }
    }
    if !ended {
        return Err(gds_err(
            bytes.len() as u64,
            "the file ends without an ENDLIB record; it may be truncated".into(),
        ));
    }
    let dbu_per_micron =
        dbu_per_micron.ok_or_else(|| gds_err(0, "the file has no UNITS record".into()))?;

    let mut warnings = Vec::new();
    let plural = |n: usize, one: &str, many: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    if skipped.texts > 0 {
        warnings.push(format!(
            "skipped {} with nothing in them",
            plural(skipped.texts, "text label", "text labels")
        ));
    }
    warnings.append(&mut skipped.renamed);
    if skipped.nodes > 0 {
        warnings.push(format!(
            "skipped {} (used only by some old tools)",
            plural(skipped.nodes, "NODE element", "NODE elements")
        ));
    }
    if skipped.properties > 0 {
        warnings.push(format!(
            "ignored {}",
            plural(skipped.properties, "element property", "element properties")
        ));
    }
    if skipped.degenerate > 0 {
        warnings.push(format!(
            "skipped {} with no area",
            plural(skipped.degenerate, "shape", "shapes")
        ));
    }
    if skipped.arrays > 0 {
        warnings.push(format!(
            "expanded {} into {} (ICLP's arrays have straight rows and columns)",
            plural(skipped.arrays, "array", "arrays"),
            plural(skipped.array_members, "single instance", "single instances")
        ));
    }

    let library = build(RawLibrary {
        name: lib_name,
        dbu_per_micron,
        technology: map.technology.clone(),
        layers: layer_order,
        cells,
    })?;
    Ok(Loaded { library, warnings })
}

fn convert_element(
    el: Element,
    cell: &mut RawCell,
    map: &LayerMap,
    skipped: &mut Skipped,
    layers: &mut Vec<String>,
) -> Result<(), Error> {
    let err = |message: String| Error::Gds {
        offset: el.offset,
        message: format!("in cell {:?}: {message}", cell.name),
    };
    let points: Vec<Point> = el
        .xy
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[x, y]| Point::new(i64::from(x), i64::from(y)))
        .collect();
    let mut layer_name = || {
        let n = map.name(el.layer, el.datatype);
        if !layers.contains(&n) {
            layers.push(n.clone());
        }
        n
    };
    match el.kind {
        rt::TEXT => {
            let given = el.text.unwrap_or_default();
            let (Some(text), Some(&at)) = (Label::clean(&given), points.first()) else {
                skipped.texts += 1;
                return Ok(());
            };
            if text != given {
                let note = format!("changed the label {given:?} to {text:?}");
                skipped.renamed.push(note);
            }
            let layer = map.label_name(el.layer, el.datatype);
            if !layers.contains(&layer) {
                layers.push(layer.clone());
            }
            cell.labels.push(RawLabel {
                layer,
                text,
                at,
                pin: true,
            });
        }
        rt::NODE => skipped.nodes += 1,
        rt::BOUNDARY | rt::BOX => {
            let mut pts = points;
            if pts.len() > 1 && pts.first() == pts.last() {
                pts.pop();
            }
            match area(pts) {
                None => skipped.degenerate += 1,
                Some(shape) => cell.shapes.push((layer_name(), shape)),
            }
        }
        rt::PATH => {
            let width = i64::from(el.width.unwrap_or(0)).abs();
            let end = match el.pathtype {
                0 => PathEnd::Flush,
                2 => PathEnd::Square,
                1 => return Err(err("paths with round ends are not supported".into())),
                4 => {
                    let (b, e) = (
                        i64::from(el.bgnextn.unwrap_or(0)),
                        i64::from(el.endextn.unwrap_or(0)),
                    );
                    if b == 0 && e == 0 {
                        PathEnd::Flush
                    } else if b == width / 2 && e == width / 2 {
                        PathEnd::Square
                    } else {
                        return Err(err(format!(
                            "paths with custom end extensions ({b} and {e}) are not supported"
                        )));
                    }
                }
                t => return Err(err(format!("unknown path type {t}"))),
            };
            if width == 0 || points.len() < 2 {
                skipped.degenerate += 1;
                return Ok(());
            }
            let p = Path::new(points, width, end).ok_or_else(|| {
                err(format!(
                    "path width {width} is odd; ICLP needs even widths so the \
                     wire's edges land on whole database units"
                ))
            })?;
            cell.shapes.push((layer_name(), Shape::Path(p)));
        }
        rt::SREF | rt::AREF => {
            let sname = el
                .sname
                .clone()
                .ok_or_else(|| err("a cell reference has no cell name".into()))?;
            if el.strans & 0x0006 != 0 {
                return Err(err(
                    "absolute magnification or angle is not supported".into()
                ));
            }
            if let Some(m) = el.mag
                && (m - 1.0).abs() > 1e-12
            {
                return Err(err(format!(
                    "the reference to {sname:?} is magnified ×{m}; ICLP does not support scaling"
                )));
            }
            let angle = el.angle.unwrap_or(0.0).rem_euclid(360.0);
            let quarter = (angle / 90.0).round();
            if (angle - quarter * 90.0).abs() > 1e-9 {
                return Err(err(format!(
                    "the reference to {sname:?} is rotated {angle}°; only multiples of 90° are supported"
                )));
            }
            let orient = orientation_from_gds(el.strans & 0x8000 != 0, (quarter as i64 % 4) * 90);
            let Some(&origin) = points.first() else {
                return Err(err("a cell reference has no position".into()));
            };
            if el.kind == rt::SREF {
                cell.instances.push(RawInstance {
                    cell: sname,
                    transform: Transform::new(orient, origin),
                    name: None,
                    array: None,
                });
                return Ok(());
            }
            let (cols, rows) = el
                .colrow
                .ok_or_else(|| err("an array has no column and row counts".into()))?;
            if cols <= 0 || rows <= 0 || points.len() < 3 {
                return Err(err("an array has an invalid size".into()));
            }
            let (cols, rows) = (i64::from(cols), i64::from(rows));
            if cols * rows > MAX_ARRAY_MEMBERS {
                return Err(err(format!(
                    "an array of {cols} × {rows} instances is too large \
                     (the limit is {MAX_ARRAY_MEMBERS})"
                )));
            }
            let col_span = points[1] - origin;
            let row_span = points[2] - origin;
            if col_span.x % cols != 0
                || col_span.y % cols != 0
                || row_span.x % rows != 0
                || row_span.y % rows != 0
            {
                return Err(err(
                    "an array's pitch is not a whole number of database units".into(),
                ));
            }
            let col_step = Point::new(col_span.x / cols, col_span.y / cols);
            let row_step = Point::new(row_span.x / rows, row_span.y / rows);
            // Columns can go up and rows sideways, if the whole array is turned.
            let straight = |c: Point, r: Point| c.y == 0 && r.x == 0;
            let grid = if straight(col_step, row_step) {
                Some((cols, rows, Point::new(col_step.x, row_step.y)))
            } else if straight(row_step, col_step) {
                Some((rows, cols, Point::new(row_step.x, col_step.y)))
            } else {
                None
            };
            if let Some((columns, rows, pitch)) = grid {
                cell.instances.push(RawInstance {
                    cell: sname,
                    transform: Transform::new(orient, origin),
                    name: None,
                    array: Array::new(columns as u32, rows as u32, pitch),
                });
                return Ok(());
            }
            skipped.arrays += 1;
            for r in 0..rows {
                for c in 0..cols {
                    let at = Point::new(
                        origin.x + c * col_step.x + r * row_step.x,
                        origin.y + c * col_step.y + r * row_step.y,
                    );
                    cell.instances.push(RawInstance {
                        cell: sname.clone(),
                        transform: Transform::new(orient, at),
                        name: None,
                        array: None,
                    });
                    skipped.array_members += 1;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with one cell "A" holding a 10×10 box on 1/0 and a cell "TOP"
    /// whose element records come from `top`.
    fn file(top: impl Fn(&mut RecordWriter)) -> Vec<u8> {
        let mut w = RecordWriter::default();
        w.i16s(rt::HEADER, &[600]);
        w.i16s(rt::BGNLIB, &[0; 12]);
        w.string(rt::LIBNAME, "LIB");
        w.reals(rt::UNITS, &[0.001, 1e-9]);
        w.i16s(rt::BGNSTR, &[0; 12]);
        w.string(rt::STRNAME, "A");
        w.none(rt::BOX);
        w.i16s(rt::LAYER, &[1]);
        w.i16s(0x2E, &[0]);
        w.i32s(rt::XY, &[0, 0, 10, 0, 10, 10, 0, 10, 0, 0]);
        w.none(rt::ENDEL);
        w.none(rt::ENDSTR);
        w.i16s(rt::BGNSTR, &[0; 12]);
        w.string(rt::STRNAME, "TOP");
        top(&mut w);
        w.none(rt::ENDSTR);
        w.none(rt::ENDLIB);
        w.buf
    }

    fn sref(w: &mut RecordWriter, strans: Option<u16>, mag: Option<f64>, angle: Option<f64>) {
        w.none(rt::SREF);
        w.string(rt::SNAME, "A");
        if let Some(s) = strans {
            w.bits(rt::STRANS, s);
        }
        if let Some(m) = mag {
            w.reals(rt::MAG, &[m]);
        }
        if let Some(a) = angle {
            w.reals(rt::ANGLE, &[a]);
        }
        w.i32s(rt::XY, &[100, 200]);
        w.none(rt::ENDEL);
    }

    fn top_instances(lib: &Library) -> Vec<Transform> {
        let top = lib.cell(lib.find_cell("TOP").unwrap()).unwrap();
        top.instances().map(|(_, i)| i.transform).collect()
    }

    #[test]
    fn boxes_and_simple_references_are_read() {
        let loaded = read(&file(|w| sref(w, None, Some(1.0), None)), &LayerMap::new()).unwrap();
        assert!(loaded.warnings.is_empty());
        let lib = loaded.library;
        assert_eq!(lib.name(), "LIB");
        let a = lib.cell(lib.find_cell("A").unwrap()).unwrap();
        let (_, l, s) = a.shapes().next().unwrap();
        assert_eq!(lib.layer_name(l), Some("1/0"));
        assert_eq!(s.bbox(), iclp_geom::Rect::new(0, 0, 10, 10));
        assert_eq!(top_instances(&lib), [Transform::translate(100, 200)]);
    }

    #[test]
    fn every_orientation_reads_back() {
        for o in Orientation::ALL {
            let (reflect, angle) = orientation_to_gds(o);
            let bytes = file(|w| {
                sref(
                    w,
                    Some(if reflect { 0x8000 } else { 0 }),
                    None,
                    Some(f64::from(angle)),
                )
            });
            let lib = read(&bytes, &LayerMap::new()).unwrap().library;
            assert_eq!(top_instances(&lib)[0].orient, o);
        }
        // Angles outside 0–359 are normalised.
        let lib = read(
            &file(|w| sref(w, None, None, Some(-90.0))),
            &LayerMap::new(),
        )
        .unwrap()
        .library;
        assert_eq!(top_instances(&lib)[0].orient, Orientation::R270);
    }

    #[test]
    fn unsupported_references_are_refused() {
        type Case = (Option<u16>, Option<f64>, Option<f64>, &'static str);
        let cases: [Case; 3] = [
            (None, Some(2.0), None, "magnified"),
            (None, None, Some(45.0), "multiples of 90"),
            (Some(0x0002), None, None, "absolute"),
        ];
        for (strans, mag, angle, needle) in cases {
            let err = read(&file(|w| sref(w, strans, mag, angle)), &LayerMap::new())
                .unwrap_err()
                .to_string();
            assert!(err.contains(needle), "{err}");
            assert!(err.contains("\"TOP\""), "{err}");
        }
    }

    #[test]
    fn arrays_come_and_go_as_arrays() {
        // Rows of three upwards, and two of them sideways.
        let bytes = file(|w| {
            w.none(rt::AREF);
            w.string(rt::SNAME, "A");
            w.reals(rt::ANGLE, &[90.0]);
            w.i16s(rt::COLROW, &[3, 2]);
            w.i32s(rt::XY, &[5, 0, 5, 150, -75, 0]);
            w.none(rt::ENDEL);
        });
        let loaded = read(&bytes, &LayerMap::new()).unwrap();
        assert!(loaded.warnings.is_empty());
        let one = |lib: &Library| {
            let top = lib.cell(lib.find_cell("TOP").unwrap()).unwrap();
            let all: Vec<_> = top.instances().map(|(_, i)| i.clone()).collect();
            assert_eq!(all.len(), 1);
            all[0].clone()
        };
        let i = one(&loaded.library);
        assert_eq!(i.array, Array::new(2, 3, Point::new(-40, 50)));
        let again = write(&loaded.library, &LayerMap::new(), &WriteOptions::default()).unwrap();
        let again = read(&again, &LayerMap::new()).unwrap();
        assert_eq!(one(&again.library), i);
    }

    #[test]
    fn an_array_with_too_many_columns_for_gdsii_is_split() {
        let mut lib = read(&file(|_| ()), &LayerMap::new()).unwrap().library;
        let (a, top) = (lib.find_cell("A").unwrap(), lib.find_cell("TOP").unwrap());
        let mut doc = iclp_db::Document::new(lib);
        let mut ed = doc.edit("Array");
        let mut i = iclp_db::Instance::new(a, Transform::IDENTITY);
        i.array = Array::new(70_000, 1, Point::new(20, 0));
        ed.add_instance(top, i).unwrap();
        ed.commit();
        lib = doc.into_library();
        let bytes = write(&lib, &LayerMap::new(), &WriteOptions::default()).unwrap();
        let again = read(&bytes, &LayerMap::new()).unwrap().library;
        let top_again = again.find_cell("TOP").unwrap();
        assert_eq!(again.cell(top_again).unwrap().instances().count(), 3);
        assert_eq!(again.flat_shape_count(top_again), 70_000);
        assert_eq!(again.bbox(top_again), lib.bbox(top));
    }

    #[test]
    fn slanted_arrays_are_expanded_with_a_warning() {
        let bytes = file(|w| {
            w.none(rt::AREF);
            w.string(rt::SNAME, "A");
            w.i16s(rt::COLROW, &[3, 2]);
            // Origin, origin + 3 columns × (50, 1), origin + 2 rows × 40.
            w.i32s(rt::XY, &[0, 0, 150, 3, 0, 80]);
            w.none(rt::ENDEL);
        });
        let loaded = read(&bytes, &LayerMap::new()).unwrap();
        assert_eq!(
            loaded.warnings,
            [
                "expanded 1 array into 6 single instances (ICLP's arrays have straight rows and columns)"
            ]
        );
        let mut at: Vec<_> = top_instances(&loaded.library)
            .iter()
            .map(|t| (t.offset.x, t.offset.y))
            .collect();
        at.sort();
        assert_eq!(
            at,
            [(0, 0), (0, 40), (50, 1), (50, 41), (100, 2), (100, 42)]
        );
    }

    #[test]
    fn huge_arrays_are_refused() {
        let bytes = file(|w| {
            w.none(rt::AREF);
            w.string(rt::SNAME, "A");
            w.i16s(rt::COLROW, &[30_000, 30_000]);
            w.i32s(rt::XY, &[0, 0, 300_000, 0, 0, 300_000]);
            w.none(rt::ENDEL);
        });
        let err = read(&bytes, &LayerMap::new()).unwrap_err().to_string();
        assert!(err.contains("too large"), "{err}");
    }

    #[test]
    fn labels_find_the_layer_they_name() {
        let bytes = file(|w| {
            for (texttype, text) in [(0, "VDD"), (5, "A b"), (0, "Y")] {
                w.none(rt::TEXT);
                w.i16s(rt::LAYER, &[6]);
                w.i16s(rt::TEXTTYPE, &[texttype]);
                w.i32s(rt::XY, &[30, -40]);
                w.string(rt::STRING, text);
                w.none(rt::ENDEL);
            }
        });
        let labels = |map: &LayerMap| {
            let loaded = read(&bytes, map).unwrap();
            assert_eq!(loaded.warnings, ["changed the label \"A b\" to \"A_b\""]);
            // Written out and read back, nothing changes.
            let again = write(&loaded.library, map, &WriteOptions::default()).unwrap();
            let again = read(&again, map).unwrap();
            assert!(again.warnings.is_empty());
            [loaded.library, again.library].map(|lib| {
                let cell = lib.cell(lib.find_cell("TOP").unwrap()).unwrap();
                cell.labels()
                    .map(|(_, l)| {
                        assert_eq!((l.at, l.pin), (Point::new(30, -40), true));
                        format!("{} {}", l.text, lib.layer_name(l.layer).unwrap())
                    })
                    .collect::<Vec<_>>()
            })
        };
        // Text type 5 isn't in the technology, but 6 can only be metal1.
        let edu = LayerMap::from_technology(&iclp_tech::bundled("iclp-edu").unwrap());
        let want = ["VDD metal1", "A_b metal1", "Y metal1"];
        assert_eq!(labels(&edu), [want, want]);
        let want = ["VDD 6/0", "A_b 6/5", "Y 6/0"];
        assert_eq!(labels(&LayerMap::new()), [want, want]);
    }

    #[test]
    fn labels_with_numbers_of_their_own_keep_them() {
        let sky = LayerMap::from_technology(&iclp_tech::bundled("sky130").unwrap());
        let bytes = file(|w| {
            // The label numbers of li1 and the wafer, and the numbers of li1 itself.
            for (layer, texttype) in [(67, 5), (64, 59), (67, 20)] {
                w.none(rt::TEXT);
                w.i16s(rt::LAYER, &[layer]);
                w.i16s(rt::TEXTTYPE, &[texttype]);
                w.i32s(rt::XY, &[0, 0]);
                w.string(rt::STRING, "A");
                w.none(rt::ENDEL);
            }
        });
        let layers = |map: &LayerMap, bytes: &[u8]| -> Vec<String> {
            let lib = read(bytes, map).unwrap().library;
            let cell = lib.cell(lib.find_cell("TOP").unwrap()).unwrap();
            let name = |l: &Label| lib.layer_name(l.layer).unwrap().to_owned();
            cell.labels().map(|(_, l)| name(l)).collect()
        };
        assert_eq!(layers(&sky, &bytes), ["li1", "pwell", "li1"]);
        // They are written with the label numbers.
        let lib = read(&bytes, &sky).unwrap().library;
        let again = write(&lib, &sky, &WriteOptions::default()).unwrap();
        assert_eq!(layers(&LayerMap::new(), &again), ["67/5", "64/59", "67/5"]);
    }

    #[test]
    fn empty_labels_are_skipped_with_a_warning() {
        let bytes = file(|w| {
            for _ in 0..2 {
                w.none(rt::TEXT);
                w.i16s(rt::LAYER, &[1]);
                w.i16s(rt::TEXTTYPE, &[0]);
                w.i32s(rt::XY, &[0, 0]);
                w.string(rt::STRING, " ");
                w.none(rt::ENDEL);
            }
        });
        let loaded = read(&bytes, &LayerMap::new()).unwrap();
        assert_eq!(
            loaded.warnings,
            ["skipped 2 text labels with nothing in them"]
        );
    }

    fn path(w: &mut RecordWriter, pathtype: i16, width: i32, ext: Option<(i32, i32)>) {
        w.none(rt::PATH);
        w.i16s(rt::LAYER, &[2]);
        w.i16s(rt::DATATYPE, &[0]);
        w.i16s(rt::PATHTYPE, &[pathtype]);
        w.i32s(rt::WIDTH, &[width]);
        if let Some((b, e)) = ext {
            w.i32s(rt::BGNEXTN, &[b]);
            w.i32s(rt::ENDEXTN, &[e]);
        }
        w.i32s(rt::XY, &[0, 0, 100, 0]);
        w.none(rt::ENDEL);
    }

    #[test]
    fn path_types_map_to_end_styles() {
        let end_of = |pathtype, ext| {
            let lib = read(&file(|w| path(w, pathtype, 20, ext)), &LayerMap::new())
                .unwrap()
                .library;
            let top = lib.cell(lib.find_cell("TOP").unwrap()).unwrap();
            match top.shapes().next().unwrap().2 {
                Shape::Path(p) => p.end,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(end_of(0, None), PathEnd::Flush);
        assert_eq!(end_of(2, None), PathEnd::Square);
        assert_eq!(end_of(4, Some((0, 0))), PathEnd::Flush);
        assert_eq!(end_of(4, Some((10, 10))), PathEnd::Square);
    }

    #[test]
    fn unsupported_paths_are_refused() {
        for (pathtype, width, ext, needle) in [
            (1, 20, None, "round ends"),
            (4, 20, Some((3, 0)), "custom end extensions"),
            (0, 21, None, "odd"),
        ] {
            let err = read(&file(|w| path(w, pathtype, width, ext)), &LayerMap::new())
                .unwrap_err()
                .to_string();
            assert!(err.contains(needle), "{err}");
        }
    }

    #[test]
    fn units_must_be_a_whole_fraction_of_a_micron() {
        let mut bytes = file(|_| {});
        // Replace the UNITS record's metre value with 3e-9 m (333.3 per µm).
        let units = record::f64_to_real8(1e-9).to_be_bytes();
        let pos = bytes.windows(8).position(|w| w == units).unwrap();
        bytes[pos..pos + 8].copy_from_slice(&record::f64_to_real8(3e-9).to_be_bytes());
        let err = read(&bytes, &LayerMap::new()).unwrap_err().to_string();
        assert!(
            err.contains("whole number of units per micrometre"),
            "{err}"
        );

        // 0.25 nm per unit is fine: 4000 units per micrometre.
        let mut bytes = file(|_| {});
        bytes[pos..pos + 8].copy_from_slice(&record::f64_to_real8(0.25e-9).to_be_bytes());
        assert_eq!(
            read(&bytes, &LayerMap::new())
                .unwrap()
                .library
                .dbu_per_micron(),
            4000
        );
    }

    #[test]
    fn references_to_missing_cells_are_reported() {
        let bytes = file(|w| {
            w.none(rt::SREF);
            w.string(rt::SNAME, "GHOST");
            w.i32s(rt::XY, &[0, 0]);
            w.none(rt::ENDEL);
        });
        let err = read(&bytes, &LayerMap::new()).unwrap_err().to_string();
        assert!(err.contains("GHOST"), "{err}");
    }

    #[test]
    fn layer_map_parses_numeric_names() {
        let map = LayerMap::new();
        assert_eq!(map.numbers("66/20"), Some((66, 20)));
        assert_eq!(map.numbers("7"), Some((7, 0)));
        assert_eq!(map.numbers("poly"), None);
        assert_eq!(map.name(66, 20), "66/20");
    }
}
