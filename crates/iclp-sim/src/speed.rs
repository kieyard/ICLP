// SPDX-License-Identifier: GPL-2.0-or-later
//! Measures how quick a circuit is, by trying many changes of its inputs.
//!
//! A circuit without a clock is as quick as its slowest change. One with a clock
//! has a shortest clock period, and wants its inputs to stay still for a while
//! before the clock rises (setup) and after it (hold).

use crate::simulator::{Time, Timed, time};
use crate::spice::LOAD_FF;
use crate::{Bus, Level, Pins, Ram, Simulator};
use iclp_extract::Circuit;
use iclp_tech::Technology;

/// How many changes to try, if the circuit is small enough.
const MOST: usize = 400;
/// How many to try in any case.
const LEAST: usize = 48;
/// The most work: changes times transistors.
const MOST_WORK: usize = 400_000;
/// How exactly to find the times, in femtoseconds.
const CLOSE: Time = 500;

/// A wire on the way of a signal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    /// The wire.
    pub net: usize,
    /// When it changed, in seconds after the signal set off.
    pub at: f64,
}

/// What a clock has to keep to. All times are in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Clocked {
    /// The shortest time from one tick to the next.
    pub period: f64,
    /// How long before a tick an input has to be still, and which one needs it
    /// the longest.
    pub setup: Option<(String, f64)>,
    /// How long after a tick it has to stay so. It is less than 0 if the input
    /// may change even before the tick.
    pub hold: Option<(String, f64)>,
}

/// How quick a circuit is, as far as could be found out.
#[derive(Debug, Clone, PartialEq)]
pub struct Speed {
    /// How many changes were tried.
    pub tried: usize,
    /// The longest time in seconds from a tick of the clock, or without one
    /// from a change of the inputs, until all outputs are ready.
    pub ready: f64,
    /// The way of the slowest signal: to the output that is ready last or, if
    /// there is a clock, to where it only just gets in time for the next tick.
    pub path: Vec<Stop>,
    /// For circuits with a clock.
    pub clocked: Option<Clocked>,
}

/// Two levels of a settled circuit with what is held, and one after a change.
struct Case {
    from: Simulator,
    /// The inputs that change while the clock is 1.
    next: Vec<bool>,
    /// What it should end up as.
    to: Simulator,
}

struct Bench<'a> {
    pins: &'a Pins,
    ins: Vec<Bus>,
    outs: Vec<Bus>,
    timed: Timed,
    state: u64,
}

impl Speed {
    /// Tries many changes. The error says why it can't be measured, in a sentence
    /// for the user.
    pub fn new(circuit: &Circuit, tech: &Technology) -> Result<Speed, String> {
        let mut sim = Simulator::new(circuit, tech);
        let pins = Pins::new(circuit, &sim);
        if pins.inputs.is_empty() || pins.outputs.is_empty() {
            return Err("Name an input and an output first, with the Label tool.".into());
        }
        let timed = Timed::for_pins(&sim, circuit, tech, &pins)?;
        for pin in &pins.inputs {
            pin.nets.iter().for_each(|n| sim.set(*n, Some(false)));
        }
        sim.settle();
        let tries = (MOST_WORK / circuit.transistors.len().max(1)).clamp(LEAST, MOST);
        let mut bench = Bench {
            ins: Bus::all(&pins.inputs),
            outs: Bus::all(&pins.outputs),
            pins: &pins,
            timed,
            state: 0x2545_F491_4F6C_DD1D,
        };
        match pins.clock() {
            Some(clock) => bench.clocked(sim, clock, tries),
            None => bench.plain(sim, tries),
        }
    }
}

/// Writes a time in picoseconds or nanoseconds.
fn text(seconds: f64) -> String {
    let ps = seconds.abs() * 1e12;
    match ps.round() < 1000.0 {
        true => format!("{ps:.0} ps"),
        false => format!("{:.2} ns", ps / 1000.0),
    }
}

impl Speed {
    /// How many gates the slowest signal goes through.
    pub fn gates(&self) -> usize {
        self.path.len().saturating_sub(1)
    }

