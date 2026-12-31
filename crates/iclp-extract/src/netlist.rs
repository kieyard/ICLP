// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Circuit, CpuPart, CpuPartKind, Nets, Transistor};
use iclp_geom::{Point, Region};
use iclp_tech::{Channel, Technology};
use std::collections::{BTreeSet, HashMap};

/// The most transistors to read from one netlist.
const MOST: usize = 100_000;
/// How deep subcircuits can be inside each other.
const DEEPEST: usize = 50;

/// A circuit as text gives it: transistors and the names of the wires that they
/// join, without any geometry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Netlist {
    /// What it is called.
    pub name: String,
    /// The wires' names.
    pub nets: Vec<String>,
    /// The wires that can be connected from outside.
    pub pins: Vec<usize>,
    /// The wires that a transistor's body is joined to.
    pub bodies: Vec<usize>,
    /// The transistors.
    pub parts: Vec<Part>,
    /// The memories and registers of a processor. There are no transistors for
    /// the memories.
    pub blocks: Vec<CpuPart>,
    /// What was left out, in sentences.
    pub notes: Vec<String>,
    /// Whether it comes from a schematic rather than from text. Then the parts
    /// have no line numbers.
    pub drawn: bool,
}

/// One transistor of a [`Netlist`].
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Its name. In a subcircuit, that comes first, as in `X1.M2`.
    pub name: String,
    /// The line it is on, counting from 1. 0 in a schematic.
    pub line: usize,
    /// What kind it is: a place in [`Technology::devices`].
    pub device: usize,
    /// The net that switches it on and off.
    pub gate: usize,
    /// The source and the drain, which are interchangeable.
    pub ends: [usize; 2],
    /// Its width in database units, if it is given.
    pub width: Option<f64>,
    /// Its length in database units, if it is given.
    pub length: Option<f64>,
}

/// A line that isn't inside another: its number and its words.
type Line = (usize, Vec<String>);

#[derive(Default)]
struct Subcircuit {
    name: String,
    pins: Vec<String>,
    lines: Vec<Line>,
}

impl Netlist {
    /// Which wire of [`from_circuit`](Self::from_circuit) each wire of a layout is.
    pub fn places(circuit: &Circuit) -> Vec<usize> {
        let mut known: HashMap<String, usize> = HashMap::new();
        let mut next = 0;
        let place = circuit.nets.iter().map(|net| {
            let at = match net.names.first() {
                Some(n) => *known.entry(n.to_ascii_lowercase()).or_insert(next),
                None => next,
            };
            next += usize::from(at == next);
            at
        });
        place.collect()
    }

    /// The circuit of a layout. Wires with the same name count as one, as they
    /// do for whoever uses the cell.
    pub fn from_circuit(circuit: &Circuit, name: &str, tech: &Technology) -> Netlist {
        let nets = &circuit.nets;
        let mut out = Netlist {
            name: name.to_owned(),
            ..Netlist::default()
        };
        let place = Netlist::places(circuit);
        for (i, net) in nets.iter().enumerate() {
            let at = place[i];
            if at == out.nets.len() {
                let name = net.names.first().cloned();
                out.nets.push(name.unwrap_or_else(|| format!("net{i}")));
            }
            let is_pin = |l: &iclp_db::LabelId| nets.label(*l).is_some_and(|l| l.pin);
            if net.labels.iter().any(is_pin) && !out.pins.contains(&at) {
                out.pins.push(at);
            }
        }
        for t in &circuit.transistors {
            out.parts.push(Part {
                name: format!("M{}", t.number),
                line: 0,
                device: t.device,
                gate: place[t.gate],
                ends: [place[t.source], place[t.drain]],
                width: Some(t.width),
                length: Some(t.length),
            });
        }
        out.find_bodies(tech);
        out
    }

