// SPDX-License-Identifier: GPL-2.0-or-later
//! The physics behind the semiconductor and transistor simulations.
//!
//! These are the textbook formulas, with one set of typical numbers. They
//! show the right shape and about the right size, which is what a beginner
//! needs, but they don't describe a real process.

/// Supply voltage, in volts.
pub const VDD: f64 = 1.8;
/// Threshold voltage of both kinds of transistor, in volts.
pub const V_TH: f64 = 0.5;
/// Free electrons (or holes) that one dopant atom in the doping picture
/// stands for, in each cubic micron: 10^17 per cubic centimetre.
const PER_DOPANT: f64 = 1e5;
/// Thermal voltage at room temperature.
const V_T: f64 = 0.025_85;
/// Free electron–hole pairs in each cubic micron at room temperature:
/// 10^10 per cubic centimetre.
const PAIRS: f64 = 0.01;

/// Free electron–hole pairs in each cubic micron of pure silicon.
pub fn pairs(celsius: f64) -> f64 {
    let t = celsius + 273.15;
    // Half of silicon's band gap over Boltzmann's constant, in kelvin.
    let half_gap = 1.12 / 2.0 / 8.617e-5;
    let per_cm3 = 5.2e15 * t.powf(1.5) * (-half_gap / t).exp();
    per_cm3 * 1e-12
}

/// Free electrons and holes in each cubic micron. `kind` is 0 for pure
/// silicon, 1 for phosphorus and 2 for boron.
pub fn carriers(kind: f64, atoms: f64) -> (f64, f64) {
    if kind == 0.0 || atoms == 0.0 {
        return (PAIRS, PAIRS);
    }
    let many = atoms * PER_DOPANT;
    // The two always multiply to the same number.
    let few = PAIRS * PAIRS / many;
    if kind == 1.0 {
        (many, few)
    } else {
        (few, many)
    }
}

/// Built-in voltage of a junction with 10^17 dopants per cubic centimetre
/// on both sides.
fn built_in() -> f64 {
    2.0 * V_T * (PER_DOPANT / PAIRS).ln()
}

/// Width of the depletion region of that junction, in nanometres.
pub fn depletion(volts: f64) -> f64 {
    // 2ε/q × (1/Na + 1/Nd), in cm² per volt.
    let k = 2.0 * 11.7 * 8.854e-14 / 1.602e-19 * 2e-17;
    (k * (built_in() - volts).max(0.0)).sqrt() * 1e7
}

/// Current through the junction, in milliamps.
pub fn diode(volts: f64) -> f64 {
    1e-14 * ((volts / V_T).exp() - 1.0) * 1e3
}

/// Current through an NMOS transistor in microamps, by the square law.
pub fn nmos(ratio: f64, gate: f64, drain: f64) -> f64 {
    const K: f64 = 200.0;
    let over = gate - V_TH;
    if over <= 0.0 {
        return 0.0;
    }
    // Past this drain voltage, the current stops rising.
    let d = drain.min(over);
    K * ratio * (over * d - d * d / 2.0)
}

/// What a transistor used as a switch puts on its output: `None` if it is
/// off, or else a voltage.
pub fn passes(pmos: bool, gate_high: bool, vdd: bool) -> Option<f64> {
    if pmos == gate_high {
        return None;
    }
    Some(match (pmos, vdd) {
        (false, false) => 0.0,
        // It turns itself off when the output gets this close to the gate.
        (false, true) => VDD - V_TH,
        (true, false) => V_TH,
        (true, true) => VDD,
    })
}

/// Leakage of a transistor that is off, in nanoamps per micron of width:
/// from drain to source, and through the gate insulator.
pub fn leakage(length: f64, oxide: f64, high_k: bool) -> (f64, f64) {
    // How far the drain's influence reaches under the gate. A thinner
    // insulator gives the gate a firmer grip.
    let reach = (3.0 * oxide * 30.0).sqrt();
    let threshold_lost = (3.0 * (-length / (2.0 * reach)).exp()).min(V_TH);
    let channel = 0.01 * 10f64.powf(threshold_lost / 0.085);
    // Tunnelling grows tenfold for every 0.22 nm taken off, in A/cm².
    let mut density = 10f64.powf((1.5 - oxide) / 0.22 + 0.5);
    if high_k {
        // Just as good at holding charge, but physically thicker.
        density /= 1000.0;
    }
    (channel, density * length * 0.01)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, slack: f64) {
        assert!((a - b).abs() <= slack * b.abs(), "{a} is not near {b}");
    }

    #[test]
    fn silicon_matches_the_textbook() {
        near(pairs(26.85), PAIRS, 0.15);
        assert!(pairs(125.0) > 100.0 * pairs(25.0));
        let (n, p) = carriers(1.0, 3.0);
        near(n * p, PAIRS * PAIRS, 1e-9);
        assert_eq!(carriers(2.0, 3.0), (p, n));
    }

    #[test]
    fn a_junction_conducts_one_way() {
        near(built_in(), 0.833, 0.01);
        near(depletion(0.0), 147.0, 0.02);
        assert!(depletion(-5.0) > 2.0 * depletion(0.0));
        assert!(depletion(0.7) < depletion(0.0));
        near(diode(0.7), 5.8, 0.05);
        assert!(diode(-5.0).abs() < 1e-10);
    }

    #[test]
    fn transistor_current_follows_the_square_law() {
        assert_eq!(nmos(2.0, 0.5, 1.8), 0.0);
        near(nmos(2.0, 1.8, 1.8), 338.0, 1e-6);
        near(nmos(4.0, 1.8, 1.8), 676.0, 1e-6);
        assert_eq!(nmos(2.0, 1.0, 0.0), 0.0);
        // Flat once the drain is high enough.
        near(nmos(2.0, 1.0, 0.5), nmos(2.0, 1.0, 1.8), 1e-9);
    }

    #[test]
    fn each_kind_of_switch_is_good_at_one_thing() {
        let nmos = |gate, vdd| passes(false, gate, vdd);
        let pmos = |gate, vdd| passes(true, gate, vdd);
        assert_eq!(
            (nmos(true, false), pmos(false, true)),
            (Some(0.0), Some(VDD))
        );
        assert_eq!((nmos(false, false), pmos(true, true)), (None, None));
        assert!(nmos(true, true).unwrap() < VDD);
        assert!(pmos(false, false).unwrap() > 0.0);
    }

    #[test]
    fn shrinking_runs_out_of_room() {
        let best = |length: f64, high_k| {
            (10..=40)
                .map(|t| {
                    let (a, b) = leakage(length, f64::from(t) / 10.0, high_k);
                    a + b
                })
                .fold(f64::INFINITY, f64::min)
        };
        assert!(best(180.0, false) < 0.1);
        assert!(best(60.0, false) < 10.0);
        assert!(best(50.0, false) > 10.0);
        assert!(best(50.0, true) < 10.0);
        assert!(best(30.0, true) > 10.0);
    }
}
