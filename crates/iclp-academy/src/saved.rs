// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_sim::spice::Curves;

macro_rules! saved {
    ($($name:literal),* $(,)?) => {
        /// What ngspice was given, and what it wrote.
        const SAVED: &[(&str, &[u8])] = &[
            $((
                include_str!(concat!("../../../lessons/spice/", $name, ".cir")),
                include_bytes!(concat!("../../../lessons/spice/", $name, ".raw")),
            )),*
        ];
    };
}

// A test makes these: see `lessons/README.md`.
saved![
    "C07.5-3", "C07.5-7", "C07.5-9", "D08.8-3", "D08.8-5", "D08.8-9", "D08.8-12", "D08.8-14",
    "E11.2-2", "E11.2-6", "E12.2-9"
];

/// What ngspice makes of the circuits in the lessons, for learners who haven't
/// installed it. `None` if this one isn't among them.
pub fn saved_curves(deck: &str) -> Option<Curves> {
    let (_, raw) = SAVED.iter().find(|s| s.0 == deck)?;
    Curves::from_raw(raw).ok()
}
