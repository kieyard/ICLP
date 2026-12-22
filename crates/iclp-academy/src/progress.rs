// SPDX-License-Identifier: GPL-2.0-or-later
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What a learner has done. Stored in a small text file on their computer
/// and never sent anywhere.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    /// Lessons finished, by id.
    pub finished: BTreeSet<String>,
    /// The mistake journal: rules broken and then fixed in lessons, by id.
    pub rules_met: BTreeSet<String>,
    /// Lessons begun but not finished, with the step reached.
    pub reached: BTreeMap<String, usize>,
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
    pub fn reach(&mut self, lesson: &str, step: usize) {
        self.reached.insert(lesson.to_owned(), step);
    }

    /// Notes that a lesson is finished.
    pub fn finish(&mut self, lesson: &str) {
        self.reached.remove(lesson);
        self.finished.insert(lesson.to_owned());
    }
}
