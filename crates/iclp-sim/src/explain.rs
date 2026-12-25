// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Level, Path, Simulator, Switch};
use iclp_extract::Circuit;
use iclp_tech::{Channel, Technology};

/// Why a wire has its level, one sentence for each step.
pub fn explain(sim: &Simulator, net: usize, circuit: &Circuit, tech: &Technology) -> Vec<String> {
    let name = |net: usize| circuit.nets.name(net);
    let me = capital(&name(net));
    let mut out = Vec::new();
    if sim.is_supply(net) {
        out.push(match sim.level(net) {
            Level::Fight => format!("{me} joins two supplies together: a short circuit."),
            l => format!("{me} is a supply, so it is always {}.", l.symbol()),
        });
        return out;
    }
    if let Some(one) = sim.held(net) {
        out.push(format!("{me} is {} because you set it.", u8::from(one)));
        return out;
    }
    let follow = |path: &Path, out: &mut Vec<String>| {
        out.push(format!(
            "Start at {}, which is {}.",
            name(path.start),
            u8::from(path.level)
        ));
        for s in &path.steps {
            let t = &circuit.transistors[s.transistor];
            let d = &tech.devices[t.device];
            out.push(format!(
                "M{} is on, because it is {} and its gate, {}, is {}. That leads to {}.",
                t.number,
                kind(&d.name),
                name(t.gate),
                u8::from(d.channel == Channel::N),
                name(s.to)
            ));
        }
    };
    match sim.level(net) {
        level @ (Level::One | Level::Zero) => {
            for p in sim.paths(net) {
                follow(&p, &mut out);
            }
            out.push(format!("So {} is {}.", name(net), level.symbol()));
            let other = level == Level::Zero;
            let off: Vec<String> = sim
                .blockers(net, other)
                .iter()
                .map(|t| format!("M{}", circuit.transistors[*t].number))
                .collect();
            if !off.is_empty() {
                out.push(format!(
                    "Nothing joins it to a {}, because {} off.",
                    u8::from(other),
                    match &off[..] {
                        [one] => format!("{one} is"),
                        [most @ .., last] => format!("{} and {last} are", most.join(", ")),
                        [] => String::new(),
                    }
                ));
            }
        }
        Level::Fight => {
            for p in sim.paths(net) {
                follow(&p, &mut out);
            }
            out.push(format!(
                "Both reach {} at once, so they fight over it (X). That is a short circuit: a \
                 lot of current flows, and the level is somewhere in between.",
                name(net)
            ));
        }
        Level::Floating => {
            let ends = sim.ends_on(net);
            out.push(match ends.len() {
                0 => format!("{me} isn't joined to any transistor's source or drain."),
                _ => "No transistor that is on joins it to a 1 or a 0.".to_owned(),
            });
            for &i in ends.iter().filter(|i| sim.switch(**i) == Switch::Off) {
                let t = &circuit.transistors[i];
                out.push(format!(
                    "M{} is off, because it is {} and its gate, {}, is {}.",
                    t.number,
                    kind(&tech.devices[t.device].name),
                    name(t.gate),
                    sim.level(t.gate).symbol()
                ));
            }
            out.push(format!(
                "So nothing drives {}: it floats (Z), and could drift to any level.",
                name(net)
            ));
        }
        Level::Unknown => {
            for &i in sim.ends_on(net) {
                if sim.switch(i) == Switch::Unknown {
                    let t = &circuit.transistors[i];
                    let gate = t.gate;
                    let level = sim.level(gate).symbol();
                    out.push(format!(
                        "M{} could be on or off, because its gate, {}, is {level}.",
                        t.number,
                        name(gate)
                    ));
                }
            }
            out.push(format!("So there is no telling what {} is (X).", name(net)));
        }
    }
    out
}

/// "an NMOS" or "a PMOS": names are read out letter by letter.
fn kind(name: &str) -> String {
    let name = name.to_uppercase();
    let vowel = name.starts_with(|c| "AEFHILMNORSX".contains(c));
    format!("{} {name}", if vowel { "an" } else { "a" })
}

fn capital(text: &str) -> String {
    match text.strip_prefix("a wire") {
        Some(rest) => format!("A wire{rest}"),
        None => text.to_owned(),
    }
}
