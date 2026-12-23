// SPDX-License-Identifier: GPL-2.0-or-later
//! What a layout looks like from the side, cut along a line.

use iclp_db::{CellId, Library};
use iclp_geom::{Coord, Point, Rect};
use iclp_tech::{LayerIndex, Stack, Technology};

/// A straight cut across a layout, level or upright.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cut {
    /// True if it runs up the page instead of across.
    pub upright: bool,
    /// Where it is: its height, or how far across if it is upright.
    pub at: Coord,
    /// Where it starts: the left end, or the bottom one.
    pub from: Coord,
    /// Where it ends.
    pub to: Coord,
}

impl Cut {
    /// The cut between two points. It is level or upright, whichever is nearer,
    /// and goes through `a`. `None` if they are in the same place.
    pub fn between(a: Point, b: Point) -> Option<Cut> {
        let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
        let upright = dy > dx;
        let (at, from, to) = match upright {
            true => (a.x, a.y, b.y),
            false => (a.y, a.x, b.x),
        };
        (from != to).then_some(Cut {
            upright,
            at,
            from: from.min(to),
            to: from.max(to),
        })
    }

    /// The place in the layout that is this far along.
    pub fn point(&self, along: Coord) -> Point {
        match self.upright {
            true => Point::new(self.at, along),
            false => Point::new(along, self.at),
        }
    }

    /// How far along the cut a place in the layout is.
    pub fn along(&self, p: Point) -> Coord {
        if self.upright { p.y } else { p.x }
    }

    /// The part of the cut inside a rectangle. Its lower edges are inside and
    /// its upper ones aren't, as for regions.
    fn through(&self, r: Rect) -> Option<Span> {
        let (across, along) = match self.upright {
            true => ((r.x0, r.x1), (r.y0, r.y1)),
            false => ((r.y0, r.y1), (r.x0, r.x1)),
        };
        let span = (along.0.max(self.from), along.1.min(self.to));
        (across.0 <= self.at && self.at < across.1 && span.0 < span.1).then_some(span)
    }
}

type Span = (Coord, Coord);

/// What a [`Block`] is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Material {
    /// Something drawn on a layer.
    Layer(LayerIndex),
    /// The silicon between a transistor's source and drain, on this layer of
    /// diffusion. Current flows through it when the transistor is on.
    Channel(LayerIndex),
    /// The thin glass between a gate and the silicon.
    GateOxide,
    /// The glass that keeps transistors apart.
    Trench,
}

/// A rectangle in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Block {
    /// What it is.
    pub material: Material,
    /// Where it starts, along the cut.
    pub from: Coord,
    /// Where it ends.
    pub to: Coord,
    /// How high its bottom is above the surface of the silicon, or how far
    /// below if it is negative.
    pub bottom: Coord,
    /// How high its top is.
    pub top: Coord,
}

impl Block {
    /// The middle, along the cut.
    pub fn middle(&self) -> Coord {
        self.from + (self.to - self.from) / 2
    }
}

/// A layout seen from the side. Everything above the surface that isn't in a
/// block is glass, and everything below it is the wafer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
    /// The blocks. Later ones are drawn over earlier ones.
    pub blocks: Vec<Block>,
    /// The lowest and highest places that anything reaches.
    pub heights: (Coord, Coord),
    /// Layers left out because they have diagonal edges here.
    pub unchecked: Vec<LayerIndex>,
}

