// SPDX-License-Identifier: GPL-2.0-or-later
//! Tests shifters and ALUs, which have far too many inputs to try every
//! combination.

use crate::adder::{Random, bus, low};
use crate::{Level, Pin, Pins, Simulator};

/// How many calculations with random numbers to try, if the circuit is small.
const RANDOM: usize = 300;
/// The most work for those: calculations times transistors.
const MOST_WORK: usize = 400_000;
/// The most wrong calculations to keep.
const MOST_WRONG: usize = 20;

/// What an ALU can work out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// A + B
    Add,
    /// A − B
    Sub,
    /// A moved to the left by B places.
    Left,
    /// 1 if A is less than B, for numbers that can be below zero.
    Less,
    /// The same for numbers that can't.
    LessUnsigned,
    /// XOR, bit by bit.
    Xor,
    /// A moved to the right by B places.
    Right,
    /// The same, with copies of the highest bit coming in.
    RightSigned,
    /// OR, bit by bit.
    Or,
    /// AND, bit by bit.
    And,
}

impl Op {
    /// All of them, in the order of [`Op::function`].
    pub const ALL: [Op; 10] = [
        Op::Add,
        Op::Sub,
        Op::Left,
        Op::Less,
        Op::LessUnsigned,
        Op::Xor,
        Op::Right,
        Op::RightSigned,
        Op::Or,
        Op::And,
    ];

    /// What goes in at F2, F1 and F0, as a number, and at ALT. These are the
    /// numbers that RISC-V instructions have for it.
    pub fn function(self) -> (u8, bool) {
        match self {
            Op::Add => (0, false),
            Op::Sub => (0, true),
            Op::Left => (1, false),
            Op::Less => (2, false),
            Op::LessUnsigned => (3, false),
            Op::Xor => (4, false),
            Op::Right => (5, false),
            Op::RightSigned => (5, true),
            Op::Or => (6, false),
            Op::And => (7, false),
        }
    }

    fn is_shift(self) -> bool {
        matches!(self, Op::Left | Op::Right | Op::RightSigned)
    }

    /// The answer, for numbers of `bits` bits.
    pub fn of(self, a: u64, b: u64, bits: usize) -> u64 {
        // As a number that is below zero if its highest bit is 1.
        let signed = |n: u64| (n << (64 - bits)) as i64 >> (64 - bits);
        let by = b & (bits as u64 - 1);
        let out = match self {
            Op::Add => a.wrapping_add(b),
            Op::Sub => a.wrapping_sub(b),
            Op::Left => a << by,
            Op::Less => u64::from(signed(a) < signed(b)),
            Op::LessUnsigned => u64::from(a < b),
            Op::Xor => a ^ b,
            Op::Right => a >> by,
            Op::RightSigned => (signed(a) >> by) as u64,
            Op::Or => a | b,
            Op::And => a & b,
        };
        out & low(bits)
    }
}

/// The pins of a shifter or an ALU, with the result on Y0, Y1 and so on.
///
/// A shifter moves A0, A1 and so on by the number on N0, N1 and so on, to the
/// right if RIGHT is 1. With ARITH, copies of the highest bit come in.
///
/// An ALU has the numbers A and B, and what to do on F2, F1, F0 and ALT, in the
/// way of [`Op::function`]. ZERO tells whether A − B is 0, and LT whether A is
/// less than B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alu {
    /// Places in [`Pins::inputs`], from bit 0. For a shifter, `b` is N.
    a: Vec<usize>,
    b: Vec<usize>,
    /// F0, F1 and F2, or RIGHT alone.
    function: Vec<usize>,
    /// ALT or ARITH.
    alt: usize,
    /// Places in [`Pins::outputs`].
    y: Vec<usize>,
    zero: Option<usize>,
    less: Option<usize>,
}

/// A calculation that came out wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    /// What went wrong, in words.
    pub text: String,
    /// The level of every input, in the order of [`Pins::inputs`].
    pub inputs: Vec<bool>,
}

/// What a test found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calculated {
    /// How many calculations were tried.
    pub tried: usize,
    /// How many were wrong.
    pub wrong: usize,
    /// The first few that were wrong.
    pub examples: Vec<Mistake>,
}

/// What to do with which A and B.
type Calculation = (Op, u64, u64);

/// How many calculations with random numbers to try.
fn random(transistors: usize) -> usize {
    (MOST_WORK / transistors.max(1)).min(RANDOM)
}

