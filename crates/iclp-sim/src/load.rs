// SPDX-License-Identifier: GPL-2.0-or-later
//! What each transistor has to fill, and how hard it pulls.

use iclp_extract::Circuit;
use iclp_geom::Area;
use iclp_tech::{Channel, Device, LayerIndex, Technology};
use std::collections::HashMap;

/// Permittivity of silicon dioxide, in farads per metre.
const OXIDE: f64 = 3.9 * 8.854e-12;

/// Which supply each wire is on: true for the high one.
pub(crate) fn on_supply(circuit: &Circuit, tech: &Technology) -> Result<Vec<Option<bool>>, String> {
    let mut out = vec![None; circuit.nets.len()];
    for (on, net) in out.iter_mut().zip(circuit.nets.iter()) {
        for d in &tech.devices {
            if net.names.iter().any(|n| d.is_body(n)) {
                let high = d.channel == Channel::P;
                if on.is_some_and(|h| h != high) {
                    return Err(
                        "The supplies are joined together, which is a short circuit.".into(),
                    );
                }
                *on = Some(high);
            }
        }
    }
    Ok(out)
}

/// The capacitance of each wire in femtofarads: against the bare wafer, and
/// against a well on the high supply. The gates of transistors aren't in it.
pub(crate) fn wire_loads(circuit: &Circuit, tech: &Technology) -> Vec<(f64, f64)> {
    let um = 1.0 / f64::from(tech.dbu_per_micron);
    let mut gates: HashMap<(usize, LayerIndex), Area> = HashMap::new();
    for t in &circuit.transistors {
        let layer = tech.devices[t.device].gate;
        *gates.entry((t.gate, layer)).or_default() += t.channel.area();
    }
    let wire = |i: usize| {
        let (mut low, mut high) = (0.0, 0.0);
        for (layer, region) in circuit.nets.regions(i) {
            let Some(c) = tech.layers[layer.0].capacitance else {
                continue;
            };
            let edges = region.outline();
            let edge: i64 = edges
                .iter()
                .map(|(a, b)| (a.x - b.x).abs() + (a.y - b.y).abs())
                .sum();
            // The part of a gate over its channel is in the transistor's model.
            let area = region.area() - gates.get(&(i, layer)).copied().unwrap_or(0);
            let total = area as f64 * um * um * c.area + edge as f64 * um * c.edge;
            // Diffusion that both kinds of transistor share could be in either.
            // Which one hardly matters, as both supplies stay where they are.
            let mut diffusion = tech.devices.iter().filter(|d| d.diffusion == layer);
            let first = diffusion.next();
            let in_well = |d: &Device| d.channel == Channel::P;
            match first.is_some_and(in_well) && diffusion.all(in_well) {
                true => high += total,
                false => low += total,
            }
        }
        (low, high)
    };
    (0..circuit.nets.len()).map(wire).collect()
}

/// How a transistor of one kind behaves when it switches, from its model.
#[derive(Debug, Clone, Copy)]
struct Strength {
    supply: f64,
    /// How far the gate goes past the threshold.
    drive: f64,
    /// Mobility times gate capacitance, once the gate is fully on.
    gain: f64,
    /// The speed limit of the carriers divided by their mobility, in volts per metre.
    limit: f64,
    oxide: f64,
    overlap: f64,
}

impl Strength {
    fn new(d: &Device, supply: f64) -> Option<Strength> {
        let get = |name: &str| {
            let mut all = d.model.iter();
            all.find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|m| *m.1)
        };
        let oxide = OXIDE / get("tox").filter(|t| *t > 0.0)?;
        let drive = supply - get("vto")?.abs();
        let slow = 1.0 + get("theta").unwrap_or(0.0) * drive;
        let gain = match get("kp") {
            Some(kp) => kp,
            None => get("u0")? * 1e-4 * oxide,
        } / slow;
        let limit = get("vmax").map_or(f64::INFINITY, |v| v * oxide / gain);
        (drive > 0.0 && gain > 0.0).then_some(Strength {
            supply,
            drive,
            gain,
            limit,
            oxide,
            overlap: get("cgso").unwrap_or(0.0) + get("cgdo").unwrap_or(0.0),
        })
    }

    /// The current with this much voltage over the channel. Sizes are in metres.
    fn current(&self, width: f64, length: f64, over: f64) -> f64 {
        let most = self.limit * length;
        let full = match most.is_finite() {
            true => self.drive + most - self.drive.hypot(most),
            false => self.drive,
        };
        let v = over.min(full);
        self.gain * width / length * (self.drive - v / 2.0) * v / (1.0 + v / most)
    }

    /// The resistance that would take as long to bring a wire halfway.
    fn ohms(&self, width: f64, length: f64) -> f64 {
        const PIECES: usize = 20;
        let piece = self.supply / 2.0 / PIECES as f64;
        let time: f64 = (0..PIECES)
            .map(|i| piece / self.current(width, length, self.supply - (i as f64 + 0.5) * piece))
            .sum();
        time / std::f64::consts::LN_2
    }
}

/// What decides how quick a circuit is.
#[derive(Debug)]
pub(crate) struct Loads {
    /// The resistance of each transistor that is on.
    pub ohms: Vec<f64>,
    /// The capacitance of each wire, in farads.
    pub farads: Vec<f64>,
}

impl Loads {
    /// Works them out. `outputs` have to fill `extra` farads more.
    pub fn new(
        circuit: &Circuit,
        tech: &Technology,
        outputs: &[usize],
        extra: f64,
    ) -> Result<Loads, String> {
        let kinds: Option<Vec<Strength>> = tech
            .supply
            .and_then(|v| tech.devices.iter().map(|d| Strength::new(d, v)).collect());
        let kinds = kinds.ok_or_else(|| {
            let name = &tech.name;
            format!("The technology {name} doesn't say how quick its transistors are.")
        })?;
        on_supply(circuit, tech)?;
        let metre = 1e-6 / f64::from(tech.dbu_per_micron);
        let mut farads: Vec<f64> = wire_loads(circuit, tech)
            .into_iter()
            .map(|(low, high)| (low + high) * 1e-15)
            .collect();
        for net in outputs {
            farads[*net] += extra;
        }
        let mut ohms = Vec::new();
        for t in &circuit.transistors {
            let (kind, w, l) = (&kinds[t.device], t.width * metre, t.length * metre);
            ohms.push(kind.ohms(w, l));
            farads[t.gate] += kind.oxide * w * l + kind.overlap * w;
            for end in [t.source, t.drain] {
                farads[end] += kind.overlap * w;
            }
        }
        Ok(Loads { ohms, farads })
    }
}
