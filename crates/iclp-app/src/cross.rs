// SPDX-License-Identifier: GPL-2.0-or-later
//! Finds what is picked in the layout in the schematic, and the other way
//! round, when both are on show.

use crate::checker::Key;
use crate::nets::Highlight;
use iclp_db::Library;
use iclp_extract::{Circuit, Pairs, Wanted};
use iclp_geom::{Rect, Region};
use iclp_schematic::Drawn;
use iclp_sim::Level;
use iclp_tech::Technology;
use std::collections::{BTreeMap, BTreeSet};

/// What to light up in the schematic.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lit {
    /// Wires, by their place in [`iclp_schematic::Wiring::nets`].
    pub nets: BTreeSet<usize>,
    /// Symbols, by their place in the list.
    pub parts: BTreeSet<usize>,
    /// The levels of the wires in a simulation of the layout.
    pub levels: BTreeMap<usize, Level>,
    /// The wires that have just changed.
    pub active: BTreeSet<usize>,
    /// The others step back.
    pub fade: bool,
}

/// Something picked in the schematic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    /// A line, or a symbol that names one: the wires that it stands for.
    Nets(Vec<usize>),
    /// A transistor or a cell.
    Part(usize),
}

/// What belongs together in the two drawings of a cell.
#[derive(Default)]
pub struct Cross {
    found: Option<(Key, Option<(Drawn, Pairs)>)>,
}

impl Cross {
    /// Keeps up with both drawings.
    pub fn refresh(&mut self, now: Key, lib: &Library, circuit: &Circuit, tech: &Technology) {
        if self.found.as_ref().is_some_and(|f| f.0 == now) {
            return;
        }
        let drawn = iclp_schematic::circuit(lib, now.cell, tech).ok();
        let both = drawn.map(|d| {
            let pairs = iclp_extract::compare(circuit, &d.netlist, tech).pairs;
            (d, pairs)
        });
        self.found = Some((now, both));
    }

    fn known(&self) -> Option<&(Drawn, Pairs)> {
        self.found.as_ref()?.1.as_ref()
    }

    /// Which wire of the schematic's circuit each wire of the layout is.
    pub fn wires(&self) -> Option<&[(usize, usize)]> {
        self.known().map(|(_, pairs)| &pairs.nets[..])
    }

    /// The levels of the wires in the schematic, from those in the layout.
    pub fn levels(&self, level: impl Fn(usize) -> Level) -> BTreeMap<usize, Level> {
        let Some((drawn, pairs)) = self.known() else {
            return BTreeMap::new();
        };
        let here = pairs.nets.iter().filter(|p| p.1 < drawn.wires);
        here.map(|(mine, theirs)| (*theirs, level(*mine))).collect()
    }

    /// The wires and symbols for some of the netlist.
    pub fn wanted(&self, w: &Wanted) -> Lit {
        let mut out = Lit::default();
        let Some((drawn, _)) = self.known() else {
            return out;
        };
        for n in &w.nets {
            if *n < drawn.wires {
                out.nets.insert(*n);
                continue;
            }
            // It is inside a cell, which is all there is to see of it here.
            let on = |i: &usize| {
                let p = &drawn.netlist.parts[*i];
                p.gate == *n || p.ends.contains(n)
            };
            let on = (0..drawn.parts.len()).filter(on);
            out.parts.extend(on.map(|i| drawn.parts[i]));
        }
        out.parts.extend(w.parts.iter().map(|p| drawn.parts[*p]));
        out
    }

    /// What a wire and some transistors of the layout are in the schematic.
    pub fn in_schematic(&self, net: Option<usize>, transistors: &[usize]) -> Lit {
        let Some((_, pairs)) = self.known() else {
            return Lit::default();
        };
        let nets = pairs.nets.iter().filter(|n| Some(n.0) == net);
        let both = pairs.transistors.iter();
        let parts = both.filter(|(mine, _)| mine.iter().any(|t| transistors.contains(t)));
        let wanted = Wanted {
            nets: nets.map(|n| n.1).collect(),
            parts: parts.flat_map(|p| p.1.clone()).collect(),
        };
        self.wanted(&wanted)
    }

    /// What something in the schematic is in the layout, to light it up.
    pub fn in_layout(
        &self,
        picked: Picked,
        title: String,
        circuit: &Circuit,
        tech: &Technology,
    ) -> Option<Highlight> {
        let (drawn, pairs) = self.known()?;
        let mut layers: BTreeMap<_, Vec<Rect>> = BTreeMap::new();
        match picked {
            Picked::Nets(n) => {
                for (mine, _) in pairs.nets.iter().filter(|p| n.contains(&p.1)) {
                    for (l, region) in circuit.nets.regions(*mine) {
                        layers.entry(l).or_default().extend(region.rects());
                    }
                }
            }
            Picked::Part(i) => {
                let is = |p: &usize| drawn.parts.get(*p) == Some(&i);
                let pairs = pairs.transistors.iter();
                let mine = pairs.filter(|(_, theirs)| theirs.iter().any(is));
                for t in mine.flat_map(|p| &p.0) {
                    let t = circuit.transistors.get(*t)?;
                    let gate = tech.devices[t.device].gate;
                    layers.entry(gate).or_default().extend(t.channel.rects());
                }
            }
        }
        if layers.is_empty() {
            return None;
        }
        let layers = layers
            .into_iter()
            .map(|(l, rects)| (tech.layer_name(l).to_owned(), Region::from_rects(rects)));
        Some(Highlight {
            title,
            layers: layers.collect(),
            route: Vec::new(),
        })
    }
}
