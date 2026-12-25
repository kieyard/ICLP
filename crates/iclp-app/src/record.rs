// SPDX-License-Identifier: GPL-2.0-or-later
//! Writes what was done to a design as a Python script that does it again.

use iclp_db::{
    CellId, Change, Generated, Instance, InstanceId, Label, LabelId, LayerId, Library, Shape,
    ShapeId,
};
use iclp_gen::Part;
use iclp_geom::{Coord, Orientation, PathEnd, Point, Rect, Transform};
use iclp_tech::Technology;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

/// Something that is drawn in a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Id {
    Shape(CellId, ShapeId),
    Label(CellId, LabelId),
    Placed(CellId, InstanceId),
}

/// What it is like at some moment.
#[derive(Debug, Clone, PartialEq)]
enum Thing {
    Shape(LayerId, Shape),
    Label(Label),
    Placed(Instance),
}

impl Thing {
    /// Where it is, in a way that shows how far it went.
    fn at(&self) -> Point {
        match self {
            Thing::Shape(_, s) => s.bbox().min(),
            Thing::Label(l) => l.at,
            Thing::Placed(i) => i.transform.offset,
        }
    }

    fn moved(&self, by: Point) -> Thing {
        let t = Transform::translate(by.x, by.y);
        match self.clone() {
            Thing::Shape(l, s) => Thing::Shape(l, s.transformed(&t)),
            Thing::Label(l) => Thing::Label(Label { at: l.at + by, ..l }),
            Thing::Placed(mut i) => {
                i.transform.offset = i.transform.offset + by;
                Thing::Placed(i)
            }
        }
    }
}

/// One step, without what cancels out in it.
#[derive(Default)]
struct Step {
    new_cells: Vec<CellId>,
    /// How cells were made, from now on.
    generated: Vec<(CellId, Option<Generated>)>,
    new_names: Vec<(CellId, String)>,
    /// Before and after, in the order that they were first touched.
    things: Vec<(Id, Option<Thing>, Option<Thing>)>,
    schematic: bool,
    gone: Vec<CellId>,
}

/// What has to be known about the cells to write about them.
struct Cells {
    names: HashMap<CellId, String>,
    generated: HashMap<CellId, Generated>,
}

struct Writer<'a> {
    lib: &'a Library,
    tech: &'a Technology,
    /// The cell that a script calls `cell`.
    main: CellId,
    cells: Cells,
    /// Things that are changed again later, so they need a name.
    wanted: HashSet<Id>,
    variables: HashMap<Id, String>,
    /// The scripts with generators that were used.
    modules: BTreeSet<String>,
    out: String,
}

/// A Python script that does the same as these steps, which are the last ones
/// that were done to `lib`. It is to be run with `main` open.
pub fn python<'a>(
    lib: &Library,
    tech: &Technology,
    main: CellId,
    steps: impl DoubleEndedIterator<Item = (&'a str, &'a [Change])> + Clone,
) -> String {
    let cells = Cells::before(lib, steps.clone().rev().flat_map(|s| s.1.iter().rev()));
    let list: Vec<Step> = steps.clone().map(|s| Step::new(s.1)).collect();
    // A thing needs a name if the script makes it and does something with it
    // later. Things that were there before are looked up.
    let (mut made, mut wanted) = (HashSet::new(), HashSet::new());
    for (id, before, after) in list.iter().flat_map(|s| &s.things) {
        if before.is_some() && made.contains(id) {
            wanted.insert(*id);
        }
        if after.is_some() {
            made.insert(*id);
        }
    }
    let unit = if tech.lambda.is_some() {
        "lambda"
    } else {
        "um"
    };
    let mut w = Writer {
        lib,
        tech,
        main,
        cells,
        wanted,
        variables: HashMap::new(),
        modules: BTreeSet::new(),
        out: String::new(),
    };
    for ((label, _), step) in steps.zip(&list) {
        w.step(label, step);
    }
    let mut out = format!(
        "# Recorded in ICLP, for {}. Numbers are in {unit}.\n\
         # `cell` is the cell that is open when you run it.\n",
        tech.name
    );
    for (i, module) in w.modules.iter().enumerate() {
        let gap = if i == 0 { "\n" } else { "" };
        let _ = writeln!(out, "{gap}import {module}");
    }
    out + &w.out
}

