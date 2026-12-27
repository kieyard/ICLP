// SPDX-License-Identifier: GPL-2.0-or-later
//! Looks up distances in a technology's design rules.

use iclp_geom::{Area, Coord, Rect};
use iclp_tech::{Device, Expr, LayerIndex, RuleCheck, Technology};

pub struct Rules<'a> {
    tech: &'a Technology,
    /// The wells and implants that the part is in, with what they are around.
    is_in: Vec<LayerIndex>,
    /// The ones that it isn't in.
    not_in: Vec<LayerIndex>,
}

impl<'a> Rules<'a> {
    /// For a part that could be in any well or implant.
    pub fn new(tech: &'a Technology) -> Self {
        Rules {
            tech,
            is_in: Vec::new(),
            not_in: Vec::new(),
        }
    }

    /// For a part on `layer` that is in these wells and implants, and in none of
    /// the others that transistors have. Rules about those are left out.
    pub fn within(tech: &'a Technology, layer: LayerIndex, around: &[LayerIndex]) -> Self {
        let all = tech.devices.iter();
        let mut not_in: Vec<LayerIndex> = all
            .flat_map(|d| implants(tech, d).into_iter().chain(d.well))
            .collect();
        not_in.retain(|l| !around.contains(l));
        Rules {
            tech,
            is_in: around.iter().copied().chain([layer]).collect(),
            not_in,
        }
    }

    /// Whether a rule about `named` is also about shapes on `l`. A rule can name a
    /// derived layer, such as the contacts that are on diffusion.
    fn is_about(&self, named: LayerIndex, l: LayerIndex) -> bool {
        let known = |l: LayerIndex| match (self.is_in.contains(&l), self.not_in.contains(&l)) {
            (true, _) => Some(true),
            (_, true) => Some(false),
            _ => None,
        };
        named == l
            || self.tech.inside_all(named).contains(&l)
                && self.tech.holds(named, &known) != Some(false)
    }

    /// Whether a shape inside `outer` can be in `l` for that: the same layer, or one
    /// of several that will do.
    fn is_part(&self, outer: LayerIndex, l: LayerIndex) -> bool {
        fn either(e: &Expr, l: LayerIndex) -> bool {
            match e {
                Expr::Layer(a) => *a == l,
                Expr::Or(a, b) => either(a, l) || either(b, l),
                _ => false,
            }
        }
        let derived = outer.0.checked_sub(self.tech.layers.len());
        outer == l || derived.is_some_and(|i| either(&self.tech.derived[i].expr, l))
    }

    /// The step that every corner has to be on.
    pub fn grid(&self) -> Coord {
        self.tech.grid.unwrap_or(1).max(1)
    }

    /// `v` or the next step above it.
    pub fn up(&self, v: Coord) -> Coord {
        -(-v).div_euclid(self.grid()) * self.grid()
    }

    /// Half of `v`, or up to one step less.
    pub fn half(&self, v: Coord) -> Coord {
        v.div_euclid(2 * self.grid()) * self.grid()
    }

    /// The largest limit that `f` finds, or 0 if there is no such rule.
    fn most(&self, f: impl Fn(&RuleCheck) -> Option<Coord>) -> Coord {
        let limits = self.tech.rules.iter().filter_map(|r| f(&r.check));
        limits.max().unwrap_or(0)
    }

    pub fn width(&self, l: LayerIndex) -> Coord {
        self.most(|c| match c {
            RuleCheck::Width {
                layer,
                min,
                along: None,
            } if self.is_about(*layer, l) => Some(*min),
            _ => None,
        })
    }

    /// The least length of a channel, if there is a rule for that.
    pub fn length(&self, gate: LayerIndex, diffusion: LayerIndex) -> Coord {
        self.channel(diffusion, gate)
    }

