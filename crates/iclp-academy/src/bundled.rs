// SPDX-License-Identifier: GPL-2.0-or-later
use crate::Lesson;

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
    "C05-transistor-layout/1-anatomy.toml",
    "C05-transistor-layout/2-draw-an-nmos.toml",
    "C05-transistor-layout/3-width-and-length.toml",
    "C05-transistor-layout/4-draw-a-pmos.toml",
    "C05-transistor-layout/5-fingers.toml",
    "C05-transistor-layout/6-wiring.toml",
    "C05-transistor-layout/7-recap.toml",
    "C06-cmos-logic-gates/01-boolean-logic.toml",
    "C06-cmos-logic-gates/02-pull-up-and-pull-down.toml",
    "C06-cmos-logic-gates/03-inverter.toml",
    "C06-cmos-logic-gates/04-sizing.toml",
    "C06-cmos-logic-gates/05-nand2.toml",
    "C06-cmos-logic-gates/06-nor2.toml",
    "C06-cmos-logic-gates/07-and-or.toml",
    "C06-cmos-logic-gates/08-xor2.toml",
    "C06-cmos-logic-gates/09-multiplexer.toml",
    "C06-cmos-logic-gates/10-recap.toml",
    "C07-verification/1-clean-is-not-enough.toml",
    "C07-verification/2-extraction.toml",
    "C07-verification/3-lvs.toml",
    "C07-verification/4-switch-level.toml",
    "C07-verification/5-spice.toml",
    "C07-verification/6-delay-and-fanout.toml",
    "C07-verification/7-power.toml",
    "C07-verification/8-recap.toml",
    "D08-abstraction-and-standard-cells/1-why-abstraction.toml",
    "D08-abstraction-and-standard-cells/2-cells-and-instances.toml",
    "D08-abstraction-and-standard-cells/3-standard-cells.toml",
    "D08-abstraction-and-standard-cells/4-from-teaching-to-sky130.toml",
    "D08-abstraction-and-standard-cells/5-real-rules.toml",
    "D08-abstraction-and-standard-cells/6-your-library.toml",
    "D08-abstraction-and-standard-cells/7-building-a-row.toml",
    "D08-abstraction-and-standard-cells/8-characterisation.toml",
    "D08-abstraction-and-standard-cells/9-recap.toml",
    "D09-adders/1-adding-in-binary.toml",
    "D09-adders/2-the-half-adder.toml",
    "D09-adders/3-the-full-adder.toml",
    "D09-adders/4-a-2-bit-adder.toml",
    "D09-adders/5-an-8-bit-adder.toml",
    "D09-adders/6-32-bits.toml",
    "D09-adders/7-a-faster-adder.toml",
    "D09-adders/8-subtraction.toml",
    "D09-adders/9-recap.toml",
    "B04-design-rules-and-drc/11-lambda-and-real-rules.toml",
    "B04-design-rules-and-drc/14-rules-for-later.toml",
    "B04-design-rules-and-drc/15-inside-a-rule.toml",
    "B04-design-rules-and-drc/16-your-first-rule.toml",
    "B04-design-rules-and-drc/17-layers-nobody-draws.toml",
    "B04-design-rules-and-drc/18-lab-derive-a-rule.toml",
    "B04-design-rules-and-drc/19-recap.toml",
    "E10-sequential-logic/1-circuits-with-a-memory.toml",
    "E10-sequential-logic/2-the-sr-latch.toml",
    "E10-sequential-logic/3-the-d-latch.toml",
    "E10-sequential-logic/4-the-d-flip-flop.toml",
    "E10-sequential-logic/5-how-fast-can-it-tick.toml",
    "E10-sequential-logic/6-registers.toml",
    "E10-sequential-logic/7-the-program-counter.toml",
    "E10-sequential-logic/8-state-machines.toml",
    "E10-sequential-logic/9-recap.toml",
    "E11-datapath-and-alu/1-what-an-alu-is.toml",
    "E11-datapath-and-alu/2-choosing-one-of-eight.toml",
    "E11-datapath-and-alu/3-32-at-a-time.toml",
    "E11-datapath-and-alu/4-which-one-is-less.toml",
    "E11-datapath-and-alu/5-moving-the-bits.toml",
    "E11-datapath-and-alu/6-putting-the-alu-together.toml",
    "E11-datapath-and-alu/7-recap.toml",
    "E12-memory-and-register-file/1-kinds-of-memory.toml",
    "E12-memory-and-register-file/2-six-transistors-one-bit.toml",
    "E12-memory-and-register-file/3-row-after-row.toml",
    "E12-memory-and-register-file/4-finding-the-right-row.toml",
];

/// Loads the lessons built into ICLP.
pub fn bundled() -> Vec<Lesson> {
    LESSON_FILES
        .iter()
        .map(|(path, text)| {
            let read = Lesson::read(text);
            read.unwrap_or_else(|e| panic!("lessons/{path}: {e}")).0
        })
        .collect()
}
