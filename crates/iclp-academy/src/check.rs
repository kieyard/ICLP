// SPDX-License-Identifier: GPL-2.0-or-later
//! The check language: small questions about a design, such as
//! `exists(layer='metal1', min_w='3 lambda', min_h='20 lambda')`.

use crate::Layout;
use iclp_db::{CellId, Library};
use iclp_drc::{Report, describe_length};
use iclp_geom::{Coord, Rect, Region};
use iclp_tech::Technology;
use iclp_tech::units::{Units, parse_length};

/// A design and the result of checking it, for marking a learner's work.
#[derive(Debug, Clone, Copy)]
pub struct Design<'a> {
    /// The design.
    pub lib: &'a Library,
    /// The cell the learner is drawing in.
    pub cell: CellId,
    /// The lesson's technology.
    pub tech: &'a Technology,
    /// The design rule check of that cell as it is now.
    pub report: &'a Report,
}

impl Design<'_> {
    /// The merged shapes on a layer, drawn or derived. Shapes with diagonal edges, which
    /// lessons don't use, count as nothing.
    fn region(&self, layer: &str) -> Region {
        let drawn = |name: &str| match self.lib.find_layer(name) {
            Some(l) => self.lib.region(self.cell, l).ok(),
            None => Some(Region::new()),
        };
        self.tech
            .any_layer(layer)
            .and_then(|l| self.tech.region(l, &drawn))
            .unwrap_or_default()
    }
}

/// One question about a design. Lesson files write them as text.
#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    /// `exists(layer='poly', min_w='2 lambda', min_h='10 lambda')`: one piece
    /// of the layer is at least this big, measured across its outline.
    Exists {
        /// Layer name.
        layer: String,
        /// Smallest width, or 0.
        min_w: Coord,
        /// Smallest height, or 0.
        min_h: Coord,
    },
    /// `pieces(layer='metal1', count=2)`: the layer has this many separate
    /// pieces.
    Pieces {
        /// Layer name.
        layer: String,
        /// How many.
        count: usize,
    },
    /// `crosses(a='poly', b='ndiff')`: the two layers overlap somewhere.
    Crosses {
        /// First layer name.
        a: String,
        /// Second layer name.
        b: String,
    },
    /// `matches_ghost()`: the shapes are where the step's outlines are, give
    /// or take 1λ.
    MatchesGhost,
    /// `no_violations()` or `no_violations(rule='poly.width')`.
    NoViolations {
        /// Only this rule: an index into the technology's rules.
        rule: Option<usize>,
    },
}

impl Check {
    /// Reads a check. Names of layers and rules must exist in `tech`.
    pub fn parse(text: &str, tech: &Technology) -> Result<Check, String> {
        let (name, args) = split_call(text)?;
        let mut args = Args { args, tech };
        let check = match name {
            "exists" => Check::Exists {
                layer: args.layer("layer")?,
                min_w: args.length("min_w")?.unwrap_or(0),
                min_h: args.length("min_h")?.unwrap_or(0),
            },
            "pieces" => Check::Pieces {
                layer: args.layer("layer")?,
                count: {
                    let v = args.take("count").ok_or("needs `count`")?;
                    v.parse()
                        .map_err(|_| format!("count must be a whole number, not {v:?}"))?
                },
            },
            "crosses" => Check::Crosses {
                a: args.layer("a")?,
                b: args.layer("b")?,
            },
            "matches_ghost" => Check::MatchesGhost,
            "no_violations" => Check::NoViolations {
                rule: match args.take("rule") {
                    Some(id) => Some(rule_index(&id, tech)?),
                    None => None,
                },
            },
            _ => {
                return Err(format!(
                    "unknown check {name:?}; use exists, pieces, crosses, matches_ghost or \
                     no_violations"
                ));
            }
        };
        match args.args.first() {
            Some((key, _)) => Err(format!("{name} has no setting called {key:?}")),
            None => Ok(check),
        }
    }

