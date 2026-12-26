// SPDX-License-Identifier: GPL-2.0-or-later
use crate::load::{on_supply, wire_loads};
use crate::{Pins, Ram};
use iclp_extract::Circuit;
use iclp_tech::{Channel, Technology};
use std::fmt::Write as _;

/// How long an input takes to go from one level to the other, in seconds.
pub const EDGE: f64 = 20e-12;

/// How long each step is unless the user says otherwise, in nanoseconds.
pub const STEP_NS: f64 = 1.0;

/// What each output has to fill unless the user says otherwise, in
/// femtofarads: about as much as one small inverter.
pub const LOAD_FF: f64 = 3.0;

/// A signal that is held from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    /// Its name, to say what caused a change.
    pub name: String,
    /// Its wires.
    pub nets: Vec<usize>,
    /// Its level in every step.
    pub levels: Vec<bool>,
    /// Whether it is let go in each step, so that the circuit decides. Where this
    /// ends before the levels do, it isn't.
    pub lets_go: Vec<bool>,
}

/// What to simulate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// The steps one after the other, each this long in seconds.
    Steps(f64),
    /// Raise one signal slowly from 0 to the supply, while the others stay as
    /// they are in the last step.
    Sweep(usize),
    /// Hold every step forever, to see what leaks when nothing changes.
    Rest,
}

/// A circuit's surroundings: what is on its inputs and outputs.
#[derive(Debug, Clone, PartialEq)]
pub struct Bench {
    /// What is on the inputs. All have the same number of steps.
    pub drives: Vec<Drive>,
    /// The wires that go out of the cell.
    pub outputs: Vec<usize>,
    /// What each output has to fill, in farads.
    pub load: f64,
    /// What to simulate.
    pub kind: Kind,
}

/// Drives that try every combination of the inputs. Only one changes at a time,
/// so that it is clear what caused what, and the last step is like the first.
pub fn every_combination(pins: &Pins) -> Vec<Drive> {
    let rows = 1usize << pins.inputs.len();
    let drive = |(i, pin): (usize, &crate::Pin)| {
        // The first input is the leftmost, so it changes least often.
        let bit = pins.inputs.len() - 1 - i;
        let gray = (0..=rows).map(|r| r % rows).map(|r| r ^ (r >> 1));
        Drive {
            name: pin.name.clone(),
            nets: pin.nets.clone(),
            levels: gray.map(|r| r >> bit & 1 == 1).collect(),
            lets_go: Vec::new(),
        }
    };
    pins.inputs.iter().enumerate().map(drive).collect()
}

/// What SPICE calls a wire. Names from the layout could mean something else to
/// it, so they aren't used.
pub(super) fn node(net: usize) -> String {
    format!("n{net}")
}

impl Bench {
    /// Every combination of the inputs or, with `raise`, that input going up
    /// slowly while the others are 0. `None` if there is no such input.
    pub fn usual(pins: &Pins, raise: Option<&str>) -> Option<Bench> {
        let mut drives = every_combination(pins);
        let kind = match raise {
            None => Kind::Steps(STEP_NS * 1e-9),
            Some(name) => {
                drives.iter_mut().for_each(|d| d.levels = vec![false]);
                Kind::Sweep(drives.iter().position(|d| d.name == name)?)
            }
        };
        Some(Bench {
            drives,
            outputs: pins.outputs.iter().flat_map(|p| p.nets.clone()).collect(),
            load: LOAD_FF * 1e-15,
            kind,
        })
    }

    /// Every combination of the inputs once, each held forever.
    pub fn at_rest(pins: &Pins) -> Bench {
        let mut drives = every_combination(pins);
        // The last step is like the first.
        for d in &mut drives {
            d.levels.pop();
        }
        Bench {
            drives,
            outputs: pins.outputs.iter().flat_map(|p| p.nets.clone()).collect(),
            load: LOAD_FF * 1e-15,
            kind: Kind::Rest,
        }
    }

