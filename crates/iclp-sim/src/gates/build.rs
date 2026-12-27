// SPDX-License-Identifier: GPL-2.0-or-later
//! Puts a circuit of gates and transistors together.

use super::group::{Bits, End, Group, Link, Node, Output};
use super::{Element, FLOATING, GateSim, Mask, ONE, Plan, Way, ZERO};
use crate::load::Loads;
use crate::simulator::cells::{Body, Cells, NORMAL};
use crate::simulator::{Time, time};
use crate::speed::LOAD;
use crate::{Pins, Simulator};
use iclp_extract::{Circuit, Netlist};
use iclp_tech::{Channel, Technology};
use std::collections::HashMap;

/// The most inputs of one element.
const MOST_INPUTS: usize = Mask::BITS as usize;
/// How much harder it is for an NMOS to pass a 1, or a PMOS a 0.
const WRONG_WAY: f64 = 2.0;

/// What a gate does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Function {
    /// 1 if all inputs are.
    And,
    /// 0 if all inputs are 1.
    Nand,
    /// 1 if any input is.
    Or,
    /// 0 if any input is 1.
    Nor,
    /// 1 if an odd number of inputs are.
    Xor,
    /// 0 if an odd number of inputs are 1.
    Xnor,
    /// The opposite of its input.
    Not,
    /// The same as its input.
    Buf,
    /// The same as its input, also if nothing drives it.
    Wire,
    /// The second input if the first is 1, or else the third. If nothing drives
    /// the one that is chosen, nothing comes out.
    Mux,
    /// The first input while the second is `on_when`, and nothing otherwise.
    Switched {
        /// What the second input has to be.
        on_when: bool,
        /// Whether the opposite of the first input comes out.
        inverts: bool,
    },
}

/// A transistor for a [`Network`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transistor {
    /// Whether it is an NMOS or a PMOS.
    pub channel: Channel,
    /// The wire that switches it.
    pub gate: usize,
    /// The wires that it joins.
    pub ends: [usize; 2],
    /// Its width divided by its length, which decides who wins in a memory cell.
    pub shape: f64,
    /// Its resistance while it is on.
    pub ohms: f64,
    /// How many seconds it takes to pass a 0 and a 1, besides what the
    /// resistance adds.
    pub delays: [f64; 2],
}

#[derive(Debug, Clone)]
struct Gate {
    function: Function,
    out: usize,
    inputs: Vec<usize>,
    delays: [f64; 3],
}

/// A circuit that is being put together, for a [`GateSim`]. Its wires are
/// numbers, starting at 0.
///
/// Transistors can be in the same circuit as gates. Where a gate and a transistor
/// drive the same wire, the gate wins.
#[derive(Debug, Clone, Default)]
pub struct Network {
    /// How many wires were asked for. More follow when the circuit is put
    /// together.
    nets: usize,
    supply: Vec<Option<bool>>,
    input: Vec<bool>,
    both: Vec<bool>,
    seen: Vec<bool>,
    farads: Vec<f64>,
    gates: Vec<Gate>,
    transistors: Vec<Transistor>,
}

/// An element, the ways to its output, and the wires that their masks are about.
type Made = (Element, Vec<Way>, Vec<usize>);

/// What a wire of the network is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    /// It gets its level from a gate or from outside, or it is a supply.
    Driven,
    /// Transistors decide, unless this other wire says something.
    Joined(Option<usize>),
}

impl Network {
    /// A circuit with this many wires and nothing else.
    pub fn new(nets: usize) -> Network {
        let mut out = Network {
            nets,
            ..Network::default()
        };
        (0..nets).for_each(|_| {
            out.hidden();
        });
        out
    }

    /// Adds one more wire, and returns its number.
    pub fn wire(&mut self) -> usize {
        self.nets += 1;
        self.hidden()
    }

