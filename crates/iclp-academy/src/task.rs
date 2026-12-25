// SPDX-License-Identifier: GPL-2.0-or-later
//! Steps in which the learner writes a design rule. It is tried out on small
//! layouts that they don't see beforehand.

use iclp_drc::try_rule;
use iclp_tech::own::{ExampleText, LayerText, OwnTech, RuleText};
use iclp_tech::{Example, Technology};

/// What a learner writes.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// The rule.
    pub rule: RuleText,
    /// The layer it needs, in a task that asks for one.
    pub layer: Option<LayerText>,
}

/// A small layout that a rule has to judge correctly.
#[derive(Debug, Clone, PartialEq)]
pub struct Trial {
    /// What it shows, for a learner whose rule gets it wrong.
    pub about: String,
    /// The layout, and whether it keeps the rule.
    pub example: ExampleText,
}

/// The rule to write.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleTask {
    /// What the form says at first.
    pub given: Written,
    /// A rule that passes.
    pub solution: Written,
    /// Whether to ask for the reason as well.
    pub why: bool,
    /// Whether to ask for a layout of each kind from the canvas.
    pub examples: bool,
    /// The hidden layouts.
    pub trials: Vec<Trial>,
}

/// How a rule did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tested {
    /// Whether it was right about each hidden layout.
    pub trials: Vec<bool>,
    /// Whether it was right about each of the learner's own examples.
    pub own: Vec<bool>,
}

impl Written {
    /// What still has to be filled in before it can be tried out.
    pub fn missing(&self) -> Option<&'static str> {
        let rule = &self.rule;
        let number = rule
            .amount
            .split_whitespace()
            .next()
            .and_then(|n| n.parse::<f64>().ok());
        if let Some(layer) = &self.layer
            && layer.formula.trim().is_empty()
        {
            return Some("Say where the new layer is first.");
        }
        if rule.kind.is_empty() {
            return Some("Choose what the rule checks first.");
        }
        if rule.layer.is_empty() {
            return Some("Choose a layer first.");
        }
        if rule.has_other() && rule.kind != "spacing" && rule.other.is_empty() {
            return Some("Choose the second layer first.");
        }
        if rule.kind == "landing" && rule.on.is_empty() {
            return Some("Choose at least one layer that it may lie on.");
        }
        if rule.has_amount() && number.is_none_or(|n| n <= 0.0) {
            return Some("Type a number bigger than 0 first.");
        }
        None
    }

    /// `tech` with this rule and layer added to it.
    pub fn technology(&self, tech: &Technology) -> Result<Technology, String> {
        if let Some(missing) = self.missing() {
            return Err(missing.into());
        }
        let mut own = OwnTech::new("my-rules", &tech.name);
        if let Some(layer) = &self.layer {
            own.set_layer(layer, None);
        }
        own.set_rule(&self.rule, None);
        Technology::from_toml(&own.text()).map_err(|e| e.to_string())
    }

    /// Whether the rule is right about each of these.
    pub fn judge<'a>(
        &self,
        all: impl Iterator<Item = &'a ExampleText>,
        tech: &Technology,
    ) -> Result<Vec<bool>, String> {
        let own = self.technology(tech)?;
        let rule = own.rules.iter().position(|r| r.id == self.rule.id.trim());
        let rule = rule.ok_or("the rule is missing")?;
        all.map(|e| {
            let found = try_rule(&own, rule, &example(e, &own)?).map_err(|e| e.to_string())?;
            Ok(found.is_empty() == e.keeps)
        })
        .collect()
    }

    /// Whether a reason has been given. Nobody can mark it but the learner.
    fn has_reason(&self) -> bool {
        self.rule.why.split_whitespace().count() >= 4
    }

    /// Whether there is a layout that keeps the rule and one that breaks it,
    /// and the rule is right about all of them.
    fn has_examples(&self, right: &[bool]) -> bool {
        let has = |keeps| self.rule.examples.iter().any(|e| e.keeps == keeps);
        has(true) && has(false) && right.iter().all(|r| *r)
    }
}

/// Turns the numbers of an example into places on the grid of `tech`.
fn example(e: &ExampleText, tech: &Technology) -> Result<Example, String> {
    let step = tech.example_step() as f64;
    let shapes = e.shapes.iter().map(|(name, edges)| {
        let layer = tech.layer(name);
        let layer = layer.ok_or_else(|| format!("unknown layer {name:?}"))?;
        let [x0, y0, x1, y1] = edges.map(|v| (v * step).round() as i64);
        Ok((layer, iclp_geom::Rect::new(x0, y0, x1, y1)))
    });
    Ok(Example {
        keeps: e.keeps,
        shapes: shapes.collect::<Result<_, String>>()?,
    })
}

impl RuleTask {
    /// Tries out what a learner wrote.
    pub fn test(&self, written: &Written, tech: &Technology) -> Result<Tested, String> {
        let trials = self.trials.iter().map(|t| &t.example);
        let all = written.judge(trials.chain(&written.rule.examples), tech)?;
        let (trials, own) = all.split_at(self.trials.len());
        Ok(Tested {
            trials: trials.to_vec(),
            own: own.to_vec(),
        })
    }

    /// What is asked for, in words, and whether `written` has it.
    pub fn goals(&self, written: Option<(&Written, &Tested)>) -> Vec<(String, bool)> {
        let mut goals = Vec::new();
        for (keeps, what) in [
            (true, "Leaves the good layouts alone"),
            (false, "Catches the mistakes"),
        ] {
            let mine = |i: &usize| self.trials[*i].example.keeps == keeps;
            let all: Vec<usize> = (0..self.trials.len()).filter(mine).collect();
            let right = written.map_or(0, |(_, t)| all.iter().filter(|i| t.trials[**i]).count());
            let text = format!("{what}: {right} of {}", all.len());
            goals.push((text, right == all.len()));
        }
        if self.examples {
            let met = written.is_some_and(|(w, t)| w.has_examples(&t.own));
            let text = "Has one layout of yours that is fine, and one that breaks it";
            goals.push((text.into(), met));
        }
        if self.why {
            let met = written.is_some_and(|(w, _)| w.has_reason());
            goals.push(("Says why it matters, in your own words".into(), met));
        }
        goals
    }
}
