// SPDX-License-Identifier: GPL-2.0-or-later
//! Everything the generators draw has to pass the design rules, and be the part
//! that was asked for when ICLP works out the circuit again.

use iclp_db::{CellId, Document, Library, Shape};
use iclp_gen::{MOST, Part, lower_layers, smallest};
use iclp_geom::Point;
use iclp_tech::{RuleCheck, Technology};
use proptest::prelude::*;

fn edu() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn drawn(part: &Part, tech: &Technology) -> (Library, CellId) {
    let mut doc = Document::new(Library::new("test", tech.dbu_per_micron));
    let shapes = part.draw(tech).unwrap_or_else(|e| panic!("{part:?}: {e}"));
    let mut ed = doc.edit("Draw");
    let cell = ed.create_cell(&part.cell_name()).unwrap();
    for (layer, r) in shapes {
        let layer = ed.layer(&layer);
        ed.add_shape(cell, layer, Shape::Rect(r)).unwrap();
    }
    ed.commit();
    (doc.into_library(), cell)
}

fn transistor(device: &str, width: i64, length: i64, fingers: u32) -> Part {
    Part::Transistor {
        device: device.into(),
        width,
        length,
        fingers,
    }
}

/// Draws a part and checks it, giving what it is.
fn is_clean(part: &Part, tech: &Technology) -> Result<(Library, CellId), String> {
    let (lib, cell) = drawn(part, tech);
    let report = iclp_drc::check(&lib, cell, tech).unwrap();
    match report.violations.first() {
        None => Ok((lib, cell)),
        Some(v) => {
            let rule = &tech.rules[v.rule].id;
            Err(format!(
                "{part:?} breaks {rule}: {}",
                iclp_drc::describe(v, tech)
            ))
        }
    }
}

fn works(part: &Part, tech: &Technology) -> Result<(), String> {
    let (lib, cell) = is_clean(part, tech)?;
    let Part::Transistor {
        device,
        width,
        length,
        fingers,
    } = part
    else {
        // All of it is one wire.
        let nets = iclp_extract::nets(&lib, cell, tech);
        return if nets.len() == 1 {
            Ok(())
        } else {
            Err(format!("{part:?} is {} wires", nets.len()))
        };
    };
    let c = iclp_extract::circuit(&lib, cell, tech);
    let fail = |what: &str| Err(format!("{part:?}: {what}"));
    if c.transistors.len() != *fingers as usize || !c.bad_gates.is_empty() {
        return fail("wrong number of transistors");
    }
    if c.nets.len() != 3 {
        return fail("should have a source, a drain and a gate");
    }
    for t in &c.transistors {
        let same_kind = tech.devices[t.device].name == *device;
        let size =
            (t.width - *width as f64).abs() < 1e-6 && (t.length - *length as f64).abs() < 1e-6;
        if !same_kind || !size {
            return fail("wrong kind or size");
        }
        if t.source == t.drain || t.gate == t.source || t.gate == t.drain {
            return fail("shorted");
        }
    }
    let gates: std::collections::BTreeSet<_> = c.transistors.iter().map(|t| t.gate).collect();
    if gates.len() != 1 {
        return fail("gates aren't joined");
    }
    Ok(())
}

#[test]
fn transistors_pass_the_rules_and_are_what_was_asked_for() {
    let tech = edu();
    for device in ["nmos", "pmos"] {
        assert_eq!(smallest(&tech, device), Some((400, 200)));
        for width in [400, 450, 500, 600, 750, 800, 1000, 1600, 3000] {
            for length in [200, 250, 300, 1000] {
                for fingers in [1, 2, 3, 4, 7] {
                    works(&transistor(device, width, length, fingers), &tech).unwrap();
                }
            }
        }
    }
}

