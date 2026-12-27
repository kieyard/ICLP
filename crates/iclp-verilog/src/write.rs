// SPDX-License-Identifier: GPL-2.0-or-later
//! Writes a cell as Verilog, with a module for every cell in its schematic.

use crate::parse::needs_escape;
use iclp_db::{CellId, Library, Schematic, Symbol, wire_key, wire_names};
use iclp_extract::Netlist;
use iclp_schematic::{Wiring, is_supply, share};
use iclp_tech::{Channel, Technology};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt::Write as _;

const ABOUT: &str = "\
// An nmos is on while its gate is 1, and a pmos while it is 0. In the brackets are the
// drain, the source and the gate. W and L are in micrometres.
";

const BOTH_WAYS: &str = "\
// tranif1 and tranif0 are the same, for those that signals pass in both directions.
";

/// Two ends and a gate: a transistor of a module, and whether it is an NMOS.
type Switch = (bool, [usize; 3]);

/// Which end of each transistor is the source: 0 or 1. `None` for one that works
/// both ways, such as in a transmission gate.
///
/// In a gate, it is the end that is nearer to the supply. The way there ends at
/// wires that are used outside of the gate, which `ends_at` lists.
///
/// Verilog could do without that and say `tranif1` for all of them. But Icarus
/// Verilog 12 is one step behind if one of those switches another.
fn sources(all: &[Switch], supply: &[Option<bool>], ends_at: &[bool]) -> Vec<Option<usize>> {
    let mut on: Vec<Vec<usize>> = vec![Vec::new(); supply.len()];
    for (i, (_, joins)) in all.iter().enumerate() {
        joins[..2].iter().for_each(|n| on[*n].push(i));
    }
    let mut out = vec![None; all.len()];
    for nmos in [false, true] {
        // How many transistors there are to the supply.
        let mut far = vec![usize::MAX; supply.len()];
        // An NMOS pulls to 0, and a PMOS to 1.
        let start = (0..supply.len()).filter(|n| supply[*n] == Some(!nmos));
        let mut next: VecDeque<usize> = start.collect();
        next.iter().for_each(|n| far[*n] = 0);
        while let Some(net) = next.pop_front() {
            for i in &on[net] {
                let (kind, joins) = all[*i];
                let there = if joins[0] == net { joins[1] } else { joins[0] };
                if kind != nmos || supply[there].is_some() {
                    continue;
                }
                if far[there] == usize::MAX {
                    far[there] = far[net] + 1;
                    if !ends_at[there] {
                        next.push_back(there);
                    }
                }
                if far[there] > far[net] {
                    out[*i] = Some(usize::from(joins[1] == net));
                }
            }
        }
    }
    out
}

/// A name as Verilog wants it.
fn word(name: &str) -> String {
    // A name with other characters in it ends with a space.
    match needs_escape(name) {
        true => format!("\\{} ", name.replace(char::is_whitespace, "_")),
        false => name.to_owned(),
    }
}

/// The letters and the number of A7 or A[7]. A07 isn't one of them.
fn numbered(name: &str) -> Option<(String, usize)> {
    let key = match name.strip_suffix(']').and_then(|n| n.split_once('[')) {
        Some((stem, n)) => format!("{stem}{n}"),
        None => name.to_owned(),
    };
    let stem = key.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &key[stem.len()..];
    let plain = digits == "0" || !digits.starts_with('0');
    (plain && !stem.is_empty()).then(|| Some((stem.to_owned(), digits.parse().ok()?)))?
}

/// Wires with one name: a single one, or several with numbers, the lowest first.
struct Bundle {
    name: String,
    nets: Vec<usize>,
    /// Whether it has numbers.
    many: bool,
}

impl Bundle {
    /// `[7:0] A`
    fn declared(&self) -> String {
        match self.many {
            true => format!("[{}:0] {}", self.nets.len() - 1, word(&self.name)),
            false => word(&self.name),
        }
    }
}

/// How the wires of a module are written.
struct Names {
    bundles: Vec<Bundle>,
    /// The bundle and the place in it, for each net.
    place: Vec<(usize, usize)>,
    taken: HashSet<String>,
}

/// A name that isn't taken yet.
fn unique(name: &str, taken: &mut HashSet<String>) -> String {
    let mut out = name.to_owned();
    let mut n = 1;
    while !taken.insert(out.clone()) {
        n += 1;
        out = format!("{name}_{n}");
    }
    out
}

