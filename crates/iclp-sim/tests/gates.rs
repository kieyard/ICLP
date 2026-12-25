// SPDX-License-Identifier: GPL-2.0-or-later
//! What the example cells compute, and circuits that don't work.

use iclp_extract::{Circuit, Transistor, circuit};
use iclp_geom::{Point, Rect, Region};
use iclp_sim::{Level, Simulator, Switch, explain};
use iclp_tech::Technology;

fn tech() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn example(name: &str) -> Circuit {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/");
    let path = format!("{folder}{name}.iclp");
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    circuit(&lib, lib.top_cells()[0], &tech())
}

fn net(c: &Circuit, name: &str) -> usize {
    let mut nets = c.nets.iter();
    let found = nets.position(|n| n.names.iter().any(|n| n == name));
    found.unwrap_or_else(|| panic!("no wire {name}"))
}

/// Tries some sums, as there are too many to try them all. The first are the
/// ones where the carry goes all the way.
#[test]
fn the_8_bit_adder_adds() {
    let c = example("adder8");
    let mut sim = Simulator::new(&c, &tech());
    let bus = |n: &str| -> Vec<usize> { (0..8).map(|i| net(&c, &format!("{n}{i}"))).collect() };
    let (a, b, cin) = (bus("A"), bus("B"), net(&c, "CIN"));
    let mut out = bus("S");
    out.push(net(&c, "COUT"));
    let mixed = (0..200u32).map(|i| i.wrapping_mul(0x9E37_79B1) >> 15);
    for bits in [0x000FF, 0x100FF, 0x001FF, 0x1FFFF, 0]
        .into_iter()
        .chain(mixed)
    {
        let (x, y, z) = (bits & 0xFF, bits >> 8 & 0xFF, bits >> 16);
        for i in 0..8 {
            sim.set(a[i], Some(x >> i & 1 == 1));
            sim.set(b[i], Some(y >> i & 1 == 1));
        }
        sim.set(cin, Some(z == 1));
        sim.settle();
        for (i, pin) in out.iter().enumerate() {
            let want = (x + y + z) >> i & 1 == 1;
            assert_eq!(
                sim.level(*pin).bit(),
                Some(want),
                "{x} + {y} + {z}, bit {i}"
            );
        }
    }
}

/// Tries every combination of the inputs. `want` turns the inputs, the first
/// one as the lowest bit, into the outputs in the same way.
fn check(cell: &str, inputs: &[&str], outputs: &[&str], want: impl Fn(u32) -> u32) {
    let c = example(cell);
    let mut sim = Simulator::new(&c, &tech());
    let pins: Vec<usize> = inputs.iter().map(|n| net(&c, n)).collect();
    assert!(pins.iter().all(|p| sim.is_input(*p)), "{cell}");
    for bits in 0..1 << inputs.len() {
        for (i, pin) in pins.iter().enumerate() {
            sim.set(*pin, Some(bits >> i & 1 == 1));
        }
        sim.settle();
        for (i, out) in outputs.iter().enumerate() {
            let level = sim.level(net(&c, out)).bit();
            let expected = want(bits) >> i & 1 == 1;
            assert_eq!(level, Some(expected), "{cell} {out} for {bits:b}");
        }
        // Nothing in a working gate fights.
        let nets = 0..c.nets.len();
        assert!(nets.into_iter().all(|n| sim.level(n) != Level::Fight));
    }
}

#[test]
fn every_example_gate_has_the_right_truth_table() {
    let and = |b: u32| u32::from(b == 3);
    let or = |b: u32| u32::from(b != 0);
    check("inverter", &["A"], &["Y"], |b| 1 - b);
    check("nand2", &["A", "B"], &["Y"], |b| 1 - and(b));
    check("nor2", &["A", "B"], &["Y"], |b| 1 - or(b));
    check("and2", &["A", "B"], &["Y"], and);
    check("or2", &["A", "B"], &["Y"], or);
    check("xor2", &["A", "B"], &["Y"], |b| b.count_ones() & 1);
}

