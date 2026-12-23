// SPDX-License-Identifier: GPL-2.0-or-later
use crate::nets::{Nets, nets};
use iclp_db::{CellId, Library};
use iclp_geom::{Coord, Point, Rect, Region};
use iclp_tech::{Device, LayerIndex, Technology};
use std::collections::BTreeMap;

/// One transistor.
#[derive(Debug, Clone, PartialEq)]
pub struct Transistor {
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
}

impl BadGate {
    /// What is wrong, in a sentence.
    pub fn explain(&self) -> &'static str {
        match self.sides {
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
    for (i, d) in tech.devices.iter().enumerate() {
        // Layers with diagonal edges are listed in `nets.unchecked`.
        let (Some(gate), Some(diffusion)) = (drawn(d.gate), drawn(d.diffusion)) else {
            continue;
        };
        for channel in gate.intersection(&diffusion).components() {
            out.add_channel(i, d, channel);
        }
    }
    out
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
            });
            return;
        };
        let on_supply = |net: usize| {
            let names = self.nets.net(net).map_or(&[][..], |n| &n.names);
            names.iter().any(|n| n.eq_ignore_ascii_case(&d.body))
        };
        let (source, drain) = if on_supply(b.net) && !on_supply(a.net) {
            (b, a)
        } else {
            (a, b)
        };
        // The two sides can differ in width, so take the average.
        let width = (a.edge + b.edge) as f64 / 2.0;
        self.transistors.push(Transistor {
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

    /// How many transistors there are of each kind, in the technology's order.
    pub fn counts(&self, tech: &Technology) -> Vec<(String, usize)> {
        let count = |i| self.transistors.iter().filter(|t| t.device == i).count();
        let devices = tech.devices.iter().enumerate();
        devices.map(|(i, d)| (d.name.clone(), count(i))).collect()
    }
}
