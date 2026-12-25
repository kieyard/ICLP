// SPDX-License-Identifier: GPL-2.0-or-later
//! Trying a rule out on the small layouts that come with it.

use crate::{DrcError, Violation, check};
use iclp_db::{Document, Library, Shape};
use iclp_tech::{Example, Technology};

/// What a rule finds in a small layout, whatever the other rules say. `rule` is
/// an index into the rules of the technology, as in every [`Violation`].
pub fn try_rule(
    tech: &Technology,
    rule: usize,
    example: &Example,
) -> Result<Vec<Violation>, DrcError> {
    let mut doc = Document::new(Library::new("example", tech.dbu_per_micron));
    let mut edit = doc.edit("draw");
    let cell = edit.create_cell("example").expect("it is the only cell");
    for (layer, rect) in &example.shapes {
        let layer = edit.layer(tech.layer_name(*layer));
        // A shape with no area can't keep or break a rule.
        let _ = edit.add_shape(cell, layer, Shape::Rect(*rect));
    }
    edit.commit();
    let alone = Technology {
        rules: vec![tech.rules[rule].clone()],
        ..tech.clone()
    };
    let mut found = check(doc.library(), cell, &alone)?.violations;
    for v in &mut found {
        v.rule = rule;
    }
    Ok(found)
}

/// The examples of all rules that don't turn out as they should: the rule and
/// the example, by number.
pub fn wrong_examples(tech: &Technology) -> Result<Vec<(usize, usize)>, DrcError> {
    let mut wrong = Vec::new();
    for (r, rule) in tech.rules.iter().enumerate() {
        for (e, example) in rule.examples.iter().enumerate() {
            if try_rule(tech, r, example)?.is_empty() != example.keeps {
                wrong.push((r, e));
            }
        }
    }
    Ok(wrong)
}
