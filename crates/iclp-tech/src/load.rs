// SPDX-License-Identifier: GPL-2.0-or-later
//! Parsing and validating technology TOML.

use crate::units::{Units, parse_area, parse_length};
use crate::{
    Color, FillPattern, GdsLayer, Layer, LayerIndex, LayerStyle, Rule, RuleCheck, Severity,
    Technology,
};
use serde::Deserialize;
use std::collections::HashSet;
use std::fmt;

/// One problem found in a technology file, with where it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Where, e.g. `rule "poly.width"` or `layer "metal1"`.
    pub location: String,
    /// What is wrong, in plain language.
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.location, self.message)
    }
}

/// Why a technology file could not be loaded.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TechError {
    /// The file is not valid TOML, or has fields of the wrong type.
    #[error("the technology file could not be read: {0}")]
    Syntax(String),
    /// The file was read but contains mistakes. All of them are listed.
    #[error("the technology file has {} problem(s):\n{}", .0.len(), list(.0))]
    Invalid(Vec<Problem>),
}

fn list(ps: &[Problem]) -> String {
    ps.iter()
        .map(|p| format!("  - {p}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTech {
    technology: RawInfo,
    #[serde(default)]
    layer: Vec<RawLayer>,
    #[serde(default)]
    rule: Vec<RawRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawInfo {
    name: String,
    #[serde(default)]
    description: String,
    dbu_per_micron: u32,
    lambda: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLayer {
    name: String,
    gds: RawGds,
    cif: Option<String>,
    #[serde(default)]
    description: String,
    style: RawStyle,
    explain: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGds {
    layer: u16,
    datatype: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStyle {
    color: String,
    #[serde(default = "default_pattern")]
    pattern: FillPattern,
    #[serde(default = "default_alpha")]
    alpha: f32,
}

fn default_pattern() -> FillPattern {
    FillPattern::Solid
}

fn default_alpha() -> f32 {
    0.5
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    id: String,
    kind: String,
    layer: Option<String>,
    other: Option<String>,
    inner: Option<String>,
    outer: Option<String>,
    past: Option<String>,
    min: Option<String>,
    size: Option<String>,
    on: Option<Vec<String>>,
    #[serde(default)]
    where_overlapping: bool,
    #[serde(default)]
    severity: Severity,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    why: String,
    #[serde(default)]
    fix: String,
    demo: Option<String>,
    #[serde(default)]
    references: Vec<String>,
}

const KINDS: &str = "width, spacing, enclosure, extension, exact_size, area, landing";

struct Ctx {
    problems: Vec<Problem>,
    warnings: Vec<Problem>,
}

impl Ctx {
    fn err(&mut self, location: impl Into<String>, message: impl Into<String>) {
        self.problems.push(Problem {
            location: location.into(),
            message: message.into(),
        });
    }

    fn warn(&mut self, location: impl Into<String>, message: impl Into<String>) {
        self.warnings.push(Problem {
            location: location.into(),
            message: message.into(),
        });
    }
}

fn valid_name(s: &str) -> bool {
    !s.is_empty() && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn parse_color(s: &str) -> Option<Color> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(Color {
        r: byte(0)?,
        g: byte(2)?,
        b: byte(4)?,
    })
}

pub(crate) fn load(src: &str) -> Result<Technology, TechError> {
    let raw: RawTech = toml::from_str(src).map_err(|e| TechError::Syntax(e.to_string()))?;
    let mut cx = Ctx {
        problems: Vec::new(),
        warnings: Vec::new(),
    };

    // ---- technology header ----
    let info = &raw.technology;
    if !valid_name(&info.name) {
        cx.err("[technology]", "`name` must be non-empty with no spaces");
    }
    if info.dbu_per_micron == 0 {
        cx.err("[technology]", "`dbu_per_micron` must be greater than zero");
    }
    let mut units = Units {
        dbu_per_micron: info.dbu_per_micron.max(1),
        lambda: None,
    };
    if let Some(l) = &info.lambda {
        match parse_length(l, units) {
            Ok(v) if v > 0 => units.lambda = Some(v),
            Ok(_) => cx.err("[technology]", "`lambda` must be greater than zero"),
            Err(e) => cx.err("[technology] lambda", e),
        }
    }

    // ---- layers ----
    let mut layers = Vec::with_capacity(raw.layer.len());
    let mut names = HashSet::new();
    let mut gds_seen = HashSet::new();
    let mut cif_seen = HashSet::new();
    for l in raw.layer {
        let loc = format!("layer {:?}", l.name);
        if !valid_name(&l.name) {
            cx.err(&loc, "layer names must be non-empty with no spaces");
        }
        if !names.insert(l.name.clone()) {
            cx.err(&loc, "this layer name is used more than once");
        }
        if !gds_seen.insert((l.gds.layer, l.gds.datatype)) {
            cx.err(
                &loc,
                format!(
                    "GDS layer {}/{} is already used by another layer",
                    l.gds.layer, l.gds.datatype
                ),
            );
        }
        if let Some(cif) = &l.cif {
            let short = (1..=4).contains(&cif.len())
                && cif.starts_with(|c: char| c.is_ascii_uppercase())
                && cif
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
            if !short {
                cx.err(
                    &loc,
                    format!("CIF name {cif:?} should be a capital letter, then up to three more capitals or digits"),
                );
            }
            if !cif_seen.insert(cif.clone()) {
                cx.err(
                    &loc,
                    format!("CIF name {cif:?} is already used by another layer"),
                );
            }
        }
        let color = parse_color(&l.style.color).unwrap_or_else(|| {
            cx.err(
                &loc,
                format!("colour {:?} should look like \"#E03030\"", l.style.color),
            );
            Color { r: 0, g: 0, b: 0 }
        });
        if !(0.0..=1.0).contains(&l.style.alpha) {
            cx.err(&loc, "`alpha` must be between 0 and 1");
        }
        if l.description.trim().is_empty() {
            cx.warn(
                &loc,
                "no `description`: learners won't know what this layer is",
            );
        }
        layers.push(Layer {
            name: l.name,
            gds: GdsLayer {
                layer: l.gds.layer,
                datatype: l.gds.datatype,
            },
            cif: l.cif,
            description: l.description,
            style: LayerStyle {
                color,
                pattern: l.style.pattern,
                alpha: l.style.alpha,
            },
            explain: l.explain,
        });
    }

    // ---- rules ----
    let find = |name: &str| layers.iter().position(|l| l.name == name).map(LayerIndex);
    let mut rules = Vec::with_capacity(raw.rule.len());
    let mut ids = HashSet::new();
    for r in raw.rule {
        let loc = format!("rule {:?}", r.id);
        if !valid_name(&r.id) {
            cx.err(&loc, "rule ids must be non-empty with no spaces");
        }
        if !ids.insert(r.id.clone()) {
            cx.err(&loc, "this rule id is used more than once");
        }

        // Looks up a required layer field.
        let layer_field = |cx: &mut Ctx, field: &str, v: &Option<String>| -> Option<LayerIndex> {
            match v {
                None => {
                    cx.err(&loc, format!("a {} rule needs `{field}`", r.kind));
                    None
                }
                Some(name) => find(name).or_else(|| {
                    cx.err(&loc, format!("`{field}` refers to unknown layer {name:?}"));
                    None
                }),
            }
        };
        let positive_length = |cx: &mut Ctx, field: &str, v: &Option<String>| -> Option<i64> {
            let Some(s) = v else {
                cx.err(&loc, format!("a {} rule needs `{field}`", r.kind));
                return None;
            };
            match parse_length(s, units) {
                Ok(v) if v > 0 => Some(v),
                Ok(_) => {
                    cx.err(&loc, format!("`{field}` must be greater than zero"));
                    None
                }
                Err(e) => {
                    cx.err(&loc, e);
                    None
                }
            }
        };

        let check = match r.kind.as_str() {
            "width" => {
                let layer = layer_field(&mut cx, "layer", &r.layer);
                let min = positive_length(&mut cx, "min", &r.min);
                layer
                    .zip(min)
                    .map(|(layer, min)| RuleCheck::Width { layer, min })
            }
            "spacing" => {
                let layer = layer_field(&mut cx, "layer", &r.layer);
                let other = match &r.other {
                    None => Some(None),
                    o => layer_field(&mut cx, "other", o).map(Some),
                };
                let min = positive_length(&mut cx, "min", &r.min);
                match (layer, other, min) {
                    (Some(layer), Some(other), Some(min)) => {
                        Some(RuleCheck::Spacing { layer, other, min })
                    }
                    _ => None,
                }
            }
            "enclosure" => {
                let inner = layer_field(&mut cx, "inner", &r.inner);
                let outer = layer_field(&mut cx, "outer", &r.outer);
                let min = positive_length(&mut cx, "min", &r.min);
                match (inner, outer, min) {
                    (Some(inner), Some(outer), Some(min)) => Some(RuleCheck::Enclosure {
                        inner,
                        outer,
                        min,
                        where_overlapping: r.where_overlapping,
                    }),
                    _ => None,
                }
            }
            "extension" => {
                let layer = layer_field(&mut cx, "layer", &r.layer);
                let past = layer_field(&mut cx, "past", &r.past);
                let min = positive_length(&mut cx, "min", &r.min);
                match (layer, past, min) {
                    (Some(layer), Some(past), Some(min)) => {
                        Some(RuleCheck::Extension { layer, past, min })
                    }
                    _ => None,
                }
            }
            "exact_size" => {
                let layer = layer_field(&mut cx, "layer", &r.layer);
                let size = positive_length(&mut cx, "size", &r.size);
                layer
                    .zip(size)
                    .map(|(layer, size)| RuleCheck::ExactSize { layer, size })
            }
            "area" => {
                let layer = layer_field(&mut cx, "layer", &r.layer);
                let min = match &r.min {
                    None => {
                        cx.err(&loc, "an area rule needs `min`");
                        None
                    }
                    Some(s) => match parse_area(s, units) {
                        Ok(v) if v > 0 => Some(v),
                        Ok(_) => {
                            cx.err(&loc, "`min` must be greater than zero");
                            None
                        }
                        Err(e) => {
                            cx.err(&loc, e);
                            None
                        }
                    },
                };
                layer
                    .zip(min)
                    .map(|(layer, min)| RuleCheck::Area { layer, min })
            }
            "landing" => {
                let layer = layer_field(&mut cx, "layer", &r.layer);
                let names = r.on.as_deref().unwrap_or_default();
                if names.is_empty() {
                    cx.err(&loc, "a landing rule needs `on`, a list of layers");
                }
                let on: Vec<LayerIndex> = names
                    .iter()
                    .filter_map(|n| layer_field(&mut cx, "on", &Some(n.clone())))
                    .collect();
                layer
                    .filter(|_| !on.is_empty() && on.len() == names.len())
                    .map(|layer| RuleCheck::Landing { layer, on })
            }
            other => {
                cx.err(
                    &loc,
                    format!("unknown rule kind {other:?}; expected one of: {KINDS}"),
                );
                None
            }
        };

        if r.where_overlapping && r.kind != "enclosure" {
            cx.err(&loc, "`where_overlapping` only applies to enclosure rules");
        }
        if r.on.is_some() && r.kind != "landing" {
            cx.err(&loc, "`on` only applies to landing rules");
        }

        for (field, text) in [("summary", &r.summary), ("why", &r.why), ("fix", &r.fix)] {
            if text.trim().is_empty() {
                cx.warn(
                    &loc,
                    format!("no `{field}`: violations won't be explained to learners"),
                );
            }
        }

        if let Some(check) = check {
            rules.push(Rule {
                id: r.id,
                check,
                severity: r.severity,
                summary: r.summary,
                why: r.why.trim().to_owned(),
                fix: r.fix,
                demo: r.demo,
                references: r.references,
            });
        }
    }

    if !cx.problems.is_empty() {
        return Err(TechError::Invalid(cx.problems));
    }
    Ok(Technology {
        name: info.name.clone(),
        description: info.description.trim().to_owned(),
        dbu_per_micron: info.dbu_per_micron,
        lambda: units.lambda,
        layers,
        rules,
        warnings: cx.warnings,
    })
}
