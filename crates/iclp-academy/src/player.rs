// SPDX-License-Identifier: GPL-2.0-or-later
use crate::check::{Check, Tracing, untraced};
use crate::code::{Screen, encoding_goals, parse_instruction};
use crate::sim::Sim;
use crate::{
    Design, Fault, Layout, Lesson, RuleTask, Setup, StepKind, Tested, Until, Voltages, Written,
};
use iclp_cpu::Outcome;
use iclp_geom::Rect;
use iclp_riscv::{Machine, Program};
use iclp_tech::Technology;

/// The levels to put on the inputs, and the wire to click, if there is one.
pub type RowToTry<'a> = (&'a [crate::Setting], Option<&'a str>);

/// Something the learner has to achieve, and whether they have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goal {
    /// What to do.
    pub text: String,
    /// Done.
    pub met: bool,
    /// What is wrong, if there is more to say about it.
    pub trouble: Option<String>,
}

impl Goal {
    pub(crate) fn new(text: String, met: bool) -> Goal {
        let trouble = None;
        Goal { text, met, trouble }
    }

    /// Marks a design.
    fn check(c: &Check, d: &Design, tracing: Tracing<'_>) -> Goal {
        let met = c.passes(d, tracing);
        Goal {
            trouble: if met { None } else { c.trouble(d) },
            ..Goal::new(c.goal(d.tech), met)
        }
    }
}

/// What a change to the design led to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    /// Nothing special.
    None,
    /// The planned mistake was made. If it broke a design rule, the violation to
    /// explain is this index into the report.
    MistakeMade(Option<usize>),
}

/// How a design does in a step.
#[derive(Debug, Clone, PartialEq)]
pub struct Marks {
    /// The step it was marked for.
    step: usize,
    update: Update,
    broken: bool,
    goals: Vec<Goal>,
    done: bool,
    ghost: Vec<(String, Rect)>,
}

