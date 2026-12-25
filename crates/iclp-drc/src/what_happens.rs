// SPDX-License-Identifier: GPL-2.0-or-later
//! What could go wrong in the factory if a problem isn't fixed, worked out
//! from the shapes around it, for the "Show me what happens" pictures.
//!
//! Each picture shows a bad day, not a typical one: the most blur, or the
//! worst alignment, that the rule is there to protect against. The amounts are
//! chosen from the rule's own distance, so a layout that just passes survives
//! and one that breaks the rule usually doesn't.

use crate::Violation;
use iclp_db::{CellId, Library};
use iclp_geom::{Coord, Point, Rect, Region};
use iclp_tech::{LayerIndex, RuleCheck, Technology};

/// A layer and its shapes in the picture.
pub type Drawn = (LayerIndex, Region);

/// What goes wrong, as time goes from 0 (as drawn) to 1.
#[derive(Debug, Clone, PartialEq)]
pub enum Story {
    /// The edges blur as the shapes are printed.
    Blur(Blur),
    /// One mask slips sideways.
    Slip(Slip),
    /// Dopant spreads sideways under the surface.
    Spread(Spread),
    /// A contact hole goes wrong, seen from the side.
    Hole(Hole),
}

/// See [`Story::Blur`].
#[derive(Debug, Clone, PartialEq)]
pub struct Blur {
    /// What was drawn.
    pub drawn: Drawn,
    /// Standard deviation of the blur, in database units.
    sigma: f64,
    /// The light at which a shape is printed.
    threshold: f64,
}

/// What a slipping mask leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Harm {
    /// The moving shape misses the layer it should be covered by.
    Misses,
    /// The moving shape touches a layer it shouldn't.
    Touches,
    /// The moving gate no longer covers the whole channel.
    Uncovers,
    /// Too little is left on one side of a gate. This is the least that has
    /// to be there.
    Shrinks(Rect),
}

/// See [`Story::Slip`].
#[derive(Debug, Clone, PartialEq)]
pub struct Slip {
    /// The layer on the mask that slips.
    pub moving: Drawn,
    /// The layer that stays.
    pub fixed: Drawn,
    /// How far it slips by the end.
    pub by: Point,
    /// The moving shapes that have the problem.
    culprit: Region,
    harm: Harm,
}

/// See [`Story::Spread`].
#[derive(Debug, Clone, PartialEq)]
pub struct Spread {
    /// The layers that spread: one or two.
    pub layers: Vec<Drawn>,
    /// How far by the end.
    by: Coord,
}

/// See [`Story::Hole`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hole {
    /// Too narrow to be etched all the way down.
    TooSmall,
    /// Too wide to be filled.
    TooBig,
    /// Nothing underneath to stop at.
    NothingBelow,
    /// On top of a transistor's gate.
    OnGate,
}

/// The whole picture.
#[derive(Debug, Clone, PartialEq)]
pub struct WhatHappens {
    /// What to animate.
    pub story: Story,
    /// The part of the design to show.
    pub view: Rect,
    /// What the factory does.
    pub cause: String,
    /// What comes of it.
    pub result: String,
    /// False if this one might just survive.
    pub fails: bool,
}

/// Cells along each side of the grid used to judge a blurred picture.
const GRID: usize = 96;

/// Whether there is a picture of what happens when a rule is broken.
pub fn has_picture(rule: usize, tech: &Technology) -> bool {
    let check = &tech.rules[rule].check;
    if matches!(
        check,
        RuleCheck::Width { along: Some(_), .. }
            | RuleCheck::EnclosedArea { .. }
            | RuleCheck::Rectangle { .. }
            | RuleCheck::Grid { .. }
    ) {
        return false;
    }
    // Implants and other masks that leave no shape of their own have no story
    // here yet.
    let (layer, others) = crate::check::involved(check);
    let seen = |l: &LayerIndex| match tech.layers.get(l.0) {
        Some(d) => {
            let hole = tech.connections.iter().any(|c| c.via == *l);
            d.wire || d.name.contains("well") || hole
        }
        None => true,
    };
    others.iter().chain([&layer]).all(seen)
}

