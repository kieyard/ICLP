// SPDX-License-Identifier: GPL-2.0-or-later
//! Trying rules out on their own examples.

use iclp_drc::{try_rule, wrong_examples};
use iclp_tech::Technology;

#[test]
fn a_rule_is_tried_alone_on_its_examples() {
    let src = r#"
[technology]
name = "mine"
extends = "iclp-edu"
[[rule]]
id = "far"
kind = "spacing"
layer = "gate"
other = "contact"
min = "3 lambda"
examples = [
    { keeps = true, shapes = [["poly", 0, 0, 2, 10], ["ndiff", -5, 2, 8, 6], ["contact", 5, 3, 7, 5]] },
    { keeps = false, shapes = [["poly", 0, 0, 2, 10], ["ndiff", -5, 2, 8, 6], ["contact", 4, 3, 6, 5]] },
    { keeps = false, shapes = [["contact", 4, 3, 6, 5]] },
]
"#;
    let tech = Technology::from_toml(src).unwrap();
    let far = tech.rules.iter().position(|r| r.id == "far").unwrap();
    let examples = &tech.rules[far].examples;
    // Other rules are broken in all of them: nothing here is covered by metal.
    assert!(try_rule(&tech, far, &examples[0]).unwrap().is_empty());
    assert_eq!(try_rule(&tech, far, &examples[1]).unwrap()[0].rule, far);
    assert_eq!(wrong_examples(&tech).unwrap(), [(far, 2)]);
}
