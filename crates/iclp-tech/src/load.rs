// SPDX-License-Identifier: GPL-2.0-or-later
//! Parsing and validating technology TOML.

use crate::derived::{self, Derived};
use crate::units::{Units, parse_area, parse_length};
use crate::{
    Capacitance, Channel, Color, Connection, Device, Example, FillPattern, GdsLayer, Layer,
    LayerIndex, LayerStyle, Rule, RuleCheck, Severity, Stack, Technology,
};
use iclp_geom::{Coord, Rect};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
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
    derived: Vec<RawDerived>,
    #[serde(default)]
    connect: Vec<RawConnect>,
    #[serde(default)]
    device: Vec<RawDevice>,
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
    grid: Option<String>,
    trench: Option<String>,
    pin_grid: Option<String>,
    outline: Option<String>,
    supply: Option<f64>,
    extends: Option<String>,
    #[serde(default)]
    remove_rules: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConnect {
    via: String,
    between: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDevice {
    name: String,
    channel: Channel,
    gate: String,
    diffusion: String,
    inside: Option<String>,
    body: String,
    #[serde(default)]
    body_names: Vec<String>,
    tap: Option<String>,
    well: Option<String>,
    #[serde(default)]
    model: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDerived {
    name: String,
    formula: String,
    #[serde(default)]
    description: String,
    style: RawStyle,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLayer {
    name: String,
    gds: RawGds,
    label: Option<RawGds>,
    cif: Option<String>,
    #[serde(default)]
    wire: bool,
    cut_by: Option<String>,
    #[serde(default)]
    description: String,
    stack: Option<RawStack>,
    capacitance: Option<Capacitance>,
    style: RawStyle,
    explain: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum RawStack {
    Implant { depth: String },
    Deposit { z: String, thickness: String },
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

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    id: String,
    kind: String,
    layer: Option<String>,
    other: Option<String>,
    inner: Option<String>,
    outer: Option<String>,
    past: Option<String>,
    along: Option<String>,
    min: Option<String>,
    size: Option<String>,
    on: Option<Vec<String>>,
    #[serde(default)]
    where_overlapping: bool,
    #[serde(default)]
    two_sides: bool,
    or_all_round: Option<String>,
    wider_than: Option<String>,
    touching: Option<String>,
    #[serde(default)]
    not_in_one: bool,
    #[serde(default)]
    may_cross: bool,
    #[serde(default)]
    even_inside: bool,
    #[serde(default)]
    severity: Severity,
    checked: Option<bool>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    why: String,
    #[serde(default)]
    fix: String,
    demo: Option<String>,
    #[serde(default)]
    references: Vec<String>,
    #[serde(default)]
    examples: Vec<RawExample>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExample {
    keeps: bool,
    shapes: Vec<(String, f64, f64, f64, f64)>,
}

const KINDS: &str = "width, spacing, enclosure, extension, exact_size, area, enclosed_area, rectangle, grid, landing";

/// Reads the combined files. They have no line numbers any more, so say which
/// entry a mistake is in instead.
fn entries(mut file: toml::Table) -> Result<RawTech, TechError> {
    fn read<T: serde::de::DeserializeOwned>(
        value: toml::Value,
        place: String,
        problems: &mut Vec<Problem>,
    ) -> Option<T> {
        value
            .try_into()
            .map_err(|e: toml::de::Error| {
                problems.push(Problem {
                    location: place,
                    message: e.message().to_owned(),
                });
            })
            .ok()
    }
    fn list<T: serde::de::DeserializeOwned>(
        file: &mut toml::Table,
        key: &str,
        id: &str,
        problems: &mut Vec<Problem>,
    ) -> Vec<T> {
        let items = match file.remove(key) {
            None => return Vec::new(),
            Some(toml::Value::Array(items)) => items,
            Some(_) => {
                problems.push(Problem {
                    location: key.into(),
                    message: format!("write [[{key}]], with two brackets"),
                });
                return Vec::new();
            }
        };
        items
            .into_iter()
            .filter_map(|v| {
                let name = v.get(id).and_then(toml::Value::as_str).unwrap_or("?");
                let place = format!("{key} {name:?}");
                read(v, place, problems)
            })
            .collect()
    }
    let mut problems = Vec::new();
    let info = file
        .remove("technology")
        .unwrap_or(toml::Value::Table(toml::Table::new()));
    let technology = read(info, "[technology]".into(), &mut problems);
    let layer = list(&mut file, "layer", "name", &mut problems);
    let derived = list(&mut file, "derived", "name", &mut problems);
    let connect = list(&mut file, "connect", "via", &mut problems);
    let device = list(&mut file, "device", "name", &mut problems);
    let rule = list(&mut file, "rule", "id", &mut problems);
    for key in file.keys() {
        problems.push(Problem {
            location: key.clone(),
            message: "a technology file has no such section".into(),
        });
    }
    match technology {
        Some(technology) if problems.is_empty() => Ok(RawTech {
            technology,
            layer,
            derived,
            connect,
            device,
            rule,
        }),
        _ => Err(TechError::Invalid(problems)),
    }
}

/// What one unit is in the examples of rules: lambda or, without one, a
/// micrometre.
pub(crate) fn example_step(lambda: Option<Coord>, dbu_per_micron: u32) -> Coord {
    lambda.unwrap_or(Coord::from(dbu_per_micron)).max(1)
}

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

/// Finds a layer by name. Derived layers are numbered after the drawn ones.
pub(crate) fn position(layers: &[Layer], derived: &[Derived], name: &str) -> Option<LayerIndex> {
    let mut all = layers
        .iter()
        .map(|l| &l.name)
        .chain(derived.iter().map(|d| &d.name));
    all.position(|n| n == name).map(LayerIndex)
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

fn style(cx: &mut Ctx, loc: &str, raw: &RawStyle) -> LayerStyle {
    let color = parse_color(&raw.color).unwrap_or_else(|| {
        cx.err(
            loc,
            format!("colour {:?} should look like \"#E03030\"", raw.color),
        );
        Color { r: 0, g: 0, b: 0 }
    });
    if !(0.0..=1.0).contains(&raw.alpha) {
        cx.err(loc, "`alpha` must be between 0 and 1");
    }
    LayerStyle {
        color,
        pattern: raw.pattern,
        alpha: raw.alpha,
    }
}

pub(crate) fn load(
    src: &str,
    source: &dyn Fn(&str) -> Option<String>,
) -> Result<Technology, TechError> {
    let syntax = |e: toml::de::Error| TechError::Syntax(e.to_string());
    let mut cx = Ctx {
        problems: Vec::new(),
        warnings: Vec::new(),
    };
    let file: toml::Table = toml::from_str(src).map_err(syntax)?;
    let extends = file.get("technology").and_then(|t| t.get("extends"));
    let mut root = None;
    let raw: RawTech = if extends.is_some_and(toml::Value::is_str) {
        // Every technology needs a name of its own.
        let named = file.get("technology").and_then(|t| t.get("name"));
        if named.is_none() {
            cx.err("[technology]", "`name` is missing");
            return Err(TechError::Invalid(cx.problems));
        }
        let (whole, name) = crate::extends::resolve(file, source, &mut cx.warnings)?;
        root = Some(name);
        entries(whole)?
    } else {
        toml::from_str(src).map_err(syntax)?
    };

    // ---- technology header ----
    let info = &raw.technology;
    if !valid_name(&info.name) {
        cx.err("[technology]", "`name` must be non-empty with no spaces");
    }
    if info.extends.is_none() && !info.remove_rules.is_empty() {
        cx.err(
            "[technology]",
            "`remove_rules` only makes sense with `extends`; leave the rules out instead",
        );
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

    let mut pin_grid = None;
    if let Some(t) = &info.pin_grid {
        match parse_length(t, units) {
            Ok(v) if v > 0 => pin_grid = Some(v),
            Ok(_) => cx.err("[technology]", "`pin_grid` must be greater than zero"),
            Err(e) => cx.err("[technology] pin_grid", e),
        }
    }
    let mut trench = 0;
    if let Some(t) = &info.trench {
        match parse_length(t, units) {
            Ok(v) if v > 0 => trench = v,
            Ok(_) => cx.err("[technology]", "`trench` must be greater than zero"),
            Err(e) => cx.err("[technology] trench", e),
        }
    }

    let mut grid = None;
    if let Some(g) = &info.grid {
        match parse_length(g, units) {
            Ok(v) if v > 0 => grid = Some(v),
            Ok(_) => cx.err("[technology]", "`grid` must be greater than zero"),
            Err(e) => cx.err("[technology] grid", e),
        }
    }
    if info.supply.is_some_and(|v| !(v > 0.0 && v.is_finite())) {
        cx.err("[technology]", "`supply` must be a voltage above 0");
    }

    // ---- layers ----
    let mut layers: Vec<Layer> = Vec::with_capacity(raw.layer.len());
    let mut cut_by = Vec::new();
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
        if let Some(t) = &l.label
            && !gds_seen.insert((t.layer, t.datatype))
        {
            cx.err(&loc, "the GDS numbers of `label` are already used");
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
        let style = style(&mut cx, &loc, &l.style);
        let mut height = |key: &str, text: &str, least: i64| match parse_length(text, units) {
            Ok(v) if v >= least => v,
            Ok(_) => {
                cx.err(&loc, format!("`stack`: {key} is too small"));
                0
            }
            Err(e) => {
                cx.err(&loc, format!("`stack`: {key}: {e}"));
                0
            }
        };
        let stack = l.stack.map(|s| match s {
            RawStack::Implant { depth } => Stack::Implant {
                depth: height("depth", &depth, 1),
            },
            RawStack::Deposit { z, thickness } => Stack::Deposit {
                z: height("z", &z, 0),
                thickness: height("thickness", &thickness, 1),
            },
        });
        if l.description.trim().is_empty() {
            cx.warn(
                &loc,
                "no `description`: learners won't know what this layer is",
            );
        }
        if let Some(c) = l.capacitance
            && ![c.area, c.edge].iter().all(|v| *v >= 0.0 && v.is_finite())
        {
            cx.err(&loc, "`capacitance` can't be less than 0");
        }
        if let Some(by) = l.cut_by {
            cut_by.push((layers.len(), by));
        }
        layers.push(Layer {
            name: l.name,
            gds: GdsLayer {
                layer: l.gds.layer,
                datatype: l.gds.datatype,
            },
            label: l.label.map(|t| GdsLayer {
                layer: t.layer,
                datatype: t.datatype,
            }),
            cif: l.cif,
            wire: l.wire,
            cut_by: None,
            description: l.description,
            stack,
            capacitance: l.capacitance,
            style,
            explain: l.explain,
        });
    }

    // ---- connections ----
    let find = |name: &str| position(&layers, &[], name);
    let mut cuts = Vec::new();
    for (layer, by) in cut_by {
        let loc = format!("layer {:?}", layers[layer].name);
        match find(&by) {
            Some(l) if l.0 != layer => cuts.push((layer, l)),
            Some(_) => cx.err(&loc, "`cut_by` can't be the layer itself"),
            None => cx.err(&loc, format!("`cut_by`: there is no drawn layer {by:?}")),
        }
    }
    let mut connections: Vec<Connection> = Vec::new();
    for c in raw.connect {
        let loc = format!("connect {:?}", c.via);
        let Some(via) = find(&c.via) else {
            cx.err(&loc, "`via`: there is no drawn layer with this name");
            continue;
        };
        if connections.iter().any(|c| c.via == via) {
            cx.err(&loc, "this layer already has a [[connect]] entry");
        }
        let mut between = Vec::new();
        for name in &c.between {
            match find(name) {
                Some(l) if l != via && layers[l.0].wire => between.push(l),
                Some(_) => cx.err(
                    &loc,
                    format!("{name:?} isn't a wire; add `wire = true` to that layer"),
                ),
                None => cx.err(&loc, format!("there is no drawn layer {name:?}")),
            }
        }
        if c.between.len() < 2 {
            cx.err(&loc, "`between` needs at least two layers to join");
        }
        connections.push(Connection { via, between });
    }
    for (layer, by) in cuts {
        layers[layer].cut_by = Some(by);
    }

    // ---- devices ----
    let mut insides = Vec::new();
    let mut devices: Vec<Device> = Vec::new();
    for d in raw.device {
        let loc = format!("device {:?}", d.name);
        let letters = d
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !letters || !d.name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            cx.err(
                &loc,
                "names may use only letters, digits and underscores, and can't start with a digit",
            );
        }
        if devices.iter().any(|x| x.name == d.name) {
            cx.err(&loc, "there is already a device with this name");
        }
        if d.body.trim().is_empty() {
            cx.err(&loc, "`body` must name a supply, such as \"GND\"");
        }
        // These are written into a file for SPICE as they are.
        for (name, value) in &d.model {
            let letters = name.chars().all(|c| c.is_ascii_alphanumeric());
            if !letters || !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                cx.err(
                    &loc,
                    format!("`model`: {name:?} may use only letters and digits"),
                );
            }
            if !value.is_finite() {
                cx.err(&loc, format!("`model`: {name} must be a number"));
            }
        }
        let mut layer = |key: &str, name: &str| {
            let found = position(&layers, &[], name);
            if found.is_none() {
                cx.err(&loc, format!("`{key}`: there is no drawn layer {name:?}"));
            }
            found
        };
        let (gate, diffusion) = (layer("gate", &d.gate), layer("diffusion", &d.diffusion));
        let tap = d.tap.as_deref().and_then(|name| layer("tap", name));
        let well = d.well.as_deref().and_then(|name| layer("well", name));
        if tap.is_some_and(|t| !layers[t.0].wire) {
            cx.err(
                &loc,
                "`tap` must be a wire; add `wire = true` to that layer",
            );
        }
        let (Some(gate), Some(diffusion)) = (gate, diffusion) else {
            continue;
        };
        let (g, s) = (&layers[gate.0], &layers[diffusion.0]);
        if !g.wire || !s.wire || s.cut_by != Some(gate) {
            cx.err(
                &loc,
                format!(
                    "{:?} and {:?} must both be wires, and {:?} needs `cut_by = {:?}`",
                    d.gate, d.diffusion, d.diffusion, d.gate
                ),
            );
        }
        if let Some(inside) = d.inside {
            insides.push((devices.len(), inside));
        }
        devices.push(Device {
            inside: None,
            body_names: d.body_names,
            name: d.name,
            channel: d.channel,
            gate,
            diffusion,
            body: d.body,
            tap,
            well,
            model: d.model,
        });
    }

    // ---- derived layers ----
    let mut derived: Vec<Derived> = Vec::with_capacity(raw.derived.len());
    for d in raw.derived {
        let loc = format!("derived layer {:?}", d.name);
        if !valid_name(&d.name)
            || d.name.contains(['(', ')'])
            || derived::operator(&d.name).is_some()
        {
            cx.err(&loc, "this can't be used as a name");
        }
        if !names.insert(d.name.clone()) {
            cx.err(&loc, "this layer name is used more than once");
        }
        let style = style(&mut cx, &loc, &d.style);
        if d.description.trim().is_empty() {
            cx.warn(
                &loc,
                "no `description`: learners won't know what this layer is",
            );
        }
        let find = |name: &str| position(&layers, &derived, name);
        // Kept even if the formula is wrong, so that rules can find it.
        let expr = derived::parse(&d.formula, &find).unwrap_or_else(|e| {
            cx.err(&loc, format!("`formula`: {e}"));
            derived::Expr::Layer(LayerIndex(0))
        });
        derived.push(Derived {
            name: d.name,
            formula: d.formula,
            expr,
            description: d.description,
            style,
        });
    }

    // ---- rules ----
    // One entry about the grid is a rule for each of its layers.
    let mut all = Vec::with_capacity(raw.rule.len());
    for r in raw.rule {
        if r.kind != "grid" {
            all.push(r);
            continue;
        }
        let loc = format!("rule {:?}", r.id);
        let on = r.on.as_deref().unwrap_or_default();
        if on.is_empty() || r.layer.is_some() {
            cx.err(&loc, "a grid rule needs `on`, a list of layers");
        }
        for layer in on {
            all.push(RawRule {
                id: format!("{}.{layer}", r.id),
                layer: Some(layer.clone()),
                on: None,
                ..r.clone()
            });
        }
    }
    let find = |name: &str| position(&layers, &derived, name);
    for (device, inside) in insides {
        devices[device].inside = find(&inside);
        if devices[device].inside.is_none() {
            let loc = format!("device {:?}", devices[device].name);
            cx.err(&loc, format!("`inside`: there is no layer {inside:?}"));
        }
    }
    let mut rules = Vec::with_capacity(all.len());
    let mut ids = HashSet::new();
    for r in all {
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
                let along = match &r.along {
                    None => Some(None),
                    a => layer_field(&mut cx, "along", a).map(Some),
                };
                match (layer, min, along) {
                    (Some(layer), Some(min), Some(along)) => {
                        Some(RuleCheck::Width { layer, min, along })
                    }
                    _ => None,
                }
            }
            "spacing" => {
                let layer = layer_field(&mut cx, "layer", &r.layer);
                let other = match &r.other {
                    None => Some(None),
                    o => layer_field(&mut cx, "other", o).map(Some),
                };
                let min = positive_length(&mut cx, "min", &r.min);
                let wider_than = (r.wider_than.as_ref())
                    .and_then(|_| positive_length(&mut cx, "wider_than", &r.wider_than));
                if wider_than.is_some() && r.other.is_some() {
                    cx.err(&loc, "`wider_than` can't be used with `other`");
                }
                let touching = (r.touching.as_ref())
                    .and_then(|_| layer_field(&mut cx, "touching", &r.touching));
                if touching.is_some() && (r.other.is_some() || wider_than.is_some()) {
                    cx.err(
                        &loc,
                        "`touching` can't be used with `other` or `wider_than`",
                    );
                }
                if r.not_in_one && (r.other.is_some() || wider_than.is_some()) {
                    cx.err(
                        &loc,
                        "`not_in_one` can't be used with `other` or `wider_than`",
                    );
                }
                if (r.may_cross || r.even_inside) && r.other.is_none() {
                    cx.err(&loc, "`may_cross` and `even_inside` need `other`");
                }
                match (layer, other, min) {
                    (Some(layer), Some(other), Some(min)) => Some(RuleCheck::Spacing {
                        layer,
                        other,
                        min,
                        wider_than,
                        touching,
                        not_in_one: r.not_in_one,
                        may_cross: r.may_cross,
                        even_inside: r.even_inside,
                    }),
                    _ => None,
                }
            }
            "enclosure" => {
                let inner = layer_field(&mut cx, "inner", &r.inner);
                let outer = layer_field(&mut cx, "outer", &r.outer);
                let min = positive_length(&mut cx, "min", &r.min);
                let or_all_round = (r.or_all_round.as_ref())
                    .and_then(|_| positive_length(&mut cx, "or_all_round", &r.or_all_round));
                if or_all_round.is_some() && !r.two_sides {
                    cx.err(&loc, "`or_all_round` needs `two_sides`");
                }
                match (inner, outer, min) {
                    (Some(inner), Some(outer), Some(min)) => Some(RuleCheck::Enclosure {
                        inner,
                        outer,
                        min,
                        where_overlapping: r.where_overlapping,
                        two_sides: r.two_sides,
                        or_all_round,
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
            "area" | "enclosed_area" => {
                let layer = layer_field(&mut cx, "layer", &r.layer);
                let min = match &r.min {
                    None => {
                        cx.err(&loc, format!("an {} rule needs `min`", r.kind));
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
                layer.zip(min).map(|(layer, min)| match r.kind.as_str() {
                    "area" => RuleCheck::Area { layer, min },
                    _ => RuleCheck::EnclosedArea { layer, min },
                })
            }
            "rectangle" => {
                layer_field(&mut cx, "layer", &r.layer).map(|layer| RuleCheck::Rectangle { layer })
            }
            "grid" => {
                let layer = layer_field(&mut cx, "layer", &r.layer);
                if grid.is_none() {
                    cx.err(&loc, "a grid rule needs `grid` in [technology]");
                }
                layer
                    .zip(grid)
                    .map(|(layer, step)| RuleCheck::Grid { layer, step })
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
        if (r.two_sides || r.or_all_round.is_some()) && r.kind != "enclosure" {
            cx.err(
                &loc,
                "`two_sides` and `or_all_round` only apply to enclosure rules",
            );
        }
        let special = r.wider_than.is_some() || r.touching.is_some() || r.not_in_one;
        if (r.may_cross || r.even_inside || special) && r.kind != "spacing" {
            cx.err(
                &loc,
                "`wider_than`, `touching`, `not_in_one`, `may_cross` and `even_inside` only apply \
                 to spacing \
                 rules",
            );
        }
        if r.along.is_some() && r.kind != "width" {
            cx.err(&loc, "`along` only applies to width rules");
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

        let mut examples = Vec::with_capacity(r.examples.len());
        for (i, e) in r.examples.into_iter().enumerate() {
            let mut shapes = Vec::with_capacity(e.shapes.len());
            for (name, x0, y0, x1, y1) in e.shapes {
                let mut wrong = |what: &str| {
                    cx.err(
                        &loc,
                        format!("example {}, a shape on {name:?}: {what}", i + 1),
                    );
                };
                let Some(layer) = layers.iter().position(|l| l.name == name) else {
                    wrong("only layers that can be drawn on have shapes");
                    continue;
                };
                let step = example_step(units.lambda, units.dbu_per_micron) as f64;
                let edges = [x0, y0, x1, y1].map(|v| {
                    let exact = v * step;
                    // Decimals such as 0.17 aren't exact.
                    let near = (exact - exact.round()).abs() < 1e-3 && exact.abs() < 1e9;
                    near.then(|| exact.round() as i64)
                });
                match edges {
                    [Some(x0), Some(y0), Some(x1), Some(y1)] if x0 < x1 && y0 < y1 => {
                        shapes.push((LayerIndex(layer), Rect::new(x0, y0, x1, y1)));
                    }
                    [Some(_), Some(_), Some(_), Some(_)] => {
                        wrong("write its left, bottom, right and top edges, in that order");
                    }
                    _ => wrong("an edge isn't a whole number of database units"),
                }
            }
            if shapes.is_empty() {
                cx.err(&loc, format!("example {} has no shapes", i + 1));
            }
            examples.push(Example {
                keeps: e.keeps,
                shapes,
            });
        }

        let checked = r.checked.unwrap_or(true);
        if !checked && !examples.is_empty() {
            cx.err(&loc, "a rule that isn't checked can't have examples");
        }

        if let Some(check) = check {
            rules.push(Rule {
                id: r.id,
                check,
                severity: r.severity,
                checked,
                summary: r.summary,
                why: r.why.trim().to_owned(),
                fix: r.fix,
                demo: r.demo,
                references: r.references,
                examples,
            });
        }
    }

    let outline = info.outline.as_ref().and_then(|name| {
        let found = layers.iter().position(|l| l.name == *name);
        if found.is_none() {
            cx.err(
                "[technology] outline",
                format!("there is no drawn layer called {name:?}"),
            );
        }
        found.map(LayerIndex)
    });

    if !cx.problems.is_empty() {
        return Err(TechError::Invalid(cx.problems));
    }
    Ok(Technology {
        name: info.name.clone(),
        description: info.description.trim().to_owned(),
        root: root.unwrap_or_else(|| info.name.clone()),
        dbu_per_micron: info.dbu_per_micron,
        lambda: units.lambda,
        grid,
        trench,
        pin_grid,
        outline,
        supply: info.supply,
        extends: info.extends.clone(),
        layers,
        derived,
        connections,
        devices,
        rules,
        warnings: cx.warnings,
    })
}