impl Cells {
    /// What the cells were like before these changes, which come newest first.
    fn before<'a>(lib: &Library, changes: impl Iterator<Item = &'a Change>) -> Cells {
        let mut out = Cells {
            names: HashMap::new(),
            generated: HashMap::new(),
        };
        for (id, c) in lib.cells() {
            out.names.insert(id, c.name().to_owned());
            out.set_generated(id, c.generated());
        }
        for c in changes {
            match c {
                Change::RemoveCell(id, c) => {
                    out.names.insert(*id, c.name().to_owned());
                    out.set_generated(*id, c.generated());
                }
                Change::RenameCell { cell, from, .. } => {
                    out.names.insert(*cell, from.clone());
                }
                Change::SetGenerated { cell, from, .. } => out.set_generated(*cell, from.as_ref()),
                _ => {}
            }
        }
        out
    }

    fn set_generated(&mut self, cell: CellId, to: Option<&Generated>) {
        match to {
            Some(g) => self.generated.insert(cell, g.clone()),
            None => self.generated.remove(&cell),
        };
    }

    /// The module and the function in a script that drew a cell, and its values.
    fn own(&self, cell: CellId) -> Option<(&str, &str, &Generated)> {
        let made = self.generated.get(&cell)?;
        let name = made.generator.strip_prefix(crate::own::PREFIX)?;
        let (module, function) = name.rsplit_once('.')?;
        Some((module, function, made))
    }

    fn part(&self, cell: CellId) -> Option<Part> {
        Part::from_record(self.generated.get(&cell)?)
    }
}

impl Step {
    fn new(changes: &[Change]) -> Step {
        let mut out = Step::default();
        let mut places: HashMap<Id, usize> = HashMap::new();
        let mut thing =
            |out: &mut Step, id, before: Option<Thing>, after: Option<Thing>| match places.get(&id)
            {
                Some(i) => out.things[*i].2 = after,
                None => {
                    places.insert(id, out.things.len());
                    out.things.push((id, before, after));
                }
            };
        for c in changes {
            match c.clone() {
                Change::InsertCell(id, c) => {
                    out.new_cells.push(id);
                    out.generated.push((id, c.generated().cloned()));
                }
                Change::RemoveCell(id, _) => out.gone.push(id),
                Change::RenameCell { cell, to, .. } => out.new_names.push((cell, to)),
                Change::SetSchematic { .. } => out.schematic = true,
                Change::SetGenerated { cell, to, .. } => out.generated.push((cell, to)),
                Change::InsertShape {
                    cell,
                    id,
                    layer,
                    shape,
                } => {
                    let new = Some(Thing::Shape(layer, shape));
                    thing(&mut out, Id::Shape(cell, id), None, new);
                }
                Change::RemoveShape {
                    cell,
                    id,
                    layer,
                    shape,
                } => {
                    let old = Some(Thing::Shape(layer, shape));
                    thing(&mut out, Id::Shape(cell, id), old, None);
                }
                Change::InsertLabel { cell, id, label } => {
                    let new = Some(Thing::Label(label));
                    thing(&mut out, Id::Label(cell, id), None, new);
                }
                Change::RemoveLabel { cell, id, label } => {
                    let old = Some(Thing::Label(label));
                    thing(&mut out, Id::Label(cell, id), old, None);
                }
                Change::InsertInstance { cell, id, inst } => {
                    let new = Some(Thing::Placed(inst));
                    thing(&mut out, Id::Placed(cell, id), None, new);
                }
                Change::RemoveInstance { cell, id, inst } => {
                    let old = Some(Thing::Placed(inst));
                    thing(&mut out, Id::Placed(cell, id), old, None);
                }
            }
        }
        out.things.retain(|(_, before, after)| before != after);
        out
    }
}