    fn hidden(&mut self) -> usize {
        self.supply.push(None);
        self.input.push(false);
        self.both.push(false);
        self.seen.push(false);
        self.farads.push(0.0);
        self.supply.len() - 1
    }

    /// Makes a wire always 0 or always 1.
    pub fn supply(&mut self, net: usize, level: bool) {
        self.supply[net] = Some(level);
    }

    /// Makes a wire an input, so that [`GateSim::set`] can change it.
    pub fn input(&mut self, net: usize) {
        self.input[net] = true;
    }

    /// Whether a wire is an input.
    pub fn is_input(&self, net: usize) -> bool {
        self.input[net]
    }

    /// Makes a wire a pin that works both ways, such as the bit line of a memory.
    /// While it is let go, the circuit decides.
    pub fn both_ways(&mut self, net: usize) {
        self.both[net] = true;
    }

    /// Has the level of a wire worked out, even if it is inside a gate made of
    /// transistors and nothing needs it.
    pub fn watch(&mut self, net: usize) {
        self.seen[net] = true;
    }

    /// Says how many farads a wire has to be filled with, for transistors.
    pub fn load(&mut self, net: usize, farads: f64) {
        self.farads[net] = farads;
    }

    /// Adds a gate, with the number of inputs that its function has. The delays are
    /// how many seconds it takes to go to 1, to 0 and to nothing.
    pub fn gate(&mut self, function: Function, out: usize, inputs: &[usize], delays: [f64; 3]) {
        self.gates.push(Gate {
            function,
            out,
            inputs: inputs.to_vec(),
            delays,
        });
    }

    /// Adds a transistor.
    pub fn transistor(&mut self, transistor: Transistor) {
        self.transistors.push(transistor);
    }

    /// The circuit of a layout. The number of each wire is its place in
    /// [`Circuit::nets`]. With `delays`, each gate takes about as long as in
    /// [`Timed`](crate::Timed). The error says why it can't, in a sentence for the user.
    pub fn from_circuit(
        circuit: &Circuit,
        tech: &Technology,
        delays: bool,
    ) -> Result<Network, String> {
        let sim = Simulator::new(circuit, tech);
        let mut out = Network::new(circuit.nets.len());
        for (i, net) in circuit.nets.iter().enumerate() {
            for d in &tech.devices {
                if net.names.iter().any(|n| d.is_body(n)) {
                    let level = d.channel == Channel::P;
                    if out.supply[i].is_some_and(|s| s != level) {
                        let e = "The supplies are joined together, which is a short circuit.";
                        return Err(e.into());
                    }
                    out.supply(i, level);
                }
            }
            out.input[i] = sim.is_input(i);
            out.both[i] = sim.is_bit_line(i);
            out.seen[i] = !net.names.is_empty();
        }
        let pins = Pins::new(circuit, &sim);
        let outputs = pins.outputs.iter().flat_map(|p| p.nets.iter().copied());
        let outputs: Vec<usize> = outputs.collect();
        let loads = match delays {
            true => Some(Loads::new(circuit, tech, &outputs, LOAD)?),
            false => None,
        };
        if let Some(l) = &loads {
            out.farads.clone_from(&l.farads);
        }
        for (i, t) in circuit.transistors.iter().enumerate() {
            out.transistor(Transistor {
                channel: tech.devices[t.device].channel,
                gate: t.gate,
                ends: [t.source, t.drain],
                shape: t.width / t.length.max(1e-9),
                ohms: loads.as_ref().map_or(0.0, |l| l.ohms[i]),
                delays: [0.0; 2],
            });
        }
        Ok(out)
    }

