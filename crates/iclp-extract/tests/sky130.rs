// SPDX-License-Identifier: GPL-2.0-or-later
//! Circuits in `sky130`, where what is around a gate says which kind of
//! transistor it is. `scripts/check_sky130.py` compares hundreds of the foundry's
//! own cells with their netlists.
#![allow(missing_docs)]

mod common;

use common::{Wire, design};
use iclp_extract::{Circuit, Netlist, circuit, compare, spice};
use iclp_tech::Technology;

fn sky() -> Technology {
    iclp_tech::bundled("sky130").unwrap()
}

fn example() -> (iclp_db::Library, iclp_db::CellId) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sky130_inverter.iclp"
    );
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let top = lib.top_cells()[0];
    (lib, top)
}

const DIFF: Wire = ("diff", [0, 0, 1000, 650]);
const GATE: Wire = ("poly", [400, -200, 550, 850]);
const AROUND: [i64; 4] = [-200, -200, 1200, 850];

fn gate_in(around: &[&str]) -> (Circuit, Vec<(String, usize)>) {
    let mut shapes = vec![DIFF, GATE];
    shapes.extend(around.iter().map(|l| (*l, AROUND)));
    let (lib, cell) = design(&shapes, &[]);
    let c = circuit(&lib, cell, &sky());
    let counts = c.counts(&sky());
    (c, counts)
}

#[test]
fn what_is_around_a_gate_says_which_transistor_it_is() {
    for (around, name) in [
        (&["nsdm"][..], "nfet_01v8"),
        (&["nwell", "psdm"], "pfet_01v8"),
        (&["nwell", "psdm", "hvtp"], "pfet_01v8_hvt"),
    ] {
        let (c, counts) = gate_in(around);
        assert_eq!(c.bad_gates, [], "{around:?}");
        assert_eq!(c.transistors.len(), 1);
        assert!(counts.contains(&(name.into(), 1)), "{around:?}: {counts:?}");
        // The kind that isn't used is only listed if no other is like it.
        assert_eq!(counts.len(), 2);
    }
    for around in [&[][..], &["psdm"], &["nwell"], &["nwell", "nsdm"]] {
        let (c, _) = gate_in(around);
        assert_eq!(c.transistors, [], "{around:?}");
        let [bad] = &c.bad_gates[..] else {
            panic!("{around:?}: {:?}", c.bad_gates);
        };
        assert!(!bad.doped);
        assert!(bad.explain().contains("implant"), "{}", bad.explain());
    }
}

#[test]
fn an_implant_that_covers_half_the_gate_makes_no_transistor() {
    let (lib, cell) = design(&[DIFF, GATE, ("nsdm", [-200, -200, 500, 850])], &[]);
    let c = circuit(&lib, cell, &sky());
    assert_eq!((c.transistors.len(), c.bad_gates.len()), (0, 1));
}

#[test]
fn the_example_is_an_inverter() {
    let (lib, cell) = example();
    let c = circuit(&lib, cell, &sky());
    let text = spice(&c, &lib, cell, &sky());
    assert!(
        text.contains(".subckt sky130_inverter A Y GND VDD"),
        "{text}"
    );
    assert!(
        text.contains("Y A GND GND nfet_01v8 W=0.65u L=0.15u"),
        "{text}"
    );
    assert!(
        text.contains("Y A VDD VDD pfet_01v8 W=1u L=0.15u"),
        "{text}"
    );
}

#[test]
fn netlists_from_the_foundry_can_be_compared() {
    // With the wafer and the well as pins, longer names and sizes in micrometres.
    let text = "
        .subckt inverter A GND VNB VPB VDD Y
        X0 Y A GND VNB sky130_fd_pr__nfet_01v8 w=0.65 l=0.15
        X1 VDD A Y VPB sky130_fd_pr__pfet_01v8 w=1 l=0.15
        .ends";
    let (lib, cell) = example();
    let c = circuit(&lib, cell, &sky());
    let same = |text: &str| {
        let netlist = Netlist::from_spice(text, None, &sky()).unwrap();
        compare(&c, &netlist, &sky())
    };
    let result = same(text);
    assert_eq!(result.differences, []);
    assert_eq!(
        result.notes,
        ["The wafer and the wells aren't compared, so these pins were left out: VNB, VPB."]
    );
    // The longest name that fits counts, so this is another kind of PMOS.
    assert_ne!(
        same(&text.replace("pfet_01v8", "pfet_01v8_hvt")).differences,
        []
    );
}

#[test]
fn labels_on_wells_are_not_mistakes() {
    let shapes = [("nwell", [0, 0, 2000, 2000]), ("met1", [0, 0, 500, 500])];
    let odd = |labels: &[common::Name]| {
        let (lib, cell) = design(&shapes, labels);
        iclp_extract::nets(&lib, cell, &sky()).problems().len()
    };
    assert_eq!(
        odd(&[("VPB", "nwell", [9, 9]), ("cell", "83/44", [0, 0])]),
        0
    );
    assert_eq!(odd(&[("A", "met1", [900, 900])]), 1);
}