    /// Whether the design passes. `ghost` is the step's outlines.
    pub fn passes(&self, d: &Design, ghost: &Layout) -> bool {
        match self {
            Check::Exists {
                layer,
                min_w,
                min_h,
            } => d.region(layer).components().iter().any(|c| {
                c.bbox()
                    .is_some_and(|b| b.width() >= *min_w && b.height() >= *min_h)
            }),
            Check::Pieces { layer, count } => d.region(layer).components().len() == *count,
            Check::Crosses { a, b } => !d.region(a).intersection(&d.region(b)).is_empty(),
            Check::MatchesGhost => {
                let slack = d.tech.lambda.unwrap_or(1);
                let mut layers: Vec<&str> = ghost.iter().map(|(l, _)| l.as_str()).collect();
                layers.sort_unstable();
                layers.dedup();
                layers.iter().all(|layer| {
                    let drawn = d.region(layer);
                    let rects = || ghost.iter().filter(|(l, _)| l == layer).map(|(_, r)| *r);
                    let most = Region::from_rects(rects().map(|r| grow(r, slack)));
                    drawn.difference(&most).is_empty()
                        && rects().all(|r| {
                            // A thin outline still needs its middle filled.
                            let core = grow(r, -slack.min((r.width().min(r.height()) - 1) / 2));
                            Region::from_rect(core).difference(&drawn).is_empty()
                        })
                })
            }
            Check::NoViolations { rule } => {
                d.report.unchecked.is_empty()
                    && !d
                        .report
                        .violations
                        .iter()
                        .any(|v| rule.is_none_or(|r| r == v.rule))
            }
        }
    }

    /// What the learner has to do to pass, e.g. "2 separate pieces of metal1".
    pub fn goal(&self, tech: &Technology) -> String {
        match self {
            Check::Exists {
                layer,
                min_w,
                min_h,
            } => match (*min_w, *min_h) {
                (0, 0) => format!("Something drawn on {layer}"),
                (w, 0) => format!(
                    "A piece of {layer} at least {} wide",
                    describe_length(w, tech)
                ),
                (0, h) => format!(
                    "A piece of {layer} at least {} tall",
                    describe_length(h, tech)
                ),
                (w, h) => format!(
                    "A piece of {layer} at least {} wide and {} tall",
                    describe_length(w, tech),
                    describe_length(h, tech)
                ),
            },
            Check::Pieces { layer, count: 0 } => format!("Nothing on {layer}"),
            Check::Pieces { layer, count: 1 } => format!("One piece of {layer}"),
            Check::Pieces { layer, count } => format!("{count} separate pieces of {layer}"),
            Check::Crosses { a, b } => format!("{a} crossing {b}"),
            Check::MatchesGhost => "Shapes that match the dashed outlines".into(),
            Check::NoViolations { rule: None } => "No broken design rules".into(),
            Check::NoViolations { rule: Some(r) } => format!("{} fixed", tech.rules[*r].id),
        }
    }
}

fn grow(r: Rect, by: Coord) -> Rect {
    Rect::new(r.x0 - by, r.y0 - by, r.x1 + by, r.y1 + by)
}

pub(crate) fn rule_index(id: &str, tech: &Technology) -> Result<usize, String> {
    tech.rules
        .iter()
        .position(|r| r.id == id)
        .ok_or_else(|| format!("unknown rule {id:?}"))
}

type Settings = Vec<(String, String)>;

struct Args<'a> {
    args: Settings,
    tech: &'a Technology,
}

impl Args<'_> {
    fn take(&mut self, key: &str) -> Option<String> {
        let i = self.args.iter().position(|(k, _)| k == key)?;
        Some(self.args.remove(i).1)
    }

    fn layer(&mut self, key: &str) -> Result<String, String> {
        let name = self.take(key).ok_or_else(|| format!("needs `{key}`"))?;
        match self.tech.any_layer(&name) {
            Some(_) => Ok(name),
            None => Err(format!("unknown layer {name:?}")),
        }
    }

    fn length(&mut self, key: &str) -> Result<Option<Coord>, String> {
        let units = Units {
            dbu_per_micron: self.tech.dbu_per_micron,
            lambda: self.tech.lambda,
        };
        self.take(key).map(|v| parse_length(&v, units)).transpose()
    }
}

/// Splits `name(key='value', key=3)` into its name and settings.
fn split_call(text: &str) -> Result<(&str, Settings), String> {
    let bad = || format!("{text:?} should look like name(key='value')");
    let (name, rest) = text.trim().split_once('(').ok_or_else(bad)?;
    let inside = rest.strip_suffix(')').ok_or_else(bad)?;
    let mut args = Settings::new();
    if !inside.trim().is_empty() {
        // No value contains a comma: they are names, numbers and lengths.
        for part in inside.split(',') {
            let (key, value) = part.split_once('=').ok_or_else(bad)?;
            let (key, value) = (key.trim(), value.trim());
            let value = match value.strip_prefix('\'') {
                Some(v) => v.strip_suffix('\'').ok_or_else(bad)?,
                None => value,
            };
            if args.iter().any(|(k, _)| k == key) {
                return Err(format!("{key:?} is given twice"));
            }
            args.push((key.to_owned(), value.to_owned()));
        }
    }
    Ok((name.trim(), args))
}