    /// The wires that it needs to be told the level of, as [`inputs`](crate::inputs)
    /// finds them. What a memory drives is also one, as nothing here does.
    pub fn inputs(&self, tech: &Technology) -> Vec<bool> {
        let is_supply = |n: &String| tech.devices.iter().any(|d| d.is_body(n));
        let supply: Vec<bool> = self.nets.iter().map(is_supply).collect();
        let parts = self.parts.iter();
        let joins = parts.map(|p| (tech.devices[p.device].channel, p.gate, p.ends));
        let mut out = crate::inputs(&supply, &joins.collect::<Vec<_>>());
        let itself = CpuPartKind::of(&self.name, []).filter(|_| self.parts.is_empty());
        if let Some(kind) = itself {
            // Seen from outside, it is the other way round.
            for pin in &self.pins {
                out[*pin] = !supply[*pin] && !kind.drives(&self.nets[*pin]);
            }
        }
        let mut has_end = vec![false; self.nets.len()];
        for net in self.parts.iter().flat_map(|p| p.ends) {
            has_end[net] = true;
        }
        let memories = || self.blocks.iter().filter(|b| b.kind.is_memory());
        for net in memories().flat_map(|b| &b.pins).map(|p| p.1) {
            out[net] |= !supply[net] && !has_end[net];
        }
        out
    }

    /// Whether this is the same circuit as another, with the same names for the
    /// wires that can be connected from outside.
    pub fn is_same(&self, other: &Netlist, tech: &Technology) -> bool {
        let names = |n: &Netlist| -> Vec<String> {
            let pins = n.pins.iter();
            pins.map(|p| n.nets[*p].to_ascii_lowercase()).collect()
        };
        let known = names(other);
        if names(self).iter().any(|n| !known.contains(n)) {
            return false;
        }
        let nets = self.nets.iter().map(|n| Some(n.clone()));
        let mut mine = Circuit {
            nets: Nets::from_names(nets),
            ..Circuit::default()
        };
        for (i, p) in self.parts.iter().enumerate() {
            mine.transistors.push(Transistor {
                number: i + 1,
                device: p.device,
                channel: Region::new(),
                gate: p.gate,
                source: p.ends[0],
                drain: p.ends[1],
                source_at: Point::new(0, 0),
                drain_at: Point::new(0, 0),
                width: p.width.unwrap_or(0.0),
                length: p.length.unwrap_or(0.0),
            });
        }
        crate::compare(&mine, other, tech).differences.is_empty()
    }

    /// Notes which wires are the ones that the transistors' bodies are on.
    pub fn find_bodies(&mut self, tech: &Technology) {
        let used: BTreeSet<usize> = self.parts.iter().map(|p| p.device).collect();
        let is_body = |n: &usize| {
            used.iter()
                .any(|d| tech.devices[*d].is_body(&self.nets[*n]))
        };
        self.bodies = (0..self.nets.len()).filter(is_body).collect();
    }

    /// Reads a SPICE netlist. If it has several subcircuits, `cell` says which
    /// to take. Without that, or if there is none of that name, it is the one
    /// that no other uses.
    pub fn from_spice(
        text: &str,
        cell: Option<&str>,
        tech: &Technology,
    ) -> Result<Netlist, String> {
        let (outside, subs) = split(text)?;
        let top = if subs.is_empty() {
            &outside
        } else {
            let named = cell.and_then(|c| subs.values().find(|s| s.name.eq_ignore_ascii_case(c)));
            match named {
                Some(s) => s,
                None => only_top(&subs, &outside)?,
            }
        };
        let mut reader = Reader {
            subs: &subs,
            tech,
            out: Netlist {
                name: top.name.clone(),
                ..Netlist::default()
            },
            ignored: Vec::new(),
        };
        let mut nets = HashMap::new();
        for pin in &top.pins {
            let net = reader.net(&mut nets, pin, "");
            if reader.out.pins.contains(&net) {
                return Err(format!("{} has two pins called {pin}", top.name));
            }
            reader.out.pins.push(net);
        }
        reader.read(top, "", &mut nets, 0)?;
        let mut out = reader.out;
        if out.parts.is_empty() {
            return Err("there are no transistors in it".into());
        }
        if !reader.ignored.is_empty() {
            out.notes.push(format!(
                "Only transistors are compared, so these were left out: {}.",
                reader.ignored.join(", ")
            ));
        }
        Ok(out)
    }
}

