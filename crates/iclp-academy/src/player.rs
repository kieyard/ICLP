// SPDX-License-Identifier: GPL-2.0-or-later
use crate::sim::Sim;
use crate::{Design, Layout, Lesson, StepKind};

/// Something the learner has to achieve, and whether they have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goal {
    /// What to do.
    pub text: String,
    /// Done.
    pub met: bool,
}

/// What a change to the design led to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    /// Nothing special.
    None,
    /// The planned mistake was made. The violation to explain is this index
    /// into the report.
    MistakeMade(usize),
}

/// Follows a learner through a lesson.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    lesson: Lesson,
    step: usize,
    /// In a mistake step: the rule has been broken and now needs fixing.
    broken: bool,
    /// In a quiz: the last answer given.
    answer: Option<usize>,
    goals: Vec<Goal>,
    done: bool,
    /// The simulation on show.
    sim: Option<Sim>,
    /// In a number step: the last answer checked was wrong.
    wrong: bool,
}

impl Player {
    /// Starts at a step, normally 0. A step past the end means the last one.
    pub fn new(lesson: Lesson, step: usize) -> Self {
        let step = step.min(lesson.steps.len() - 1);
        let mut p = Player {
            lesson,
            step,
            broken: false,
            answer: None,
            goals: Vec::new(),
            done: false,
            sim: None,
            wrong: false,
        };
        p.sim = p.last_experiment(step);
        p.enter(step);
        p
    }

    fn enter(&mut self, step: usize) {
        self.step = step;
        self.broken = false;
        self.answer = None;
        self.goals.clear();
        self.done = matches!(self.kind(), StepKind::Read);
        self.wrong = false;
        match self.kind() {
            StepKind::Experiment { sim, .. } => {
                self.sim = Some(sim.clone());
                self.mark_sim();
            }
            StepKind::Draw { .. } | StepKind::Mistake { .. } => self.sim = None,
            // Stays on show, to look at while reading or answering.
            StepKind::Read | StepKind::Quiz { .. } | StepKind::Number { .. } => {}
        }
    }

    /// The simulation a learner would still have on show at `step`.
    fn last_experiment(&self, step: usize) -> Option<Sim> {
        for s in self.lesson.steps[..step].iter().rev() {
            match &s.kind {
                StepKind::Experiment { solution, .. } => return Some(solution.clone()),
                StepKind::Draw { .. } | StepKind::Mistake { .. } => return None,
                _ => {}
            }
        }
        None
    }

    fn mark_sim(&mut self) {
        if let (StepKind::Experiment { aims, .. }, Some(sim)) =
            (&self.lesson.steps[self.step].kind, &self.sim)
        {
            self.goals = aims
                .iter()
                .map(|a| Goal {
                    text: a.text.clone(),
                    met: a.met(sim),
                })
                .collect();
            self.done = self.goals.iter().all(|g| g.met);
        }
    }

    fn kind(&self) -> &StepKind {
        &self.lesson.steps[self.step].kind
    }

    /// The lesson.
    pub fn lesson(&self) -> &Lesson {
        &self.lesson
    }

    /// The current step's number, from 0.
    pub fn step(&self) -> usize {
        self.step
    }

    /// True on the last step.
    pub fn is_last(&self) -> bool {
        self.step + 1 == self.lesson.steps.len()
    }

    /// True once the step is complete, so the learner can go on.
    pub fn done(&self) -> bool {
        self.done
    }

    /// True in a mistake step once the rule has been broken.
    pub fn mistake_made(&self) -> bool {
        self.broken
    }

    /// The last quiz answer.
    pub fn answer(&self) -> Option<usize> {
        self.answer
    }

    /// What is left to do and what is done, for drawing steps.
    pub fn goals(&self) -> &[Goal] {
        &self.goals
    }

    /// The simulation to show in place of the canvas, if there is one.
    pub fn sim(&self) -> Option<&Sim> {
        self.sim.as_ref()
    }

    /// The controls to offer, by their place in the simulation's list. In
    /// steps that aren't experiments, there are none.
    pub fn sim_controls(&self) -> &[usize] {
        match self.kind() {
            StepKind::Experiment { controls, .. } => controls,
            _ => &[],
        }
    }

    /// Changes a control of the simulation.
    pub fn set_control(&mut self, index: usize, value: f64) {
        if self.sim_controls().contains(&index)
            && let Some(sim) = &mut self.sim
        {
            sim.set(index, value);
            self.mark_sim();
        }
    }

    /// Sets the simulation to its model answer. Returns false if this step
    /// has none.
    pub fn solve_sim(&mut self) -> bool {
        let StepKind::Experiment { solution, .. } = self.kind() else {
            return false;
        };
        self.sim = Some(solution.clone());
        self.mark_sim();
        true
    }

    /// Checks a typed number. Returns `None` if it isn't one.
    pub fn enter_number(&mut self, text: &str) -> Option<bool> {
        let StepKind::Number {
            answer,
            tolerance,
            base,
            ..
        } = self.kind()
        else {
            return None;
        };
        let right = (parse_number(text, *base)? - answer).abs() <= tolerance + 1e-9;
        self.done = right;
        self.wrong = !right;
        Some(right)
    }

