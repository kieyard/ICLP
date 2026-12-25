// SPDX-License-Identifier: GPL-2.0-or-later
use crate::nets::{Nets, nets};
use iclp_db::{CellId, Library};
use iclp_geom::{Coord, Point, Rect, Region};
use iclp_tech::{Device, LayerIndex, Technology};
use std::collections::BTreeMap;

/// One transistor.
#[derive(Debug, Clone, PartialEq)]
pub struct Transistor {
    /// What it is called: M and this number. Each has its own.
    pub number: usize,
    /// What kind it is: a place in [`Technology::devices`].
    pub device: usize,
    /// Its channel: where the gate covers the diffusion.
    pub channel: Region,
    /// The net that switches it on and off.
    pub gate: usize,
    /// The net on one side of the channel. If one side is on the device's
    /// supply, this is that side; otherwise the two are interchangeable.
    pub source: usize,
    /// The net on the other side.
    pub drain: usize,
    /// The middle of the edge between the channel and the source.
    pub source_at: Point,
    /// The middle of the edge between the channel and the drain.
    pub drain_at: Point,
    /// How wide the channel is, in database units: the side along the gate,
    /// which more current flows across the longer it is.
    pub width: f64,
    /// How long the channel is, in database units: the distance from source to
    /// drain.
    pub length: f64,
}

/// A gate that doesn't make a working transistor.
#[derive(Debug, Clone, PartialEq)]
pub struct BadGate {
    /// What kind it would have been: a place in [`Technology::devices`].
    pub device: usize,
    /// Where the gate covers the diffusion.
    pub channel: Region,
    /// How many pieces of diffusion there are beside it. A transistor has two.
    pub sides: usize,
    /// All of it is in the layer that makes it this kind of transistor.
    pub doped: bool,
}

impl BadGate {
    /// What is wrong, in a sentence.
    pub fn explain(&self) -> &'static str {
        match self.sides {
            _ if !self.doped => {
                "The layers that say what kind of transistor this is don't cover all of the gate. \
                 Extend the implant layer past it, and the well too if it needs one."
            }
            0 => {
                "The gate covers all of this diffusion, so there is no source or drain. Extend \
                 the diffusion past both sides of the gate."
            }
            1 => {
                "The gate doesn't split this diffusion in two, so it can't be switched off: \
                 current goes round the gate. Extend the gate past the diffusion, and make sure \
                 there is diffusion on both sides of it."
            }
            _ => {
                "This gate splits the diffusion into more than two pieces, so it isn't one \
                 transistor. Use a separate straight gate for each transistor."
            }
        }
    }
}

/// The circuit in a cell and everything placed in it.
#[derive(Debug, Clone, Default)]
pub struct Circuit {
    /// The wires.
    pub nets: Nets,
    /// The transistors that they join.
    pub transistors: Vec<Transistor>,
    /// Gates that don't make a transistor.
    pub bad_gates: Vec<BadGate>,
}

/// Works out the circuit of `cell`, with everything placed in it.
pub fn circuit(lib: &Library, cell: CellId, tech: &Technology) -> Circuit {
    let nets = nets(lib, cell, tech);
    let mut out = Circuit {
        nets,
        ..Circuit::default()
    };
    let drawn = |l: LayerIndex| match lib.find_layer(&tech.layers[l.0].name) {
        Some(id) => lib.region(cell, id).ok(),
        None => Some(Region::new()),
    };
    let named = |name: &str| tech.layer(name).and_then(&drawn);
    let mut done = Vec::new();
    for d in &tech.devices {
        // Several kinds can have the same two layers.
        if done.contains(&(d.gate, d.diffusion)) {
            continue;
        }
        done.push((d.gate, d.diffusion));
        // Layers with diagonal edges are listed in `nets.unchecked`.
        let (Some(gate), Some(diffusion)) = (drawn(d.gate), drawn(d.diffusion)) else {
            continue;
        };
        let alike = |o: &&(usize, &Device)| (o.1.gate, o.1.diffusion) == (d.gate, d.diffusion);
        let all: Vec<(usize, &Device)> = tech.devices.iter().enumerate().collect();
        let mut kinds = Vec::new();
        for (i, kind) in all.iter().filter(alike) {
            let inside = kind.inside.map(|l| tech.region(l, &named));
            // One that needs such a layer can't be told apart without it.
            kinds.push((*i, *kind, inside.map(Option::unwrap_or_default)));
        }
        for channel in gate.intersection(&diffusion).components() {
            let is_in = |r: &Option<Region>| match r {
                Some(r) => covers(r, &channel),
                None => true,
            };
            match kinds.iter().find(|(_, _, inside)| is_in(inside)) {
                Some((i, kind, _)) => out.add_channel(*i, kind, channel),
                None => out.bad_gates.push(BadGate {
                    device: kinds[0].0,
                    channel,
                    sides: 2,
                    doped: false,
                }),
            }
        }
    }
    out
}