/// Splits a file into subcircuits, by their name in small letters, and what is
/// outside of them.
fn split(text: &str) -> Result<(Subcircuit, HashMap<String, Subcircuit>), String> {
    let mut lines: Vec<(usize, String)> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.split(';').next().unwrap_or("");
        let line = line.split(" $").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('*') || line.starts_with('$') {
            continue;
        }
        match (line.strip_prefix('+'), lines.last_mut()) {
            (Some(more), Some(last)) => {
                last.1.push(' ');
                last.1.push_str(more);
            }
            (Some(_), None) => return Err(format!("line {}: + has no line before it", i + 1)),
            _ => lines.push((i + 1, line.to_owned())),
        }
    }
    let mut outside = Subcircuit {
        name: "the netlist".into(),
        ..Subcircuit::default()
    };
    let mut subs: HashMap<String, Subcircuit> = HashMap::new();
    let mut open: Option<(usize, Subcircuit)> = None;
    for (n, line) in lines {
        // `W = 1u` is the same as `W=1u`.
        let line = line.replace('=', " = ");
        let mut words: Vec<String> = Vec::new();
        let mut after_equals = false;
        for w in line.split_whitespace() {
            match words.last_mut() {
                Some(last) if w == "=" || after_equals => last.push_str(w),
                _ => words.push(w.to_owned()),
            }
            after_equals = w == "=";
        }
        let first = words[0].to_lowercase();
        match first.as_str() {
            ".subckt" => {
                if let Some((start, _)) = open {
                    return Err(format!(
                        "line {n}: a subcircuit starts before the one from line {start} ends"
                    ));
                }
                let name = words
                    .get(1)
                    .ok_or(format!("line {n}: .subckt needs a name"))?;
                let plain = |w: &&String| !w.contains('=');
                let sub = Subcircuit {
                    name: name.clone(),
                    pins: words[2..].iter().filter(plain).cloned().collect(),
                    lines: Vec::new(),
                };
                open = Some((n, sub));
            }
            ".ends" => {
                let (_, sub) = open
                    .take()
                    .ok_or(format!("line {n}: .ends without a .subckt"))?;
                let name = sub.name.to_lowercase();
                if subs.contains_key(&name) {
                    return Err(format!(
                        "line {n}: there are two subcircuits called {}",
                        sub.name
                    ));
                }
                subs.insert(name, sub);
            }
            ".end" => break,
            ".include" | ".inc" | ".lib" => {
                return Err(format!(
                    "line {n}: {first} can't be followed. Put everything in one file"
                ));
            }
            _ if first.starts_with('.') => {}
            _ => match &mut open {
                Some((_, sub)) => sub.lines.push((n, words)),
                None => outside.lines.push((n, words)),
            },
        }
    }
    if let Some((n, sub)) = open {
        return Err(format!("{} on line {n} has no .ends", sub.name));
    }
    Ok((outside, subs))
}

