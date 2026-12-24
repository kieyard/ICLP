// SPDX-License-Identifier: GPL-2.0-or-later
//! The one measurement behind the width, spacing and enclosure checks: places
//! where two areas come closer than a limit.
//!
//! - Spacing is a gap between two shapes.
//! - Width is the same thing seen from outside: a gap in the shape's complement.
//! - Enclosure is the gap between the inner shape and everything outside the
//!   outer one.
//!
//! Distances are straight-line (Euclidean), like a ruler held between the
//! nearest points.

use iclp_geom::{Coord, Point, Rect, Region};

/// Two places closer together than the limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Gap {
    /// The space between them. Has no area when they touch or are exactly
    /// lined up corner to corner.
    pub area: Rect,
    /// The nearest points.
    pub from: Point,
    pub to: Point,
}

impl Gap {
    pub fn distance_squared(&self) -> i128 {
        let (dx, dy) = (self.to.x - self.from.x, self.to.y - self.from.y);
        i128::from(dx) * i128::from(dx) + i128::from(dy) * i128::from(dy)
    }

    /// Straight-line distance, rounded down.
    pub fn distance(&self) -> Coord {
        Coord::try_from(self.distance_squared().isqrt()).unwrap_or(Coord::MAX)
    }

    fn transposed(self) -> Gap {
        let t = |p: Point| Point::new(p.y, p.x);
        let r = self.area;
        Gap {
            area: Rect::new(r.y0, r.x0, r.y1, r.x1),
            from: t(self.from),
            to: t(self.to),
        }
    }
}

/// Gaps narrower than `min` inside one region, notches included. With `tile`,
/// only those that start in it, and cut off at its sides, so that several tiles
/// next to each other find each gap once.
pub(crate) fn within(a: &Region, min: Coord, tile: Option<Rect>) -> Vec<Gap> {
    let mut out = Vec::new();
    vertical_within(a, min, &mut out);
    cut(&mut out, tile);
    let mut turned = Vec::new();
    vertical_within(&a.transposed(), min, &mut turned);
    cut(&mut turned, tile.map(|t| Rect::new(t.y0, t.x0, t.y1, t.x1)));
    out.extend(turned.into_iter().map(Gap::transposed));
    let corners = a.convex_corners();
    // Looking only from shapes on the left finds each pair once, not twice.
    let left: Vec<Corner> = corners.iter().filter(|c| c.1.0 < 0).copied().collect();
    let facing = out.len();
    corner_gaps(&left, &corners, min, &mut out);
    if let Some(t) = tile {
        let mut i = 0;
        out.retain(|g| {
            i += 1;
            let p = g.from;
            let inside = t.x0 <= p.x && p.x < t.x1 && t.y0 <= p.y && p.y < t.y1;
            i <= facing || inside
        });
    }
    out
}

/// Keeps the part of each gap between a lower and an upper edge that belongs to
/// a tile.
fn cut(gaps: &mut Vec<Gap>, tile: Option<Rect>) {
    let Some(t) = tile else { return };
    gaps.retain_mut(|g| {
        let (x0, x1) = (g.area.x0.max(t.x0), g.area.x1.min(t.x1));
        if x0 >= x1 || g.area.y0 < t.y0 || g.area.y0 >= t.y1 {
            return false;
        }
        let x = x0 + (x1 - x0) / 2;
        g.area = Rect::new(x0, g.area.y0, x1, g.area.y1);
        (g.from.x, g.to.x) = (x, x);
        true
    });
}

/// Places where `a` is narrower than `min`.
pub(crate) fn narrow(a: &Region, min: Coord, tile: Option<Rect>) -> Vec<Gap> {
    let mut gaps = within(&outside(a, a, min), min, tile);
    // Two pieces touching only at a corner aren't joined there, so that is
    // zero spacing (which `within` reports), not zero width.
    gaps.retain(|g| g.from != g.to);
    gaps
}

/// Places where `a` and `b`, which must not overlap, are closer than `min`.
pub(crate) fn between(a: &Region, b: &Region, min: Coord) -> Vec<Gap> {
    let mut out = Vec::new();
    vertical_between(a, b, min, &mut out);
    let mut turned = Vec::new();
    vertical_between(&a.transposed(), &b.transposed(), min, &mut turned);
    out.extend(turned.into_iter().map(Gap::transposed));
    corner_gaps(&a.convex_corners(), &b.convex_corners(), min, &mut out);
    out
}

