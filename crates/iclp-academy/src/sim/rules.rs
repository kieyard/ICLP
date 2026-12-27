// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the numbers in design rules come from: test structures that are made
//! by the thousand, and rules in lambda beside those of a real process.

use iclp_drc::what_happens::normal as below;

/// How many wafers can be tested at once.
pub const WAFERS: [f64; 3] = [10.0, 100.0, 1000.0];
/// How many combs there are on each wafer.
const COMBS: f64 = 100.0;
/// A chip has as many narrow gaps as this many combs.
const COMBS_IN_CHIP: f64 = 100.0;
/// How wide the wires are, in lambda.
const WIRE: f64 = 3.0;
/// How many chips fit on a wafer if the gaps are 4 lambda wide.
const CHIPS_AT_FOUR: f64 = 600.0;

/// The chance that a comb with gaps this wide, in lambda, has a short.
///
/// Made up, but of the usual shape. Narrow gaps close as they are printed: how
/// wide they come out varies, as a normal distribution. In wider ones only dust
/// is left, and the chance that a speck is big enough falls with the square of
/// the gap.
fn chance(gap: f64) -> f64 {
    let printed = below((1.06 - gap) / 0.763);
    let dust = 0.0038 / (gap * gap);
    printed + (1.0 - printed) * dust
}

/// What came of testing combs with one size of gap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Batch {
    /// The gap, in lambda.
    pub gap: f64,
    /// How many combs were tested.
    pub tested: f64,
    /// How many had a short.
    pub shorts: f64,
}

/// A number from 0 to 1 that looks random but is the same every time.
fn random(seed: u64) -> f64 {
    let mut z = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
}

impl Batch {
    /// Makes combs with this gap on this many wafers, and tests them.
    pub fn new(gap: f64, wafers: f64) -> Batch {
        let tested = wafers * COMBS;
        let p = chance(gap);
        let expected = tested * p;
        let seed = (gap as u64) * 10_000 + wafers as u64;
        let shorts = if expected < 40.0 {
            // How often something rare happens: a Poisson distribution.
            let u = random(seed);
            let (mut n, mut term) = (0.0, (-expected).exp());
            let mut sum = term;
            while u > sum && n < 200.0 {
                n += 1.0;
                term *= expected / n;
                sum += term;
            }
            n
        } else {
            // Twelve random numbers make a good bell curve.
            let bell: f64 = (0..12).map(|i| random(seed * 100 + i)).sum::<f64>() - 6.0;
            (expected + bell * (expected * (1.0 - p)).sqrt()).round()
        };
        Batch {
            gap,
            tested,
            shorts,
        }
    }

    /// How many in a million combs would fail, going by these.
    pub fn per_million(&self) -> f64 {
        self.shorts / self.tested * 1e6
    }

    /// The share of chips that would work, going by these.
    pub fn yielded(&self) -> f64 {
        (1.0 - self.shorts / self.tested).powf(COMBS_IN_CHIP)
    }

    /// How many good chips would come out of each wafer, going by these.
    pub fn good_chips(&self) -> f64 {
        let fit = CHIPS_AT_FOUR * (WIRE + 4.0) / (WIRE + self.gap);
        (fit * self.yielded()).round()
    }
}

/// A rule that the teaching process and SKY130 both have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shared {
    /// What it is about.
    pub label: &'static str,
    /// The least that is allowed in the teaching process, in lambda.
    pub lambdas: f64,
    /// The least that is allowed in SKY130, in nanometres.
    pub sky130: f64,
}

const fn shared(label: &'static str, lambdas: f64, sky130: f64) -> Shared {
    Shared {
        label,
        lambdas,
        sky130,
    }
}

/// The rules that the two have in common.
pub const SHARED: [Shared; 7] = [
    shared("Gate length", 2.0, 150.0),
    shared("Gap between poly", 2.0, 210.0),
    shared("Size of a contact", 2.0, 170.0),
    shared("Width of metal1", 3.0, 140.0),
    shared("Gap between metal1", 3.0, 140.0),
    shared("Width of an n-well", 10.0, 840.0),
    shared("Gap between n-wells", 6.0, 1270.0),
];

/// A rule that SKY130 and GF180MCU both have, in nanometres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Compared {
    /// The least that is allowed in SKY130.
    pub sky130: f64,
    /// The least in GF180MCU for 3.3 V, and for 6 V.
    gf180mcu: [f64; 2],
}

impl Compared {
    /// The least that is allowed in GF180MCU.
    pub fn gf180mcu(&self, thick: bool) -> f64 {
        self.gf180mcu[usize::from(thick)]
    }
}