    /// What was found, in a few sentences.
    pub fn describe(&self, circuit: &Circuit) -> Vec<String> {
        let gates = match self.gates() {
            1 => "1 gate".to_owned(),
            n => format!("{n} gates in a row"),
        };
        let name = |s: &Stop| circuit.nets.net(s.net).and_then(|n| n.names.first());
        let ends = (self.path.first(), self.path.last());
        let [from, to] = [ends.0, ends.1].map(|s| s.and_then(name));
        let mut names: Vec<&str> = self.path.iter().filter_map(name).map(|n| &**n).collect();
        names.dedup();
        names.retain(|n| ![from, to].contains(&Some(&(*n).to_owned())));
        let mut way = from.map_or("on".into(), |n| format!("from {n}"));
        if !names.is_empty() && names.len() <= 4 {
            way += &format!(" by way of {}", names.join(", "));
        }
        if let Some(to) = to.filter(|_| self.gates() > 0) {
            way += &format!(" to {to}");
        }
        let Some(clocked) = &self.clocked else {
            return vec![
                format!(
                    "The outputs are ready {} after the inputs change.",
                    text(self.ready)
                ),
                format!("The slowest signal goes {way}, through {gates}."),
            ];
        };
        let mut out = vec![match clocked.period > 0.0 {
            true => format!(
                "The clock can tick every {}. That is {:.0} million times a second, or {1:.0} \
                 MHz.",
                text(clocked.period),
                1e-6 / clocked.period
            ),
            false => "Nothing goes from one register to another, so only the outputs limit the \
                      clock."
                .into(),
        }];
        if let (Some(first), Some(last)) = (self.path.first(), self.path.last()) {
            let clock = Pins::is_clock;
            let from_clock = name(first).is_some_and(|n| clock(n));
            let mut line = match (from_clock, self.gates()) {
                (true, _) => format!("The slowest signal goes {way}, through {gates}."),
                (_, 0) => {
                    format!("The slowest signal comes {way}, as if there were another flip-flop.")
                }
                _ => format!(
                    "The slowest signal comes in as if from another flip-flop, and goes {way}, \
                     through {gates}."
                ),
            };
            line += &format!(" It arrives {} after the tick before.", text(last.at));
            out.push(line);
        }
        out.push(format!(
            "The outputs are ready {} after a tick.",
            text(self.ready)
        ));
        if let Some((name, time)) = &clocked.setup {
            out.push(match *time < 0.0 {
                true => format!(
                    "Setup: {name} can change until {} after a tick.",
                    text(*time)
                ),
                false => format!(
                    "Setup: {name} has to be still from {} before a tick.",
                    text(*time)
                ),
            });
        }
        if let Some((name, time)) = &clocked.hold {
            out.push(match *time < 0.0 {
                true => format!(
                    "Hold: {name} may change again from {} before it.",
                    text(*time)
                ),
                false => format!(
                    "Hold: {name} has to stay still until {} after it.",
                    text(*time)
                ),
            });
        }
        out
    }
}

fn set(sim: &mut Simulator, pins: &Pins, input: usize, level: bool) {
    for net in &pins.inputs[input].nets {
        sim.set(*net, Some(level));
    }
}

fn seconds(time: Time) -> f64 {
    time as f64 * 1e-15
}

