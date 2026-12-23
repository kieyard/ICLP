// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_extract::Circuit;
use iclp_tech::{Channel, Technology};
use std::collections::VecDeque;

/// The state of a wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    /// Joined to a 0.
    Zero,
    /// Joined to a 1.
    One,
    /// Joined to both at once: a short circuit through switches that are on.
    Fight,
    /// Joined to neither.
    Floating,
    /// It can't be told, because a switch that matters may be on or off.
    Unknown,
}

impl Level {
    /// The usual letter: 0, 1, X or Z.
    pub fn symbol(self) -> &'static str {
        match self {
            Level::Zero => "0",
            Level::One => "1",
            Level::Fight | Level::Unknown => "X",
            Level::Floating => "Z",
        }
    }

    /// 0 or 1, if it is one of those.
    pub fn bit(self) -> Option<bool> {
        match self {
            Level::Zero => Some(false),
            Level::One => Some(true),
            _ => None,
        }
    }
}

/// The state of a transistor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// It conducts.
    On,
    /// It doesn't.
    Off,
    /// Its gate is neither 0 nor 1, so there is no telling.
    Unknown,
}

/// What holds a wire at a level from outside the circuit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Drive {
    zero: bool,
    one: bool,
}

#[derive(Debug, Clone, Copy)]
struct Fet {
    on_when: bool,
    gate: usize,
    ends: [usize; 2],
}

/// One switch along a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// The transistor: a place in [`Circuit::transistors`].
    pub transistor: usize,
    /// The wire before it.
    pub from: usize,
    /// The wire after it.
    pub to: usize,
}

/// How a wire is joined to something that holds a level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    /// The wire that holds the level, such as VDD.
    pub start: usize,
    /// The level it holds there.
    pub level: bool,
    /// The switches in between, in order. None if the wire holds it itself.
    pub steps: Vec<Step>,
}

/// A circuit being simulated.
#[derive(Debug, Clone)]
pub struct Simulator {
    fets: Vec<Fet>,
    /// The transistors with an end on each wire.
    ends_on: Vec<Vec<usize>>,
    has_gate: Vec<bool>,
    drives: Vec<Option<Drive>>,
    supply: Vec<bool>,
    levels: Vec<Level>,
}

impl Simulator {
    /// Gets a circuit ready, with its supplies on. A wire is a supply if it has
    /// the name that the technology gives for one, such as VDD or GND.
    pub fn new(circuit: &Circuit, tech: &Technology) -> Simulator {
        let count = circuit.nets.len();
        let mut ends_on = vec![Vec::new(); count];
        let mut has_gate = vec![false; count];
        let mut fets = Vec::new();
        for (i, t) in circuit.transistors.iter().enumerate() {
            let ends = [t.source, t.drain];
            ends_on[t.source].push(i);
            if t.drain != t.source {
                ends_on[t.drain].push(i);
            }
            has_gate[t.gate] = true;
            fets.push(Fet {
                on_when: tech.devices[t.device].channel == Channel::N,
                gate: t.gate,
                ends,
            });
        }
        let mut drives = vec![None; count];
        for (drive, net) in drives.iter_mut().zip(circuit.nets.iter()) {
            let is = |channel| {
                let mut supplies = tech.devices.iter().filter(|d| d.channel == channel);
                supplies.any(|d| net.names.iter().any(|n| n.eq_ignore_ascii_case(&d.body)))
            };
            let (zero, one) = (is(Channel::N), is(Channel::P));
            if zero || one {
                *drive = Some(Drive { zero, one });
            }
        }
        let mut out = Simulator {
            supply: drives.iter().map(Option::is_some).collect(),
            fets,
            ends_on,
            has_gate,
            drives,
            levels: vec![Level::Unknown; count],
        };
        out.settle();
        out
    }

    /// True for VDD, GND and the like, which can't be changed.
    pub fn is_supply(&self, net: usize) -> bool {
        self.supply[net]
    }

