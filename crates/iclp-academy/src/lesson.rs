// SPDX-License-Identifier: GPL-2.0-or-later
use crate::check::{Check, rule_index};
use iclp_geom::Rect;
use iclp_tech::Technology;
use serde::Deserialize;

/// Shapes by layer name, in database units.
pub type Layout = Vec<(String, Rect)>;

/// A lesson, loaded and checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Lesson {
    /// Short id, e.g. `"A00.3"`.
    pub id: String,
    /// Title.
    pub title: String,
    /// The module it belongs to, e.g. `"Welcome to chip design"`.
    pub module: String,
    /// Roughly how long it takes.
    pub minutes: u32,
    /// "Where this goes in the CPU", shown at the end.
    pub cpu: String,
    /// What is on the canvas at the beginning.
    pub start: Layout,
    /// The steps, at least one.
    pub steps: Vec<Step>,
}

/// One step of a lesson.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Heading.
    pub title: String,
    /// The text to read, in the subset of Markdown that
    /// [`markdown`](crate::markdown) understands.
    pub text: String,
    /// Replaces what is on the canvas when the step begins.
    pub start: Option<Layout>,
    /// What the learner does.
    pub kind: StepKind,
}

/// What a step asks the learner to do.
#[derive(Debug, Clone, PartialEq)]
pub enum StepKind {
    /// Read the text.
    Read,
    /// Draw something.
    Draw {
        /// Outlines to trace.
        ghost: Layout,
        /// All must pass.
        checks: Vec<Check>,
        /// A design that passes.
        solution: Layout,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Break a design rule on purpose, then fix it.
    Mistake {
        /// Outlines to trace to make the mistake.
        ghost: Layout,
        /// The rule to break: an index into the technology's rules.
        rule: usize,
        /// A design that breaks it.
        broken: Layout,
        /// The text shown once it is broken.
        after: String,
        /// A design that fixes it.
        fixed: Layout,
        /// Shown when the learner asks for help fixing it.
        hint: String,
    },
    /// Answer a question.
    Quiz {
        /// The possible answers. Exactly one is right.
        choices: Vec<Choice>,
    },
}

/// One answer to a quiz question.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// The answer.
    pub text: String,
    /// What to say to someone who picks it.
    pub reply: String,
    /// Whether it is the right one.
    pub right: bool,
}

/// Why a lesson file could not be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LessonError {
    /// Not valid TOML, or an unknown or missing field.
    #[error("the lesson file could not be read: {0}")]
    Syntax(String),
    /// The file was read but contains mistakes. All of them are listed.
    #[error("the lesson has {} problem(s):\n  - {}", .0.len(), .0.join("\n  - "))]
    Invalid(Vec<String>),
}