const fn compared(sky130: f64, low: f64, high: f64) -> Compared {
    Compared {
        sky130,
        gf180mcu: [low, high],
    }
}

/// What the rules in [`COMPARED`] are about.
pub const NAMES: [&str; 7] = [
    "Gate length",
    "Gap between poly",
    "Size of a contact",
    "Width of metal1",
    "Gap between metal1",
    "Width of an n-well",
    "Gap between n-wells",
];

/// The rules that the two have in common. The gate is that of an NMOS.
pub const COMPARED: [Compared; 7] = [
    compared(150.0, 280.0, 700.0),
    compared(210.0, 240.0, 240.0),
    compared(170.0, 220.0, 220.0),
    compared(140.0, 230.0, 230.0),
    compared(140.0, 230.0, 230.0),
    compared(840.0, 860.0, 860.0),
    compared(1270.0, 1400.0, 1700.0),
];

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_tech::RuleCheck;

    #[test]
    fn the_shared_rules_are_those_of_the_two_processes() {
        let edu = iclp_tech::bundled("iclp-edu").unwrap();
        let sky = iclp_tech::bundled("sky130").unwrap();
        let least = |tech: &iclp_tech::Technology, id: &str| {
            let rule = tech.rules.iter().find(|r| r.id == id).unwrap();
            match rule.check {
                RuleCheck::Width { min, .. } | RuleCheck::Spacing { min, .. } => min as f64,
                RuleCheck::ExactSize { size, .. } => size as f64,
                _ => panic!("{id}"),
            }
        };
        let ids = [
            ("poly.width", "poly.width"),
            ("poly.spacing", "poly.spacing"),
            ("contact.size", "licon1.size"),
            ("metal1.width", "met1.width"),
            ("metal1.spacing", "met1.spacing"),
            ("nwell.width", "nwell.width"),
            ("nwell.spacing", "nwell.spacing"),
        ];
        for (s, (a, b)) in SHARED.iter().zip(ids) {
            assert_eq!(s.lambdas, least(&edu, a) / edu.lambda.unwrap() as f64);
            assert_eq!(s.sky130, least(&sky, b), "{b}");
        }
    }

    #[test]
    fn the_compared_rules_are_those_of_the_two_factories() {
        let gf = iclp_tech::bundled("gf180mcu").unwrap();
        let least = |id: &str| {
            let rule = gf.rules.iter().find(|r| r.id == id).unwrap();
            match rule.check {
                RuleCheck::Width { min, .. } | RuleCheck::Spacing { min, .. } => min as f64,
                RuleCheck::ExactSize { size, .. } => size as f64,
                _ => panic!("{id}"),
            }
        };
        let ids = [
            ("gate.length", Some("gate.length.n.6v")),
            ("poly2.spacing", None),
            ("contact.size", None),
            ("metal1.width", None),
            ("metal1.spacing", None),
            ("nwell.width", None),
            ("nwell.spacing", Some("nwell.spacing.thick")),
        ];
        for (i, (low, high)) in ids.into_iter().enumerate() {
            let c = COMPARED[i];
            assert_eq!((NAMES[i], c.sky130), (SHARED[i].label, SHARED[i].sky130));
            assert_eq!(c.gf180mcu(false), least(low), "{low}");
            assert_eq!(c.gf180mcu(true), least(high.unwrap_or(low)), "{low}");
            // There is no stricter one for 6 V that this doesn't know about.
            let thick = format!("{low}.thick");
            assert!(high.is_some() || gf.rules.iter().all(|r| r.id != thick));
        }
    }

    #[test]
    fn the_combs_are_as_the_lesson_says() {
        let of = |wafers| (1..=6).map(move |g| Batch::new(f64::from(g), wafers));
        for wafers in WAFERS {
            let all: Vec<Batch> = of(wafers).collect();
            println!("{all:?}");
            // A bigger sample is nearer to the truth, but none is far off.
            for b in &all {
                let expected = b.tested * chance(b.gap);
                assert!((b.shorts - expected).abs() <= 3.0 * expected.sqrt() + 1.0);
            }
            let best = |a: &&Batch, b: &&Batch| a.good_chips().total_cmp(&b.good_chips());
            assert_eq!(all.iter().max_by(best).unwrap().gap, 4.0);
        }
        // Ten wafers say that 4λ never fails. A thousand know better.
        assert_eq!(Batch::new(4.0, 10.0).shorts, 0.0);
        assert!((20.0..40.0).contains(&Batch::new(4.0, 1000.0).shorts));
    }
}