/// The subcircuit that no other one uses.
fn only_top<'a>(
    subs: &'a HashMap<String, Subcircuit>,
    outside: &Subcircuit,
) -> Result<&'a Subcircuit, String> {
    let uses = |line: &Line, name: &str| {
        let is = line.1[0].to_lowercase().starts_with('x');
        is && line.1[1..].iter().any(|w| w.to_lowercase() == name)
    };
    let mut tops: Vec<&Subcircuit> = subs
        .iter()
        .filter(|(name, _)| {
            let mut lines = subs.values().flat_map(|s| &s.lines);
            !lines.any(|l| uses(l, name))
        })
        .map(|s| s.1)
        .collect();
    tops.sort_by(|a, b| a.name.cmp(&b.name));
    if tops.len() > 1 {
        // One that the lines outside try out.
        let tried: Vec<&&Subcircuit> = tops
            .iter()
            .filter(|s| {
                let name = s.name.to_lowercase();
                outside.lines.iter().any(|l| uses(l, &name))
            })
            .collect();
        if let [one] = tried[..] {
            return Ok(one);
        }
    }
    match tops[..] {
        [one] => Ok(one),
        [] => Err("its subcircuits all use each other".into()),
        _ => {
            let names: Vec<&str> = tops.iter().map(|s| s.name.as_str()).collect();
            Err(format!(
                "it has several circuits: {}. Give the cell the same name as the one to \
                 compare it with",
                names.join(", ")
            ))
        }
    }
}

struct Reader<'a> {
    subs: &'a HashMap<String, Subcircuit>,
    tech: &'a Technology,
    out: Netlist,
    ignored: Vec<String>,
}

impl Reader<'_> {
    /// The number of a wire, by its name inside a subcircuit.
    fn net(&mut self, nets: &mut HashMap<String, usize>, name: &str, inside: &str) -> usize {
        // SPICE doesn't tell capitals from small letters.
        let next = self.out.nets.len();
        let net = *nets.entry(name.to_lowercase()).or_insert(next);
        if net == next {
            self.out.nets.push(format!("{inside}{name}"));
        }
        net
    }

    fn read(
        &mut self,
        sub: &Subcircuit,
        inside: &str,
        nets: &mut HashMap<String, usize>,
        depth: usize,
    ) -> Result<(), String> {
        for (n, words) in &sub.lines {
            let done = self.line(*n, words, inside, nets, depth);
            // The first line of a file can be a title.
            if *n > 1 || done.is_ok() {
                done?;
            }
        }
        Ok(())
    }

    fn line(
        &mut self,
        n: usize,
        words: &[String],
        inside: &str,
        nets: &mut HashMap<String, usize>,
        depth: usize,
    ) -> Result<(), String> {
        let name = &words[0];
        let (values, plain): (Vec<&String>, Vec<&String>) =
            words[1..].iter().partition(|w| w.contains('='));
        let kind = name.chars().next().map(|c| c.to_ascii_lowercase());
        if !matches!(kind, Some('m' | 'x')) {
            if n > 1 {
                self.ignored.push(format!("{inside}{name}"));
            }
            return Ok(());
        }
        let Some((model, wires)) = plain.split_last() else {
            return Err(format!("line {n}: {name} isn't connected to anything"));
        };
        if kind == Some('x')
            && let Some(sub) = self.subs.get(&model.to_lowercase())
        {
            if wires.len() != sub.pins.len() {
                return Err(format!(
                    "line {n}: {} has {} pins, but {name} connects {}",
                    sub.name,
                    sub.pins.len(),
                    wires.len()
                ));
            }
            if depth == DEEPEST {
                return Err(format!("line {n}: {} is inside itself", sub.name));
            }
            let mut its = HashMap::new();
            for (pin, wire) in sub.pins.iter().zip(wires) {
                let net = self.net(nets, wire, inside);
                its.insert(pin.to_lowercase(), net);
            }
            return self.read(sub, &format!("{inside}{name}."), &mut its, depth + 1);
        }
        // Foundries wrap their transistors in subcircuits, so X can be one.
        let Some(device) = device(model, self.tech) else {
            return Err(format!(
                "line {n}: {model} isn't a transistor or a subcircuit in this file"
            ));
        };
        let &[drain, gate, source, body] = wires else {
            return Err(format!(
                "line {n}: {name} needs four wires (drain, gate, source and body) before {model}, \
                 but has {}",
                wires.len()
            ));
        };
        let value = |key: &str| -> Result<Option<f64>, String> {
            let mut all = values.iter().filter_map(|w| w.split_once('='));
            let Some((_, v)) = all.find(|(k, _)| k.eq_ignore_ascii_case(key)) else {
                return Ok(None);
            };
            match number(v).filter(|v| *v > 0.0) {
                Some(v) => Ok(Some(v)),
                None => Err(format!("line {n}: {key}={v} isn't a size")),
            }
        };
        let dbu = |metres: f64| {
            // Nobody means a transistor of half a metre: that is in micrometres.
            let um = if metres < 1e-3 { metres * 1e6 } else { metres };
            um * f64::from(self.tech.dbu_per_micron)
        };
        let side_by_side = value("M")?.unwrap_or(1.0);
        let part = Part {
            name: format!("{inside}{name}"),
            line: n,
            device,
            gate: 0,
            ends: [0, 0],
            width: value("W")?.map(|w| dbu(w) * side_by_side),
            length: value("L")?.map(dbu),
        };
        if self.out.parts.len() == MOST {
            return Err(format!("it has more than {MOST} transistors"));
        }
        let [drain, gate, source] = [drain, gate, source].map(|w| self.net(nets, w, inside));
        let body = self.net(nets, body, inside);
        if !self.out.bodies.contains(&body) {
            self.out.bodies.push(body);
        }
        self.out.parts.push(Part {
            gate,
            ends: [source, drain],
            ..part
        });
        Ok(())
    }
}