/// Works out what could happen because of `v`. Returns `None` if the shapes
/// around it can't be used, for example because of diagonal edges.
pub fn what_happens(
    v: &Violation,
    lib: &Library,
    cell: CellId,
    tech: &Technology,
) -> Option<WhatHappens> {
    let name = |l: LayerIndex| tech.layer_name(l);
    let well = |l: LayerIndex| name(l).contains("well");
    if !has_picture(v.rule, tech) {
        return None;
    }
    let reach = match &tech.rules[v.rule].check {
        RuleCheck::Width { min, .. }
        | RuleCheck::Spacing { min, .. }
        | RuleCheck::Enclosure { min, .. }
        | RuleCheck::Extension { min, .. } => *min,
        RuleCheck::ExactSize { size, .. } => *size,
        RuleCheck::Area { min, .. } | RuleCheck::EnclosedArea { min, .. } => {
            (*min as f64).sqrt().round() as Coord
        }
        RuleCheck::Rectangle { .. } | RuleCheck::Grid { .. } | RuleCheck::Landing { .. } => {
            v.bbox().width().max(v.bbox().height())
        }
    }
    .max(1);
    let view = view(v.bbox(), reach);
    // Far enough beyond the picture that its edges look the same as if the
    // shapes went on.
    let around = view.expanded(4 * reach)?;
    let near = |l: LayerIndex| -> Option<Region> {
        tech.region(l, &|name| {
            let Some(id) = lib.find_layer(name) else {
                return Some(Region::new());
            };
            let mut rects = Vec::new();
            for f in lib.query(cell, id, around) {
                rects.extend(f.shape.to_region()?.rects());
            }
            Some(Region::from_rects(
                rects.iter().filter_map(|r| r.intersection(&around)),
            ))
        })
    };
    let tell = |story, fails, cause: String, result: String| {
        Some(WhatHappens {
            story,
            view,
            cause,
            result,
            fails,
        })
    };

    match &tech.rules[v.rule].check {
        RuleCheck::Width { along: Some(_), .. }
        | RuleCheck::EnclosedArea { .. }
        | RuleCheck::Rectangle { .. }
        | RuleCheck::Grid { .. } => None,
        RuleCheck::Width { layer, .. } | RuleCheck::Area { layer, .. } => {
            let layer = *layer;
            // With this blur, a line as wide as the rule allows gets 68% of
            // the light, and a square of the smallest area 47%.
            let is_area = matches!(tech.rules[v.rule].check, RuleCheck::Area { .. });
            let b = Blur {
                drawn: (layer, near(layer)?),
                sigma: reach as f64 / 2.0,
                threshold: if is_area { 0.46 } else { 0.67 },
            };
            let (before, after) = (b.pieces(view, 0.0), b.pieces(view, 1.0));
            let fails = after != before;
            let l = name(layer);
            let cause = if well(layer) {
                format!("Heat spreads the dopant sideways, out of the {l}.")
            } else {
                "Light blurs every edge, and a thin shape gets less of it.".into()
            };
            let mut result = match (fails, well(layer)) {
                (true, true) => {
                    format!(
                        "Too little dopant is left where the {l} is thin, so it isn't a proper well there."
                    )
                }
                (true, false) if is_area => {
                    format!("On a bad day, this little piece of {l} isn't printed at all.")
                }
                (true, false) => format!("On a bad day, the {l} breaks here."),
                (false, _) => {
                    format!("The {l} only just survives. One speck of dust would break it.")
                }
            };
            let on_diffusion = tech.layers.iter().enumerate().any(|(i, d)| {
                d.name.contains("diff")
                    && name(layer).contains("poly")
                    && near(LayerIndex(i))
                        .is_some_and(|d| v.markers.iter().any(|m| d.rects().any(|r| r.overlaps(m))))
            });
            if on_diffusion {
                result.push_str(
                    " This is a transistor's gate, so even if it prints, it's too short to switch off properly.",
                );
            }
            tell(Story::Blur(b), fails, cause, result)
        }
        RuleCheck::Spacing {
            layer, other: None, ..
        } if !well(*layer) => {
            let drawn = near(*layer)?;
            // No more blur than the shapes themselves would survive.
            let marker = v.bbox();
            let thinnest = drawn
                .components()
                .iter()
                .filter_map(Region::bbox)
                .filter(|c| c.touches(&marker))
                .map(|c| c.width().min(c.height()))
                .fold(reach, Coord::min);
            let sigma = thinnest as f64 / 2.0;
            // A little more light than reaches the middle of the narrowest
            // gap the rule allows.
            let threshold = 2.08 * (1.0 - normal(reach as f64 / 2.0 / sigma));
            let b = Blur {
                drawn: (*layer, drawn),
                sigma,
                threshold,
            };
            let fails = b.fills(v);
            let l = name(*layer);
            let result = if fails {
                "On a bad day, the gap closes. If these are two different wires, that's a short circuit.".to_owned()
            } else {
                format!(
                    "The gap in the {l} only just stays open. One speck of dust would bridge it."
                )
            };
            let cause = "Light blurs every edge, and some of it spills into the gap.";
            tell(Story::Blur(b), fails, cause.into(), result)
        }
        RuleCheck::Spacing {
            layer, other, min, ..
        } if well(*layer) || other.is_some_and(well) => {
            let mut layers = vec![(*layer, near(*layer)?)];
            if let Some(o) = other {
                layers.push((*o, near(*o)?));
            }
            let s = Spread {
                layers,
                by: (*min - 1) / 2,
            };
            let fails = !s.harm(1.0).is_empty();
            let (cause, result) = match other {
                None => (
                    format!("Heat spreads the dopant sideways, out of each {}.", name(*layer)),
                    "The two wells meet under the surface. If they're at different voltages, that's a short circuit.".to_owned(),
                ),
                Some(o) => (
                    "Each n-type area has an empty zone around it, where nothing should flow.".to_owned(),
                    format!(
                        "The zones around the {} and the {} meet, and current leaks from one to the other.",
                        name(*layer),
                        name(*o)
                    ),
                ),
            };
            tell(Story::Spread(s), fails, cause, result)
        }
        RuleCheck::Spacing {
            layer,
            other: Some(other),
            min,
            ..
        } => {
            let s = slip(
                v,
                (*other, near(*other)?),
                (*layer, near(*layer)?),
                *min,
                Harm::Touches,
            );
            let fails = !s.harm(1.0).is_empty();
            let (a, b) = (name(*other), name(*layer));
            let result = if b.contains("poly") {
                format!(
                    "The {a} touches the {b}: the transistor's gate is now joined to its source or drain."
                )
            } else {
                format!("The {a} touches the {b}: a short circuit.")
            };
            tell(Story::Slip(s), fails, slipped(a, b), result)
        }
        RuleCheck::Spacing { other: None, .. } => None,
        RuleCheck::Enclosure {
            inner, outer, min, ..
        } => {
            let s = slip(
                v,
                (*inner, near(*inner)?),
                (*outer, near(*outer)?),
                *min,
                Harm::Misses,
            );
            let fails = !s.harm(1.0).is_empty();
            let already = !s.harm(0.0).is_empty();
            let (a, b) = (name(*inner), name(*outer));
            let result = if well(*outer) {
                format!(
                    "The {a} pokes out of the {b} and touches the wafer, so current leaks away."
                )
            } else {
                format!(
                    "Part of the {a} misses the {b}. Less of it touches, so the connection is weak or broken."
                )
            };
            let cause = if already {
                format!("Part of the {a} is outside the {b} even if the masks line up perfectly.")
            } else {
                slipped(a, b)
            };
            tell(Story::Slip(s), fails, cause, result)
        }
        RuleCheck::Extension { layer, past, min } => {
            let (a, b) = (name(*layer), name(*past));
            let gate = !b.contains("poly");
            let (moving, fixed) = ((*layer, near(*layer)?), (*past, near(*past)?));
            let s = if gate {
                slip(v, moving, fixed, *min, Harm::Uncovers)
            } else {
                // Part of the rule's distance is room for a contact, not for
                // the mask to slip.
                let by = *min * 2 / 3;
                let mut s = slip(v, moving, fixed, by, Harm::Uncovers);
                s.harm = Harm::Shrinks(s.beyond_gate(&v.bbox(), *min - by));
                s
            };
            let fails = !s.harm(1.0).is_empty();
            let result = if gate {
                format!(
                    "The {a} no longer reaches right across the {b}. Current slips round the end of the gate, so the transistor can't switch off."
                )
            } else {
                format!(
                    "Hardly any {a} is left on this side of the gate, so there's no proper source or drain."
                )
            };
            tell(Story::Slip(s), fails, slipped(a, b), result)
        }
        RuleCheck::ExactSize { size, layer } => {
            let l = name(*layer);
            let b = v.bbox();
            let (hole, result) = if b.width().min(b.height()) < *size {
                (
                    Hole::TooSmall,
                    format!(
                        "The hole for the {l} is too narrow. It isn't etched all the way down, so nothing is connected."
                    ),
                )
            } else {
                (
                    Hole::TooBig,
                    format!(
                        "The hole for the {l} is too wide. The metal lines the sides but doesn't fill it, so the connection is poor."
                    ),
                )
            };
            let cause = "Etching and filling are tuned for holes of one size.";
            tell(Story::Hole(hole), true, cause.into(), result)
        }
        RuleCheck::Landing { layer, on } => {
            let l = name(*layer);
            let mut below = 0;
            for o in on {
                let o = near(*o)?;
                below += usize::from(v.markers.iter().any(|m| o.rects().any(|r| r.overlaps(m))));
            }
            let (hole, result) = if below > 1 {
                (
                    Hole::OnGate,
                    format!(
                        "The {l} goes through the thin oxide under the gate, and joins the gate to the channel."
                    ),
                )
            } else {
                (
                    Hole::NothingBelow,
                    format!(
                        "Nothing stops the etch where there's nothing under the {l}. The hole goes on down, and the metal joins the wrong things."
                    ),
                )
            };
            let cause = "A hole is etched down until it reaches something.";
            tell(Story::Hole(hole), true, cause.into(), result)
        }
    }
}