    /// The circuit of a schematic or of a SPICE file, without delays. The number
    /// of each wire is its place in [`Netlist::nets`].
    pub fn from_netlist(netlist: &Netlist, tech: &Technology) -> Network {
        let mut out = Network::new(netlist.nets.len());
        for (i, name) in netlist.nets.iter().enumerate() {
            if let Some(d) = tech.devices.iter().find(|d| d.is_body(name)) {
                out.supply(i, d.channel == Channel::P);
            }
        }
        let supply: Vec<bool> = out.supply.iter().map(Option::is_some).collect();
        let joins = netlist.parts.iter();
        let joins = joins.map(|p| (tech.devices[p.device].channel, p.gate, p.ends));
        out.input = iclp_extract::inputs(&supply, &joins.collect::<Vec<_>>());
        netlist.pins.iter().for_each(|p| out.seen[*p] = true);
        out.add(netlist, tech, |net| net);
        // As for a layout.
        let bit_lines = out.cells().bit_lines;
        out.both = bit_lines;
        out
    }

    /// Adds the transistors of a netlist. `place` says which wire here each of
    /// its wires is.
    pub fn add(&mut self, netlist: &Netlist, tech: &Technology, place: impl Fn(usize) -> usize) {
        for p in &netlist.parts {
            // The usual size, where none is given.
            let [w, l] = [p.width, p.length].map(|s| s.filter(|s| *s > 0.0));
            self.transistor(Transistor {
                channel: tech.devices[p.device].channel,
                gate: place(p.gate),
                ends: p.ends.map(&place),
                shape: w.zip(l).map_or(1.0, |(w, l)| w / l),
                ohms: 0.0,
                delays: [0.0; 2],
            });
        }
    }

    /// The memory cells among the transistors.
    fn cells(&self) -> Cells {
        let mut ends_on = vec![Vec::new(); self.supply.len()];
        let mut bodies = Vec::new();
        for (i, t) in self.transistors.iter().enumerate() {
            ends_on[t.ends[0]].push(i);
            if t.ends[1] != t.ends[0] {
                ends_on[t.ends[1]].push(i);
            }
            bodies.push(Body {
                nmos: t.channel == Channel::N,
                gate: t.gate,
                ends: t.ends,
                shape: t.shape,
            });
        }
        Cells::new(&bodies, &self.supply, &ends_on)
    }

    /// Works out what drives what, and starts with every wire unknown and every
    /// pin let go.
    pub fn finish(mut self) -> GateSim {
        self.split_big_gates();
        let nets = self.supply.len();
        let mut joined = vec![false; nets];
        for net in self.transistors.iter().flat_map(|t| t.ends) {
            joined[net] = true;
        }
        let mut drivers: Vec<Vec<usize>> = vec![Vec::new(); nets];
        for (i, g) in self.gates.iter().enumerate() {
            drivers[g.out].push(i);
        }
        let mut elements = Vec::new();
        let mut source = vec![None; nets];
        let mut role = vec![Role::Driven; nets];
        let mut fixed = Vec::new();
        for net in 0..nets {
            if let Some(level) = self.supply[net] {
                fixed.push((net, if level { ONE } else { ZERO }));
                // Nothing is stronger than a supply.
                for g in std::mem::take(&mut drivers[net]) {
                    self.gates[g].out = self.hidden();
                }
                continue;
            }
            let from_outside = self.both[net] || self.input[net];
            let lets_go = |g: &usize| {
                let function = self.gates[*g].function;
                matches!(
                    function,
                    Function::Switched { .. } | Function::Mux | Function::Wire
                )
            };
            let mut from = Vec::new();
            match &drivers[net][..] {
                [] if self.input[net] && !self.both[net] => {
                    source[net] = Some(net);
                    continue;
                }
                [] if !joined[net] && !from_outside => {
                    fixed.push((net, FLOATING));
                    continue;
                }
                [] => {}
                // One gate alone: it is the only one that has a say.
                [g] if !from_outside && !(joined[net] && lets_go(g)) => continue,
                several => {
                    for g in several.iter().copied() {
                        let wire = self.hidden();
                        self.gates[g].out = wire;
                        from.push(wire);
                    }
                }
            }
            if from_outside {
                let wire = self.hidden();
                source[net] = Some(wire);
                from.push(wire);
            }
            // So many that they don't fit into one are put together in steps.
            while from.len() > MOST_INPUTS || (joined[net] && from.len() > 1) {
                let most = from.len().min(MOST_INPUTS);
                let some: Vec<usize> = from.drain(..most).collect();
                let wire = self.hidden();
                elements.push(together(wire, some));
                from.push(wire);
            }
            match joined[net] {
                true => role[net] = Role::Joined(from.pop()),
                false => elements.push(together(net, from)),
            }
        }
        for g in &self.gates {
            elements.push(gate(g));
        }
        let mut wanted = self.seen.clone();
        let gates = self.gates.iter().flat_map(|g| g.inputs.iter().copied());
        for net in gates.chain(self.transistors.iter().map(|t| t.gate)) {
            wanted[net] = true;
        }
        role.resize(self.supply.len(), Role::Driven);
        source.resize(self.supply.len(), None);
        let mut groups = Vec::new();
        for (group, places) in self.groups(&role, &mut wanted) {
            self.finish_group(group, &places, &wanted, &mut elements, &mut groups);
        }
        let known = (0..self.nets).map(|n| role[n] == Role::Driven || wanted[n]);
        let mut plan = Plan {
            known: known.collect(),
            nets: self.nets,
            elements: Vec::new(),
            ways: Vec::new(),
            groups,
            goes_to: vec![Vec::new(); self.supply.len()],
            in_groups: vec![Vec::new(); self.supply.len()],
            source,
            fixed,
        };
        for (element, ways, nets) in elements {
            plan.add(element, &ways, &nets);
        }
        for (i, g) in plan.groups.iter().enumerate() {
            for net in g.inputs() {
                plan.in_groups[net].push(plan.elements.len() + i);
            }
        }
        GateSim::new(plan)
    }

