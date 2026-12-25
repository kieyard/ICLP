// SPDX-License-Identifier: GPL-2.0-or-later
//! Adders with too many inputs for a truth table.

use iclp_extract::Circuit;
use iclp_sim::{Adder, Pins, Simulator, Tested, TruthTable};
use iclp_tech::Technology;

fn tech() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

/// An example, after changing its labels.
fn example(name: &str, rename: impl Fn(&str) -> String) -> Circuit {
    let path = format!("{}/../../examples/{name}.iclp", env!("CARGO_MANIFEST_DIR"));
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let cell = lib.top_cells()[0];
    let mut doc = iclp_db::Document::new(lib);
    let labels: Vec<_> = {
        let c = doc.library().cell(cell).unwrap();
        c.labels().map(|(id, l)| (id, l.clone())).collect()
    };
    let mut ed = doc.edit("rename");
    for (id, mut l) in labels {
        l.text = rename(&l.text);
        ed.replace_label(cell, id, l).unwrap();
    }
    ed.commit();
    iclp_extract::circuit(doc.library(), cell, &tech())
}

fn test(c: &Circuit) -> Option<(Adder, Tested)> {
    let start = Simulator::new(c, &tech());
    let pins = Pins::new(c, &start);
    let adder = Adder::new(&pins)?;
    let tested = adder.test(&start, &pins, c.transistors.len());
    Some((adder, tested))
}

#[test]
fn the_eight_bit_example_adds() {
    let c = example("adder8", str::to_owned);
    assert!(TruthTable::new(&c, &tech()).is_err(), "it has 17 inputs");
    let (adder, tested) = test(&c).unwrap();
    assert_eq!(adder.bits(), 8);
    assert!(adder.has_carry_in() && !adder.subtracts());
    assert!(tested.tried > 500 && !tested.all, "{}", tested.tried);
    assert_eq!((tested.wrong, tested.examples.len()), (0, 0));
}

#[test]
fn a_small_adder_is_tried_completely() {
    let (adder, tested) = test(&example("adder2", str::to_owned)).unwrap();
    assert_eq!((adder.bits(), tested.tried, tested.all), (2, 32, true));
    assert_eq!(tested.wrong, 0);
}

#[test]
fn mistakes_are_found_and_described() {
    // Two sums the wrong way round.
    let swapped = |l: &str| match l {
        "S6" => "S7".to_owned(),
        "S7" => "S6".to_owned(),
        l => l.to_owned(),
    };
    let (adder, tested) = test(&example("adder8", swapped)).unwrap();
    assert!(tested.wrong > 50);
    assert_eq!(tested.examples.len(), 20);
    let s = tested.examples.iter().find(|s| s.b == 64 && s.a == 64);
    assert_eq!(
        adder.describe(s.unwrap()),
        "64 + 64: S is 64, but should be 128"
    );
    let bits = adder.inputs(s.unwrap());
    assert_eq!((bits.len(), bits.iter().filter(|b| **b).count()), (17, 2));
}

#[test]
fn other_cells_are_not_adders() {
    assert!(test(&example("nand2", str::to_owned)).is_none());
    // One bit has gone missing.
    let c = example("adder8", |l| l.replace("A3", "X"));
    assert!(test(&c).is_none());
}
