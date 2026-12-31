// SPDX-License-Identifier: GPL-2.0-or-later
//! Gets a circuit from a Verilog file ready to be simulated.

use crate::netlist::{Reader, always, check_pins};
use crate::{Direction, Gate, Kind, read};
use iclp_db::wire_key;
use iclp_extract::{CpuPart, CpuPartKind, Netlist};
use iclp_sim::{Function, GateSim, Network, Pin, Pins, Transistor};
use iclp_tech::{Channel, Technology};
use std::collections::HashMap;

/// A Verilog file that is being simulated.
#[derive(Debug, Clone)]
pub struct Model {
    /// The circuit.
    pub sim: GateSim,
    /// Its pins. Those that work both ways are among the outputs, but they can be
    /// set, too.
    pub pins: Pins,
    /// The names of its wires.
    pub nets: Vec<String>,
    /// The memories and registers of a processor. Nothing simulates the
    /// memories here: their outputs are to be set from outside.
    pub blocks: Vec<CpuPart>,
    /// What is odd about it, in sentences.
    pub notes: Vec<String>,
}

fn function(gate: Gate) -> Function {
    let switched = |on_when, inverts| Function::Switched { on_when, inverts };
    match gate {
        Gate::And => Function::And,
        Gate::Nand => Function::Nand,
        Gate::Or => Function::Or,
        Gate::Nor => Function::Nor,
        Gate::Xor => Function::Xor,
        Gate::Xnor => Function::Xnor,
        Gate::Not => Function::Not,
        Gate::Buf => Function::Buf,
        Gate::Bufif0 => switched(false, false),
        Gate::Bufif1 => switched(true, false),
        Gate::Notif0 => switched(false, true),
        Gate::Notif1 => switched(true, true),
        Gate::Mux => Function::Mux,
        Gate::Assign => Function::Wire,
    }
}

/// Reads a Verilog file to simulate it, with the delays that are in it. Gates stay
/// gates, whatever they would be made of.
///
/// `module` says which module to take. Without that, or if there is none of that
/// name, it is the one that no other uses. `find` gives the circuit of a cell
/// that isn't in the file.
pub fn simulate(
    text: &str,
    module: Option<&str>,
    tech: &Technology,
    find: &dyn Fn(&str) -> Option<Result<Netlist, String>>,
) -> Result<Model, String> {
    let flat = read(text)?.flatten(module)?;
    let mut network = Network::new(flat.nets.len());
    let mut supplies = [None; 2];
    for net in 0..flat.nets.len() {
        if let Some(channel) = always(&flat, net, tech) {
            network.supply(net, channel == Channel::P);
            supplies[usize::from(channel == Channel::P)] = Some(net);
        }
    }
    let supplies = [0, 1].map(|level| {
        supplies[level].unwrap_or_else(|| {
            let net = network.wire();
            network.supply(net, level == 1);
            net
        })
    });
    let mut blocks = flat.blocks;
    let mut reader = Reader {
        tech,
        find,
        known: HashMap::new(),
    };
    for p in &flat.parts {
        let at = |e: String| format!("line {}: {e}", p.line);
        let delay = p.delay.unwrap_or_default();
        match &p.kind {
            Kind::Gate(gate) => network.gate(function(*gate), p.joins[0], &p.joins[1..], delay),
            Kind::Switch { channel, about } => {
                let part = reader.device(*channel, about).map_err(at)?;
                network.transistor(Transistor {
                    channel: *channel,
                    gate: p.joins[2],
                    ends: [p.joins[0], p.joins[1]],
                    shape: part.width.zip(part.length).map_or(1.0, |(w, l)| w / l),
                    ohms: 0.0,
                    delays: [delay[1], delay[0]],
                });
            }
            Kind::Cell { name, .. }
                if CpuPartKind::of(name, []).is_some_and(CpuPartKind::is_memory) => {}
            Kind::Cell { name, pins } => {
                let inside = reader.cell(name).map_err(|e| at(format!("{name}: {e}")))?;
                check_pins(name, &inside, pins).map_err(at)?;
                let is_pin = |n: &usize| inside.pins.contains(n);
                let place: Vec<usize> = (0..inside.nets.len())
                    .map(|n| {
                        let net = &inside.nets[n];
                        let supply = tech.devices.iter().find(|d| d.is_body(net));
                        let same = |p: &String| wire_key(p) == wire_key(net);
                        match (supply, pins.iter().position(same).filter(|_| is_pin(&n))) {
                            (Some(d), _) => supplies[usize::from(d.channel == Channel::P)],
                            (None, Some(pin)) => p.joins[pin],
                            (None, None) => network.wire(),
                        }
                    })
                    .collect();
                network.add(&inside, tech, |net| place[net]);
                blocks.extend(inside.blocks.iter().map(|b| b.inside(&p.name, &place)));
            }
        }
    }
    for b in &blocks {
        for (pin, net) in &b.pins {
            network.watch(*net);
            if b.kind.drives(pin) {
                network.input(*net);
            }
        }
    }
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    for (name, net, direction) in &flat.pins {
        if iclp_schematic::is_supply(name, tech) {
            continue;
        }
        let list = match direction {
            Direction::Input => {
                network.input(*net);
                &mut inputs
            }
            Direction::Inout => {
                network.both_ways(*net);
                &mut outputs
            }
            Direction::Output => &mut outputs,
        };
        network.watch(*net);
        list.push(Pin {
            name: name.clone(),
            nets: vec![*net],
        });
    }
    Ok(Model {
        sim: network.finish(),
        pins: Pins::sorted(inputs, outputs),
        nets: flat.nets,
        blocks,
        notes: flat.notes,
    })
}
