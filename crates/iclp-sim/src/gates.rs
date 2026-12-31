// SPDX-License-Identifier: GPL-2.0-or-later
//! Simulates whole gates, each of which takes its time.
//!
//! [`Simulator`](crate::Simulator) looks at every transistor again and again.
//! Here, what a gate does is worked out once, when the circuit is put together: the
//! ways from its output to a supply, and which inputs open each of them. After
//! that, only the gates behind a wire that changes have anything to do.

mod build;
mod group;
#[cfg(test)]
mod tests;

pub use build::{Function, Network, Transistor};

use crate::Level;
use crate::simulator::{Time, time};
use group::{Group, HELD};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::ops::Range;
use std::sync::Arc;

/// How much of the delay before it a slow input adds.
const SLOPE: Time = 4;
/// How often wires can change without any time going by.
const MOST_AT_ONCE: usize = 10_000;

/// A bit for each input of a gate.
type Mask = u128;

/// The level of a wire, as two bits: whether it could be 1, and whether it could
/// be 0.
type Code = u8;
const FLOATING: Code = 0b00;
const ZERO: Code = 0b01;
const ONE: Code = 0b10;
const UNKNOWN: Code = 0b11;

fn code(level: Option<bool>) -> Code {
    match level {
        Some(false) => ZERO,
        Some(true) => ONE,
        None => FLOATING,
    }
}

/// A way for a level to get to the output of a gate. The masks have a bit for each
/// of the gate's inputs.
#[derive(Debug, Clone, PartialEq)]
struct Way {
    /// The level that comes this way.
    level: bool,
    /// The inputs that have to be 1.
    ones: Mask,
    /// The inputs that have to be 0.
    zeros: Mask,
    /// The input that the level comes from, if it isn't always there. It is in
    /// `ones` or `zeros`, too.
    from: Mask,
    /// Inputs that have to be let go, as they would win.
    free: Mask,
    /// How hard it pulls.
    strength: u8,
    delay: Time,
}

/// How hard a wire is pulled to 0 and to 1: for certain, and perhaps.
#[derive(Debug, Clone, Copy, Default)]
struct Pulls {
    sure: [u8; 2],
    perhaps: [u8; 2],
}

impl Pulls {
    fn code(&self) -> Code {
        if self.sure[1] > self.perhaps[0] {
            ONE
        } else if self.sure[0] > self.perhaps[1] {
            ZERO
        } else if self.perhaps == [0, 0] {
            FLOATING
        } else {
            UNKNOWN
        }
    }
}

/// One output, and what decides it.
#[derive(Debug, Clone)]
struct Element {
    out: usize,
    /// The ways to it, in [`Plan::ways`].
    ways: Range<usize>,
    /// Whether it is made of transistors. Then its output keeps its level
    /// while it is let go or pulled both ways for a moment.
    keeps: bool,
    /// How long it takes to become unknown, and to be let go.
    others: [Time; 2],
}

/// What a way needs a wire to be.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Need {
    /// This level.
    Is(Code),
    /// This level, which comes from there. If it is let go, nothing comes.
    Gives(Code),
    /// Let go.
    Free,
}

impl Need {
    /// Whether a level shuts the way, and whether it may do so.
    fn shuts(self, code: Code) -> [bool; 2] {
        let shut = match self {
            Need::Is(level) => code == level ^ UNKNOWN,
            Need::Gives(level) => code == level ^ UNKNOWN || code == FLOATING,
            Need::Free => code == ZERO || code == ONE,
        };
        let open = match self {
            Need::Is(level) | Need::Gives(level) => code == level,
            Need::Free => code == FLOATING,
        };
        [shut, !shut && !open]
    }
}

/// A [`Way`] without its conditions, which are with the wires.
#[derive(Debug, Clone, Copy)]
struct Track {
    element: usize,
    level: bool,
    strength: u8,
    delay: Time,
}

/// How many ways of each strength are open to an element, for 0 and for 1.
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
    sure: [[u16; HELD as usize]; 2],
    perhaps: [[u16; HELD as usize]; 2],
}

