// SPDX-License-Identifier: GPL-2.0-or-later
//! Changes the inputs of a circuit step by step.

use crate::{Args, one_cell, read};
use iclp_cpu::Circuit;
use iclp_sim::{Bus, GateSim, Level, Network, Pin, Pins, Simulator};
use iclp_verilog::Model;
use std::path::Path;

/// The most clock ticks to print a line for in one go.
const MOST_TICKS: u64 = 1_000_000;

/// A signal with its wires, from the lowest bit.
struct Signal {
    name: String,
    nets: Vec<Vec<usize>>,
    bus: Option<Bus>,
}

/// The pins, with those that make up a number together.
fn signals(pins: &[Pin]) -> Vec<Signal> {
    let buses = Bus::with_bits(pins, 2..=64);
    let mut out = Vec::new();
    let mut next = 0;
    while let Some(pin) = pins.get(next) {
        let bus = buses.iter().find(|b| b.pins[0] == next);
        let count = bus.map_or(1, |b| b.pins.len());
        out.push(Signal {
            name: bus.map_or(&pin.name, |b| &b.name).clone(),
            nets: pins[next..][..count]
                .iter()
                .map(|p| p.nets.clone())
                .collect(),
            bus: bus.cloned(),
        });
        next += count;
    }
    out
}

impl Signal {
    fn text(&self, sim: &GateSim) -> String {
        let level = |bit: usize| sim.level(self.nets[bit][0]).unwrap_or(Level::Unknown);
        let first = self.bus.as_ref().map_or(0, |b| b.pins[0]);
        let number = self
            .bus
            .as_ref()
            .and_then(|b| Some(b.text(b.number(|p| level(p - first).bit())?)));
        // One by one, with the highest bit first.
        let bits = || (0..self.nets.len()).rev().map(|b| level(b).symbol());
        number.unwrap_or_else(|| bits().collect())
    }
}

/// A value for a signal: one level for each bit.
fn value(text: &str, bits: usize) -> Result<Vec<Option<bool>>, String> {
    if text.eq_ignore_ascii_case("z") {
        return Ok(vec![None; bits]);
    }
    let lower = text.to_ascii_lowercase();
    let read = match (lower.strip_prefix("0x"), lower.strip_prefix("0b")) {
        (Some(hex), _) => i128::from_str_radix(hex, 16),
        (_, Some(binary)) => i128::from_str_radix(binary, 2),
        _ => lower.parse(),
    };
    let n = read.map_err(|_| format!("{text:?} isn't a number"))?;
    let (least, most) = match bits {
        1 => (0, 1),
        _ => (-(1i128 << (bits - 1)), (1i128 << bits) - 1),
    };
    if !(least..=most).contains(&n) {
        let wires = if bits == 1 { "wire" } else { "wires" };
        return Err(format!("{text} doesn't fit on {bits} {wires}"));
    }
    Ok((0..bits).map(|b| Some(n >> b & 1 == 1)).collect())
}

/// What happens in one step: wires that change together.
type Changes = Vec<(usize, Option<bool>)>;

/// Reads the steps, each with what to call it.
fn steps(text: &str, pins: &Pins, signals: &[Signal]) -> Result<Vec<(String, Changes)>, String> {
    let mut out = Vec::new();
    for step in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let mut words = step.split_whitespace();
        if words.next().is_some_and(|w| w.eq_ignore_ascii_case("tick")) {
            let count = match (words.next(), words.next()) {
                (None, _) => Some(1),
                (Some(n), None) => n.parse().ok().filter(|n| (1..=MOST_TICKS).contains(n)),
                _ => None,
            };
            let count = count.ok_or(format!("{step:?} should be like \"tick\" or \"tick 5\""))?;
            let clock = pins.clock().ok_or("tick needs an input called CLK")?;
            let to = |level| {
                let nets = pins.inputs[clock].nets.iter();
                nets.map(|n| (*n, Some(level))).collect::<Changes>()
            };
            for _ in 0..count {
                let name = &pins.inputs[clock].name;
                out.push((format!("{name}=1"), to(true)));
                out.push((format!("{name}=0"), to(false)));
            }
            continue;
        }
        let mut changes = Vec::new();
        for part in step.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (name, text) = part
                .split_once('=')
                .ok_or(format!("{part:?} should be like A=1"))?;
            let (name, text) = (name.trim(), text.trim());
            let same = |n: &str| n.eq_ignore_ascii_case(name);
            // Also one bit of a number.
            let mut all = pins.inputs.iter().chain(&pins.outputs);
            let nets = match signals.iter().find(|s| same(&s.name)) {
                Some(s) => s.nets.clone(),
                None => match all.find(|p| same(&p.name)) {
                    Some(p) => vec![p.nets.clone()],
                    None => return Err(format!("there is no pin called {name}")),
                },
            };
            let levels = value(text, nets.len()).map_err(|e| format!("{name}: {e}"))?;
            for (nets, level) in nets.iter().zip(levels) {
                changes.extend(nets.iter().map(|n| (*n, level)));
            }
        }
        out.push((step.to_owned(), changes));
    }
    Ok(out)
}

