// SPDX-License-Identifier: GPL-2.0-or-later
//! The same switches, but each wire takes a while to follow them.

use super::{Level, Simulator, Switch};
use crate::Pins;
use crate::load::Loads;
use crate::speed::LOAD;
use iclp_extract::Circuit;
use iclp_tech::Technology;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;

/// How much longer it takes than a resistor would.
const SUDDEN: f64 = 1.05;
/// How much of the delay before it a slow input adds.
const SLOPE: f64 = 0.25;
/// How much harder it is for an NMOS to pass a 1, or a PMOS a 0.
const WRONG_WAY: f64 = 2.0;

/// Femtoseconds, in which this keeps time.
pub(crate) type Time = u64;

/// Seconds as [`Time`].
pub(crate) fn time(seconds: f64) -> Time {
    (seconds.max(0.0) * 1e15).round() as Time
}

/// One change of a wire.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Change {
    pub net: usize,
    pub at: Time,
    /// The change in the log that led to this one, or none if it was made from
    /// outside.
    pub cause: Option<usize>,
    /// How long after the cause.
    took: f64,
}

/// A wire, the resistance on the way to it, and the wire before it with the
/// resistance from there.
type Reached = (usize, f64, Option<(usize, f64)>);

/// A simulation in which signals need time.
///
/// A transistor that is on is a resistor, whose size comes from the model that the
/// technology has for SPICE. A wire is a capacitor. With those, a change comes
/// after Elmore's delay, and later if what caused it was slow itself. If the cause
/// goes away again before that, the wire turns back.
///
/// That is mostly within a quarter of what ngspice says. A wire's own resistance
/// is left out, so long and thin wires are slower than this says.
#[derive(Debug, Clone)]
pub struct Timed {
    pub(crate) sim: Simulator,
    loads: Arc<Loads>,
    pub(crate) now: Time,
    /// When, a number to tell them apart, and the wire.
    queue: BinaryHeap<Reverse<(Time, u64, usize)>>,
    /// The change that each wire is on its way to.
    coming: Vec<Option<(u64, Level, Change)>>,
    /// Every change so far.
    log: Vec<Change>,
    /// The last one of each wire, by its place in the log.
    last: Vec<Option<usize>>,
    count: u64,
    marks: Vec<u8>,
    next: Vec<Level>,
}

impl Timed {
    /// Goes on from a simulation that has settled. Each output has to fill
    /// another gate, besides what is drawn. The error says why it can't, in a
    /// sentence for the user.
    pub fn new(sim: &Simulator, circuit: &Circuit, tech: &Technology) -> Result<Timed, String> {
        Timed::for_pins(sim, circuit, tech, &Pins::new(circuit, sim))
    }

    /// Lets some time go by, in seconds. Returns false if the wires never stopped
    /// changing.
    pub fn pass(&mut self, seconds: f64) -> bool {
        self.run(self.now.saturating_add(time(seconds)))
    }

    /// Waits until nothing changes any more. Returns false if that never happens.
    pub fn settle(&mut self) -> bool {
        self.run(Time::MAX)
    }

    /// The circuit as it is at this moment.
    pub fn now(&self) -> &Simulator {
        &self.sim
    }

    pub(crate) fn for_pins(
        sim: &Simulator,
        circuit: &Circuit,
        tech: &Technology,
        pins: &Pins,
    ) -> Result<Timed, String> {
        let nets = circuit.nets.len();
        let outputs = pins.outputs.iter().flat_map(|p| p.nets.iter().copied());
        let outputs: Vec<usize> = outputs.collect();
        Ok(Timed {
            sim: sim.clone(),
            loads: Arc::new(Loads::new(circuit, tech, &outputs, LOAD)?),
            now: 0,
            queue: BinaryHeap::new(),
            coming: vec![None; nets],
            log: Vec::new(),
            last: vec![None; nets],
            count: 0,
            marks: vec![0; nets],
            next: sim.levels.clone(),
        })
    }

    /// Goes back to time 0, from a state that has settled.
    pub(crate) fn restart(&mut self, from: &Simulator) {
        self.sim.levels.clone_from(&from.levels);
        self.sim.drives.clone_from(&from.drives);
        self.now = 0;
        self.queue.clear();
        self.coming.fill(None);
        self.log.clear();
        self.last.fill(None);
    }

    /// Changes a wire from outside, at once.
    pub fn set(&mut self, net: usize, level: bool) {
        self.sim.set(net, Some(level));
        let level = if level { Level::One } else { Level::Zero };
        if self.sim.supply[net] || self.sim.levels[net] == level {
            return;
        }
        let change = Change {
            net,
            at: self.now,
            cause: None,
            took: 0.0,
        };
        self.change(net, level, change);
        // What it is joined to follows it, not only what it switches.
        let groups = self.sim.groups.clone();
        if let Some(g) = groups.all.iter().position(|g| g.nets.contains(&net)) {
            self.follow(g, self.log.len() - 1);
        }
    }

    /// The last change of a wire.
    pub(crate) fn last(&self, net: usize) -> Option<Change> {
        self.last[net].map(|i| self.log[i])
    }

