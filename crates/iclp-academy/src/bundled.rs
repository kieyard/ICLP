// SPDX-License-Identifier: GPL-2.0-or-later
use crate::Lesson;
use iclp_tech::Technology;

macro_rules! lessons {
    ($($path:literal),* $(,)?) => {
        /// The lessons built into ICLP, in teaching order: each file's path
        /// inside `lessons/` and its text.
        pub const LESSON_FILES: &[(&str, &str)] = &[
            $(($path, include_str!(concat!("../../../lessons/", $path)))),*
        ];
    };
}

lessons![
    "A00-welcome/1-what-is-a-chip.toml",
    "A00-welcome/2-the-ladder.toml",
    "A00-welcome/3-driving-iclp.toml",
    "A00-welcome/4-first-design-rule.toml",
    "A00-welcome/5-recap.toml",
    "A01-electricity/1-voltage-and-current.toml",
    "A01-electricity/2-resistance.toml",
    "A01-electricity/3-capacitance.toml",
    "A01-electricity/4-power.toml",
    "A01-electricity/5-ones-and-zeros.toml",
    "A01-electricity/6-binary.toml",
    "A01-electricity/7-recap.toml",
    "A02-semiconductors-and-the-transistor/1-silicon.toml",
    "A02-semiconductors-and-the-transistor/2-doping.toml",
    "A02-semiconductors-and-the-transistor/3-junction.toml",
    "A02-semiconductors-and-the-transistor/4-mosfet.toml",
    "A02-semiconductors-and-the-transistor/5-nmos-and-pmos.toml",
    "A02-semiconductors-and-the-transistor/6-width-and-length.toml",
    "A02-semiconductors-and-the-transistor/7-limits.toml",
    "A02-semiconductors-and-the-transistor/8-recap.toml",
    "B03-fabrication-and-layers/1-sand-to-wafer.toml",
    "B03-fabrication-and-layers/2-printing-with-light.toml",
    "B03-fabrication-and-layers/3-building-a-chip.toml",
    "B03-fabrication-and-layers/4-meet-the-layers.toml",
    "B03-fabrication-and-layers/5-what-the-factory-sees.toml",
    "B03-fabrication-and-layers/6-a-real-process.toml",
    "B03-fabrication-and-layers/7-recap.toml",
    "B04-design-rules-and-drc/01-the-factory-has-limits.toml",
    "B04-design-rules-and-drc/02-where-rules-come-from.toml",
    "B04-design-rules-and-drc/03-width.toml",
    "B04-design-rules-and-drc/04-spacing.toml",
    "B04-design-rules-and-drc/05-enclosure.toml",
    "B04-design-rules-and-drc/06-extension.toml",
    "B04-design-rules-and-drc/07-accidental-transistors.toml",
    "B04-design-rules-and-drc/08-wells.toml",
    "B04-design-rules-and-drc/09-sizes-and-areas.toml",
    "B04-design-rules-and-drc/10-find-the-bugs.toml",
];

/// Loads the lessons built into ICLP. `tech` must be `iclp-edu`.
pub fn bundled(tech: &Technology) -> Vec<Lesson> {
    LESSON_FILES
        .iter()
        .map(|(path, text)| {
            Lesson::from_toml(text, tech).unwrap_or_else(|e| panic!("lessons/{path}: {e}"))
        })
        .collect()
}
