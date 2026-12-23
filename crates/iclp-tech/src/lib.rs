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

mod load;
pub mod units;

pub use load::{Problem, TechError};

use iclp_geom::{Area, Coord};

/// Names of the technologies built into ICLP.
pub const BUNDLED: &[&str] = &["iclp-edu"];

/// Loads a technology built into ICLP by name.
pub fn bundled(name: &str) -> Option<Technology> {
    let src = match name {
        "iclp-edu" => include_str!("../../../technologies/iclp-edu.toml"),
        _ => return None,
    };
    Some(Technology::from_toml(src).expect("bundled technologies are valid"))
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
    /// Drawn layers, in display order.
    pub layers: Vec<Layer>,
    /// Design rules.
    pub rules: Vec<Rule>,
    /// Non-fatal issues found while loading, such as rules without explanations.
    pub warnings: Vec<Problem>,
}

/// Index of a layer in [`Technology::layers`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerIndex(pub usize);

/// A drawn layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// Name used in rules and shown in the layer palette, e.g. `"poly"`.
    pub name: String,
    /// GDSII layer and datatype numbers, used when exporting.
    pub gds: GdsLayer,
    /// Short name used in CIF files, such as `"M1"`: up to four capital letters
    /// and digits.
    pub cif: Option<String>,
    /// What the layer physically is, in one or two plain sentences.
    pub description: String,
    /// How the layer is drawn on screen.
    pub style: LayerStyle,
    /// Optional link to a lesson page explaining the layer in depth.
    pub explain: Option<String>,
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
            RuleCheck::Landing { .. } => "landing",
        }
    }
}

impl Technology {
    /// Parses and validates a technology from TOML text. On failure, every
    /// problem found is reported, not just the first.
    pub fn from_toml(src: &str) -> Result<Technology, TechError> {
        load::load(src)
    }

    /// A layer by name.
    pub fn layer(&self, name: &str) -> Option<LayerIndex> {
        self.layers
            .iter()
            .position(|l| l.name == name)
            .map(LayerIndex)
    }

    /// A rule by id.
    pub fn rule(&self, id: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.id == id)
    }

    /// Rules that involve a layer.
    pub fn rules_for(&self, layer: LayerIndex) -> impl Iterator<Item = &Rule> {
        self.rules.iter().filter(move |r| match &r.check {
            RuleCheck::Width { layer: l, .. }
            | RuleCheck::ExactSize { layer: l, .. }
            | RuleCheck::Area { layer: l, .. } => *l == layer,
            RuleCheck::Landing { layer: l, on } => *l == layer || on.contains(&layer),
            RuleCheck::Spacing {
                layer: l, other, ..
            } => *l == layer || *other == Some(layer),
            RuleCheck::Enclosure { inner, outer, .. } => *inner == layer || *outer == layer,
            RuleCheck::Extension { layer: l, past, .. } => *l == layer || *past == layer,
        })
    }

    /// Converts DBU to micrometres, for display.
    pub fn to_microns(&self, v: Coord) -> f64 {
        v as f64 / f64::from(self.dbu_per_micron)
    }
}
