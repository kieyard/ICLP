// SPDX-License-Identifier: GPL-2.0-or-later
//! Compares layouts with netlists: the examples, mistakes made on purpose, and
//! random circuits.

use iclp_db::{Document, Shape};
use iclp_extract::{Circuit, Comparison, Kind, Netlist, Transistor, circuit, compare, spice};
use iclp_geom::{Point, Rect, Region};
use iclp_tech::Technology;
use proptest::prelude::*;

const EXAMPLES: [&str; 9] = [
    "inverter",
    "nand2",
    "nor2",
    "and2",
    "or2",
    "xor2",
    "full_adder",
    "adder2",
    "adder8",
];

fn tech() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn folder() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/").to_owned()
}

fn library(name: &str) -> iclp_db::Library {
    let path = format!("{}{name}.iclp", folder());
    iclp_io::native::load(path.as_ref()).unwrap().library
}

fn example(name: &str) -> Circuit {
    let lib = library(name);
    circuit(&lib, lib.top_cells()[0], &tech())
}

fn text(name: &str) -> String {
    std::fs::read_to_string(format!("{}netlists/{name}.sp", folder())).unwrap()
}

fn read(text: &str) -> Netlist {
    Netlist::from_spice(text, None, &tech()).unwrap()
}

fn against(c: &Circuit, text: &str) -> Comparison {
    compare(c, &read(text), &tech())
}

/// The kinds of the differences, and all of their words.
fn result(c: &Comparison) -> (Vec<Kind>, String) {
    let kinds = c.differences.iter().map(|d| d.kind).collect();
    let words = c
        .differences
        .iter()
        .map(|d| format!("{}. {}\n", d.title, d.advice));
    (kinds, words.collect())
}

/// An example after drawing or taking away a rectangle.
fn changed(name: &str, layer: &str, r: Rect, add: bool) -> Circuit {
    let lib = library(name);
    let cell = lib.top_cells()[0];
    let old = lib.region(cell, lib.find_layer(layer).unwrap()).unwrap();
    let mut doc = Document::new(lib);
    let mut ed = doc.edit("change");
    let id = ed.layer(layer);
    if add {
        ed.add_shape(cell, id, Shape::Rect(r)).unwrap();
    } else {
        let shapes: Vec<_> = {
            let c = ed.library().cell(cell).unwrap();
            c.shapes().filter(|s| s.1 == id).map(|s| s.0).collect()
        };
        for s in shapes {
            ed.remove_shape(cell, s).unwrap();
        }
        for r in old.difference(&Region::from_rects([r])).rects() {
            ed.add_shape(cell, id, Shape::Rect(r)).unwrap();
        }
    }
    ed.commit();
    circuit(doc.library(), cell, &tech())
}

#[test]
fn only_the_right_netlist_matches_each_example() {
    for cell in EXAMPLES {
        let c = example(cell);
        for other in EXAMPLES {
            let out = against(&c, &text(other));
            let (_, words) = result(&out);
            assert_eq!(
                out.differences.is_empty(),
                cell == other,
                "{cell} {other}: {words}"
            );
        }
        // And what ICLP writes itself, with the sizes.
        let lib = library(cell);
        let own = spice(&c, &lib, lib.top_cells()[0], &tech());
        let out = against(&c, &own);
        assert_eq!(result(&out).1, "", "{cell}");
    }
}

#[test]
fn the_wrong_netlist_altogether_is_suspected() {
    let out = against(&example("xor2"), &text("nand2"));
    assert!(
        out.notes[0].contains("the right netlist"),
        "{:?}",
        out.notes
    );
}

#[test]
fn a_subcircuit_can_be_chosen_by_name() {
    let name = |cell| {
        let read = Netlist::from_spice(&text("and2"), cell, &tech());
        read.unwrap().name
    };
    assert_eq!(name(Some("NAND2")), "nand2");
    // Without a match, it is the outermost one.
    assert_eq!(
        (name(Some("mine")), name(None)),
        ("and2".into(), "and2".into())
    );
}

#[test]
fn what_makes_no_difference_is_accepted() {
    let c = example("nand2");
    // The other order in the chain, source and drain swapped, small letters,
    // and a wide transistor in two halves.
    let same = "NAND, by hand
        .SUBCKT gate a b y gnd vdd
        m1 mid B y gnd nch w=0.6u
        m2 mid A gnd gnd nch w=600n
        m3 vdd A y vdd
        + pch W = 0.4U L = 0.2u
        m4 y A vdd vdd pch W=0.4u L=0.2u ; the other half
        m5 y B vdd vdd pch W=0.4u L=0.2u m=2
        c1 y gnd 1f
        .ends";
    let out = against(&c, same);
    assert_eq!(result(&out).1, "");
    assert_eq!(
        out.notes,
        ["Only transistors are compared, so these were left out: c1."]
    );
    assert_eq!(
        out.counts,
        [("NMOS".to_owned(), 2, 2), ("PMOS".to_owned(), 2, 3)]
    );
}