#[test]
fn blocks_and_taps_pass_the_rules_and_are_one_wire() {
    let tech = edu();
    assert_eq!(lower_layers(&tech, "contact"), ["ndiff", "pdiff", "poly"]);
    assert_eq!(lower_layers(&tech, "via1"), ["metal1"]);
    for (columns, rows) in [(1, 1), (1, 5), (4, 1), (2, 3), (9, 9)] {
        for via in ["contact", "via1"] {
            for on in lower_layers(&tech, via) {
                let part = Part::Holes {
                    via: via.into(),
                    on: on.into(),
                    columns,
                    rows,
                };
                works(&part, &tech).unwrap();
            }
        }
        for device in ["nmos", "pmos"] {
            let part = Part::Tap {
                device: device.into(),
                columns,
                rows,
            };
            works(&part, &tech).unwrap();
            let (lib, cell) = drawn(&part, &tech);
            let shows = |layer: &str| {
                lib.find_layer(layer)
                    .is_some_and(|l| lib.cell(cell).unwrap().shapes().any(|(_, x, _)| x == l))
            };
            assert!(shows("tap"));
            assert_eq!(shows("nwell"), device == "pmos");
        }
    }
}

const SKY: [&str; 3] = ["nfet_01v8", "pfet_01v8", "pfet_01v8_hvt"];

fn sky() -> Technology {
    iclp_tech::bundled("sky130").unwrap()
}

#[test]
fn sky130_transistors_come_with_their_implants() {
    let tech = sky();
    for device in SKY {
        assert_eq!(smallest(&tech, device), Some((420, 150)));
        for width in [420, 425, 550, 645, 650, 1000, 1005, 3000] {
            for length in [150, 155, 180, 500, 2000] {
                for fingers in [1, 2, 3, 4, 7] {
                    works(&transistor(device, width, length, fingers), &tech).unwrap();
                }
            }
        }
    }
    let why = |w, l| transistor("nfet_01v8", w, l, 1).draw(&tech).unwrap_err();
    assert_eq!(why(415, 150), "The width must be at least 0.42 µm.");
    assert!(why(421, 150).contains("steps of 0.005 µm"));
    assert!(why(420, 151).contains("steps of 0.005 µm"));
}

#[test]
fn sky130_blocks_and_taps_pass_the_rules() {
    let tech = sky();
    // Which implant would diffusion need?
    assert_eq!(lower_layers(&tech, "licon1"), ["poly"]);
    let on_diffusion = Part::Holes {
        via: "licon1".into(),
        on: "diff".into(),
        columns: 1,
        rows: 1,
    };
    assert!(on_diffusion.draw(&tech).is_err());
    for (columns, rows) in [(1, 1), (1, 5), (4, 1), (2, 3), (9, 9)] {
        for via in ["licon1", "mcon", "via", "via2", "via3", "via4"] {
            let on = lower_layers(&tech, via)[0].to_owned();
            let part = Part::Holes {
                via: via.into(),
                on,
                columns,
                rows,
            };
            works(&part, &tech).unwrap();
        }
        for device in SKY {
            let part = Part::Tap {
                device: device.into(),
                columns,
                rows,
            };
            works(&part, &tech).unwrap();
            let shapes = part.draw(&tech).unwrap();
            let has = |layer: &str| shapes.iter().any(|(l, _)| l == layer);
            let in_well = device != "nfet_01v8";
            let implants = (has("nsdm"), has("psdm"), has("hvtp"), has("nwell"));
            assert_eq!(implants, (in_well, !in_well, false, in_well));
        }
    }
}

const GF: [(&str, i64, i64); 4] = [
    ("nfet_03v3", 360, 280),
    ("pfet_03v3", 360, 280),
    ("nfet_06v0", 360, 700),
    ("pfet_06v0", 360, 550),
];