impl Alu {
    /// Finds the pins. `None` if these are the pins of something else.
    pub fn new(pins: &Pins) -> Option<Alu> {
        let find = |all: &[Pin], name: &str| {
            let mut all = all.iter();
            all.position(|p| p.name.eq_ignore_ascii_case(name))
        };
        let input = |name: &str| find(&pins.inputs, name);
        let a = bus(&pins.inputs, "A");
        let bits = a.len();
        if !bits.is_power_of_two() || !(4..=64).contains(&bits) {
            return None;
        }
        let is_shifter = input("RIGHT").is_some();
        let (b, wide, function, alt) = if is_shifter {
            let wide = bits.ilog2() as usize;
            (bus(&pins.inputs, "N"), wide, &["RIGHT"][..], "ARITH")
        } else {
            (bus(&pins.inputs, "B"), bits, &["F0", "F1", "F2"][..], "ALT")
        };
        let out = Alu {
            function: function.iter().map(|n| input(n)).collect::<Option<_>>()?,
            alt: input(alt)?,
            y: bus(&pins.outputs, "Y"),
            zero: find(&pins.outputs, "ZERO"),
            less: find(&pins.outputs, "LT"),
            a,
            b,
        };
        let fits = out.b.len() == wide
            && out.y.len() == bits
            // Another input would leave its answers open.
            && pins.inputs.len() == bits + wide + out.function.len() + 1;
        fits.then_some(out)
    }

    /// How many bits the numbers have.
    pub fn bits(&self) -> usize {
        self.a.len()
    }

    /// Whether it only shifts.
    pub fn is_shifter(&self) -> bool {
        self.function.len() == 1
    }

    /// What it can work out.
    pub fn ops(&self) -> impl Iterator<Item = Op> + use<> {
        let shifter = self.is_shifter();
        let all = Op::ALL.into_iter();
        all.filter(move |op| !shifter || op.is_shift())
    }

    /// The level of every input, in the order of [`Pins::inputs`].
    pub fn inputs(&self, op: Op, a: u64, b: u64) -> Vec<bool> {
        let mut out = vec![false; self.a.len() + self.b.len() + self.function.len() + 1];
        for (pins, n) in [(&self.a, a), (&self.b, b)] {
            for (i, pin) in pins.iter().enumerate() {
                out[*pin] = n >> i & 1 == 1;
            }
        }
        let (function, alt) = op.function();
        let function = match self.is_shifter() {
            true => u8::from(op != Op::Left),
            false => function,
        };
        for (i, pin) in self.function.iter().enumerate() {
            out[*pin] = function >> i & 1 == 1;
        }
        out[self.alt] = alt;
        out
    }

    /// What to try. `random` is how many of them have random numbers, always the
    /// same ones.
    fn calculations(&self, random: usize) -> Vec<Calculation> {
        let bits = self.bits();
        let max = low(bits);
        let top = 1 << (bits - 1);
        let mixed = 0x9E37_79B9_7F4A_7C15 & max | top;
        let checks = 0x5555_5555_5555_5555 & max;
        let mut out = Vec::new();
        for op in self.ops() {
            if op.is_shift() {
                // Every distance, with a 1 and with a 0 in the highest bit.
                for by in 0..bits as u64 {
                    out.extend([(op, mixed, by), (op, !mixed & max, by)]);
                }
                continue;
            }
            // Numbers that are equal, on both sides of zero and of the largest
            // one, or that make a carry go all the way.
            let pairs = [
                (0, 0),
                (0, max),
                (max, 0),
                (max, 1),
                (1, max),
                (top, top - 1),
                (top - 1, top),
                (top, 1),
                (checks, !checks & max),
                (checks, checks),
                (mixed, mixed),
                (mixed, mixed - 1),
            ];
            out.extend(pairs.map(|(a, b)| (op, a, b)));
        }
        let ops: Vec<Op> = self.ops().collect();
        let mut numbers = Random::new();
        for i in 0..random {
            let (a, b) = (numbers.next() & max, numbers.next() & max);
            let op = ops[i % ops.len()];
            // The rest of B doesn't matter to an ALU that shifts, but a shifter
            // has no pins for it.
            let b = if self.is_shifter() {
                b & (bits as u64 - 1)
            } else {
                b
            };
            out.push((op, a, b));
        }
        out
    }

