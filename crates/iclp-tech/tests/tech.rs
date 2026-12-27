// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]
use iclp_tech::units::{Units, parse_area, parse_length};
use iclp_tech::*;

const U: Units = Units {
    dbu_per_micron: 1000,
    lambda: Some(100),
};

#[test]
fn lengths_parse_exactly() {
    assert_eq!(parse_length("0.21 um", U), Ok(210));
    assert_eq!(parse_length("0.21um", U), Ok(210));
    assert_eq!(parse_length("0.21 µm", U), Ok(210));
    assert_eq!(parse_length("210 nm", U), Ok(210));
    assert_eq!(parse_length("2 lambda", U), Ok(200));
    assert_eq!(parse_length("1.5λ", U), Ok(150));
    assert_eq!(parse_length("3 um", U), Ok(3000));
    // 0.1 + 0.2 style floating-point surprises cannot happen:
    assert_eq!(parse_length("0.3 um", U), Ok(300));
}

#[test]
fn bad_lengths_are_explained() {
    let off_grid = parse_length("0.0005 um", U).unwrap_err();
    assert!(off_grid.contains("whole number"), "{off_grid}");
    assert!(parse_length("2", U).unwrap_err().contains("needs a unit"));
    assert!(
        parse_length("2 mm", U)
            .unwrap_err()
            .contains("unknown length unit")
    );
    assert!(
        parse_length("um", U)
            .unwrap_err()
            .contains("start with a number")
    );
    assert!(parse_length("1.2.3 um", U).is_err());
    let no_lambda = Units { lambda: None, ..U };
    assert!(
        parse_length("2 lambda", no_lambda)
            .unwrap_err()
            .contains("does not define")
    );
}

#[test]
fn areas_parse_exactly() {
    assert_eq!(parse_area("16 lambda2", U), Ok(160_000));
    assert_eq!(parse_area("0.5 um^2", U), Ok(500_000));
    assert_eq!(parse_area("100 nm²", U), Ok(100));
    assert!(parse_area("1 um", U).unwrap_err().contains("area unit"));
}

#[test]
fn bundled_iclp_edu_loads_cleanly() {
    let tech = bundled("iclp-edu").expect("bundled");
    assert_eq!(tech.name, "iclp-edu");
    assert_eq!(tech.lambda, Some(100));
    assert!(
        tech.warnings.is_empty(),
        "bundled techs must explain everything: {:?}",
        tech.warnings
    );
    assert_eq!(tech.layers.len(), 9);
    assert!(tech.rules.len() >= 25);

    let poly = tech.layer("poly").unwrap();
    assert_eq!(
        tech.rule("poly.width").unwrap().check,
        RuleCheck::Width {
            layer: poly,
            min: 200,
            along: None,
        }
    );
    assert_eq!(
        tech.rule("contact.size").unwrap().check,
        RuleCheck::ExactSize {
            layer: tech.layer("contact").unwrap(),
            size: 200
        }
    );
    assert_eq!(
        tech.rule("metal1.area").unwrap().check,
        RuleCheck::Area {
            layer: tech.layer("metal1").unwrap(),
            min: 160_000
        }
    );
    assert!(tech.rules_for(poly).count() >= 5);
    assert_eq!(tech.to_microns(150), 0.15);
    assert!(BUNDLED.iter().all(|n| bundled(n).is_some()));
    assert!(bundled("nonexistent").is_none());
}

#[test]
fn every_bundled_rule_and_layer_is_explained() {
    for name in BUNDLED {
        let tech = bundled(name).unwrap();
        for r in &tech.rules {
            assert!(
                !r.summary.is_empty() && !r.why.is_empty() && !r.fix.is_empty(),
                "{}",
                r.id
            );
        }
        for l in &tech.layers {
            assert!(!l.description.is_empty(), "{}", l.name);
        }
    }
}

const HEADER: &str = r##"
[technology]
name = "test"
dbu_per_micron = 1000
lambda = "0.1 um"

[[layer]]
name = "a"
gds = { layer = 1, datatype = 0 }
description = "layer a"
style = { color = "#112233" }
"##;

fn load(extra: &str) -> Result<Technology, TechError> {
    Technology::from_toml(&format!("{HEADER}{extra}"))
}

fn problems(extra: &str) -> Vec<String> {
    match load(extra) {
        Err(TechError::Invalid(ps)) => ps.into_iter().map(|p| p.to_string()).collect(),
        other => panic!("expected problems, got {other:?}"),
    }
}

#[test]
fn minimal_tech_loads_with_defaults() {
    let t = load("").unwrap();
    assert_eq!(t.layers[0].style.pattern, FillPattern::Solid);
    assert_eq!(t.layers[0].style.alpha, 0.5);
    assert_eq!(
        t.layers[0].style.color,
        Color {
            r: 0x11,
            g: 0x22,
            b: 0x33
        }
    );
}

