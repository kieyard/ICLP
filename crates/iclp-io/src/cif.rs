// SPDX-License-Identifier: GPL-2.0-or-later
//! Caltech Intermediate Form (CIF), a plain-text layout format from Mead and
//! Conway's *Introduction to VLSI Systems* (1980). It is simple enough to read
//! by eye, which makes it good for teaching:
//!
//! ```text
//! DS 1 5 1;               start symbol 1, with 5 × 0.01 µm to the unit
//! 9 gate;                 its name
//! L PO;                   on the poly layer:
//! B 4 28 8 10;            a box 4 wide and 28 high, centred on (8, 10)
//! 94 A 8 10;              the label "A" at (8, 10), naming the poly there
//! C 2 R 0 1 T 20 0;       symbol 2, turned to point up, moved right by 20
//! DF;                     end of the symbol
//! C 1;                    draw symbol 1
//! E                       end of the file
//! ```
//!
//! CIF wires officially have round ends, though most programs give them square
//! ones. To leave no doubt, wires are written as boxes, which every program
//! draws the same way.

use crate::build::{RawCell, RawInstance, RawLabel, RawLibrary, build};
use crate::{Error, Loaded};
use iclp_db::{Label, Library, Shape};
use iclp_geom::{Orientation, Path, PathEnd, Point, Polygon, Rect, Transform};
use iclp_tech::Technology;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

/// Translates between layer names and CIF's short names.
///
/// Layers without a short name of their own use their GDSII numbers, as in
/// `L66D20` for the layer `66/20`, which is also what KLayout does.
#[derive(Debug, Clone, Default)]
pub struct LayerMap {
    technology: Option<String>,
    to_cif: HashMap<String, String>,
    to_name: HashMap<String, String>,
}

impl LayerMap {
    /// A map with no short names.
    pub fn new() -> Self {
        Self::default()
    }

    /// The short names a technology gives its layers.
    pub fn from_technology(tech: &Technology) -> Self {
        let mut map = LayerMap {
            technology: Some(tech.name.clone()),
            ..Self::default()
        };
        for l in &tech.layers {
            if let Some(cif) = &l.cif {
                map.insert(&l.name, cif);
            }
        }
        map
    }

    /// Adds a layer.
    pub fn insert(&mut self, name: &str, cif: &str) {
        self.to_cif.insert(name.to_owned(), cif.to_owned());
        self.to_name.insert(cif.to_owned(), name.to_owned());
    }

    /// The short name for a layer, if it has one.
    fn cif(&self, name: &str) -> Option<String> {
        if let Some(cif) = self.to_cif.get(name) {
            return Some(cif.clone());
        }
        let (layer, datatype) = name.split_once('/').unwrap_or((name, "0"));
        if let (Ok(l), Ok(d)) = (layer.parse::<u16>(), datatype.parse::<u16>()) {
            return Some(format!("L{l}D{d}"));
        }
        // A layer that came from a CIF file keeps its name.
        let short = name.starts_with(|c: char| c.is_ascii_uppercase())
            && name
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        short.then(|| name.to_owned())
    }

    /// The layer for a short name.
    fn name(&self, cif: &str) -> String {
        if let Some(name) = self.to_name.get(cif) {
            return name.clone();
        }
        let numbers = cif.strip_prefix('L').and_then(|s| s.split_once('D'));
        if let Some((l, d)) = numbers
            && let (Ok(l), Ok(d)) = (l.parse::<u16>(), d.parse::<u16>())
        {
            return format!("{l}/{d}");
        }
        cif.to_owned()
    }
}

/// The largest distance from the origin that is accepted, in database units.
/// It is over a kilometre, so only a damaged file would exceed it.
const FAR: i64 = 1 << 40;

// ---------------------------------------------------------------- writing --