/// A Python string.
fn text(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The rotation and the mirror of an orientation, as `place` has them.
fn turn(o: Orientation) -> (i64, bool) {
    match o {
        Orientation::R0 => (0, false),
        Orientation::R90 => (90, false),
        Orientation::R180 => (180, false),
        Orientation::R270 => (270, false),
        Orientation::MX => (0, true),
        Orientation::MXR90 => (90, true),
        Orientation::MY => (180, true),
        Orientation::MYR90 => (270, true),
    }
}

impl Writer<'_> {
    fn n(&self, v: Coord) -> String {
        let unit = self.tech.lambda.filter(|l| *l > 0);
        let unit = unit.unwrap_or(Coord::from(self.tech.dbu_per_micron));
        (v as f64 / unit as f64).to_string()
    }

    fn at(&self, p: Point) -> String {
        format!("({}, {})", self.n(p.x), self.n(p.y))
    }

    fn corners(&self, r: Rect) -> String {
        let all = [r.x0, r.y0, r.x1, r.y1].map(|v| self.n(v));
        all.join(", ")
    }

    fn points(&self, points: &[Point]) -> String {
        let all: Vec<String> = points.iter().map(|p| self.at(*p)).collect();
        format!("[{}]", all.join(", "))
    }

    fn cell(&self, id: CellId) -> String {
        match id == self.main {
            true => "cell".into(),
            false => format!("design[{}]", text(self.name(id))),
        }
    }

    fn name(&self, id: CellId) -> &str {
        self.cells.names.get(&id).map_or("", String::as_str)
    }

    fn layer(&self, id: LayerId) -> String {
        text(self.lib.layer_name(id).unwrap_or_default())
    }

    fn line(&mut self, line: &str) {
        self.out.push_str(line);
        self.out.push('\n');
    }

    fn step(&mut self, label: &str, step: &Step) {
        let mut before = std::mem::take(&mut self.out);
        let made_before: HashSet<CellId> = self.cells.generated.keys().copied().collect();
        for (id, to) in &step.generated {
            self.cells.set_generated(*id, to.as_ref());
        }
        for id in &step.new_cells {
            if !self.cells.generated.contains_key(id) {
                let name = text(self.name(*id));
                self.line(&format!("design.new_cell({name})"));
            }
        }
        for (id, name) in &step.new_names {
            if !self.cells.generated.contains_key(id) {
                let cell = self.cell(*id);
                self.line(&format!("{cell}.name = {}", text(name)));
            }
            self.cells.names.insert(*id, name.clone());
        }
        // What goes comes first, as something else can take its place.
        self.change(&step.things);
        for (id, before, after) in &step.things {
            let (Some(after), false) = (after, self.is_made(*id)) else {
                continue;
            };
            let same = |b: &Thing| b.moved(after.at() - b.at()) == *after;
            if !before.as_ref().is_some_and(same) {
                self.draw(*id, after);
            }
        }
        if step.schematic {
            self.line("# A schematic was changed here, which a script can't do yet.");
        }
        for id in &step.gone {
            // Those go with the last place that shows them.
            if !self.cells.generated.contains_key(id) && !made_before.contains(id) {
                let cell = self.cell(*id);
                self.line(&format!("{cell}.remove()"));
            }
        }
        // Each step says what it is, unless there is nothing to say about it.
        if !self.out.is_empty() {
            let _ = write!(before, "\n# {}\n{}", label.replace('\n', " "), self.out);
        }
        self.out = before;
    }

    /// Writes how to move and remove things.
    ///
    /// Everything is looked up before anything changes. Otherwise a thing could be
    /// taken for another one that was just moved to its place.
    fn change(&mut self, things: &[(Id, Option<Thing>, Option<Thing>)]) {
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        let mut found: HashMap<String, usize> = HashMap::new();
        for (id, before, after) in things {
            let (Some(before), false) = (before, self.is_made(*id)) else {
                continue;
            };
            let what = match self.variables.get(id) {
                Some(name) => name.clone(),
                None => {
                    let all = self.look_up(*id, before);
                    let n = found.entry(all.clone()).or_default();
                    *n += 1;
                    format!("{all}[{}]", *n - 1)
                }
            };
            let by = after.as_ref().map(|a| a.at() - before.at());
            let action = match by.filter(|by| Some(&before.moved(*by)) == after.as_ref()) {
                Some(by) => format!("move({}, {})", self.n(by.x), self.n(by.y)),
                None => {
                    self.variables.remove(id);
                    "remove()".into()
                }
            };
            match groups.iter_mut().find(|(a, _)| *a == action) {
                Some((_, all)) => all.push(what),
                None => groups.push((action, vec![what])),
            }
        }
        if let [(action, all)] = &groups[..]
            && let [what] = &all[..]
        {
            self.line(&format!("{what}.{action}"));
            return;
        }
        let several = groups.len() > 1;
        let list = |i: usize| match several {
            true => format!("things{}", i + 1),
            false => "things".into(),
        };
        for (i, (_, all)) in groups.iter().enumerate() {
            self.line(&format!("{} = [", list(i)));
            for what in all {
                self.line(&format!("    {what},"));
            }
            self.line("]");
        }
        for (i, (action, _)) in groups.iter().enumerate() {
            self.line(&format!("for thing in {}:", list(i)));
            self.line(&format!("    thing.{action}"));
        }
    }

    /// Whether it is in a cell that ICLP makes, so it comes with that.
    fn is_made(&self, id: Id) -> bool {
        let (Id::Shape(cell, _) | Id::Label(cell, _) | Id::Placed(cell, _)) = id;
        self.cells.generated.contains_key(&cell)
    }

    /// An expression for a list with something in it that is there.
    fn look_up(&self, id: Id, now: &Thing) -> String {
        let (Id::Shape(cell, _) | Id::Label(cell, _) | Id::Placed(cell, _)) = id;
        let cell = self.cell(cell);
        match now {
            Thing::Shape(l, s) => {
                let (layer, corners) = (self.layer(*l), self.corners(s.bbox()));
                format!("{cell}.shapes({layer}, box=({corners}))")
            }
            Thing::Label(l) => {
                let (name, at) = (text(&l.text), self.at(l.at));
                format!("{cell}.labels({name}, at={at})")
            }
            Thing::Placed(i) => {
                let (name, at) = (text(self.name(i.cell)), self.at(i.transform.offset));
                format!("{cell}.placed({name}, at={at})")
            }
        }
    }

    /// Writes how to draw something, and gives it a name if it needs one.
    fn draw(&mut self, id: Id, thing: &Thing) {
        let (Id::Shape(cell, _) | Id::Label(cell, _) | Id::Placed(cell, _)) = id;
        let cell = self.cell(cell);
        let (kind, how) = match thing {
            Thing::Shape(l, s) => {
                let layer = self.layer(*l);
                match s {
                    Shape::Rect(r) => (
                        "box",
                        format!("{cell}.draw_box({layer}, {})", self.corners(*r)),
                    ),
                    Shape::Polygon(p) => (
                        "polygon",
                        format!("{cell}.draw_polygon({layer}, {})", self.points(p.points())),
                    ),
                    Shape::Path(p) => {
                        let (points, width) = (self.points(&p.points), self.n(p.width));
                        let ends = match p.end {
                            PathEnd::Square => "",
                            PathEnd::Flush => ", square_ends=False",
                        };
                        let how = format!("draw_wire({layer}, {points}, {width}{ends})");
                        ("wire", format!("{cell}.{how}"))
                    }
                }
            }
            Thing::Label(l) => {
                let (name, layer) = (text(&l.text), self.layer(l.layer));
                let (x, y) = (self.n(l.at.x), self.n(l.at.y));
                let pin = if l.pin { "" } else { ", pin=False" };
                let how = format!("{cell}.label({name}, {layer}, {x}, {y}{pin})");
                ("label", how)
            }
            Thing::Placed(i) if self.cells.own(i.cell).is_some() => {
                ("made", self.place_own(&cell, i))
            }
            Thing::Placed(i) => match self.cells.part(i.cell) {
                Some(part) if i.array.is_none() && i.name.is_none() => {
                    ("part", self.make(&cell, &part, &i.transform))
                }
                // Rows of a part are rows of the cell that holds it.
                Some(part) => {
                    let how = self.make(&cell, &part, &Transform::default());
                    self.line(&format!("part = {how}"));
                    let how = self.place(&cell, "part.cell", i);
                    let name = self.new_name("placed");
                    self.line(&format!("{name} = {how}"));
                    self.line("part.remove()");
                    self.variables.insert(id, name);
                    return;
                }
                None => ("placed", self.place(&cell, &self.cell(i.cell), i)),
            },
        };
        if self.wanted.contains(&id) {
            let name = self.new_name(kind);
            self.line(&format!("{name} = {how}"));
            self.variables.insert(id, name);
        } else {
            self.line(&how);
        }
    }

    /// A name that nothing else has.
    fn new_name(&self, kind: &str) -> String {
        let taken = |n: &String| self.variables.values().any(|v| v == n);
        let mut names = (1..).map(|n| format!("{kind}{n}"));
        names.find(|n| !taken(n)).expect("there are more numbers")
    }

    fn turned(&self, t: &Transform) -> String {
        let (rotate, mirror) = turn(t.orient);
        let mut out = String::new();
        if rotate != 0 {
            let _ = write!(out, ", rotate={rotate}");
        }
        if mirror {
            out += ", mirror=True";
        }
        out
    }

    /// How to make a part.
    fn make(&self, cell: &str, part: &Part, t: &Transform) -> String {
        let there = format!("at={}{}", self.at(t.offset), self.turned(t));
        match part {
            Part::Transistor {
                device,
                width,
                length,
                fingers,
            } => {
                let (kind, w, l) = (text(device), self.n(*width), self.n(*length));
                let fingers = match fingers {
                    1 => String::new(),
                    n => format!("fingers={n}, "),
                };
                format!("{cell}.place_transistor({kind}, {w}, {l}, {fingers}{there})")
            }
            Part::Holes {
                via,
                on,
                columns,
                rows,
            } => {
                let (via, on) = (text(via), text(on));
                format!("{cell}.place_contacts({via}, {on}, {columns}, {rows}, {there})")
            }
            Part::Tap {
                device,
                columns,
                rows,
            } => format!(
                "{cell}.place_tap({}, {columns}, {rows}, {there})",
                text(device)
            ),
        }
    }

    /// How to place a cell that a script draws.
    fn place_own(&mut self, cell: &str, i: &Instance) -> String {
        let Some((module, function, made)) = self.cells.own(i.cell) else {
            return String::new();
        };
        let module = module.to_owned();
        let mut out = format!("{module}.{function}.place({cell}, {}", self.how(i));
        for (name, value) in &made.params {
            let value = match serde_json::from_str(value) {
                Ok(serde_json::Value::Bool(true)) => "True".into(),
                Ok(serde_json::Value::Bool(false)) => "False".into(),
                Ok(serde_json::Value::String(s)) => text(&s),
                _ => value.clone(),
            };
            let _ = write!(out, ", {name}={value}");
        }
        self.modules.insert(module);
        out + ")"
    }

    /// How to place a cell, given an expression for it.
    fn place(&self, cell: &str, what: &str, i: &Instance) -> String {
        format!("{cell}.place({what}, {})", self.how(i))
    }

    /// Where a cell is placed, how it is turned, and how many there are.
    fn how(&self, i: &Instance) -> String {
        let at = self.at(i.transform.offset);
        let mut more = self.turned(&i.transform);
        if let Some(a) = i.array {
            let pitch = self.at(a.pitch);
            let _ = write!(
                more,
                ", columns={}, rows={}, pitch={pitch}",
                a.columns, a.rows
            );
        }
        if let Some(name) = &i.name {
            let _ = write!(more, ", name={}", text(name));
        }
        at + &more
    }
}