#[test]
fn the_adders_add() {
    check(
        "full_adder",
        &["A", "B", "CIN"],
        &["S", "COUT"],
        u32::count_ones,
    );
    let inputs = ["A0", "A1", "B0", "B1", "CIN"];
    check("adder2", &inputs, &["S0", "S1", "COUT"], |b| {
        (b & 3) + (b >> 2 & 3) + (b >> 4)
    });
}

/// A circuit from a list of transistors: kind, gate, source and drain. Wire 0
/// is GND and wire 1 is VDD.
fn wired(nets: usize, fets: &[(char, usize, usize, usize)]) -> Circuit {
    let mut doc = iclp_db::Document::new(iclp_db::Library::new("t", 1000));
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("top").unwrap();
    let layer = ed.layer("metal1");
    for i in 0..nets as i64 {
        let r = Rect::new(i * 1000, 0, i * 1000 + 300, 300);
        ed.add_shape(cell, layer, iclp_db::Shape::Rect(r)).unwrap();
        let text = match i {
            0 => "GND".to_owned(),
            1 => "VDD".to_owned(),
            _ => format!("N{i}"),
        };
        let at = Point::new(i * 1000 + 100, 100);
        let label = iclp_db::Label {
            layer,
            text,
            at,
            pin: true,
        };
        ed.add_label(cell, label).unwrap();
    }
    ed.commit();
    let mut c = circuit(doc.library(), cell, &tech());
    assert_eq!(c.nets.len(), nets);
    c.transistors = fets
        .iter()
        .enumerate()
        .map(|(i, &(kind, gate, source, drain))| Transistor {
            number: i + 1,
            device: usize::from(kind == 'p'),
            channel: Region::new(),
            gate,
            source,
            drain,
            source_at: Point::new(0, 0),
            drain_at: Point::new(0, 0),
            width: 600.0,
            length: 200.0,
        })
        .collect();
    c
}

#[test]
fn a_fight_a_floating_wire_and_their_reasons() {
    // Two inverters with different inputs, both driving wire 4.
    let c = wired(
        5,
        &[
            ('n', 2, 0, 4),
            ('p', 2, 1, 4),
            ('n', 3, 0, 4),
            ('p', 3, 1, 4),
        ],
    );
    let mut sim = Simulator::new(&c, &tech());
    let mut level = |a, b| {
        sim.set(2, a);
        sim.set(3, b);
        sim.settle();
        (
            sim.level(4),
            sim.paths(4).len(),
            explain(&sim, 4, &c, &tech()),
        )
    };
    assert_eq!(level(Some(true), Some(true)).0, Level::Zero);
    let (l, paths, why) = level(Some(true), Some(false));
    assert_eq!((l, paths), (Level::Fight, 2));
    assert!(why.last().unwrap().contains("short circuit"), "{why:?}");
    let (l, paths, why) = level(None, Some(false));
    assert_eq!((l, paths), (Level::Unknown, 0));
    assert!(why[0].contains("could be on or off"), "{why:?}");

    // A lone switch that is off leaves its far side floating.
    let c = wired(4, &[('n', 2, 0, 3)]);
    let mut sim = Simulator::new(&c, &tech());
    sim.set(2, Some(false));
    sim.settle();
    assert_eq!(sim.level(3), Level::Floating);
    assert_eq!(sim.switch(0), Switch::Off);
    let why = explain(&sim, 3, &c, &tech());
    assert!(why[1].contains("M1 is off"), "{why:?}");
    // Holding a wire from outside beats the transistor.
    sim.set(2, Some(true));
    sim.set(3, Some(true));
    sim.settle();
    assert_eq!(sim.level(3), Level::One);
}

#[test]
fn an_explanation_follows_the_path() {
    let c = example("nand2");
    let mut sim = Simulator::new(&c, &tech());
    for pin in ["A", "B"] {
        sim.set(net(&c, pin), Some(true));
    }
    sim.settle();
    let y = net(&c, "Y");
    let why = explain(&sim, y, &c, &tech());
    assert_eq!(why.len(), 5, "{why:?}");
    assert_eq!(why[0], "Start at GND, which is 0.");
    assert!(why[1].contains("it is an NMOS and its gate, "), "{why:?}");
    assert!(why[2].ends_with("That leads to Y."), "{why:?}");
    assert_eq!(why[3], "So Y is 0.");
    assert!(
        why[4].starts_with("Nothing joins it to a 1, because M"),
        "{why:?}"
    );
}