impl Bench<'_> {
    /// The xorshift generator by George Marsaglia, which always starts the same.
    fn random(&mut self, most: usize) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        (self.state >> 20) as usize % most
    }

    /// New levels for a list of pins. Random numbers rarely need a long carry,
    /// so many of these are close to where all the bits change.
    fn levels(&mut self, now: Vec<bool>, outputs: bool) -> Vec<bool> {
        let mut out = now;
        if !outputs && self.random(3) == 0 {
            // Only one of them.
            let i = self.random(out.len());
            out[i] = !out[i];
            return out;
        }
        for level in &mut out {
            *level = self.random(2) == 1;
        }
        let buses = if outputs { &self.outs } else { &self.ins }.clone();
        let mut before: Option<u64> = None;
        for bus in buses {
            let near = self.random(16) as u64;
            let number = match (self.random(6), before) {
                (0, _) => near,
                (1 | 2, None) | (1, _) => !near,
                (2 | 3, Some(other)) => !other,
                _ => (self.random(1 << 32) as u64) << 16 ^ self.random(1 << 32) as u64,
            };
            before = Some(number);
            for (bit, pin) in bus.pins.iter().enumerate() {
                out[*pin] = number >> bit & 1 == 1;
            }
        }
        out
    }

    fn held(&self, sim: &Simulator) -> Vec<bool> {
        let level = |p: &crate::Pin| sim.held(p.nets[0]) == Some(true);
        self.pins.inputs.iter().map(level).collect()
    }

    fn hold(&self, sim: &mut Simulator, levels: &[bool], clock: Option<usize>) {
        for (i, level) in levels.iter().enumerate() {
            if Some(i) != clock {
                set(sim, self.pins, i, *level);
            }
        }
    }

    /// When the last output changed, and which wire that is.
    fn last_output(&self) -> Option<(Time, usize)> {
        let nets = self.pins.outputs.iter().flat_map(|p| &p.nets);
        nets.filter_map(|n| Some((self.timed.last(*n)?.at, *n)))
            .max()
    }

    /// The way that a change took to a wire.
    fn path(&self, to: usize) -> Vec<Stop> {
        let last = self.timed.last(to);
        let all = last.into_iter().flat_map(|c| self.timed.led_to(c));
        let mut out: Vec<Stop> = all
            .map(|c| Stop {
                net: c.net,
                at: seconds(c.at),
            })
            .collect();
        out.reverse();
        out
    }

    fn plain(&mut self, mut sim: Simulator, tries: usize) -> Result<Speed, String> {
        let mut out = Speed {
            tried: tries,
            ready: 0.0,
            path: Vec::new(),
            clocked: None,
        };
        for _ in 0..tries {
            let next = self.levels(self.held(&sim), false);
            self.timed.restart(&sim);
            for (pin, level) in self.pins.inputs.iter().zip(&next) {
                pin.nets.iter().for_each(|n| self.timed.set(*n, *level));
            }
            if !self.timed.run(Time::MAX) {
                return Err("It never settles, so there is nothing to measure.".into());
            }
            if let Some((at, net)) = self.last_output()
                && seconds(at) > out.ready
            {
                out.ready = seconds(at);
                out.path = self.path(net);
            }
            self.hold(&mut sim, &next, None);
            sim.settle();
        }
        match out.path.is_empty() {
            true => Err("No output changes, whatever is on the inputs.".into()),
            false => Ok(out),
        }
    }

    /// Runs with these changes of the inputs, which have to be in order. Returns
    /// whether it ends up as it should.
    fn try_out(
        &mut self,
        from: &Simulator,
        changes: &[(Time, usize, bool)],
        to: &Simulator,
    ) -> bool {
        self.timed.restart(from);
        let mut fine = true;
        for (at, input, level) in changes {
            fine &= self.timed.run(at.saturating_sub(1));
            self.timed.now = *at;
            for net in &self.pins.inputs[*input].nets {
                self.timed.set(*net, *level);
            }
        }
        fine &= self.timed.run(Time::MAX);
        let levels = self.timed.sim.levels().iter().zip(to.levels());
        fine && levels.into_iter().all(|(a, b)| b.bit().is_none() || a == b)
    }

    /// Two ticks this far apart, with the clock 1 for half of the time. The inputs
    /// change after the first, as if they came from another register like these.
    fn ticks(&mut self, case: &Case, clock: usize, period: Time, later: Time, two: bool) -> bool {
        let before = self.held(&case.from);
        let mut changes = vec![(0, clock, true), (period / 2, clock, false)];
        if two {
            changes.push((period, clock, true));
        }
        for (i, level) in case.next.iter().enumerate() {
            if i != clock && *level != before[i] {
                changes.push((later, i, *level));
            }
        }
        changes.sort_by_key(|c| c.0);
        self.try_out(&case.from, &changes, &case.to)
    }

    /// The least time for which `works` says yes, at least `least`. It has to say
    /// yes for `most`.
    fn search(least: Time, most: Time, mut works: impl FnMut(Time) -> bool) -> Time {
        let (mut low, mut high) = (least, most);
        while high - low > CLOSE {
            let middle = low + (high - low) / 2;
            match works(middle) {
                true => high = middle,
                false => low = middle,
            }
        }
        high
    }

    /// Something for the circuit to do between two ticks. `sim` has settled with
    /// the clock at 0, and goes on to what comes after that.
    fn case(&mut self, sim: &mut Simulator, clock: usize) -> Option<Case> {
        if self.random(2) == 0 {
            // Start from any number in its registers, not only from what it gets
            // to by itself. That leaves wires alone that aren't kept.
            let mut other = sim.clone();
            let levels = self.levels(vec![false; self.pins.outputs.len()], true);
            let pins = self.pins.outputs.iter().zip(levels);
            let nets: Vec<(usize, bool)> = pins
                .flat_map(|(p, l)| p.nets.iter().map(move |n| (*n, l)))
                .filter(|(n, _)| !sim.is_input(*n))
                .collect();
            nets.iter().for_each(|(n, l)| other.set(*n, Some(*l)));
            other.settle();
            nets.iter().for_each(|(n, _)| other.set(*n, None));
            other.settle();
            if !other.levels().contains(&Level::Unknown) {
                *sim = other;
            }
        }
        let first = self.levels(self.held(sim), false);
        self.hold(sim, &first, Some(clock));
        sim.settle();
        let from = sim.clone();
        let next = self.levels(first, false);
        set(sim, self.pins, clock, true);
        sim.settle();
        self.hold(sim, &next, Some(clock));
        sim.settle();
        set(sim, self.pins, clock, false);
        sim.settle();
        let mut to = sim.clone();
        set(&mut to, self.pins, clock, true);
        to.settle();
        let known = |s: &Simulator| !s.levels().contains(&Level::Unknown);
        (known(&from) && known(&to)).then_some(Case { from, next, to })
    }

    fn clocked(&mut self, mut sim: Simulator, clock: usize, tries: usize) -> Result<Speed, String> {
        // By itself, it could take long until every register was written.
        if let Some(ram) = Ram::new(self.pins, &sim).filter(Ram::is_registers) {
            ram.fill(&mut sim, self.pins);
        }
        let cases: Vec<Case> = (0..tries)
            .filter_map(|_| self.case(&mut sim, clock))
            .collect();
        if cases.is_empty() {
            return Err(
                "Some of what it remembers can't be told, so there is nothing to \
                        measure. It may need a reset."
                    .into(),
            );
        }
        // How long everything takes if nothing is in a hurry.
        let (mut ready, mut quick, mut long) = (0, Time::MAX, 0);
        for case in &cases {
            let before = self.held(&case.from);
            self.timed.restart(&case.from);
            for net in &self.pins.inputs[clock].nets {
                self.timed.set(*net, true);
            }
            let settles = self.timed.run(Time::MAX);
            if let Some((at, _)) = self.last_output() {
                ready = ready.max(at);
                quick = quick.min(at);
            }
            let from = self.timed.now;
            for (i, level) in case.next.iter().enumerate() {
                if *level != before[i] && i != clock {
                    let nets = &self.pins.inputs[i].nets;
                    nets.iter().for_each(|n| self.timed.set(*n, *level));
                }
            }
            if !settles || !self.timed.run(Time::MAX) {
                return Err("It never settles, so there is nothing to measure.".into());
            }
            long = long.max(from).max(self.timed.now - from);
        }
        let later = if quick == Time::MAX { 0 } else { quick };
        let slow = 4 * (long + later) + time(1e-9);
        let mut least = 0;
        let mut slowest = None;
        for case in &cases {
            if self.ticks(case, clock, least, later, true) {
                continue;
            }
            if !self.ticks(case, clock, slow, later, true) {
                return Err(
                    "It goes wrong however slow the clock is. A signal gets from one \
                            register to the next before that has shut: a hold violation."
                        .into(),
                );
            }
            least = Self::search(least, slow, |t| self.ticks(case, clock, t, later, true));
            slowest = Some(case);
        }
        let path = slowest.map(|c| self.critical(c, clock, least, later));
        let (setup, hold) = self.windows(&cases, clock, slow);
        Ok(Speed {
            tried: cases.len(),
            ready: seconds(ready),
            path: path.unwrap_or_default(),
            clocked: Some(Clocked {
                period: seconds(least),
                setup,
                hold,
            }),
        })
    }

    /// The way of the signal that sets the shortest period: it arrives last at
    /// something that goes wrong if the clock is any quicker.
    fn critical(&mut self, case: &Case, clock: usize, period: Time, later: Time) -> Vec<Stop> {
        // Just too quick. Some times in between may work by chance.
        for i in 1..20 {
            if !self.ticks(case, clock, period.saturating_sub(i * CLOSE), later, true) {
                break;
            }
        }
        let got = self.timed.sim.levels().iter().zip(case.to.levels());
        let wrong: Vec<bool> = got.map(|(a, b)| b.bit().is_some() && a != b).collect();
        self.ticks(case, clock, period, later, false);
        let cone = self.timed.sim.follows(&self.pins.inputs[clock].nets);
        let fall = period / 2;
        // Whether a change had to wait for the clock to fall, and where.
        let waited = |change| {
            let all: Vec<_> = self.timed.led_to(change).collect();
            let mut pairs = all.windows(2);
            let after = pairs.find(|w| cone[w[1].net] && !cone[w[0].net] && w[1].at >= fall);
            after.map(|w| w[0].net)
        };
        let mut best: Option<(Time, usize)> = None;
        let mut seen = vec![false; cone.len()];
        let mut todo = self.timed.sim.beside(&wrong, Some(&cone));
        while let Some(net) = todo.pop() {
            let Some(change) = self.timed.last(net).filter(|_| !cone[net] && !seen[net]) else {
                continue;
            };
            seen[net] = true;
            if let Some(from) = waited(change) {
                // What waited for the clock there is what arrived before.
                let mut here = vec![false; cone.len()];
                here[from] = true;
                todo.extend(self.timed.sim.beside(&here, None));
            } else if best.is_none_or(|b| change.at > b.0) {
                best = Some((change.at, net));
            }
        }
        // Up to where it is when the clock ticks. It may go on for a while, through
        // what is shutting behind it.
        let mut path = best.map_or(Vec::new(), |(_, net)| self.path(net));
        path.retain(|s| s.at <= seconds(period));
        path
    }

    /// How long the inputs have to be still before and after a tick.
    #[allow(clippy::type_complexity)]
    fn windows(
        &mut self,
        cases: &[Case],
        clock: usize,
        slow: Time,
    ) -> (Option<(String, f64)>, Option<(String, f64)>) {
        let tick = slow / 2;
        let mut setup: Option<(usize, Time)> = None;
        let mut hold: Option<(usize, Time)> = None;
        let inputs = self.pins.inputs.len();
        for (case, i) in cases.iter().zip((0..inputs).cycle()) {
            if i == clock {
                continue;
            }
            let level = !self.held(&case.from)[i];
            let rise = |bench: &Self, sim: &mut Simulator| {
                set(sim, bench.pins, clock, true);
                sim.settle();
            };
            let mut early = case.from.clone();
            set(&mut early, self.pins, i, level);
            early.settle();
            rise(self, &mut early);
            let mut late = case.from.clone();
            rise(self, &mut late);
            set(&mut late, self.pins, i, level);
            late.settle();
            if early.levels() == late.levels() {
                continue;
            }
            // In both, a larger number is an easier one.
            let before = |bench: &mut Self, t: Time| {
                let mut all = [(slow - t, i, level), (tick, clock, true)];
                all.sort_by_key(|c| c.0);
                bench.try_out(&case.from, &all, &early)
            };
            let least = setup.map_or(0, |s| s.1);
            if !before(self, least) && before(self, slow) {
                setup = Some((i, Self::search(least, slow, |t| before(self, t))));
            }
            let after = |bench: &mut Self, t: Time| {
                let mut all = [(tick, clock, true), (t, i, level)];
                all.sort_by_key(|c| c.0);
                bench.try_out(&case.from, &all, &late)
            };
            let least = hold.map_or(0, |s| s.1);
            if !after(self, least) && after(self, slow) {
                hold = Some((i, Self::search(least, slow, |t| after(self, t))));
            }
        }
        // Both were counted from half a period away.
        let from_tick = |found: Option<(usize, Time)>| {
            found.map(|(i, t)| {
                let name = self.pins.inputs[i].name.clone();
                (name, seconds(t) - seconds(tick))
            })
        };
        (from_tick(setup), from_tick(hold))
    }
}

