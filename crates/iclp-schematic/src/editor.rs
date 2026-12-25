// SPDX-License-Identifier: GPL-2.0-or-later
use crate::moving::{corner, moved, tidy};
use crate::symbol::{area, pins};
use iclp_db::{Schematic, SchematicPart, Segment, Symbol};
use iclp_edit::{Pointer, Turn};
use iclp_geom::{Orientation, Point, Transform};
use iclp_tech::Technology;
use std::collections::BTreeSet;

/// Something in the drawing, by its place in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    /// A symbol.
    Part(usize),
    /// A piece of wire.
    Wire(usize),
}

/// What the pointer does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Tool {
    /// Picks and moves things.
    #[default]
    Select,
    /// Draws wires.
    Wire,
    /// Places a symbol.
    Place(Symbol),
}

/// The drawing after a change.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    /// What was done, for Undo.
    pub label: String,
    /// The new drawing.
    pub to: Schematic,
}

#[derive(Debug, Clone, Default, PartialEq)]
enum State {
    #[default]
    Idle,
    /// Moving what is selected.
    Move { from: Point, to: Point },
    /// Selecting everything in a box.
    Area { from: [f64; 2], to: [f64; 2] },
    /// Drawing a wire: the corners clicked so far.
    Wire(Vec<Point>),
}

/// What is being done to a schematic. The drawing itself is passed in, and
/// changes come back as [`Edit`]s.
#[derive(Debug, Default)]
pub struct Editor {
    tool: Tool,
    /// Which way round a symbol is placed.
    turn: Orientation,
    selection: BTreeSet<Item>,
    state: State,
    pointer: Option<Point>,
}

fn nearest(world: [f64; 2]) -> Point {
    let far = Schematic::FURTHEST as f64;
    let [x, y] = world.map(|v| v.round().clamp(-far, far) as i64);
    Point::new(x, y)
}

fn count(n: usize) -> String {
    match n {
        1 => "1 item".into(),
        n => format!("{n} items"),
    }
}

impl Editor {
    /// The tool in use.
    pub fn tool(&self) -> &Tool {
        &self.tool
    }

    /// Takes up a tool.
    pub fn set_tool(&mut self, tool: Tool) {
        self.state = State::Idle;
        if tool != Tool::Select {
            self.selection.clear();
        }
        if !matches!((&tool, &self.tool), (Tool::Place(a), Tool::Place(b)) if std::mem::discriminant(a) == std::mem::discriminant(b))
        {
            self.turn = Orientation::R0;
        }
        self.tool = tool;
    }

    /// What is selected.
    pub fn selection(&self) -> &BTreeSet<Item> {
        &self.selection
    }

    /// The selected symbol, if it is the only thing selected.
    pub fn selected_part(&self) -> Option<usize> {
        match (self.selection.len(), self.selection.first()) {
            (1, Some(Item::Part(i))) => Some(*i),
            _ => None,
        }
    }

    /// Lets go of everything, as when another drawing is opened or a change is
    /// undone.
    pub fn forget(&mut self) {
        self.selection.clear();
        self.state = State::Idle;
    }

    /// Whether a wire is being drawn.
    pub fn is_wiring(&self) -> bool {
        matches!(self.state, State::Wire(_))
    }

    /// Selects everything.
    pub fn select_all(&mut self, s: &Schematic) {
        self.set_tool(Tool::Select);
        self.selection = (0..s.parts.len())
            .map(Item::Part)
            .chain((0..s.wires.len()).map(Item::Wire))
            .collect();
    }

    /// What is at a place, within `reach` steps of it. Symbols come before
    /// wires, and smaller symbols before bigger ones.
    pub fn pick(s: &Schematic, tech: &Technology, at: [f64; 2], reach: f64) -> Option<Item> {
        let [x, y] = at;
        let parts = s.parts.iter().enumerate().filter_map(|(i, p)| {
            let [l, b, r, t] = area(p, tech).map(f64::from);
            // A name is small, and is written beside its line.
            let more = if matches!(p.symbol, Symbol::Name(_)) {
                0.3
            } else {
                0.0
            };
            let inside = (l - reach..=r + reach + 2.0 * more).contains(&x)
                && (b - reach..=t + reach + 2.0 * more).contains(&y);
            inside.then_some(((r - l) * (t - b), i))
        });
        let wires = s.wires.iter().enumerate().filter_map(|(i, w)| {
            let [a, b] = w.ends();
            let dx = (a.x as f64 - x).max(x - b.x as f64).max(0.0);
            let dy = (a.y as f64 - y).max(y - b.y as f64).max(0.0);
            let far = dx.hypot(dy);
            (far <= reach).then_some((far, i))
        });
        let part = parts.min_by(|a, b| a.0.total_cmp(&b.0));
        let wire = wires.min_by(|a, b| a.0.total_cmp(&b.0));
        part.map(|p| Item::Part(p.1))
            .or(wire.map(|w| Item::Wire(w.1)))
    }