/// Encodes a library as CIF.
///
/// Fails if a layer has no CIF name, or if the design uses something CIF can't
/// describe exactly.
pub fn write(lib: &Library, map: &LayerMap) -> Result<String, Error> {
    let bad = |m: String| Error::CifExport(m);
    let mut layers = BTreeMap::new();
    let mut taken: HashMap<String, &str> = HashMap::new();
    let mut unmapped = Vec::new();
    let used: BTreeSet<_> = lib
        .cells()
        .flat_map(|(_, c)| c.layers().chain(c.labels().map(|(_, l)| l.layer)))
        .collect();
    for (id, name) in lib.layer_names().filter(|(id, _)| used.contains(id)) {
        let Some(cif) = map.cif(name) else {
            unmapped.push(name);
            continue;
        };
        if let Some(other) = taken.insert(cif.clone(), name) {
            return Err(bad(format!(
                "layers {other} and {name} would both be called {cif}"
            )));
        }
        layers.insert(id, cif);
    }
    if !unmapped.is_empty() {
        return Err(bad(format!(
            "the technology gives no CIF name for: {}",
            unmapped.join(", ")
        )));
    }

    let mut cells = Vec::new();
    for id in crate::bottom_up(lib) {
        let cell = lib.cell(id).expect("cells come from the library");
        let name = cell.name();
        if name.contains([';', '(', ')']) {
            return Err(bad(format!(
                "the cell name {name:?} has a bracket or semicolon in it, which CIF gives a \
                 special meaning; rename the cell first"
            )));
        }
        let mut shapes = Vec::new();
        for (_, layer, shape) in cell.shapes() {
            match shape {
                Shape::Path(p) => {
                    let region = p.to_region().ok_or_else(|| {
                        bad(format!(
                            "cell {name:?} has a wire with a diagonal part, and CIF can't say \
                             exactly how a wire ends; draw it as a polygon instead"
                        ))
                    })?;
                    shapes.extend(region.rects().map(|r| (layer, Shape::Rect(r))));
                }
                other => shapes.push((layer, other.clone())),
            }
        }
        // Group by layer, so that each is named once.
        shapes.sort_by_key(|s| s.0);
        cells.push((id, cell, shapes));
    }

    // Distances are counted in half database units, because the centre of a
    // box can fall between two. The biggest unit that fits everything exactly
    // keeps the numbers short.
    let mut unit = 0;
    for (_, cell, shapes) in &cells {
        let mut fit = |v: i64| {
            unit = gcd(unit, v);
            if v.abs() > 2 * FAR {
                return Err(bad(format!(
                    "cell {:?} reaches too far from the origin",
                    cell.name()
                )));
            }
            Ok(())
        };
        for (_, shape) in shapes {
            match shape {
                Shape::Rect(r) => {
                    let FitBox { size, centre } = FitBox::new(r);
                    for v in [size.x, size.y, centre.x, centre.y] {
                        fit(v)?;
                    }
                }
                Shape::Polygon(p) => {
                    for p in p.points() {
                        fit(p.x.saturating_mul(2))?;
                        fit(p.y.saturating_mul(2))?;
                    }
                }
                Shape::Path(_) => unreachable!("paths became boxes above"),
            }
        }
        for (_, l) in cell.labels() {
            fit(l.at.x.saturating_mul(2))?;
            fit(l.at.y.saturating_mul(2))?;
        }
        for (_, i) in cell.instances() {
            for t in i.places() {
                fit(t.offset.x.saturating_mul(2))?;
                fit(t.offset.y.saturating_mul(2))?;
            }
        }
    }
    let unit = unit.max(1);
    // CIF counts in hundredths of a micrometre, times a / b.
    let (a, b) = (unit * 100, 2 * i64::from(lib.dbu_per_micron()));
    let common = gcd(a, b);
    let (a, b) = (a / common, b / common);

    let mut out = String::from("(Layout in Caltech Intermediate Form, written by ICLP);\n");
    let numbers: HashMap<_, _> = cells.iter().map(|c| c.0).zip(1..).collect();
    // Writing to a string can't fail.
    for (id, cell, shapes) in &cells {
        let _ = write!(out, "DS {} {a} {b};\n9 {};\n", numbers[id], cell.name());
        let mut on = None;
        for (layer, shape) in shapes {
            if on != Some(*layer) {
                on = Some(*layer);
                let _ = writeln!(out, "L {};", layers[layer]);
            }
            match shape {
                Shape::Rect(r) => {
                    let FitBox { size, centre } = FitBox::new(r);
                    let _ = writeln!(
                        out,
                        "B {} {} {} {};",
                        size.x / unit,
                        size.y / unit,
                        centre.x / unit,
                        centre.y / unit
                    );
                }
                Shape::Polygon(p) => {
                    out.push('P');
                    for p in p.points() {
                        let _ = write!(out, " {} {}", 2 * p.x / unit, 2 * p.y / unit);
                    }
                    out.push_str(";\n");
                }
                Shape::Path(_) => unreachable!("paths became boxes above"),
            }
        }
        for (_, l) in cell.labels() {
            // Some programs also put the layer on the end, but KLayout expects
            // the size of the text there.
            if on != Some(l.layer) {
                on = Some(l.layer);
                let _ = writeln!(out, "L {};", layers[&l.layer]);
            }
            let (x, y) = (2 * l.at.x / unit, 2 * l.at.y / unit);
            let _ = writeln!(out, "94 {} {x} {y};", l.text);
        }
        for (_, i) in cell.instances() {
            let turn = match i.transform.orient {
                Orientation::R0 => "",
                Orientation::R90 => " R 0 1",
                Orientation::R180 => " R -1 0",
                Orientation::R270 => " R 0 -1",
                // CIF names a mirror after the coordinate it changes.
                Orientation::MX => " MY",
                Orientation::MXR90 => " MY R 0 1",
                Orientation::MY => " MX",
                Orientation::MYR90 => " MX R 0 1",
            };
            // CIF has no arrays, so every copy is written.
            for t in i.places() {
                let _ = writeln!(
                    out,
                    "C {}{turn} T {} {};",
                    numbers[&i.cell],
                    2 * t.offset.x / unit,
                    2 * t.offset.y / unit
                );
            }
        }
        out.push_str("DF;\n");
    }
    // Several top cells drawn in the same place would only overlap.
    if let [top] = lib.top_cells()[..] {
        let _ = writeln!(out, "C {};", numbers[&top]);
    }
    out.push_str("E\n");
    Ok(out)
}