    /// The changes that led to one, from there back to where it began.
    pub(crate) fn led_to(&self, change: Change) -> impl Iterator<Item = Change> {
        std::iter::successors(Some(change), |c| c.cause.map(|i| self.log[i]))
    }

    /// Runs up to and including this time. Returns false if it gave up, because
    /// the wires never stopped changing.
    pub(crate) fn run(&mut self, until: Time) -> bool {
        let mut left = 100 * self.coming.len() + 10_000;
        while let Some(Reverse((at, number, net))) = self.queue.peek().copied() {
            if at > until {
                break;
            }
            self.queue.pop();
            let Some((_, level, change)) = self.coming[net].filter(|c| c.0 == number) else {
                continue;
            };
            if left == 0 {
                return false;
            }
            left -= 1;
            self.now = at;
            self.coming[net] = None;
            self.change(net, level, change);
        }
        if until != Time::MAX {
            self.now = until;
        }
        true
    }

    fn change(&mut self, net: usize, level: Level, change: Change) {
        self.sim.levels[net] = level;
        self.last[net] = Some(self.log.len());
        self.log.push(change);
        let cause = self.log.len() - 1;
        let groups = self.sim.groups.clone();
        for &g in &groups.switched_by[net] {
            self.follow(g, cause);
        }
    }

    /// Works out where the wires of a group go now, after this change in the log.
    fn follow(&mut self, g: usize, cause: usize) {
        let groups = self.sim.groups.clone();
        let group = &groups.all[g];
        self.sim
            .group_levels(group, &mut self.marks, &mut self.next, true);
        let mut wanted = [false; 2];
        for &net in &group.nets {
            let want = self.next[net];
            if want == self.sim.levels[net] {
                // It hadn't got halfway yet, and now it turns back.
                self.coming[net] = None;
            } else if self.coming[net].is_none_or(|c| c.1 != want) {
                self.coming[net] = None;
                wanted[usize::from(want == Level::One)] = true;
            }
        }
        for level in [false, true] {
            if wanted[usize::from(level)] {
                self.schedule(&group.nets, level, cause);
            }
        }
    }

    /// Finds out when the wires that are to change to this level get there. This
    /// is Elmore's delay, along the way with the least resistance.
    fn schedule(&mut self, nets: &[usize], level: bool, cause: usize) {
        let sim = &self.sim;
        let to = if level { Level::One } else { Level::Zero };
        // Resistance from the supply, the wire before it, and the step between.
        let mut reached: Vec<Reached> = Vec::new();
        let mut open: Vec<Reached> = Vec::new();
        let holds = |net: usize| {
            let drive = sim.drives[net].as_ref();
            drive.is_some_and(|d| if level { d.one } else { d.zero })
        };
        let links = |net: usize| {
            let mut all: Vec<(usize, f64)> = Vec::new();
            for &t in &sim.ends_on[net] {
                if sim.switch(t) != Switch::On {
                    continue;
                }
                let next = sim.other_end(t, net);
                let wrong = sim.fets[t].on_when == level;
                let ohms = self.loads.ohms[t] * if wrong { WRONG_WAY } else { 1.0 };
                match all.iter_mut().find(|a| a.0 == next) {
                    Some(a) => a.1 += 1.0 / ohms,
                    None => all.push((next, 1.0 / ohms)),
                }
            }
            all
        };
        for &net in nets {
            if holds(net) {
                open.push((net, 0.0, None));
                continue;
            }
            for (from, conducts) in links(net) {
                if sim.supply[from] && holds(from) {
                    open.push((net, 1.0 / conducts, Some((from, 1.0 / conducts))));
                }
            }
        }
        while let Some(least) = (0..open.len()).min_by(|a, b| open[*a].1.total_cmp(&open[*b].1)) {
            let (net, ohms, before) = open.swap_remove(least);
            if reached.iter().any(|r| r.0 == net) {
                continue;
            }
            reached.push((net, ohms, before));
            for (next, conducts) in links(net) {
                if sim.drives[next].is_none() && !reached.iter().any(|r| r.0 == next) {
                    let step = 1.0 / conducts;
                    open.push((next, ohms + step, Some((net, step))));
                }
            }
        }
        // What is behind each wire, from the far ends back.
        let place = |net: usize| reached.iter().position(|r| r.0 == net);
        let mut behind: Vec<f64> = reached
            .iter()
            .map(|(net, ..)| match sim.levels[*net] == to {
                true => 0.0,
                false => self.loads.farads[*net],
            })
            .collect();
        for i in (0..reached.len()).rev() {
            if let Some(j) = reached[i].2.and_then(|(from, _)| place(from)) {
                behind[j] += behind[i];
            }
        }
        let slope = SLOPE * self.log[cause].took;
        let mut took = vec![0.0; reached.len()];
        for i in 0..reached.len() {
            let (net, _, before) = reached[i];
            if let Some((from, step)) = before {
                let start = place(from).map_or(0.0, |j| took[j]);
                took[i] = start + std::f64::consts::LN_2 * SUDDEN * step * behind[i];
            }
            if self.coming[net].is_none() && self.next[net] == to && self.sim.levels[net] != to {
                self.count += 1;
                let change = Change {
                    net,
                    at: self.now + time(took[i] + slope).max(1),
                    cause: Some(cause),
                    took: took[i] + slope,
                };
                self.coming[net] = Some((self.count, to, change));
                self.queue.push(Reverse((change.at, self.count, net)));
            }
        }
    }
}

