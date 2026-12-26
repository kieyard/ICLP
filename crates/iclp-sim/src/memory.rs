// SPDX-License-Identifier: GPL-2.0-or-later
//! Tests circuits that remember, over many changes of their inputs.

use crate::{Formula, Level, Pins, Simulator};

/// How many clock cycles or changes to try, if the circuit is small enough.
const MOST: usize = 200;
/// How many to try in any case.
const LEAST: usize = 24;
/// The most work for one test: changes times transistors.
const MOST_WORK: usize = 500_000;

/// When a wire takes on something new.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    /// When this input goes from 0 to 1, as in a flip-flop.
    Rises(String),
    /// All the time that this is 1, as in a latch.
    While(Formula),
}

/// What a wire takes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// A formula of the other wires as they are at that moment.
    Formula(Formula),
    /// The number that is there now, and this much more. It starts at 0 again
    /// when the reset is 1.
    Count {
        /// How much more.
        by: u64,
        /// The name of the reset.
        reset: String,
    },
}

/// What a wire should remember, or a number of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    /// The name of the wire.
    pub wire: String,
    /// How many there are. If so, they are Q0, Q1 and so on, and a D in the
    /// formula is D0 for Q0, unless there is one D for all.
    pub bits: Option<usize>,
    /// When it changes.
    pub when: When,
    /// What to.
    pub next: Next,
}

/// A circuit under test.
struct Bench<'a> {
    sim: Simulator,
    pins: &'a Pins,
    state: u64,
}

impl Bench<'_> {
    fn level(&self, name: &str) -> Option<Level> {
        let mut all = self.pins.inputs.iter().chain(&self.pins.outputs);
        let pin = all.find(|p| p.name.eq_ignore_ascii_case(name))?;
        Some(self.sim.pin_level(pin))
    }

    /// The level of a wire, or of its bit with this number.
    fn bit(&self, name: &str, i: usize) -> Option<Level> {
        let one = self.level(name);
        one.or_else(|| self.level(&format!("{name}{i}")))
    }

    fn known(&self, formula: &Formula, i: usize) -> Option<bool> {
        formula.known(&|name| self.bit(name, i)?.bit())
    }

    fn set(&mut self, input: usize, level: bool) {
        for net in &self.pins.inputs[input].nets {
            self.sim.set(*net, Some(level));
        }
    }

    /// The xorshift generator by George Marsaglia, which always starts the same.
    fn random(&mut self) -> u64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.state >> 20
    }

    /// The inputs in words, without the clock, if there aren't too many.
    fn inputs(&self, clock: Option<usize>) -> String {
        let all = self.pins.inputs.iter().enumerate();
        let all = all.filter(|(i, _)| Some(*i) != clock);
        let all: Vec<String> = all
            .map(|(_, p)| format!("{} = {}", p.name, self.sim.pin_level(p).symbol()))
            .collect();
        match all.len() {
            1..=5 => format!("With {}, ", all.join(", ")),
            _ => String::new(),
        }
    }
}

impl Memory {
    /// Tries many changes of the inputs. `start` is the circuit with nothing on
    /// them. The error says what went wrong first.
    pub fn test(&self, start: &Simulator, pins: &Pins, transistors: usize) -> Result<(), String> {
        let mut bench = Bench {
            sim: start.clone(),
            pins,
            state: 0x2545_F491_4F6C_DD1D,
        };
        self.has_wires(&bench)?;
        for i in 0..pins.inputs.len() {
            bench.set(i, false);
        }
        bench.sim.settle();
        let times = (MOST_WORK / transistors.max(1)).clamp(LEAST, MOST);
        let known = match &self.when {
            When::Rises(clock) => {
                let mut all = pins.inputs.iter();
                let clock = all.position(|p| p.name.eq_ignore_ascii_case(clock));
                let clock = clock.ok_or("The clock has to be an input.")?;
                self.clocked(&mut bench, clock, times / 4)?
            }
            When::While(open) => self.held(&mut bench, open, times)?,
        };
        match known {
            true => Ok(()),
            false => Err(format!("{} never gets a level that is certain.", self.wire)),
        }
    }

    fn has_wires(&self, bench: &Bench) -> Result<(), String> {
        let bits = self.bits.unwrap_or(1);
        let has = |name: &str| match self.bits {
            None => bench.level(name).is_some(),
            Some(_) => (0..bits).all(|i| bench.bit(name, i).is_some()),
        };
        let mut names = vec![self.wire.clone()];
        let mut formulas = Vec::new();
        match &self.when {
            When::Rises(clock) => names.push(clock.clone()),
            When::While(open) => formulas.push(open),
        }
        match &self.next {
            Next::Formula(f) => formulas.push(f),
            Next::Count { reset, .. } => names.push(reset.clone()),
        }
        formulas.iter().for_each(|f| f.names(&mut names));
        match names.iter().find(|n| !has(n)) {
            Some(name) => Err(format!("There is no pin called {name} yet.")),
            None => Ok(()),
        }
    }