#[test]
fn gf180mcu_transistors_follow_the_rules_for_their_voltage() {
    let tech = iclp_tech::bundled("gf180mcu").unwrap();
    for (device, w, l) in GF {
        assert_eq!(smallest(&tech, device), Some((w, l)), "{device}");
        for width in [w, w + 5, 420, 650, 1000, 3005] {
            for length in [l, l + 5, 1000, 2000] {
                for fingers in [1, 2, 3, 4, 7] {
                    works(&transistor(device, width, length, fingers), &tech).unwrap();
                }
            }
        }
        let shapes = transistor(device, 1000, l, 2).draw(&tech).unwrap();
        let thick = shapes.iter().any(|(l, _)| l == "dualgate");
        assert_eq!(thick, device.contains("06v0"));
    }
    let why = |device| transistor(device, 1000, 275, 1).draw(&tech).unwrap_err();
    assert_eq!(
        why("nfet_06v0"),
        "The length must be at least 0.7 µm: with a shorter channel, nfet_06v0 doesn't switch off \
         properly."
    );
}

/// Taps are on the same layer as the transistors here, with the other implant.
#[test]
fn gf180mcu_blocks_and_taps_pass_the_rules() {
    let tech = iclp_tech::bundled("gf180mcu").unwrap();
    assert_eq!(lower_layers(&tech, "contact"), ["poly2"]);
    for (columns, rows) in [(1, 1), (1, 5), (4, 1), (2, 3), (9, 9)] {
        for via in ["contact", "via1", "via2", "via3", "via4"] {
            let on = lower_layers(&tech, via)[0].to_owned();
            let part = Part::Holes {
                via: via.into(),
                on,
                columns,
                rows,
            };
            works(&part, &tech).unwrap();
        }
        for (device, ..) in GF {
            let part = Part::Tap {
                device: device.into(),
                columns,
                rows,
            };
            works(&part, &tech).unwrap();
            let shapes = part.draw(&tech).unwrap();
            let has = |layer: &str| shapes.iter().any(|(l, _)| l == layer);
            let in_well = device.starts_with('p');
            let around = (has("nplus"), has("pplus"), has("nwell"), has("dualgate"));
            let thick = device.contains("06v0");
            assert_eq!(around, (in_well, !in_well, in_well, thick));
        }
    }
}

/// Fingers are one transistor as far as the circuit is concerned.
#[test]
fn fingers_are_the_same_as_one_wide_transistor() {
    let tech = edu();
    let netlist = ".subckt t D G S\nM1 D G S GND nmos W=2.4u L=0.2u\n.ends\n";
    let part = transistor("nmos", 800, 200, 3);
    let (lib, cell) = drawn(&part, &tech);
    let mut doc = Document::new(lib);
    let circuit = iclp_extract::circuit(doc.library(), cell, &tech);
    let t = &circuit.transistors[0];
    let place = |net: usize| {
        let (layer, rect, _) = circuit.nets.pieces().find(|p| p.2 == net).unwrap();
        (
            layer,
            Point::new((rect.x0 + rect.x1) / 2, (rect.y0 + rect.y1) / 2),
        )
    };
    let names = [(t.source, "S"), (t.gate, "G"), (t.drain, "D")];
    let places = names.map(|(net, name)| (place(net), name));
    let mut ed = doc.edit("Name");
    for ((layer, at), name) in places {
        let layer = ed.layer(tech.layer_name(layer));
        let text = name.to_owned();
        let label = iclp_db::Label {
            text,
            layer,
            at,
            pin: true,
        };
        ed.add_label(cell, label).unwrap();
    }
    ed.commit();
    let circuit = iclp_extract::circuit(doc.library(), cell, &tech);
    let wanted = iclp_extract::Netlist::from_spice(netlist, Some("t"), &tech).unwrap();
    let c = iclp_extract::compare(&circuit, &wanted, &tech);
    assert!(c.differences.is_empty(), "{:?}", c.differences);
}