    /// Writes a 0 to a memory cell and reads it, and then a 1. Before each time
    /// that it is read, both bit lines are filled up to 1 and then let go. `None`
    /// if it isn't a memory cell.
    pub fn write_and_read(pins: &Pins, ram: &Ram) -> Option<Bench> {
        let Ram::Cell {
            bit_lines,
            word_line,
            ..
        } = ram
        else {
            return None;
        };
        // BL, BLB, WL, and whether the lines are let go.
        const STEPS: [[u8; 4]; 11] = [
            [0, 1, 0, 0],
            [0, 1, 1, 0],
            [0, 1, 0, 0],
            [1, 1, 0, 0],
            [1, 1, 1, 1],
            [1, 0, 0, 0],
            [1, 0, 1, 0],
            [1, 0, 0, 0],
            [1, 1, 0, 0],
            [1, 1, 1, 1],
            [1, 1, 0, 1],
        ];
        let column = |i: usize| STEPS.iter().map(|s| s[i] == 1).collect::<Vec<bool>>();
        let drive = |name: &str, nets: &[usize], i: usize| Drive {
            name: name.to_owned(),
            nets: nets.to_vec(),
            levels: column(i),
            lets_go: if i < 2 { column(3) } else { Vec::new() },
        };
        let word = &pins.inputs[*word_line];
        Some(Bench {
            drives: vec![
                drive("BL", &bit_lines[0], 0),
                drive("BLB", &bit_lines[1], 1),
                drive(&word.name, &word.nets, 2),
            ],
            outputs: bit_lines.concat(),
            load: LOAD_FF * 1e-15,
            kind: Kind::Steps(STEP_NS * 1e-9),
        })
    }

    /// How many steps there are.
    pub fn steps(&self) -> usize {
        self.drives
            .iter()
            .map(|d| d.levels.len())
            .max()
            .unwrap_or(1)
    }

