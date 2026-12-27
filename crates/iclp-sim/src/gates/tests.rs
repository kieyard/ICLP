// SPDX-License-Identifier: GPL-2.0-or-later
use super::group::{End, Group, Link, Node, Output};
use super::*;
use crate::{Pins, Simulator, Timed};
use iclp_tech::Channel;
use proptest::prelude::*;

const NONE: [f64; 3] = [0.0; 3];

/// Two supplies: wire 0 is 0, and wire 1 is 1.
fn network(nets: usize, inputs: &[usize]) -> Network {
    let mut n = Network::new(nets);
    n.supply(0, false);
    n.supply(1, true);
    inputs.iter().for_each(|i| n.input(*i));
    n
}

fn fet(kind: char, gate: usize, a: usize, b: usize) -> Transistor {
    Transistor {
        channel: if kind == 'n' { Channel::N } else { Channel::P },
        gate,
        ends: [a, b],
        shape: 1.0,
        ohms: 0.0,
        delays: [0.0; 2],
    }
}

fn bit(sim: &GateSim, net: usize) -> Option<bool> {
    sim.level(net).unwrap().bit()
}

#[test]
fn gates_do_what_their_names_say() {
    use Function::*;
    type Rule = fn(&[bool]) -> bool;
    let odd = |v: &[bool]| v.iter().filter(|b| **b).count() % 2 == 1;
    let all: [(Function, usize, Rule); 12] = [
        (And, 3, |v| v.iter().all(|b| *b)),
        (Nand, 2, |v| !v.iter().all(|b| *b)),
        (Or, 3, |v| v.contains(&true)),
        (Nor, 2, |v| !v.contains(&true)),
        (Xor, 9, odd),
        (Xnor, 7, |v| v.iter().filter(|b| **b).count() % 2 == 0),
        (Not, 1, |v| !v[0]),
        (Buf, 1, |v| v[0]),
        (Mux, 3, |v| if v[0] { v[1] } else { v[2] }),
        (And, 70, |v| v.iter().all(|b| *b)),
        (Nor, 130, |v| !v.contains(&true)),
        (Xor, 1, |v| v[0]),
    ];
    for (function, count, rule) in all {
        let inputs: Vec<usize> = (0..count).collect();
        let mut n = Network::new(count + 1);
        inputs.iter().for_each(|i| n.input(*i));
        n.gate(function, count, &inputs, NONE);
        let mut sim = n.finish();
        // Every combination of few inputs, and only a few of many.
        let rows: Vec<Vec<bool>> = match count {
            0..=9 => (0..1 << count)
                .map(|r: usize| inputs.iter().map(|i| r >> i & 1 == 1).collect())
                .collect(),
            _ => (0..=count)
                .flat_map(|x| {
                    [true, false].map(|b| inputs.iter().map(|i| (*i == x) == b).collect())
                })
                .collect(),
        };
        for row in rows {
            inputs.iter().for_each(|i| sim.set(*i, Some(row[*i])));
            assert!(sim.settle());
            assert_eq!(bit(&sim, count), Some(rule(&row)), "{function:?} {row:?}");
        }
    }
}

#[test]
fn what_is_unknown_only_counts_if_it_matters() {
    let mut n = Network::new(7);
    (0..3).for_each(|i| n.input(i));
    n.gate(Function::And, 3, &[0, 1], NONE);
    n.gate(Function::Mux, 4, &[0, 1, 2], NONE);
    let on = Function::Switched {
        on_when: true,
        inverts: true,
    };
    // Two of them on the same wire.
    n.gate(on, 5, &[1, 0], NONE);
    n.gate(on, 5, &[2, 0], NONE);
    let mut sim = n.finish();
    let mut look = |levels: [Option<bool>; 3]| {
        (0..3).for_each(|i| sim.set(i, levels[i]));
        assert!(sim.settle());
        [3, 4, 5, 6]
            .map(|i| sim.level(i).unwrap().symbol())
            .concat()
    };
    let (x, zero, one) = (None, Some(false), Some(true));
    assert_eq!(look([x, zero, zero]), "00XZ");
    assert_eq!(look([x, one, zero]), "XXXZ");
    assert_eq!(look([zero, one, zero]), "00ZZ");
    assert_eq!(look([one, one, one]), "110Z");
    assert_eq!(look([one, one, zero]), "11XZ");
}

/// A pulse that is shorter than the delay doesn't get through.
#[test]
fn delays_are_kept_to() {
    let mut n = Network::new(3);
    n.input(0);
    n.gate(Function::Buf, 1, &[0], [30e-12, 20e-12, 0.0]);
    n.gate(Function::Not, 2, &[1], [5e-12, 7e-12, 0.0]);
    let mut sim = n.finish();
    sim.set(0, Some(false));
    assert!(sim.settle());
    let start = sim.now();
    let after = |sim: &GateSim, net| ((sim.changed_at(net) - start) * 1e12).round();
    sim.set(0, Some(true));
    sim.pass(29e-12);
    assert_eq!(bit(&sim, 1), Some(false));
    sim.set(0, Some(false));
    assert!(sim.settle());
    // It hasn't changed since the start.
    assert_eq!((bit(&sim, 1), after(&sim, 1)), (Some(false), -5.0));
    sim.set(0, Some(true));
    sim.pass(30e-12);
    assert_eq!((bit(&sim, 1), bit(&sim, 2)), (Some(true), Some(true)));
    sim.pass(7e-12);
    assert_eq!(bit(&sim, 2), Some(false));
    assert_eq!((after(&sim, 1), after(&sim, 2)), (59.0, 66.0));
    assert!((sim.last_change() - sim.changed_at(2)).abs() < 1e-18);
}