#[test]
fn missing_explanations_are_warnings_not_errors() {
    let t = load(
        r#"
[[rule]]
id = "a.width"
kind = "width"
layer = "a"
min = "2 lambda"
"#,
    )
    .unwrap();
    assert_eq!(t.rules.len(), 1);
    assert_eq!(t.rules[0].severity, Severity::Error);
    assert_eq!(
        t.warnings.len(),
        3,
        "summary, why and fix missing: {:?}",
        t.warnings
    );
}

#[test]
fn all_problems_are_reported_together() {
    let ps = problems(
        r##"
[[layer]]
name = "a"
gds = { layer = 1, datatype = 0 }
style = { color = "red", alpha = 2.0 }

[[rule]]
id = "r1"
kind = "width"
layer = "missing"
min = "2 lambda"

[[rule]]
id = "r1"
kind = "spacing"
layer = "a"
min = "0.0001 um"

[[rule]]
id = "r3"
kind = "wobble"

[[rule]]
id = "r4"
kind = "enclosure"
inner = "a"
min = "1 lambda"
"##,
    );
    let all = ps.join("\n");
    for expected in [
        "used more than once",           // duplicate layer name
        "already used by another layer", // duplicate GDS number
        "should look like",              // bad colour
        "between 0 and 1",               // bad alpha
        "unknown layer \"missing\"",
        "rule id is used more than once",
        "whole number", // off-grid length
        "unknown rule kind \"wobble\"",
        "needs `outer`",
    ] {
        assert!(all.contains(expected), "missing {expected:?} in:\n{all}");
    }
}

#[test]
fn syntax_errors_and_unknown_fields_are_reported() {
    assert!(matches!(
        Technology::from_toml("not toml ["),
        Err(TechError::Syntax(_))
    ));
    let typo = format!(
        "{HEADER}\n[[rule]]\nid = \"x\"\nkind = \"width\"\nlayr = \"a\"\nmin = \"2 lambda\"\n"
    );
    match Technology::from_toml(&typo) {
        Err(TechError::Syntax(msg)) => assert!(msg.contains("layr"), "{msg}"),
        other => panic!("expected syntax error, got {other:?}"),
    }
}

