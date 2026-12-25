// SPDX-License-Identifier: GPL-2.0-or-later
//! Derived layers, and technologies that extend others.
#![allow(missing_docs)]

use iclp_geom::{Rect, Region};
use iclp_tech::{RuleCheck, TechError, Technology};

const HEAD: &str = "[technology]\nname = \"t\"\ndbu_per_micron = 1000\n";

fn layers() -> String {
    ["a", "b", "c"]
        .iter()
        .enumerate()
        .map(|(i, n)| {
            format!(
                "[[layer]]\nname = \"{n}\"\ngds = {{ layer = {i}, datatype = 0 }}\n\
                 style = {{ color = \"#000000\" }}\n"
            )
        })
        .collect()
}

fn derived(name: &str, formula: &str) -> String {
    format!(
        "[[derived]]\nname = \"{name}\"\nformula = \"{formula}\"\nstyle = {{ color = \"#000000\" }}\n"
    )
}

/// Three squares in a row, each overlapping the next by half.
fn area(tech: &Technology, name: &str) -> i128 {
    let drawn = |n: &str| {
        let x = match n {
            "a" => 0,
            "b" => 5,
            _ => 10,
        };
        Some(Region::from_rect(Rect::new(x, 0, x + 10, 10)))
    };
    let l = tech.any_layer(name).unwrap();
    tech.region(l, &drawn).unwrap().area()
}

fn problems(src: &str) -> String {
    match Technology::from_toml(src) {
        Err(TechError::Invalid(p)) => {
            let all: Vec<_> = p.iter().map(ToString::to_string).collect();
            all.join("\n")
        }
        other => panic!("expected problems, got {other:?}"),
    }
}

#[test]
fn formulas_combine_layers() {
    for (formula, want) in [
        ("a", 100),
        ("a and b", 50),
        ("a or b or c", 200),
        ("a not b", 50),
        ("a not b not c", 50),
        ("b not (a or c)", 0),
        ("(a or c) not b", 100),
        ("a AND(b)", 50),
        ("both or c", 125 + 25 - 50 + 50),
    ] {
        let src =
            HEAD.to_owned() + &layers() + &derived("both", "a and b") + &derived("x", formula);
        let tech = Technology::from_toml(&src).unwrap_or_else(|e| panic!("{formula}: {e}"));
        assert_eq!(area(&tech, "x"), want, "{formula}");
    }
}

#[test]
fn a_layer_that_cannot_be_measured_spoils_only_what_uses_it() {
    let src = HEAD.to_owned() + &layers() + &derived("x", "a and b") + &derived("y", "b or c");
    let tech = Technology::from_toml(&src).unwrap();
    let drawn = |n: &str| (n != "a").then(Region::new);
    assert!(tech.region(tech.any_layer("x").unwrap(), &drawn).is_none());
    assert!(tech.region(tech.any_layer("y").unwrap(), &drawn).is_some());
}

#[test]
fn wrong_formulas_are_explained() {
    for (formula, part) in [
        ("", "missing at the end"),
        ("a and", "missing at the end"),
        ("and a", "missing before `and`"),
        ("not a", "needs a layer on each side"),
        ("a b", "expected `and`"),
        ("a and b or c", "add brackets"),
        ("(a and b", "closing bracket is missing"),
        ("a and b)", "too many"),
        ("()", "before a closing bracket"),
        ("a and metal9", "\"metal9\" is not a layer"),
        ("x or a", "\"x\" is not a layer"),
        (&"(".repeat(5000), "too deep"),
    ] {
        let p = problems(&(HEAD.to_owned() + &layers() + &derived("x", formula)));
        assert!(p.contains(part), "{formula:.20}: {p}");
    }
    for name in ["a", "and", "x(1)", ""] {
        let p = problems(&(HEAD.to_owned() + &layers() + &derived(name, "a and b")));
        assert!(p.contains("name"), "{name}: {p}");
    }
}

#[test]
fn rules_can_use_derived_layers_but_nobody_can_draw_on_them() {
    let edu = iclp_tech::bundled("iclp-edu").unwrap();
    assert!(edu.layer("gate").is_none());
    let gate = edu.any_layer("gate").unwrap();
    assert_eq!(edu.layer_name(gate), "gate");
    assert_eq!(edu.layer_name(edu.layer("poly").unwrap()), "poly");
}

