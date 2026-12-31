// SPDX-License-Identifier: GPL-2.0-or-later
//! The sums behind the logic gate simulations.

use super::devices::{V_TH, VDD, nmos};
use std::f64::consts::LN_2;

/// The gates in the [`Logic`](super::SimKind::Logic) simulation.
pub const GATES: [&str; 6] = ["NOT", "AND", "OR", "NAND", "NOR", "XOR"];

/// What a gate gives. NOT only looks at A.
pub fn gate(which: usize, a: bool, b: bool) -> bool {
    match which {
        0 => !a,
        1 => a && b,
        2 => a || b,
        3 => !(a && b),
        4 => !(a || b),
        _ => a != b,
    }
}

/// What each of the four NANDs in the puzzle gives. Gate 1 always takes A and
/// B. `picks` are the inputs of gates 2, 3 and 4: 0 for A, 1 for B, and from 2
/// up the gates before them.
pub fn nands(picks: &[f64], a: bool, b: bool) -> [bool; 4] {
    let mut from = [a, b, !(a && b), false, false, false];
    for (g, two) in picks.chunks(2).take(3).enumerate() {
        let get = |i: usize| from[(two.get(i).copied().unwrap_or(0.0) as usize).min(2 + g)];
        from[3 + g] = !(get(0) && get(1));
    }
    [from[2], from[3], from[4], from[5]]
}

/// How many rows of the puzzle's truth table are the XOR of A and B.
pub fn right_rows(picks: &[f64]) -> usize {
    let rows = [(false, false), (false, true), (true, false), (true, true)];
    let right = |(a, b): &(bool, bool)| nands(picks, *a, *b)[3] == (a != b);
    rows.iter().filter(|r| right(r)).count()
}

/// Whether the PMOS side and the NMOS side of a gate conduct. `kind` is 0 for
/// an inverter, 1 for a NAND and 2 for a NOR.
pub fn sides(kind: usize, a: bool, b: bool) -> (bool, bool) {
    let down = match kind {
        0 => a,
        1 => a && b,
        _ => a || b,
    };
    (!down, down)
}

/// How many times slower holes are than electrons.
const HOLES: f64 = 2.5;
/// What the inverter has to fill, in femtofarads: a few gates and some wire.
const LOAD: f64 = 20.0;
/// The length of both transistors, in lambda.
const LENGTH: f64 = 2.0;

/// The time constants of an inverter's output as it rises and falls, in
/// picoseconds. `p` and `n` are the widths of its transistors, in lambda.
pub fn edges(p: f64, n: f64) -> (f64, f64) {
    // A transistor acts a bit like a resistor. This is its value half way.
    let time = |ratio: f64| {
        let current = nmos(ratio, VDD, VDD / 2.0);
        VDD / 2.0 / current * LOAD * 1000.0
    };
    (time(p / LENGTH / HOLES), time(n / LENGTH))
}

/// The time to get half way, for each edge.
pub fn half_times(p: f64, n: f64) -> (f64, f64) {
    let (rise, fall) = edges(p, n);
    (rise * LN_2, fall * LN_2)
}

/// The input voltage at which the output is half way, by the square law.
pub fn tipping_point(p: f64, n: f64) -> f64 {
    let r = (p / HOLES / n).sqrt();
    (V_TH + r * (VDD - V_TH)) / (1.0 + r)
}

/// How long the smallest inverter takes to switch, with nothing to drive, in
/// picoseconds.
const BARE: f64 = 15.0;

/// The delay of an inverter that is `size` times as wide as the smallest one
/// and drives `load` gates of the smallest size, in picoseconds. The inverter
/// itself counts as a gate to drive too, `size` times over.
pub fn delay(load: f64, size: f64) -> f64 {
    BARE * (1.0 + load / size)
}

/// An adder in SKY130, built from the full adders of the lessons.
///
/// The times come from simulating the layouts of the lessons with ngspice: ripple
/// adders of 8 and 32 bits, and carry-select adders with blocks of 4, 8 and 16
/// bits. These lines go through them, within 3%.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Adder {
    /// How many bits the numbers have.
    pub bits: usize,
    /// How many bits each block has. For a ripple adder, that's all of them.
    pub block: usize,
}

/// The time from one carry to the next, in picoseconds.
const CARRY: f64 = 189.0;

impl Adder {
    /// The adder that the controls of the simulation describe.
    pub fn new(v: &[f64]) -> Adder {
        let bits = v[1] as usize;
        let block = match v[0] == 0.0 {
            true => bits,
            false => 4 << v[2] as usize,
        };
        Adder { bits, block }
    }