/// Everything not covered by `a`, within a frame comfortably larger than both
/// `a` and `around`.
pub(crate) fn outside(a: &Region, around: &Region, min: Coord) -> Region {
    let Some(bbox) = (match (a.bbox(), around.bbox()) {
        (Some(p), Some(q)) => Some(p.union_bbox(&q)),
        (p, q) => p.or(q),
    }) else {
        return Region::new();
    };
    let frame = bbox
        .expanded(2 * min + 2)
        .expect("growing a rectangle always works");
    Region::from_rect(frame).difference(a)
}

/// Gaps between edges that face each other up and down.
fn vertical_within(a: &Region, min: Coord, out: &mut Vec<Gap>) {
    for (x0, x1, ys) in a.strips() {
        for w in ys.windows(2) {
            push_facing(x0, x1, w[0].1, w[1].0, min, out);
        }
    }
    join(out);
}

fn vertical_between(a: &Region, b: &Region, min: Coord, out: &mut Vec<Gap>) {
    let sa: Vec<_> = a.strips().collect();
    let sb: Vec<_> = b.strips().collect();
    let (mut i, mut j) = (0, 0);
    let mut merged: Vec<(Coord, Coord, bool)> = Vec::new();
    while i < sa.len() && j < sb.len() {
        let (x0, x1) = (sa[i].0.max(sb[j].0), sa[i].1.min(sb[j].1));
        if x0 < x1 {
            merged.clear();
            merged.extend(sa[i].2.iter().map(|&(p, q)| (p, q, true)));
            merged.extend(sb[j].2.iter().map(|&(p, q)| (p, q, false)));
            merged.sort_unstable();
            for w in merged.windows(2) {
                if w[0].2 != w[1].2 {
                    push_facing(x0, x1, w[0].1, w[1].0, min, out);
                }
            }
        }
        if sa[i].1 <= sb[j].1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    join(out);
}

/// Puts gaps back together that were only cut up because something ends there
/// elsewhere, however far up or down.
fn join(gaps: &mut Vec<Gap>) {
    gaps.sort_unstable_by_key(|g| (g.area.y0, g.area.y1, g.area.x0));
    gaps.dedup_by(|next, g| {
        let (a, b) = (g.area, next.area);
        let same = (a.y0, a.y1, a.x1) == (b.y0, b.y1, b.x0);
        if same {
            let x = a.x0 + (b.x1 - a.x0) / 2;
            g.area = Rect::new(a.x0, a.y0, b.x1, a.y1);
            (g.from.x, g.to.x) = (x, x);
        }
        same
    });
}

fn push_facing(x0: Coord, x1: Coord, y0: Coord, y1: Coord, min: Coord, out: &mut Vec<Gap>) {
    if (0..min).contains(&(y1 - y0)) {
        let x = x0 + (x1 - x0) / 2;
        out.push(Gap {
            area: Rect::new(x0, y0, x1, y1),
            from: Point::new(x, y0),
            to: Point::new(x, y1),
        });
    }
}

type Corner = (Point, (i8, i8));

/// Gaps between corners that point towards each other diagonally. Corners
/// whose edges overlap sideways are found as facing edges instead.
fn corner_gaps(a: &[Corner], b: &[Corner], min: Coord, out: &mut Vec<Gap>) {
    let mut b: Vec<Corner> = b.to_vec();
    b.sort_unstable_by_key(|c| (c.0.x, c.0.y));
    let limit = i128::from(min) * i128::from(min);
    for &(p, dir) in a {
        let first = b.partition_point(|c| c.0.x <= p.x - min);
        for &(q, qdir) in b[first..].iter().take_while(|c| c.0.x < p.x + min) {
            if qdir != (-dir.0, -dir.1) {
                continue;
            }
            // From p, q must lie on the side away from p's own shape.
            let (dx, dy) = (q.x - p.x, q.y - p.y);
            if dx * Coord::from(dir.0) > 0 || dy * Coord::from(dir.1) > 0 {
                continue;
            }
            let gap = Gap {
                area: Rect::new(p.x, p.y, q.x, q.y),
                from: p,
                to: q,
            };
            if gap.distance_squared() < limit {
                out.push(gap);
            }
        }
    }
}