    /// The least width of a transistor, if there is a rule for that.
    pub fn channel(&self, gate: LayerIndex, diffusion: LayerIndex) -> Coord {
        self.most(|c| match c {
            RuleCheck::Width {
                layer,
                min,
                along: Some(along),
            } if *along == gate && self.is_about(*layer, diffusion) => Some(*min),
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
                let other = other.unwrap_or(*layer);
                let about = |a, b| self.is_about(*layer, a) && self.is_about(other, b);
                // A layer has to keep away from itself only if a rule says so
                // for all of it.
                let fits = match a == b {
                    true => (*layer, other) == (a, a),
                    false => about(a, b) || about(b, a),
                };
                fits.then_some(*min)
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
            } if self.is_part(*outer, outside) && self.is_about(*inner, inside) => Some(*min),
            _ => None,
        })
    }

    /// How far `outer` reaches past `inner` everywhere, and not only where `inner`
    /// crosses `crossing`.
    pub fn around_all(
        &self,
        inside: LayerIndex,
        crossing: LayerIndex,
        outside: LayerIndex,
    ) -> Coord {
        self.most(|c| match c {
            RuleCheck::Enclosure {
                inner,
                outer,
                min,
                two_sides: false,
                ..
            } if self.is_part(*outer, outside)
                && self.is_about(*inner, inside)
                && !self.tech.inside_all(*inner).contains(&crossing) =>
            {
                Some(*min)
            }
            _ => None,
        })
    }

    /// How far `outer` reaches past `inner` on two opposite sides, which can be
    /// further than on the other two.
    pub fn along(&self, inside: LayerIndex, outside: LayerIndex) -> Coord {
        let two = self.most(|c| match c {
            RuleCheck::Enclosure {
                inner,
                outer,
                min,
                two_sides: true,
                ..
            } if self.is_part(*outer, outside) && self.is_about(*inner, inside) => Some(*min),
            _ => None,
        });
        two.max(self.around(inside, outside))
    }

    /// Other layers that have to be around a hole that lands on `lower`.
    pub fn also_around(&self, hole: LayerIndex, lower: LayerIndex) -> Vec<LayerIndex> {
        let mut all: Vec<LayerIndex> = Vec::new();
        for r in &self.tech.rules {
            if let RuleCheck::Enclosure { inner, outer, .. } = &r.check
                && *inner != hole
                && self.is_about(*inner, hole)
                && self.is_about(*inner, lower)
                && *outer != lower
                && !all.contains(outer)
            {
                all.push(*outer);
            }
        }
        all
    }

    /// How far `l` carries on past the edge of `beyond`.
    pub fn past(&self, l: LayerIndex, beyond: LayerIndex) -> Coord {
        self.most(|c| match c {
            RuleCheck::Extension { layer, past, min }
                if self.is_about(*layer, l) && self.is_about(*past, beyond) =>
            {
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
        let limits = self.tech.rules.iter().filter_map(|r| match &r.check {
            RuleCheck::Area { layer, min } if *layer == l => Some(*min),
            _ => None,
        });
        limits.max().unwrap_or(0)
    }

    /// `r`, made bigger if a shape on `l` can't be that narrow or small. It
    /// gets taller rather than wider if it needs more area.
    pub fn enough(&self, l: LayerIndex, r: Rect) -> Rect {
        let min = self.width(l);
        let r = self.grow(r, (min - r.width()).max(0), (min - r.height()).max(0));
        let needed = self.area(l);
        if r.area() >= needed || r.width() == 0 {
            return r;
        }
        let height = (needed + Area::from(r.width()) - 1) / Area::from(r.width());
        let height = Coord::try_from(height).unwrap_or(r.height());
        self.grow(r, 0, self.up(height) - r.height())
    }

    /// `r` made wider and taller, as evenly as the grid allows.
    fn grow(&self, r: Rect, wider: Coord, taller: Coord) -> Rect {
        let (dx, dy) = (self.half(wider), self.half(taller));
        Rect::new(r.x0 - dx, r.y0 - dy, r.x1 + wider - dx, r.y1 + taller - dy)
    }

    /// The well or implant around `r`, which is on layer `l`.
    pub fn well(&self, well: LayerIndex, l: LayerIndex, r: Rect) -> Rect {
        self.enough(well, expand(r, self.around(l, well)))
    }
}

/// The implants that make a kind of transistor what it is, besides its well.
pub fn implants(tech: &Technology, d: &Device) -> Vec<LayerIndex> {
    let mut all = d.inside.map_or(Vec::new(), |l| tech.inside_all(l));
    all.retain(|l| Some(*l) != d.well);
    all
}

/// The implants for a tap, which is doped the same way as what it sits in. So they
/// are the ones of the other kind of transistor.
pub fn tap_implants(tech: &Technology, d: &Device) -> Vec<LayerIndex> {
    let own = implants(tech, d);
    let mut best: Option<(usize, Vec<LayerIndex>)> = None;
    for o in tech.devices.iter().filter(|o| o.channel != d.channel) {
        // The one that is most like it: a tap among transistors with thick glass
        // has that too.
        let theirs = implants(tech, o);
        let same = theirs.iter().filter(|l| own.contains(l)).count();
        if best.as_ref().is_none_or(|b| same > b.0) {
            best = Some((same, theirs));
        }
    }
    best.map_or(Vec::new(), |b| b.1)
}

/// `r` with `by` more on every side.
pub fn expand(r: Rect, by: Coord) -> Rect {
    Rect::new(r.x0 - by, r.y0 - by, r.x1 + by, r.y1 + by)
}