impl Tally {
    fn pulls(&self) -> Pulls {
        let strongest = |list: &[u16]| list.iter().rposition(|n| *n > 0).map_or(0, |i| i as u8 + 1);
        Pulls {
            sure: [0, 1].map(|l| strongest(&self.sure[l])),
            perhaps: [0, 1].map(|l| strongest(&self.perhaps[l])),
        }
    }
}

/// Everything about a circuit that stays the same.
#[derive(Debug)]
struct Plan {
    elements: Vec<Element>,
    ways: Vec<Track>,
    /// Those that have too many inputs or too many ways for an [`Element`].
    groups: Vec<Group>,
    /// The ways that need each wire to be something.
    goes_to: Vec<Vec<(usize, Need)>>,
    /// The groups that each wire has a say in. Their numbers come after those of the
    /// elements.
    in_groups: Vec<Vec<usize>>,
    /// The wire to change for a pin, if it isn't the pin itself.
    source: Vec<Option<usize>>,
    /// Whether the level of each wire is worked out.
    known: Vec<bool>,
    /// The supplies.
    fixed: Vec<(usize, Code)>,
    /// How many of the wires were there from the start.
    nets: usize,
}

impl Plan {
    /// Adds an element with its ways, whose masks are about these wires.
    fn add(&mut self, mut element: Element, ways: &[Way], nets: &[usize]) {
        let first = self.ways.len();
        for w in ways {
            for (i, net) in nets.iter().enumerate() {
                let has = |mask: Mask| mask >> i & 1 == 1;
                let needs = [
                    (has(w.from), Need::Gives(code(Some(w.level)))),
                    (has(w.ones & !w.from), Need::Is(ONE)),
                    (has(w.zeros & !w.from), Need::Is(ZERO)),
                    (has(w.free), Need::Free),
                ];
                for (_, need) in needs.into_iter().filter(|n| n.0) {
                    self.goes_to[*net].push((self.ways.len(), need));
                }
            }
            self.ways.push(Track {
                element: self.elements.len(),
                level: w.level,
                strength: w.strength,
                delay: w.delay,
            });
        }
        element.ways = first..self.ways.len();
        self.elements.push(element);
    }
}

/// A change that is on its way.
#[derive(Debug, Clone, Copy)]
struct Coming {
    number: u64,
    code: Code,
    took: Time,
}

/// A circuit of gates, of transistors or of both, that is being simulated.
///
/// A gate's output changes when its delay has gone by, unless the inputs change
/// back before that. Gates without a delay change one after the other at the same
/// moment.
///
/// ```
/// use iclp_sim::{Function, Level, Network};
/// let mut network = Network::new(3);
/// network.input(0);
/// network.input(1);
/// network.gate(Function::Nand, 2, &[0, 1], [50e-12; 3]);
/// let mut sim = network.finish();
/// sim.set(0, Some(true));
/// sim.set(1, Some(true));
/// assert!(sim.settle());
/// assert_eq!(sim.level(2), Some(Level::Zero));
/// assert!((sim.changed_at(2) - 50e-12).abs() < 1e-15);
/// ```
#[derive(Debug, Clone)]
pub struct GateSim {
    plan: Arc<Plan>,
    codes: Vec<Code>,
    /// How many of its needs shut each way, and how many may do so.
    shut: Vec<[u16; 2]>,
    tallies: Vec<Tally>,
    now: Time,
    count: u64,
    /// What changes at once.
    soon: Vec<usize>,
    /// What changes later: when, a number to tell them apart, and the wire.
    later: BinaryHeap<Reverse<(Time, u64, usize)>>,
    coming: Vec<Option<Coming>>,
    changed_at: Vec<Time>,
    /// How long the last change of each wire took.
    took: Vec<Time>,
    /// Whether each element or group has something to do, and how slow what
    /// changed there was.
    busy: Vec<Option<Time>>,
    todo: Vec<usize>,
    /// What only keeps its level for now.
    open: Vec<usize>,
    is_open: Vec<bool>,
}