/// A rectangle as CIF describes it, in half database units.
struct FitBox {
    size: Point,
    centre: Point,
}

impl FitBox {
    fn new(r: &Rect) -> Self {
        FitBox {
            size: Point::new(r.width().saturating_mul(2), r.height().saturating_mul(2)),
            centre: Point::new(r.x0.saturating_add(r.x1), r.y0.saturating_add(r.y1)),
        }
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.saturating_abs(), b.saturating_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Writes a library to a CIF file.
pub fn save(lib: &Library, map: &LayerMap, path: &std::path::Path) -> Result<(), Error> {
    crate::replace_file(path, write(lib, map)?.as_bytes())
}

// ---------------------------------------------------------------- reading --

/// A shape or call as written, before its distances are worked out.
enum Item {
    Box {
        layer: String,
        size: Point,
        centre: Point,
    },
    Polygon {
        layer: String,
        points: Vec<Point>,
    },
    Wire {
        layer: String,
        width: i64,
        points: Vec<Point>,
    },
    Call {
        symbol: i64,
        transform: Transform,
    },
    Label {
        layer: String,
        text: String,
        at: Point,
    },
}

/// A symbol, or everything outside the symbols.
struct Symbol {
    number: i64,
    /// Every distance is multiplied by `a / b`.
    a: i64,
    b: i64,
    name: Option<String>,
    items: Vec<(usize, Item)>,
}

/// Steps through the file.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn line(&self) -> usize {
        let before = &self.bytes[..self.at.min(self.bytes.len())];
        1 + before.iter().filter(|b| **b == b'\n').count()
    }

    fn error(&self, message: impl Into<String>) -> Error {
        Error::Cif {
            line: self.line(),
            message: message.into(),
        }
    }

