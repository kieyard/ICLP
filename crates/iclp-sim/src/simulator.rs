// SPDX-License-Identifier: GPL-2.0-or-later
pub(crate) mod cells;
mod timed;

pub use timed::Timed;
pub(crate) use timed::{Time, time};

use cells::{Body, Cells, NORMAL};

use iclp_extract::Circuit;
use iclp_tech::{Channel, Technology};
use std::collections::VecDeque;
use std::sync::Arc;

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
    /// How hard it pulls against others.
    strength: u8,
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

/// Wires that transistors could join to each other, without the supplies. Their
/// levels only depend on each other and on the gates of those transistors.
#[derive(Debug, Default)]
struct Group {
    nets: Vec<usize>,
    fets: Vec<usize>,
    /// The least that any of the transistors pulls.
    least: u8,
}

/// The circuit cut up into groups, so that only what changes is worked out again.
#[derive(Debug, Default)]
struct Groups {
    all: Vec<Group>,
    /// The groups with a transistor whose gate is on each wire.
    switched_by: Vec<Vec<usize>>,
}

impl Groups {
    fn new(fets: &[Fet], ends_on: &[Vec<usize>], supply: &[bool]) -> Groups {
        let count = supply.len();
        let mut group_of: Vec<Option<usize>> = vec![None; count];
        let mut out = Groups {
            all: Vec::new(),
            switched_by: vec![Vec::new(); count],
        };
        for first in 0..count {
            if supply[first] || group_of[first].is_some() {
                continue;
            }
            let number = out.all.len();
            let mut group = Group::default();
            group_of[first] = Some(number);
            let mut todo = vec![first];
            while let Some(net) = todo.pop() {
                group.nets.push(net);
                for &t in &ends_on[net] {
                    group.fets.push(t);
                    for next in fets[t].ends {
                        if !supply[next] && group_of[next].is_none() {
                            group_of[next] = Some(number);
                            todo.push(next);
                        }
                    }
                }
            }
            group.fets.sort_unstable();
            group.fets.dedup();
            let strengths = group.fets.iter().map(|t| fets[*t].strength);
            group.least = strengths.min().unwrap_or(NORMAL);
            for &t in &group.fets {
                let list = &mut out.switched_by[fets[t].gate];
                if list.last() != Some(&number) {
                    list.push(number);
                }
            }
            out.all.push(group);
        }
        out
    }
}

/// A circuit being simulated.
#[derive(Debug, Clone)]
pub struct Simulator {
    fets: Vec<Fet>,
    /// The transistors with an end on each wire.
    ends_on: Vec<Vec<usize>>,
    inputs: Vec<bool>,
    drives: Vec<Option<Drive>>,
    supply: Vec<bool>,
    bit_lines: Arc<Vec<bool>>,
    levels: Vec<Level>,
    groups: Arc<Groups>,
}

