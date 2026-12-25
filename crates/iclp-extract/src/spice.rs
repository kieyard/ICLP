// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Circuit, Netlist, Nets};
use iclp_db::{CellId, Library};
use iclp_tech::Technology;
use std::collections::HashSet;
use std::fmt::Write as _;

/// A different name for every net, as they are in a SPICE netlist: its label, or
/// a number such as `n1` if it has none.
pub fn net_names(nets: &Nets) -> Vec<String> {
    let mut taken = HashSet::new();
    // Pins and names first, so that they are the ones that stay as they are.
    let mut names = vec![String::new(); nets.len()];
    for (i, net) in nets.iter().enumerate() {
        if let Some(name) = net.names.first() {
            names[i] = unique(&word(name), &mut taken);
        }
    }
    let mut number = 0;
    for name in names.iter_mut().filter(|n| n.is_empty()) {
        number += 1;
        *name = unique(&format!("n{number}"), &mut taken);
    }
    names
}

/// The circuit as a SPICE netlist, the text format that circuit simulators
/// read. The cell becomes a subcircuit with its pins as connections, and
/// everything placed in it is written out in full.
pub fn spice(circuit: &Circuit, lib: &Library, cell: CellId, tech: &Technology) -> String {
    let nets = &circuit.nets;
    let title = lib.cell(cell).map_or("design", |c| c.name());
    let names = net_names(nets);

    // The supplies last, as is usual.
    let is_supply = |i: usize| tech.devices.iter().any(|d| d.is_body(&names[i]));
    let mut pins: Vec<usize> = (0..nets.len())
        .filter(|i| {
            let labels = nets.net(*i).map_or(&[][..], |n| &n.labels);
            labels.iter().any(|l| nets.label(*l).is_some_and(|l| l.pin))
        })
        .collect();
    pins.sort_by_key(|i| (is_supply(*i), names[*i].clone()));

    let mut out = format!("* {title}: made from the layout by ICLP\n");
    for l in &nets.unchecked {
        let layer = tech.layer_name(*l);
        let _ = writeln!(
            out,
            "* WARNING: {layer} has diagonal edges and was left out"
        );
    }
    if !circuit.bad_gates.is_empty() {
        let n = circuit.bad_gates.len();
        let _ = writeln!(
            out,
            "* WARNING: {n} gates don't make a transistor and were left out"
        );
    }
    for net in nets.iter().filter(|n| n.names.len() > 1) {
        let all: Vec<String> = net.names.iter().map(|n| word(n)).collect();
        let _ = writeln!(
            out,
            "* WARNING: {} are joined together, so they are all called {}",
            all.join(" and "),
            all[0]
        );
    }
    for (i, d) in tech.devices.iter().enumerate() {
        let used = circuit.transistors.iter().any(|t| t.device == i);
        if used && !names.iter().any(|n| d.is_body(n)) {
            let _ = writeln!(
                out,
                "* WARNING: no wire is called {}, so the body of each {} isn't connected",
                d.body, d.name
            );
        }
    }
    out += "* Each transistor: name, drain, gate, source, body, model, width and length.\n";
    out += "* The body isn't drawn, so it is taken to be on the supply.\n";
    let _ = write!(out, ".subckt {}", word(title));
    for i in pins {
        let _ = write!(out, " {}", names[i]);
    }
    out.push('\n');
    for (_, t) in circuit.in_order() {
        let d = &tech.devices[t.device];
        let body = names.iter().find(|n| d.is_body(n)).unwrap_or(&d.body);
        let _ = writeln!(
            out,
            "M{} {} {} {} {} {} W={} L={}",
            t.number,
            names[t.drain],
            names[t.gate],
            names[t.source],
            word(body),
            word(&d.name),
            microns(t.width, tech),
            microns(t.length, tech),
        );
    }
    let _ = writeln!(out, ".ends {}", word(title));
    out
}

impl Netlist {
    /// The netlist as text, for circuit simulators and other tools.
    pub fn to_spice(&self, tech: &Technology) -> String {
        let mut taken = HashSet::new();
        let nets = self.nets.iter().map(|n| unique(&word(n), &mut taken));
        let nets: Vec<String> = nets.collect();
        let mut out = format!("* {}: made from the schematic by ICLP\n", self.name);
        out += "* Each transistor: name, drain, gate, source, body, model, width and length.\n";
        let _ = write!(out, ".subckt {}", word(&self.name));
        // The supplies last, as is usual.
        let is_supply = |i: usize| tech.devices.iter().any(|d| d.is_body(&nets[i]));
        let mut pins = self.pins.clone();
        pins.sort_by_key(|i| (is_supply(*i), nets[*i].clone()));
        for i in pins {
            let _ = write!(out, " {}", nets[i]);
        }
        out.push('\n');
        for p in &self.parts {
            let d = &tech.devices[p.device];
            let body = nets.iter().find(|n| d.is_body(n)).unwrap_or(&d.body);
            let [a, b] = p.ends.map(|e| &nets[e]);
            let gate = &nets[p.gate];
            let _ = write!(
                out,
                "{} {a} {gate} {b} {} {}",
                word(&p.name),
                word(body),
                word(&d.name)
            );
            for (letter, size) in [("W", p.width), ("L", p.length)] {
                if let Some(dbu) = size {
                    let _ = write!(out, " {letter}={}", microns(dbu, tech));
                }
            }
            out.push('\n');
        }
        let _ = writeln!(out, ".ends {}", word(&self.name));
        out
    }
}

fn microns(dbu: f64, tech: &Technology) -> String {
    let um = dbu / f64::from(tech.dbu_per_micron);
    // Whole picometres, without the noise of binary fractions.
    format!("{}u", (um * 1e6).round() / 1e6)
}

/// A name that every SPICE program can read. `0` always means ground, so
/// nothing else may be called that.
fn word(name: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_[]<>.+-#!".contains(c);
    let out: String = name
        .chars()
        .map(|c| if plain(c) { c } else { '_' })
        .collect();
    match out.chars().next() {
        Some(c) if c.is_ascii_alphanumeric() && out != "0" => out,
        _ => format!("n{out}"),
    }
}

/// `name`, or `name_2` and so on if another net has it. SPICE doesn't tell
/// capitals from small letters.
fn unique(name: &str, taken: &mut HashSet<String>) -> String {
    let mut out = name.to_owned();
    let mut n = 2;
    while !taken.insert(out.to_lowercase()) {
        out = format!("{name}_{n}");
        n += 1;
    }
    out
}