    /// True for a wire that only goes to gates, so it needs to be told its
    /// level.
    pub fn is_input(&self, net: usize) -> bool {
        !self.supply[net] && self.has_gate[net] && self.ends_on[net].is_empty()
    }

    /// Holds a wire at 0 or 1, or lets it go. Supplies stay as they are. Call
    /// [`settle`](Self::settle) after changing all the wires that change
    /// together.
    pub fn set(&mut self, net: usize, level: Option<bool>) {
        if !self.supply[net] {
            self.drives[net] = level.map(|one| Drive { zero: !one, one });
        }
    }

    /// The level a wire is held at, if it is.
    pub fn held(&self, net: usize) -> Option<bool> {
        self.drives[net].filter(|d| d.zero != d.one).map(|d| d.one)
    }

    /// The levels of all the wires, to go back to later with
    /// [`restore`](Self::restore).
    pub fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// Goes back to levels from before, of the same circuit.
    pub fn restore(&mut self, levels: &[Level]) {
        self.levels = levels.to_vec();
    }

    /// Lets go of everything but the supplies.
    pub fn let_go(&mut self) {
        for (drive, supply) in self.drives.iter_mut().zip(&self.supply) {
            if !supply {
                *drive = None;
            }
        }
    }

    /// The transistors that keep a wire from a level: those that are off, at
    /// the edge of everything it is joined to, with a way on to a supply of that
    /// level behind them.
    pub fn blockers(&self, net: usize, level: bool) -> Vec<usize> {
        let mut here = vec![false; self.levels.len()];
        here[net] = true;
        let mut todo = vec![net];
        let mut edge = Vec::new();
        while let Some(at) = todo.pop() {
            for &t in &self.ends_on[at] {
                let next = self.other_end(t, at);
                match self.switch(t) {
                    Switch::Off => edge.push((t, next)),
                    _ if !here[next] && self.drives[next].is_none() => {
                        here[next] = true;
                        todo.push(next);
                    }
                    _ => {}
                }
            }
        }
        // Everything with a way to the level that doesn't come back through here.
        let holds = |d: &Drive| if level { d.one } else { d.zero };
        let mut behind: Vec<bool> = self
            .drives
            .iter()
            .map(|d| d.as_ref().is_some_and(holds))
            .collect();
        let mut todo: Vec<usize> = (0..behind.len()).filter(|i| behind[*i]).collect();
        while let Some(at) = todo.pop() {
            for &t in &self.ends_on[at] {
                let next = self.other_end(t, at);
                if !behind[next] && !here[next] && self.drives[next].is_none() {
                    behind[next] = true;
                    todo.push(next);
                }
            }
        }
        let mut out: Vec<usize> = edge
            .into_iter()
            .filter(|(_, next)| behind[*next] && !here[*next])
            .map(|e| e.0)
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// The level of a wire.
    pub fn level(&self, net: usize) -> Level {
        self.levels[net]
    }

    /// Whether a transistor is on.
    pub fn switch(&self, transistor: usize) -> Switch {
        let fet = &self.fets[transistor];
        match self.levels[fet.gate].bit() {
            Some(gate) if gate == fet.on_when => Switch::On,
            Some(_) => Switch::Off,
            None => Switch::Unknown,
        }
    }

    /// Works out every wire's level, starting from the levels before, so that
    /// loops such as latches keep what they hold.
    ///
    /// This is ternary simulation (Brzozowski and Yoeli). First every wire that
    /// could change becomes unknown, until nothing else could. Then they are
    /// worked out again from what is certain. What stays unknown is what
    /// depends on which transistor is quicker, or what never settles.
    pub fn settle(&mut self) {
        loop {
            let next = self.next_levels();
            let mut changed = false;
            for (now, next) in self.levels.iter_mut().zip(next) {
                if *now != next && *now != Level::Unknown {
                    *now = Level::Unknown;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // Each round makes at least one more wire certain, for good.
        loop {
            let next = self.next_levels();
            if next == self.levels {
                break;
            }
            self.levels = next;
        }
    }

    /// The levels that the switches, as they are now, would lead to.
    fn next_levels(&self) -> Vec<Level> {
        let certain = |s| s == Switch::On;
        let possible = |s| s != Switch::Off;
        let (ones, zeros) = (self.reach(true, certain), self.reach(false, certain));
        let maybe_ones = self.reach(true, possible);
        let maybe_zeros = self.reach(false, possible);
        (0..self.levels.len())
            .map(|i| match (ones[i], zeros[i]) {
                (true, true) => Level::Fight,
                (true, false) if !maybe_zeros[i] => Level::One,
                (false, true) if !maybe_ones[i] => Level::Zero,
                (false, false) if !maybe_ones[i] && !maybe_zeros[i] => Level::Floating,
                _ => Level::Unknown,
            })
            .collect()
    }

    /// The wires joined to something that holds `level`, through switches that
    /// `passes` lets through. A wire that is held stops there: what holds it is
    /// stronger than any transistor.
    fn reach(&self, level: bool, passes: impl Fn(Switch) -> bool) -> Vec<bool> {
        let holds = |d: &Drive| if level { d.one } else { d.zero };
        let mut seen: Vec<bool> = self
            .drives
            .iter()
            .map(|d| d.as_ref().is_some_and(holds))
            .collect();
        let mut todo: Vec<usize> = (0..seen.len()).filter(|i| seen[*i]).collect();
        while let Some(net) = todo.pop() {
            for &t in &self.ends_on[net] {
                let next = self.other_end(t, net);
                if !seen[next] && self.drives[next].is_none() && passes(self.switch(t)) {
                    seen[next] = true;
                    todo.push(next);
                }
            }
        }
        seen
    }

    fn other_end(&self, transistor: usize, net: usize) -> usize {
        let [a, b] = self.fets[transistor].ends;
        if a == net { b } else { a }
    }

    /// Why a wire has its level: the path from what holds it. A wire that is
    /// fought over has two, and one that floats or can't be told has none.
    pub fn paths(&self, net: usize) -> Vec<Path> {
        let wanted: &[bool] = match self.levels[net] {
            Level::One => &[true],
            Level::Zero => &[false],
            Level::Fight => &[true, false],
            Level::Floating | Level::Unknown => &[],
        };
        wanted.iter().filter_map(|l| self.path(net, *l)).collect()
    }

    /// The path with the fewest switches from something that holds `level`.
    fn path(&self, net: usize, level: bool) -> Option<Path> {
        let holds = |i: usize| {
            let drive = self.drives[i].as_ref();
            drive.is_some_and(|d| if level { d.one } else { d.zero })
        };
        // Backwards from the wire, so that the steps come out forwards.
        let mut came: Vec<Option<Step>> = vec![None; self.levels.len()];
        let mut seen = vec![false; self.levels.len()];
        seen[net] = true;
        let mut queue = VecDeque::from([net]);
        while let Some(at) = queue.pop_front() {
            if holds(at) {
                let mut steps = Vec::new();
                let mut now = at;
                while let Some(step) = came[now] {
                    steps.push(step);
                    now = step.to;
                }
                return Some(Path {
                    start: at,
                    level,
                    steps,
                });
            }
            if self.drives[at].is_some() {
                continue;
            }
            for &t in &self.ends_on[at] {
                let from = self.other_end(t, at);
                if !seen[from] && self.switch(t) == Switch::On {
                    seen[from] = true;
                    came[from] = Some(Step {
                        transistor: t,
                        from,
                        to: at,
                    });
                    queue.push_back(from);
                }
            }
        }
        None
    }

    /// The transistors with an end on a wire.
    pub fn ends_on(&self, net: usize) -> &[usize] {
        &self.ends_on[net]
    }
}