impl GateSim {
    /// How many wires the circuit was made with.
    pub fn wires(&self) -> usize {
        self.plan.nets
    }

    fn new(plan: Plan) -> GateSim {
        let nets = plan.goes_to.len();
        let parts = plan.elements.len() + plan.groups.len();
        // Everything is unknown, so every need may shut its way.
        let mut shut = vec![[0, 0]; plan.ways.len()];
        for (way, _) in plan.goes_to.iter().flatten() {
            shut[*way][1] += 1;
        }
        let mut tallies = vec![Tally::default(); plan.elements.len()];
        for (w, [_, unsure]) in plan.ways.iter().zip(&shut) {
            let (tally, to) = (&mut tallies[w.element], usize::from(w.level));
            tally.perhaps[to][usize::from(w.strength) - 1] += 1;
            tally.sure[to][usize::from(w.strength) - 1] += u16::from(*unsure == 0);
        }
        let mut out = GateSim {
            codes: vec![UNKNOWN; nets],
            shut,
            tallies,
            now: 0,
            count: 0,
            soon: Vec::new(),
            later: BinaryHeap::new(),
            coming: vec![None; nets],
            changed_at: vec![0; nets],
            took: vec![0; nets],
            busy: vec![Some(0); parts],
            todo: (0..parts).collect(),
            open: Vec::new(),
            is_open: vec![false; parts],
            plan: Arc::new(plan),
        };
        let plan = out.plan.clone();
        for (net, code) in &plan.fixed {
            out.change(*net, *code, 0);
        }
        // Pins that work both ways are let go at first.
        for net in plan.source.iter().flatten() {
            out.change(*net, FLOATING, 0);
        }
        out.work();
        out
    }

    /// Gives every wire that is still unknown a level, such as for what is in the
    /// registers when the power comes on. Those that depend on others
    /// follow them again with the next [`settle`](Self::settle).
    pub fn wake(&mut self, mut level: impl FnMut(usize) -> Option<bool>) {
        for net in 0..self.plan.nets {
            if self.codes[net] == UNKNOWN
                && let Some(l) = level(net)
            {
                self.coming[net] = None;
                self.change(net, code(Some(l)), 0);
            }
        }
        for part in 0..self.busy.len() {
            if self.busy[part].is_none() {
                self.busy[part] = Some(0);
                self.todo.push(part);
            }
        }
        self.work();
    }

    /// Turns the power on: wires that are still unknown get a level one after the
    /// other, and what depends on each follows at once. So the two sides of a latch
    /// always end up different, as they do in a real one. Returns false if
    /// something never settles.
    pub fn power_on(&mut self, mut level: impl FnMut() -> bool) -> bool {
        if !self.settle() {
            return false;
        }
        for net in 0..self.plan.nets {
            if self.codes[net] == UNKNOWN {
                self.coming[net] = None;
                self.change(net, code(Some(level())), 0);
                self.work();
                if !self.settle() {
                    return false;
                }
            }
        }
        true
    }

    /// Changes a pin from outside, at this moment, or lets it go. Other wires
    /// stay as they are.
    pub fn set(&mut self, net: usize, level: Option<bool>) {
        if let Some(source) = self.plan.source[net] {
            self.aim(source, code(level), 0, 0);
        }
    }

    /// Lets some time go by, in seconds. Returns false if it gave up, because
    /// too much changed.
    pub fn pass(&mut self, seconds: f64) -> bool {
        self.run(self.now.saturating_add(time(seconds)))
    }

