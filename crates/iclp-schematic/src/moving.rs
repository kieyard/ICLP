// SPDX-License-Identifier: GPL-2.0-or-later
//! Tidies wires, and moves parts so that the wires on them follow.

use crate::editor::Item;
use crate::symbol::pins;
use crate::wiring::Wiring;
use iclp_db::{Schematic, Segment};
use iclp_geom::{Point, Transform};
use iclp_tech::Technology;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Joins pieces of wire that lie in line, without changing what they join. Two
/// wires that cross without a dot stay that way, and dots stay dots.
pub(crate) fn tidy(wires: &[Segment]) -> Vec<Segment> {
    // Where a wire ends on another, they are joined.
    let ends: HashSet<Point> = wires.iter().flat_map(Segment::ends).collect();
    let mut lines: BTreeMap<(bool, i64), Vec<(i64, i64)>> = BTreeMap::new();
    for w in wires {
        let [a, b] = w.ends();
        let (line, span) = match w.is_level() {
            true => (a.y, (a.x, b.x)),
            false => (a.x, (a.y, b.y)),
        };
        lines.entry((w.is_level(), line)).or_default().push(span);
    }
    for spans in lines.values_mut() {
        spans.sort_unstable();
        let mut out: Vec<(i64, i64)> = Vec::new();
        for s in spans.iter() {
            match out.last_mut() {
                Some(last) if s.0 <= last.1 => last.1 = last.1.max(s.1),
                _ => out.push(*s),
            }
        }
        *spans = out;
    }
    let upright: Vec<(i64, (i64, i64))> = lines
        .iter()
        .filter(|((level, _), _)| !level)
        .flat_map(|((_, x), spans)| spans.iter().map(|s| (*x, *s)))
        .collect();
    let mut out = Vec::new();
    for ((level, line), spans) in &lines {
        for (from, to) in spans {
            let point = |v: i64| match level {
                true => Point::new(v, *line),
                false => Point::new(*line, v),
            };
            let mut start = *from;
            if *level {
                // A dot between two wires that both go on needs an end there.
                for (x, (low, high)) in &upright {
                    let crosses = (start + 1..*to).contains(x) && (low + 1..*high).contains(line);
                    if crosses && ends.contains(&point(*x)) {
                        out.extend(Segment::new(point(start), point(*x)));
                        start = *x;
                    }
                }
            }
            out.extend(Segment::new(point(start), point(*to)));
        }
    }
    out.sort_unstable();
    out
}

/// How a wire gets from one place to another.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    LevelFirst,
    UprightFirst,
}

/// Up to two pieces of wire from one point to another.
pub(crate) fn corner(a: Point, b: Point, level_first: bool) -> Vec<Segment> {
    let turn = match level_first {
        true => Point::new(b.x, a.y),
        false => Point::new(a.x, b.y),
    };
    let pieces = [Segment::new(a, turn), Segment::new(turn, b)];
    pieces.into_iter().flatten().collect()
}

/// Which pins are joined, to tell whether two drawings are the same circuit.
fn joined(s: &Schematic, tech: &Technology) -> Vec<Vec<usize>> {
    let mut seen = HashMap::new();
    // Lines that stand for several wires count bit by bit.
    let parts = Wiring::new(s, tech).parts.into_iter();
    let mut parts: Vec<Vec<usize>> = parts.map(|p| p.concat()).collect();
    for net in parts.iter_mut().flatten() {
        let next = seen.len();
        *net = *seen.entry(*net).or_insert(next);
    }
    parts
}

/// Moves or turns some of the drawing. Wires stay joined to what moves: they
/// stretch, or get a corner. The items keep their places in the list of parts;
/// the wires are left as they fall, for [`tidy`].
pub(crate) fn moved(
    s: &Schematic,
    items: &BTreeSet<Item>,
    by: &Transform,
    tech: &Technology,
) -> Schematic {
    if *by == Transform::default() {
        return s.clone();
    }
    let before = joined(s, tech);
    let mut first = None;
    for way in [Way::LevelFirst, Way::UprightFirst] {
        for slide in [true, false] {
            let out = carry(s, items, by, way, slide);
            if joined(&out, tech) == before {
                return out;
            }
            first.get_or_insert(out);
        }
    }
    // It was put on something else, so that is what is wanted.
    first.unwrap_or_else(|| s.clone())
}

