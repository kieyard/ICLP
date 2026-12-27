// SPDX-License-Identifier: GPL-2.0-or-later
//! Technology files for ICLP.
//!
//! A *technology* (also called a process or PDK) describes how chips are made
//! in a particular factory: which layers exist, how to draw them, and the
//! design rules every layout must follow. ICLP technology files are
//! human-readable TOML so learners can open them, read them and write their own.
//!
//! Every rule carries its explanation alongside its numbers: a one-line
//! `summary`, a `why` describing the physical reason, and a `fix`. Bundled
//! technologies must explain every rule; user technologies get warnings.
//!
//! ```
//! let tech = iclp_tech::bundled("iclp-edu").unwrap();
//! let rule = tech.rule("poly.width").unwrap();
//! assert!(rule.why.contains("channel length"));
//! ```

mod derived;
mod extends;
mod load;
pub mod own;
pub mod units;

pub use derived::{Derived, Expr};
pub use load::{Problem, TechError};

use iclp_geom::{Area, Coord, Region};
use std::collections::BTreeMap;

/// Names of the technologies built into ICLP.
pub const BUNDLED: &[&str] = &["iclp-edu", "sky130", "gf180mcu"];

/// Loads a technology built into ICLP by name.
pub fn bundled(name: &str) -> Option<Technology> {
    let src = bundled_source(name)?;
    Some(Technology::from_toml(src).expect("bundled technologies are valid"))
}

/// The file a technology built into ICLP was loaded from.
pub fn bundled_source(name: &str) -> Option<&'static str> {
    match name {
        "iclp-edu" => Some(include_str!("../../../technologies/iclp-edu.toml")),
        "sky130" => Some(include_str!("../../../technologies/sky130.toml")),
        "gf180mcu" => Some(include_str!("../../../technologies/gf180mcu.toml")),
        _ => None,
    }
}

/// A loaded, validated technology. All lengths are in database units.
#[derive(Debug, Clone, PartialEq)]
pub struct Technology {
    /// Short name, e.g. `"iclp-edu"`.
    pub name: String,
    /// One-paragraph description.
    pub description: String,
    /// Database units per micrometre.
    pub dbu_per_micron: u32,
    /// One lambda in DBU, for technologies with scalable (Mead–Conway) rules.
    pub lambda: Option<Coord>,
    /// The finest step the factory can draw, in DBU. The editor offers no finer
    /// grid. A `grid` rule finds corners that aren't on it.
    pub grid: Option<Coord>,
    /// How deep the glass between transistors goes, or 0 if the file doesn't say.
    pub trench: Coord,
    /// The grid that the pins of standard cells are on, if there are any.
    pub pin_grid: Option<Coord>,
    /// The layer that marks the outline of a cell, if there is one. Cells go side
    /// by side with these touching, and other layers may stick out.
    pub outline: Option<LayerIndex>,
    /// The voltage between the supplies, in volts, for technologies that can be
    /// simulated with SPICE.
    pub supply: Option<f64>,
    /// The technology this one builds on, if any.
    pub extends: Option<String>,
    /// The technology that everything builds on in the end: this one, if it
    /// extends nothing. Designs for technologies with the same root have the same
    /// kinds of layer.
    pub root: String,
    /// Drawn layers, in display order.
    pub layers: Vec<Layer>,
    /// Layers worked out from the drawn ones.
    pub derived: Vec<Derived>,
    /// Which layers join which others.
    pub connections: Vec<Connection>,
    /// The kinds of transistor.
    pub devices: Vec<Device>,
    /// Design rules.
    pub rules: Vec<Rule>,
    /// Non-fatal issues found while loading, such as rules without explanations.
    pub warnings: Vec<Problem>,
}

/// A layer of a [`Technology`]: an index into its drawn layers or, counting on
/// from the end of those, its derived ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerIndex(pub usize);

/// Where a layer is in the finished chip. Heights are nominal, and measured from
/// the surface of the silicon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stack {
    /// Doped into the silicon, down from the surface.
    Implant {
        /// How deep it goes.
        depth: Coord,
    },
    /// Laid on top.
    Deposit {
        /// Where its bottom is.
        z: Coord,
        /// How thick it is.
        thickness: Coord,
    },
}