/// The kinds of transistor that a circuit has and, for a channel that it has
/// none of, the first kind with that channel.
pub(crate) fn worth_showing(tech: &Technology, used: &dyn Fn(usize) -> bool) -> Vec<usize> {
    let like = |i: usize| {
        let all = tech.devices.iter().enumerate();
        all.filter(move |(_, d)| d.channel == tech.devices[i].channel)
    };
    let first = |i: usize| like(i).next().is_some_and(|(j, _)| i == j);
    (0..tech.devices.len())
        .filter(|i| used(*i) || first(*i) && !like(*i).any(|(j, _)| used(j)))
        .collect()
}

/// Whether all of `part` is in `whole`.
fn covers(whole: &Region, part: &Region) -> bool {
    part.difference(whole).is_empty()
}

/// The diffusion on one side of a channel.
#[derive(Clone, Copy)]
struct Side {
    net: usize,
    /// How long an edge they share.
    edge: Coord,
    /// The longest straight part of that edge.
    door: Rect,
}

impl Side {
    fn middle(&self) -> Point {
        let r = self.door;
        Point::new((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2)
    }
}

impl Circuit {
    fn add_channel(&mut self, device: usize, d: &Device, channel: Region) {
        // The pieces of diffusion along the edge of the channel, and how much
        // of the edge each has.
        let mut sides: BTreeMap<usize, Side> = BTreeMap::new();
        for r in channel.rects() {
            for (shape, net, door) in self.nets.beside(d.diffusion, r) {
                let side = sides.entry(shape).or_insert(Side { net, edge: 0, door });
                // One of the two is 0.
                let length = |r: Rect| r.width() + r.height();
                side.edge += length(door);
                if length(door) > length(side.door) {
                    side.door = door;
                }
            }
        }
        let sides: Vec<Side> = sides.into_values().collect();
        let gate = channel
            .rects()
            .next()
            .and_then(|r| self.nets.at_on(d.gate, Point::new(r.x0, r.y0)));
        let (&[a, b], Some(gate)) = (&sides[..], gate) else {
            self.bad_gates.push(BadGate {
                device,
                channel,
                sides: sides.len(),
                doped: true,
            });
            return;
        };
        let on_supply = |net: usize| {
            let names = self.nets.net(net).map_or(&[][..], |n| &n.names);
            names.iter().any(|n| d.is_body(n))
        };
        let (source, drain) = if on_supply(b.net) && !on_supply(a.net) {
            (b, a)
        } else {
            (a, b)
        };
        // The two sides can differ in width, so take the average.
        let width = (a.edge + b.edge) as f64 / 2.0;
        self.transistors.push(Transistor {
            number: self.transistors.len() + 1,
            device,
            gate,
            source: source.net,
            drain: drain.net,
            source_at: source.middle(),
            drain_at: drain.middle(),
            width,
            length: channel.area() as f64 / width,
            channel,
        });
    }

    /// The transistors and their places in the list, by number.
    pub fn in_order(&self) -> Vec<(usize, &Transistor)> {
        let mut all: Vec<_> = self.transistors.iter().enumerate().collect();
        all.sort_by_key(|(_, t)| t.number);
        all
    }

    /// Gives transistors the numbers that they should have: `wanted` has places
    /// in the list and numbers. The rest get numbers after `last`, which has to
    /// be at least the highest of those.
    pub fn renumber(&mut self, wanted: &[(usize, usize)], last: usize) {
        let mut next = last;
        let wanted: BTreeMap<usize, usize> = wanted.iter().copied().collect();
        for (i, t) in self.transistors.iter_mut().enumerate() {
            t.number = wanted.get(&i).copied().unwrap_or_else(|| {
                next += 1;
                next
            });
        }
    }

    /// How many transistors there are of each kind, in the technology's order.
    /// If there are none with a kind of channel, only the first kind is listed.
    pub fn counts(&self, tech: &Technology) -> Vec<(String, usize)> {
        let count = |i| self.transistors.iter().filter(|t| t.device == i).count();
        let shown = worth_showing(tech, &|i| count(i) > 0);
        let named = |i: usize| (tech.devices[i].name.clone(), count(i));
        shown.into_iter().map(named).collect()
    }
}
