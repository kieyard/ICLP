// SPDX-License-Identifier: GPL-2.0-or-later
//! Transistors that join the same wires, and what they do together.

use super::{Code, FLOATING, Mask, ONE, Pulls, Way, ZERO};
use crate::simulator::{Time, time};
use std::collections::HashMap;

/// How hard a wire is held from outside: harder than any transistor pulls.
pub(super) const HELD: u8 = crate::simulator::cells::NORMAL + 1;
/// The most ways to one output. With more, it is quicker to look at the transistors.
const MOST_WAYS: usize = 200;
/// The most steps to look for them.
const MOST_STEPS: usize = 5_000;
/// How much longer it takes than a resistor would, to get halfway.
const HALFWAY: f64 = 1.05 * std::f64::consts::LN_2;

/// Where a transistor leads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum End {
    /// Another wire of the group.
    Inside(usize),
    /// A wire that gets its level from elsewhere, such as a supply.
    Fixed(usize),
}

/// A transistor, seen from one of its ends.
#[derive(Debug, Clone)]
pub(super) struct Link {
    pub to: End,
    /// The wire that switches it, or none if it is always on.
    pub gate: Option<usize>,
    pub on_when: bool,
    pub strength: u8,
    /// The resistance for a 0 and for a 1.
    pub ohms: [f64; 2],
    /// How long it takes to pass a 0 and a 1, besides that.
    pub delays: [f64; 2],
}

/// A wire of a group.
#[derive(Debug, Clone, Default)]
pub(super) struct Node {
    pub links: Vec<Link>,
    /// Another wire with the level that this one is held at from outside.
    pub held: Option<usize>,
    pub farads: f64,
}

#[derive(Debug, Clone)]
pub(super) struct Output {
    pub net: usize,
    /// Its place in the group.
    pub node: usize,
    /// How long it takes to go to 0 and to 1.
    pub delays: [Time; 2],
}

/// Wires that transistors can join to each other.
#[derive(Debug, Clone, Default)]
pub(super) struct Group {
    pub nodes: Vec<Node>,
    pub outputs: Vec<Output>,
}

/// The inputs of an element that is being put together.
#[derive(Debug, Default)]
pub(super) struct Bits {
    pub nets: Vec<usize>,
    place: HashMap<usize, u32>,
}

impl Bits {
    pub fn of(&mut self, net: usize) -> Option<Mask> {
        let next = self.nets.len() as u32;
        let at = *self.place.entry(net).or_insert(next);
        if at == next {
            self.nets.push(net);
        }
        Mask::from(1u8).checked_shl(at)
    }
}

/// Looks for the ways to one output.
struct Search<'a> {
    group: &'a Group,
    fixed: &'a [Option<bool>],
    bits: Bits,
    /// The wires on the way, from the output on, and what was passed after each.
    way: Vec<(usize, Option<&'a Link>)>,
    out: Vec<Way>,
    steps: usize,
}

/// The conditions so far.
#[derive(Clone, Copy)]
struct So {
    ones: Mask,
    zeros: Mask,
    free: Mask,
    strength: u8,
}

impl<'a> Search<'a> {
    /// Elmore's delay for a level that comes in at the far end.
    fn delay(&self, level: bool) -> Time {
        let (mut ohms, mut out) = (0.0, 0.0);
        for (node, link) in self.way.iter().rev() {
            if let Some(l) = link {
                ohms += l.ohms[usize::from(level)];
                out += l.delays[usize::from(level)];
            }
            out += HALFWAY * ohms * self.group.nodes[*node].farads;
        }
        time(out)
    }

    /// A level can come in here, from this wire.
    fn arrives(&mut self, from: usize, so: So) -> Option<()> {
        let levels = match self.fixed[from] {
            Some(level) => vec![level],
            None => vec![false, true],
        };
        for level in levels {
            let mut w = Way {
                level,
                ones: so.ones,
                zeros: so.zeros,
                free: so.free,
                from: 0,
                strength: so.strength,
                delay: self.delay(level),
            };
            if self.fixed[from].is_none() {
                w.from = self.bits.of(from)?;
                *(if level { &mut w.ones } else { &mut w.zeros }) |= w.from;
            }
            // One that is on whenever this is, and no worse, is enough.
            let covers = |a: &Way, b: &Way| {
                a.level == b.level
                    && a.ones & !b.ones == 0
                    && a.zeros & !b.zeros == 0
                    && a.free & !b.free == 0
                    && a.from & !b.from == 0
                    && a.strength >= b.strength
                    && a.delay <= b.delay
            };
            // It never is if a wire has to be 0 and 1.
            if w.ones & w.zeros == 0 && !self.out.iter().any(|o| covers(o, &w)) {
                self.out.retain(|o| !covers(&w, o));
                self.out.push(w);
            }
        }
        (self.out.len() <= MOST_WAYS).then_some(())
    }

