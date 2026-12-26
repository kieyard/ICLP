// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_db::{SchematicPart, Symbol};
use iclp_geom::Point;
use iclp_tech::{Channel, Technology};

/// A line or circle of a symbol, in steps of the grid.
#[derive(Debug, Clone, PartialEq)]
pub enum Stroke {
    /// Straight lines from point to point.
    Line(Vec<[f32; 2]>),
    /// A circle: its middle and its radius.
    Circle([f32; 2], f32),
}

/// Whether a supply of this name is the high one, which goes at the top.
pub fn is_high(name: &str, tech: &Technology) -> bool {
    let mut devices = tech.devices.iter();
    devices.any(|d| d.channel == Channel::P && d.is_body(name))
}

/// How far the box behind it can be seen, if a symbol stands for several cells.
const BEHIND: f32 = 0.3;

/// Half the width and height of the box that stands for a cell.
fn half(left: &[String], right: &[String]) -> (i64, i64) {
    let longest = |names: &[String]| names.iter().map(|n| n.chars().count()).max().unwrap_or(0);
    // Room for the names of the pins, at about this much for each letter.
    let across = 0.45 * (longest(left) + longest(right)) as f64 + 1.5;
    let rows = left.len().max(right.len()).max(1);
    (((across / 2.0).ceil() as i64).max(2), rows as i64)
}

/// The pins without the part being moved or turned.
fn own_pins(symbol: &Symbol) -> Vec<Point> {
    match symbol {
        Symbol::Transistor { .. } => vec![Point::new(-2, 0), Point::new(0, 2), Point::new(0, -2)],
        Symbol::Cell { left, right, .. } => {
            let x = half(left, right).0 + 1;
            let side = |names: &[String], x: i64| {
                let top = names.len() as i64 - 1;
                let rows = (0..=top).map(move |i| Point::new(x, top - 2 * i));
                rows.collect::<Vec<_>>()
            };
            [side(left, -x), side(right, x)].concat()
        }
        _ => vec![Point::ORIGIN],
    }
}

/// Where wires join a part: for a transistor the gate, then its two ends; for a
/// cell the pins on the left, then those on the right.
pub fn pins(part: &SchematicPart) -> Vec<Point> {
    let own = own_pins(&part.symbol).into_iter();
    own.map(|p| part.place.apply(p)).collect()
}

/// Whether a wire on pin `i` of a part goes on level, rather than up or down.
/// `None` if it can go either way.
pub(crate) fn is_level(part: &SchematicPart, i: usize) -> Option<bool> {
    let level = match part.symbol {
        Symbol::Transistor { .. } => i == 0,
        Symbol::Cell { .. } => true,
        _ => return None,
    };
    let along = part.place.orient.apply(Point::new(1, 0));
    Some((along.y == 0) == level)
}

/// The names of the pins of a cell's symbol: where each is written, and which
/// way it goes on from there, as in [`name_at`].
pub fn pin_names(part: &SchematicPart) -> Vec<(String, [f32; 2], [i8; 2])> {
    let Symbol::Cell { left, right, .. } = &part.symbol else {
        return Vec::new();
    };
    let names = left.iter().chain(right).zip(own_pins(&part.symbol));
    let at = names.enumerate().map(|(i, (name, p))| {
        // Written inside the box, beside the line.
        let way = if i < left.len() { 1 } else { -1 };
        let inside = [p.x as f32 + 1.3 * way as f32, p.y as f32];
        let to = part.place.orient.apply(Point::new(way, 0));
        (name.clone(), put(part, inside), [to.x as i8, to.y as i8])
    });
    at.collect()
}

/// The short lines from a cell's pins to its box, in the order of [`pins`].
/// Other parts have none.
pub fn stubs(part: &SchematicPart) -> Vec<[[f32; 2]; 2]> {
    if !matches!(part.symbol, Symbol::Cell { .. }) {
        return Vec::new();
    }
    let own = own_pins(&part.symbol).into_iter();
    own.map(|p| {
        let (x, y) = (p.x as f32, p.y as f32);
        [put(part, [x, y]), put(part, [x - x.signum(), y])]
    })
    .collect()
}

/// A point of the symbol, on the drawing.
fn put(part: &SchematicPart, [x, y]: [f32; 2]) -> [f32; 2] {
    // Only whole numbers can be turned exactly, so this turns the two axes.
    let turn = part.place.orient;
    let (across, up) = (turn.apply(Point::new(1, 0)), turn.apply(Point::new(0, 1)));
    let at = part.place.offset;
    [
        at.x as f32 + x * across.x as f32 + y * up.x as f32,
        at.y as f32 + x * across.y as f32 + y * up.y as f32,
    ]
}