    /// What each bit should become, as far as that can be told.
    fn wanted(&self, bench: &Bench) -> Vec<Option<bool>> {
        let bits = self.bits.unwrap_or(1);
        match &self.next {
            Next::Formula(f) => (0..bits).map(|i| bench.known(f, i)).collect(),
            Next::Count { by, reset } => match bench.bit(reset, 0).and_then(Level::bit) {
                Some(true) => vec![Some(false); bits],
                Some(false) => {
                    // The carry isn't known beyond a bit that isn't.
                    let mut carry = Some(0);
                    let add = |i: usize| {
                        let now = bench.bit(&self.wire, i)?.bit()?;
                        let sum = u64::from(now) + (by.checked_shr(i as u32).unwrap_or(0) & 1);
                        let sum = sum + carry?;
                        carry = Some(sum >> 1);
                        Some(sum & 1 == 1)
                    };
                    let mut add = add;
                    (0..bits).map(&mut add).collect()
                }
                None => vec![None; bits],
            },
        }
    }

    /// Compares the wire with what it should be.
    fn compare(&self, bench: &Bench, want: &[Option<bool>], why: &str) -> Result<(), String> {
        for (i, want) in want.iter().enumerate() {
            let got = bench.bit(&self.wire, i).unwrap_or(Level::Unknown);
            let Some(want) = want.filter(|w| got.bit() != Some(*w)) else {
                continue;
            };
            let name = match self.bits {
                Some(_) => format!("{}{i}", self.wire),
                None => self.wire.clone(),
            };
            let (want, got) = (u8::from(want), got.symbol());
            return Err(format!("{why}{name} should be {want}, but it is {got}."));
        }
        Ok(())
    }

    /// Changes every input but the clock.
    fn shuffle(&self, bench: &mut Bench, clock: usize) {
        for i in (0..bench.pins.inputs.len()).filter(|i| *i != clock) {
            let random = bench.random();
            let level = match &self.next {
                // Otherwise it would never count far.
                Next::Count { reset, .. }
                    if bench.pins.inputs[i].name.eq_ignore_ascii_case(reset) =>
                {
                    random.is_multiple_of(16)
                }
                _ => random % 2 == 1,
            };
            bench.set(i, level);
        }
        bench.sim.settle();
    }

    /// Tries clock cycles. Returns whether it was ever certain what should be
    /// there.
    fn clocked(&self, bench: &mut Bench, clock: usize, times: usize) -> Result<bool, String> {
        let mut stored = vec![None; self.bits.unwrap_or(1)];
        let mut known = false;
        for time in 0..times {
            self.shuffle(bench, clock);
            if let (0, Next::Count { reset, .. }) = (time, &self.next) {
                let mut all = bench.pins.inputs.iter();
                if let Some(i) = all.position(|p| p.name.eq_ignore_ascii_case(reset)) {
                    bench.set(i, true);
                    bench.sim.settle();
                }
            }
            let what = "The inputs changed while the clock was 0, which shouldn't matter: ";
            self.compare(bench, &stored, what)?;
            stored = self.wanted(bench);
            known |= !stored.contains(&None);
            let given = bench.inputs(Some(clock));
            bench.set(clock, true);
            bench.sim.settle();
            self.compare(bench, &stored, &format!("{given}after the clock rises, "))
                .map_err(capital)?;
            self.shuffle(bench, clock);
            let what = "The inputs changed while the clock was 1, which shouldn't matter: ";
            self.compare(bench, &stored, what)?;
            bench.set(clock, false);
            bench.sim.settle();
            self.compare(bench, &stored, "After the clock falls, ")?;
        }
        Ok(known)
    }

    /// Changes one input at a time.
    fn held(&self, bench: &mut Bench, open: &Formula, times: usize) -> Result<bool, String> {
        let bits = self.bits.unwrap_or(1);
        let mut stored = vec![None; bits];
        let mut known = false;
        for _ in 0..times {
            let inputs = bench.pins.inputs.len().max(1);
            let i = bench.random() as usize % inputs;
            if let Some(pin) = bench.pins.inputs.get(i) {
                let level = bench.sim.held(pin.nets[0]).unwrap_or(false);
                bench.set(i, !level);
                bench.sim.settle();
            }
            let next = self.wanted(bench);
            let mut holds = false;
            for (i, stored) in stored.iter_mut().enumerate() {
                match bench.known(open, i) {
                    Some(true) => *stored = next[i],
                    Some(false) => holds = true,
                    None => *stored = None,
                }
            }
            known |= !stored.contains(&None);
            let given = bench.inputs(None);
            let why = if holds {
                "and going by what came before, "
            } else {
                ""
            };
            self.compare(bench, &stored, &format!("{given}{why}"))
                .map_err(capital)?;
        }
        Ok(known)
    }
}

/// Starts a sentence with a capital letter.
fn capital(text: String) -> String {
    let mut rest = text.chars();
    match rest.next() {
        Some(first) => first.to_uppercase().chain(rest).collect(),
        None => text,
    }
}
