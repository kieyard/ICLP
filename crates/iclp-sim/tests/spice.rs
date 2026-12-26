// SPDX-License-Identifier: GPL-2.0-or-later
//! What is written for ngspice, and what is read and measured from its result.

use iclp_extract::Circuit;
use iclp_sim::spice::{
    Bench, Curves, Drive, Kind, Ngspice, RunError, changes, every_combination, supplied,
    thresholds, unsettled,
};
use iclp_sim::{Pins, Simulator};
use iclp_tech::Technology;
use std::time::Duration;

fn example(name: &str) -> (Circuit, Technology) {
    let path = format!("{}/../../examples/{name}.iclp", env!("CARGO_MANIFEST_DIR"));
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let tech = iclp_tech::bundled(lib.technology().unwrap()).unwrap();
    let circuit = iclp_extract::circuit(&lib, lib.top_cells()[0], &tech);
    (circuit, tech)
}

fn pins(circuit: &Circuit, tech: &Technology) -> Pins {
    Pins::new(circuit, &Simulator::new(circuit, tech))
}

/// A file like those of ngspice, with these columns.
fn raw(names: &[&str], columns: &[&[f64]]) -> Vec<u8> {
    let points = columns[0].len();
    let mut out = format!(
        "Title: test\nFlags: real\nNo. Variables: {}\nNo. Points: {points}   \nVariables:\n",
        names.len()
    );
    for (i, n) in names.iter().enumerate() {
        out += &format!("\t{i}\t{n}\tvoltage\n");
    }
    let mut out = (out + "Binary:\n").into_bytes();
    for p in 0..points {
        for c in columns {
            out.extend(c[p].to_le_bytes());
        }
    }
    out
}

#[test]
fn an_inverter_is_written_with_its_sizes_and_wires() {
    let (circuit, tech) = example("inverter");
    let bench = Bench::usual(&pins(&circuit, &tech), None).unwrap();
    let deck = bench.deck(&circuit, &tech).unwrap();
    for part in [
        ".model nmos_model nmos ",
        "Vsupply high 0 1.8\n",
        " 0 0 nmos_model W=0.6000u L=0.2000u\n",
        " high high pmos_model W=0.8000u L=0.2000u\n",
        "pwl(0 0\n+ 1.000000e-9 0 1.020000e-9 1.8\n+ 2.000000e-9 1.8 2.020000e-9 0)",
        ".tran 5.0000e-12 3.000000e-9 ",
    ] {
        assert!(deck.contains(part), "{part:?} isn't in\n{deck}");
    }
    // The names on the layout aren't used, whatever they are.
    assert!(!deck.contains("VDD") && !deck.contains(".control"));

    // A bigger load makes a bigger capacitor on the output, and only there.
    let more = Bench {
        load: 10e-15,
        ..bench.clone()
    };
    let more = more.deck(&circuit, &tech).unwrap();
    let different = deck.lines().zip(more.lines()).filter(|(a, b)| a != b);
    let farads = |l: &str| -> f64 {
        let last = l.split(' ').next_back().unwrap();
        last.trim_end_matches('f').parse().unwrap()
    };
    let different: Vec<f64> = different.map(|(a, b)| farads(b) - farads(a)).collect();
    assert_eq!(different.len(), 1);
    assert!((different[0] - 7.0).abs() < 1e-6);

    let sweep = Bench::usual(&pins(&circuit, &tech), Some("A")).unwrap();
    let sweep = sweep.deck(&circuit, &tech).unwrap();
    assert!(sweep.contains(".dc Vin0 0 1.8 0.005000\n"), "{sweep}");
    assert!(Bench::usual(&pins(&circuit, &tech), Some("B")).is_none());
}

#[test]
fn circuits_that_cannot_be_simulated_say_why() {
    let (circuit, tech) = example("nmos");
    let bench = Bench::usual(&pins(&circuit, &tech), None).unwrap();
    let why = bench.deck(&circuit, &tech).unwrap_err();
    assert!(why.contains("GND") && why.contains("Label"), "{why}");
    let (circuit, mut tech) = example("inverter");
    let bench = Bench::usual(&pins(&circuit, &tech), None).unwrap();
    let why = bench.deck(&Circuit::default(), &tech).unwrap_err();
    assert!(why.contains("no transistors"), "{why}");
    tech.supply = None;
    let why = bench.deck(&circuit, &tech).unwrap_err();
    assert!(why.contains("doesn't say how"), "{why}");
}