/// An inverter that feeds itself never settles, with a delay or without.
#[test]
fn a_ring_never_settles() {
    for delay in [0.0, 1e-12] {
        let mut n = Network::new(3);
        n.input(0);
        n.gate(Function::Nand, 1, &[0, 2], [delay; 3]);
        n.gate(Function::Buf, 2, &[1], [delay; 3]);
        let mut sim = n.finish();
        sim.set(0, Some(false));
        assert!(sim.settle());
        assert_eq!(bit(&sim, 1), Some(true));
        sim.set(0, Some(true));
        assert!(!sim.settle());
    }
}

/// A latch of two gates remembers, and starts unknown.
#[test]
fn a_latch_remembers() {
    let mut n = Network::new(4);
    n.input(0);
    n.input(1);
    n.gate(Function::Nor, 2, &[0, 3], NONE);
    n.gate(Function::Nor, 3, &[1, 2], NONE);
    let mut sim = n.finish();
    let mut step = |r, s| {
        sim.set(0, Some(r));
        sim.set(1, Some(s));
        assert!(sim.settle());
        bit(&sim, 2)
    };
    let steps = [(false, false), (false, true), (false, false), (true, false)];
    let got = steps.map(|(r, s)| step(r, s));
    assert_eq!(got, [None, Some(true), Some(true), Some(false)]);
}

/// Gates and transistors on the same wires.
#[test]
fn gates_work_with_transistors() {
    // 2 and 3 are inputs, and 4 chooses. 5 is its opposite and 6 what comes out.
    let mut n = network(9, &[2, 3, 4]);
    n.gate(Function::Not, 5, &[4], NONE);
    n.gate(Function::Buf, 7, &[2], NONE);
    for (a, on, off) in [(7, 4, 5), (3, 5, 4)] {
        n.transistor(fet('n', on, a, 6));
        n.transistor(fet('p', off, a, 6));
    }
    n.watch(6);
    n.gate(Function::Buf, 8, &[6], NONE);
    let mut sim = n.finish();
    for row in 0..8 {
        let v = [0, 1, 2].map(|i| row >> i & 1 == 1);
        (0..3).for_each(|i| sim.set(2 + i, Some(v[i])));
        assert!(sim.settle());
        let right = Some(if v[2] { v[0] } else { v[1] });
        assert_eq!([bit(&sim, 6), bit(&sim, 8)], [right; 2], "{row}");
    }
}

/// A pin that works both ways, on a wire that two transistors drive.
#[test]
fn a_pin_can_be_let_go() {
    let mut n = network(5, &[2]);
    n.both_ways(3);
    n.transistor(fet('n', 2, 3, 0));
    n.gate(Function::Not, 4, &[3], NONE);
    let mut sim = n.finish();
    let mut look = |gate, pin| {
        sim.set(2, Some(gate));
        sim.set(3, pin);
        assert!(sim.settle());
        [3, 4].map(|i| sim.level(i).unwrap().symbol()).concat()
    };
    assert_eq!(look(true, None), "01");
    // What is outside wins.
    assert_eq!(look(true, Some(true)), "10");
    assert_eq!(look(false, None), "ZX");
}

/// What the inputs of a gate are. An input that is in none of these is unknown.
#[derive(Debug, Clone, Copy, Default)]
struct Inputs {
    ones: Mask,
    zeros: Mask,
    free: Mask,
}

impl Way {
    fn is_open(&self, i: &Inputs) -> bool {
        (self.ones & !i.ones) | (self.zeros & !i.zeros) | (self.free & !i.free) == 0
    }

    fn may_be_open(&self, i: &Inputs) -> bool {
        let shut = (self.ones & i.zeros) | (self.zeros & i.ones);
        shut | (self.from & i.free) | (self.free & (i.ones | i.zeros)) == 0
    }
}

/// For the tests: both ways to look at a group give the same.
fn both(group: &Group, node: usize, fixed: &[Option<bool>], codes: &[Code]) -> Option<[Code; 2]> {
    let (ways, bits) = group.ways(node, fixed)?;
    let mut inputs = Inputs::default();
    for (i, net) in bits.nets.iter().enumerate() {
        match codes[*net] {
            ONE => inputs.ones |= 1 << i,
            ZERO => inputs.zeros |= 1 << i,
            FLOATING => inputs.free |= 1 << i,
            _ => {}
        }
    }
    let mut found = Pulls::default();
    for w in ways {
        let to = usize::from(w.level);
        if w.may_be_open(&inputs) {
            found.perhaps[to] = found.perhaps[to].max(w.strength);
        }
        if w.is_open(&inputs) {
            found.sure[to] = found.sure[to].max(w.strength);
        }
    }
    let mut group = group.clone();
    group.outputs = vec![Output {
        net: 0,
        node,
        delays: [0; 2],
    }];
    Some([found.code(), group.pulls(codes)[0].code()])
}