#[test]
fn a_latch_remembers_and_a_ring_never_settles() {
    // Two NOR gates, each feeding the other: an SR latch. 2 = S, 3 = R, 4 = Q,
    // 5 = not Q, 6 and 7 are between the PMOS.
    let latch = [
        ('n', 3, 0, 4),
        ('n', 5, 0, 4),
        ('p', 3, 1, 6),
        ('p', 5, 6, 4),
        ('n', 2, 0, 5),
        ('n', 4, 0, 5),
        ('p', 2, 1, 7),
        ('p', 4, 7, 5),
    ];
    let c = wired(8, &latch);
    let mut sim = Simulator::new(&c, &tech());
    let mut q = |s, r| {
        sim.set(2, Some(s));
        sim.set(3, Some(r));
        sim.settle();
        (sim.level(4), sim.level(5))
    };
    // Nothing has been stored yet.
    assert_eq!(q(false, false), (Level::Unknown, Level::Unknown));
    assert_eq!(q(true, false), (Level::One, Level::Zero));
    assert_eq!(q(false, false), (Level::One, Level::Zero));
    assert_eq!(q(false, true), (Level::Zero, Level::One));
    assert_eq!(q(false, false), (Level::Zero, Level::One));

    // An inverter driving itself.
    let c = wired(3, &[('n', 2, 0, 2), ('p', 2, 1, 2)]);
    let sim = Simulator::new(&c, &tech());
    assert_eq!(sim.level(2), Level::Unknown);
}

proptest::proptest! {
    /// In any tangle of switches, compares with trying every simple path.
    #[test]
    fn levels_match_every_path(
        fets in proptest::collection::vec((proptest::bool::ANY, 2usize..5, 0usize..9, 0usize..9), 1..12),
        inputs in 0u8..8,
    ) {
        // Wires 2 to 4 are inputs that only go to gates.
        let shift = |n: usize| if n < 2 { n } else { n + 3 };
        let fets: Vec<_> = fets
            .iter()
            .map(|&(p, g, a, b)| (if p { 'p' } else { 'n' }, g, shift(a), shift(b)))
            .collect();
        let c = wired(12, &fets);
        let mut sim = Simulator::new(&c, &tech());
        for i in 0..3 {
            sim.set(2 + i, Some(inputs >> i & 1 == 1));
        }
        sim.settle();
        let on = |&(k, g, _, _): &(char, usize, usize, usize)| (inputs >> (g - 2) & 1 == 1) == (k == 'n');
        fn joined(at: usize, to: usize, on: &[(usize, usize)], been: &mut Vec<usize>) -> bool {
            if at == to { return true; }
            if at < 2 { return false; }
            been.push(at);
            let found = on.iter().any(|&(a, b)| {
                let next = if a == at { b } else if b == at { a } else { return false };
                !been.contains(&next) && joined(next, to, on, been)
            });
            been.pop();
            found
        }
        let on: Vec<_> = fets.iter().filter(|f| on(f)).map(|f| (f.2, f.3)).collect();
        for n in 5..12 {
            let want = match (joined(n, 1, &on, &mut vec![]), joined(n, 0, &on, &mut vec![])) {
                (true, true) => Level::Fight,
                (true, false) => Level::One,
                (false, true) => Level::Zero,
                (false, false) => Level::Floating,
            };
            proptest::prop_assert_eq!(sim.level(n), want);
            for p in sim.paths(n) {
                proptest::prop_assert_eq!(p.start, usize::from(p.level));
                let last = p.steps.last().unwrap();
                proptest::prop_assert_eq!(last.to, n);
                proptest::prop_assert!(p.steps.windows(2).all(|w| w[0].to == w[1].from));
            }
        }
    }
}
