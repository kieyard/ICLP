// SPDX-License-Identifier: GPL-2.0-or-later
use crate::adder::{Random, bus, low};
use crate::{Pin, Pins, Simulator};

/// The most times to write and read.
const MOST: usize = 256;
/// The most work for one test: writing and reading, times transistors.
const MOST_WORK: usize = 2_000_000;
/// The most mistakes to describe.
const MOST_WRONG: usize = 8;

/// A pin, by its place in [`Pins::inputs`] or [`Pins::outputs`].
type Place = usize;

/// The pins of a memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ram {
    /// A single memory cell, with the word line WL. Its bit lines are BL, and BLB
    /// for the opposite. To write, they are held. To read, they are let go.
    Cell {
        /// The wires of BL and BLB.
        bit_lines: [Vec<usize>; 2],
        /// The place of WL in the inputs.
        word_line: Place,
        /// The wires inside that hold the bit, and the opposite.
        inside: [usize; 2],
    },
    /// A memory with an address on A0, A1 and so on. While the clock CLK is 1, it
    /// writes D if WE is 1, and otherwise Q is what it holds.
    Words {
        /// The address, from bit 0.
        address: Vec<Place>,
        /// What is written, from bit 0.
        data: Vec<Place>,
        /// WE.
        write: Place,
        /// CLK.
        clock: Place,
        /// What is read, from bit 0, by place in the outputs.
        out: Vec<Place>,
    },
}

/// What a test found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    /// How often something was written.
    pub written: usize,
    /// How often something was read.
    pub read: usize,
    /// How often that was wrong.
    pub wrong: usize,
    /// The first few times, in words.
    pub examples: Vec<String>,
}

/// A memory under test, with what it should hold.
struct Bench<'a> {
    ram: &'a Ram,
    pins: &'a Pins,
    sim: Simulator,
    words: Vec<Option<u64>>,
    out: Stored,
}

impl Ram {
    /// Finds the pins. `None` if these are the pins of something else.
    pub fn new(pins: &Pins, sim: &Simulator) -> Option<Ram> {
        let place = |all: &[Pin], name: &str| {
            let mut all = all.iter();
            all.position(|p| p.name.eq_ignore_ascii_case(name))
        };
        let input = |name: &str| place(&pins.inputs, name);
        if let (Some(word_line), 1) = (input("WL"), pins.inputs.len()) {
            let line = |name: &str| {
                let nets = &pins.outputs[place(&pins.outputs, name)?].nets;
                nets.iter()
                    .all(|n| sim.is_bit_line(*n))
                    .then(|| nets.clone())
            };
            let bit_lines = [line("BL")?, line("BLB")?];
            let inside = bit_lines.each_ref().map(|l| {
                let access = sim.ends_on(l[0])[0];
                sim.other_end(access, l[0])
            });
            return Some(Ram::Cell {
                bit_lines,
                word_line,
                inside,
            });
        }
        let (address, data) = (bus(&pins.inputs, "A"), bus(&pins.inputs, "D"));
        let out = bus(&pins.outputs, "Q");
        let fits = (1..=10).contains(&address.len())
            && (1..=64).contains(&data.len())
            && out.len() == data.len()
            // Another input would leave its answers open.
            && pins.inputs.len() == address.len() + data.len() + 2;
        fits.then_some(Ram::Words {
            write: input("WE")?,
            clock: input("CLK")?,
            address,
            data,
            out,
        })
    }

    /// How many words it holds.
    pub fn words(&self) -> usize {
        match self {
            Ram::Cell { .. } => 1,
            Ram::Words { address, .. } => 1 << address.len(),
        }
    }

    /// How many bits each word has.
    pub fn bits(&self) -> usize {
        match self {
            Ram::Cell { .. } => 1,
            Ram::Words { data, .. } => data.len(),
        }
    }

    /// Writes to every word and reads them all back, twice, and then goes on in a
    /// random order. `start` is the circuit with nothing on its inputs.
    pub fn test(&self, start: &Simulator, pins: &Pins, transistors: usize) -> Stored {
        self.run(start, pins, transistors, MOST_WRONG)
    }

    /// Whether everything is right. This is quick for a circuit that is only half
    /// done.
    pub fn is_right(&self, start: &Simulator, pins: &Pins, transistors: usize) -> bool {
        self.run(start, pins, transistors, 1).wrong == 0
    }