#[test]
fn sizes_are_compared_if_they_are_given() {
    let c = example("nand2");
    let sized = text("nand2").replace(
        "MP1 Y   A VDD VDD pmos",
        "MP1 Y A VDD VDD pmos W=1.2u L=0.2u",
    );
    let (kinds, words) = result(&against(&c, &sized));
    assert_eq!(kinds, [Kind::Size]);
    assert!(
        words.contains("is 0.8 µm wide, but should be 1.2 µm."),
        "{words}"
    );
}

#[test]
fn a_missing_and_an_extra_transistor_are_named() {
    let c = example("nand2");
    let more = text("nand2")
        .replace(".ends", "MP3 Y C VDD VDD pmos\n.ends")
        .replace("A B Y", "A B C Y");
    let (kinds, words) = result(&against(&c, &more));
    assert_eq!(kinds, [Kind::NoPin, Kind::Missing], "{words}");
    assert!(
        words.contains("A PMOS is missing, with its gate on C"),
        "{words}"
    );

    let less = text("nand2").replace("MP2 Y   B VDD VDD pmos\n", "");
    let out = against(&c, &less);
    let (kinds, words) = result(&out);
    assert_eq!(kinds, [Kind::Extra], "{words}");
    let t = &c.transistors[out.differences[0].transistors[0]];
    assert_eq!(c.nets.name(t.gate), "B");
    assert_eq!(out.counts[1], ("PMOS".to_owned(), 2, 1));

    // One of a chain.
    let chain = text("nand2").replace("MN2 mid B", "MN2 mid B low GND nmos\nMN3 low A");
    let (kinds, words) = result(&against(&c, &chain));
    assert_eq!(kinds, [Kind::Missing], "{words}");
    assert!(
        words.contains("An NMOS is missing, with its gate on A"),
        "{words}"
    );
}

#[test]
fn a_transistor_on_the_wrong_wire_is_named() {
    let c = example("nand2");
    let wrong = text("nand2").replace("MP2 Y   B", "MP2 Y A");
    let (kinds, words) = result(&against(&c, &wrong));
    assert_eq!(kinds, [Kind::Wrong], "{words}");
    assert!(
        words.contains("The gate of M") && words.contains("goes to B, but should go to A"),
        "{words}"
    );
}

#[test]
fn a_short_and_a_gap_are_named() {
    let good = example("nand2");
    let at = |name: &str| {
        let net = good.nets.iter().find(|n| n.names == [name]).unwrap();
        good.nets.label(net.labels[0]).unwrap().at
    };
    // Metal from the label of Y straight down to GND.
    let (y, gnd) = (at("Y"), at("GND"));
    let bar = Rect::new(
        y.x.min(gnd.x) - 50,
        gnd.y.min(y.y),
        y.x.max(gnd.x) + 50,
        gnd.y.max(y.y),
    );
    let c = changed("nand2", "metal1", bar, true);
    let out = against(&c, &text("nand2"));
    let (kinds, words) = result(&out);
    assert!(kinds.iter().all(|k| *k == Kind::Joined), "{words}");
    assert!(words.contains("Y and GND are joined together"), "{words}");
    assert!(out.differences[0].labels.is_some());

    // Take the contact away that joins a PMOS to Y.
    let t = good
        .transistors
        .iter()
        .find(|t| t.device == 1 && good.nets.name(t.drain) == "Y")
        .unwrap();
    let contacts = tech().layer("contact").unwrap();
    let near =
        |r: &Rect| (r.x0 + r.x1 - 2 * t.drain_at.x).abs() + (r.y0 + r.y1 - 2 * t.drain_at.y).abs();
    let y_net = t.drain;
    let holes = good
        .nets
        .pieces()
        .filter(|p| p.0 == contacts && p.2 == y_net);
    let hole = holes.map(|p| p.1).min_by_key(near).unwrap();
    let c = changed("nand2", "contact", hole, false);
    let (kinds, words) = result(&against(&c, &text("nand2")));
    assert_eq!(kinds, [Kind::Apart], "{words}");
    assert!(
        words.contains("Y and the wire with no name at M") && words.contains("should be joined"),
        "{words}"
    );
}