    /// Waits until nothing changes any more. Returns false if that never
    /// happens. Wires that nothing drives by then are floating, and those that
    /// are pulled both ways are unknown.
    pub fn settle(&mut self) -> bool {
        // Each round can only be caused by the one before it.
        for _ in 0..MOST_AT_ONCE {
            if !self.run(Time::MAX) {
                return false;
            }
            let plan = self.plan.clone();
            for part in std::mem::take(&mut self.open) {
                self.is_open[part] = false;
                match plan.elements.get(part) {
                    Some(e) => {
                        let to = self.tallies[part].pulls().code();
                        self.aim(e.out, to, 0, 0);
                    }
                    None => {
                        let group = &plan.groups[part - plan.elements.len()];
                        for (out, pulls) in group.outputs.iter().zip(group.pulls(&self.codes)) {
                            self.aim(out.net, pulls.code(), 0, 0);
                        }
                    }
                }
            }
            if self.soon.is_empty() {
                return true;
            }
        }
        false
    }

    /// The level of a wire. `None` if it is inside a gate, where no level is
    /// worked out.
    pub fn level(&self, net: usize) -> Option<Level> {
        self.plan.known[net].then(|| match self.codes[net] {
            ZERO => Level::Zero,
            ONE => Level::One,
            FLOATING => Level::Floating,
            _ => Level::Unknown,
        })
    }

    /// How much time has gone by, in seconds.
    pub fn now(&self) -> f64 {
        self.now as f64 * 1e-15
    }

    /// When a wire last changed, in seconds.
    pub fn changed_at(&self, net: usize) -> f64 {
        self.changed_at[net] as f64 * 1e-15
    }

    /// The last time that any wire changed, in seconds.
    pub fn last_change(&self) -> f64 {
        let all = self.changed_at[..self.plan.nets].iter();
        all.max().map_or(0.0, |t| *t as f64 * 1e-15)
    }

    /// How many gates, or parts made of transistors, were found in the circuit.
    pub fn gates(&self) -> usize {
        self.busy.len()
    }

    /// How many changes of a wire there were so far, with those that turned back.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// Runs up to and including this time.
    fn run(&mut self, until: Time) -> bool {
        let mut left = 1000 * self.codes.len() + 100_000;
        let mut at_once = 0;
        loop {
            let mut batch = std::mem::take(&mut self.soon);
            if !batch.is_empty() {
                at_once += 1;
                if at_once > MOST_AT_ONCE {
                    self.soon = batch;
                    return false;
                }
            } else {
                at_once = 0;
                let Some(Reverse((at, ..))) = self.later.peek().copied() else {
                    break;
                };
                if at > until {
                    break;
                }
                while let Some(Reverse((_, number, net))) =
                    self.later.peek().copied().filter(|l| l.0.0 == at)
                {
                    self.later.pop();
                    // Or else it was called off.
                    if self.coming[net].is_some_and(|c| c.number == number) {
                        batch.push(net);
                    }
                }
                if batch.is_empty() {
                    continue;
                }
                self.now = at;
            }
            left = left.saturating_sub(batch.len());
            if left == 0 {
                self.soon = batch;
                return false;
            }
            for net in batch.drain(..) {
                if let Some(c) = self.coming[net].take() {
                    self.change(net, c.code, c.took);
                }
            }
            self.work();
            // To use its memory again.
            if self.soon.is_empty() {
                self.soon = batch;
            }
        }
        if until != Time::MAX {
            self.now = until;
        }
        true
    }

    fn change(&mut self, net: usize, code: Code, took: Time) {
        let before = std::mem::replace(&mut self.codes[net], code);
        self.changed_at[net] = self.now;
        self.took[net] = took;
        let plan = self.plan.clone();
        for &(way, need) in &plan.goes_to[net] {
            let was = self.shut[way];
            let mut now = was;
            for (i, (old, new)) in need
                .shuts(before)
                .into_iter()
                .zip(need.shuts(code))
                .enumerate()
            {
                now[i] = now[i] + u16::from(new) - u16::from(old);
            }
            self.shut[way] = now;
            let w = &plan.ways[way];
            let (to, strength) = (usize::from(w.level), usize::from(w.strength) - 1);
            let tally = &mut self.tallies[w.element];
            let sure = [was, now].map(|s| u16::from(s == [0, 0]));
            let perhaps = [was, now].map(|s| u16::from(s[0] == 0));
            if sure[0] != sure[1] || perhaps[0] != perhaps[1] {
                let n = &mut tally.sure[to][strength];
                *n = *n + sure[1] - sure[0];
                let n = &mut tally.perhaps[to][strength];
                *n = *n + perhaps[1] - perhaps[0];
                self.look_at(w.element, took);
            }
        }
        for part in &plan.in_groups[net] {
            self.look_at(*part, took);
        }
    }

