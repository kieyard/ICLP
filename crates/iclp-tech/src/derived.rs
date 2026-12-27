// SPDX-License-Identifier: GPL-2.0-or-later
//! Layers nobody draws, worked out from the ones that are drawn.

use crate::{LayerIndex, LayerStyle};
use iclp_geom::Region;

/// A layer worked out from others, such as a transistor's gate: wherever poly
/// crosses diffusion.
#[derive(Debug, Clone, PartialEq)]
pub struct Derived {
    /// Name used in rules, e.g. `"gate"`.
    pub name: String,
    /// The formula as written, e.g. `"poly and (ndiff or pdiff)"`.
    pub formula: String,
    /// The formula, understood.
    pub expr: Expr,
    /// What the layer means, in one or two plain sentences.
    pub description: String,
    /// How the layer is drawn on screen.
    pub style: LayerStyle,
}

/// A formula that combines layers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// A layer, either drawn or derived.
    Layer(LayerIndex),
    /// Wherever both are.
    And(Box<Expr>, Box<Expr>),
    /// Wherever either is.
    Or(Box<Expr>, Box<Expr>),
    /// Wherever the first is and the second isn't.
    Not(Box<Expr>, Box<Expr>),
}

impl Expr {
    /// The area it covers, given the area of each layer. Returns `None` if
    /// `layer` does for any layer it needs.
    pub fn region(&self, layer: &dyn Fn(LayerIndex) -> Option<Region>) -> Option<Region> {
        Some(match self {
            Expr::Layer(l) => layer(*l)?,
            Expr::And(a, b) => a.region(layer)?.intersection(&b.region(layer)?),
            Expr::Or(a, b) => a.region(layer)?.union(&b.region(layer)?),
            Expr::Not(a, b) => a.region(layer)?.difference(&b.region(layer)?),
        })
    }

    /// The layers that all of it is inside: `a`, `b` and `c` in
    /// `(a and b) and (c not d)`.
    pub fn inside_all(&self) -> Vec<LayerIndex> {
        match self {
            Expr::Layer(l) => vec![*l],
            Expr::And(a, b) => {
                let mut all = a.inside_all();
                all.extend(b.inside_all());
                all
            }
            Expr::Or(a, b) => {
                let (mut all, other) = (a.inside_all(), b.inside_all());
                all.retain(|l| other.contains(l));
                all
            }
            Expr::Not(a, _) => a.inside_all(),
        }
    }

    /// Whether a place is in it, given which layers it is in. `None` if that depends
    /// on a layer that `layer` doesn't know about.
    pub fn holds(&self, layer: &dyn Fn(LayerIndex) -> Option<bool>) -> Option<bool> {
        let both = |a: Option<bool>, b: Option<bool>| match (a, b) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        };
        let not = |a: Option<bool>| a.map(|a| !a);
        match self {
            Expr::Layer(l) => layer(*l),
            Expr::And(a, b) => both(a.holds(layer), b.holds(layer)),
            Expr::Or(a, b) => not(both(not(a.holds(layer)), not(b.holds(layer)))),
            Expr::Not(a, b) => both(a.holds(layer), not(b.holds(layer))),
        }
    }

    /// The layers it mentions.
    pub fn layers(&self) -> Vec<LayerIndex> {
        match self {
            Expr::Layer(l) => vec![*l],
            Expr::And(a, b) | Expr::Or(a, b) | Expr::Not(a, b) => {
                let mut all = a.layers();
                all.extend(b.layers());
                all
            }
        }
    }
}

/// How deep brackets can go.
const DEEPEST: usize = 50;

/// Reads a formula. `find` looks up a layer by name.
pub(crate) fn parse(text: &str, find: &dyn Fn(&str) -> Option<LayerIndex>) -> Result<Expr, String> {
    let spaced = text.replace('(', " ( ").replace(')', " ) ");
    let mut words = spaced.split_whitespace().peekable();
    let expr = expression(&mut words, find, 0)?;
    match words.next() {
        None => Ok(expr),
        Some(")") => Err("there is a closing bracket too many".into()),
        Some(w) => Err(format!("expected `and`, `or` or `not` before {w:?}")),
    }
}

type Words<'a> = std::iter::Peekable<std::str::SplitWhitespace<'a>>;

fn expression(
    words: &mut Words<'_>,
    find: &dyn Fn(&str) -> Option<LayerIndex>,
    depth: usize,
) -> Result<Expr, String> {
    let mut left = operand(words, find, depth)?;
    let mut used: Option<String> = None;
    while let Some(op) = words.peek().and_then(|w| operator(w)) {
        words.next();
        if let Some(used) = used.replace(op.to_owned())
            && used != op
        {
            return Err(format!(
                "`{used}` and `{op}` are mixed; add brackets to say which comes first"
            ));
        }
        let right = Box::new(operand(words, find, depth)?);
        let first = Box::new(left);
        left = match op {
            "and" => Expr::And(first, right),
            "or" => Expr::Or(first, right),
            _ => Expr::Not(first, right),
        };
    }
    Ok(left)
}

fn operand(
    words: &mut Words<'_>,
    find: &dyn Fn(&str) -> Option<LayerIndex>,
    depth: usize,
) -> Result<Expr, String> {
    match words.next() {
        None => Err("a layer name is missing at the end".into()),
        Some("(") => {
            if depth == DEEPEST {
                return Err("the brackets go too deep".into());
            }
            let inner = expression(words, find, depth + 1)?;
            match words.next() {
                Some(")") => Ok(inner),
                None => Err("a closing bracket is missing".into()),
                Some(w) => Err(format!("expected `and`, `or` or `not` before {w:?}")),
            }
        }
        Some(")") => Err("a layer name is missing before a closing bracket".into()),
        Some(w) => match operator(w) {
            Some("not") => Err(
                "`not` needs a layer on each side: `poly not ndiff` is the poly that isn't over ndiff"
                    .into(),
            ),
            Some(op) => Err(format!("a layer name is missing before `{op}`")),
            None => find(w).map(Expr::Layer).ok_or_else(|| {
                format!("{w:?} is not a layer, or not one that is defined above this")
            }),
        },
    }
}

pub(crate) fn operator(word: &str) -> Option<&'static str> {
    ["and", "or", "not"]
        .into_iter()
        .find(|op| word.eq_ignore_ascii_case(op))
}