// --------------------------------------------------------------- extends --

fn extending(rest: &str) -> String {
    format!("[technology]\nname = \"mine\"\nextends = \"iclp-edu\"\n{rest}")
}

#[test]
fn everything_is_inherited() {
    let edu = iclp_tech::bundled("iclp-edu").unwrap();
    let mine = Technology::from_toml(&extending("")).unwrap();
    assert_eq!(mine.name, "mine");
    assert_eq!(mine.extends.as_deref(), Some("iclp-edu"));
    assert_eq!(mine.description, "", "the description isn't inherited");
    assert_eq!(mine.layers, edu.layers);
    assert_eq!(mine.derived, edu.derived);
    assert_eq!(mine.rules, edu.rules);
    assert_eq!(mine.lambda, edu.lambda);
}

#[test]
fn electrical_numbers_can_be_changed_and_are_checked() {
    let mine = Technology::from_toml(&extending(
        "supply = 3.3\n[[layer]]\nname = \"poly\"\ncapacitance = { area = 0.2, edge = 0.1 }",
    ))
    .unwrap();
    assert_eq!(mine.supply, Some(3.3));
    let poly = mine.layers.iter().find(|l| l.name == "poly").unwrap();
    assert_eq!(poly.capacitance.unwrap().area, 0.2);
    let device = "[[device]]\nname = \"nmos\"\n[device.model]\n";
    for (rest, part) in [
        ("supply = 0", "`supply`"),
        ("supply = inf", "`supply`"),
        (
            "[[layer]]\nname = \"poly\"\ncapacitance = { area = -1, edge = 0 }",
            "less than 0",
        ),
        (&format!("{device}vto = nan"), "must be a number"),
        (&format!("{device}\"a\\n.b\" = 1"), "letters and digits"),
    ] {
        let p = problems(&extending(rest));
        assert!(p.contains(part), "{rest}: {p}");
    }
}

#[test]
fn a_new_lambda_rescales_every_rule() {
    let mine = Technology::from_toml(&extending("lambda = \"0.2 um\"")).unwrap();
    let edu = iclp_tech::bundled("iclp-edu").unwrap();
    for (a, b) in mine.rules.iter().zip(&edu.rules) {
        match (&a.check, &b.check) {
            (RuleCheck::Width { min: a, .. }, RuleCheck::Width { min: b, .. })
            | (RuleCheck::Spacing { min: a, .. }, RuleCheck::Spacing { min: b, .. }) => {
                assert_eq!(*a, 2 * b);
            }
            (RuleCheck::Area { min: a, .. }, RuleCheck::Area { min: b, .. }) => {
                assert_eq!(*a, 4 * b);
            }
            _ => {}
        }
    }
}

#[test]
fn rules_and_layers_can_be_changed_added_and_removed() {
    let src = extending(
        r##"
remove_rules = ["metal1.area"]

[[layer]]
name = "poly"
style = { color = "#112233" }

[[layer]]
name = "metal3"
gds = { layer = 9, datatype = 0 }
style = { color = "#445566" }

[[rule]]
id = "poly.width"
min = "3 lambda"

[[rule]]
id = "metal3.width"
kind = "width"
layer = "metal3"
min = "4 lambda"
"##,
    );
    let mine = Technology::from_toml(&src).unwrap();
    let edu = iclp_tech::bundled("iclp-edu").unwrap();
    assert!(mine.rule("metal1.area").is_none());
    assert_eq!(mine.rules.len(), edu.rules.len());

    let (new, old) = (
        mine.rule("poly.width").unwrap(),
        edu.rule("poly.width").unwrap(),
    );
    assert!(matches!(new.check, RuleCheck::Width { min: 300, .. }));
    assert_eq!(new.why, old.why, "what isn't mentioned is kept");
    let warnings: Vec<_> = mine.warnings.iter().map(ToString::to_string).collect();
    let stale = |w: &&String| w.contains("poly.width") && w.contains("summary");
    assert_eq!(warnings.iter().filter(stale).count(), 1, "{warnings:?}");

    let poly = &mine.layers[mine.layer("poly").unwrap().0];
    let before = &edu.layers[edu.layer("poly").unwrap().0];
    assert_eq!(poly.style.color.r, 0x11);
    assert_eq!(poly.style.alpha, before.style.alpha);
    assert_eq!(poly.gds, before.gds);
    assert!(mine.layer("metal3").is_some());
    assert!(mine.any_layer("gate").is_some());
}