/// A layout's gates take about as long as when every transistor is looked at.
#[test]
fn delays_are_close_to_those_of_transistors() {
    let mut ratios = Vec::new();
    for name in ["nand2", "xor2", "full_adder", "adder8", "counter4"] {
        let path = format!("{}/../../examples/{name}.iclp", env!("CARGO_MANIFEST_DIR"));
        let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
        let tech = iclp_tech::bundled(lib.technology().unwrap()).unwrap();
        let circuit = iclp_extract::circuit(&lib, lib.top_cells()[0], &tech);
        let mut slow = Simulator::new(&circuit, &tech);
        let pins = Pins::new(&circuit, &slow);
        let network = Network::from_circuit(&circuit, &tech, true).unwrap();
        let mut quick = network.finish();
        // A counter has to be reset, or nobody knows what is in it.
        for on in [&["RST"][..], &["RST", "CLK"], &["RST"], &[]] {
            for pin in &pins.inputs {
                let level = Some(on.contains(&&*pin.name));
                slow.set(pin.nets[0], level);
                quick.set(pin.nets[0], level);
            }
            slow.settle();
            assert!(quick.settle());
        }
        let mut timed = Timed::new(&slow, &circuit, &tech).unwrap();
        for step in 0..60 {
            // One after the other, and the first more often, which is the clock.
            let which = if step % 2 == 0 { 0 } else { step / 2 };
            let net = pins.inputs[which % pins.inputs.len()].nets[0];
            let level = slow.held(net) != Some(true);
            slow.set(net, Some(level));
            let before = [timed.now as f64 * 1e-15, quick.now()];
            timed.set(net, level);
            quick.set(net, Some(level));
            slow.settle();
            assert!(timed.settle() && quick.settle());
            for out in pins.outputs.iter().map(|p| p.nets[0]) {
                let levels = [slow.level(out), timed.now().level(out)];
                assert_eq!(quick.level(out), Some(levels[0]), "{name}, step {step}");
                assert_eq!(levels[0], levels[1], "{name}, step {step}");
                let changed = timed.last(out).map_or(0.0, |c| c.at as f64 * 1e-15);
                let took = [changed - before[0], quick.changed_at(out) - before[1]];
                if took.iter().all(|t| *t > 1e-12) {
                    ratios.push(took[1] / took[0]);
                }
            }
        }
    }
    ratios.sort_by(f64::total_cmp);
    let at = |part: usize| ratios[ratios.len() * part / 100];
    let found = [at(5), at(50), at(95)];
    assert!(ratios.len() > 100, "{}", ratios.len());
    assert!((found[1] - 1.0).abs() < 0.1, "{found:?}");
    assert!(found[0] > 0.7 && found[2] < 1.4, "{found:?}");
}

fn group() -> impl Strategy<Value = (Group, Vec<Code>)> {
    const NETS: usize = 14;
    let link = (0..5usize, 0..9usize, 2..9usize, any::<bool>(), 1..4u8);
    let links = proptest::collection::vec(link, 1..12);
    let held = proptest::collection::vec(proptest::option::weighted(0.2, 9..NETS), 5);
    let codes = proptest::collection::vec(0..4u8, NETS);
    (links, held, codes).prop_map(|(links, held, mut codes)| {
        (codes[0], codes[1]) = (ZERO, ONE);
        let nodes = held.into_iter().map(|held| Node {
            held,
            ..Node::default()
        });
        let mut group = Group {
            nodes: nodes.collect(),
            outputs: Vec::new(),
        };
        for (a, to, gate, on_when, strength) in links {
            let mut add = |from: usize, to| {
                group.nodes[from].links.push(Link {
                    to,
                    gate: Some(gate),
                    on_when,
                    strength,
                    ohms: [0.0; 2],
                    delays: [0.0; 2],
                });
            };
            match to {
                0..5 if to == a => {}
                0..5 => {
                    add(a, End::Inside(to));
                    add(to, End::Inside(a));
                }
                _ => add(a, End::Fixed(to - 5)),
            }
        }
        (group, codes)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]
    /// The ways that are found once give the same as looking at every
    /// transistor. Only with unknown inputs they can know more: no wire is 0 and 1.
    #[test]
    fn ways_say_the_same_as_transistors((group, codes) in group()) {
        let mut fixed = vec![None; codes.len()];
        (fixed[0], fixed[1]) = (Some(false), Some(true));
        for node in 0..5 {
            if let Some([ways, switches]) = both(&group, node, &fixed, &codes) {
                let sure = codes.iter().all(|c| *c == ZERO || *c == ONE);
                prop_assert!(ways == switches || (!sure && switches == UNKNOWN), "{ways} {switches}");
            }
        }
    }
}