impl Simulator {
    /// Gets a circuit ready, with its supplies on. A wire is a supply if it has
    /// the name that the technology gives for one, such as VDD or GND.
    pub fn new(circuit: &Circuit, tech: &Technology) -> Simulator {
        let count = circuit.nets.len();
        let mut ends_on = vec![Vec::new(); count];
        let mut joins = Vec::new();
        let mut fets = Vec::new();
        let mut bodies = Vec::new();
        for (i, t) in circuit.transistors.iter().enumerate() {
            let ends = [t.source, t.drain];
            ends_on[t.source].push(i);
            if t.drain != t.source {
                ends_on[t.drain].push(i);
            }
            joins.push((tech.devices[t.device].channel, t.gate, ends));
            bodies.push(Body {
                nmos: tech.devices[t.device].channel == Channel::N,
                gate: t.gate,
                ends,
                shape: t.width / t.length.max(1e-9),
            });
            fets.push(Fet {
                on_when: tech.devices[t.device].channel == Channel::N,
                gate: t.gate,
                ends,
                strength: NORMAL,
            });
        }
        let mut drives = vec![None; count];
        for (drive, net) in drives.iter_mut().zip(circuit.nets.iter()) {
            let is = |channel| {
                let mut supplies = tech.devices.iter().filter(|d| d.channel == channel);
                supplies.any(|d| net.names.iter().any(|n| d.is_body(n)))
            };
            let (zero, one) = (is(Channel::N), is(Channel::P));
            if zero || one {
                *drive = Some(Drive { zero, one });
            }
        }
        let supply: Vec<bool> = drives.iter().map(Option::is_some).collect();
        let held: Vec<Option<bool>> = drives.iter().map(|d| d.map(|d: Drive| d.one)).collect();
        let cells = Cells::new(&bodies, &held, &ends_on);
        for (fet, strength) in fets.iter_mut().zip(cells.strengths) {
            fet.strength = strength;
        }
        let mut out = Simulator {
            bit_lines: Arc::new(cells.bit_lines),
            groups: Arc::new(Groups::new(&fets, &ends_on, &supply)),
            inputs: iclp_extract::inputs(&supply, &joins),
            supply,
            fets,
            ends_on,
            drives,
            levels: vec![Level::Unknown; count],
        };
        for (level, drive) in out.levels.iter_mut().zip(&out.drives) {
            *level = match drive {
                Some(d) if d.one && d.zero => Level::Fight,
                Some(d) if d.one => Level::One,
                Some(_) => Level::Zero,
                None => Level::Unknown,
            };
        }
        out.settle();
        out
    }

    /// True for VDD, GND and the like, which can't be changed.
    pub fn is_supply(&self, net: usize) -> bool {
        self.supply[net]
    }

    /// True for a wire that nothing here drives, so it needs to be told its level:
    /// see [`iclp_extract::inputs`].
    pub fn is_input(&self, net: usize) -> bool {
        self.inputs[net]
    }

