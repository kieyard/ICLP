// SPDX-License-Identifier: GPL-2.0-or-later
//! Goes from a Verilog file down to its transistors.

use crate::{Flat, Gate, Kind, read};
use iclp_extract::{CpuPart, CpuPartKind, Known, Netlist, Part};
use iclp_tech::{Channel, Technology};
use std::collections::HashMap;
use std::rc::Rc;

/// The most transistors in one circuit.
const MOST: usize = 100_000;

/// The ready-made circuit that a gate is, if there is one.
fn ready_made(gate: Gate, inputs: usize) -> Option<&'static str> {
    match (gate, inputs) {
        (Gate::Not, 1) => Some("inverter"),
        (Gate::Nand, 2) => Some("nand2"),
        (Gate::Nor, 2) => Some("nor2"),
        (Gate::And, 2) => Some("and2"),
        (Gate::Or, 2) => Some("or2"),
        (Gate::Xor, 2) => Some("xor2"),
        _ => None,
    }
}

pub(crate) struct Reader<'a> {
    pub tech: &'a Technology,
    /// The user's own cells.
    pub find: &'a dyn Fn(&str) -> Option<Result<Netlist, String>>,
    pub known: HashMap<String, Rc<Netlist>>,
}

impl Reader<'_> {
    /// The circuit of a cell: one of the user's own, or else a ready-made one.
    pub fn cell(&mut self, name: &str) -> Result<Rc<Netlist>, String> {
        if let Some(n) = self.known.get(name) {
            return Ok(n.clone());
        }
        let own = (self.find)(name);
        let ready = || Known::find(&name.to_ascii_lowercase()).map(|k| k.netlist(self.tech));
        let found = own.or_else(ready).unwrap_or_else(|| {
            Err("there is no module of that name in the file, and no cell in the design".into())
        });
        let found = Rc::new(found?);
        self.known.insert(name.to_owned(), found.clone());
        Ok(found)
    }

    pub fn device(&self, channel: Channel, about: &[(String, String)]) -> Result<Part, String> {
        let get = |key: &str| about.iter().find(|(k, _)| k.eq_ignore_ascii_case(key));
        let mut devices = self.tech.devices.iter().enumerate();
        let model = get("model").map(|(_, v)| v);
        let device = devices.find(|(_, d)| match model {
            Some(m) => d.name.eq_ignore_ascii_case(m),
            None => d.channel == channel,
        });
        let device = device.filter(|(_, d)| d.channel == channel);
        let (device, _) = device.ok_or_else(|| {
            let kind = model.map_or("", |m| m.as_str());
            format!("{} has no such transistor {kind}", self.tech.name)
        })?;
        let size = |key: &str| match get(key) {
            None => Ok(None),
            Some((_, v)) => match v.parse::<f64>() {
                Ok(n) if n > 0.0 && n.is_finite() => {
                    Ok(Some(n * f64::from(self.tech.dbu_per_micron)))
                }
                _ => Err(format!("{key} should be a size in \u{b5}m, and not {v}")),
            },
        };
        Ok(Part {
            name: String::new(),
            line: 0,
            device,
            gate: 0,
            ends: [0; 2],
            width: size("W")?,
            length: size("L")?,
        })
    }
}