#[test]
fn wires_without_names_are_pointed_out_first() {
    let lib = library("nand2");
    let cell = lib.top_cells()[0];
    let mut doc = Document::new(lib);
    let labels: Vec<_> = {
        let c = doc.library().cell(cell).unwrap();
        c.labels().map(|(id, _)| id).collect()
    };
    let mut ed = doc.edit("no names");
    for l in labels {
        ed.remove_label(cell, l).unwrap();
    }
    ed.commit();
    let c = circuit(doc.library(), cell, &tech());
    let out = against(&c, &text("nand2"));
    let (kinds, words) = result(&out);
    assert_eq!(kinds, [Kind::NoPin; 5], "{words}");
    // The output is on both PMOS.
    let y = out
        .differences
        .iter()
        .find(|d| d.title.ends_with(" Y"))
        .unwrap();
    let on_y = |t: &&Transistor| [t.source, t.drain].contains(&y.nets[0]);
    assert_eq!(c.transistors.iter().filter(on_y).count(), 3);
    assert!(
        y.advice
            .contains("It seems to be the wire with no name at M"),
        "{words}"
    );

    // Something else is wrong too, but without names there is no saying what.
    let (kinds, words) = result(&against(
        &c,
        &text("nor2").replace("MN2", "MN3 A A A A nmos\nMN2"),
    ));
    assert_eq!(kinds[..5], [Kind::NoPin; 5], "{words}");
    assert_eq!(kinds[5..], [Kind::Other], "{words}");
}

#[test]
fn mistakes_in_netlists_are_explained() {
    for (text, why) in [
        ("", "no transistors"),
        (".subckt a\nM1 a b c d nmos", "a on line 1 has no .ends"),
        (".ends", ".ends without"),
        ("* x\nM1 a b c nmos", "needs four wires"),
        ("* x\nM1 a b c d thing", "thing isn't a transistor"),
        ("* x\nM1 a b c d nmos W=big", "W=big isn't a size"),
        (".include other.sp", "can't be followed"),
        (
            ".subckt a p q\nX1 p a\n.ends\n.subckt t p\nX2 p p a\n.ends",
            "a has 2 pins, but X1 connects 1",
        ),
        (".subckt a p\nX1 p a\n.ends", "use each other"),
        (
            ".subckt a p\nX1 p a\n.ends\n.subckt t p\nX2 p a\n.ends",
            "is inside itself",
        ),
        (
            ".subckt a p\nM1 p p p p nmos\n.ends\n.subckt b p\nM1 p p p p nmos\n.ends",
            "several circuits: a, b",
        ),
    ] {
        let e = Netlist::from_spice(text, None, &tech()).unwrap_err();
        assert!(e.contains(why), "{text}: {e}");
    }
}

/// A netlist of transistors: kind, gate, and the two ends. The first wires, up
/// to `pins`, have names.
#[derive(Debug, Clone)]
struct Plan {
    pins: usize,
    nets: usize,
    fets: Vec<(usize, usize, usize, usize)>,
}

impl Plan {
    fn spice(&self) -> String {
        let name = |n: usize| {
            if n < self.pins {
                format!("P{n}")
            } else {
                format!("w{n}")
            }
        };
        let pins: Vec<String> = (0..self.pins).map(name).collect();
        let mut out = format!(".subckt t {}\n", pins.join(" "));
        for (i, (kind, g, a, b)) in self.fets.iter().enumerate() {
            let model = ["nmos", "pmos"][*kind];
            out += &format!("M{i} {} {} {} body {model}\n", name(*a), name(*g), name(*b));
        }
        out + ".ends\n"
    }

    /// A layout with this circuit: a row of separate transistors, joined
    /// through labels on metal, one track for each wire.
    fn circuit(&self) -> Circuit {
        let mut doc = Document::new(iclp_db::Library::new("t", 1000));
        let mut ed = doc.edit("draw");
        let cell = ed.create_cell("t").unwrap();
        for net in 0..self.nets {
            let y = 1000 * net as i64;
            let metal = ed.layer("metal1");
            let track = Rect::new(-400, y, 3000 * self.fets.len() as i64, y + 400);
            ed.add_shape(cell, metal, Shape::Rect(track)).unwrap();
            if net < self.pins {
                let label = iclp_db::Label {
                    text: format!("P{net}"),
                    at: Point::new(-200, y + 200),
                    layer: metal,
                    pin: true,
                };
                ed.add_label(cell, label).unwrap();
            }
        }
        ed.commit();
        let mut out = circuit(doc.library(), cell, &tech());
        let net = |n: usize| out.nets.at(Point::new(-300, 1000 * n as i64 + 100))[0];
        let fets = self.fets.iter().map(|(device, g, a, b)| Transistor {
            number: 0,
            device: *device,
            channel: Region::new(),
            gate: net(*g),
            source: net(*a),
            drain: net(*b),
            source_at: Point::new(0, 0),
            drain_at: Point::new(0, 0),
            width: 600.0,
            length: 200.0,
        });
        out.transistors = fets.collect();
        out
    }