#[test]
fn sizes_that_cannot_be_made_are_explained() {
    let tech = edu();
    let why = |p: Part| p.draw(&tech).unwrap_err();
    assert_eq!(
        why(transistor("nmos", 390, 200, 1)),
        "The width must be at least 0.4 µm, to leave room for a contact."
    );
    assert_eq!(
        why(transistor("nmos", 400, 190, 1)),
        "The length must be at least 0.2 µm: poly can't be made any narrower."
    );
    assert!(why(transistor("nmos", 400, 200, 0)).contains("from 1 to 64"));
    assert!(why(transistor("nmos", 400, 200, MOST + 1)).contains("from 1 to 64"));
    assert!(why(transistor("nmos", i64::MAX, 200, 1)).contains("100 µm"));
    assert!(why(transistor("nmos", 100_000, 200, 64)).contains("too big"));
    assert!(why(transistor("bjt", 400, 200, 1)).contains("bjt"));
    let holes = |via: &str, on: &str| Part::Holes {
        via: via.into(),
        on: on.into(),
        columns: 1,
        rows: 1,
    };
    assert!(why(holes("contact", "metal1")).contains("can't join"));
    assert!(why(holes("contact", "metal2")).contains("can't join"));
    assert!(why(holes("poly", "metal1")).contains("no contacts"));
}

#[test]
fn what_a_part_is_made_from_can_be_read_back() {
    let parts = [
        transistor("pmos", 800, 200, 3),
        Part::Holes {
            via: "via1".into(),
            on: "metal1".into(),
            columns: 2,
            rows: 5,
        },
        Part::Tap {
            device: "nmos".into(),
            columns: 4,
            rows: 1,
        },
    ];
    for part in parts {
        let record = part.record();
        assert_eq!(Part::from_record(&record), Some(part));
        let change = |f: &dyn Fn(&mut iclp_db::Generated)| {
            let mut r = record.clone();
            f(&mut r);
            Part::from_record(&r)
        };
        assert_eq!(change(&|r| r.version += 1), None, "from a newer ICLP");
        assert_eq!(change(&|r| r.generator = "ring".into()), None);
        assert_eq!(change(&|r| r.params.clear()), None);
        let extra = |r: &mut iclp_db::Generated| {
            r.params.insert("guard".into(), "1".into());
        };
        assert_eq!(change(&extra), None, "would lose a setting");
    }
}

/// Rules with every distance changed by up to three times.
fn other_rules(factors: &[u8]) -> Technology {
    let mut tech = edu();
    for (rule, f) in tech.rules.iter_mut().zip(factors.iter().cycle()) {
        let scale = |v: &mut i64| *v = *v * i64::from(*f) / 20;
        match &mut rule.check {
            RuleCheck::Width { min, .. }
            | RuleCheck::Spacing { min, .. }
            | RuleCheck::Enclosure { min, .. }
            | RuleCheck::Extension { min, .. } => scale(min),
            RuleCheck::ExactSize { size, .. } => scale(size),
            RuleCheck::Area { min, .. } | RuleCheck::EnclosedArea { min, .. } => {
                *min = *min * i128::from(*f) / 5
            }
            RuleCheck::Rectangle { .. } | RuleCheck::Grid { .. } | RuleCheck::Landing { .. } => {}
        }
    }
    tech
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn parts_follow_whatever_the_rules_are(
        factors in proptest::collection::vec(10u8..60, 39),
        device in prop_oneof![Just("nmos"), Just("pmos")],
        (wider, longer) in (0i64..1500, 0i64..700),
        (fingers, columns, rows) in (1u32..6, 1u32..5, 1u32..5),
        on in prop_oneof![Just("ndiff"), Just("pdiff"), Just("poly"), Just("metal1")],
    ) {
        let tech = other_rules(&factors);
        let (w, l) = smallest(&tech, device).unwrap();
        let via = if on == "metal1" { "via1" } else { "contact" };
        let (via, on, device) = (via.to_owned(), on.to_owned(), device.to_owned());
        let parts = [
            transistor(&device, w + wider, l + longer, fingers),
            Part::Holes { via, on, columns, rows },
            Part::Tap { device, columns, rows },
        ];
        for part in parts {
            if let Err(e) = works(&part, &tech) {
                return Err(TestCaseError::fail(e));
            }
        }
    }
}