/// Follows a learner through a lesson.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    lesson: Lesson,
    step: usize,
    /// In a mistake step: it has been made and now needs fixing.
    broken: bool,
    /// In a quiz: the last answer given.
    answer: Option<usize>,
    goals: Vec<Goal>,
    done: bool,
    /// Outlines that are still to be traced.
    ghost: Vec<(String, Rect)>,
    /// The shapes that were there when the step began.
    before: Vec<(String, Rect)>,
    /// The simulation on show.
    sim: Option<Sim>,
    /// The program or instruction on show. A program is as it was when the step
    /// began, and an instruction as the learner has set it.
    screen: Option<Screen>,
    /// In a number step: the last answer checked was wrong.
    wrong: bool,
    /// In a step with a rule to write: how it did when it was last tried out.
    tested: Option<Result<Tested, String>>,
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
            ghost: Vec::new(),
            before: Vec::new(),
            sim: None,
            screen: None,
            wrong: false,
            tested: None,
        };
        p.sim = p.last_experiment(step);
        p.screen = p.last_screen(step);
        p.enter(step);
        p
    }

    fn enter(&mut self, step: usize) {
        self.step = step;
        self.broken = false;
        self.answer = None;
        self.goals.clear();
        self.ghost = match self.kind() {
            StepKind::Draw { ghost, .. } | StepKind::Mistake { ghost, .. } => ghost.shapes.clone(),
            _ => Vec::new(),
        };
        self.before = self.lesson.layout_at(step).flat_shapes();
        self.done = matches!(self.kind(), StepKind::Read);
        self.wrong = false;
        self.tested = None;
        if let Some(screen) = &self.lesson.steps[step].screen {
            self.screen = Some(screen.clone());
            self.sim = None;
        } else if self.lesson.steps[step].needs_canvas()
            || matches!(self.kind(), StepKind::Experiment { .. })
        {
            self.screen = None;
        }
        match self.kind() {
            StepKind::Program { task, .. } => self.goals = task.goals(None),
            StepKind::Debug { until, .. } => {
                let text = match until {
                    Until::Cycle(n) => format!("Go on to clock cycle {n}"),
                    Until::End => "Run the program to its end".into(),
                    Until::Wrong => "Find the clock cycle that goes wrong".into(),
                };
                self.goals = vec![Goal::new(text, false)];
                self.sim = None;
            }
            StepKind::Encode { .. } => self.mark_bits(),
            StepKind::Experiment { sim, .. } => {
                self.sim = Some(sim.clone());
                self.mark_sim();
            }
            StepKind::Probe { rows, wire, .. } => {
                self.goals = rows
                    .iter()
                    .map(|r| Goal {
                        text: match wire {
                            Some(w) => format!("{}: click {w}", in_words(r)),
                            None => in_words(r),
                        },
                        met: false,
                        trouble: None,
                    })
                    .collect();
                self.sim = None;
            }
            StepKind::Slice { through, .. } => {
                let layers = match &through[..] {
                    [most @ .., last] if !most.is_empty() => {
                        format!("{} and {last}", most.join(", "))
                    }
                    _ => through.join(""),
                };
                self.goals = vec![Goal {
                    text: format!("A cut through {layers}"),
                    met: false,
                    trouble: None,
                }];
                self.sim = None;
            }
            StepKind::Spice { setup, .. } => {
                let text = match &setup.what {
                    Voltages::Raise(input) => format!("Raise {input} slowly, and see the voltages"),
                    Voltages::All => "See the voltages".into(),
                    Voltages::Memory => "See the cell being written and read".into(),
                    Voltages::Rest => "See what leaks at rest".into(),
                };
                self.goals = vec![Goal {
                    text: match setup.load {
                        Some(load) => format!("{text}, with a load of {load} fF"),
                        None => text,
                    },
                    met: false,
                    trouble: None,
                }];
                self.sim = None;
            }
            StepKind::WriteRule { task, .. } => {
                let (goals, examples) = (as_goals(task.goals(None)), task.examples);
                self.goals = goals;
                // Examples come from the canvas, so it has to be there.
                if examples {
                    self.sim = None;
                }
            }
            StepKind::Compare { circuit, .. } => {
                self.goals = vec![Goal {
                    text: format!("Compare it with {}", circuit.title),
                    met: false,
                    trouble: None,
                }];
                self.sim = None;
            }
            StepKind::Draw { .. } | StepKind::Mistake { .. } => self.sim = None,
            // Stays on show, to look at while reading or answering.
            StepKind::Read
            | StepKind::Quiz { .. }
            | StepKind::Number { .. }
            | StepKind::Decode { .. } => {}
        }
    }

    /// The program or instruction a learner would still have on show when `step`
    /// begins.
    fn last_screen(&self, step: usize) -> Option<Screen> {
        for (i, s) in self.lesson.steps[..=step].iter().enumerate().rev() {
            match &s.kind {
                StepKind::Experiment { .. } => return None,
                StepKind::Program { task, .. } if i < step => {
                    return Some(Screen::Program(task.solution.clone()));
                }
                StepKind::Encode { target, .. } if i < step => {
                    return Some(Screen::Bits(target.encode()));
                }
                _ if s.screen.is_some() => return s.screen.clone(),
                _ if s.needs_canvas() => return None,
                _ => {}
            }
        }
        None
    }

    /// The simulation a learner would still have on show at `step`.
    fn last_experiment(&self, step: usize) -> Option<Sim> {
        for s in self.lesson.steps[..step].iter().rev() {
            match &s.kind {
                StepKind::Experiment { solution, .. } => return Some(solution.clone()),
                _ if s.screen.is_some() => return None,
                StepKind::Draw { .. }
                | StepKind::Mistake { .. }
                | StepKind::Probe { .. }
                | StepKind::Spice { .. }
                | StepKind::Compare { .. }
                | StepKind::Debug { .. }
                | StepKind::Slice { .. } => return None,
                StepKind::WriteRule { task, .. } if task.examples => return None,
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
                    trouble: None,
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

    /// True in a mistake step once it has been made.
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

    /// The program or instruction to show in place of the canvas, if there is one.
    pub fn screen(&self) -> Option<&Screen> {
        self.screen.as_ref()
    }

    /// The instruction to make in this step.
    pub fn target(&self) -> Option<&iclp_riscv::Instruction> {
        match self.kind() {
            StepKind::Encode { target, .. } => Some(target),
            _ => None,
        }
    }

    /// Changes the bits on show. Those of an instruction to read stay as they are.
    pub fn set_bits(&mut self, word: u32) {
        if let Some(Screen::Bits(old)) = &mut self.screen
            && !matches!(
                self.lesson.steps[self.step].kind,
                StepKind::Decode { .. } | StepKind::Number { .. } | StepKind::Quiz { .. }
            )
        {
            *old = word;
            self.mark_bits();
        }
    }

    fn mark_bits(&mut self) {
        if let (Some(target), Some(Screen::Bits(word))) = (self.target(), &self.screen) {
            let goals = encoding_goals(target, *word);
            self.done = goals.iter().all(|g| g.met);
            self.goals = goals;
        }
    }

    /// Marks a program that the learner has run to its end.
    pub fn ran(&mut self, program: &Program, cpu: &Machine) {
        if let StepKind::Program { task, .. } = self.kind() {
            let goals = task.goals(Some((program, cpu)));
            // What was right once is enough. Trying out more is fine.
            if !self.done {
                self.done = goals.iter().all(|g| g.met);
                self.goals = goals;
            }
        }
    }

    /// Marks how far the learner's processor has come: the clock cycle that it is
    /// in, and how the program ended, if it did.
    pub fn debugged(&mut self, cycle: u64, outcome: Option<&Outcome>) {
        let StepKind::Debug { until, .. } = self.kind() else {
            return;
        };
        let met = match (until, outcome) {
            (Until::Cycle(n), None) => cycle >= *n,
            (Until::End, Some(Outcome::Done(_))) | (Until::Wrong, Some(Outcome::Wrong(_))) => true,
            _ => false,
        };
        // Going back again to look at something is fine.
        if met {
            self.goals.iter_mut().for_each(|g| g.met = true);
            self.done = true;
        }
    }

    /// How far the learner has already taken the processor when this step begins.
    pub fn debugged_until(&self) -> Option<Until> {
        let (first, _) = self.debugging()?;
        let steps = self.lesson.steps[first..self.step].iter();
        steps.rev().find_map(|s| match &s.kind {
            StepKind::Debug { until, .. } => Some(*until),
            _ => None,
        })
    }

    /// The program that the processor in the schematic is taken through, and the step
    /// that it began in. It stays where it is while the learner reads or answers a
    /// question about it.
    pub fn debugging(&self) -> Option<(usize, &str)> {
        let mut found = None;
        for i in (0..=self.step).rev() {
            let step = &self.lesson.steps[i];
            match &step.kind {
                StepKind::Debug { program, .. } => {
                    // Several steps can go through the same program.
                    if found.is_some_and(|(_, p)| p != program) {
                        return found;
                    }
                    found = Some((i, program.as_str()));
                    if step.start.is_some() {
                        return found;
                    }
                }
                StepKind::Read | StepKind::Quiz { .. } | StepKind::Number { .. }
                    if step.start.is_none() && step.screen.is_none() => {}
                _ => return found,
            }
        }
        found
    }

    /// A program that does what this step asks.
    pub fn model_program(&self) -> Option<&str> {
        match self.kind() {
            StepKind::Program { task, .. } => Some(&task.solution),
            _ => None,
        }
    }

    /// Checks what the learner says an instruction is. If it isn't one, says why.
    pub fn enter_instruction(&mut self, text: &str) -> Result<bool, String> {
        let StepKind::Decode { answer, .. } = self.kind() else {
            return Ok(false);
        };
        let right = parse_instruction(text)? == *answer;
        self.done = right;
        self.wrong = !right;
        Ok(right)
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

    /// The outlines to show on the canvas: those that aren't traced yet.
    pub fn ghost(&self) -> &[(String, Rect)] {
        match self.done || self.broken {
            true => &[],
            false => &self.ghost,
        }
    }

    /// The hint for what the learner is doing now.
    pub fn hint(&self) -> Option<&str> {
        match self.kind() {
            StepKind::Draw { hint, .. }
            | StepKind::Experiment { hint, .. }
            | StepKind::Probe { hint, .. }
            | StepKind::Spice { hint, .. }
            | StepKind::Compare { hint, .. }
            | StepKind::Slice { hint, .. }
            | StepKind::WriteRule { hint, .. }
            | StepKind::Program { hint, .. }
            | StepKind::Debug { hint, .. }
            | StepKind::Encode { hint, .. }
            | StepKind::Decode { hint, .. }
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

    /// The levels to try next in a probe step, and the wire to look at.
    pub fn next_row(&self) -> Option<RowToTry<'_>> {
        let StepKind::Probe { rows, wire, .. } = self.kind() else {
            return None;
        };
        let i = self.goals.iter().position(|g| !g.met)?;
        Some((rows.get(i)?, wire.as_deref()))
    }

    /// Marks what the probe shows. `held` has the level of every input, and
    /// `asked` the names of the wire that was clicked, with its level.
    pub fn probed(&mut self, held: &[crate::Setting], asked: Option<(&[String], &str)>) {
        let StepKind::Probe {
            rows,
            wire,
            gives,
            in_order,
            ..
        } = &self.lesson.steps[self.step].kind
        else {
            return;
        };
        for (i, (row, goal)) in rows.iter().zip(&mut self.goals).enumerate() {
            if goal.met {
                continue;
            }
            let given = row.iter().all(|r| held.contains(r));
            // What a circuit remembers depends on how the learner got here.
            let other = asked
                .zip(gives.get(i))
                .is_some_and(|(a, g)| g != "?" && a.1 != g);
            if !given || (*in_order && other) {
                match in_order {
                    true => break,
                    false => continue,
                }
            }
            match (wire, asked) {
                (None, _) => goal.met = true,
                (Some(w), Some((names, level))) if names.contains(w) => {
                    // The table fills in as the learner tries each row.
                    goal.text = format!("{}: {w} is {level}", in_words(row));
                    goal.met = true;
                }
                _ => {}
            }
        }
        self.done = self.goals.iter().all(|g| g.met);
    }

    /// Marks a comparison with the ready-made circuit called `name`.
    pub fn compared(&mut self, name: &str, differences: usize) {
        if let StepKind::Compare { circuit, .. } = &self.lesson.steps[self.step].kind
            && circuit.name == name
        {
            let result = match differences {
                0 => "the same circuit".to_owned(),
                1 => "1 difference".to_owned(),
                n => format!("{n} differences"),
            };
            self.goals = vec![Goal {
                text: format!("Compared with {}: {result}", circuit.title),
                met: true,
                trouble: None,
            }];
            self.done = true;
        }
    }

    /// The rule to write in this step.
    pub fn task(&self) -> Option<&RuleTask> {
        match self.kind() {
            StepKind::WriteRule { task, .. } => Some(task),
            _ => None,
        }
    }

    /// Tries out the rule that the learner wrote, and marks it.
    pub fn test_rule(&mut self, written: &Written, tech: &Technology) {
        let Some(task) = self.task() else {
            return;
        };
        let result = task.test(written, tech);
        let goals = as_goals(task.goals(result.as_ref().ok().map(|t| (written, t))));
        self.goals = goals;
        self.done = self.goals.iter().all(|g| g.met);
        self.tested = Some(result);
    }

    /// How the rule did when it was last tried out, or why it couldn't be.
    pub fn tested(&self) -> Option<&Result<Tested, String>> {
        self.tested.as_ref()
    }

    /// Marks a simulation of the real voltages.
    pub fn simulated(&mut self, shown: &Setup) {
        if let StepKind::Spice { setup, .. } = self.kind()
            && setup.is_met_by(shown)
        {
            self.goals.iter_mut().for_each(|g| g.met = true);
            self.done = true;
        }
    }

    /// A cut that does what a slice step asks.
    pub fn line(&self) -> Option<(iclp_geom::Point, iclp_geom::Point)> {
        match self.kind() {
            StepKind::Slice { line, .. } => Some(*line),
            _ => None,
        }
    }

    /// Marks a cut through the layout, by the layers it goes through.
    pub fn sliced(&mut self, layers: &[String]) {
        if let StepKind::Slice { through, .. } = &self.lesson.steps[self.step].kind
            && through.iter().all(|l| layers.contains(l))
        {
            self.goals.iter_mut().for_each(|g| g.met = true);
            self.done = true;
        }
    }

    /// Marks the design. Call it whenever the design has changed and been
    /// checked.
    pub fn update(&mut self, d: &Design) -> Update {
        let marks = self.mark(d);
        self.take(marks)
    }

    /// Whether marking the design is all it takes to finish this step.
    pub fn is_marked(&self) -> bool {
        matches!(
            self.kind(),
            StepKind::Draw { .. } | StepKind::Mistake { .. }
        )
    }

    /// Shows these marks, if they are for this step.
    pub fn take(&mut self, marks: Marks) -> Update {
        if marks.step != self.step || !self.is_marked() {
            return Update::None;
        }
        self.broken = marks.broken;
        self.goals = marks.goals;
        self.done = marks.done;
        self.ghost = marks.ghost;
        marks.update
    }

    /// Works out what [`Player::update`] would show. A large design can take
    /// seconds, so this may be done on another thread, with a copy.
    pub fn mark(&self, d: &Design) -> Marks {
        let mut copy = self.clone();
        let update = copy.work_out(d);
        Marks {
            step: copy.step,
            update,
            broken: copy.broken,
            goals: copy.goals,
            done: copy.done,
            ghost: copy.ghost,
        }
    }

    fn work_out(&mut self, d: &Design) -> Update {
        let mut result = Update::None;
        match &self.lesson.steps[self.step].kind {
            StepKind::Read
            | StepKind::Quiz { .. }
            | StepKind::Experiment { .. }
            | StepKind::Probe { .. }
            | StepKind::Spice { .. }
            | StepKind::Compare { .. }
            | StepKind::Slice { .. }
            | StepKind::WriteRule { .. }
            | StepKind::Program { .. }
            | StepKind::Debug { .. }
            | StepKind::Encode { .. }
            | StepKind::Decode { .. }
            | StepKind::Number { .. } => return result,
            StepKind::Draw { checks, ghost, .. } => {
                let tracing = Tracing {
                    ghost: &ghost.shapes,
                    before: &self.before,
                };
                self.ghost = untraced(d, tracing);
                self.goals = checks.iter().map(|c| Goal::check(c, d, tracing)).collect();
                self.done = self.goals.iter().all(|g| g.met);
            }
            StepKind::Mistake {
                fault,
                checks,
                ghost,
                ..
            } => {
                let tracing = Tracing {
                    ghost: &ghost.shapes,
                    before: &self.before,
                };
                self.ghost = untraced(d, tracing);
                let (wrong, violation) = match fault {
                    Fault::Rule(rule) => {
                        let mut all = d.report.violations.iter();
                        let found = all.position(|v| v.rule == *rule);
                        (found.is_some(), found)
                    }
                    Fault::Check(c) => (c.passes(d, tracing), None),
                };
                if !self.broken && wrong {
                    self.broken = true;
                    result = Update::MistakeMade(violation);
                }
                // Deleting everything would also stop it being wrong, but that
                // isn't a fix.
                let empty = d.lib.flat_shape_count(d.cell) == 0;
                let clean = d.report.violations.is_empty() && d.report.unchecked.is_empty();
                let make = match fault {
                    Fault::Rule(rule) => format!("Break {}", d.tech.rules[*rule].id),
                    Fault::Check(c) => c.goal(d.tech),
                };
                self.goals = vec![Goal::new(make, self.broken)];
                // What a good fix is only means something once it's broken.
                for c in checks.iter().filter(|_| self.broken) {
                    self.goals.push(Goal::check(c, d, tracing));
                }
                let fixed = self.broken && !wrong && clean && !empty;
                self.goals
                    .push(Goal::new("Fix it, with no rules broken".into(), fixed));
                self.done = self.goals.iter().all(|g| g.met);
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
        self.screen = self.last_screen(step);
        self.enter(step);
        Some(self.lesson.layout_at(step))
    }
}

fn as_goals(goals: Vec<(String, bool)>) -> Vec<Goal> {
    let goals = goals.into_iter();
    goals.map(|(text, met)| Goal::new(text, met)).collect()
}

/// "A = 1, B = 0"
fn in_words(row: &[crate::Setting]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut rest = row;
    while let Some((name, level)) = rest.first() {
        // Four or more numbered pins from 0, one after the other, are a number.
        let bus = name.strip_suffix('0').unwrap_or_default();
        let bits = (0..rest.len()).take_while(|i| rest[*i].0 == format!("{bus}{i}"));
        let bits = if bus.is_empty() { 0 } else { bits.count() };
        if (4..=64).contains(&bits) {
            let one = |(i, r): (usize, &crate::Setting)| u64::from(r.1 == Some(true)) << i;
            let number: u64 = rest[..bits].iter().enumerate().map(one).sum();
            out.push(format!("{bus} = {number}"));
            rest = &rest[bits..];
        } else {
            out.push(match level {
                Some(level) => format!("{name} = {}", u8::from(*level)),
                None => format!("{name} let go"),
            });
            rest = &rest[1..];
        }
    }
    out.join(", ")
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