    /// True for a wire that only goes to memory cells. To write, it is held at a
    /// level. To read, it is let go, and then the cell decides.
    pub fn is_bit_line(&self, net: usize) -> bool {
        self.bit_lines[net]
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
    /// Where the answer doesn't depend on which transistor is quicker, it is
    /// certain. Where it does, all of them are taken to be equally quick. That is
    /// what a row of flip-flops relies on: each has let go of its input by the
    /// time the one before it changes. Wires that never settle are unknown.
    pub fn settle(&mut self) {
        let before = self.levels.clone();
        self.settle_in_any_order();
        if self.levels.contains(&Level::Unknown) {
            self.levels = before;
            for net in self.settle_in_time() {
                self.levels[net] = Level::Unknown;
            }
            // This changes only what is let go or pulled both ways for good.
            self.settle_in_any_order();
        }
    }

    /// Lets every group of wires follow its switches after the same short time,
    /// again and again until nothing changes. One set of switches may let go a
    /// moment before or after another takes over, and in between a wire keeps
    /// its level. Returns the wires that never stop changing.
    fn settle_in_time(&mut self) -> Vec<usize> {
        let groups = self.groups.clone();
        let mut marks = vec![0; self.levels.len()];
        let mut next = self.levels.clone();
        let mut changed_at = vec![0; self.levels.len()];
        let mut todo: Vec<usize> = (0..groups.all.len()).collect();
        // A signal could go through every group, one after the other.
        let most = 2 * groups.all.len() + 64;
        let mut work = 40 * groups.all.len() + 10_000;
        for time in 1..=most {
            for &g in &todo {
                self.group_levels(&groups.all[g], &mut marks, &mut next, true);
            }
            work = work.saturating_sub(todo.len());
            let mut switched = Vec::new();
            for net in todo.drain(..).flat_map(|g| &groups.all[g].nets) {
                if self.levels[*net] != next[*net] {
                    self.levels[*net] = next[*net];
                    changed_at[*net] = time;
                    switched.extend(&groups.switched_by[*net]);
                }
            }
            if switched.is_empty() {
                break;
            }
            switched.sort_unstable();
            switched.dedup();
            todo = switched;
            if work == 0 || time == most {
                let nets = 0..self.levels.len();
                return nets.filter(|n| changed_at[*n] > time / 2).collect();
            }
        }
        Vec::new()
    }

    /// Works out what is certain, however quick each transistor is.
    ///
    /// This is ternary simulation (Brzozowski and Yoeli). First every wire that
    /// could change becomes unknown, until nothing else could. Then they are
    /// worked out again from what is certain. What stays unknown is what
    /// depends on which transistor is quicker, or never settles at all.
    fn settle_in_any_order(&mut self) {
        let groups = self.groups.clone();
        let mut marks = vec![0; self.levels.len()];
        // Where the switches, as they are now, would lead.
        let mut next = self.levels.clone();
        for g in &groups.all {
            self.group_levels(g, &mut marks, &mut next, false);
        }
        // Only the groups that a wire that has just changed switches can lead
        // anywhere else now.
        let mut queued = vec![false; groups.all.len()];
        let mut round = |sim: &mut Simulator, next: &mut Vec<Level>, unknown: bool| {
            let mut todo = Vec::new();
            let mut changed = false;
            for (net, wanted) in next.iter().enumerate() {
                let now = &mut sim.levels[net];
                if *now == *wanted || (unknown && *now == Level::Unknown) {
                    continue;
                }
                *now = if unknown { Level::Unknown } else { *wanted };
                changed = true;
                for &g in &groups.switched_by[net] {
                    if !std::mem::replace(&mut queued[g], true) {
                        todo.push(g);
                    }
                }
            }
            for g in todo {
                queued[g] = false;
                sim.group_levels(&groups.all[g], &mut marks, next, false);
            }
            changed
        };
        while round(self, &mut next, true) {}
        // Each round makes at least one more wire certain, for good.
        while round(self, &mut next, false) {}
    }

    /// The levels in one group that the switches, as they are now, would lead
    /// to. `marks` is for keeping notes: it starts and ends as all zeros. If this is
    /// only for a `moment`, a wire keeps its level until it is certain where it
    /// goes.
    fn group_levels(&self, group: &Group, marks: &mut [u8], next: &mut [Level], moment: bool) {
        let holds = |net: usize, level: bool| {
            let drive = self.drives[net].as_ref();
            drive.is_some_and(|d| if level { d.one } else { d.zero })
        };
        // How hard a wire is pulled to a level. There are two bits for each of
        // these: 1 and 0 for certain, and then 1 and 0 perhaps.
        let mut todo = Vec::new();
        for (shift, level, certain) in [
            (0, true, true),
            (2, false, true),
            (4, true, false),
            (6, false, false),
        ] {
            let pulled = |mark: u8| mark >> shift & 3;
            // The strongest first. A path is as strong as its weakest transistor.
            for strength in (group.least..=NORMAL).rev() {
                let passes = |t: usize| {
                    self.fets[t].strength >= strength
                        && match self.switch(t) {
                            Switch::On => true,
                            Switch::Off => false,
                            Switch::Unknown => !certain,
                        }
                };
                // A wire that is held stops there: what holds it is stronger than
                // any transistor.
                let free = |net: usize, marks: &[u8]| {
                    self.drives[net].is_none() && pulled(marks[net]) == 0
                };
                for &net in &group.nets {
                    if strength == NORMAL && holds(net, level) {
                        marks[net] |= strength << shift;
                    }
                    if pulled(marks[net]) != 0 {
                        todo.push(net);
                    }
                }
                for &t in &group.fets {
                    let [a, b] = self.fets[t].ends;
                    for (from, to) in [(a, b), (b, a)] {
                        let held = self.supply[from] && holds(from, level);
                        if held && free(to, marks) && passes(t) {
                            marks[to] |= strength << shift;
                            todo.push(to);
                        }
                    }
                }
                while let Some(net) = todo.pop() {
                    for &t in &self.ends_on[net] {
                        let to = self.other_end(t, net);
                        if free(to, marks) && passes(t) {
                            marks[to] |= strength << shift;
                            todo.push(to);
                        }
                    }
                }
            }
        }
        for &net in &group.nets {
            let [one, zero, maybe_one, maybe_zero] = [0, 2, 4, 6].map(|s| marks[net] >> s & 3);
            next[net] = if one > maybe_zero {
                Level::One
            } else if zero > maybe_one {
                Level::Zero
            } else if moment {
                self.levels[net]
            } else if maybe_one == 0 && maybe_zero == 0 {
                Level::Floating
            } else if one == maybe_one && zero == maybe_zero && one == zero {
                Level::Fight
            } else {
                Level::Unknown
            };
            marks[net] = 0;
        }
    }

    pub(crate) fn other_end(&self, transistor: usize, net: usize) -> usize {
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

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The plain way to do it, which looks at the whole circuit in every round.
    impl Simulator {
        fn settle_slowly(&mut self) {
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
    }

    const NETS: usize = 9;

    /// Any circuit, sensible or not. The first two wires are GND and VDD.
    fn circuits() -> impl Strategy<Value = Simulator> {
        let fet = (any::<bool>(), 0..NETS, 0..NETS, 0..NETS);
        proptest::collection::vec(fet, 1..16).prop_map(|all| {
            let mut ends_on = vec![Vec::new(); NETS];
            let mut fets = Vec::new();
            for (i, (on_when, gate, a, b)) in all.into_iter().enumerate() {
                ends_on[a].push(i);
                if a != b {
                    ends_on[b].push(i);
                }
                let ends = [a, b];
                fets.push(Fet {
                    on_when,
                    gate,
                    ends,
                    strength: NORMAL,
                });
            }
            let mut drives = vec![None; NETS];
            drives[0] = Some(Drive {
                zero: true,
                one: false,
            });
            drives[1] = Some(Drive {
                zero: false,
                one: true,
            });
            let supply: Vec<bool> = drives.iter().map(Option::is_some).collect();
            Simulator {
                groups: Arc::new(Groups::new(&fets, &ends_on, &supply)),
                inputs: vec![false; NETS],
                bit_lines: Arc::new(vec![false; NETS]),
                levels: [Level::Zero, Level::One]
                    .into_iter()
                    .chain([Level::Unknown; NETS - 2])
                    .collect(),
                fets,
                ends_on,
                drives,
                supply,
            }
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        #[test]
        fn looking_only_at_what_changes_makes_no_difference(
            mut sim in circuits(),
            changes in proptest::collection::vec(
                (2..NETS, proptest::option::of(any::<bool>())),
                1..8,
            ),
        ) {
            let mut slow = sim.clone();
            sim.settle_in_any_order();
            slow.settle_slowly();
            prop_assert_eq!(&sim.levels, &slow.levels);
            for (net, level) in changes {
                sim.set(net, level);
                slow.set(net, level);
                sim.settle_in_any_order();
                slow.settle_slowly();
                prop_assert_eq!(&sim.levels, &slow.levels);
            }
        }

        /// What is certain, however quick each transistor is, is so if they are
        /// all as quick as each other.
        #[test]
        fn time_agrees_with_what_is_certain(
            mut sim in circuits(),
            changes in proptest::collection::vec((2..NETS, any::<bool>()), 1..8),
        ) {
            sim.settle();
            for (net, level) in changes {
                sim.set(net, Some(level));
                let mut timed = sim.clone();
                sim.settle_in_any_order();
                if !sim.levels.contains(&Level::Unknown) {
                    prop_assert_eq!(timed.settle_in_time(), Vec::<usize>::new());
                    timed.settle_in_any_order();
                    prop_assert_eq!(&timed.levels, &sim.levels);
                }
                sim.settle();
            }
        }
    }
}
