// SPDX-License-Identifier: GPL-2.0-or-later
//! Looks up distances in a technology's design rules.

use iclp_geom::{Area, Coord, Rect};
use iclp_tech::{LayerIndex, RuleCheck, Technology};

pub struct Rules<'a>(pub &'a Technology);

impl Rules<'_> {
    /// The largest limit that `f` finds, or 0 if there is no such rule.
    fn most(&self, f: impl Fn(&RuleCheck) -> Option<Coord>) -> Coord {
        let limits = self.0.rules.iter().filter_map(|r| f(&r.check));
        limits.max().unwrap_or(0)
    }

    pub fn width(&self, l: LayerIndex) -> Coord {
        self.most(|c| match c {
            RuleCheck::Width { layer, min, .. } if *layer == l => Some(*min),
            _ => None,
        })
    }

    /// The gap needed between shapes on two layers, or on one.
    pub fn gap(&self, a: LayerIndex, b: LayerIndex) -> Coord {
        self.most(|c| match c {
            RuleCheck::Spacing {
                layer,
                other,
                min,
                wider_than: None,
                ..
            } => {
                let pair = (*layer, other.unwrap_or(*layer));
                (pair == (a, b) || pair == (b, a)).then_some(*min)
            }
            _ => None,
        })
    }

    /// How far `outer` reaches past `inner` on every side.
    pub fn around(&self, inside: LayerIndex, outside: LayerIndex) -> Coord {
        self.most(|c| match c {
            RuleCheck::Enclosure {
                inner,
                outer,
                min,
                two_sides: false,
                ..
            } if (*inner, *outer) == (inside, outside) => Some(*min),
            _ => None,
        })
    }

    /// How far `l` carries on past the edge of `beyond`.
    pub fn past(&self, l: LayerIndex, beyond: LayerIndex) -> Coord {
        self.most(|c| match c {
            RuleCheck::Extension { layer, past, min } if (*layer, *past) == (l, beyond) => {
                Some(*min)
            }
            _ => None,
        })
    }

    /// The side of a contact or via.
    pub fn hole(&self, l: LayerIndex) -> Coord {
        let exact = self.most(|c| match c {
            RuleCheck::ExactSize { layer, size } if *layer == l => Some(*size),
            _ => None,
        });
        if exact > 0 { exact } else { self.width(l) }
    }

    fn area(&self, l: LayerIndex) -> Area {
        let limits = self.0.rules.iter().filter_map(|r| match &r.check {
            RuleCheck::Area { layer, min } if *layer == l => Some(*min),
            _ => None,
        });
        limits.max().unwrap_or(0)
    }

    /// `r`, made bigger if a shape on `l` can't be that narrow or small. It
    /// gets taller rather than wider if it needs more area.
    pub fn enough(&self, l: LayerIndex, r: Rect) -> Rect {
        let min = self.width(l);
        let r = grow(r, (min - r.width()).max(0), (min - r.height()).max(0));
        let needed = self.area(l);
        if r.area() >= needed || r.width() == 0 {
            return r;
        }
        let height = (needed + Area::from(r.width()) - 1) / Area::from(r.width());
        let height = Coord::try_from(height).unwrap_or(r.height());
        grow(r, 0, height - r.height())
    }

    /// The well around `r`, which is on layer `l`.
    pub fn well(&self, well: LayerIndex, l: LayerIndex, r: Rect) -> Rect {
        self.enough(well, expand(r, self.around(l, well)))
    }
}

/// `r` with `by` more on every side.
pub fn expand(r: Rect, by: Coord) -> Rect {
    Rect::new(r.x0 - by, r.y0 - by, r.x1 + by, r.y1 + by)
}

/// `r` made wider and taller, as evenly as whole numbers allow.
fn grow(r: Rect, wider: Coord, taller: Coord) -> Rect {
    let (dx, dy) = (wider / 2, taller / 2);
    Rect::new(r.x0 - dx, r.y0 - dy, r.x1 + wider - dx, r.y1 + taller - dy)
}