    /// Gates with very many inputs become several, of which only the last one
    /// takes time.
    fn split_big_gates(&mut self) {
        for i in 0..self.gates.len() {
            let (most, function) = match self.gates[i].function {
                Function::And | Function::Nand => (MOST_INPUTS, Function::And),
                Function::Or | Function::Nor => (MOST_INPUTS, Function::Or),
                Function::Xor | Function::Xnor => (5, Function::Xor),
                _ => continue,
            };
            while self.gates[i].inputs.len() > most {
                let some: Vec<usize> = self.gates[i].inputs.drain(..most).collect();
                let wire = self.hidden();
                self.gate(function, wire, &some, [0.0; 3]);
                self.gates[i].inputs.push(wire);
            }
        }
    }

    /// The resistance of each transistor for a 0 and for a 1, together with those
    /// beside it that are on at the same time: its other fingers, and the
    /// other half of a transmission gate.
    fn side_by_side(&self) -> Vec<[f64; 2]> {
        let mut beside: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
        let key = |t: &Transistor| [t.ends[0].min(t.ends[1]), t.ends[0].max(t.ends[1])];
        for (i, t) in self.transistors.iter().enumerate() {
            beside.entry(key(t)).or_default().push(i);
        }
        let of = |t: &Transistor| {
            [false, true].map(|level| {
                let all = beside[&key(t)].iter().map(|i| &self.transistors[*i]);
                let on = all.filter(|o| o.gate == t.gate || o.channel != t.channel);
                let conducts = on.map(|o| {
                    let wrong = (o.channel == Channel::N) == level;
                    1.0 / (o.ohms * if wrong { WRONG_WAY } else { 1.0 })
                });
                1.0 / conducts.sum::<f64>()
            })
        };
        self.transistors.iter().map(of).collect()
    }

