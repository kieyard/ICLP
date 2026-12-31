// SPDX-License-Identifier: GPL-2.0-or-later
//! The ICLP Academy: lessons that are done in the real layout editor and
//! marked by the real design rule checker.
//!
//! This crate has no user interface. It loads [`Lesson`]s from TOML files,
//! follows a learner through one with a [`Player`], and remembers their
//! [`Progress`]. [`rehearse`] plays a lesson from start to finish with its own
//! model answers, so a lesson that can't be completed never ships.
//!
//! The lesson file format is described in `lessons/README.md`.

mod bundled;
mod check;
mod code;
mod layout;
mod lesson;
pub mod markdown;
mod player;
mod progress;
mod rehearse;
mod saved;
pub mod sim;
mod task;

pub use bundled::{LESSON_FILES, bundled};
pub use check::{Check, CpuCheck, Design, Tracing};
pub use code::{ProgramTask, Screen, Try, parse_instruction};
pub use layout::{Layout, Name, Placed, Sign};
pub use lesson::{
    Aim, Choice, Fault, Lesson, LessonError, Setting, Setup, Step, StepKind, Until, View, Voltages,
};
pub use player::{Goal, Marks, Player, RowToTry, Update};
pub use progress::Progress;
pub use rehearse::{cut_layers, rehearse, spice_deck};
pub use saved::saved_curves;
pub use task::{RuleTask, Tested, Trial, Written};
