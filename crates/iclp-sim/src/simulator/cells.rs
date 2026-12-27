// SPDX-License-Identifier: GPL-2.0-or-later
//! Memory cells, where the stronger transistor wins.
//!
//! Everywhere else, a wire that is joined to both 0 and 1 is a short circuit,
//! and that is a mistake. In a memory cell it is how it works: two inverters
//! hold each other's input, and to write, another transistor pulls harder than
//! they do.

/// How hard a normal transistor pulls.
pub(crate) const NORMAL: u8 = 3;
/// A transistor that joins a memory cell to its bit line. The NMOS that holds
/// a 0 in the cell pulls harder, so that reading doesn't change it.
const ACCESS: u8 = 2;
/// The PMOS that holds a 1 in a memory cell. The bit line pulls harder, so that
/// a 0 can be written.
const HOLDS_ONE: u8 = 1;

/// How many times as wide as the other one a transistor can be before it is no
/// longer certain who wins. SPICE says that the cell still works up to about 6
/// in SKY130, but not every transistor comes out the same.
const MOST_RATIO: f64 = 4.0;

/// What counts of a transistor here.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Body {
    /// Whether it is an NMOS.
    pub nmos: bool,
    /// The wire that switches it.
    pub gate: usize,
    /// The wires that it joins.
    pub ends: [usize; 2],
    /// How wide it is for its length, which decides how much it conducts.
    pub shape: f64,
}

/// What there is to know about the memory cells of a circuit.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cells {
    /// How hard each transistor pulls, from 1 to [`NORMAL`].
    pub strengths: Vec<u8>,
    /// The wires that only go to the transistors that let something into a cell
    /// or out of it.
    pub bit_lines: Vec<bool>,
}

impl Cells {
    /// `supply` says for every wire whether it is held at 1 or 0, if it is.
    pub fn new(fets: &[Body], supply: &[Option<bool>], ends_on: &[Vec<usize>]) -> Cells {
        let is_n = |t: usize| fets[t].nmos;
        let shape = |t: usize| fets[t].shape;
        // The transistors that join a wire to the supply of this level, by the
        // wire on their gates.
        let pulls = |net: usize, level: bool| {
            ends_on[net].iter().copied().filter(move |t| {
                let [a, b] = fets[*t].ends;
                let far = if a == net { b } else { a };
                supply[far] == Some(level) && is_n(*t) != level
            })
        };
        let inverts = |from: usize, to: usize| {
            [true, false].map(|l| pulls(to, l).filter(|t| fets[*t].gate == from).collect())
        };
        let mut out = Cells {
            strengths: vec![NORMAL; fets.len()],
            bit_lines: vec![false; supply.len()],
        };
        let mut access = vec![false; fets.len()];
        for one in (0..supply.len()).filter(|n| supply[*n].is_none()) {
            let mut others: Vec<usize> = pulls(one, false).map(|t| fets[t].gate).collect();
            others.sort_unstable();
            others.dedup();
            for other in others.into_iter().filter(|o| *o != one) {
                let [up, down]: [Vec<usize>; 2] = inverts(other, one);
                let back: [Vec<usize>; 2] = inverts(one, other);
                if up.is_empty() || back.iter().any(Vec::is_empty) {
                    continue;
                }
                let total = |all: &[usize]| all.iter().map(|t| shape(*t)).sum::<f64>();
                let (up_by, down_by) = (total(&up), total(&down));
                let mut hard_to_write = false;
                for &t in &ends_on[one] {
                    if up.contains(&t) || down.contains(&t) {
                        continue;
                    }
                    access[t] = true;
                    if shape(t) <= MOST_RATIO * down_by {
                        out.strengths[t] = ACCESS;
                    }
                    hard_to_write |= up_by > MOST_RATIO * shape(t);
                }
                for t in up {
                    out.strengths[t] = if hard_to_write { ACCESS } else { HOLDS_ONE };
                }
            }
        }
        for (net, is) in out.bit_lines.iter_mut().enumerate() {
            let all = &ends_on[net];
            *is = supply[net].is_none() && !all.is_empty() && all.iter().all(|t| access[*t]);
        }
        out
    }
}