fn slipped(a: &str, b: &str) -> String {
    format!("The {a} and {b} masks are lined up separately. This time, the {a} mask slips.")
}

/// The area to show around a problem.
fn view(b: Rect, reach: Coord) -> Rect {
    let c = Point::new(b.x0 + b.width() / 2, b.y0 + b.height() / 2);
    let half = |d: Coord| (d / 2 + 5 * reach / 2).min(8 * reach);
    let (w, h) = (half(b.width()), half(b.height()));
    // Four across for three up fits the window, and shows more around it.
    let (w, h) = (w.max(h * 4 / 3), h.max(w * 3 / 4));
    Rect::new(c.x - w, c.y - h, c.x + w, c.y + h)
}

impl Blur {
    /// Which cells of an `nx` by `ny` grid over `view` are printed at time
    /// `t`, row by row from the bottom.
    pub fn printed(&self, view: Rect, nx: usize, ny: usize, t: f64) -> Vec<bool> {
        let sigma = (self.sigma * t).max(1e-3);
        let threshold = 0.5 + (self.threshold - 0.5) * t;
        let share = |a: Coord, b: Coord, from: Coord, size: Coord, n: usize| -> Vec<f64> {
            (0..n)
                .map(|i| from as f64 + size as f64 * (i as f64 + 0.5) / n as f64)
                .map(|p| normal((b as f64 - p) / sigma) - normal((a as f64 - p) / sigma))
                .collect()
        };
        let mut light = vec![0.0; nx * ny];
        for r in self.drawn.1.rects() {
            let xs = share(r.x0, r.x1, view.x0, view.width(), nx);
            let ys = share(r.y0, r.y1, view.y0, view.height(), ny);
            for (row, y) in light.chunks_mut(nx).zip(ys) {
                if y > 1e-6 {
                    for (cell, x) in row.iter_mut().zip(&xs) {
                        *cell += x * y;
                    }
                }
            }
        }
        light.into_iter().map(|l| l > threshold).collect()
    }