/// The technology's transistor that a model stands for: the one of that name, or
/// whose name is part of it, as in `sky130_fd_pr__nfet_01v8`, or else the first
/// with that kind of channel.
fn device(model: &str, tech: &Technology) -> Option<usize> {
    let model = model.to_lowercase();
    let names = tech.devices.iter().enumerate();
    let names = names.filter(|(_, d)| model.contains(&d.name.to_lowercase()));
    // The longest, because `pfet_01v8` is also part of `pfet_01v8_hvt`.
    if let Some((i, _)) = names.max_by_key(|(_, d)| d.name.len()) {
        return Some(i);
    }
    let has = |parts: [&str; 3]| parts.iter().any(|p| model.contains(p));
    let channel = if model == "p" || has(["pmos", "pfet", "pch"]) {
        Channel::P
    } else if model == "n" || has(["nmos", "nfet", "nch"]) {
        Channel::N
    } else {
        return None;
    };
    tech.devices.iter().position(|d| d.channel == channel)
}

/// A number the way SPICE writes it, such as `0.6u` or `600n`.
fn number(text: &str) -> Option<f64> {
    let text = text.to_lowercase();
    let is_digit = |c: char| c.is_ascii_digit() || ".+-".contains(c);
    let mut end = text.find(|c| !is_digit(c)).unwrap_or(text.len());
    // An exponent, as in 6e-7.
    if let Some(rest) = text[end..].strip_prefix('e') {
        let long = rest.find(|c| !is_digit(c)).unwrap_or(rest.len());
        if long > 0 {
            end += 1 + long;
        }
    }
    let value: f64 = text[..end].parse().ok()?;
    let unit = &text[end..];
    let scale = match unit.chars().next() {
        _ if unit.starts_with("meg") => 1e6,
        Some('f') => 1e-15,
        Some('p') => 1e-12,
        Some('n') => 1e-9,
        Some('u' | 'µ') => 1e-6,
        Some('m') => 1e-3,
        None => 1.0,
        Some(_) => return None,
    };
    let value = value * scale;
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn numbers() {
        let near = |a: f64, b: f64| (a / b - 1.0).abs() < 1e-9;
        for (text, value) in [
            ("0.6u", 6e-7),
            ("600n", 6e-7),
            ("6e-7", 6e-7),
            ("6E-1um", 6e-7),
        ] {
            assert!(near(number(text).unwrap(), value), "{text}");
        }
        assert_eq!(number("2"), Some(2.0));
        assert_eq!(
            (number("wide"), number(""), number("1x")),
            (None, None, None)
        );
    }
}