    /// Handles the pointer. `at` is in steps of the grid, with y going up, and
    /// `reach` is how far from it things can be picked.
    pub fn pointer(
        &mut self,
        s: &Schematic,
        tech: &Technology,
        kind: Pointer,
        at: [f64; 2],
        (shift, reach): (bool, f64),
    ) -> Option<Edit> {
        let p = nearest(at);
        self.pointer = Some(p);
        match kind {
            Pointer::Down => match self.tool.clone() {
                Tool::Select => {
                    let item = Self::pick(s, tech, at, reach);
                    self.press(item, at, shift);
                }
                Tool::Wire => return self.wire_to(s, p),
                Tool::Place(symbol) => return Some(self.place(s, symbol, p)),
            },
            Pointer::Move => match &mut self.state {
                State::Move { to, .. } => *to = p,
                State::Area { to, .. } => *to = at,
                _ => {}
            },
            Pointer::Up => match std::mem::take(&mut self.state) {
                State::Move { from, .. } if from != p => {
                    let by = Transform::new(Orientation::R0, p - from);
                    return Some(self.shift(s, tech, &by, "Move"));
                }
                State::Area { from, .. } => self.pick_in(s, tech, from, at),
                State::Wire(points) => self.state = State::Wire(points),
                _ => {}
            },
        }
        None
    }

    fn press(&mut self, item: Option<Item>, at: [f64; 2], shift: bool) {
        match item {
            Some(item) if shift => {
                if !self.selection.remove(&item) {
                    self.selection.insert(item);
                }
            }
            Some(item) => {
                if !self.selection.contains(&item) {
                    self.selection = [item].into();
                }
                let p = nearest(at);
                self.state = State::Move { from: p, to: p };
            }
            None => {
                if !shift {
                    self.selection.clear();
                }
                self.state = State::Area { from: at, to: at };
            }
        }
    }

    fn pick_in(&mut self, s: &Schematic, tech: &Technology, a: [f64; 2], b: [f64; 2]) {
        let (x, y) = (
            a[0].min(b[0])..=a[0].max(b[0]),
            a[1].min(b[1])..=a[1].max(b[1]),
        );
        let holds = |px: f64, py: f64| x.contains(&px) && y.contains(&py);
        for (i, part) in s.parts.iter().enumerate() {
            let [l, b, r, t] = area(part, tech).map(f64::from);
            if holds(l, b) && holds(r, t) {
                self.selection.insert(Item::Part(i));
            }
        }
        for (i, w) in s.wires.iter().enumerate() {
            if w.ends().iter().all(|p| holds(p.x as f64, p.y as f64)) {
                self.selection.insert(Item::Wire(i));
            }
        }
    }

    fn place(&mut self, s: &Schematic, symbol: Symbol, at: Point) -> Edit {
        let label = match &symbol {
            Symbol::Transistor { device, .. } => format!("Place {device}"),
            other => format!("Place {}", other.name().unwrap_or("part")),
        };
        let mut to = s.clone();
        to.parts.push(SchematicPart {
            symbol,
            place: Transform::new(self.turn, at),
        });
        Edit { label, to }
    }

    /// Goes on with a wire, or starts one. It ends on a pin or another wire, or
    /// where it is clicked twice.
    fn wire_to(&mut self, s: &Schematic, p: Point) -> Option<Edit> {
        let State::Wire(points) = &mut self.state else {
            self.state = State::Wire(vec![p]);
            return None;
        };
        if points.last() == Some(&p) {
            return self.finish(s);
        }
        points.push(p);
        let on_pin = s.parts.iter().any(|part| pins(part).contains(&p));
        match on_pin || s.wires.iter().any(|w| w.contains(p)) {
            true => self.finish(s),
            false => None,
        }
    }

    /// Ends the wire that is being drawn, at the last place clicked.
    pub fn finish(&mut self, s: &Schematic) -> Option<Edit> {
        let State::Wire(points) = std::mem::take(&mut self.state) else {
            return None;
        };
        let new = route(s, &points);
        (!new.is_empty()).then(|| {
            let mut to = s.clone();
            to.wires.extend(new);
            to.wires = tidy(&to.wires);
            Edit {
                label: "Draw a wire".into(),
                to,
            }
        })
    }

    /// Stops what is being done, then takes up the select tool, then selects
    /// nothing.
    pub fn cancel(&mut self) {
        if self.state != State::Idle {
            self.state = State::Idle;
        } else if self.tool != Tool::Select {
            self.set_tool(Tool::Select);
        } else {
            self.selection.clear();
        }
    }

    /// Deletes what is selected, or takes back the last corner of a wire.
    pub fn delete(&mut self, s: &Schematic) -> Option<Edit> {
        if let State::Wire(points) = &mut self.state {
            points.pop();
            if points.is_empty() {
                self.state = State::Idle;
            }
            return None;
        }
        if self.selection.is_empty() {
            return None;
        }
        self.state = State::Idle;
        let gone = std::mem::take(&mut self.selection);
        let mut to = Schematic::default();
        for (i, p) in s.parts.iter().enumerate() {
            if !gone.contains(&Item::Part(i)) {
                to.parts.push(p.clone());
            }
        }
        for (i, w) in s.wires.iter().enumerate() {
            if !gone.contains(&Item::Wire(i)) {
                to.wires.push(*w);
            }
        }
        to.wires = tidy(&to.wires);
        Some(Edit {
            label: format!("Delete {}", count(gone.len())),
            to,
        })
    }

