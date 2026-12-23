// SPDX-License-Identifier: GPL-2.0-or-later
//! Finding transistors, measuring them and writing netlists.

mod common;

use common::{Name, Wire, design};
use iclp_extract::{Circuit, circuit, spice};

fn find(shapes: &[Wire], labels: &[Name]) -> (Circuit, String) {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let (lib, cell) = design(shapes, labels);
    let c = circuit(&lib, cell, &tech);
    let text = spice(&c, &lib, cell, &tech);
    (c, text)
}

fn sizes(shapes: &[Wire]) -> Vec<(f64, f64)> {
    let (c, _) = find(shapes, &[]);
    assert_eq!(c.bad_gates, []);
    c.transistors.iter().map(|t| (t.width, t.length)).collect()
}

const DIFFUSION: Wire = ("ndiff", [0, 0, 1000, 600]);

#[test]
fn width_is_along_the_gate_and_length_is_across_it() {
    let upright = ("poly", [400, -200, 600, 800]);
    assert_eq!(sizes(&[DIFFUSION, upright]), [(600.0, 200.0)]);
    let level = ("poly", [-200, 200, 1200, 400]);
    assert_eq!(sizes(&[DIFFUSION, level]), [(1000.0, 200.0)]);
    // Two fingers are two transistors.
    let other = ("poly", [800, -200, 900, 800]);
    assert_eq!(
        sizes(&[DIFFUSION, upright, other]),
        [(600.0, 200.0), (600.0, 100.0)]
    );
}

#[test]
fn odd_shapes_are_measured_as_klayout_does() {
    // A gate that turns a corner, and diffusion wider on one side.
    let bent = [
        ("ndiff", [0, 0, 1000, 1000]),
        ("poly", [400, -200, 600, 500]),
        ("poly", [400, 300, 1200, 500]),
    ];
    assert_eq!(sizes(&bent), [(900.0, 200.0)]);
    let step = [
        ("ndiff", [0, 0, 500, 600]),
        ("ndiff", [500, 0, 1000, 900]),
        ("poly", [400, -200, 600, 1100]),
    ];
    assert_eq!(sizes(&step), [(750.0, 200.0)]);
}

#[test]
fn a_gate_needs_diffusion_on_exactly_two_sides() {
    for (gates, sides) in [
        // Too short, so current can go round the end.
        (vec![("poly", [400, -200, 600, 300])], 1),
        // Everything covered.
        (vec![("poly", [-100, -200, 1100, 800])], 0),
        // A T cuts it in three.
        (
            vec![
                ("poly", [400, -200, 600, 800]),
                ("poly", [400, 200, 1200, 400]),
            ],
            3,
        ),
    ] {
        let mut shapes = vec![DIFFUSION];
        shapes.extend(gates);
        let (c, text) = find(&shapes, &[]);
        assert_eq!(c.transistors, []);
        assert_eq!(c.bad_gates.len(), 1);
        assert_eq!(c.bad_gates[0].sides, sides);
        assert!(text.contains("WARNING: 1 gate"), "{text}");
    }
}

#[test]
fn the_source_is_the_side_on_the_supply() {
    let gate = ("poly", [400, -200, 600, 800]);
    for (ground, out) in [([100, 300], [900, 300]), ([900, 300], [100, 300])] {
        let labels = [
            ("gnd", "ndiff", ground),
            ("Y", "ndiff", out),
            ("A", "poly", [500, 700]),
        ];
        let (_, text) = find(&[DIFFUSION, gate], &labels);
        let line = "M1 Y A gnd GND nmos W=0.6u L=0.2u\n";
        assert!(text.contains(line), "{text}");
        assert!(text.contains(".subckt top A Y gnd\n"), "{text}");
        assert!(!text.contains("WARNING"), "{text}");
    }
}

#[test]
fn every_wire_in_a_netlist_has_a_name_of_its_own() {
    let shapes = [
        DIFFUSION,
        ("poly", [400, -200, 600, 800]),
        ("metal1", [0, 2000, 300, 2300]),
    ];
    let labels = [
        // The same name to SPICE, which ignores capitals.
        ("a", "ndiff", [100, 300]),
        ("A", "ndiff", [900, 300]),
        // SPICE keeps 0 for ground.
        ("0", "poly", [500, 700]),
        // Two names on one wire.
        ("P", "metal1", [100, 2100]),
        ("Q", "metal1", [200, 2100]),
    ];
    let (_, text) = find(&shapes, &labels);
    let line = text.lines().find(|l| l.starts_with("M1 ")).unwrap();
    let words: Vec<&str> = line.split(' ').collect();
    assert_eq!(words[2], "n0");
    let mut ends = [words[1].to_lowercase(), words[3].to_lowercase()];
    ends.sort();
    assert_eq!(ends, ["a", "a_2"]);
    assert!(text.contains("P and Q are joined together"), "{text}");
    assert!(text.contains("no wire is called GND"), "{text}");
}
