// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Formula, GateSim, Level, Simulator};
use iclp_extract::Circuit;
use std::ops::RangeInclusive;

/// The most inputs to try every combination of: more than 1000 rows help nobody.
pub const MOST_INPUTS: usize = 10;
/// The most work for one table: rows times transistors. This takes about 40 ms,
/// so that a table can keep up with the drawing.
const MOST_WORK: usize = 200_000;

/// A signal that goes in or out of a cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// Its name.
    pub name: String,
    /// Its wires. There can be several, if they are joined outside the cell.
    pub nets: Vec<usize>,
}

impl Pin {
    /// The name and the number at its end, if it has one.
    fn split(&self) -> (&str, Option<u32>) {
        let name = self.name.trim_end_matches(|c: char| c.is_ascii_digit());
        let digits = &self.name[name.len()..];
        // A01 isn't another way to write A1.
        let plain = digits == "0" || !digits.starts_with('0');
        match digits.parse() {
            Ok(n) if plain && !name.is_empty() => (name, Some(n)),
            _ => (&self.name, None),
        }
    }

    fn order(&self) -> (&str, Option<u32>, &str) {
        let (name, number) = self.split();
        (name, number, &self.name)
    }
}

/// Wires that make up a number together, such as A0 to A7.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bus {
    /// The name that they share.
    pub name: String,
    /// Their places in the list of pins, from the lowest bit.
    pub pins: Vec<usize>,
}

impl Bus {
    /// Finds the numbers in a list of pins, which is in the order of [`Pins`].
    /// Fewer than four wires are easier to read one by one.
    pub fn all(pins: &[Pin]) -> Vec<Bus> {
        Bus::with_bits(pins, 4..=48)
    }

    /// The same for numbers with this many bits, of up to 64.
    pub fn with_bits(pins: &[Pin], wanted: RangeInclusive<usize>) -> Vec<Bus> {
        let mut out: Vec<Bus> = Vec::new();
        let mut start = 0;
        for group in pins.chunk_by(|a, b| a.split().0 == b.split().0) {
            let here = start..start + group.len();
            start = here.end;
            // A wire called just A isn't one of the bits.
            let first = usize::from(group[0].split().1.is_none());
            let bits = group.len() - first;
            let numbers = group[first..].iter().map(|p| p.split().1);
            if numbers.eq((0..).map(Some).take(bits)) && wanted.contains(&bits) {
                out.push(Bus {
                    name: group[0].split().0.to_owned(),
                    pins: here.skip(first).collect(),
                });
            }
        }
        out
    }

    /// The number that is on it, if every wire is 0 or 1.
    pub fn number(&self, level: impl Fn(usize) -> Option<bool>) -> Option<u64> {
        let bits = self.pins.iter().enumerate();
        bits.map(|(i, p)| Some(u64::from(level(*p)?) << i)).sum()
    }

    /// Writes a number the way it is easiest to read: in hexadecimal if there
    /// are many wires.
    pub fn text(&self, number: u64) -> String {
        match self.pins.len() {
            0..=8 => number.to_string(),
            bits => format!("0x{number:0w$X}", w = bits.div_ceil(4)),
        }
    }
}

/// The pins of a cell, without its supplies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pins {
    /// Named wires that nothing in the cell drives.
    pub inputs: Vec<Pin>,
    /// The other pins.
    pub outputs: Vec<Pin>,
}

impl Pins {
    /// Finds the pins, in alphabetical order, and with A2 before A10.
    pub fn new(circuit: &Circuit, sim: &Simulator) -> Pins {
        let mut out = Pins::default();
        for (i, net) in circuit.nets.iter().enumerate() {
            let Some(name) = net.names.first().filter(|_| !sim.is_supply(i)) else {
                continue;
            };
            let is_pin = |l: &iclp_db::LabelId| circuit.nets.label(*l).is_some_and(|l| l.pin);
            let list = if sim.is_input(i) {
                &mut out.inputs
            } else if net.labels.iter().any(is_pin) {
                &mut out.outputs
            } else {
                continue;
            };
            match list.iter_mut().find(|p| p.name == *name) {
                Some(pin) => pin.nets.push(i),
                None => list.push(Pin {
                    name: name.clone(),
                    nets: vec![i],
                }),
            }
        }
        // A wire in several parts is an output if any part is driven.
        let outputs = &mut out.outputs;
        out.inputs.retain(|p| {
            let twin = outputs.iter_mut().find(|o| o.name == p.name);
            twin.map(|o| o.nets.extend(&p.nets)).is_none()
        });
        Pins::sorted(out.inputs, out.outputs)
    }

