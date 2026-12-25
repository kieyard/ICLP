// SPDX-License-Identifier: GPL-2.0-or-later
//! Which wire and transistor of a layout is which of the circuit it is
//! compared with.

use iclp_db::Library;
use iclp_extract::{Circuit, Comparison, Netlist, compare};
use iclp_tech::Technology;

fn example(name: &str, tech: &Technology) -> (Library, Circuit) {
    let path = format!("{}/../../examples/{name}.iclp", env!("CARGO_MANIFEST_DIR"));
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let cell = lib.top_cells()[0];
    let circuit = iclp_extract::circuit(&lib, cell, tech);
    (lib, circuit)
}

/// Every transistor's wires have to be pairs too.
fn check(circuit: &Circuit, netlist: &Netlist, c: &Comparison) {
    let known = |m: usize, t: usize| c.pairs.nets.contains(&(m, t));
    for (mine, theirs) in &c.pairs.transistors {
        for (m, t) in mine.iter().zip(theirs) {
            let (a, b) = (&circuit.transistors[*m], &netlist.parts[*t]);
            assert_eq!(a.device, b.device);
            assert!(known(a.gate, b.gate));
            let [p, q] = b.ends;
            let straight = known(a.source, p) && known(a.drain, q);
            assert!(straight || known(a.source, q) && known(a.drain, p));
        }
    }
}

#[test]
fn everything_in_a_layout_that_is_right_has_a_partner() {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    for name in ["inverter", "nand2", "nor2", "xor2", "full_adder", "adder2"] {
        let (_, circuit) = example(name, &tech);
        let netlist = Netlist::from_circuit(&circuit, name, &tech);
        let c = compare(&circuit, &netlist, &tech);
        assert!(c.differences.is_empty(), "{name}");
        let n = c.pairs.transistors.iter().map(|p| p.0.len()).sum::<usize>();
        assert_eq!(n, circuit.transistors.len(), "{name}");
        check(&circuit, &netlist, &c);
        // The wires between transistors in a row are found as well.
        for t in 0..netlist.nets.len() {
            let on = |p: &iclp_extract::Part| p.gate == t || p.ends.contains(&t);
            let used = netlist.parts.iter().any(on);
            let found = c.pairs.nets.iter().any(|p| p.1 == t);
            assert_eq!(used, found, "{name}: {}", netlist.nets[t]);
        }
    }
}

#[test]
fn a_mistake_leaves_the_rest_in_pairs() {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let (_, circuit) = example("full_adder", &tech);
    let mut netlist = Netlist::from_circuit(&circuit, "wrong", &tech);
    let gone = netlist.parts.pop().unwrap();
    let c = compare(&circuit, &netlist, &tech);
    assert!(!c.differences.is_empty(), "{} is missing", gone.name);
    let n = c.pairs.transistors.iter().map(|p| p.1.len()).sum::<usize>();
    assert!(n + 2 >= netlist.parts.len(), "{n}");

    // One that is missing in the layout is named by its place in the netlist.
    netlist.parts.push(gone.clone());
    netlist.parts.push(iclp_extract::Part {
        gate: gone.ends[1],
        ends: [gone.gate, gone.ends[0]],
        ..gone
    });
    let c = compare(&circuit, &netlist, &tech);
    let named =
        |d: &iclp_extract::Difference| !d.wanted.parts.is_empty() || !d.wanted.nets.is_empty();
    assert!(c.differences.iter().any(named));
}
