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
    fn a_wider_pmos_evens_out_the_edges() {
        let (rise, fall) = half_times(10.0, 4.0);
        assert!((rise - fall).abs() < 1e-9);
        assert!((tipping_point(10.0, 4.0) - VDD / 2.0).abs() < 1e-9);
        let (rise, fall) = half_times(4.0, 4.0);
        assert!((rise / fall - HOLES).abs() < 1e-9);
        assert!(tipping_point(4.0, 4.0) < VDD / 2.0);
    }
}
