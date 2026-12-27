// SPDX-License-Identifier: GPL-2.0-or-later
//! Circuits in `gf180mcu`, where transistors and taps are on the same layer.
//! `scripts/check_gf180mcu.py` compares hundreds of ready-made cells with their
//! netlists.
#![allow(missing_docs)]

mod common;

use common::{Wire, design};
use iclp_extract::{Netlist, circuit, compare, spice};
use iclp_tech::Technology;

fn gf() -> Technology {
    iclp_tech::bundled("gf180mcu").unwrap()
}

fn example() -> (iclp_db::Library, iclp_db::CellId) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/gf180mcu_inverter.iclp"
    );
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let top = lib.top_cells()[0];
    (lib, top)
}

const COMP: Wire = ("comp", [0, 0, 1600, 650]);
const GATE: Wire = ("poly2", [450, -300, 1150, 950]);
const AROUND: [i64; 4] = [-500, -700, 2100, 1350];

#[test]
fn what_is_around_a_gate_says_which_transistor_it_is() {
    for (around, name) in [
        (&["nplus"][..], "nfet_03v3"),
        (&["nwell", "pplus"], "pfet_03v3"),
        (&["nplus", "dualgate"], "nfet_06v0"),
        (&["nwell", "pplus", "dualgate"], "pfet_06v0"),
        // Marked for 5 V, it's still the same kind.
        (&["nplus", "dualgate", "v5_xtor"], "nfet_06v0"),
    ] {
        let mut shapes = vec![COMP, GATE];
        shapes.extend(around.iter().map(|l| (*l, AROUND)));
        let (lib, cell) = design(&shapes, &[]);
        let c = circuit(&lib, cell, &gf());
        assert_eq!((c.bad_gates.len(), c.transistors.len()), (0, 1), "{name}");
        assert!(c.counts(&gf()).contains(&(name.into(), 1)), "{around:?}");
    }
    // With both implants there is a transistor, and `comp.implant` complains.
    for around in [&[][..], &["pplus"], &["nwell"], &["nwell", "nplus"]] {
        let mut shapes = vec![COMP, GATE];
        shapes.extend(around.iter().map(|l| (*l, AROUND)));
        let (lib, cell) = design(&shapes, &[]);
        let c = circuit(&lib, cell, &gf());
        assert_eq!(
            (c.bad_gates.len(), c.transistors.len()),
            (1, 0),
            "{around:?}"
        );
    }
}

#[test]
fn the_example_is_an_inverter() {
    let (lib, cell) = example();
    let c = circuit(&lib, cell, &gf());
    let text = spice(&c, &lib, cell, &gf());
    for want in [
        ".subckt gf180mcu_inverter A Y GND VDD",
        "Y A GND GND nfet_03v3 W=0.9u L=0.28u",
        "Y A VDD VDD pfet_03v3 W=1.8u L=0.28u",
    ] {
        assert!(text.contains(want), "{text}");
    }
    // As the factory's own netlists write it, with the wafer and the well as pins.
    let theirs = "
        .subckt inverter A GND VDD VNW VPW Y
        X0 Y A GND VPW nfet_03v3 W=0.9u L=0.28u
        X1 Y A VDD VNW pfet_03v3 W=1.8u L=0.28u
        .ends";
    let netlist = Netlist::from_spice(theirs, None, &gf()).unwrap();
    let result = compare(&c, &netlist, &gf());
    assert_eq!(result.differences, []);
}