    /// Pins that are known already, in the same order as in [`new`](Self::new).
    pub fn sorted(mut inputs: Vec<Pin>, mut outputs: Vec<Pin>) -> Pins {
        inputs.sort_by(|a, b| a.order().cmp(&b.order()));
        outputs.sort_by(|a, b| a.order().cmp(&b.order()));
        Pins { inputs, outputs }
    }

    /// The pins that have a level from outside: the inputs, and bit lines, which
    /// also give one when they are let go.
    pub fn from_outside(&self, sim: &Simulator) -> Vec<&Pin> {
        let both = |p: &&Pin| p.nets.iter().all(|n| sim.is_bit_line(*n));
        let lines = self.outputs.iter().filter(both);
        self.inputs.iter().chain(lines).collect()
    }

    /// The place in [`inputs`](Self::inputs) of the clock: the one called CLK,
    /// CK, CP or CLOCK.
    pub fn clock(&self) -> Option<usize> {
        self.inputs.iter().position(|p| Pins::is_clock(&p.name))
    }

    pub(crate) fn is_clock(name: &str) -> bool {
        let names = ["CLK", "CK", "CP", "CLOCK"];
        names.iter().any(|n| name.eq_ignore_ascii_case(n))
    }
}

/// One combination of inputs and what comes out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// In the order of [`Pins::inputs`].
    pub inputs: Vec<bool>,
    /// In the order of [`Pins::outputs`].
    pub outputs: Vec<Level>,
}

/// What a cell does for every combination of its inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TruthTable {
    /// The signals at the top of the columns.
    pub pins: Pins,
    /// The rows, counting up in binary with the first input as the highest bit.
    pub rows: Vec<Row>,
}

impl TruthTable {
    /// Tries every combination of the inputs. Each row starts afresh, so where
    /// a cell remembers something from before, the table shows X.
    pub fn new(circuit: &Circuit, tech: &iclp_tech::Technology) -> Result<TruthTable, String> {
        let start = Simulator::new(circuit, tech);
        let pins = Pins::new(circuit, &start);
        TruthTable::of(&start, pins, circuit.transistors.len())
    }

    /// The same for a circuit that is ready to be simulated, with this many
    /// transistors.
    pub fn of<S: Settles>(start: &S, pins: Pins, transistors: usize) -> Result<TruthTable, String> {
        let n = pins.inputs.len();
        if n == 0 {
            return Err(
                "There are no inputs yet. An input is a wire with a name that goes to \
                        a transistor's gate, and nowhere else."
                    .into(),
            );
        }
        if pins.outputs.is_empty() {
            return Err(
                "There are no outputs yet. Name the wire you want to see, and tick \
                        that it is a pin."
                    .into(),
            );
        }
        if n > MOST_INPUTS {
            return Err(format!(
                "This cell has {n} inputs. That is too many to try every combination."
            ));
        }
        if transistors << n > MOST_WORK {
            return Err("This cell is too big to try every combination of its inputs.".into());
        }
        let rows = (0..1usize << n).map(|bits| {
            let inputs: Vec<bool> = (0..n).rev().map(|i| bits >> i & 1 == 1).collect();
            let mut sim = start.clone();
            for (pin, level) in pins.inputs.iter().zip(&inputs) {
                for net in &pin.nets {
                    sim.set(*net, Some(*level));
                }
            }
            sim.settle();
            Row {
                inputs,
                outputs: pins.outputs.iter().map(|p| sim.see(p)).collect(),
            }
        });
        Ok(TruthTable {
            rows: rows.collect(),
            pins,
        })
    }

    /// The names over the columns, as plain text in line with [`line`](Self::line).
    pub fn header(&self) -> String {
        let names = |pins: &[Pin]| -> String {
            let names: Vec<&str> = pins.iter().map(|p| p.name.as_str()).collect();
            names.join(" ")
        };
        format!(
            "{} | {}",
            names(&self.pins.inputs),
            names(&self.pins.outputs)
        )
    }