    /// How many separate pieces are printed.
    fn pieces(&self, view: Rect, t: f64) -> usize {
        let mut left = self.printed(view, GRID, GRID, t);
        let mut n = 0;
        for start in 0..left.len() {
            if !left[start] {
                continue;
            }
            n += 1;
            let mut todo = vec![start];
            while let Some(i) = todo.pop() {
                if !std::mem::take(&mut left[i]) {
                    continue;
                }
                let (x, y) = (i % GRID, i / GRID);
                if x > 0 {
                    todo.push(i - 1);
                }
                if x + 1 < GRID {
                    todo.push(i + 1);
                }
                if y > 0 {
                    todo.push(i - GRID);
                }
                if y + 1 < GRID {
                    todo.push(i + GRID);
                }
            }
        }
        n
    }

    /// Whether the middle of the gap itself is filled in. This also catches a
    /// notch, where the two sides were one piece to begin with.
    fn fills(&self, v: &Violation) -> bool {
        let b = v.markers[0];
        let (x, y) = ((b.x0 + b.x1) as f64 / 2.0, (b.y0 + b.y1) as f64 / 2.0);
        let share = |a: Coord, b: Coord, p: f64| {
            normal((b as f64 - p) / self.sigma) - normal((a as f64 - p) / self.sigma)
        };
        let light: f64 = self
            .drawn
            .1
            .rects()
            .map(|r| share(r.x0, r.x1, x) * share(r.y0, r.y1, y))
            .sum();
        light > self.threshold
    }
}