/// Cuts a cell, with everything placed in it.
pub fn section(lib: &Library, cell: CellId, tech: &Technology, cut: Cut) -> Section {
    let mut out = Section::default();
    let (a, b) = (cut.point(cut.from), cut.point(cut.to));
    let line = Rect::from_points(a, b);
    let mut spans: Vec<Vec<Span>> = Vec::new();
    for (i, layer) in tech.layers.iter().enumerate() {
        let mut found = Vec::new();
        if let Some(id) = lib.find_layer(&layer.name) {
            for f in lib.query(cell, id, line) {
                match f.shape.to_region() {
                    Some(r) => found.extend(r.rects().filter_map(|r| cut.through(r))),
                    None if !out.unchecked.contains(&LayerIndex(i)) => {
                        out.unchecked.push(LayerIndex(i));
                    }
                    None => {}
                }
            }
        }
        spans.push(merge(found));
    }

    let mut add = |material, spans: &[Span], (bottom, top): Span| {
        out.blocks.extend(spans.iter().map(|&(from, to)| Block {
            material,
            from,
            to,
            bottom,
            top,
        }));
    };
    let each = || tech.layers.iter().enumerate();
    let implants = |wires: bool| {
        each().filter_map(move |(i, l)| match l.stack {
            Some(Stack::Implant { depth }) if l.wire == wires => Some((i, l, depth)),
            _ => None,
        })
    };

    // Wells first, then the glass between transistors, which cuts into them.
    for (i, _, depth) in implants(false) {
        add(Material::Layer(LayerIndex(i)), &spans[i], (-depth, 0));
    }
    let active = merge(
        implants(true)
            .flat_map(|(i, ..)| &spans[i])
            .copied()
            .collect(),
    );
    if tech.trench > 0 {
        let rest = without(&[(cut.from, cut.to)], &active);
        add(Material::Trench, &rest, (-tech.trench, 0));
    }
    // The gate is there first, and keeps the dopants out of what is under it.
    for (i, l, depth) in implants(true) {
        let gate = l.cut_by.map_or(&[][..], |g| &spans[g.0]);
        let doped = without(&spans[i], gate);
        add(Material::Layer(LayerIndex(i)), &doped, (-depth, 0));
        let channel = both(&spans[i], gate);
        add(Material::Channel(LayerIndex(i)), &channel, (-depth, 0));
    }
    let gates = |g: usize| tech.layers.iter().any(|l| l.cut_by == Some(LayerIndex(g)));
    for (i, l) in each() {
        if let Some(Stack::Deposit { z, thickness }) = l.stack {
            if z > 0 && gates(i) {
                add(Material::GateOxide, &both(&spans[i], &active), (0, z));
            }
            add(
                Material::Layer(LayerIndex(i)),
                &spans[i],
                (z, z + thickness),
            );
        }
    }

    // A hole goes down from the metal above until it meets something.
    for c in &tech.connections {
        let bottom_and_top = |l: &LayerIndex| match tech.layers[l.0].stack {
            Some(Stack::Implant { .. }) => Some((0, 0)),
            Some(Stack::Deposit { z, thickness }) => Some((z, z + thickness)),
            None => None,
        };
        let heights = c.between.iter().filter_map(bottom_and_top);
        let Some(top) = heights.map(|h| h.0).max() else {
            continue;
        };
        let below: Vec<(&Vec<Span>, Coord)> = c
            .between
            .iter()
            .filter_map(|l| Some((&spans[l.0], bottom_and_top(l)?.1)))
            .filter(|(_, reaches)| *reaches < top)
            .collect();
        for &(from, to) in &spans[c.via.0] {
            // It can land on different things in different places.
            let edges = below.iter().flat_map(|(s, _)| *s).flat_map(|s| [s.0, s.1]);
            let mut stops: Vec<Coord> = edges.filter(|x| from < *x && *x < to).collect();
            stops.extend([from, to]);
            stops.sort_unstable();
            stops.dedup();
            let floor = |x: Coord| {
                let here = below.iter().filter(|(s, _)| covers(s, x));
                here.map(|(_, reaches)| *reaches).max().unwrap_or(0)
            };
            let mut parts: Vec<(Span, Coord)> = Vec::new();
            for w in stops.windows(2) {
                let bottom = floor(w[0]);
                match parts.last_mut() {
                    Some((span, b)) if *b == bottom => span.1 = w[1],
                    _ => parts.push(((w[0], w[1]), bottom)),
                }
            }
            for (span, bottom) in parts {
                add(Material::Layer(c.via), &[span], (bottom, top));
            }
        }
    }
    let low = out.blocks.iter().map(|b| b.bottom).min().unwrap_or(0);
    let high = out.blocks.iter().map(|b| b.top).max().unwrap_or(0);
    out.heights = (low, high);
    out
}

fn covers(spans: &[Span], x: Coord) -> bool {
    spans.iter().any(|s| s.0 <= x && x < s.1)
}

/// Sorts spans and joins those that touch.
fn merge(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_unstable();
    let mut out: Vec<Span> = Vec::new();
    for (a, b) in spans {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// The parts of `a` that `b` doesn't cover. Both are merged.
fn without(a: &[Span], b: &[Span]) -> Vec<Span> {
    let mut out = Vec::new();
    for &(start, to) in a {
        let mut from = start;
        for &(x, y) in b.iter().filter(|s| s.1 > start && s.0 < to) {
            if from < x {
                out.push((from, x));
            }
            from = y;
        }
        if from < to {
            out.push((from, to));
        }
    }
    out
}

/// The parts that both cover.
fn both(a: &[Span], b: &[Span]) -> Vec<Span> {
    let pairs = a.iter().flat_map(|x| b.iter().map(move |y| (x, y)));
    pairs
        .map(|(x, y)| (x.0.max(y.0), x.1.min(y.1)))
        .filter(|s| s.0 < s.1)
        .collect()
}