    /// Tries many calculations. `start` is the circuit with nothing on its
    /// inputs.
    pub fn test(&self, start: &Simulator, pins: &Pins, transistors: usize) -> Calculated {
        let all = self.calculations(random(transistors));
        // One after the other, a large ALU would take a second or more.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let parts = all.chunks(all.len().div_ceil(threads).max(1));
        let part = |calculations: &[Calculation]| -> Vec<Mistake> {
            let each = calculations.iter();
            each.filter_map(|c| self.try_one(start, pins, *c)).collect()
        };
        let part = &part;
        let wrong: Vec<Mistake> = std::thread::scope(|scope| {
            let started: Vec<_> = parts.map(|p| scope.spawn(move || part(p))).collect();
            let joined = started.into_iter().map(|t| t.join());
            joined
                .flat_map(|t| t.unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        });
        Calculated {
            tried: all.len(),
            wrong: wrong.len(),
            examples: wrong.into_iter().take(MOST_WRONG).collect(),
        }
    }

    /// Whether everything is right. This is quick for a circuit that is only half
    /// done.
    pub fn is_right(&self, start: &Simulator, pins: &Pins, transistors: usize) -> bool {
        let one = |op| self.try_one(start, pins, (op, 5, 3)).is_none();
        self.ops().all(one) && self.test(start, pins, transistors).wrong == 0
    }

    fn try_one(&self, start: &Simulator, pins: &Pins, c: Calculation) -> Option<Mistake> {
        let (op, a, b) = c;
        let inputs = self.inputs(op, a, b);
        let mut sim = start.clone();
        for (pin, level) in pins.inputs.iter().zip(&inputs) {
            for net in &pin.nets {
                sim.set(*net, Some(*level));
            }
        }
        sim.settle();
        let bit = |pin: usize| match sim.pin_level(&pins.outputs[pin]) {
            Level::One => Some(1),
            Level::Zero => Some(0),
            _ => None,
        };
        let text = self.mistake(c, bit)?;
        Some(Mistake { text, inputs })
    }

    /// What is wrong with an answer, in words.
    fn mistake(
        &self,
        (op, a, b): Calculation,
        bit: impl Fn(usize) -> Option<u64>,
    ) -> Option<String> {
        let bits = self.bits();
        let bits_of_y = self.y.iter().enumerate();
        let y: Option<u64> = bits_of_y.map(|(i, p)| bit(*p).map(|v| v << i)).sum();
        // As the bits are what matters, not the numbers they stand for.
        let hex = |n: u64| format!("0x{n:0wide$X}", wide = bits.div_ceil(4));
        let by = b & (bits as u64 - 1);
        let what = match op {
            Op::Add => format!("{} + {}", hex(a), hex(b)),
            Op::Sub => format!("{} − {}", hex(a), hex(b)),
            Op::Left => format!("{} moved left by {by}", hex(a)),
            Op::Right => format!("{} moved right by {by}", hex(a)),
            Op::RightSigned => format!("{} moved right by {by}, with its sign", hex(a)),
            Op::Less => format!("{} less than {}", hex(a), hex(b)),
            Op::LessUnsigned => format!("{} less than {}, unsigned", hex(a), hex(b)),
            Op::Xor => format!("{} XOR {}", hex(a), hex(b)),
            Op::Or => format!("{} OR {}", hex(a), hex(b)),
            Op::And => format!("{} AND {}", hex(a), hex(b)),
        };
        let want = op.of(a, b, bits);
        let Some(got) = y else {
            return Some(format!("{what}: not every bit of Y is 0 or 1"));
        };
        if got != want {
            let (got, want) = (hex(got), hex(want));
            return Some(format!("{what}: Y is {got}, but should be {want}"));
        }
        // These two are for branches, which compare.
        let flags = [
            ("ZERO", self.zero, op == Op::Sub, u64::from(a == b)),
            (
                "LT",
                self.less,
                matches!(op, Op::Less | Op::LessUnsigned),
                want,
            ),
        ];
        for (name, pin, matters, want) in flags {
            let Some(pin) = pin.filter(|_| matters) else {
                continue;
            };
            let got = bit(pin);
            if got != Some(want) {
                let got = got.map_or("neither 0 nor 1".to_owned(), |g| g.to_string());
                return Some(format!("{what}: {name} is {got}, but should be {want}"));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_are_those_of_a_processor() {
        let (a, b) = (0x8000_0010_u64, 0xFFFF_FFFC_u64);
        let want = [
            (Op::Add, 0x8000_000C),
            (Op::Sub, 0x8000_0014),
            (Op::Left, 0),
            (Op::Less, 1),
            (Op::LessUnsigned, 1),
            (Op::Xor, 0x7FFF_FFEC),
            (Op::Right, 8),
            (Op::RightSigned, 0xFFFF_FFF8),
            (Op::Or, 0xFFFF_FFFC),
            (Op::And, 0x8000_0010),
        ];
        for (op, y) in want {
            assert_eq!(op.of(a, b, 32), y, "{op:?}");
        }
        assert_eq!(Op::Less.of(5, 0xF, 4), 0, "15 stands for −1");
        assert_eq!(Op::LessUnsigned.of(5, 0xF, 4), 1);
    }
}