/// Reads a Verilog file down to its transistors, for
/// [`compare`](iclp_extract::compare).
///
/// `module` says which module to take. Without that, or if there is none of that
/// name, it is the one that no other uses. `find` gives the circuit of a cell
/// that isn't in the file.
pub fn netlist(
    text: &str,
    module: Option<&str>,
    tech: &Technology,
    find: &dyn Fn(&str) -> Option<Result<Netlist, String>>,
) -> Result<Netlist, String> {
    let flat = read(text)?.flatten(module)?;
    let (mut out, place) = wires(&flat, tech)?;
    let mut reader = Reader {
        tech,
        find,
        known: HashMap::new(),
    };
    for p in &flat.parts {
        let at = |e: String| format!("line {}: {e}", p.line);
        let joins: Vec<usize> = p.joins.iter().map(|w| place[*w]).collect();
        let (cell, pins) = match &p.kind {
            Kind::Switch { channel, about } => {
                out.parts.push(Part {
                    name: p.name.clone(),
                    line: p.line,
                    gate: joins[2],
                    ends: [joins[0], joins[1]],
                    ..reader.device(*channel, about).map_err(at)?
                });
                continue;
            }
            Kind::Gate(gate) => {
                let inputs = joins.len() - 1;
                let Some(name) = ready_made(*gate, inputs) else {
                    return Err(at(format!(
                        "ICLP has no transistors for {} with {inputs} inputs. Use one of your \
                         own cells there",
                        gate.name()
                    )));
                };
                let names = ["Y", "A", "B"].map(String::from);
                (name, names[..=inputs].to_vec())
            }
            Kind::Cell { name, .. }
                if CpuPartKind::of(name, []).is_some_and(CpuPartKind::is_memory) =>
            {
                continue;
            }
            Kind::Cell { name, pins } => (name.as_str(), pins.clone()),
        };
        let inside = reader.cell(cell).map_err(|e| at(format!("{cell}: {e}")))?;
        check_pins(cell, &inside, &pins).map_err(at)?;
        let pins: Vec<(String, usize)> = pins.into_iter().zip(joins).collect();
        let before = out.parts.len();
        iclp_schematic::insert(&mut out, &inside, &p.name, &pins, tech).map_err(at)?;
        out.parts[before..].iter_mut().for_each(|t| t.line = p.line);
        if out.parts.len() > MOST {
            return Err(format!("there are more than {MOST} transistors"));
        }
    }
    if out.parts.is_empty() {
        return Err("there are no transistors in it".into());
    }
    for b in &flat.blocks {
        let pins = b.pins.iter().map(|(n, w)| (n.clone(), place[*w]));
        out.blocks.push(CpuPart {
            pins: pins.collect(),
            ..b.clone()
        });
    }
    out.notes.extend(iclp_extract::left_out(&out.blocks));
    out.find_bodies(tech);
    Ok(out)
}

/// Says if a cell doesn't have one of these pins.
pub(crate) fn check_pins(cell: &str, inside: &Netlist, pins: &[String]) -> Result<(), String> {
    let has = |pin: &str| {
        let mut all = inside.pins.iter();
        all.any(|n| iclp_db::wire_key(&inside.nets[*n]) == iclp_db::wire_key(pin))
    };
    match pins.iter().find(|n| !has(n)) {
        Some(pin) => Err(format!("{cell} has no pin {pin}")),
        None => Ok(()),
    }
}

/// The level that a wire always has, because it is a supply or a constant.
pub(crate) fn always(flat: &Flat, net: usize, tech: &Technology) -> Option<Channel> {
    let mut devices = tech.devices.iter();
    let named = devices.find(|d| d.is_body(&flat.nets[net]));
    named.map(|d| d.channel).or(match net {
        _ if flat.low == Some(net) => Some(Channel::N),
        _ if flat.high == Some(net) => Some(Channel::P),
        _ => None,
    })
}

/// A netlist with only the wires of a circuit, and where each of them is in it.
/// All wires that are on the same supply become one.
fn wires(flat: &Flat, tech: &Technology) -> Result<(Netlist, Vec<usize>), String> {
    let mut out = Netlist {
        name: flat.name.clone(),
        notes: flat.notes.clone(),
        ..Netlist::default()
    };
    let mut place = vec![usize::MAX; flat.nets.len()];
    let mut supplies: Vec<(Channel, usize)> = Vec::new();
    // They come first, as they are looked for most often.
    for (net, name) in flat.nets.iter().enumerate() {
        let Some(channel) = always(flat, net, tech) else {
            continue;
        };
        let there = supplies.iter().find(|(c, _)| *c == channel);
        place[net] = there.map(|s| s.1).unwrap_or_else(|| {
            let named = tech.devices.iter().any(|d| d.is_body(name));
            let mut devices = tech.devices.iter();
            let usual = devices.find(|d| d.channel == channel).map(|d| &d.body);
            let name = usual.filter(|_| !named).unwrap_or(name);
            out.nets.push(name.clone());
            supplies.push((channel, out.nets.len() - 1));
            out.nets.len() - 1
        });
    }
    out.pins.extend(supplies.iter().map(|s| s.1));
    for (net, name) in flat.nets.iter().enumerate() {
        if place[net] == usize::MAX {
            place[net] = out.nets.len();
            out.nets.push(name.clone());
        }
    }
    let mut keys: HashMap<String, &str> = HashMap::new();
    for (name, net, _) in &flat.pins {
        if let Some(other) = keys.insert(name.to_ascii_lowercase(), name) {
            return Err(format!(
                "the pins {other} and {name} only differ in capital letters, which don't count \
                 in a layout"
            ));
        }
        if !out.pins.contains(&place[*net]) {
            out.pins.push(place[*net]);
        }
    }
    Ok((out, place))
}
