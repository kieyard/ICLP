// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Path, Simulator};
use iclp_extract::Circuit;
use iclp_geom::{Point, Rect};
use iclp_tech::{LayerIndex, Technology};

/// A way that current takes across the layout, from a supply to a wire.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// The level at the start.
    pub level: bool,
    /// The straight parts, in order.
    pub parts: Vec<Part>,
    /// Places that go with the sentences of [`explain`](crate::explain), by
    /// their number, counting from 1.
    pub marks: Vec<(usize, Point)>,
}

/// One straight part of a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    /// Where it starts.
    pub from: Point,
    /// Where it ends.
    pub to: Point,
    /// It passes over a transistor on metal, and not through it.
    pub over: bool,
}

/// The ways that current takes to a place on a wire. A wire that is fought over
/// has two, and one that floats or can't be told has none.
pub fn routes(
    sim: &Simulator,
    circuit: &Circuit,
    tech: &Technology,
    to: (LayerIndex, Point),
) -> Vec<Route> {
    let Some(net) = circuit.nets.at_on(to.0, to.1) else {
        return Vec::new();
    };
    let paths = sim.paths(net);
    let mut number = 0;
    let mut out = Vec::new();
    for path in paths.iter().filter(|p| !p.steps.is_empty()) {
        let parts = parts(path, circuit, tech, to);
        let mut marks = Vec::new();
        let mut mark = |p| {
            number += 1;
            marks.push((number, p));
        };
        // One sentence for the start and one for each switch.
        mark(parts[0].from);
        for s in &path.steps {
            let t = &circuit.transistors[s.transistor];
            let (a, b) = (t.source_at, t.drain_at);
            mark(Point::new((a.x + b.x) / 2, (a.y + b.y) / 2));
        }
        out.push(Route {
            level: path.level,
            parts,
            marks,
        });
    }
    // And one for the end.
    if let Some(last) = out.last_mut() {
        last.marks.push((number + 1, to.1));
    }
    out
}

/// The way that current takes along a path, from a label on the wire where it
/// starts to the place that was clicked.
fn parts(path: &Path, circuit: &Circuit, tech: &Technology, to: (LayerIndex, Point)) -> Vec<Part> {
    let nets = &circuit.nets;
    let mut out = Vec::new();
    let labels = nets.net(path.start).map_or(&[][..], |n| &n.labels);
    let mut at = labels.iter().find_map(|l| nets.label_place(*l));
    let along = |from: Option<(LayerIndex, Point)>, to, out: &mut Vec<Part>| {
        let Some(from) = from else { return };
        for w in nets.way(from, to).windows(2) {
            let area = Rect::from_points(w[0], w[1]);
            // Wires never go through a channel, so this is above it.
            let channels = circuit.transistors.iter().map(|t| &t.channel);
            let mut boxes = channels.filter_map(|c| c.bbox());
            out.push(Part {
                from: w[0],
                to: w[1],
                over: boxes.any(|c| crosses(&area, &c)),
            });
        }
    };
    for s in &path.steps {
        let t = &circuit.transistors[s.transistor];
        let layer = tech.devices[t.device].diffusion;
        let (enter, leave) = match t.source == s.from {
            true => (t.source_at, t.drain_at),
            false => (t.drain_at, t.source_at),
        };
        along(at, (layer, enter), &mut out);
        out.push(Part {
            from: enter,
            to: leave,
            over: false,
        });
        at = Some((layer, leave));
    }
    along(at, to, &mut out);
    out
}

/// Whether a level or upright line goes through the inside of `r`.
pub fn crosses(line: &Rect, r: &Rect) -> bool {
    line.x0 < r.x1 && line.x1 > r.x0 && line.y0 < r.y1 && line.y1 > r.y0
}
