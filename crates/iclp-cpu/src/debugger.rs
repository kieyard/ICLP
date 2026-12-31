// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Cpu, Cycle, Outcome};
use iclp_sim::Level;

/// How many cycles are run again at most to take one back that was run just now.
const EVERY: u64 = 16;

/// A processor's circuit that can go through a program one clock cycle at a time,
/// forwards and backwards.
///
/// Between two steps the circuit has settled, just before the clock rises. So its
/// wires show the instruction that is [`present`](Cpu::present), and what it is
/// about to write.
#[derive(Debug, Clone)]
pub struct Debugger {
    cpu: Cpu,
    /// How it was before, from the start on. The further back, the fewer there are.
    kept: Vec<Cpu>,
    /// The levels in the cycle before this one.
    before: Vec<Option<Level>>,
    last: Option<Cycle>,
}

impl Debugger {
    /// Starts where the processor is.
    pub fn new(cpu: Cpu) -> Debugger {
        Debugger {
            kept: vec![cpu.clone()],
            cpu,
            before: Vec::new(),
            last: None,
        }
    }

    /// The processor as it is now.
    pub fn cpu(&self) -> &Cpu {
        &self.cpu
    }

    /// What was done in the last cycle.
    pub fn last(&self) -> Option<&Cycle> {
        self.last.as_ref()
    }

    /// Goes on by one clock cycle. Returns false if the program is over.
    pub fn step(&mut self) -> bool {
        if self.cpu.outcome().is_some() {
            return false;
        }
        let now = self.cpu.cycles();
        let last = self.kept.last().map_or(0, Cpu::cycles);
        if now >= last + EVERY {
            self.kept.push(self.cpu.clone());
            self.thin_out();
        }
        let sim = self.cpu.circuit();
        let levels = (0..sim.wires()).map(|n| sim.level(n)).collect();
        let last = self.cpu.step();
        // The clock doesn't rise in a cycle that goes wrong, so nothing was written
        // and the wires are the same.
        if !self.is_wrong() {
            (self.before, self.last) = (levels, last);
        }
        true
    }

    fn is_wrong(&self) -> bool {
        matches!(self.cpu.outcome(), Some(Outcome::Wrong(_)))
    }

    /// Forgets states that are close together but long ago.
    fn thin_out(&mut self) {
        let now = self.cpu.cycles();
        let mut i = 1;
        while i + 1 < self.kept.len() {
            let after = self.kept[i + 1].cycles();
            if after - self.kept[i - 1].cycles() <= (now - after) / 4 {
                self.kept.remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Goes back to the clock cycle before this one. Returns false if this is the
    /// first.
    pub fn step_back(&mut self) -> bool {
        // A cycle that went wrong counts already, but it is still the one on show.
        let one = 1 + u64::from(self.is_wrong());
        let Some(to) = self.cpu.cycles().checked_sub(one) else {
            return false;
        };
        // One more, as the cycle before says what has changed since.
        let from = to.saturating_sub(1);
        let there = self.kept.iter().rposition(|c| c.cycles() <= from);
        let Some(there) = there else { return false };
        self.kept.truncate(there + 1);
        self.cpu = self.kept[there].clone();
        (self.before, self.last) = (Vec::new(), None);
        while self.cpu.cycles() < to && self.step() {}
        true
    }

    /// Goes back to the start.
    pub fn restart(&mut self) {
        self.kept.truncate(1);
        self.cpu = self.kept[0].clone();
        (self.before, self.last) = (Vec::new(), None);
    }

    /// How the program ended, if it did.
    pub fn outcome(&self) -> Option<&Outcome> {
        self.cpu.outcome()
    }

    /// Whether a wire of the circuit has another level than in the cycle before.
    /// Nothing has at the start.
    pub fn has_changed(&self, wire: usize) -> bool {
        let before = self.before.get(wire);
        before.is_some_and(|l| *l != self.cpu.circuit().level(wire))
    }
}