    /// When a block has the carry it passes on, in picoseconds. The first block
    /// waits for its own carry to go all the way. In the others both answers are
    /// ready by then, and a chooser picks one. It drives one more for each bit.
    pub fn carry_after(&self, blocks: usize) -> f64 {
        let first = CARRY * self.block.min(self.bits) as f64 - 60.0;
        first + (blocks as f64 - 1.0) * (137.0 + 40.0 * self.block as f64)
    }

    /// When a bit of the sum is right, in picoseconds, if a carry starts at bit
    /// 0 and goes all the way.
    pub fn ready(&self, bit: usize) -> f64 {
        match bit / self.block {
            0 => CARRY * bit.max(1) as f64 + 40.0,
            block => self.carry_after(block + 1),
        }
    }

    /// When the last carry is there, in picoseconds.
    pub fn delay(&self) -> f64 {
        self.carry_after(self.bits.div_ceil(self.block))
    }

    /// How many transistors it has.
    pub fn transistors(&self) -> f64 {
        let first = self.block.min(self.bits);
        let blocks = self.bits.div_ceil(self.block) - 1;
        // 38 in a full adder, and 14 in a chooser.
        (38 * first + 90 * (self.bits - first) + 14 * blocks) as f64
    }
}

/// The power an inverter uses to switch and by leaking, in microwatts. `clock`
/// is how often its output rises and falls, in megahertz, and `leak` is the
/// current that leaks through it, in nanoamps.
pub fn power(clock: f64, leak: f64) -> (f64, f64) {
    (
        LOAD * 1e-15 * VDD * VDD * clock * 1e6 * 1e6,
        leak * 1e-9 * VDD * 1e6,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_nands_make_an_xor() {
        // 2 = NAND(A, 1), 3 = NAND(1, B), 4 = NAND(2, 3).
        assert_eq!(right_rows(&[0.0, 2.0, 2.0, 1.0, 3.0, 4.0]), 4);
        assert!(right_rows(&[0.0; 6]) < 4);
    }

    #[test]
    fn two_equal_steps_drive_a_big_load_fastest() {
        let total = |size: f64| delay(size, 1.0) + delay(64.0, size);
        // Each step then drives 8 times its own size.
        assert_eq!(delay(8.0, 1.0), delay(64.0, 8.0));
        for size in [1.0, 4.0, 7.0, 9.0, 16.0, 32.0] {
            assert!(total(size) > total(8.0), "{size}");
        }
    }

    #[test]
    fn adders_are_as_quick_as_their_layouts() {
        // The kind, the bits and the block, and then what ngspice found.
        for (v, delay, transistors) in [
            ([0.0, 8.0, 0.0], 1452.0, 304.0),
            ([0.0, 32.0, 0.0], 5983.0, 1216.0),
            ([1.0, 8.0, 0.0], 988.0, 526.0),
            ([1.0, 32.0, 1.0], 2827.0, 2506.0),
            ([1.0, 16.0, 0.0], 1578.0, 1274.0),
            ([1.0, 64.0, 2.0], 5288.0, 4970.0),
        ] {
            let a = Adder::new(&v);
            assert!((a.delay() / delay - 1.0).abs() < 0.03, "{a:?}");
            assert_eq!(a.transistors(), transistors, "{a:?}");
        }
        let a = Adder::new(&[1.0, 32.0, 1.0]);
        for (bit, ready) in [
            (0, 207.0),
            (5, 988.0),
            (7, 1362.0),
            (8, 1922.0),
            (31, 2848.0),
        ] {
            assert!((a.ready(bit) / ready - 1.0).abs() < 0.12, "{bit}");
        }
    }

    #[test]
    fn power_is_what_switches_plus_what_leaks() {
        // C V² f: 20 fF × 1.8 V × 1.8 V × 100 MHz.
        let (switching, leaking) = power(100.0, 1.0);
        assert!((switching - 6.48).abs() < 1e-9);
        assert!((leaking - 0.0018).abs() < 1e-12);
        assert_eq!(power(0.0, 1.0), (0.0, leaking));
    }

    #[test]
    fn a_wider_pmos_evens_out_the_edges() {
        let (rise, fall) = half_times(10.0, 4.0);
        assert!((rise - fall).abs() < 1e-9);
        assert!((tipping_point(10.0, 4.0) - VDD / 2.0).abs() < 1e-9);
        let (rise, fall) = half_times(4.0, 4.0);
        assert!((rise / fall - HOLES).abs() < 1e-9);
        assert!(tipping_point(4.0, 4.0) < VDD / 2.0);
    }
}