    /// Whether some way of renaming the wires without a name gives `other`.
    fn is(&self, other: &Plan) -> bool {
        let sorted = |fets: &[(usize, usize, usize, usize)], to: &[usize]| {
            let mut out: Vec<_> = fets
                .iter()
                .map(|(k, g, a, b)| (*k, to[*g], to[*a].min(to[*b]), to[*a].max(to[*b])))
                .collect();
            out.sort();
            out
        };
        let same: Vec<usize> = (0..self.nets).collect();
        let want = sorted(&other.fets, &same);
        fn orders(
            to: &mut Vec<usize>,
            from: usize,
            check: &mut dyn FnMut(&[usize]) -> bool,
        ) -> bool {
            if from == to.len() {
                return check(to);
            }
            (from..to.len()).any(|i| {
                to.swap(from, i);
                let found = orders(to, from + 1, check);
                to.swap(from, i);
                found
            })
        }
        orders(&mut same.clone(), self.pins, &mut |to| {
            sorted(&self.fets, to) == want
        })
    }

    /// Which pins are joined, for every way of switching the wires.
    fn joins(&self) -> Vec<Vec<usize>> {
        (0..1usize << self.pins)
            .map(|on| {
                let mut group: Vec<usize> = (0..self.nets).collect();
                for _ in 0..self.nets {
                    for (k, g, a, b) in &self.fets {
                        // Gates on wires without a name count as off.
                        if *g < self.pins && (on >> g & 1 == 1) == (*k == 0) {
                            let low = group[*a].min(group[*b]);
                            (group[*a], group[*b]) = (low, low);
                        }
                    }
                }
                group.truncate(self.pins);
                // The number of a group is only a name.
                let first = |g: &usize| group.iter().position(|h| h == g).unwrap();
                group.iter().map(first).collect()
            })
            .collect()
    }
}

fn plans() -> impl Strategy<Value = Plan> {
    (1..4usize, 1..5usize).prop_flat_map(|(pins, more)| {
        let nets = pins + more;
        let fet = (0..2usize, 0..nets, 0..nets, 0..nets);
        proptest::collection::vec(fet, 1..8).prop_map(move |fets| Plan { pins, nets, fets })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    #[test]
    fn a_shuffled_copy_matches(
        plan in plans(),
        order in Just((0..8usize).collect::<Vec<_>>()).prop_shuffle(),
        names in Just((0..8usize).collect::<Vec<_>>()).prop_shuffle(),
        flip in 0..256usize,
    ) {
        // New places for the wires without a name.
        let free: Vec<usize> = names.into_iter().filter(|n| (plan.pins..plan.nets).contains(n)).collect();
        let to = |n: usize| if n < plan.pins { n } else { free[n - plan.pins] };
        let fets = order.into_iter().filter_map(|i| {
            let (k, g, a, b) = *plan.fets.get(i)?;
            let (a, b) = if flip >> i & 1 == 1 { (b, a) } else { (a, b) };
            Some((k, to(g), to(a), to(b)))
        });
        let copy = Plan { fets: fets.collect(), ..plan.clone() };
        prop_assert!(plan.is(&copy));
        let out = against(&plan.circuit(), &copy.spice());
        prop_assert_eq!(result(&out).1, "");
    }

    #[test]
    fn a_change_is_noticed(plan in plans(), which in 0..8usize, role in 0..4usize, to in 0..8usize) {
        let mut other = plan.clone();
        let i = which % plan.fets.len();
        let f = &mut other.fets[i];
        let to = to % plan.nets;
        match role {
            0 => f.0 = 1 - f.0,
            1 => f.1 = to,
            2 => f.2 = to,
            _ => { other.fets.remove(i); }
        }
        prop_assume!(!other.fets.is_empty());
        let out = against(&plan.circuit(), &other.spice());
        let same = out.differences.is_empty();
        if plan.is(&other) {
            prop_assert!(same, "{}", result(&out).1);
        } else if same {
            // Only allowed if it makes no difference to what it does.
            prop_assert_eq!(plan.joins(), other.joins());
        }
    }
}