    /// The wires that an inverter drives against nothing but weaker
    /// transistors, such as the one that writes into a column of memory. The inverter
    /// always wins, so the others don't count there.
    fn strong(&self, strengths: &[u8]) -> Vec<bool> {
        let mut by: Vec<[Option<usize>; 2]> = vec![[None; 2]; self.supply.len()];
        let mut others = vec![false; self.supply.len()];
        for (t, strength) in self.transistors.iter().zip(strengths) {
            for [here, there] in [t.ends, [t.ends[1], t.ends[0]]] {
                let level = t.channel == Channel::P;
                let slot = &mut by[here][usize::from(level)];
                if self.supply[there] == Some(level) && slot.is_none_or(|g| g == t.gate) {
                    *slot = Some(t.gate);
                    others[here] |= *strength < NORMAL;
                } else if *strength == NORMAL {
                    others[here] = true;
                }
            }
        }
        let inverted = |b: &[Option<usize>; 2]| b[0].is_some() && b[0] == b[1];
        let all = by.iter().zip(others);
        all.map(|(b, others)| inverted(b) && !others).collect()
    }

    /// The groups of wires that transistors could join, with the numbers of
    /// their wires.
    fn groups(&self, role: &[Role], wanted: &mut [bool]) -> Vec<(Group, Vec<usize>)> {
        let strengths = self.cells().strengths;
        let ohms = self.side_by_side();
        let mut strong = self.strong(&strengths);
        // If something else holds it too, all of them have a say.
        strong.resize(role.len(), false);
        for (s, r) in strong.iter_mut().zip(role) {
            *s &= *r == Role::Joined(None);
        }
        // The others need to know what it does.
        for (w, s) in wanted.iter_mut().zip(&strong) {
            *w |= s;
        }
        let mut links: Vec<Vec<(usize, usize)>> = vec![Vec::new(); role.len()];
        for (i, t) in self.transistors.iter().enumerate() {
            let on_when = t.channel == Channel::N;
            let off = self.supply[t.gate].is_some_and(|level| level != on_when);
            let [a, b] = t.ends;
            for (here, there) in [(a, b), (b, a)] {
                if !off && a != b && !(strong[here] && self.supply[there].is_none()) {
                    links[here].push((i, there));
                }
            }
        }
        let mut place: Vec<Option<usize>> = vec![None; role.len()];
        let mut out = Vec::new();
        for first in 0..role.len() {
            if role[first] == Role::Driven || place[first].is_some() {
                continue;
            }
            let mut nets = vec![first];
            place[first] = Some(0);
            let mut group = Group::default();
            while let Some(&net) = nets.get(group.nodes.len()) {
                let mut node = Node {
                    farads: self.farads[net],
                    held: match role[net] {
                        Role::Joined(held) => held,
                        Role::Driven => None,
                    },
                    links: Vec::new(),
                };
                for &(i, to) in &links[net] {
                    let t = &self.transistors[i];
                    let end = match role[to] {
                        Role::Joined(_) if strong[to] => End::Fixed(to),
                        Role::Driven => End::Fixed(to),
                        Role::Joined(_) => End::Inside(*place[to].get_or_insert_with(|| {
                            nets.push(to);
                            nets.len() - 1
                        })),
                    };
                    node.links.push(Link {
                        to: end,
                        gate: Some(t.gate).filter(|g| self.supply[*g].is_none()),
                        on_when: t.channel == Channel::N,
                        strength: strengths[i],
                        ohms: ohms[i],
                        delays: t.delays,
                    });
                }
                group.nodes.push(node);
            }
            out.push((group, nets));
        }
        out
    }

    /// Makes an element for each output of a group, or else keeps the group.
    fn finish_group(
        &self,
        mut group: Group,
        nets: &[usize],
        wanted: &[bool],
        elements: &mut Vec<Made>,
        groups: &mut Vec<Group>,
    ) {
        let outputs: Vec<usize> = (0..nets.len()).filter(|n| wanted[nets[*n]]).collect();
        let mut found = Vec::new();
        for &node in &outputs {
            let Some((ways, bits)) = group.ways(node, &self.supply) else {
                break;
            };
            let element = Element {
                out: nets[node],
                ways: 0..0,
                keeps: true,
                others: [0; 2],
            };
            found.push((element, ways, bits.nets));
        }
        if found.len() == outputs.len() {
            elements.extend(found);
            return;
        }
        let output = |node: usize| Output {
            net: nets[node],
            node,
            delays: [false, true].map(|level| group.quickest(node, level, &self.supply)),
        };
        group.outputs = outputs.into_iter().map(output).collect();
        groups.push(group);
    }
}