/// Chooses the way the mask has to slip to do harm.
fn slip(v: &Violation, moving: Drawn, fixed: Drawn, by: Coord, harm: Harm) -> Slip {
    let marker = v.bbox();
    let close = |r: &Region| r.rects().any(|r| r.touches(&marker));
    let culprit = moving
        .1
        .components()
        .into_iter()
        .filter(|c| close(c))
        .fold(Region::new(), |a, c| a.union(&c));
    let culprit = if culprit.is_empty() {
        moving.1.clone()
    } else {
        culprit
    };
    let ways = [(1, 0), (-1, 0), (0, 1), (0, -1)].map(|(x, y)| Point::new(x * by, y * by));
    let mut s = Slip {
        moving,
        fixed,
        by: ways[0],
        culprit,
        harm,
    };
    let best = match harm {
        Harm::Misses | Harm::Touches => ways.into_iter().max_by_key(|w| {
            s.by = *w;
            s.harm(1.0).area()
        }),
        // Away from the side where it is too short.
        Harm::Uncovers | Harm::Shrinks(_) => s.crossing(&marker).map(|c| {
            if marker.y0 >= c.y1 {
                ways[3]
            } else if marker.y1 <= c.y0 {
                ways[2]
            } else if marker.x0 >= c.x1 {
                ways[1]
            } else {
                ways[0]
            }
        }),
    };
    s.by = best.unwrap_or(ways[0]);
    s
}

/// How far apart two boxes are, along both axes together.
fn apart(a: &Rect, b: &Rect) -> Coord {
    (a.x0.max(b.x0) - a.x1.min(b.x1)).max(0) + (a.y0.max(b.y0) - a.y1.min(b.y1)).max(0)
}

impl Slip {
    /// The place nearest `marker` where the two layers cross.
    fn crossing(&self, marker: &Rect) -> Option<Rect> {
        let all = self.culprit.intersection(&self.fixed.1).components();
        all.iter()
            .filter_map(Region::bbox)
            .min_by_key(|c| apart(c, marker))
    }

    /// The strip of this depth beside the crossing, on the side the mask slips
    /// away from.
    fn beyond_gate(&self, marker: &Rect, depth: Coord) -> Rect {
        let c = self.crossing(marker).unwrap_or(*marker);
        match (self.by.x.signum(), self.by.y.signum()) {
            (1, _) => Rect::new(c.x0 - depth, c.y0, c.x0, c.y1),
            (-1, _) => Rect::new(c.x1, c.y0, c.x1 + depth, c.y1),
            (_, 1) => Rect::new(c.x0, c.y0 - depth, c.x1, c.y0),
            _ => Rect::new(c.x0, c.y1, c.x1, c.y1 + depth),
        }
    }
    /// How far the mask has slipped at time `t`.
    pub fn offset(&self, t: f64) -> Point {
        let part = |d: Coord| (d as f64 * t).round() as Coord;
        Point::new(part(self.by.x), part(self.by.y))
    }

    /// Where the trouble is at time `t`.
    pub fn harm(&self, t: f64) -> Region {
        let moved = self.culprit.translated(self.offset(t));
        match self.harm {
            Harm::Misses => moved.difference(&self.fixed.1),
            Harm::Touches => moved.intersection(&self.fixed.1),
            Harm::Uncovers => self.culprit.intersection(&self.fixed.1).difference(&moved),
            Harm::Shrinks(needed) => Region::from_rect(needed).difference(&moved),
        }
    }
}

impl Spread {
    /// How far each edge has spread at time `t`.
    pub fn distance(&self, t: f64) -> Coord {
        (self.by as f64 * t).round() as Coord
    }

    /// Where the spreading areas meet at time `t`.
    pub fn harm(&self, t: f64) -> Region {
        let d = self.distance(t);
        match &self.layers[..] {
            [(_, a), (_, b)] => a.sized(d).intersection(&b.sized(d)),
            // Filling the gaps narrower than twice the distance.
            [(_, a)] => a.sized(d).sized(-d).difference(a),
            _ => Region::new(),
        }
    }
}

/// The part of a normal distribution below `x`.
pub fn normal(x: f64) -> f64 {
    // Abramowitz and Stegun 26.2.17, good to 7 decimal places.
    let t = 1.0 / (1.0 + 0.231_641_9 * x.abs());
    let poly = t
        * (0.319_381_530
            + t * (-0.356_563_782
                + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    let tail = poly * (-x * x / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt();
    if x >= 0.0 { 1.0 - tail } else { tail }
}