#[test]
fn lambda_rules_need_lambda() {
    let src = HEADER.replace("lambda = \"0.1 um\"\n", "");
    let src = format!(
        "{src}\n[[rule]]\nid = \"w\"\nkind = \"width\"\nlayer = \"a\"\nmin = \"2 lambda\"\n"
    );
    match Technology::from_toml(&src) {
        Err(TechError::Invalid(ps)) => assert!(ps[0].message.contains("does not define")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn error_message_lists_every_problem() {
    let err = load("[[rule]]\nid = \"x\"\nkind = \"nope\"\n").unwrap_err();
    let text = err.to_string();
    assert!(
        text.starts_with("the technology file has 1 problem(s):"),
        "{text}"
    );
    assert!(text.contains("rule \"x\": unknown rule kind"), "{text}");
}

#[test]
fn landing_rules_and_overlap_only_enclosures_load() {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let l = |n| tech.layer(n).unwrap();
    assert_eq!(
        tech.rule("contact.landing").unwrap().check,
        RuleCheck::Landing {
            layer: l("contact"),
            on: vec![l("ndiff"), l("pdiff"), l("tap"), l("poly")]
        }
    );
    let only_overlapping = |id: &str| match tech.rule(id).unwrap().check {
        RuleCheck::Enclosure {
            where_overlapping, ..
        } => where_overlapping,
        _ => panic!("{id} is not an enclosure rule"),
    };
    assert!(only_overlapping("contact.enclosure.poly"));
    assert!(!only_overlapping("contact.enclosure.metal1"));
}

#[test]
fn landing_rule_mistakes_are_explained() {
    let base = "[technology]\nname = \"t\"\ndbu_per_micron = 1000\n\
        [[layer]]\nname = \"a\"\ngds = { layer = 1, datatype = 0 }\nstyle = { color = \"#000000\" }\n";
    for (rule, message) in [
        ("kind = \"landing\"\nlayer = \"a\"", "needs `on`"),
        (
            "kind = \"landing\"\nlayer = \"a\"\non = [\"zinc\"]",
            "unknown layer \"zinc\"",
        ),
        (
            "kind = \"width\"\nlayer = \"a\"\nmin = \"1 um\"\nwhere_overlapping = true",
            "only applies to enclosure",
        ),
    ] {
        let src = format!("{base}[[rule]]\nid = \"r\"\n{rule}\n");
        let e = Technology::from_toml(&src).unwrap_err().to_string();
        assert!(e.contains(message), "{e}");
    }
}

#[test]
fn cif_names_are_short_and_unique() {
    let layer = |name: &str, n: u16, cif: &str| {
        format!(
            "[[layer]]\nname = \"{name}\"\ngds = {{ layer = {n}, datatype = 0 }}\ncif = \"{cif}\"\n\
             style = {{ color = \"#000000\" }}\n"
        )
    };
    let bad = [
        layer("a", 1, "M1"),
        layer("b", 2, "M1"),
        layer("c", 3, "metal"),
        layer("d", 4, "TOOLONG"),
        layer("e", 5, ""),
    ];
    let all = problems(&bad.concat()).join("\n");
    assert!(all.contains("CIF name \"M1\" is already used"), "{all}");
    assert_eq!(
        all.matches("should be a capital letter").count(),
        3,
        "{all}"
    );
    for l in &iclp_tech::bundled("iclp-edu").unwrap().layers {
        assert!(l.cif.is_some(), "{} has no CIF name", l.name);
    }
}

#[test]
fn connections_name_a_hole_and_the_wires_it_joins() {
    let t = iclp_tech::bundled("iclp-edu").unwrap();
    let name = |l: &iclp_tech::LayerIndex| t.layers[l.0].name.as_str();
    let joins: Vec<(&str, Vec<&str>)> = t
        .connections
        .iter()
        .map(|c| (name(&c.via), c.between.iter().map(name).collect()))
        .collect();
    assert_eq!(
        joins,
        [
            ("contact", vec!["ndiff", "pdiff", "tap", "poly", "metal1"]),
            ("via1", vec!["metal1", "metal2"]),
        ]
    );
    assert_eq!(
        t.layer("ndiff").and_then(|l| t.layers[l.0].cut_by),
        t.layer("poly")
    );

    let src = iclp_tech::bundled_source("iclp-edu").unwrap();
    for (from, to, says) in [
        ("via = \"via1\"\n", "via = \"via9\"\n", "no drawn layer"),
        ("via = \"via1\"\n", "via = \"contact\"\n", "already has"),
        ("[\"metal1\", \"metal2\"]", "[\"metal1\"]", "at least two"),
        (
            "[\"metal1\", \"metal2\"]",
            "[\"metal1\", \"nwell\"]",
            "isn't a wire",
        ),
        (
            "[\"metal1\", \"metal2\"]",
            "[\"metal1\", \"tin\"]",
            "no drawn layer",
        ),
        ("cut_by = \"poly\"", "cut_by = \"tin\"", "no drawn layer"),
        ("name = \"pmos\"", "name = \"nmos\"", "already a device"),
        ("name = \"pmos\"", "name = \"p mos\"", "letters, digits"),
        ("gate = \"poly\"", "gate = \"metal1\"", "needs `cut_by"),
        (
            "diffusion = \"pdiff\"",
            "diffusion = \"tin\"",
            "no drawn layer",
        ),
        ("body = \"VDD\"", "body = \"\"", "must name a supply"),
        ("well = \"nwell\"", "well = \"tin\"", "no drawn layer"),
        (
            "tap = \"tap\"\nwell",
            "tap = \"nwell\"\nwell",
            "`tap` must be a wire",
        ),
    ] {
        assert!(src.contains(from), "{from}");
        let e = iclp_tech::Technology::from_toml(&src.replace(from, to)).unwrap_err();
        assert!(e.to_string().contains(says), "{to}: {e}");
    }
}

#[test]
fn layers_say_where_they_are_from_the_side() {
    let tech = bundled("iclp-edu").unwrap();
    let stack = |name: &str| tech.layers[tech.layer(name).unwrap().0].stack;
    assert_eq!(stack("nwell"), Some(Stack::Implant { depth: 800 }));
    assert_eq!(
        stack("poly"),
        Some(Stack::Deposit {
            z: 20,
            thickness: 200
        })
    );
    assert_eq!(stack("contact"), None, "it fills the gap");
    assert_eq!(tech.trench, 300);
    // Nothing overlaps on the way up.
    let mut top = 0;
    for layer in &tech.layers {
        if let Some(Stack::Deposit { z, thickness }) = layer.stack {
            assert!(z > top, "{} starts inside the layer below", layer.name);
            top = z + thickness;
        }
    }
    for (stack, part) in [
        (
            r#"{ kind = "implant", depth = "0 um" }"#,
            "depth is too small",
        ),
        (
            r#"{ kind = "deposit", z = "1 um" }"#,
            "missing field `thickness`",
        ),
        (
            r#"{ kind = "deposit", z = "-1 um", thickness = "1 um" }"#,
            "z",
        ),
        (r#"{ kind = "implant", depth = "3" }"#, "depth"),
        (r#"{ kind = "sprayed" }"#, "sprayed"),
    ] {
        let error = load(&format!("stack = {stack}\n")).unwrap_err().to_string();
        assert!(error.contains(part), "{stack}: {error}");
    }
}

#[test]
fn bundled_sky130_explains_everything() {
    let tech = bundled("sky130").expect("bundled");
    assert_eq!(tech.warnings, []);
    assert_eq!((tech.lambda, tech.grid), (None, Some(5)));
    // Numbers that every file for this process has to agree on.
    for (name, layer, datatype) in [
        ("nwell", 64, 20),
        ("diff", 65, 20),
        ("poly", 66, 20),
        ("licon1", 66, 44),
        ("li1", 67, 20),
        ("met1", 68, 20),
        ("met5", 72, 20),
    ] {
        let found = &tech.layers[tech.layer(name).unwrap().0];
        assert_eq!(found.gds, GdsLayer { layer, datatype }, "{name}");
    }
    // Every limit can be drawn on the grid.
    for r in &tech.rules {
        assert!(!r.references.is_empty(), "{}", r.id);
        if let RuleCheck::Width { min, .. }
        | RuleCheck::Spacing { min, .. }
        | RuleCheck::Enclosure { min, .. }
        | RuleCheck::Extension { min, .. } = r.check
        {
            assert_eq!(min % 5, 0, "{}", r.id);
        }
    }
    let grid = |layer: &str| tech.rule(&format!("grid.{layer}")).map(|r| r.check.kind());
    assert_eq!((grid("poly"), grid("met5")), (Some("grid"), Some("grid")));
    let nmos = &tech.devices[0];
    assert!(nmos.is_body("vgnd") && nmos.is_body("GND") && !nmos.is_body("VPWR"));
}

#[test]
fn options_in_the_wrong_place_are_explained() {
    let head = r##"
        [technology]
        name = "t"
        dbu_per_micron = 1000
        [[layer]]
        name = "m"
        gds = { layer = 1, datatype = 0 }
        label = { layer = 1, datatype = 5 }
        style = { color = "#000000" }
        [[layer]]
        name = "v"
        gds = { layer = 2, datatype = 0 }
        style = { color = "#000000" }
        "##;
    for (rule, says) in [
        (
            "kind = 'area'\nlayer = 'm'\nmin = '1 um2'\ntwo_sides = true",
            "only apply to enclosure",
        ),
        (
            "kind = 'area'\nlayer = 'm'\nmin = '1 um2'\nalong = 'v'",
            "only applies to width",
        ),
        (
            "kind = 'width'\nlayer = 'm'\nmin = '1 um'\nmay_cross = true",
            "only apply to spacing",
        ),
        (
            "kind = 'spacing'\nlayer = 'm'\nmin = '1 um'\nmay_cross = true",
            "need `other`",
        ),
        (
            "kind = 'spacing'\nlayer = 'm'\nother = 'v'\nmin = '1 um'\nwider_than = '3 um'",
            "can't be used with `other`",
        ),
        (
            "kind = 'spacing'\nlayer = 'm'\nother = 'v'\nmin = '1 um'\ntouching = 'v'",
            "can't be used with `other`",
        ),
        (
            "kind = 'enclosure'\ninner = 'v'\nouter = 'm'\nmin = '1 um'\nor_all_round = '1 um'",
            "needs `two_sides`",
        ),
        (
            "kind = 'width'\nlayer = 'm'\nmin = '1 um'\nnot_in_one = true",
            "only apply to spacing rules",
        ),
        (
            "kind = 'width'\nlayer = 'm'\nmin = '1 um'\nchecked = false\n\
             examples = [{ keeps = true, shapes = [['m', 0, 0, 1, 1]] }]",
            "can't have examples",
        ),
        ("kind = 'grid'\non = ['m']", "needs `grid` in [technology]"),
        ("kind = 'grid'\nlayer = 'm'", "needs `on`"),
        ("kind = 'enclosed_area'\nlayer = 'm'", "needs `min`"),
        ("kind = 'rectangle'", "needs `layer`"),
    ] {
        let error = Technology::from_toml(&format!("{head}[[rule]]\nid = 'r'\n{rule}\n"));
        let error = error.unwrap_err().to_string();
        assert!(error.contains(says), "{rule}: {error}");
    }
    let taken = head.replace("layer = 2, datatype = 0", "layer = 1, datatype = 5");
    let error = Technology::from_toml(&taken).unwrap_err().to_string();
    assert!(error.contains("already used"), "{error}");
}
