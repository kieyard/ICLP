// SPDX-License-Identifier: GPL-2.0-or-later
//! Tests adders that have too many inputs to try every combination.

use crate::{Level, Pin, Pins, Simulator};

/// The widest adder that is tested.
const MOST_BITS: usize = 64;
/// If there are no more combinations than this, all are tried.
const ALL: u128 = 2048;
/// How many sums with random numbers to try, if the circuit is small enough.
const RANDOM: usize = 500;
/// The most work for one test: sums times transistors.
const MOST_WORK: usize = 400_000;
/// The most wrong sums to keep.
const MOST_WRONG: usize = 20;

/// The pins of an adder: A0, A1 and so on, B0, B1 and so on, and the sums S0,
/// S1 and so on. It can have a carry in CIN and a carry out COUT. With a pin
/// SUB, it subtracts B if that is 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adder {
    /// Places in [`Pins::inputs`], from bit 0.
    a: Vec<usize>,
    b: Vec<usize>,
    /// Places in [`Pins::outputs`], from bit 0.
    sum: Vec<usize>,
    carry_in: Option<usize>,
    carry_out: Option<usize>,
    sub: Option<usize>,
}

/// One sum that was tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sum {
    /// The first number.
    pub a: u64,
    /// The second number.
    pub b: u64,
    /// What goes in at CIN. False if there is no such pin.
    pub carry_in: bool,
    /// Whether B is subtracted.
    pub sub: bool,
    /// What should come out, with the carry out as the highest bit.
    pub want: u128,
    /// What came out, if every bit is 0 or 1.
    pub got: Option<u128>,
}

/// What a test found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tested {
    /// How many sums were tried.
    pub tried: usize,
    /// Whether those are all there are.
    pub all: bool,
    /// How many were wrong.
    pub wrong: usize,
    /// The first few that were wrong.
    pub examples: Vec<Sum>,
}

/// The places of `name0`, `name1` and so on. Nothing if one is missing.
pub(crate) fn bus(pins: &[Pin], name: &str) -> Vec<usize> {
    let place = |i: usize| {
        let bit = format!("{name}{i}");
        pins.iter().position(|p| p.name.eq_ignore_ascii_case(&bit))
    };
    let found: Vec<usize> = (0..=MOST_BITS).map_while(place).collect();
    let is_one = |p: &&Pin| {
        let start = p.name.get(..name.len());
        let number = p.name.get(name.len()..).unwrap_or_default();
        start.is_some_and(|s| s.eq_ignore_ascii_case(name))
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit())
    };
    match pins.iter().filter(is_one).count() == found.len() {
        true => found,
        false => Vec::new(),
    }
}

/// The largest number with this many bits.
pub(crate) fn low(bits: usize) -> u64 {
    u64::MAX >> (64 - bits)
}

/// Random numbers, the same ones every time.
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new() -> Random {
        Random(0x2545_F491_4F6C_DD1D)
    }

    pub(crate) fn next(&mut self) -> u64 {
        let mut half = || {
            // The xorshift generator by George Marsaglia.
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            // The upper half of its bits is the more random one.
            self.0 >> 32
        };
        half() | half() << 32
    }
}

impl Adder {
    /// Finds the pins of an adder. `None` if these are the pins of something
    /// else.
    pub fn new(pins: &Pins) -> Option<Adder> {
        let input = |name: &str| {
            let mut all = pins.inputs.iter();
            all.position(|p| p.name.eq_ignore_ascii_case(name))
        };
        let output = |name: &str| {
            let mut all = pins.outputs.iter();
            all.position(|p| p.name.eq_ignore_ascii_case(name))
        };
        let out = Adder {
            a: bus(&pins.inputs, "A"),
            b: bus(&pins.inputs, "B"),
            sum: bus(&pins.outputs, "S"),
            carry_in: input("CIN"),
            carry_out: output("COUT"),
            sub: input("SUB"),
        };
        let bits = out.bits();
        let others = [out.carry_in, out.sub].iter().flatten().count();
        let fits = (1..=MOST_BITS).contains(&bits)
            && out.b.len() == bits
            && out.sum.len() == bits
            // Another input would leave its answers open.
            && pins.inputs.len() == 2 * bits + others;
        fits.then_some(out)
    }

    /// How many bits the numbers have.
    pub fn bits(&self) -> usize {
        self.a.len()
    }

    /// Whether it can subtract as well.
    pub fn subtracts(&self) -> bool {
        self.sub.is_some()
    }

    /// Whether it has a carry in.
    pub fn has_carry_in(&self) -> bool {
        self.carry_in.is_some()
    }

    /// The level of every input for a sum, in the order of [`Pins::inputs`].
    pub fn inputs(&self, s: &Sum) -> Vec<bool> {
        let others = [self.carry_in, self.sub].iter().flatten().count();
        let mut out = vec![false; 2 * self.bits() + others];
        for (i, (a, b)) in self.a.iter().zip(&self.b).enumerate() {
            out[*a] = s.a >> i & 1 == 1;
            out[*b] = s.b >> i & 1 == 1;
        }
        for (pin, level) in [(self.carry_in, s.carry_in), (self.sub, s.sub)] {
            if let Some(pin) = pin {
                out[pin] = level;
            }
        }
        out
    }