impl Simulator {
    /// The wires that only follow these ones, such as a clock and its opposite.
    pub(crate) fn follows(&self, nets: &[usize]) -> Vec<bool> {
        let mut out = vec![false; self.levels.len()];
        nets.iter().for_each(|n| out[*n] = true);
        loop {
            let mut more = false;
            for group in &self.groups.all {
                let gates = || {
                    let all = group.fets.iter().map(|t| self.fets[*t].gate);
                    all.filter(|g| !self.supply[*g])
                };
                if !out[group.nets[0]] && gates().next().is_some() && gates().all(|g| out[g]) {
                    group.nets.iter().for_each(|n| out[*n] = true);
                    more = true;
                }
            }
            if !more {
                return out;
            }
        }
    }

    /// What the `marked` wires could be joined to, and what decides that. With a
    /// `clock`, only for those that a wire marked there has a say in.
    pub(crate) fn beside(&self, marked: &[bool], clock: Option<&[bool]>) -> Vec<usize> {
        let mut out = Vec::new();
        for g in &self.groups.all {
            let gates: Vec<usize> = g.fets.iter().map(|t| self.fets[*t].gate).collect();
            let clocked = clock.is_none_or(|c| gates.iter().any(|n| c[*n]));
            if clocked && g.nets.iter().any(|n| marked[*n]) {
                out.extend(g.nets.iter().chain(&gates));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spice::{Bench, Drive, Kind, Ngspice, changes};
    use std::time::Duration;

    /// Changes one input after the other, and compares when each output follows
    /// with ngspice.
    #[test]
    #[ignore = "needs ngspice"]
    fn delays_are_close_to_those_of_ngspice() {
        const STEPS: usize = 40;
        let ngspice = Ngspice::find(None).expect("ngspice is installed");
        for name in [
            "inverter",
            "nand2",
            "nor2",
            "xor2",
            "full_adder",
            "adder2",
            "sky130_inverter",
        ] {
            let path = format!("{}/../../examples/{name}.iclp", env!("CARGO_MANIFEST_DIR"));
            let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
            let tech = iclp_tech::bundled(lib.technology().unwrap()).unwrap();
            let circuit = iclp_extract::circuit(&lib, lib.top_cells()[0], &tech);
            let mut sim = Simulator::new(&circuit, &tech);
            let pins = Pins::new(&circuit, &sim);
            let outputs: Vec<usize> = pins.outputs.iter().map(|p| p.nets[0]).collect();
            let mut state = 0x2545_F491_4F6C_DD1D_u64;
            let mut levels = vec![vec![false]; pins.inputs.len()];
            for _ in 1..STEPS {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let flip = (state >> 20) as usize % levels.len();
                for (i, l) in levels.iter_mut().enumerate() {
                    l.push(l[l.len() - 1] != (i == flip));
                }
            }
            let drives = pins.inputs.iter().zip(levels).map(|(p, levels)| Drive {
                lets_go: Vec::new(),
                name: p.name.clone(),
                nets: p.nets.clone(),
                levels,
            });
            let bench = Bench {
                drives: drives.collect(),
                outputs: outputs.clone(),
                load: LOAD,
                kind: Kind::Steps(2e-9),
            };
            let deck = bench.deck(&circuit, &tech).unwrap();
            let curves = ngspice
                .run(&deck, Duration::from_secs(60), &|| false)
                .unwrap();
            let real = changes(&curves, &bench, &outputs, tech.supply.unwrap());
            let mut timed = Timed::new(&sim, &circuit, &tech).unwrap();
            let mut ratios = Vec::new();
            for step in 0..STEPS {
                timed.restart(&sim);
                for d in &bench.drives {
                    for net in &d.nets {
                        timed.set(*net, d.levels[step]);
                        sim.set(*net, Some(d.levels[step]));
                    }
                }
                assert!(timed.settle());
                sim.settle();
                for (a, b) in timed.now().levels.iter().zip(&sim.levels) {
                    assert!(b.bit().is_none() || a == b, "{name}, step {step}");
                }
                for net in outputs.iter().filter(|_| step > 0) {
                    let here = real.iter().filter(|c| c.net == *net && c.step == step);
                    let real = here.map(|c| c.delay()).fold(0.0, f64::max);
                    if let (true, Some(c)) = (real > 0.0, timed.last(*net)) {
                        ratios.push(c.at as f64 * 1e-15 / real);
                    }
                }
            }
            ratios.sort_by(f64::total_cmp);
            let middle = ratios[ratios.len() / 2];
            assert!((0.75..1.3).contains(&middle), "{name}: {ratios:.2?}");
            assert!(
                ratios[0] > 0.65 && ratios[ratios.len() - 1] < 1.45,
                "{name}: {ratios:.2?}"
            );
        }
    }
}
