// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_extract::{CpuPart, Netlist};
use iclp_sim::{GateSim, Network, Pin, Pins};
use iclp_tech::Technology;

/// A circuit that may be a processor, ready to be simulated.
#[derive(Debug, Clone)]
pub struct Circuit {
    /// The circuit itself.
    pub sim: GateSim,
    /// Its inputs and outputs.
    pub pins: Pins,
    /// The memories and the registers in it.
    pub parts: Vec<CpuPart>,
}

impl Circuit {
    /// The circuit of a schematic, without delays.
    pub fn from_netlist(netlist: &Netlist, tech: &Technology) -> Circuit {
        let network = Network::from_netlist(netlist, tech);
        let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
        for net in &netlist.pins {
            let name = &netlist.nets[*net];
            if tech.devices.iter().any(|d| d.is_body(name)) {
                continue;
            }
            let list = match network.is_input(*net) {
                true => &mut inputs,
                false => &mut outputs,
            };
            list.push(Pin {
                name: name.clone(),
                nets: vec![*net],
            });
        }
        // What a memory drives isn't for others to set.
        let blocks = netlist.blocks.iter();
        let driven: Vec<usize> = blocks.flat_map(CpuPart::driven).collect();
        let (from_memory, inputs) = inputs
            .into_iter()
            .partition(|p| p.nets.iter().any(|n| driven.contains(n)));
        outputs.extend::<Vec<Pin>>(from_memory);
        Circuit {
            sim: network.finish(),
            pins: Pins::sorted(inputs, outputs),
            parts: netlist.blocks.clone(),
        }
    }
}
