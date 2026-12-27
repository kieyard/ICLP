// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Measured, Violation};
use iclp_geom::Coord;
use iclp_tech::{RuleCheck, Technology};

/// Says in plain English what was found and what the rule needs, for example
/// "0.1 µm (1λ) wide; needs at least 0.2 µm (2λ)".
pub fn describe(v: &Violation, tech: &Technology) -> String {
    let len = |d: Coord| describe_length(d, tech);
    let name = |l: iclp_tech::LayerIndex| tech.layer_name(l);
    let found = match v.measured {
        Some(Measured::Length(d)) => d,
        _ => 0,
    };
    match &tech.rules[v.rule].check {
        RuleCheck::Width { layer, min, .. } => format!(
            "{} is {} wide here; needs at least {}",
            name(*layer),
            len(found),
            len(*min)
        ),
        RuleCheck::Spacing {
            layer,
            other: None,
            min,
            ..
        } if found == 0 => format!(
            "two {} shapes touch at a corner; keep them at least {} apart or join them properly",
            name(*layer),
            len(*min)
        ),
        RuleCheck::Spacing {
            layer,
            other: None,
            min,
            wider_than: Some(wide),
            ..
        } => format!(
            "gap beside wide {} is {}; needs at least {} where a shape is wider than {}",
            name(*layer),
            len(found),
            len(*min),
            len(*wide)
        ),
        RuleCheck::Spacing {
            layer,
            other: None,
            min,
            touching: Some(with),
            ..
        } => format!(
            "gap beside {} with {} on it is {}; needs at least {}",
            name(*layer),
            name(*with),
            len(found),
            len(*min)
        ),
        RuleCheck::Spacing {
            layer,
            other: None,
            min,
            ..
        } => format!(
            "gap in {} is {}; needs at least {}",
            name(*layer),
            len(found),
            len(*min)
        ),
        RuleCheck::Spacing {
            layer,
            other: Some(other),
            min,
            ..
        } if found == 0 => format!(
            "{} touches or overlaps {}; needs a gap of at least {}",
            name(*other),
            name(*layer),
            len(*min)
        ),
        RuleCheck::Spacing {
            layer,
            other: Some(other),
            min,
            ..
        } => format!(
            "{} is {} from {}; needs at least {}",
            name(*other),
            len(found),
            name(*layer),
            len(*min)
        ),
        RuleCheck::Enclosure {
            inner,
            outer,
            min,
            two_sides: true,
            or_all_round,
            ..
        } => {
            let also =
                or_all_round.map_or(String::new(), |d| format!(", or {} on all sides", len(d)));
            format!(
                "{} surrounds {} by only {}; needs at least {} left and right, or above and \
                 below{also}",
                name(*outer),
                name(*inner),
                len(found),
                len(*min)
            )
        }
        RuleCheck::Enclosure {
            inner, outer, min, ..
        } if found == 0 => format!(
            "{} isn't properly inside {}; needs a margin of at least {}",
            name(*inner),
            name(*outer),
            len(*min)
        ),
        RuleCheck::Enclosure {
            inner, outer, min, ..
        } => format!(
            "{} surrounds {} by only {}; needs at least {}",
            name(*outer),
            name(*inner),
            len(found),
            len(*min)
        ),
        RuleCheck::Extension { layer, past, min } if found == 0 => format!(
            "{} stops at or before the edge of {}; needs to reach at least {} past it",
            name(*layer),
            name(*past),
            len(*min)
        ),
        RuleCheck::Extension { layer, past, min } => format!(
            "{} reaches only {} past {}; needs at least {}",
            name(*layer),
            len(found),
            name(*past),
            len(*min)
        ),
        RuleCheck::ExactSize { layer, size } => {
            let (w, h) = match v.measured {
                Some(Measured::Size(w, h)) => (w, h),
                _ => (0, 0),
            };
            format!(
                "{} is {} × {}; must be a {} square",
                name(*layer),
                len(w),
                len(h),
                len(*size)
            )
        }
        RuleCheck::Area { layer, min } => {
            let a = match v.measured {
                Some(Measured::Area(a)) => a,
                _ => 0,
            };
            format!(
                "{} piece has an area of {}; needs at least {}",
                name(*layer),
                area(a, tech),
                area(*min, tech)
            )
        }
        RuleCheck::EnclosedArea { layer, min } => {
            let a = match v.measured {
                Some(Measured::Area(a)) => a,
                _ => 0,
            };
            format!(
                "hole in {} has an area of {}; needs at least {}",
                name(*layer),
                area(a, tech),
                area(*min, tech)
            )
        }
        RuleCheck::Rectangle { layer } => {
            format!("{} has a bend; must be a rectangle", name(*layer))
        }
        RuleCheck::Grid { layer, step } => format!(
            "a corner of {} isn't on the {} grid",
            name(*layer),
            len(*step)
        ),
        RuleCheck::Landing { layer, on } => {
            let names: Vec<&str> = on.iter().map(|l| name(*l)).collect();
            format!(
                "{} must sit completely on one of these, and only one: {}",
                name(*layer),
                names.join(", ")
            )
        }
    }
}

/// A length in micrometres and, if the technology uses it, lambda: "0.2 µm (2λ)".
pub fn describe_length(d: Coord, tech: &Technology) -> String {
    let um = number(tech.to_microns(d));
    match tech.lambda {
        Some(l) => format!("{um} µm ({}λ)", number(d as f64 / l as f64)),
        None => format!("{um} µm"),
    }
}

fn area(a: iclp_geom::Area, tech: &Technology) -> String {
    let unit = f64::from(tech.dbu_per_micron);
    let um = number(a as f64 / (unit * unit));
    match tech.lambda {
        Some(l) => format!("{um} µm² ({}λ²)", number(a as f64 / (l as f64 * l as f64))),
        None => format!("{um} µm²"),
    }
}

/// Up to four decimals, without trailing zeros.
fn number(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
