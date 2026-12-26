// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_tech::Channel;
use std::collections::{BTreeMap, BTreeSet};

/// A transistor, for [`inputs`]: its kind, the wire on its gate, and those at its
/// two ends.
pub type Joins = (Channel, usize, [usize; 2]);

/// The wires that a circuit needs to be told the level of, going by where they
/// lead. `supply` has every wire, and is true for VDD and GND.
///
/// Those are the ones that only go to gates. A transmission gate, which is an
/// NMOS and a PMOS side by side, works in both directions. So where several of
/// them meet at a wire that nothing else drives, as in a multiplexer or a latch,
/// the wires at their far ends are inputs too.
pub fn inputs(supply: &[bool], transistors: &[Joins]) -> Vec<bool> {
    let mut has_gate = vec![false; supply.len()];
    let mut kinds: BTreeMap<[usize; 2], BTreeSet<bool>> = BTreeMap::new();
    for &(channel, gate, [a, b]) in transistors {
        has_gate[gate] = true;
        let kinds = kinds.entry([a.min(b), a.max(b)]).or_default();
        kinds.insert(channel == Channel::N);
    }
    let mut next_to = vec![BTreeSet::new(); supply.len()];
    // Whether all there is at a wire is transmission gates.
    let mut only_passed = vec![true; supply.len()];
    for ([a, b], kinds) in kinds {
        let passes = kinds.len() == 2 && a != b && !supply[a] && !supply[b];
        for (here, there) in [(a, b), (b, a)] {
            next_to[here].insert(there);
            only_passed[here] &= passes;
        }
    }
    let is = |net: usize| match next_to[net].first() {
        None => has_gate[net],
        Some(&meet) => {
            let ends_here = only_passed[net] && next_to[net].len() == 1;
            ends_here && only_passed[meet] && next_to[meet].len() > 1
        }
    };
    (0..supply.len()).map(|n| !supply[n] && is(n)).collect()
}