    /// Turns what is selected, or the symbol that is about to be placed.
    pub fn turn(&mut self, s: &Schematic, tech: &Technology, turn: Turn) -> Option<Edit> {
        let way = turn.orientation();
        if let Tool::Place(_) = self.tool {
            self.turn = way.compose(self.turn);
            return None;
        }
        if self.selection.is_empty() || self.state != State::Idle {
            return None;
        }
        // A symbol turns on the spot, and several things round their middle.
        let mut points = Vec::new();
        for item in &self.selection {
            match item {
                Item::Part(i) => points.push(s.parts[*i].place.offset),
                Item::Wire(i) => points.extend(s.wires[*i].ends()),
            }
        }
        let middle = |v: fn(&Point) -> i64| {
            let all = points.iter().map(v);
            let (low, high) = (all.clone().min().unwrap_or(0), all.max().unwrap_or(0));
            (low + high).div_euclid(2)
        };
        let middle = Point::new(middle(|p| p.x), middle(|p| p.y));
        let by = Transform::new(way, middle - way.apply(middle));
        let verb = if turn == Turn::Left {
            "Rotate"
        } else {
            "Mirror"
        };
        Some(self.shift(s, tech, &by, verb))
    }

    fn shift(&mut self, s: &Schematic, tech: &Technology, by: &Transform, verb: &str) -> Edit {
        let label = format!("{verb} {}", count(self.selection.len()));
        let mut to = moved(s, &self.selection, by, tech);
        // Tidying gives the wires other places in the list. The ones that were
        // selected are found again by where they are.
        let there: Vec<Segment> = self
            .selection
            .iter()
            .filter_map(|i| match i {
                Item::Wire(i) => Some(s.wires[*i]),
                Item::Part(_) => None,
            })
            .filter_map(|w| {
                let [a, b] = w.ends();
                Segment::new(by.apply(a), by.apply(b))
            })
            .collect();
        to.wires = tidy(&to.wires);
        self.selection.retain(|i| matches!(i, Item::Part(_)));
        for (i, w) in to.wires.iter().enumerate() {
            let [a, b] = w.ends();
            let was = |t: &Segment| t.contains(a) && t.contains(b);
            if there.iter().any(was) {
                self.selection.insert(Item::Wire(i));
            }
        }
        Edit { label, to }
    }

    /// The drawing as it would be if the button were let go now.
    pub fn preview(&self, s: &Schematic, tech: &Technology) -> Option<Schematic> {
        match self.state {
            State::Move { from, to } if from != to => {
                let by = Transform::new(Orientation::R0, to - from);
                Some(moved(s, &self.selection, &by, tech))
            }
            _ => None,
        }
    }

    /// The symbol that a click would place.
    pub fn stamp(&self) -> Option<SchematicPart> {
        match (&self.tool, self.pointer) {
            (Tool::Place(symbol), Some(p)) => Some(SchematicPart {
                symbol: symbol.clone(),
                place: Transform::new(self.turn, p),
            }),
            _ => None,
        }
    }

    /// The wire being drawn, up to the pointer.
    pub fn wire(&self, s: &Schematic) -> Vec<Segment> {
        match (&self.state, self.pointer) {
            (State::Wire(points), Some(p)) => {
                let mut points = points.clone();
                points.push(p);
                route(s, &points)
            }
            _ => Vec::new(),
        }
    }

    /// The box that is being dragged: two opposite corners.
    pub fn area(&self) -> Option<[[f64; 2]; 2]> {
        match self.state {
            State::Area { from, to } => Some([from, to]),
            _ => None,
        }
    }

    /// Where the pointer last was.
    pub fn at(&self) -> Option<Point> {
        self.pointer
    }

    /// The pointer left the drawing.
    pub fn leave(&mut self) {
        self.pointer = None;
    }
}

/// Level and upright pieces through some points. A wire leaves a symbol the way
/// its pin points, and otherwise carries on the way it went.
fn route(s: &Schematic, points: &[Point]) -> Vec<Segment> {
    let facing = |p: Point| {
        s.parts.iter().find_map(|part| {
            let at = pins(part);
            let i = at.iter().position(|q| *q == p)?;
            // Only transistors have a middle that the pins point away from.
            (at.len() > 1).then(|| at[i].y == part.place.offset.y)
        })
    };
    let mut out: Vec<Segment> = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let level_first = match (facing(a), facing(b), out.last()) {
            (Some(level), _, None) => level,
            (_, Some(level), _) => !level,
            (_, _, Some(last)) => last.is_level(),
            _ => (b.x - a.x).abs() >= (b.y - a.y).abs(),
        };
        out.extend(corner(a, b, level_first));
    }
    out
}