/// How much each output has to fill, in farads: about the input of a gate.
pub(crate) const LOAD: f64 = LOAD_FF * 1e-15;

#[cfg(test)]
mod tests {
    use super::*;

    fn circuit(name: &str) -> (Circuit, Technology) {
        let path = format!("{}/../../examples/{name}.iclp", env!("CARGO_MANIFEST_DIR"));
        let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
        let tech = iclp_tech::bundled(lib.technology().unwrap()).unwrap();
        let circuit = iclp_extract::circuit(&lib, lib.top_cells()[0], &tech);
        (circuit, tech)
    }

    fn example(name: &str) -> (Circuit, Speed) {
        let (circuit, tech) = circuit(name);
        let speed = Speed::new(&circuit, &tech).unwrap();
        (circuit, speed)
    }

    #[test]
    fn a_late_clock_is_a_hold_violation() {
        // The first latch of each flip-flop shuts long after the second opens.
        let (mut circuit, tech) = circuit("counter4");
        let sim = Simulator::new(&circuit, &tech);
        let pins = Pins::new(&circuit, &sim);
        let clock = &pins.inputs[pins.clock().unwrap()].nets;
        let follows = sim.follows(clock);
        let mut slow = 0;
        for t in &mut circuit.transistors {
            let ends = [t.source, t.drain];
            if clock.contains(&t.gate) && ends.iter().any(|n| follows[*n]) {
                t.length *= 30.0;
                slow += 1;
            }
        }
        assert!(slow > 0);
        let problem = Speed::new(&circuit, &tech).unwrap_err();
        assert!(problem.contains("hold violation"), "{problem}");
    }