/// A drawn layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// Name used in rules and shown in the layer palette, e.g. `"poly"`.
    pub name: String,
    /// GDSII layer and datatype numbers, used when exporting.
    pub gds: GdsLayer,
    /// The GDSII numbers of its labels, if they have their own.
    pub label: Option<GdsLayer>,
    /// Short name used in CIF files, such as `"M1"`: up to four capital letters
    /// and digits.
    pub cif: Option<String>,
    /// Whether wires can be drawn on it, so that a label can name one.
    pub wire: bool,
    /// A layer that interrupts it: diffusion under poly is a transistor's
    /// channel, not a wire.
    pub cut_by: Option<LayerIndex>,
    /// What the layer physically is, in one or two plain sentences.
    pub description: String,
    /// Where it is in the finished chip, seen from the side. Contacts and vias
    /// have none, as they reach from whatever they land on to the layer above.
    pub stack: Option<Stack>,
    /// How much charge a wire on it holds.
    pub capacitance: Option<Capacitance>,
    /// How the layer is drawn on screen.
    pub style: LayerStyle,
    /// Optional link to a lesson page explaining the layer in depth.
    pub explain: Option<String>,
}

/// How much charge a wire holds, for every volt, against what is under it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capacitance {
    /// For its area, in fF per square micrometre.
    pub area: f64,
    /// For its edges, in fF per micrometre.
    pub edge: f64,
}

/// A kind of hole that joins the layers above and below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    /// The layer of the holes, e.g. `contact`. Always a drawn layer.
    pub via: LayerIndex,
    /// The layers a hole joins, wherever it is over them. Always wires.
    pub between: Vec<LayerIndex>,
}

/// Which way a transistor works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// On when its gate is 1.
    N,
    /// On when its gate is 0.
    P,
}

/// A kind of transistor: what to look for in a layout.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// Its name, which is also what a netlist calls it, e.g. `nmos`.
    pub name: String,
    /// Which way it works.
    pub channel: Channel,
    /// The layer of the gate. It cuts `diffusion` in two.
    pub gate: LayerIndex,
    /// The layer of the source and drain.
    pub diffusion: LayerIndex,
    /// The layer that all of the channel must be in, if there is one: other
    /// kinds of transistor can have the same gate and diffusion layers. It can
    /// be a derived layer.
    pub inside: Option<LayerIndex>,
    /// The name of the supply that the silicon under it is joined to.
    pub body: String,
    /// Other names for that supply.
    pub body_names: Vec<String>,
    /// The layer that joins that silicon to its supply.
    pub tap: Option<LayerIndex>,
    /// The layer the transistor sits in, if it isn't the bare wafer.
    pub well: Option<LayerIndex>,
    /// The numbers that SPICE needs for its `.model` line, by name.
    pub model: BTreeMap<String, f64>,
}

impl Device {
    /// Whether a wire with this name is the supply that its body is joined to.
    pub fn is_body(&self, name: &str) -> bool {
        let mut names = std::iter::once(&self.body).chain(&self.body_names);
        names.any(|n| n.eq_ignore_ascii_case(name))
    }
}

/// GDSII layer/datatype pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GdsLayer {
    /// GDSII layer number.
    pub layer: u16,
    /// GDSII datatype number.
    pub datatype: u16,
}

/// Display style for a layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerStyle {
    /// Fill and outline colour.
    pub color: Color,
    /// Fill pattern. Patterns let overlapping layers stay visible and keep the
    /// palette usable without relying on colour alone.
    pub pattern: FillPattern,
    /// Fill opacity, 0 (transparent) to 1 (opaque).
    pub alpha: f32,
}

/// An sRGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

/// Fill pattern for a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FillPattern {
    /// Solid fill.
    Solid,
    /// Diagonal lines rising to the right.
    Hatch,
    /// Diagonal lines falling to the right.
    BackHatch,
    /// Both diagonals.
    CrossHatch,
    /// Dots.
    Dots,
    /// No fill, outline only.
    Outline,
}

/// How serious a rule violation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// The design cannot be manufactured reliably.
    #[default]
    Error,
    /// Allowed, but likely to cause problems.
    Warning,
    /// Advice only.
    Info,
}

/// A design rule with its explanation.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    /// Unique id, e.g. `"poly.width"`.
    pub id: String,
    /// What is measured and the limit.
    pub check: RuleCheck,
    /// How serious a violation is.
    pub severity: Severity,
    /// False if checking it would find mistakes where there are none, because the
    /// factory has a condition that ICLP can't express. Generated parts still
    /// keep it everywhere.
    pub checked: bool,
    /// One-line statement of the rule.
    pub summary: String,
    /// The physical reason the rule exists.
    pub why: String,
    /// How to fix a violation.
    pub fix: String,
    /// Optional link to an interactive demonstration.
    pub demo: Option<String>,
    /// Sources for the explanation.
    pub references: Vec<String>,
    /// Small layouts that show whether the rule does what it should.
    pub examples: Vec<Example>,
}

/// A small layout that tests a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// Whether it keeps the rule. If not, checking it has to find a mistake.
    pub keeps: bool,
    /// Rectangles on drawn layers.
    pub shapes: Vec<(LayerIndex, iclp_geom::Rect)>,
}