    /// A sum in words, with what came out if that was wrong.
    pub fn describe(&self, s: &Sum) -> String {
        let mut out = format!("{} {} {}", s.a, if s.sub { "−" } else { "+" }, s.b);
        if s.carry_in {
            out += " + 1";
        }
        let Some(got) = s.got else {
            return out + ": not every output is 0 or 1";
        };
        if got == s.want {
            return out + &format!(" = {}", self.number(s, s.want));
        }
        let mask = u128::from(low(self.bits()));
        if got & mask != s.want & mask {
            out += &format!(
                ": S is {}, but should be {}",
                self.number(s, got),
                self.number(s, s.want)
            );
        } else {
            let bit = |n: u128| n >> self.bits() & 1;
            out += &format!(": COUT is {}, but should be {}", bit(got), bit(s.want));
        }
        out
    }

    /// What is on the sum pins. After subtracting, a number with a 1 in the
    /// highest bit is below zero.
    fn number(&self, s: &Sum, value: u128) -> String {
        let value = value as u64 & low(self.bits());
        match s.sub && value >> (self.bits() - 1) == 1 && s.a < s.b {
            true => format!(
                "{value}, which stands for −{}",
                (!value & low(self.bits())) + 1
            ),
            false => value.to_string(),
        }
    }

    fn sum(&self, a: u64, b: u64, carry_in: bool, sub: bool) -> Sum {
        // Subtracting is adding every bit of B the other way round, and 1. That
        // 1 is the carry in, if it has a pin of its own.
        let other = if sub { !b & low(self.bits()) } else { b };
        let one = if self.carry_in.is_some() {
            carry_in
        } else {
            sub
        };
        let mut want = u128::from(a) + u128::from(other) + u128::from(one);
        if self.carry_out.is_none() {
            want &= u128::from(low(self.bits()));
        }
        Sum {
            a,
            b,
            carry_in,
            sub,
            want,
            got: None,
        }
    }

    /// The sums to try, and whether those are all. `random` is how many of them
    /// have random numbers, always the same ones.
    fn sums(&self, random: usize) -> (Vec<Sum>, bool) {
        let bits = self.bits();
        let yes_no = |pin: Option<usize>| match pin {
            Some(_) => &[false, true][..],
            None => &[false][..],
        };
        let mut ways = Vec::new();
        for sub in yes_no(self.sub) {
            ways.extend(yes_no(self.carry_in).iter().map(|c| (*c, *sub)));
        }
        let max = low(bits);
        let every = |pairs: &mut dyn Iterator<Item = (u64, u64)>| -> Vec<Sum> {
            let each = pairs.flat_map(|(a, b)| ways.iter().map(move |w| (a, b, *w)));
            each.map(|(a, b, (c, s))| self.sum(a, b, c, s)).collect()
        };
        if bits < 16 && (ways.len() as u128) << (2 * bits) <= ALL {
            let mut pairs = (0..=max).flat_map(|a| (0..=max).map(move |b| (a, b)));
            return (every(&mut pairs), true);
        }
        // Where adders go wrong: nothing, everything, and carries that begin or
        // end at each of the bits.
        let checks = 0x5555_5555_5555_5555 & max;
        let mut pairs = vec![(0, 0), (0, max), (max, 0), (max, max)];
        pairs.extend([(checks, max & !checks), (checks, checks)]);
        for i in 0..bits {
            let one = 1 << i;
            pairs.extend([(one, one), (max, one), (one, max), (one - 1, 1), (one, 0)]);
        }
        let mut out = every(&mut pairs.into_iter());
        let mut numbers = Random::new();
        for i in 0..random {
            let (c, s) = ways[i % ways.len()];
            let (a, b) = (numbers.next() & max, numbers.next() & max);
            out.push(self.sum(a, b, c, s));
        }
        (out, false)
    }

    /// Tries many sums, or all if there are few. `start` is the circuit with
    /// nothing on its inputs.
    pub fn test(&self, start: &Simulator, pins: &Pins, transistors: usize) -> Tested {
        let random = (MOST_WORK / transistors.max(1)).min(RANDOM);
        let (sums, all) = self.sums(random);
        let mut out = Tested {
            tried: sums.len(),
            all,
            wrong: 0,
            examples: Vec::new(),
        };
        for mut s in sums {
            let mut sim = start.clone();
            for (pin, level) in pins.inputs.iter().zip(self.inputs(&s)) {
                for net in &pin.nets {
                    sim.set(*net, Some(level));
                }
            }
            sim.settle();
            let outputs = self.sum.iter().chain(&self.carry_out).enumerate();
            s.got = outputs
                .map(|(i, p)| match sim.pin_level(&pins.outputs[*p]) {
                    Level::One => Some(1 << i),
                    Level::Zero => Some(0),
                    _ => None,
                })
                .sum();
            if s.got != Some(s.want) {
                out.wrong += 1;
                if out.examples.len() < MOST_WRONG {
                    out.examples.push(s);
                }
            }
        }
        out
    }
}