    /// The file for SPICE. An error says why the circuit can't be simulated, in
    /// a sentence for the user.
    pub fn deck(&self, circuit: &Circuit, tech: &Technology) -> Result<String, String> {
        let supply = tech
            .supply
            .filter(|_| tech.devices.iter().all(|d| !d.model.is_empty()))
            .ok_or_else(|| {
                format!(
                    "The technology {} doesn't say how its transistors behave.",
                    tech.name
                )
            })?;
        if circuit.transistors.is_empty() {
            return Err("There are no transistors to simulate.".into());
        }
        let on_supply = on_supply(circuit, tech)?;
        for d in &tech.devices {
            let high = Some(d.channel == Channel::P);
            let used = |t: &iclp_extract::Transistor| tech.devices[t.device].name == d.name;
            if circuit.transistors.iter().any(used) && !on_supply.contains(&high) {
                return Err(format!(
                    "No wire is called {}. Name your supplies with the Label tool.",
                    d.body
                ));
            }
        }
        let name = |net: usize| match on_supply[net] {
            Some(true) => "high".to_owned(),
            Some(false) => "0".to_owned(),
            None => node(net),
        };

        let mut out = String::from("* Written by ICLP\n");
        for d in &tech.devices {
            let kind = match d.channel {
                Channel::N => "nmos",
                Channel::P => "pmos",
            };
            let _ = write!(out, ".model {}_model {kind}", d.name);
            for (name, value) in &d.model {
                let _ = write!(out, " {name}={value:e}");
            }
            out.push('\n');
        }
        let _ = writeln!(out, "Vsupply high 0 {supply}");

        let um = 1.0 / f64::from(tech.dbu_per_micron);
        for (i, t) in circuit.transistors.iter().enumerate() {
            let d = &tech.devices[t.device];
            let body = if d.channel == Channel::P { "high" } else { "0" };
            let _ = writeln!(
                out,
                "M{i} {} {} {} {body} {}_model W={:.4}u L={:.4}u",
                name(t.drain),
                name(t.gate),
                name(t.source),
                d.name,
                t.width * um,
                t.length * um,
            );
        }
        let mut used = vec![false; circuit.nets.len()];
        for t in &circuit.transistors {
            for net in [t.gate, t.source, t.drain] {
                used[net] = true;
            }
        }
        for (i, (mut low, high)) in wire_loads(circuit, tech).into_iter().enumerate() {
            if on_supply[i].is_some() {
                continue;
            }
            if self.outputs.contains(&i) {
                low += self.load * 1e15;
            }
            for (to, c) in [("0", low), ("high", high)] {
                if c > 0.0 {
                    let _ = writeln!(out, "C{i}_{to} {} {to} {c:.5}f", name(i));
                }
            }
        }

        let volts = |level: bool| if level { supply } else { 0.0 };
        for (k, d) in self.drives.iter().enumerate() {
            let last = d.levels.last().copied().unwrap_or(false);
            let source = match self.kind {
                Kind::Steps(step) => {
                    let mut points = format!("0 {}", volts(d.levels.first() == Some(&true)));
                    for (i, w) in d.levels.windows(2).enumerate() {
                        if w[0] != w[1] {
                            let at = (i + 1) as f64 * step;
                            let _ = write!(
                                points,
                                "\n+ {at:.6e} {} {:.6e} {}",
                                volts(w[0]),
                                at + EDGE,
                                volts(w[1])
                            );
                        }
                    }
                    format!("pwl({points})")
                }
                Kind::Sweep(_) => volts(last).to_string(),
                Kind::Rest => {
                    // One more point, as it takes two to make a line.
                    let levels = d.levels.iter().chain([&last]).enumerate();
                    let points: Vec<String> =
                        levels.map(|(i, l)| format!("{i},{}", volts(*l))).collect();
                    format!("V=pwl(v(step),{})", points.join(","))
                }
            };
            let letter = if self.kind == Kind::Rest { 'B' } else { 'V' };
            let _ = writeln!(out, "{letter}in{k} in{k} 0 {source}");
            let free = |i: usize| d.lets_go.get(i) == Some(&true);
            let step = match self.kind {
                Kind::Steps(step) if (0..self.steps()).any(free) => Some(step),
                _ => None,
            };
            if let Some(step) = step {
                // A switch that opens to let go.
                let mut points = format!("0 {}", u8::from(!free(0)));
                for i in (1..self.steps()).filter(|i| free(*i) != free(i - 1)) {
                    let (at, was) = (i as f64 * step, u8::from(!free(i - 1)));
                    let _ = write!(
                        points,
                        "\n+ {at:.6e} {was} {:.6e} {}",
                        at + EDGE / 2.0,
                        1 - was
                    );
                }
                let _ = writeln!(out, "Vhold{k} hold{k} 0 pwl({points})");
            }
            for net in d.nets.iter().filter(|n| on_supply[**n].is_none()) {
                let to = node(*net);
                // A very small resistor, as a wire can be held in several places.
                let _ = match step {
                    None => writeln!(out, "R{k}_{net} in{k} {to} 1"),
                    Some(_) => writeln!(out, "S{k}_{net} in{k} {to} hold{k} 0 lets_go"),
                };
            }
        }
        if self.drives.iter().any(|d| d.lets_go.contains(&true)) {
            out += ".model lets_go sw vt=0.5 vh=0.1 ron=1 roff=1e12\n";
        }
        // Lets a wire that nothing drives have a voltage at all. With its usual
        // method, ngspice makes currents jump up and down when nothing happens.
        out += match self.kind {
            // Transistors that are off can leak less than usual errors.
            Kind::Rest => {
                "Vstep step 0 0\n.option rshunt=1e16 gmin=1e-16 abstol=1e-16 reltol=1e-4\n"
            }
            _ => ".option rshunt=1e12 method=gear\n",
        };
        for (i, on) in on_supply.iter().enumerate() {
            if on.is_none() && used[i] {
                let _ = writeln!(out, ".save v({})", node(i));
            }
        }
        out += ".save i(Vsupply)\n";
        match self.kind {
            Kind::Steps(step) => {
                let total = step * self.steps() as f64;
                // Fine enough for the edges, but no more points than needed.
                let most = (step / 100.0).min(5e-12);
                let _ = writeln!(out, ".tran {most:.4e} {total:.6e} 0 {most:.4e}");
            }
            Kind::Sweep(k) => {
                let _ = writeln!(out, ".dc Vin{k} 0 {supply} {:.6}", supply / 360.0);
            }
            Kind::Rest => {
                let _ = writeln!(out, ".dc Vstep 0 {} 1", self.steps() - 1);
            }
        }
        out += ".end\n";
        Ok(out)
    }
}