fn carry(
    s: &Schematic,
    items: &BTreeSet<Item>,
    by: &Transform,
    way: Way,
    slide: bool,
) -> Schematic {
    let mut out = s.clone();
    let goes = |i: usize| items.contains(&Item::Wire(i));
    // The points that move.
    let mut points: BTreeSet<Point> = BTreeSet::new();
    let mut still_pins: HashSet<Point> = HashSet::new();
    for (i, p) in s.parts.iter().enumerate() {
        if items.contains(&Item::Part(i)) {
            points.extend(pins(p));
            out.parts[i].place = by.compose(&p.place);
        } else {
            still_pins.extend(pins(p));
        }
    }
    let going: Vec<Segment> = (0..s.wires.len())
        .filter(|i| goes(*i))
        .map(|i| s.wires[i])
        .collect();
    // In pieces between the places where something joins, as only the last piece
    // follows a part.
    let ends = s.wires.iter().flat_map(Segment::ends);
    let joints: BTreeSet<Point> = ends.chain(s.parts.iter().flat_map(pins)).collect();
    let mut still: Vec<Segment> = Vec::new();
    for w in (0..s.wires.len()).filter(|i| !goes(*i)).map(|i| s.wires[i]) {
        let [mut from, to] = w.ends();
        for p in joints.range(from..=to).filter(|p| w.contains(**p)) {
            still.extend(Segment::new(from, *p));
            from = *p;
        }
    }
    points.extend(going.iter().flat_map(Segment::ends));
    let others = still
        .iter()
        .flat_map(Segment::ends)
        .chain(still_pins.iter().copied());
    points.extend(others.filter(|p| going.iter().any(|w| w.contains(*p))));

    let mut wires: Vec<Segment> = going
        .iter()
        .filter_map(|w| {
            let [a, b] = w.ends();
            Segment::new(by.apply(a), by.apply(b))
        })
        .collect();

    // What each point is joined to that stays: a single end of a wire can go
    // along, and anything else needs a new piece of wire.
    let mut along: Vec<[bool; 2]> = vec![[false; 2]; still.len()];
    for p in &points {
        let on: Vec<usize> = (0..still.len())
            .filter(|i| still[*i].contains(*p))
            .collect();
        let pin = still_pins.contains(p);
        match on[..] {
            [] if !pin => {}
            [i] if !pin && still[i].ends().contains(p) => {
                along[i][usize::from(still[i].ends()[1] == *p)] = true;
            }
            _ => wires.extend(corner(*p, by.apply(*p), way == Way::LevelFirst)),
        }
    }

    for i in 0..still.len() {
        let [a, b] = still[i].ends();
        let (fixed, end) = match along[i] {
            [false, false] => continue,
            [true, true] => {
                let (a, b) = (by.apply(a), by.apply(b));
                wires.extend(corner(a, b, way == Way::LevelFirst));
                continue;
            }
            [true, false] => (b, a),
            [false, true] => (a, b),
        };
        let to = by.apply(end);
        let level = still[i].is_level();
        let straight = if level {
            fixed.y == to.y
        } else {
            fixed.x == to.x
        };
        if straight {
            wires.extend(Segment::new(fixed, to));
            continue;
        }
        // If the other end is only a corner, it can slide along the next wire.
        let next: Vec<usize> = (0..still.len())
            .filter(|j| *j != i && still[*j].contains(fixed))
            .collect();
        if slide
            && let [j] = next[..]
            && along[j] == [false, false]
            && still[j].is_level() != level
            && still[j].ends().contains(&fixed)
            && !still_pins.contains(&fixed)
            && !points.contains(&fixed)
        {
            let corner = match level {
                true => Point::new(fixed.x, to.y),
                false => Point::new(to.x, fixed.y),
            };
            let [c, d] = still[j].ends();
            let far = if c == fixed { d } else { c };
            wires.extend(Segment::new(corner, to));
            match Segment::new(far, corner) {
                Some(w) => still[j] = w,
                // It got as far as the end of that wire, which is no more.
                None => along[j] = [true, true],
            }
            continue;
        }
        // Leave both ends the way the wire went, with a step half way.
        let half = match level {
            true => Point::new((fixed.x + to.x).div_euclid(2), fixed.y),
            false => Point::new(fixed.x, (fixed.y + to.y).div_euclid(2)),
        };
        wires.extend(Segment::new(fixed, half));
        wires.extend(corner(half, to, !level));
    }
    let stays = still
        .iter()
        .zip(&along)
        .filter(|(_, a)| **a == [false, false]);
    wires.extend(stays.map(|(w, _)| *w));
    out.wires = wires;
    out
}