impl Names {
    /// Puts A0 to A7 together as `A[7:0]`, if they are all of the same `kind`.
    fn new(nets: &[(String, usize)]) -> Names {
        let mut stems: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        let mut taken = HashSet::new();
        for (i, (name, _)) in nets.iter().enumerate() {
            match numbered(name) {
                Some((stem, n)) => stems.entry(stem).or_default().push((n, i)),
                None => _ = taken.insert(name.clone()),
            }
        }
        let mut out = Names {
            bundles: Vec::new(),
            place: vec![(usize::MAX, 0); nets.len()],
            taken,
        };
        for (stem, mut all) in stems {
            all.sort_unstable();
            let kind = nets[all[0].1].1;
            let whole = all.iter().enumerate().all(|(i, (n, _))| i == *n);
            let same = all.iter().all(|(_, i)| nets[*i].1 == kind);
            if all.len() > 1 && whole && same && out.taken.insert(stem.clone()) {
                for (n, i) in &all {
                    out.place[*i] = (out.bundles.len(), *n);
                }
                out.bundles.push(Bundle {
                    name: stem,
                    nets: all.into_iter().map(|a| a.1).collect(),
                    many: true,
                });
            }
        }
        let mut once = HashSet::new();
        for (i, (name, _)) in nets.iter().enumerate() {
            if out.place[i].0 != usize::MAX {
                continue;
            }
            // Those without a number are in there already, for the first time.
            let name = match numbered(name).is_none() && once.insert(name) {
                true => name.clone(),
                false => unique(name, &mut out.taken),
            };
            out.place[i] = (out.bundles.len(), 0);
            out.bundles.push(Bundle {
                name,
                nets: vec![i],
                many: false,
            });
        }
        out
    }

    /// Some nets, from the lowest bit up, as short as possible.
    fn text(&self, nets: &[usize]) -> String {
        let mut items = Vec::new();
        let mut rest = nets;
        while let Some(last) = rest.last() {
            let (bundle, bit) = self.place[*last];
            let b = &self.bundles[bundle];
            let same = rest.iter().rev().take_while(|n| *n == last).count();
            let down = rest.iter().rev().zip((0..=bit).rev());
            let down = down
                .take_while(|(n, i)| self.place[**n] == (bundle, *i))
                .count();
            let name = word(&b.name);
            let (text, count) = match () {
                () if b.many && down == b.nets.len() => (name, down),
                () if down > 1 => (format!("{name}[{bit}:{}]", bit + 1 - down), down),
                () => {
                    let one = match b.many {
                        true => format!("{name}[{bit}]"),
                        false => name,
                    };
                    match same {
                        1 => (one, 1),
                        n => (format!("{{{n}{{{one}}}}}"), n),
                    }
                }
            };
            items.push(text);
            rest = &rest[..rest.len() - count];
        }
        match &items[..] {
            [one] => one.clone(),
            _ => format!("{{{}}}", items.join(", ")),
        }
    }
}

/// The pins of a module that is written already: each with its wires, from the
/// lowest bit up.
type Ports = Vec<(String, Vec<String>)>;

struct Writer<'a> {
    lib: &'a Library,
    tech: &'a Technology,
    done: HashMap<CellId, Ports>,
    out: String,
    transistors: bool,
    both_ways: bool,
}

/// Writes a cell as structural Verilog. Every cell in its schematic becomes a
/// module of its own. One without a schematic is written with the transistors
/// of its layout. Supplies aren't pins, as every module knows them by name.
pub fn write(lib: &Library, cell: CellId, tech: &Technology) -> Result<String, String> {
    let title = lib.cell(cell).ok_or("the cell is gone")?.name();
    let mut writer = Writer {
        lib,
        tech,
        done: HashMap::new(),
        out: String::new(),
        transistors: false,
        both_ways: false,
    };
    writer.module(cell)?;
    let mut about = String::new();
    if writer.transistors {
        about += ABOUT;
    }
    if writer.both_ways {
        about += BOTH_WAYS;
    }
    let title = title.replace(char::is_control, " ");
    Ok(format!("// {title}: made by ICLP\n{about}{}", writer.out))
}

/// Something in a module: what it is, what it is called, and what is on its pins.
struct Line {
    kind: String,
    name: String,
    copies: u32,
    pins: String,
}