#[test]
fn every_combination_changes_one_input_at_a_time() {
    let (circuit, tech) = example("full_adder");
    let drives = every_combination(&pins(&circuit, &tech));
    let rows: Vec<Vec<bool>> = (0..drives[0].levels.len())
        .map(|i| drives.iter().map(|d| d.levels[i]).collect())
        .collect();
    assert_eq!((drives.len(), rows.len()), (3, 9));
    assert_eq!(rows[0], rows[8]);
    for w in rows.windows(2) {
        assert_eq!(w[0].iter().zip(&w[1]).filter(|(a, b)| a != b).count(), 1);
    }
    let mut different = rows[..8].to_vec();
    different.sort();
    different.dedup();
    assert_eq!(different.len(), 8);
}

#[test]
fn delays_and_energy_are_measured() {
    // The wire falls from 2 V to 0 V between 1.1 and 2.1 ns. The input goes up
    // at 1 ns, and is halfway 10 ps later.
    let at = [0.0, 1e-9, 1.1e-9, 2.1e-9, 4e-9];
    let wire = [2.0, 2.0, 2.0, 0.0, 0.0];
    let current = [0.0, 0.0, -1e-3, -1e-3, 0.0];
    let file = raw(&["time", "v(n7)", "i(vsupply)"], &[&at, &wire, &current]);
    let curves = Curves::from_raw(&file).unwrap();
    let bench = Bench {
        drives: vec![Drive {
            name: "A".into(),
            nets: vec![3],
            levels: vec![false, true],
            lets_go: Vec::new(),
        }],
        outputs: vec![7],
        load: 0.0,
        kind: Kind::Steps(1e-9),
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-15;
    // Steps of 1 ns are too short: it is still moving at 2 ns.
    assert!(unsettled(&curves, &bench, &[7], 2.0));
    let found = changes(&curves, &bench, &[7], 2.0);
    let [c] = &found[..] else { panic!("{found:?}") };
    assert_eq!(
        (c.net, c.rises, c.step, &c.causes[..]),
        (7, false, 1, &[0][..])
    );
    assert!(near(c.delay(), 0.59e-9), "{}", c.delay());
    // It is at a tenth just when the step ends.
    let longer = Curves::from_raw(&raw(
        &["time", "v(n7)", "i(vsupply)"],
        &[&at.map(|t| t / 2.0), &wire, &current],
    ));
    let found = changes(&longer.unwrap(), &bench, &[7], 2.0);
    assert!(found.is_empty(), "it changed before the input did");

    let (energy, most) = supplied(&curves, 1.1e-9, 2.1e-9, 2.0);
    assert!((energy - 2e-12).abs() < 1e-18 && near(most, 1e-3));

    let sweep = raw(
        &["v(v-sweep)", "v(n7)"],
        &[&[0.0, 1.0, 2.0], &[2.0, 1.5, 0.0]],
    );
    let found = thresholds(&Curves::from_raw(&sweep).unwrap(), &[7], 2.0);
    assert_eq!(found.len(), 1);
    assert!(near(found[0].at, 4.0 / 3.0) && !found[0].rises);
}

#[test]
fn results_can_be_text_as_on_windows() {
    let text = "Title: test\nNo. Variables: 2\nNo. Points: 2     \nVariables:\n\
        \t0\ttime\ttime\n\t1\tv(n1)\tvoltage\nValues:\n\
        0\t\t0.000000000000000e+00\n\t1.799999985235715e+00\n\n\
        1\t\t5.000000000000000e-14\n\t-2.5e-01\n\n";
    for text in [text.to_owned(), text.replace('\n', "\r\n")] {
        let curves = Curves::from_raw(text.as_bytes()).unwrap();
        assert_eq!(curves.at, [0.0, 5e-14]);
        assert_eq!(curves.net(1).unwrap(), [1.799999985235715, -0.25]);
        // The last point is missing, or something isn't a number.
        assert!(Curves::from_raw(&text.as_bytes()[..text.len() - 12]).is_err());
        assert!(Curves::from_raw(text.replace("-2.5e-01", "x").as_bytes()).is_err());
    }
}

#[test]
fn broken_results_are_refused() {
    let good = raw(&["time", "v(n1)"], &[&[0.0, 1.0], &[0.0, 1.0]]);
    assert!(Curves::from_raw(&good).is_ok());
    for bad in [
        &good[..good.len() - 1],
        &good[..20],
        b"",
        b"No. Variables: 99999999999999\nNo. Points: 99999999999999\nVariables:\nBinary:\n",
        b"No. Variables: 0\nNo. Points: 0\nVariables:\nBinary:\n",
    ] {
        assert!(Curves::from_raw(bad).is_err());
    }
}

#[test]
fn only_ngspice_will_do() {
    let here = std::env::current_exe().unwrap();
    assert!(Ngspice::at(here.parent().unwrap()).is_err());
    assert!(Ngspice::at(&here).is_err());
    assert!(Ngspice::at("/nowhere/ngspice".as_ref()).is_err());
}

/// The levels that the voltages end up at are those of the switch-level
/// simulator, for every combination of the inputs of every example.
#[test]
#[ignore = "needs ngspice"]
fn voltages_agree_with_the_switches() {
    let ngspice = Ngspice::find(None).expect("ngspice is installed");
    for name in [
        "inverter",
        "nand2",
        "nor2",
        "and2",
        "or2",
        "xor2",
        "full_adder",
        "adder2",
    ] {
        let (circuit, tech) = example(name);
        let pins = pins(&circuit, &tech);
        let bench = Bench::usual(&pins, None).unwrap();
        let deck = bench.deck(&circuit, &tech).unwrap();
        let curves = ngspice
            .run(&deck, Duration::from_secs(60), &|| false)
            .unwrap();
        let (supply, Kind::Steps(length)) = (tech.supply.unwrap(), bench.kind) else {
            unreachable!()
        };
        assert!(
            !unsettled(&curves, &bench, &bench.outputs, supply),
            "{name}"
        );
        let mut sim = Simulator::new(&circuit, &tech);
        for step in 0..bench.steps() {
            for d in &bench.drives {
                d.nets
                    .iter()
                    .for_each(|n| sim.set(*n, Some(d.levels[step])));
            }
            sim.settle();
            for net in &bench.outputs {
                let volts = curves.value(curves.net(*net).unwrap(), (step + 1) as f64 * length);
                let want = if sim.level(*net).bit().unwrap() {
                    supply
                } else {
                    0.0
                };
                assert!((volts - want).abs() < 0.03, "{name} step {step}: {volts} V");
            }
        }
    }
}

/// What an inverter of this size does with the models that SkyWater publishes.
/// `scripts/check_sky130_spice.py` compares whole cells.
#[test]
#[ignore = "needs ngspice"]
fn a_sky130_inverter_is_as_fast_as_a_real_one() {
    let (circuit, tech) = example("sky130_inverter");
    let bench = Bench::usual(&pins(&circuit, &tech), None).unwrap();
    let deck = bench.deck(&circuit, &tech).unwrap();
    // Both kinds of transistor are drawn on diff, so all of it counts to the wafer.
    assert!(
        !deck
            .lines()
            .any(|l| l.starts_with('C') && l.contains("_high"))
    );
    let ngspice = Ngspice::find(None).expect("ngspice is installed");
    let curves = ngspice.run(&deck, Duration::from_secs(60), &|| false);
    let found = changes(&curves.unwrap(), &bench, &bench.outputs, 1.8);
    let delays: Vec<(bool, f64)> = found.iter().map(|c| (c.rises, c.delay() * 1e12)).collect();
    let [(false, fall), (true, rise)] = delays[..] else {
        panic!("{delays:?}");
    };
    assert!((fall - 20.0).abs() < 2.0, "{fall}");
    assert!((rise - 30.0).abs() < 3.0, "{rise}");
}

#[test]
#[ignore = "needs ngspice"]
fn a_simulation_can_be_stopped_and_mistakes_are_told() {
    let ngspice = Ngspice::find(None).expect("ngspice is installed");
    let (circuit, tech) = example("full_adder");
    let mut bench = Bench::usual(&pins(&circuit, &tech), None).unwrap();
    bench.kind = Kind::Steps(1e-6);
    let deck = bench.deck(&circuit, &tech).unwrap();
    let start = std::time::Instant::now();
    let stop = || start.elapsed() > Duration::from_millis(50);
    let result = ngspice.run(&deck, Duration::from_secs(60), &stop);
    assert_eq!(result, Err(RunError::Stopped));
    let result = ngspice.run(&deck, Duration::ZERO, &|| false);
    assert_eq!(result, Err(RunError::TooLong(0)));
    assert!(start.elapsed().as_secs() < 5);
    let result = ngspice.run(
        "* nothing\nM1 a b c\n.end\n",
        Duration::from_secs(10),
        &|| false,
    );
    assert!(matches!(result, Err(RunError::Failed(_))), "{result:?}");
}