    /// Notes that something is different for an element or a group, and how slow
    /// it was.
    fn look_at(&mut self, part: usize, took: Time) {
        match &mut self.busy[part] {
            Some(slowest) => *slowest = took.max(*slowest),
            none => {
                *none = Some(took);
                self.todo.push(part);
            }
        }
    }

    /// Works out where everything goes whose inputs have changed.
    fn work(&mut self) {
        let plan = self.plan.clone();
        let mut todo = std::mem::take(&mut self.todo);
        for part in todo.drain(..) {
            let before = self.busy[part].take().unwrap_or(0) / SLOPE;
            let Some(e) = plan.elements.get(part) else {
                self.work_group(part, &plan.groups[part - plan.elements.len()], before);
                continue;
            };
            let pulls = self.tallies[part].pulls();
            let to = pulls.code();
            match to {
                ZERO | ONE if self.is_aimed(e.out, to) => {}
                ZERO | ONE => {
                    let delay = self.quickest(e, to == ONE, pulls.sure[usize::from(to == ONE)]);
                    let slope = if e.keeps && delay > 0 { before } else { 0 };
                    self.aim(e.out, to, delay, slope);
                }
                _ if e.keeps => {
                    self.coming[e.out] = None;
                    self.leave_open(part);
                }
                _ => self.aim(e.out, to, e.others[usize::from(to == FLOATING)], 0),
            }
        }
        self.todo = todo;
    }

    /// The delay of the quickest way that is open.
    fn quickest(&self, e: &Element, level: bool, strength: u8) -> Time {
        let mut least = Time::MAX;
        for (w, shut) in self.plan.ways[e.ways.clone()]
            .iter()
            .zip(&self.shut[e.ways.clone()])
        {
            if w.level == level && w.strength == strength && *shut == [0, 0] {
                least = least.min(w.delay);
            }
        }
        least
    }

    fn work_group(&mut self, part: usize, group: &Group, before: Time) {
        let mut open = false;
        for (out, pulls) in group.outputs.iter().zip(group.pulls(&self.codes)) {
            match pulls.code() {
                to @ (ZERO | ONE) => {
                    let delay = out.delays[usize::from(to == ONE)];
                    let slope = if delay > 0 { before } else { 0 };
                    self.aim(out.net, to, delay, slope);
                }
                _ => {
                    self.coming[out.net] = None;
                    open = true;
                }
            }
        }
        if open {
            self.leave_open(part);
        }
    }

    fn leave_open(&mut self, part: usize) {
        if !std::mem::replace(&mut self.is_open[part], true) {
            self.open.push(part);
        }
    }

    /// Whether a wire is there already, or on its way. If it is there, it
    /// doesn't go anywhere else.
    fn is_aimed(&mut self, net: usize, to: Code) -> bool {
        if self.codes[net] == to {
            self.coming[net] = None;
            return true;
        }
        self.coming[net].is_some_and(|c| c.code == to)
    }

    /// Has a wire change after a while. If it is on its way there already, that
    /// is still when it gets there.
    fn aim(&mut self, net: usize, to: Code, delay: Time, slope: Time) {
        if self.is_aimed(net, to) {
            return;
        }
        self.count += 1;
        let took = delay + slope;
        // A wire that was to change at once, and to something else, is in there
        // already.
        let in_soon = took == 0 && self.coming[net].is_some_and(|c| c.took == 0);
        self.coming[net] = Some(Coming {
            number: self.count,
            code: to,
            took,
        });
        if took > 0 {
            self.later.push(Reverse((self.now + took, self.count, net)));
        } else if !in_soon {
            self.soon.push(net);
        }
    }
}