/// What a rule measures. All limits are minimums unless stated otherwise.
#[derive(Debug, Clone, PartialEq)]
pub enum RuleCheck {
    /// Every shape on `layer` is at least `min` wide.
    Width {
        /// Layer checked.
        layer: LayerIndex,
        /// Minimum width in DBU.
        min: Coord,
        /// Only in the direction that this layer goes on in, past both edges. For
        /// a gate that is `poly`, which makes it the width of the transistor.
        along: Option<LayerIndex>,
    },
    /// Shapes on `layer` are at least `min` from shapes on `other`
    /// (or from each other, if `other` is `None`). Notches in one shape count
    /// as gaps too. Pieces of `other` lying wholly inside `layer` are exempt.
    Spacing {
        /// First layer.
        layer: LayerIndex,
        /// Second layer, or `None` for same-layer spacing.
        other: Option<LayerIndex>,
        /// Minimum gap in DBU.
        min: Coord,
        /// Only for gaps beside a part of a shape that is wider than this. Only
        /// for same-layer spacing.
        wider_than: Option<Coord>,
        /// Only for gaps beside a shape that overlaps this layer. Only for
        /// same-layer spacing.
        touching: Option<LayerIndex>,
        /// Notches in one shape don't count. Only for same-layer spacing.
        not_in_one: bool,
        /// The two layers may cross, as poly and diffusion do in a transistor.
        may_cross: bool,
        /// Pieces of `other` inside `layer` are wrong too.
        even_inside: bool,
    },
    /// Every shape on `inner` is surrounded by `outer` by at least `min` on all sides.
    Enclosure {
        /// Enclosed layer.
        inner: LayerIndex,
        /// Enclosing layer.
        outer: LayerIndex,
        /// Minimum margin in DBU.
        min: Coord,
        /// Check only the `inner` shapes that overlap `outer`. For layers with
        /// a choice of partners, such as contacts, which sit on poly or diffusion.
        where_overlapping: bool,
        /// Two opposite sides are enough: left and right, or top and bottom.
        two_sides: bool,
        /// With `two_sides`: this much on all four sides, in DBU, will do as well.
        /// A side is then as long as its shortest part.
        or_all_round: Option<Coord>,
    },
    /// Where `layer` crosses `past`, it continues beyond `past`'s edge by at least `min`.
    Extension {
        /// Extending layer.
        layer: LayerIndex,
        /// Layer it must extend past.
        past: LayerIndex,
        /// Minimum extension in DBU.
        min: Coord,
    },
    /// Every shape on `layer` is exactly `size` × `size`.
    ExactSize {
        /// Layer checked.
        layer: LayerIndex,
        /// Required side length in DBU.
        size: Coord,
    },
    /// Every connected piece of `layer` has at least `min` area.
    Area {
        /// Layer checked.
        layer: LayerIndex,
        /// Minimum area in square DBU.
        min: Area,
    },
    /// Every hole in a shape on `layer` has at least `min` area.
    EnclosedArea {
        /// Layer checked.
        layer: LayerIndex,
        /// Minimum area in square DBU.
        min: Area,
    },
    /// Every piece of `layer` is a rectangle.
    Rectangle {
        /// Layer checked.
        layer: LayerIndex,
    },
    /// Every corner is on a grid. A file has one entry for several layers, which
    /// becomes a rule for each.
    Grid {
        /// Layer checked.
        layer: LayerIndex,
        /// The grid's step in DBU.
        step: Coord,
    },
    /// Every shape on `layer` lies wholly on one of the `on` layers and
    /// doesn't overlap any of the others.
    Landing {
        /// Layer checked, e.g. contacts.
        layer: LayerIndex,
        /// The layers it may land on.
        on: Vec<LayerIndex>,
    },
}

impl RuleCheck {
    /// The rule kind as written in tech files, e.g. `"width"`.
    pub fn kind(&self) -> &'static str {
        match self {
            RuleCheck::Width { .. } => "width",
            RuleCheck::Spacing { .. } => "spacing",
            RuleCheck::Enclosure { .. } => "enclosure",
            RuleCheck::Extension { .. } => "extension",
            RuleCheck::ExactSize { .. } => "exact_size",
            RuleCheck::Area { .. } => "area",
            RuleCheck::EnclosedArea { .. } => "enclosed_area",
            RuleCheck::Rectangle { .. } => "rectangle",
            RuleCheck::Grid { .. } => "grid",
            RuleCheck::Landing { .. } => "landing",
        }
    }
}

impl Technology {
    /// Parses and validates a technology from TOML text. On failure, every
    /// problem found is reported, not just the first.
    pub fn from_toml(src: &str) -> Result<Technology, TechError> {
        Self::from_toml_with(src, &|name| bundled_source(name).map(str::to_owned))
    }