    /// A row as plain text.
    pub fn line(&self, row: usize) -> String {
        let row = &self.rows[row];
        let cell = |p: &Pin, text: &str| format!("{text:<w$}", w = p.name.chars().count());
        let inputs = self.pins.inputs.iter().zip(&row.inputs);
        let inputs: Vec<String> = inputs
            .map(|(p, b)| cell(p, if *b { "1" } else { "0" }))
            .collect();
        let outputs = self.pins.outputs.iter().zip(&row.outputs);
        let outputs: Vec<String> = outputs.map(|(p, l)| cell(p, l.symbol())).collect();
        format!("{} | {}", inputs.join(" "), outputs.join(" "))
    }

    /// The name of the gate that makes this output, if it is a well-known one.
    pub fn gate(&self, output: usize) -> Option<&'static str> {
        let count = |r: &Row| r.inputs.iter().filter(|b| **b).count();
        let n = self.pins.inputs.len();
        let is = |f: &dyn Fn(usize) -> bool| {
            let mut rows = self.rows.iter();
            rows.all(|r| r.outputs[output].bit() == Some(f(count(r))))
        };
        if n == 1 {
            return [("NOT", false), ("buffer", true)]
                .into_iter()
                .find(|(_, same)| is(&|ones| (ones == 1) == *same))
                .map(|g| g.0);
        }
        let gates: [(&str, &dyn Fn(usize) -> bool); 7] = [
            ("AND", &|ones| ones == n),
            ("NAND", &|ones| ones != n),
            ("OR", &|ones| ones > 0),
            ("NOR", &|ones| ones == 0),
            ("XOR", &|ones| ones % 2 == 1),
            ("XNOR", &|ones| ones % 2 == 0),
            ("majority", &|ones| n % 2 == 1 && 2 * ones > n),
        ];
        gates.into_iter().find(|(_, f)| is(f)).map(|g| g.0)
    }

    /// What an output should be in each row, by a formula of the inputs.
    pub fn expected(&self, formula: &Formula) -> Result<Vec<bool>, String> {
        let inputs = &self.pins.inputs;
        let value = |r: &Row| {
            formula.value(&|name| {
                let same = |p: &Pin| p.name.eq_ignore_ascii_case(name);
                Some(r.inputs[inputs.iter().position(same)?])
            })
        };
        let rows: Result<Vec<bool>, String> = self.rows.iter().map(value).collect();
        rows.map_err(|name| format!("there is no input called {name}"))
    }
}

impl Simulator {
    /// The level of a pin. If it is in several parts, one that is driven.
    pub fn pin_level(&self, pin: &Pin) -> Level {
        join_levels(pin.nets.iter().map(|n| self.level(*n)))
    }
}

/// A circuit whose inputs can be set, to see what comes out: one of switches, or
/// one of whole gates.
pub trait Settles: Clone {
    /// Sets a wire from outside.
    fn set(&mut self, net: usize, level: Option<bool>);
    /// Waits until nothing changes any more.
    fn settle(&mut self);
    /// The level of a pin.
    fn see(&self, pin: &Pin) -> Level;
}

impl Settles for Simulator {
    fn set(&mut self, net: usize, level: Option<bool>) {
        self.set(net, level);
    }

    fn settle(&mut self) {
        self.settle();
    }

    fn see(&self, pin: &Pin) -> Level {
        self.pin_level(pin)
    }
}

impl Settles for GateSim {
    fn set(&mut self, net: usize, level: Option<bool>) {
        self.set(net, level);
    }

    fn settle(&mut self) {
        // Wires that never come to rest have a wrong level or none, in any case.
        self.settle();
    }

    fn see(&self, pin: &Pin) -> Level {
        let level = |n: &usize| self.level(*n).unwrap_or(Level::Unknown);
        join_levels(pin.nets.iter().map(level))
    }
}

/// The level of a signal that is in several parts, which are joined somewhere
/// else. Parts that float don't matter, if there is another.
pub fn join_levels(levels: impl IntoIterator<Item = Level>) -> Level {
    let both = |a, b| match (a, b) {
        (Level::Floating, l) | (l, Level::Floating) => l,
        (a, b) if a == b => a,
        (Level::Unknown, _) | (_, Level::Unknown) => Level::Unknown,
        _ => Level::Fight,
    };
    levels.into_iter().fold(Level::Floating, both)
}