    fn ends(circuit: &Circuit, speed: &Speed) -> [String; 2] {
        let path = &speed.path;
        assert!(path.windows(2).all(|w| w[0].at < w[1].at), "{path:?}");
        [path[0].net, path[path.len() - 1].net].map(|n| circuit.nets.name(n))
    }

    #[test]
    fn the_slowest_signal_of_an_adder_is_its_carry() {
        let (circuit, one) = example("full_adder");
        let (_, two) = example("adder2");
        assert!(one.clocked.is_none());
        assert!(two.ready > 1.3 * one.ready);
        let last = one.path[one.path.len() - 1];
        assert_eq!(last.at, one.ready);
        assert!(["S", "COUT"].contains(&&*ends(&circuit, &one)[1]));
    }

    #[test]
    fn a_counter_has_a_shortest_period() {
        let (circuit, speed) = example("counter4");
        let clocked = speed.clocked.as_ref().unwrap();
        // From one register to another, and early enough for the tick.
        let last = speed.path[speed.path.len() - 1].at;
        assert_eq!(ends(&circuit, &speed)[0], "CLK");
        assert!(last > speed.ready && last < clocked.period, "{speed:?}");
        assert!(
            speed
                .path
                .iter()
                .any(|s| circuit.nets.name(s.net).starts_with('Q'))
        );
        let (setup, hold) = (
            clocked.setup.as_ref().unwrap(),
            clocked.hold.as_ref().unwrap(),
        );
        assert_eq!((&*setup.0, &*hold.0), ("RST", "RST"));
        assert!(setup.1 > 0.0 && setup.1 + hold.1 > 0.0, "{clocked:?}");
    }
}