    /// True in a number step after a wrong answer.
    pub fn wrong(&self) -> bool {
        self.wrong
    }

    /// The outlines to show on the canvas.
    pub fn ghost(&self) -> &[(String, iclp_geom::Rect)] {
        match self.kind() {
            StepKind::Draw { ghost, .. } if !self.done => ghost,
            StepKind::Mistake { ghost, .. } if !self.broken => ghost,
            _ => &[],
        }
    }

    /// The hint for what the learner is doing now.
    pub fn hint(&self) -> Option<&str> {
        match self.kind() {
            StepKind::Draw { hint, .. }
            | StepKind::Experiment { hint, .. }
            | StepKind::Number { hint, .. } => Some(hint),
            StepKind::Mistake { hint, .. } if self.broken => Some(hint),
            _ => None,
        }
    }

    /// A model answer for what the learner is doing now, to show on request.
    pub fn solution(&self) -> Option<&Layout> {
        match self.kind() {
            StepKind::Draw { solution, .. } => Some(solution),
            StepKind::Mistake { fixed, .. } if self.broken => Some(fixed),
            StepKind::Mistake { broken, .. } => Some(broken),
            _ => None,
        }
    }

    /// Marks the design. Call it whenever the design has changed and been
    /// checked.
    pub fn update(&mut self, d: &Design) -> Update {
        let mut result = Update::None;
        let goal = |text: String, met| Goal { text, met };
        match &self.lesson.steps[self.step].kind {
            StepKind::Read
            | StepKind::Quiz { .. }
            | StepKind::Experiment { .. }
            | StepKind::Number { .. } => return result,
            StepKind::Draw { checks, ghost, .. } => {
                self.goals = checks
                    .iter()
                    .map(|c| goal(c.goal(d.tech), c.passes(d, ghost)))
                    .collect();
                self.done = self.goals.iter().all(|g| g.met);
            }
            StepKind::Mistake { rule, .. } => {
                let found = d.report.violations.iter().position(|v| v.rule == *rule);
                if !self.broken
                    && let Some(i) = found
                {
                    self.broken = true;
                    result = Update::MistakeMade(i);
                }
                // Deleting everything would also stop the rule being broken,
                // but that isn't a fix.
                let empty = d.lib.flat_shape_count(d.cell) == 0;
                let clean = d.report.violations.is_empty() && d.report.unchecked.is_empty();
                self.done = self.broken && clean && !empty;
                self.goals = vec![
                    goal(format!("Break {}", d.tech.rules[*rule].id), self.broken),
                    goal("Fix it, with no rules broken".into(), self.done),
                ];
            }
        }
        result
    }

    /// Answers a quiz. Returns true if that is right.
    pub fn choose(&mut self, choice: usize) -> bool {
        let StepKind::Quiz { choices } = self.kind() else {
            return false;
        };
        let Some(right) = choices.get(choice).map(|c| c.right) else {
            return false;
        };
        self.answer = Some(choice);
        self.done = right;
        right
    }

    /// Goes to the next step. Returns the layout to put on the canvas if the
    /// step comes with one. Does nothing unless the step is done.
    pub fn next_step(&mut self) -> Option<Layout> {
        if !self.done || self.is_last() {
            return None;
        }
        self.enter(self.step + 1);
        self.lesson.steps[self.step].start.clone()
    }

    /// Goes back a step, and returns what should be on the canvas there.
    pub fn previous_step(&mut self) -> Option<Layout> {
        let step = self.step.checked_sub(1)?;
        self.sim = self.last_experiment(step);
        self.enter(step);
        Some(self.lesson.layout_at(step))
    }
}

/// Reads a number as people write them: "0x2A", "0b101", "1010 0101" or
/// "1,000" are all fine.
fn parse_number(text: &str, base: u32) -> Option<f64> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',' && *c != '_')
        .collect();
    let lower = text.to_ascii_lowercase();
    match base {
        10 => lower.parse::<f64>().ok().filter(|v| v.is_finite()),
        _ => {
            let prefix = if base == 2 { "0b" } else { "0x" };
            let digits = lower.strip_prefix(prefix).unwrap_or(&lower);
            let ok = !digits.is_empty() && digits.chars().all(|c| c.is_digit(base));
            u32::from_str_radix(digits, base)
                .ok()
                .filter(|_| ok)
                .map(f64::from)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_number;

    #[test]
    fn numbers_are_read_as_people_write_them() {
        for (text, base, value) in [
            ("42", 10, Some(42.0)),
            (" 1,000.5 ", 10, Some(1000.5)),
            ("0x2a", 16, Some(42.0)),
            ("2A", 16, Some(42.0)),
            ("0b0010 1010", 2, Some(42.0)),
            ("102", 2, None),
            ("+1", 2, None),
            ("", 16, None),
            ("inf", 10, None),
            ("four", 10, None),
        ] {
            assert_eq!(parse_number(text, base), value, "{text:?}");
        }
    }
}