    /// Like [`from_toml`](Self::from_toml), but `source` finds the text of the
    /// technology named by `extends`, so that it needn't be a bundled one.
    pub fn from_toml_with(
        src: &str,
        source: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Technology, TechError> {
        load::load(src, source)
    }

    /// A drawn layer by name.
    pub fn layer(&self, name: &str) -> Option<LayerIndex> {
        self.layers
            .iter()
            .position(|l| l.name == name)
            .map(LayerIndex)
    }

    /// A layer by name, drawn or derived.
    pub fn any_layer(&self, name: &str) -> Option<LayerIndex> {
        load::position(&self.layers, &self.derived, name)
    }

    /// The name of a layer.
    pub fn layer_name(&self, layer: LayerIndex) -> &str {
        match self.layers.get(layer.0) {
            Some(l) => &l.name,
            None => &self.derived[layer.0 - self.layers.len()].name,
        }
    }

    /// The drawn layers that all of a layer is inside: itself, or for a derived
    /// layer the ones that its formula needs.
    pub fn inside_all(&self, layer: LayerIndex) -> Vec<LayerIndex> {
        match layer.0.checked_sub(self.layers.len()) {
            None => vec![layer],
            Some(i) => {
                let near = self.derived[i].expr.inside_all();
                near.into_iter().flat_map(|l| self.inside_all(l)).collect()
            }
        }
    }

    /// Whether a place is on a layer, given which drawn layers it is on. `None` if
    /// that depends on one that `drawn` doesn't know about.
    pub fn holds(
        &self,
        layer: LayerIndex,
        drawn: &dyn Fn(LayerIndex) -> Option<bool>,
    ) -> Option<bool> {
        match layer.0.checked_sub(self.layers.len()) {
            None => drawn(layer),
            Some(i) => self.derived[i].expr.holds(&|l| self.holds(l, drawn)),
        }
    }

    /// How a layer is drawn on screen.
    pub fn layer_style(&self, layer: LayerIndex) -> &LayerStyle {
        match self.layers.get(layer.0) {
            Some(l) => &l.style,
            None => &self.derived[layer.0 - self.layers.len()].style,
        }
    }

    /// The area a layer covers. `drawn` gives the area of a drawn layer by
    /// name; if it returns `None`, so does this for every layer that needs it.
    pub fn region(
        &self,
        layer: LayerIndex,
        drawn: &dyn Fn(&str) -> Option<Region>,
    ) -> Option<Region> {
        match self.layers.get(layer.0) {
            Some(l) => drawn(&l.name),
            None => self.derived[layer.0 - self.layers.len()]
                .expr
                .region(&|l| self.region(l, drawn)),
        }
    }

    /// A rule by id.
    pub fn rule(&self, id: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.id == id)
    }

    /// Rules that involve a layer.
    pub fn rules_for(&self, layer: LayerIndex) -> impl Iterator<Item = &Rule> {
        self.rules.iter().filter(move |r| match &r.check {
            RuleCheck::Width {
                layer: l, along, ..
            } => *l == layer || *along == Some(layer),
            RuleCheck::ExactSize { layer: l, .. }
            | RuleCheck::Area { layer: l, .. }
            | RuleCheck::EnclosedArea { layer: l, .. }
            | RuleCheck::Rectangle { layer: l }
            | RuleCheck::Grid { layer: l, .. } => *l == layer,
            RuleCheck::Landing { layer: l, on } => *l == layer || on.contains(&layer),
            RuleCheck::Spacing {
                layer: l,
                other,
                touching,
                ..
            } => *l == layer || [*other, *touching].contains(&Some(layer)),
            RuleCheck::Enclosure { inner, outer, .. } => *inner == layer || *outer == layer,
            RuleCheck::Extension { layer: l, past, .. } => *l == layer || *past == layer,
        })
    }

    /// A handy length to leave room with, in DBU: lambda, or half of the
    /// narrowest shape that the rules allow.
    pub fn unit(&self) -> Coord {
        let widths = self.rules.iter().filter_map(|r| match r.check {
            RuleCheck::Width { min, .. } => Some(min / 2),
            _ => None,
        });
        self.lambda.or_else(|| widths.min()).unwrap_or(100).max(1)
    }

    /// What a length of 1 means in the examples of rules, in DBU: lambda or, in a
    /// technology without one, a micrometre.
    pub fn example_step(&self) -> Coord {
        load::example_step(self.lambda, self.dbu_per_micron)
    }

    /// Converts DBU to micrometres, for display.
    pub fn to_microns(&self, v: Coord) -> f64 {
        v as f64 / f64::from(self.dbu_per_micron)
    }
}
