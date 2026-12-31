// SPDX-License-Identifier: GPL-2.0-or-later
use crate::Lesson;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What a learner has done. Stored in a small text file on their computer
/// and never sent anywhere.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    /// Lessons finished, by key.
    pub finished: BTreeSet<String>,
    /// The mistake journal: rules broken and then fixed in lessons, by id.
    pub rules_met: BTreeSet<String>,
    /// Lessons begun but not finished, with the step reached.
    pub reached: BTreeMap<String, usize>,
    /// Which edition of a lesson was finished, if it wasn't the first.
    pub finished_edition: BTreeMap<String, u32>,
    /// Which edition of a lesson was begun, if it wasn't the first.
    pub reached_edition: BTreeMap<String, u32>,
}

/// Notes an edition. The first one goes without saying.
fn note(editions: &mut BTreeMap<String, u32>, lesson: &Lesson) {
    match lesson.edition {
        0 | 1 => editions.remove(&lesson.key),
        n => editions.insert(lesson.key.clone(), n),
    };
}

/// Whether the lesson has changed since the edition that was noted.
fn changed(editions: &BTreeMap<String, u32>, lesson: &Lesson) -> bool {
    lesson.edition > editions.get(&lesson.key).copied().unwrap_or(1)
}

impl Progress {
    /// Reads progress saved by [`to_text`](Self::to_text). Unknown entries
    /// from newer versions are ignored.
    pub fn from_text(text: &str) -> Result<Progress, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// Writes progress as TOML.
    pub fn to_text(&self) -> String {
        toml::to_string(self).expect("progress is plain text and numbers")
    }

    /// Notes that a lesson has got as far as `step`.
    pub fn reach(&mut self, lesson: &Lesson, step: usize) {
        self.reached.insert(lesson.key.clone(), step);
        note(&mut self.reached_edition, lesson);
    }

    /// Notes that a lesson is finished.
    pub fn finish(&mut self, lesson: &Lesson) {
        self.reached.remove(&lesson.key);
        self.reached_edition.remove(&lesson.key);
        self.finished.insert(lesson.key.clone());
        note(&mut self.finished_edition, lesson);
    }

    /// Whether a lesson is finished, in this edition or an earlier one.
    pub fn has_finished(&self, lesson: &Lesson) -> bool {
        self.finished.contains(&lesson.key)
    }

    /// The step to carry on at, if a lesson was left in the middle. After an update,
    /// the steps may be different ones, so it begins again.
    pub fn resume(&self, lesson: &Lesson) -> Option<usize> {
        let step = self.reached.get(&lesson.key).copied()?;
        let there = step > 0 && step < lesson.steps.len();
        (there && !changed(&self.reached_edition, lesson)).then_some(step)
    }

    /// Whether a lesson has been updated since the learner finished it, or since they
    /// left it in the middle.
    pub fn updated(&self, lesson: &Lesson) -> bool {
        match self.has_finished(lesson) {
            true => changed(&self.finished_edition, lesson),
            false => {
                self.reached.get(&lesson.key).is_some_and(|s| *s > 0)
                    && changed(&self.reached_edition, lesson)
            }
        }
    }
}