impl Writer<'_> {
    fn module(&mut self, cell: CellId) -> Result<(), String> {
        if self.done.contains_key(&cell) {
            return Ok(());
        }
        let c = self.lib.cell(cell).ok_or("a cell in it is gone")?;
        // Which pins are inputs, only the transistors say.
        let circuit = iclp_schematic::netlist(self.lib, cell, self.tech)?;
        let inputs = self.inputs(&circuit);
        let Some(s) = c.schematic() else {
            let nets = circuit.nets.iter().enumerate();
            let nets: Vec<(String, usize)> = nets
                .map(|(i, n)| {
                    (
                        n.clone(),
                        self.kind(n, circuit.pins.contains(&i), inputs[i]),
                    )
                })
                .collect();
            let names = Names::new(&nets);
            let all = circuit
                .parts
                .iter()
                .map(|p| (p.device, [p.ends[0], p.ends[1], p.gate]));
            let sources = self.sources(&all.collect::<Vec<_>>(), &nets, &[]);
            let mut lines = Vec::new();
            for (p, source) in circuit.parts.iter().zip(sources) {
                let ends = [p.ends[0], p.ends[1], p.gate];
                let size = (p.width, p.length);
                lines.push(self.transistor(&p.name, (p.device, source), size, ends, &names));
            }
            self.finish(cell, &nets, names, lines);
            return Ok(());
        };
        let wiring = Wiring::new(s, self.tech);
        // The first wires of the circuit are the ones that are drawn.
        let nets = wiring.nets.iter().enumerate();
        let nets: Vec<(String, usize)> = nets
            .map(|(i, n)| (n.name.clone(), self.kind(&n.name, n.pin, inputs[i])))
            .collect();
        let names = Names::new(&nets);
        let lines = self.drawn(s, &wiring, &nets, &names)?;
        self.finish(cell, &nets, names, lines);
        Ok(())
    }

    /// 0 for a wire inside, 1 and 2 for inputs and outputs, 3 and 4 for supplies
    /// that are 0 and 1.
    fn kind(&self, name: &str, pin: bool, input: bool) -> usize {
        let device = self.tech.devices.iter().find(|d| d.is_body(name));
        match (device.map(|d| d.channel), pin, input) {
            (Some(Channel::N), ..) => 3,
            (Some(Channel::P), ..) => 4,
            (_, true, true) => 1,
            (_, true, false) => 2,
            _ => 0,
        }
    }

    fn inputs(&self, circuit: &Netlist) -> Vec<bool> {
        let nets = circuit.nets.iter();
        let supply: Vec<bool> = nets.map(|n| is_supply(n, self.tech)).collect();
        let parts = circuit.parts.iter();
        let parts: Vec<iclp_extract::Joins> = parts
            .map(|p| (self.tech.devices[p.device].channel, p.gate, p.ends))
            .collect();
        iclp_extract::inputs(&supply, &parts)
    }

    /// The source of each transistor, as in [`sources`]. `used` are more wires
    /// that go to something else.
    fn sources(
        &self,
        all: &[(usize, [usize; 3])],
        nets: &[(String, usize)],
        used: &[usize],
    ) -> Vec<Option<usize>> {
        let kinds = nets.iter().map(|(_, kind)| match kind {
            3 => Some(false),
            4 => Some(true),
            _ => None,
        });
        let mut ends_at: Vec<bool> = nets.iter().map(|n| n.1 != 0).collect();
        used.iter().for_each(|n| ends_at[*n] = true);
        all.iter().for_each(|(_, joins)| ends_at[joins[2]] = true);
        let is_nmos = |d: usize| self.tech.devices[d].channel == Channel::N;
        let all: Vec<Switch> = all.iter().map(|(d, joins)| (is_nmos(*d), *joins)).collect();
        sources(&all, &kinds.collect::<Vec<_>>(), &ends_at)
    }

    /// `ends` are its two ends and its gate, and `source` says which end is the
    /// source, if it is only one of them.
    fn transistor(
        &mut self,
        name: &str,
        (device, source): (usize, Option<usize>),
        (width, length): (Option<f64>, Option<f64>),
        mut ends: [usize; 3],
        names: &Names,
    ) -> Line {
        self.transistors = true;
        let d = &self.tech.devices[device];
        let um = |v: f64| {
            // Without the noise of dividing.
            let v = v / f64::from(self.tech.dbu_per_micron);
            (v * 1e6).round() / 1e6
        };
        let mut about = Vec::new();
        about.extend(width.map(|w| format!("W=\"{}\"", um(w))));
        about.extend(length.map(|l| format!("L=\"{}\"", um(l))));
        let mut same = self.tech.devices.iter().filter(|o| o.channel == d.channel);
        if same.next().is_some_and(|first| first.name != d.name) {
            about.push(format!("model=\"{}\"", d.name));
        }
        if source == Some(0) {
            ends.swap(0, 1);
        }
        self.both_ways |= source.is_none();
        let kind = match (d.channel, source) {
            (Channel::N, Some(_)) => "nmos",
            (Channel::P, Some(_)) => "pmos",
            (Channel::N, None) => "tranif1",
            (Channel::P, None) => "tranif0",
        };
        let about = match about.is_empty() {
            true => String::new(),
            false => format!("(* {} *) ", about.join(", ")),
        };
        Line {
            kind: format!("{about}{kind}"),
            name: name.to_owned(),
            copies: 1,
            pins: ends.map(|j| names.text(&[j])).join(", "),
        }
    }

    /// The parts of a schematic. Writes the modules for its cells first.
    fn drawn(
        &mut self,
        s: &Schematic,
        wiring: &Wiring,
        nets: &[(String, usize)],
        names: &Names,
    ) -> Result<Vec<Line>, String> {
        let mut used = Vec::new();
        let mut all = Vec::new();
        for (part, joins) in s.parts.iter().zip(&wiring.parts) {
            match &part.symbol {
                Symbol::Transistor { device, .. } => {
                    let place = self.tech.devices.iter().position(|d| d.name == *device);
                    let place = place.ok_or_else(|| {
                        format!("{} has no transistor called {device}", self.tech.name)
                    })?;
                    all.push((place, [joins[1][0], joins[2][0], joins[0][0]]));
                }
                _ => used.extend(joins.iter().flatten()),
            }
        }
        let sources = self.sources(&all, nets, &used);
        let mut transistors = all.into_iter().zip(sources);
        let mut lines = Vec::new();
        for (i, part) in s.parts.iter().enumerate() {
            let (title, joins) = (&wiring.names[i], &wiring.parts[i]);
            match &part.symbol {
                Symbol::Transistor { width, length, .. } => {
                    let Some(((device, ends), source)) = transistors.next() else {
                        continue;
                    };
                    let size = (Some(*width as f64), Some(*length as f64));
                    lines.push(self.transistor(title, (device, source), size, ends, names));
                }
                Symbol::Cell {
                    cell,
                    left,
                    right,
                    copies,
                } => {
                    self.module(*cell)?;
                    let copies = *copies as usize;
                    // The nets on each pin, for one copy after the other.
                    let mut on: HashMap<String, Vec<usize>> = HashMap::new();
                    for (pin, wires) in left.iter().chain(right).zip(joins) {
                        let bits = wire_names(pin);
                        for copy in 0..copies {
                            let own = share(wires, bits.len(), copies, copy).ok_or_else(|| {
                                format!("the line on pin {pin} of {title} doesn't fit")
                            })?;
                            for (bit, net) in bits.iter().rev().zip(own) {
                                on.entry(wire_key(bit)).or_default().push(*net);
                            }
                        }
                    }
                    let mut pins = Vec::new();
                    for (port, bits) in &self.done[cell] {
                        let bits: Option<Vec<&Vec<usize>>> =
                            bits.iter().map(|b| on.get(b)).collect();
                        // One that isn't on the symbol yet isn't joined to anything.
                        let Some(bits) = bits else { continue };
                        let mut nets: Vec<usize> = Vec::new();
                        for copy in 0..copies {
                            nets.extend(bits.iter().map(|b| b[copy]));
                        }
                        let one = &nets[..bits.len()];
                        if nets.chunks(bits.len()).all(|c| c == one) {
                            nets.truncate(bits.len());
                        }
                        pins.push(format!(".{}({})", word(port), names.text(&nets)));
                    }
                    let name = self.lib.cell(*cell).map_or("?", |c| c.name());
                    lines.push(Line {
                        kind: word(name),
                        name: title.clone(),
                        copies: copies as u32,
                        pins: pins.join(", "),
                    });
                }
                _ => {}
            }
        }
        Ok(lines)
    }

    /// Writes a module, now that everything in it is known.
    fn finish(
        &mut self,
        cell: CellId,
        nets: &[(String, usize)],
        mut names: Names,
        lines: Vec<Line>,
    ) {
        let title = self.lib.cell(cell).map_or("?", |c| c.name());
        let kind = |b: &Bundle| nets[b.nets[0]].1;
        let of = |wanted: usize| names.bundles.iter().filter(move |b| kind(b) == wanted);
        let mut ports = Ports::new();
        let mut pins = Vec::new();
        for (kind, direction) in [(1, "input"), (2, "output")] {
            for b in of(kind) {
                pins.push(format!("    {direction} {}", b.declared()));
                let bits = b.nets.iter().map(|n| wire_key(&nets[*n].0));
                ports.push((b.name.clone(), bits.collect()));
            }
        }
        let mut out = format!("\nmodule {}(\n{}\n);\n", word(title), pins.join(",\n"));
        for (kind, start) in [(3, "supply0"), (4, "supply1"), (0, "wire")] {
            for b in of(kind) {
                let _ = writeln!(out, "    {start} {};", b.declared());
            }
        }
        for l in lines {
            // Wires and parts can't have the same name.
            let name = word(&unique(&l.name, &mut names.taken));
            let copies = match l.copies {
                1 => String::new(),
                n => format!(" [{}:0]", n - 1),
            };
            let _ = writeln!(out, "    {} {name}{copies}({});", l.kind, l.pins);
        }
        out.push_str("endmodule\n");
        self.out.push_str(&out);
        self.done.insert(cell, ports);
    }
}
