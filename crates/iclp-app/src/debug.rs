// SPDX-License-Identifier: GPL-2.0-or-later
//! What the CPU debugger lights up: which wires of the drawing on show are which
//! wires of the processor that runs a program.

use crate::checker::Key;
use crate::cross::Lit;
use crate::probe::{self, Probe};
use iclp_cpu::Debugger;
use iclp_db::Library;
use iclp_extract::{Circuit, Netlist};
use iclp_schematic::Wiring;
use iclp_sim::Level;
use iclp_tech::Technology;

/// The symbols that lead from the processor to the open cell.
pub type Path = Vec<(usize, usize)>;

/// What belongs together, for one state of the design and one cell in it.
struct Known {
    now: Key,
    path: Path,
    /// Which wire of the processor each wire of the cell is.
    wires: Vec<usize>,
    /// How many of those are drawn in its schematic.
    drawn: usize,
}

/// The state of the debugger, apart from the processor itself.
#[derive(Default)]
pub struct Debug {
    pub on: bool,
    /// The lesson and the step that it belongs to. Then the program is the one of
    /// the lesson.
    pub lesson: Option<(String, usize)>,
    /// The processor's cell, and the state of the design that its circuit is from.
    pub of: Option<Key>,
    /// Its panel in a lesson has been there, so the drawing has its room.
    pub placed: bool,
    /// Wires that keep their level step back.
    pub fade: bool,
    known: Option<Known>,
    /// The layout with its levels, and what they are for.
    layout: Probe,
    shown: Option<(Key, Path, u64)>,
}

impl Debug {
    /// Begins with a processor. Its circuit has to be from the design as it is.
    pub fn open(&mut self) {
        *self = Debug {
            on: true,
            of: self.of,
            fade: true,
            ..Debug::default()
        };
    }

    /// Whether the design has changed since the circuit was made.
    pub fn is_stale(&self, now: Key) -> bool {
        self.of
            .is_none_or(|k| (k.design, k.revision) != (now.design, now.revision))
    }

    /// Finds the wires of the open cell. `path` leads to it, if it is inside the
    /// processor.
    pub fn follow(&mut self, lib: &Library, now: Key, path: Option<Path>, tech: &Technology) {
        let Some((of, path)) = self.of.zip(path).filter(|_| !self.is_stale(now)) else {
            self.known = None;
            return;
        };
        let known = self.known.as_ref();
        if known.is_some_and(|k| k.now == now && k.path == path) {
            return;
        }
        let wires = iclp_schematic::wires_inside(lib, of.cell, &path, tech);
        let s = lib.cell(now.cell).and_then(|c| c.schematic());
        self.known = wires.ok().map(|wires| Known {
            now,
            path,
            wires,
            drawn: s.map_or(0, |s| Wiring::new(s, tech).nets.len()),
        });
    }

    /// Whether the open cell is one that the processor is made of.
    pub fn knows_cell(&self) -> bool {
        self.known.is_some()
    }

    /// Adds the levels of the wires in the schematic.
    pub fn light(&self, lit: &mut Lit, d: &Debugger) {
        let Some(k) = &self.known else { return };
        let sim = d.cpu().circuit();
        lit.fade = self.fade && d.cpu().cycles() > 0;
        for (i, wire) in k.wires.iter().enumerate().take(k.drawn) {
            lit.levels.extend(sim.level(*wire).map(|l| (i, l)));
            if d.has_changed(*wire) {
                lit.active.insert(i);
            }
        }
    }

    /// Gives the wires of the layout their levels. `pairs` says which wire of the
    /// cell's schematic each of them is, if it has one.
    pub fn light_layout(
        &mut self,
        circuit: &Circuit,
        pairs: Option<&[(usize, usize)]>,
        d: &Debugger,
        tech: &Technology,
    ) {
        let Some(k) = &self.known else {
            self.layout.stop();
            self.shown = None;
            return;
        };
        let cycle = d.cpu().cycles();
        let shown = self.shown.as_ref();
        if shown.is_some_and(|(now, path, c)| *now == k.now && *path == k.path && *c == cycle) {
            return;
        }
        let mut wires: Vec<Option<usize>> = vec![None; circuit.nets.len()];
        match pairs {
            Some(pairs) => {
                for (mine, theirs) in pairs {
                    wires[*mine] = k.wires.get(*theirs).copied();
                }
            }
            None => {
                let places = Netlist::places(circuit).into_iter();
                for (wire, place) in wires.iter_mut().zip(places) {
                    *wire = k.wires.get(place).copied();
                }
            }
        }
        let sim = d.cpu().circuit();
        let levels: Vec<Option<Level>> =
            wires.iter().map(|w| w.and_then(|w| sim.level(w))).collect();
        let quiet = wires.iter().map(|w| !w.is_some_and(|w| d.has_changed(w)));
        let quiet = match self.fade && cycle > 0 {
            true => quiet.collect(),
            false => Vec::new(),
        };
        self.layout
            .show_levels(k.now, circuit, tech, &levels, quiet);
        self.shown = Some((k.now, k.path.clone(), cycle));
    }

    /// Draws the layout again, as something about how it is shown has changed.
    pub fn again(&mut self) {
        self.shown = None;
    }

    /// The levels of the layout.
    pub fn view(&self) -> Option<probe::View<'_>> {
        self.known.as_ref()?;
        self.layout.view()
    }
}