#[test]
fn a_chain_of_files_works_and_a_loop_does_not() {
    let source = |name: &str| match name {
        "middle" => Some(extending(
            "[[rule]]\nid = \"poly.width\"\nmin = \"5 lambda\"\n",
        )),
        "loop" => Some("[technology]\nname = \"loop\"\nextends = \"loop\"\n".into()),
        other => iclp_tech::bundled_source(other).map(str::to_owned),
    };
    let load = |parent: &str| {
        let src = format!("[technology]\nname = \"top\"\nextends = \"{parent}\"\n");
        Technology::from_toml_with(&src, &source)
    };
    let top = load("middle").unwrap();
    assert!(matches!(
        top.rule("poly.width").unwrap().check,
        RuleCheck::Width { min: 500, .. }
    ));
    assert!(top.warnings.is_empty(), "the middle file's business");
    assert!(
        load("loop")
            .unwrap_err()
            .to_string()
            .contains("extending itself")
    );
    assert!(
        load("nowhere")
            .unwrap_err()
            .to_string()
            .contains("can't find")
    );
}

#[test]
fn mistakes_in_an_extending_file_are_explained() {
    for (rest, part) in [
        ("remove_rules = [\"nope\"]", "no rule called"),
        ("wobble = 3", "wobble"),
        (
            "[[rule]]\nid = \"poly.width\"\nmni = \"3 lambda\"",
            "rule \"poly.width\": unknown field",
        ),
        (
            "[[rule]]\nid = \"new\"\nmin = \"3 lambda\"",
            "missing field `kind`",
        ),
        (
            "[[rule]]\nid = \"poly.width\"\n[[rule]]\nid = \"poly.width\"",
            "more than once in this file",
        ),
        ("[rule]\nid = \"poly.width\"", "two brackets"),
        ("[[wire]]\nname = \"x\"", "no such section"),
        (
            "[[rule]]\nid = \"poly.width\"\nkind = \"area\"",
            "needs `layer`",
        ),
    ] {
        let p = problems(&extending(rest));
        assert!(p.contains(part), "{rest}: {p}");
    }
    let p = problems("[technology]\nextends = \"iclp-edu\"");
    assert!(p.contains("`name` is missing"), "{p}");
    let p = problems(&(HEAD.to_owned() + "remove_rules = [\"x\"]\n" + &layers()));
    assert!(p.contains("extends"), "{p}");
    assert!(matches!(
        Technology::from_toml(&extending("[[rule]\n")),
        Err(TechError::Syntax(_))
    ));
}

#[test]
fn a_layer_can_move_from_the_silicon_to_the_top() {
    let stack = |text: &str| {
        let tech = Technology::from_toml(&extending(&format!(
            "[[layer]]\nname = \"tap\"\nstack = {text}\n"
        )))
        .unwrap();
        tech.layers[tech.layer("tap").unwrap().0].stack
    };
    assert_eq!(
        stack(r#"{ kind = "deposit", z = "3 um", thickness = "1 um" }"#),
        Some(iclp_tech::Stack::Deposit {
            z: 3000,
            thickness: 1000
        })
    );
    assert_eq!(
        stack(r#"{ depth = "0.4 um" }"#),
        Some(iclp_tech::Stack::Implant { depth: 400 })
    );
}

#[test]
fn layers_that_hold_all_of_a_derived_one_are_known() {
    let tech = iclp_tech::bundled("sky130").unwrap();
    let inside = |name: &str| -> Vec<&str> {
        let mut layers = (0..tech.layers.len() + tech.derived.len()).map(iclp_tech::LayerIndex);
        let layer = layers.find(|l| tech.layer_name(*l) == name).unwrap();
        let all = tech.inside_all(layer);
        all.into_iter().map(|l| tech.layer_name(l)).collect()
    };
    assert_eq!(inside("poly"), ["poly"]);
    assert_eq!(inside("pfet_hvt_area"), ["psdm", "nwell", "hvtp"]);
    assert_eq!(inside("pfet_area"), ["psdm", "nwell"]);
    // It is on one of the two, but needn't be on either.
    assert_eq!(inside("active"), [""; 0]);
    assert_eq!(inside("licon_active"), ["licon1"]);
}