/// Wires that several gates or pins drive: those that aren't let go decide.
fn together(out: usize, from: Vec<usize>) -> Made {
    let ways = (0..from.len()).flat_map(|i| {
        [false, true].map(|level| Way {
            level,
            ones: if level { 1 << i } else { 0 },
            zeros: if level { 0 } else { 1 << i },
            from: 1 << i,
            free: 0,
            strength: NORMAL,
            delay: 0,
        })
    });
    let ways = ways.collect();
    let element = Element {
        out,
        ways: 0..0,
        keeps: false,
        others: [0; 2],
    };
    (element, ways, from)
}

fn gate(g: &Gate) -> Made {
    let [rise, fall, off] = g.delays.map(time);
    let mut bits = Bits::default();
    let mut masks = g.inputs.iter().filter_map(|i| bits.of(*i));
    let list: Vec<Mask> = masks.by_ref().collect();
    let all = list.iter().fold(0, |a, b| a | b);
    let mut ways: Vec<Way> = Vec::new();
    let mut passes = |level: bool, ones: Mask, zeros: Mask, from: Mask| {
        // It would need one wire to be both.
        if ones & zeros == 0 {
            ways.push(Way {
                level,
                ones,
                zeros,
                from,
                free: 0,
                strength: NORMAL,
                delay: if level { rise } else { fall },
            });
        }
    };
    let mut way = |level, ones, zeros| passes(level, ones, zeros, 0);
    let get = |i: usize| list.get(i).copied().unwrap_or(0);
    match g.function {
        Function::And | Function::Nand => {
            let inverts = g.function == Function::Nand;
            way(!inverts, all, 0);
            list.iter().for_each(|b| way(inverts, 0, *b));
        }
        Function::Or | Function::Nor => {
            let inverts = g.function == Function::Nor;
            way(inverts, 0, all);
            list.iter().for_each(|b| way(!inverts, *b, 0));
        }
        Function::Xor | Function::Xnor => {
            for n in 0u32..1 << list.len() {
                let of = |one: bool| {
                    let all = list.iter().enumerate();
                    let some = all.filter(|(i, _)| (n >> i & 1 == 1) == one);
                    some.fold(0, |a, b| a | b.1)
                };
                let odd = n.count_ones() % 2 == 1;
                way(odd == (g.function == Function::Xor), of(true), of(false));
            }
        }
        Function::Not | Function::Buf => {
            let inverts = g.function == Function::Not;
            way(!inverts, all, 0);
            way(inverts, 0, all);
        }
        Function::Wire => {
            passes(true, all, 0, all);
            passes(false, 0, all, all);
        }
        Function::Mux => {
            let [choose, a, b] = [0, 1, 2].map(get);
            passes(true, choose | a, 0, a);
            passes(false, choose, a, a);
            passes(true, b, choose, b);
            passes(false, 0, choose | b, b);
            // If both are the same, it doesn't matter which one it is.
            passes(true, a | b, 0, a | b);
            passes(false, 0, a | b, a | b);
        }
        Function::Switched { on_when, inverts } => {
            let [a, on] = [0, 1].map(get);
            let (one, zero) = if on_when { (on, 0) } else { (0, on) };
            way(!inverts, a | one, zero);
            way(inverts, one, a | zero);
        }
    }
    let element = Element {
        out: g.out,
        ways: 0..0,
        keeps: false,
        others: [rise.min(fall).min(off), off] as [Time; 2],
    };
    (element, ways, bits.nets)
}