/// The lines of a part.
pub fn strokes(part: &SchematicPart, tech: &Technology) -> Vec<Stroke> {
    let line = |p: &[[f32; 2]]| Stroke::Line(p.to_vec());
    let own = match &part.symbol {
        Symbol::Transistor { device, .. } => {
            let kind = tech.devices.iter().find(|d| d.name == *device);
            let mut out = vec![
                line(&[[0.0, 2.0], [0.0, 1.0], [-0.6, 1.0]]),
                line(&[[0.0, -2.0], [0.0, -1.0], [-0.6, -1.0]]),
                line(&[[-0.6, 1.25], [-0.6, -1.25]]),
                line(&[[-1.0, 1.0], [-1.0, -1.0]]),
            ];
            if kind.is_some_and(|d| d.channel == Channel::P) {
                out.push(Stroke::Circle([-1.25, 0.0], 0.25));
                out.push(line(&[[-2.0, 0.0], [-1.5, 0.0]]));
            } else {
                out.push(line(&[[-2.0, 0.0], [-1.0, 0.0]]));
            }
            out
        }
        Symbol::Cell {
            left,
            right,
            copies,
            ..
        } => {
            let (w, h) = half(left, right);
            let (w, h) = (w as f32, h as f32);
            let mut out = vec![line(&[[-w, -h], [w, -h], [w, h], [-w, h], [-w, -h]])];
            if *copies > 1 {
                // The edge of another one behind it.
                let d = BEHIND;
                let edge = [[d - w, h], [d - w, h + d], [w + d, h + d]];
                out.push(line(&edge));
                out.push(line(&[[w + d, h + d], [w + d, d - h], [w, d - h]]));
            }
            for p in own_pins(&part.symbol) {
                let (x, y) = (p.x as f32, p.y as f32);
                out.push(line(&[[x, y], [x - x.signum(), y]]));
            }
            out
        }
        Symbol::Supply(name) if is_high(name, tech) => vec![
            line(&[[0.0, 0.0], [0.0, 1.0]]),
            line(&[[-1.0, 1.0], [1.0, 1.0]]),
        ],
        Symbol::Supply(_) => vec![
            line(&[[0.0, 0.0], [0.0, -1.0]]),
            line(&[[-1.0, -1.0], [1.0, -1.0]]),
            line(&[[-0.6, -1.35], [0.6, -1.35]]),
            line(&[[-0.2, -1.7], [0.2, -1.7]]),
        ],
        Symbol::Pin(_) => vec![line(&[
            [0.0, 0.0],
            [-0.5, 0.5],
            [-1.2, 0.5],
            [-1.2, -0.5],
            [-0.5, -0.5],
            [0.0, 0.0],
        ])],
        Symbol::Name(_) => vec![line(&[[0.0, 0.0], [0.4, 0.4]])],
    };
    let there = |s: Stroke| match s {
        Stroke::Line(p) => Stroke::Line(p.into_iter().map(|p| put(part, p)).collect()),
        Stroke::Circle(p, r) => Stroke::Circle(put(part, p), r),
    };
    own.into_iter().map(there).collect()
}

/// Where the name of a part goes, and which way it goes on from there: 1 to the
/// right or up, -1 to the left or down, 0 for centred. Names are always level.
pub fn name_at(part: &SchematicPart, tech: &Technology) -> ([f32; 2], [i8; 2]) {
    let [x, y]: [f32; 2] = match &part.symbol {
        Symbol::Transistor { .. } => [0.5, 0.0],
        Symbol::Cell {
            left,
            right,
            copies,
            ..
        } => {
            let behind = if *copies > 1 { BEHIND } else { 0.0 };
            [0.0, half(left, right).1 as f32 + 0.2 + behind]
        }
        Symbol::Supply(n) if is_high(n, tech) => [0.0, 1.2],
        Symbol::Supply(_) => [0.0, -1.9],
        Symbol::Pin(_) => [-1.4, 0.0],
        Symbol::Name(_) => [0.4, 0.5],
    };
    let way = match part.symbol {
        Symbol::Transistor { .. } => Point::new(1, 0),
        Symbol::Cell { .. } => Point::new(0, 1),
        Symbol::Supply(_) => Point::new(0, y.signum() as i64),
        Symbol::Pin(_) => Point::new(-1, 0),
        Symbol::Name(_) => Point::new(1, 1),
    };
    let way = part.place.orient.apply(way);
    (put(part, [x, y]), [way.x as i8, way.y as i8])
}

/// The box around the lines of a part: left, bottom, right, top.
pub fn area(part: &SchematicPart, tech: &Technology) -> [f32; 4] {
    let mut out = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut add = |[x, y]: [f32; 2], r: f32| {
        out = [
            out[0].min(x - r),
            out[1].min(y - r),
            out[2].max(x + r),
            out[3].max(y + r),
        ];
    };
    for s in strokes(part, tech) {
        match s {
            Stroke::Line(points) => points.into_iter().for_each(|p| add(p, 0.0)),
            Stroke::Circle(p, r) => add(p, r),
        }
    }
    out
}