    fn run(&self, start: &Simulator, pins: &Pins, transistors: usize, most: usize) -> Stored {
        let (words, max) = (self.words() as u64, low(self.bits()));
        let mut bench = Bench {
            ram: self,
            pins,
            sim: start.clone(),
            words: vec![None; self.words()],
            out: Stored {
                written: 0,
                read: 0,
                wrong: 0,
                examples: Vec::new(),
            },
        };
        for i in 0..pins.inputs.len() {
            bench.set(i, false);
        }
        bench.sim.settle();
        let mut random = Random::new();
        for flip in [0, max] {
            // Different in every word, so that a mixed up address shows.
            let numbers: Vec<u64> = (0..words)
                .map(|w| (w ^ random.next() << words.ilog2() ^ flip) & max)
                .collect();
            for (w, n) in numbers.iter().enumerate() {
                bench.write(w, *n);
            }
            for w in 0..words as usize {
                bench.read(w);
            }
            if bench.out.wrong >= most {
                return bench.out;
            }
        }
        for _ in 0..(MOST_WORK / transistors.max(1)).min(MOST) {
            let (what, word) = (random.next(), (random.next() % words) as usize);
            match what % 2 {
                0 => bench.write(word, random.next() & max),
                _ => bench.read(word),
            }
            if bench.out.wrong >= most {
                break;
            }
        }
        bench.out
    }
}

impl Bench<'_> {
    fn set(&mut self, input: Place, level: bool) {
        for net in &self.pins.inputs[input].nets {
            self.sim.set(*net, Some(level));
        }
    }

    fn set_number(&mut self, places: &[Place], number: u64) {
        for (i, place) in places.iter().enumerate() {
            self.set(*place, number >> i & 1 == 1);
        }
    }

    fn hold(&mut self, lines: &[Vec<usize>; 2], level: Option<bool>) {
        for (line, opposite) in lines.iter().zip([false, true]) {
            for net in line {
                self.sim.set(*net, level.map(|l| l != opposite));
            }
        }
    }

    fn write(&mut self, word: usize, number: u64) {
        let ram = self.ram;
        match ram {
            Ram::Cell {
                bit_lines,
                word_line,
                ..
            } => {
                self.hold(bit_lines, Some(number == 1));
                self.sim.settle();
                self.set(*word_line, true);
                self.sim.settle();
                self.set(*word_line, false);
                self.sim.settle();
                // Whatever the bit lines do now, the cell shouldn't care.
                self.hold(bit_lines, Some(number != 1));
                self.sim.settle();
            }
            Ram::Words {
                address,
                data,
                write,
                clock,
                ..
            } => {
                self.set_number(address, word as u64);
                self.set_number(data, number);
                self.set(*write, true);
                self.sim.settle();
                self.set(*clock, true);
                self.sim.settle();
                self.set(*clock, false);
                self.sim.settle();
                // To see that it no longer matters what is on D.
                self.set(*write, false);
                self.set_number(data, !number);
                self.sim.settle();
            }
        }
        self.words[word] = Some(number);
        self.out.written += 1;
    }

    fn read(&mut self, word: usize) {
        let ram = self.ram;
        let bits: Vec<Option<bool>> = match ram {
            Ram::Cell {
                bit_lines,
                word_line,
                ..
            } => {
                // Both lines start at 1, and a careless cell loses its 0 to that.
                for net in bit_lines.iter().flatten() {
                    self.sim.set(*net, Some(true));
                }
                self.set(*word_line, true);
                self.sim.settle();
                self.hold(bit_lines, None);
                self.sim.settle();
                let [line, opposite] = [0, 1].map(|i| self.sim.level(bit_lines[i][0]).bit());
                self.set(*word_line, false);
                self.sim.settle();
                vec![line.filter(|l| opposite == Some(!l))]
            }
            Ram::Words {
                address,
                clock,
                out,
                ..
            } => {
                self.set_number(address, word as u64);
                self.sim.settle();
                self.set(*clock, true);
                self.sim.settle();
                let level = |place: &Place| self.sim.pin_level(&self.pins.outputs[*place]).bit();
                let bits = out.iter().map(level).collect();
                self.set(*clock, false);
                self.sim.settle();
                bits
            }
        };
        self.out.read += 1;
        let Some(want) = self.words[word] else {
            return;
        };
        let bits_in_order = bits.iter().enumerate();
        let got: Option<u64> = bits_in_order
            .map(|(i, b)| b.map(|b| u64::from(b) << i))
            .sum();
        if got == Some(want) {
            return;
        }
        self.out.wrong += 1;
        if self.out.examples.len() < MOST_WRONG {
            let hex = |n: u64| match bits.len() {
                1 => n.to_string(),
                n_bits => format!("0x{n:0wide$X}", wide = n_bits.div_ceil(4)),
            };
            let place = match ram {
                Ram::Cell { .. } => "The cell".to_owned(),
                Ram::Words { .. } => format!("Word {word}"),
            };
            let got = got.map_or("isn't certain".to_owned(), |g| {
                format!("reads as {}", hex(g))
            });
            let text = format!("{place} {got}, but should be {}", hex(want));
            self.out.examples.push(text);
        }
    }
}
