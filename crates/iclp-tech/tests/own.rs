// SPDX-License-Identifier: GPL-2.0-or-later
//! Technologies that people make themselves.

use iclp_tech::own::{ExampleText, LayerText, OwnTech, RULE_KINDS, RuleText, rule_texts};
use iclp_tech::{RuleCheck, Technology, bundled_source};

fn source(name: &str) -> Option<String> {
    bundled_source(name).map(str::to_owned)
}

fn load(own: &OwnTech) -> Technology {
    let text = own.text();
    Technology::from_toml(&text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

fn wide() -> RuleText {
    RuleText {
        id: "my.wide".into(),
        kind: "width".into(),
        layer: "metal2".into(),
        amount: "4 lambda".into(),
        summary: "Metal2 must be at least 4λ wide.".into(),
        why: "It carries a lot of \"current\".\nThin wires get hot.".into(),
        fix: "Make it wider.".into(),
        examples: vec![
            ExampleText {
                keeps: true,
                shapes: vec![("metal2".into(), [0.0, 0.0, 4.0, 10.5])],
            },
            ExampleText {
                keeps: false,
                shapes: vec![("metal2".into(), [0.0, -2.0, 3.0, 10.0])],
            },
        ],
        ..RuleText::default()
    }
}

fn find(own: &OwnTech, id: &str) -> RuleText {
    let all = rule_texts(&own.text(), &source).unwrap();
    all.into_iter().find(|r| r.id == id).unwrap()
}

#[test]
fn a_new_rule_is_written_and_read_back() {
    let mut own = OwnTech::new("mine", "iclp-edu");
    assert_eq!(own.base(), Some("iclp-edu"));
    let before = load(&own);
    assert_eq!(
        (before.name.as_str(), before.root.as_str()),
        ("mine", "iclp-edu")
    );
    own.set_rule(&wide(), None);
    let tech = load(&own);
    assert_eq!(tech.rules.len(), before.rules.len() + 1);
    let rule = tech.rule("my.wide").unwrap();
    let RuleCheck::Width { min: 400, .. } = rule.check else {
        panic!("{rule:?}");
    };
    assert_eq!(rule.examples[0].shapes[0].1.y1, 1050);
    assert!(rule.examples[0].keeps && !rule.examples[1].keeps);
    assert_eq!(find(&own, "my.wide"), wide());
    // Changing it doesn't make a second one, even under another name.
    let other = RuleText {
        id: "my.name".into(),
        amount: "5 lambda".into(),
        ..wide()
    };
    own.set_rule(&other, Some("my.wide"));
    assert_eq!(own.rule_ids(), ["my.name"]);
    assert_eq!(find(&own, "my.name"), other);
    own.remove_rule("my.name");
    assert_eq!(load(&own).rules, before.rules);
}

#[test]
fn every_kind_of_rule_can_be_written() {
    for (kind, _) in RULE_KINDS {
        let mut rule = RuleText {
            id: "r".into(),
            kind: kind.into(),
            layer: "contact".into(),
            ..RuleText::default()
        };
        if rule.has_other() {
            rule.other = "metal1".into();
        }
        if rule.has_amount() {
            rule.amount = if rule.is_area() {
                "9 lambda2"
            } else {
                "2 lambda"
            }
            .into();
        }
        if kind == "landing" {
            rule.on = vec!["poly".into(), "ndiff".into()];
        }
        rule.where_overlapping = kind == "enclosure";
        rule.summary = rule.plain_summary();
        assert!(rule.summary.ends_with('.') && !rule.summary.contains("lambda"));
        let mut own = OwnTech::new("mine", "iclp-edu");
        own.set_rule(&rule, None);
        assert_eq!(load(&own).rule("r").unwrap().check.kind(), kind);
        assert_eq!(find(&own, "r"), rule);
        // From one kind to another, nothing of the old one is left behind.
        let to = wide();
        own.set_rule(&to, Some("r"));
        assert_eq!(load(&own).rule("my.wide").unwrap().check.kind(), "width");
        assert_eq!(find(&own, "my.wide"), to);
    }
}

#[test]
fn a_changed_rule_only_says_what_is_different() {
    let mut own = OwnTech::new("mine", "iclp-edu");
    let old = find(&own, "metal2.width");
    let new = RuleText {
        amount: "5 lambda".into(),
        summary: "Wider.".into(),
        ..old.clone()
    };
    own.change_rule(&new, &old);
    let text = own.text();
    assert!(!text.contains("why") && !text.contains("kind"), "{text}");
    assert_eq!(find(&own, "metal2.width"), new);
    let RuleCheck::Width { min: 500, .. } = load(&own).rule("metal2.width").unwrap().check else {
        panic!();
    };
    // Changing it again works, and going back to the old one clears it.
    let newer = RuleText {
        fix: "Do.".into(),
        ..new.clone()
    };
    own.change_rule(&newer, &old);
    assert_eq!(find(&own, "metal2.width"), newer);
    own.change_rule(&old, &old);
    assert!(own.rule_ids().is_empty());
}

#[test]
fn settings_without_a_field_survive_a_change() {
    let mut own = OwnTech::new("mine", "sky130");
    let id = "li.c.enclosure";
    let all = rule_texts(&own.text(), &source).unwrap();
    let old = all
        .iter()
        .find(|r| {
            let tech = iclp_tech::bundled("sky130").unwrap();
            let rule = tech.rule(&r.id).unwrap();
            matches!(
                rule.check,
                RuleCheck::Enclosure {
                    two_sides: true,
                    ..
                }
            )
        })
        .unwrap_or_else(|| panic!("no such rule, not even {id}"));
    let new = RuleText {
        amount: "0.5 um".into(),
        ..old.clone()
    };
    own.change_rule(&new, old);
    let tech = load(&own);
    let RuleCheck::Enclosure {
        two_sides: true,
        min: 500,
        ..
    } = tech.rule(&old.id).unwrap().check
    else {
        panic!();
    };
}

#[test]
fn rules_can_be_left_out_and_taken_back() {
    let mut own = OwnTech::new("mine", "iclp-edu");
    own.leave_out("metal1.area", true);
    own.leave_out("metal2.width", true);
    assert_eq!(own.left_out(), ["metal1.area", "metal2.width"]);
    assert!(load(&own).rule("metal1.area").is_none());
    own.leave_out("metal1.area", false);
    own.leave_out("metal2.width", false);
    assert!(load(&own).rule("metal1.area").is_some());
    assert!(!own.text().contains("remove_rules"));
}

#[test]
fn layers_of_ones_own_can_be_used_in_rules() {
    let mut own = OwnTech::new("mine", "iclp-edu");
    let layer = LayerText {
        name: "ends".into(),
        formula: "ndiff not poly".into(),
        description: "Source and drain.".into(),
        color: "#00A0A0".into(),
    };
    own.set_layer(&layer, None);
    assert_eq!(own.layers(), std::slice::from_ref(&layer));
    own.set_rule(
        &RuleText {
            layer: "ends".into(),
            ..wide()
        },
        None,
    );
    assert!(load(&own).any_layer("ends").is_some());
    let renamed = LayerText {
        name: "sides".into(),
        color: "#A000A0".into(),
        ..layer
    };
    own.set_layer(&renamed, Some("ends"));
    assert_eq!(own.layers(), [renamed]);
    // The rule still means the old name, and that is reported.
    let e = Technology::from_toml(&own.text()).unwrap_err().to_string();
    assert!(e.contains("\"ends\""), "{e}");
    own.remove_layer("sides");
    assert!(own.layers().is_empty());
}

#[test]
fn notes_and_unknown_settings_in_a_file_stay() {
    let src = include_str!("../../../examples/my-tech.toml");
    let mut own = OwnTech::read(src).unwrap();
    assert_eq!(own.text(), src);
    let id = "contact.spacing.gate";
    let rule = RuleText {
        amount: "4 lambda".into(),
        ..find(&own, id)
    };
    own.set_rule(&rule, Some(id));
    let text = own.text();
    let old: Vec<&str> = src.lines().collect();
    let new: Vec<&str> = text.lines().collect();
    assert_eq!(old.len(), new.len(), "{text}");
    let changed: Vec<&str> = (0..old.len())
        .filter(|i| old[*i] != new[*i])
        .map(|i| new[i])
        .collect();
    assert_eq!(changed, ["min = \"4 lambda\""]);
}

#[test]
fn mistakes_in_examples_are_explained() {
    let bad = |shapes: Vec<(String, [f64; 4])>| {
        let mut own = OwnTech::new("mine", "iclp-edu");
        let examples = vec![ExampleText {
            keeps: true,
            shapes,
        }];
        own.set_rule(&RuleText { examples, ..wide() }, None);
        Technology::from_toml(&own.text()).unwrap_err().to_string()
    };
    assert!(bad(vec![]).contains("no shapes"));
    assert!(bad(vec![("gate".into(), [0.0, 0.0, 1.0, 1.0])]).contains("can be drawn on"));
    assert!(bad(vec![("poly".into(), [0.0, 0.0, 0.0, 1.0])]).contains("in that order"));
    assert!(bad(vec![("poly".into(), [0.0, 0.0, 0.001, 1.0])]).contains("whole number"));
    let e = OwnTech::read("rule = 3").unwrap_err().to_string();
    assert!(e.contains("[[rule]]"), "{e}");
}