/// `["metal1", x0, y0, x1, y1]`, in lambda.
type RawShape = (String, f64, f64, f64, f64);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    lesson: RawLesson,
    step: Vec<RawStep>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLesson {
    id: String,
    title: String,
    module: String,
    minutes: u32,
    technology: String,
    #[serde(default)]
    cpu: String,
    #[serde(default)]
    start: Vec<RawShape>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum RawStep {
    Read {
        title: String,
        text: String,
        start: Option<Vec<RawShape>>,
    },
    Draw {
        title: String,
        text: String,
        start: Option<Vec<RawShape>>,
        #[serde(default)]
        ghost: Vec<RawShape>,
        check: Vec<String>,
        solution: Vec<RawShape>,
        hint: String,
    },
    Mistake {
        title: String,
        text: String,
        start: Option<Vec<RawShape>>,
        #[serde(default)]
        ghost: Vec<RawShape>,
        breaks: String,
        broken: Vec<RawShape>,
        after: String,
        fixed: Vec<RawShape>,
        hint: String,
    },
    Quiz {
        title: String,
        text: String,
        start: Option<Vec<RawShape>>,
        choice: Vec<RawChoice>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawChoice {
    text: String,
    reply: String,
    #[serde(default)]
    right: bool,
}

/// Collects problems, each with where it was found.
struct Loader<'a> {
    tech: &'a Technology,
    at: String,
    problems: Vec<String>,
}

impl Loader<'_> {
    fn problem(&mut self, message: impl std::fmt::Display) {
        self.problems.push(format!("{}: {message}", self.at));
    }

    fn layout(&mut self, shapes: Vec<RawShape>) -> Layout {
        let lambda = self.tech.lambda.unwrap_or(1) as f64;
        let mut out = Layout::new();
        for (layer, x0, y0, x1, y1) in shapes {
            if self.tech.layer(&layer).is_none() {
                self.problem(format!("unknown layer {layer:?}"));
            }
            let v = [x0, y0, x1, y1].map(|v| (v * lambda).round());
            if v.iter().any(|v| v.abs() > 1e9) || x0 >= x1 || y0 >= y1 {
                self.problem(format!(
                    "[{layer:?}, {x0}, {y0}, {x1}, {y1}] should be a layer, then left, bottom, \
                     right and top in lambda"
                ));
                continue;
            }
            let [a, b, c, d] = v.map(|v| v as i64);
            out.push((layer, Rect::new(a, b, c, d)));
        }
        out
    }

    fn step(&mut self, raw: RawStep) -> Step {
        let (title, text, start, kind) = match raw {
            RawStep::Read { title, text, start } => (title, text, start, StepKind::Read),
            RawStep::Draw {
                title,
                text,
                start,
                ghost,
                check,
                solution,
                hint,
            } => {
                let ghost = self.layout(ghost);
                let mut checks = Vec::new();
                for c in &check {
                    match Check::parse(c, self.tech) {
                        Ok(Check::MatchesGhost) if ghost.is_empty() => {
                            self.problem("matches_ghost() needs a `ghost`");
                        }
                        Ok(c) => checks.push(c),
                        Err(e) => self.problem(format!("check {c:?}: {e}")),
                    }
                }
                if check.is_empty() {
                    self.problem("needs at least one check");
                }
                let kind = StepKind::Draw {
                    ghost,
                    checks,
                    solution: self.layout(solution),
                    hint,
                };
                (title, text, start, kind)
            }
            RawStep::Mistake {
                title,
                text,
                start,
                ghost,
                breaks,
                broken,
                after,
                fixed,
                hint,
            } => {
                let rule = rule_index(&breaks, self.tech).unwrap_or_else(|e| {
                    self.problem(e);
                    0
                });
                let kind = StepKind::Mistake {
                    ghost: self.layout(ghost),
                    rule,
                    broken: self.layout(broken),
                    after,
                    fixed: self.layout(fixed),
                    hint,
                };
                (title, text, start, kind)
            }
            RawStep::Quiz {
                title,
                text,
                start,
                choice,
            } => {
                if choice.len() < 2 || choice.iter().filter(|c| c.right).count() != 1 {
                    self.problem("needs at least two choices, exactly one with `right = true`");
                }
                let choices = choice
                    .into_iter()
                    .map(|c| Choice {
                        text: c.text,
                        reply: c.reply,
                        right: c.right,
                    })
                    .collect();
                (title, text, start, StepKind::Quiz { choices })
            }
        };
        Step {
            title,
            text,
            start: start.map(|s| self.layout(s)),
            kind,
        }
    }
}

impl Lesson {
    /// Reads a lesson from TOML text. Every mistake found is reported.
    pub fn from_toml(src: &str, tech: &Technology) -> Result<Lesson, LessonError> {
        let raw: RawFile = toml::from_str(src).map_err(|e| LessonError::Syntax(e.to_string()))?;
        let mut load = Loader {
            tech,
            at: "lesson".into(),
            problems: Vec::new(),
        };
        if raw.lesson.technology != tech.name {
            load.problem(format!(
                "is for the technology {:?}, not {:?}",
                raw.lesson.technology, tech.name
            ));
        }
        if tech.lambda.is_none() {
            load.problem("needs a technology that uses lambda");
        }
        if raw.step.is_empty() {
            load.problem("needs at least one step");
        }
        let start = load.layout(raw.lesson.start);
        let mut steps = Vec::new();
        for (i, s) in raw.step.into_iter().enumerate() {
            load.at = format!("step {}", i + 1);
            steps.push(load.step(s));
        }
        if !load.problems.is_empty() {
            return Err(LessonError::Invalid(load.problems));
        }
        Ok(Lesson {
            id: raw.lesson.id,
            title: raw.lesson.title,
            module: raw.lesson.module,
            minutes: raw.lesson.minutes,
            cpu: raw.lesson.cpu,
            start,
            steps,
        })
    }

    /// What a learner who followed the model answers would have on the
    /// canvas when `step` begins. Used to pick a lesson up in the middle.
    pub fn layout_at(&self, step: usize) -> Layout {
        let mut now = &self.start;
        for (i, s) in self.steps.iter().enumerate().take(step + 1) {
            if let Some(start) = &s.start {
                now = start;
            }
            if i < step {
                match &s.kind {
                    StepKind::Draw { solution, .. } => now = solution,
                    StepKind::Mistake { fixed, .. } => now = fixed,
                    StepKind::Read | StepKind::Quiz { .. } => {}
                }
            }
        }
        now.clone()
    }

    /// The box around everything the lesson draws, to choose a view that
    /// suits every step.
    pub fn extent(&self) -> Option<Rect> {
        let mut all: Vec<&Layout> = vec![&self.start];
        for s in &self.steps {
            all.extend(&s.start);
            match &s.kind {
                StepKind::Draw {
                    ghost, solution, ..
                } => all.extend([ghost, solution]),
                StepKind::Mistake {
                    ghost,
                    broken,
                    fixed,
                    ..
                } => all.extend([ghost, broken, fixed]),
                StepKind::Read | StepKind::Quiz { .. } => {}
            }
        }
        all.into_iter()
            .flatten()
            .map(|(_, r)| *r)
            .reduce(|a, b| a.union_bbox(&b))
    }
}