    /// Goes on from a wire. Returns none if there is too much to find.
    fn look(&mut self, node: usize, mut so: So) -> Option<()> {
        self.steps += 1;
        if self.steps > MOST_STEPS {
            return None;
        }
        let group = self.group;
        self.way.push((node, None));
        if let Some(held) = group.nodes[node].held {
            self.arrives(held, so)?;
            so.free |= self.bits.of(held)?;
        }
        for link in &group.nodes[node].links {
            let mut so = so;
            so.strength = so.strength.min(link.strength);
            if let Some(gate) = link.gate {
                let bit = self.bits.of(gate)?;
                *(if link.on_when {
                    &mut so.ones
                } else {
                    &mut so.zeros
                }) |= bit;
            }
            if so.ones & so.zeros != 0 {
                continue;
            }
            let last = self.way.len() - 1;
            self.way[last].1 = Some(link);
            match link.to {
                End::Fixed(net) => self.arrives(net, so)?,
                End::Inside(next) if self.way.iter().any(|w| w.0 == next) => {}
                End::Inside(next) => self.look(next, so)?,
            }
            self.way[last].1 = None;
        }
        self.way.pop();
        Some(())
    }
}

impl Group {
    /// All the ways to one of its wires, with the strongest first, and the
    /// inputs that decide between them. None if there are too many of either.
    /// `fixed` has the level of the supplies.
    pub fn ways(&self, node: usize, fixed: &[Option<bool>]) -> Option<(Vec<Way>, Bits)> {
        let mut search = Search {
            group: self,
            fixed,
            bits: Bits::default(),
            way: Vec::new(),
            out: Vec::new(),
            steps: 0,
        };
        let so = So {
            ones: 0,
            zeros: 0,
            free: 0,
            strength: HELD,
        };
        search.look(node, so)?;
        let mut ways = search.out;
        ways.sort_by_key(|w| std::cmp::Reverse(w.strength));
        Some((ways, search.bits))
    }

    /// How long it takes to bring a wire to a level the easiest way.
    pub fn quickest(&self, node: usize, level: bool, fixed: &[Option<bool>]) -> Time {
        // The resistance and the delay so far, and what is filled through it.
        // From the output on, each step adds its resistance to all before it.
        let mut best = f64::INFINITY;
        let mut least = vec![f64::INFINITY; self.nodes.len()];
        let mut todo = vec![(node, 0.0, self.nodes[node].farads)];
        while let Some((at, so_far, farads)) = todo.pop() {
            if so_far >= least[at].min(best) {
                continue;
            }
            least[at] = so_far;
            if self.nodes[at].held.is_some() {
                best = so_far;
            }
            for l in &self.nodes[at].links {
                let ohms = l.ohms[usize::from(level)];
                let next = so_far + HALFWAY * ohms * farads + l.delays[usize::from(level)];
                match l.to {
                    End::Fixed(net) if fixed[net] != Some(!level) => best = best.min(next),
                    End::Fixed(_) => {}
                    End::Inside(to) => todo.push((to, next, farads + self.nodes[to].farads)),
                }
            }
        }
        time(if best.is_finite() { best } else { 0.0 })
    }

    /// How hard each output is pulled, with these levels on all wires.
    pub fn pulls(&self, codes: &[Code]) -> Vec<Pulls> {
        let mut all = vec![Pulls::default(); self.nodes.len()];
        let mut todo = Vec::new();
        for level in [false, true] {
            let (is, isnt) = if level { (ONE, ZERO) } else { (ZERO, ONE) };
            for certain in [true, false] {
                let on = |l: &Link| match l.gate.map(|g| codes[g]) {
                    None => true,
                    Some(ONE) => l.on_when,
                    Some(ZERO) => !l.on_when,
                    Some(_) => !certain,
                };
                let gives = |net: usize| match codes[net] {
                    c if c == is => true,
                    c => !certain && c != isnt && c != FLOATING,
                };
                let mut pulled = vec![0u8; self.nodes.len()];
                for (n, node) in self.nodes.iter().enumerate() {
                    if node.held.is_some_and(gives) {
                        pulled[n] = HELD;
                    }
                    for l in &node.links {
                        if let End::Fixed(net) = l.to
                            && gives(net)
                            && on(l)
                            && self.passes(n, codes, certain)
                        {
                            pulled[n] = pulled[n].max(l.strength);
                        }
                    }
                    if pulled[n] > 0 {
                        todo.push(n);
                    }
                }
                while let Some(n) = todo.pop() {
                    for l in &self.nodes[n].links {
                        let End::Inside(to) = l.to else { continue };
                        let strength = pulled[n].min(l.strength);
                        if strength > pulled[to] && on(l) && self.passes(to, codes, certain) {
                            pulled[to] = strength;
                            todo.push(to);
                        }
                    }
                }
                for (a, p) in all.iter_mut().zip(pulled) {
                    let list = if certain { &mut a.sure } else { &mut a.perhaps };
                    list[usize::from(level)] = p;
                }
            }
        }
        self.outputs.iter().map(|o| all[o.node]).collect()
    }

    /// Whether transistors have a say in the level of a wire: nothing stronger
    /// holds it.
    fn passes(&self, node: usize, codes: &[Code], certain: bool) -> bool {
        match self.nodes[node].held.map(|h| codes[h]) {
            None | Some(FLOATING) => true,
            Some(ZERO | ONE) => false,
            Some(_) => !certain,
        }
    }

    /// The wires that the group depends on.
    pub fn inputs(&self) -> Vec<usize> {
        let mut out: Vec<usize> = self.nodes.iter().filter_map(|n| n.held).collect();
        for l in self.nodes.iter().flat_map(|n| &n.links) {
            out.extend(l.gate);
            if let End::Fixed(net) = l.to {
                out.push(net);
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}