    /// The next byte that means something. Lower-case letters, commas and most
    /// other characters count as blanks in CIF, and comments are in brackets.
    fn peek(&mut self) -> Result<Option<u8>, Error> {
        while let Some(&c) = self.bytes.get(self.at) {
            match c {
                b'(' => {
                    let start = self.at;
                    let mut depth = 0;
                    loop {
                        match self.bytes.get(self.at) {
                            Some(b'(') => depth += 1,
                            Some(b')') => depth -= 1,
                            Some(_) => {}
                            None => {
                                self.at = start;
                                return Err(self.error("this comment is never closed"));
                            }
                        }
                        self.at += 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
                b'0'..=b'9' | b'A'..=b'Z' | b'-' | b')' | b';' => return Ok(Some(c)),
                _ => self.at += 1,
            }
        }
        Ok(None)
    }

    fn take(&mut self) -> Result<Option<u8>, Error> {
        let c = self.peek()?;
        self.at += usize::from(c.is_some());
        Ok(c)
    }

    /// Everything up to the next semicolon, which is taken too.
    fn rest(&mut self) -> Result<String, Error> {
        let from = &self.bytes[self.at..];
        let Some(n) = from.iter().position(|b| *b == b';') else {
            return Err(self.error("a semicolon is missing"));
        };
        self.at += n + 1;
        Ok(String::from_utf8_lossy(&from[..n]).trim().to_owned())
    }

    fn end(&mut self) -> Result<(), Error> {
        match self.peek()? {
            Some(b';') => {
                self.at += 1;
                Ok(())
            }
            Some(c) => Err(self.error(format!("expected a semicolon, not {:?}", c as char))),
            None => Err(self.error("a semicolon is missing")),
        }
    }

    fn more_numbers(&mut self) -> Result<bool, Error> {
        Ok(matches!(self.peek()?, Some(b'0'..=b'9' | b'-')))
    }

    fn number(&mut self) -> Result<i64, Error> {
        if !self.more_numbers()? {
            return Err(self.error("expected a number"));
        }
        let start = self.at;
        self.at += 1;
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        let text = String::from_utf8_lossy(&self.bytes[start..self.at]);
        match text.parse::<i64>() {
            Ok(n) if n.abs() <= FAR => Ok(n),
            Err(_) if text == "-" => Err(self.error("expected a number after the minus sign")),
            _ => Err(self.error(format!("the number {text} is too big"))),
        }
    }

    fn point(&mut self) -> Result<Point, Error> {
        Ok(Point::new(self.number()?, self.number()?))
    }

    fn points(&mut self) -> Result<Vec<Point>, Error> {
        let mut points = vec![self.point()?];
        while self.more_numbers()? {
            points.push(self.point()?);
        }
        Ok(points)
    }

    /// Which way a direction points, as a turn from pointing right.
    fn direction(&mut self) -> Result<Orientation, Error> {
        let d = self.point()?;
        match (d.x.signum(), d.y.signum()) {
            (1, 0) => Ok(Orientation::R0),
            (0, 1) => Ok(Orientation::R90),
            (-1, 0) => Ok(Orientation::R180),
            (0, -1) => Ok(Orientation::R270),
            (0, 0) => Err(self.error("the direction 0 0 doesn't point anywhere")),
            _ => Err(self.error("ICLP can only turn things by quarter turns")),
        }
    }
}

/// Counts of what was skipped or changed.
#[derive(Default)]
struct Notes {
    wires: usize,
    labels: usize,
    extensions: usize,
    empty: usize,
    renamed: Vec<String>,
    relabelled: Vec<String>,
}

/// Reads a CIF file.
pub fn load(path: &std::path::Path, map: &LayerMap) -> Result<Loaded, Error> {
    read(&std::fs::read(path)?, map)
}

/// Decodes CIF.
///
/// Round shapes, and turns other than quarter turns, are refused rather than
/// approximated. CIF can't say which labels are pins, so all are read as pins.
pub fn read(bytes: &[u8], map: &LayerMap) -> Result<Loaded, Error> {
    let mut notes = Notes::default();
    let (top, symbols) = parse(bytes, map, &mut notes)?;

    // A nanometre is fine enough for almost every file.
    let mut result = Err(None);
    let mut dbu_per_micron = 0;
    for dbu in [1000, 2000, 5000, 10_000, 4000, 20_000, 100_000] {
        dbu_per_micron = dbu;
        result = cells(&top, &symbols, dbu, &mut notes);
        if !matches!(result, Err(None)) {
            break;
        }
    }
    let (cells, layers) = result.map_err(|e| {
        e.unwrap_or_else(|| {
            Error::Design("its distances are finer than the 0.01 nm ICLP can store".into())
        })
    })?;

    let mut warnings = notes.renamed;
    warnings.append(&mut notes.relabelled);
    let mut note = |n: usize, one: &str, many: &str| match n {
        0 => {}
        1 => warnings.push(one.to_owned()),
        n => warnings.push(many.replace('#', &n.to_string())),
    };
    note(
        notes.wires,
        "read 1 wire with square ends (CIF says round, but most programs mean square)",
        "read # wires with square ends (CIF says round, but most programs mean square)",
    );
    note(
        notes.labels,
        "skipped 1 text label that has no name, place or layer",
        "skipped # text labels that have no name, place or layer",
    );
    note(
        notes.extensions,
        "ignored 1 command that is not part of standard CIF",
        "ignored # commands that are not part of standard CIF",
    );
    note(
        notes.empty,
        "skipped 1 shape with no area",
        "skipped # shapes with no area",
    );
    let library = build(RawLibrary {
        name: "cif".into(),
        dbu_per_micron,
        technology: map.technology.clone(),
        layers,
        cells,
    })?;
    Ok(Loaded { library, warnings })
}

/// Reads the commands. Returns what is drawn outside any symbol, and the
/// symbols.
fn parse(bytes: &[u8], map: &LayerMap, notes: &mut Notes) -> Result<(Symbol, Vec<Symbol>), Error> {
    let mut c = Cursor { bytes, at: 0 };
    let mut top = Symbol {
        number: 0,
        a: 1,
        b: 1,
        name: None,
        items: Vec::new(),
    };
    let mut top_layer: Option<String> = None;
    let mut symbols: Vec<Symbol> = Vec::new();
    let mut numbers = HashSet::new();
    let mut open: Option<(Symbol, Option<String>)> = None;
    loop {
        let Some(command) = c.take()? else {
            return Err(c.error("the file stops before its E command; part of it may be missing"));
        };
        let line = c.line();
        let (symbol, layer) = match &mut open {
            Some((s, l)) => (s, l),
            None => (&mut top, &mut top_layer),
        };
        let on = |c: &Cursor| {
            layer
                .clone()
                .ok_or_else(|| c.error("this shape comes before any L command, so it has no layer"))
        };
        match command {
            b';' => {}
            b'E' => {
                if open.is_some() {
                    return Err(c.error("the file ends inside a symbol; a DF is missing"));
                }
                return Ok((top, symbols));
            }
            b'L' => {
                let text = c.rest()?;
                let name = text.split(['(', ' ', '\t', ',']).next().unwrap_or("");
                if name.is_empty() || name.contains(char::is_whitespace) {
                    return Err(c.error("expected a layer name after L"));
                }
                *layer = Some(map.name(name));
            }
            b'B' => {
                let layer = on(&c)?;
                let (size, centre) = (c.point()?, c.point()?);
                let turn = if c.more_numbers()? {
                    c.direction()?
                } else {
                    Orientation::R0
                };
                c.end()?;
                if size.x < 0 || size.y < 0 {
                    return Err(c.error("a box can't have a negative size"));
                }
                let size = match turn {
                    Orientation::R0 | Orientation::R180 => size,
                    _ => Point::new(size.y, size.x),
                };
                let item = Item::Box {
                    layer,
                    size,
                    centre,
                };
                symbol.items.push((line, item));
            }
            b'P' => {
                let layer = on(&c)?;
                let points = c.points()?;
                c.end()?;
                symbol.items.push((line, Item::Polygon { layer, points }));
            }
            b'W' => {
                let layer = on(&c)?;
                let width = c.number()?;
                let points = c.points()?;
                c.end()?;
                if width < 0 {
                    return Err(c.error("a wire can't have a negative width"));
                }
                notes.wires += 1;
                let item = Item::Wire {
                    layer,
                    width,
                    points,
                };
                symbol.items.push((line, item));
            }
            b'R' => {
                return Err(c.error("ICLP can't draw circles, and this file has one (R command)"));
            }
            b'C' => {
                let number = c.number()?;
                let transform = call(&mut c)?;
                let item = Item::Call {
                    symbol: number,
                    transform,
                };
                symbol.items.push((line, item));
            }
            b'D' => match (c.take()?, open.take()) {
                (Some(b'S'), None) => {
                    let number = c.number()?;
                    let (a, b) = if c.more_numbers()? {
                        (c.number()?, c.number()?)
                    } else {
                        (1, 1)
                    };
                    c.end()?;
                    if a <= 0 || b <= 0 {
                        return Err(c.error("a symbol's scale must be two positive numbers"));
                    }
                    if !numbers.insert(number) {
                        return Err(c.error(format!("symbol {number} is defined twice")));
                    }
                    let symbol = Symbol {
                        number,
                        a,
                        b,
                        name: None,
                        items: Vec::new(),
                    };
                    open = Some((symbol, None));
                }
                (Some(b'S'), Some((s, _))) => {
                    return Err(c.error(format!(
                        "a new symbol starts inside symbol {}; a DF is missing",
                        s.number
                    )));
                }
                (Some(b'F'), Some((s, _))) => {
                    c.end()?;
                    symbols.push(s);
                }
                (Some(b'F'), None) => return Err(c.error("this DF doesn't end any symbol")),
                (Some(b'D'), _) => {
                    return Err(c.error("ICLP can't read files that delete symbols (DD command)"));
                }
                _ => return Err(c.error("expected DS, DF or DD")),
            },
            // Commands that start with a digit are each program's own. These
            // two are common: 9 names a symbol and 94 is a text label.
            b'0'..=b'9' => {
                let start = c.at - 1;
                while c.bytes.get(c.at).is_some_and(u8::is_ascii_digit) {
                    c.at += 1;
                }
                let code = &c.bytes[start..c.at];
                let text = c.rest()?;
                match code {
                    b"9" if !text.is_empty() && open.is_some() => {
                        if let Some((s, _)) = &mut open {
                            s.name = Some(text);
                        }
                    }
                    b"94" => {
                        let Some((given, at, on)) = label(&text) else {
                            notes.labels += 1;
                            continue;
                        };
                        let (symbol, current) = match &mut open {
                            Some((s, l)) => (s, l),
                            None => (&mut top, &mut top_layer),
                        };
                        let layer = on.map(|l| map.name(&l)).or(current.clone());
                        let (Some(layer), Some(text)) = (layer, Label::clean(&given)) else {
                            notes.labels += 1;
                            continue;
                        };
                        if text != given {
                            let note = format!("changed the label {given:?} to {text:?}");
                            notes.relabelled.push(note);
                        }
                        symbol.items.push((line, Item::Label { layer, text, at }));
                    }
                    _ => notes.extensions += 1,
                }
            }
            other => {
                return Err(c.error(format!("{:?} is not a CIF command", other as char)));
            }
        }
    }
}

/// The text, place and layer of a 94 command. Some programs put quotes round
/// the text. After the place, some give the layer and some the size of the text.
fn label(command: &str) -> Option<(String, Point, Option<String>)> {
    let command = command.trim();
    let (text, rest) = match command.strip_prefix(['"', '\'']) {
        Some(quoted) => quoted.split_once(&command[..1])?,
        None => command.split_once(char::is_whitespace)?,
    };
    let mut rest = rest
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty());
    let mut number = || rest.next()?.parse().ok().filter(|v: &i64| v.abs() <= FAR);
    let at = Point::new(number()?, number()?);
    let layer = rest.next().filter(|s| s.parse::<f64>().is_err());
    Some((text.to_owned(), at, layer.map(str::to_owned)))
}

/// The turns and moves of a C command, which apply one after another.
fn call(c: &mut Cursor) -> Result<Transform, Error> {
    let mut t = Transform::IDENTITY;
    loop {
        let step = match c.take()? {
            Some(b';') => return Ok(t),
            Some(b'T') => {
                let d = c.point()?;
                Transform::translate(d.x, d.y)
            }
            Some(b'R') => Transform::new(c.direction()?, Point::ORIGIN),
            Some(b'M') => {
                let orient = match c.take()? {
                    Some(b'X') => Orientation::MY,
                    Some(b'Y') => Orientation::MX,
                    _ => return Err(c.error("expected MX or MY")),
                };
                Transform::new(orient, Point::ORIGIN)
            }
            Some(other) => {
                return Err(c.error(format!("expected T, MX, MY or R, not {:?}", other as char)));
            }
            None => return Err(c.error("a semicolon is missing")),
        };
        t = step.compose(&t);
        if t.offset.x.abs().max(t.offset.y.abs()) > FAR {
            return Err(c.error("this symbol is placed too far away"));
        }
    }
}

/// Turns the symbols into cells. The error is `None` if a distance doesn't
/// come out as a whole number of database units, so finer ones are needed.
fn cells(
    top: &Symbol,
    symbols: &[Symbol],
    dbu: u32,
    notes: &mut Notes,
) -> Result<(Vec<RawCell>, Vec<String>), Option<Error>> {
    notes.empty = 0;
    notes.renamed.clear();
    let mut names = HashMap::new();
    let mut taken = HashSet::new();
    let mut unique = |wanted: String| {
        let mut name = wanted.clone();
        let mut n = 2;
        while !taken.insert(name.clone()) {
            name = format!("{wanted}_{n}");
            n += 1;
        }
        name
    };
    for s in symbols {
        let given = s.name.clone().unwrap_or(format!("symbol{}", s.number));
        let clean: String = given
            .chars()
            .map(|c| match c {
                c if c.is_whitespace() || c.is_control() => '_',
                c => c,
            })
            .collect();
        let name = unique(clean);
        if name != given {
            let note = format!("renamed the cell {given:?} to {name:?}");
            notes.renamed.push(note);
        }
        names.insert(s.number, name);
    }

    let mut layers = Vec::new();
    let mut out = Vec::new();
    // Files usually end by drawing the main symbol once, just as it is. That
    // needs no cell of its own.
    let plain = matches!(
        &top.items[..],
        [] | [(
            _,
            Item::Call {
                transform: Transform::IDENTITY,
                ..
            }
        )]
    );
    let drawn = (!plain).then(|| (top, unique("top".into())));
    let all = symbols.iter().map(|s| (s, names[&s.number].clone()));
    for (s, name) in all.chain(drawn) {
        let mut cell = RawCell {
            name,
            ..RawCell::default()
        };
        // Works out `halves / 2` CIF units in database units.
        let whole = |halves: i64, line: usize| -> Result<i64, Option<Error>> {
            let over = i128::from(halves) * i128::from(s.a) * i128::from(dbu);
            let under = 200 * i128::from(s.b);
            if over % under != 0 {
                return Err(None);
            }
            i64::try_from(over / under)
                .ok()
                .filter(|v| v.abs() <= FAR)
                .ok_or(Some(Error::Cif {
                    line,
                    message: "this reaches too far from the origin".into(),
                }))
        };
        let place = |p: Point, line: usize| -> Result<Point, Option<Error>> {
            Ok(Point::new(whole(2 * p.x, line)?, whole(2 * p.y, line)?))
        };
        for (line, item) in &s.items {
            let line = *line;
            let (layer, shape) = match item {
                Item::Call { symbol, transform } => {
                    let Some(cell_name) = names.get(symbol) else {
                        return Err(Some(Error::Cif {
                            line,
                            message: format!("symbol {symbol} isn't defined anywhere in the file"),
                        }));
                    };
                    cell.instances.push(RawInstance {
                        cell: cell_name.clone(),
                        transform: Transform::new(transform.orient, place(transform.offset, line)?),
                        name: None,
                        array: None,
                    });
                    continue;
                }
                Item::Label { layer, text, at } => {
                    if !layers.contains(layer) {
                        layers.push(layer.clone());
                    }
                    cell.labels.push(RawLabel {
                        layer: layer.clone(),
                        text: text.clone(),
                        at: place(*at, line)?,
                        pin: true,
                    });
                    continue;
                }
                Item::Box {
                    layer,
                    size,
                    centre,
                } => {
                    let r = Rect::new(
                        whole(2 * centre.x - size.x, line)?,
                        whole(2 * centre.y - size.y, line)?,
                        whole(2 * centre.x + size.x, line)?,
                        whole(2 * centre.y + size.y, line)?,
                    );
                    (layer, (!r.is_empty()).then_some(Shape::Rect(r)))
                }
                Item::Polygon { layer, points } => {
                    let points = points
                        .iter()
                        .map(|p| place(*p, line))
                        .collect::<Result<_, _>>()?;
                    (layer, Polygon::new(points).map(Shape::Polygon))
                }
                Item::Wire {
                    layer,
                    width,
                    points,
                } => {
                    // Half the width has to be a whole number too.
                    let width = 2 * whole(*width, line)?;
                    let mut points = points
                        .iter()
                        .map(|p| place(*p, line))
                        .collect::<Result<Vec<_>, _>>()?;
                    points.dedup();
                    let shape = match points[..] {
                        [p] if width > 0 => Rect::new(p.x, p.y, p.x, p.y)
                            .expanded(width / 2)
                            .map(Shape::Rect),
                        _ => Path::new(points, width, PathEnd::Square).map(Shape::Path),
                    };
                    (layer, shape)
                }
            };
            if !layers.contains(layer) {
                layers.push(layer.clone());
            }
            match shape {
                Some(shape) => cell.shapes.push((layer.clone(), shape)),
                None => notes.empty += 1,
            }
        }
        out.push(cell);
    }
    Ok((out, layers))
}