fn verilog(path: &Path, args: &Args) -> Result<Model, String> {
    let tech = args.tech.as_deref().unwrap_or("iclp-edu");
    let tech = iclp_io::technology(tech)?;
    let text = std::fs::read_to_string(path);
    let text = text.map_err(|e| format!("{}: {e}", path.display()))?;
    let model = iclp_verilog::simulate(&text, args.cell.as_deref(), &tech, &|_| None)?;
    for note in &model.notes {
        eprintln!("note: {note}");
    }
    Ok(model)
}

/// The circuit of a processor.
pub fn processor(path: &Path, args: &Args) -> Result<Circuit, String> {
    if iclp_verilog::is_verilog(path) {
        let model = verilog(path, args)?;
        return Ok(Circuit {
            sim: model.sim,
            pins: model.pins,
            parts: model.blocks,
        });
    }
    let (loaded, tech) = read(path, args.tech.as_deref())?;
    let cell = one_cell(args, &loaded.library)?;
    let drawn = iclp_schematic::circuit(&loaded.library, cell, &tech)?;
    Ok(Circuit::from_netlist(&drawn.netlist, &tech))
}

/// The circuit in a file, ready to be simulated, and its pins.
fn open(path: &Path, args: &Args) -> Result<(GateSim, Pins), String> {
    if iclp_verilog::is_verilog(path) {
        let model = verilog(path, args)?;
        return Ok((model.sim, model.pins));
    }
    let (loaded, tech) = read(path, args.tech.as_deref())?;
    let lib = &loaded.library;
    let cell = one_cell(args, lib)?;
    let circuit = iclp_schematic::laid_out(lib, cell, &tech);
    if !circuit.transistors.is_empty() {
        let network = Network::from_circuit(&circuit, &tech, true).or_else(|e| {
            eprintln!("note: {e} So there are no delays.");
            Network::from_circuit(&circuit, &tech, false)
        })?;
        let pins = Pins::new(&circuit, &Simulator::new(&circuit, &tech));
        return Ok((network.finish(), pins));
    }
    let drawn = iclp_schematic::netlist(lib, cell, &tech)?;
    eprintln!("note: there is no layout, so this is the schematic, without delays");
    let out = Circuit::from_netlist(&drawn, &tech);
    Ok((out.sim, out.pins))
}

/// Runs the steps and prints them as a table. Returns false if a signal never
/// settled.
pub fn simulate(args: &Args) -> Result<bool, String> {
    let ([file], Some(text)) = (&args.files[..], &args.steps) else {
        return Err("simulate needs one file, and --steps".into());
    };
    let (mut sim, pins) = open(file, args)?;
    let (ins, outs) = (signals(&pins.inputs), signals(&pins.outputs));
    if outs.is_empty() {
        return Err("the cell has no outputs. A pin is a label that is marked as one".into());
    }
    let count = ins.len();
    let all: Vec<Signal> = ins.into_iter().chain(outs).collect();
    let steps = steps(text, &pins, &all).map_err(|e| format!("--steps: {e}"))?;
    for net in pins.inputs.iter().flat_map(|p| &p.nets) {
        sim.set(*net, Some(false));
    }
    let mut settles = sim.settle();
    let row = |sim: &GateSim| all.iter().map(|s| s.text(sim)).collect::<Vec<_>>();
    let mut rows = vec![("start".to_owned(), row(&sim), None)];
    for (name, changes) in steps {
        if !settles {
            break;
        }
        let before = sim.now();
        for (net, level) in changes {
            sim.set(net, level);
        }
        settles = sim.settle();
        let took = (sim.last_change() - before).max(0.0);
        rows.push((name, row(&sim), Some(took)));
    }

    let timed = rows.iter().any(|r| r.2.is_some_and(|t| t > 0.0));
    let mut lines = vec![vec!["".to_owned()]];
    lines[0].extend(all.iter().map(|s| s.name.clone()));
    lines[0].extend(timed.then(|| "after".to_owned()));
    for (name, values, took) in rows {
        let mut line = vec![name];
        line.extend(values);
        let ns = took.map_or(String::new(), |t: f64| format!("{:.3} ns", t * 1e9));
        line.extend(timed.then_some(ns));
        lines.push(line);
    }
    let widths: Vec<usize> = (0..lines[0].len())
        .map(|c| {
            lines
                .iter()
                .map(|l| l[c].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    for line in &lines {
        let mut text = String::new();
        for (c, (cell, width)) in line.iter().zip(&widths).enumerate() {
            text += match c {
                0 => "",
                // Between what goes in and what comes out.
                _ if c == 1 || c == count + 1 => " | ",
                _ => "  ",
            };
            text += &format!("{cell:<width$}");
        }
        println!("{}", text.trim_end());
    }
    if !settles {
        println!("A signal goes round in a circle and never settles.");
    }
    Ok(settles)
}
