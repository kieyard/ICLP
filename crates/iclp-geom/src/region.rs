// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Area, Coord, Point, Polygon, Rect, Transform};
use std::collections::HashMap;

/// A set of Manhattan (axis-aligned) areas, stored in a canonical form.
///
/// Internally a region is a list of vertical *slabs*: strips `x0..x1` each
/// holding sorted, disjoint `y` intervals. Adjacent slabs with identical
/// intervals are merged, so two regions covering the same area always have the
/// same representation and compare equal with `==`.
///
/// Coverage is half-open: a region built from `Rect::new(0, 0, 10, 10)`
/// contains the point (0, 0) but not (10, 10). Edges that merely touch are
/// merged, so two abutting rectangles become one connected region.
///
/// Boolean operations use a sweep over x. They are exact (integer arithmetic)
/// and currently `O(slabs × intervals)`. Hierarchical and tiled processing for
/// large designs comes with the DRC engine.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Region {
    slabs: Vec<Slab>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Slab {
    x0: Coord,
    x1: Coord,
    ys: Vec<(Coord, Coord)>,
}

impl Region {
    /// The empty region.
    pub fn new() -> Self {
        Region::default()
    }

    /// A region covering one rectangle.
    pub fn from_rect(r: Rect) -> Self {
        Region::from_rects([r])
    }

    /// The union of any number of rectangles (overlaps allowed).
    pub fn from_rects<I: IntoIterator<Item = Rect>>(rects: I) -> Self {
        let mut rects: Vec<Rect> = rects.into_iter().filter(|r| !r.is_empty()).collect();
        if rects.is_empty() {
            return Region::new();
        }
        let mut xs: Vec<Coord> = rects.iter().flat_map(|r| [r.x0, r.x1]).collect();
        xs.sort_unstable();
        xs.dedup();
        rects.sort_unstable_by_key(|r| r.x0);

        let mut next = 0;
        let mut active: Vec<Rect> = Vec::new();
        let mut slabs = Vec::with_capacity(xs.len());
        for w in xs.windows(2) {
            let (xa, xb) = (w[0], w[1]);
            while next < rects.len() && rects[next].x0 <= xa {
                active.push(rects[next]);
                next += 1;
            }
            // Every x0/x1 is in `xs`, so a rectangle still open at `xa` spans the whole slab.
            active.retain(|r| r.x1 > xa);
            let mut ys: Vec<(Coord, Coord)> = active.iter().map(|r| (r.y0, r.y1)).collect();
            merge_intervals(&mut ys);
            slabs.push(Slab { x0: xa, x1: xb, ys });
        }
        Region::canonical(slabs)
    }

    /// Even-odd fill of a Manhattan polygon. Callers must check `is_manhattan` first.
    pub(crate) fn from_manhattan_polygon(poly: &Polygon) -> Self {
        let mut xs: Vec<Coord> = poly.points().iter().map(|p| p.x).collect();
        xs.sort_unstable();
        xs.dedup();
        let horizontal: Vec<(Coord, Coord, Coord)> = poly
            .edges()
            .filter(|(a, b)| a.y == b.y && a.x != b.x)
            .map(|(a, b)| (a.x.min(b.x), a.x.max(b.x), a.y))
            .collect();
        let mut slabs = Vec::with_capacity(xs.len());
        for w in xs.windows(2) {
            let (xa, xb) = (w[0], w[1]);
            let mut crossings: Vec<Coord> = horizontal
                .iter()
                .filter(|&&(lo, hi, _)| lo <= xa && hi >= xb)
                .map(|&(_, _, y)| y)
                .collect();
            crossings.sort_unstable();
            let mut ys: Vec<(Coord, Coord)> = crossings
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[a, b]| (a, b))
                .collect();
            merge_intervals(&mut ys);
            slabs.push(Slab { x0: xa, x1: xb, ys });
        }
        Region::canonical(slabs)
    }

    fn canonical(slabs: Vec<Slab>) -> Self {
        let mut out: Vec<Slab> = Vec::with_capacity(slabs.len());
        for s in slabs {
            if s.ys.is_empty() || s.x0 == s.x1 {
                continue;
            }
            if let Some(last) = out.last_mut()
                && last.x1 == s.x0
                && last.ys == s.ys
            {
                last.x1 = s.x1;
                continue;
            }
            out.push(s);
        }
        Region { slabs: out }
    }

    /// True if the region covers no area.
    pub fn is_empty(&self) -> bool {
        self.slabs.is_empty()
    }

    /// Total area in square DBU.
    pub fn area(&self) -> Area {
        self.slabs
            .iter()
            .map(|s| {
                let h: Area = s.ys.iter().map(|&(a, b)| Area::from(b - a)).sum();
                Area::from(s.x1 - s.x0) * h
            })
            .sum()
    }

    /// Bounding box, or `None` if empty.
    pub fn bbox(&self) -> Option<Rect> {
        let first = self.slabs.first()?;
        let last = self.slabs.last()?;
        let y0 = self.slabs.iter().map(|s| s.ys[0].0).min()?;
        let y1 = self.slabs.iter().map(|s| s.ys[s.ys.len() - 1].1).max()?;
        Some(Rect::new(first.x0, y0, last.x1, y1))
    }

    /// The region as disjoint rectangles (vertical strips).
    pub fn rects(&self) -> impl Iterator<Item = Rect> + '_ {
        self.slabs.iter().flat_map(|s| {
            s.ys.iter()
                .map(move |&(y0, y1)| Rect::new(s.x0, y0, s.x1, y1))
        })
    }

    /// True if the point is covered (half-open: left/bottom edges are inside,
    /// right/top edges are outside).
    pub fn contains(&self, p: Point) -> bool {
        let i = self.slabs.partition_point(|s| s.x1 <= p.x);
        match self.slabs.get(i) {
            Some(s) if s.x0 <= p.x => s.ys.iter().any(|&(a, b)| a <= p.y && p.y < b),
            _ => false,
        }
    }

    /// Area covered by either region (OR).
    pub fn union(&self, o: &Region) -> Region {
        self.boolean(o, |a, b| a || b)
    }

    /// Area covered by both regions (AND).
    pub fn intersection(&self, o: &Region) -> Region {
        self.boolean(o, |a, b| a && b)
    }

    /// Area covered by `self` but not `o` (AND NOT).
    pub fn difference(&self, o: &Region) -> Region {
        self.boolean(o, |a, b| a && !b)
    }

    /// Area covered by exactly one of the regions (XOR).
    pub fn xor(&self, o: &Region) -> Region {
        self.boolean(o, |a, b| a != b)
    }

    fn boolean(&self, o: &Region, op: fn(bool, bool) -> bool) -> Region {
        debug_assert!(
            !op(false, false),
            "boolean ops must not cover the infinite outside"
        );
        let mut xs: Vec<Coord> = self
            .slabs
            .iter()
            .chain(&o.slabs)
            .flat_map(|s| [s.x0, s.x1])
            .collect();
        xs.sort_unstable();
        xs.dedup();
        let (mut ia, mut ib) = (0, 0);
        let mut slabs = Vec::with_capacity(xs.len());
        for w in xs.windows(2) {
            let (xa, xb) = (w[0], w[1]);
            let ya = slab_at(&self.slabs, &mut ia, xa);
            let yb = slab_at(&o.slabs, &mut ib, xa);
            slabs.push(Slab {
                x0: xa,
                x1: xb,
                ys: interval_bool(ya, yb, op),
            });
        }
        Region::canonical(slabs)
    }

    /// The region as vertical strips, left to right: each is `(x0, x1, ys)`
    /// with its covered `y` intervals sorted and separated by gaps.
    pub fn strips(&self) -> impl Iterator<Item = (Coord, Coord, &[(Coord, Coord)])> + '_ {
        self.slabs.iter().map(|s| (s.x0, s.x1, s.ys.as_slice()))
    }

    /// The region mirrored in the line `x = y`, so columns become rows.
    pub fn transposed(&self) -> Region {
        Region::from_rects(self.rects().map(|r| Rect::new(r.y0, r.x0, r.y1, r.x1)))
    }

    /// The separate pieces of the region. Pieces that share an edge are one;
    /// pieces that only touch at a corner are not joined.
    pub fn components(&self) -> Vec<Region> {
        let rects: Vec<(usize, Rect)> = self
            .slabs
            .iter()
            .enumerate()
            .flat_map(|(i, s)| {
                s.ys.iter()
                    .map(move |&(y0, y1)| (i, Rect::new(s.x0, y0, s.x1, y1)))
            })
            .collect();
        let mut parent: Vec<usize> = (0..rects.len()).collect();
        fn find(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        // Two sorted runs of intervals, one strip and the next: walk both.
        let start = |i: usize| rects.partition_point(|r| r.0 < i);
        for i in 1..self.slabs.len() {
            if self.slabs[i - 1].x1 != self.slabs[i].x0 {
                continue;
            }
            let (mut a, a_end) = (start(i - 1), start(i));
            let (mut b, b_end) = (a_end, start(i + 1));
            while a < a_end && b < b_end {
                let (ra, rb) = (rects[a].1, rects[b].1);
                if ra.y0.max(rb.y0) < ra.y1.min(rb.y1) {
                    let (fa, fb) = (find(&mut parent, a), find(&mut parent, b));
                    parent[fb.max(fa)] = fb.min(fa);
                }
                if ra.y1 <= rb.y1 {
                    a += 1;
                } else {
                    b += 1;
                }
            }
        }
        let mut order: Vec<usize> = Vec::new();
        let mut groups: std::collections::HashMap<usize, Vec<Rect>> =
            std::collections::HashMap::new();
        for (i, &(_, r)) in rects.iter().enumerate() {
            let root = find(&mut parent, i);
            groups
                .entry(root)
                .or_insert_with(|| {
                    order.push(root);
                    Vec::new()
                })
                .push(r);
        }
        order
            .iter()
            .map(|root| Region::from_rects(groups[root].iter().copied()))
            .collect()
    }

    /// The corners that stick out, each with the direction from the corner
    /// into the region as `(±1, ±1)`. A point where two pieces touch corner to
    /// corner appears twice, once for each piece. The corners that point
    /// inwards are the outward corners of the region's complement.
    pub fn convex_corners(&self) -> Vec<(Point, (i8, i8))> {
        const NONE: &[(Coord, Coord)] = &[];
        let mut out = Vec::new();
        let mut visit = |x: Coord, left: &[(Coord, Coord)], right: &[(Coord, Coord)]| {
            let mut ys: Vec<Coord> = left
                .iter()
                .chain(right)
                .flat_map(|&(a, b)| [a, b])
                .collect();
            ys.sort_unstable();
            ys.dedup();
            let above = |ivs: &[(Coord, Coord)], y| {
                let i = ivs.partition_point(|iv| iv.1 <= y);
                ivs.get(i).is_some_and(|iv| iv.0 <= y)
            };
            let below = |ivs: &[(Coord, Coord)], y| {
                let i = ivs.partition_point(|iv| iv.1 < y);
                ivs.get(i).is_some_and(|iv| iv.0 < y)
            };
            for y in ys {
                let quadrants = [
                    ((-1, -1), below(left, y)),
                    ((1, -1), below(right, y)),
                    ((-1, 1), above(left, y)),
                    ((1, 1), above(right, y)),
                ];
                let filled = quadrants.iter().filter(|q| q.1).count();
                let diagonal = filled == 2 && quadrants[0].1 == quadrants[3].1;
                if filled == 1 || diagonal {
                    for (dir, _) in quadrants.iter().filter(|q| q.1) {
                        out.push((Point::new(x, y), *dir));
                    }
                }
            }
        };
        for (i, s) in self.slabs.iter().enumerate() {
            let left = match i.checked_sub(1).map(|j| &self.slabs[j]) {
                Some(p) if p.x1 == s.x0 => &p.ys[..],
                _ => NONE,
            };
            visit(s.x0, left, &s.ys);
            if self.slabs.get(i + 1).is_none_or(|n| n.x0 != s.x1) {
                visit(s.x1, &s.ys, NONE);
            }
        }
        out
    }

    /// The edges of the region, as pairs of end points. A long edge can come in
    /// several pieces.
    pub fn outline(&self) -> Vec<(Point, Point)> {
        const NONE: &[(Coord, Coord)] = &[];
        let mut out = Vec::new();
        // Upright edges are where only one side of a line is filled.
        let mut upright = |x: Coord, left: &[(Coord, Coord)], right: &[(Coord, Coord)]| {
            let mut ends: Vec<Coord> = left
                .iter()
                .chain(right)
                .flat_map(|&(a, b)| [a, b])
                .collect();
            ends.sort_unstable();
            // Each end switches between "same on both sides" and "different".
            for &[a, b] in ends.as_chunks().0 {
                if a < b {
                    out.push((Point::new(x, a), Point::new(x, b)));
                }
            }
        };
        for (i, s) in self.slabs.iter().enumerate() {
            let left = match i.checked_sub(1).map(|j| &self.slabs[j]) {
                Some(p) if p.x1 == s.x0 => &p.ys[..],
                _ => NONE,
            };
            upright(s.x0, left, &s.ys);
            if self.slabs.get(i + 1).is_none_or(|n| n.x0 != s.x1) {
                upright(s.x1, &s.ys, NONE);
            }
        }
        for s in &self.slabs {
            for &(a, b) in &s.ys {
                for y in [a, b] {
                    out.push((Point::new(s.x0, y), Point::new(s.x1, y)));
                }
            }
        }
        out
    }

    /// The edges joined into closed loops, each listing its corners once. Holes
    /// are loops too, so fill them by the even-odd rule.
    pub fn contours(&self) -> Vec<Vec<Point>> {
        let edges = self.outline();
        let mut at: HashMap<Point, Vec<usize>> = HashMap::new();
        for (i, (a, b)) in edges.iter().enumerate() {
            at.entry(*a).or_default().push(i);
            at.entry(*b).or_default().push(i);
        }
        let mut used = vec![false; edges.len()];
        let mut out = Vec::new();
        for first in 0..edges.len() {
            if used[first] {
                continue;
            }
            let start = edges[first].0;
            let mut here = start;
            let mut points = Vec::new();
            // An even number of edges meet at every point, so this can only
            // run out back at the start.
            while let Some(i) = at.get_mut(&here).and_then(|list| {
                while let Some(i) = list.pop() {
                    if !used[i] {
                        return Some(i);
                    }
                }
                None
            }) {
                used[i] = true;
                points.push(here);
                let (a, b) = edges[i];
                here = if here == a { b } else { a };
            }
            debug_assert_eq!(here, start);
            // Leave out points along the middle of an edge.
            let n = points.len();
            let corner = |i: &usize| {
                let (a, p, b) = (points[(i + n - 1) % n], points[*i], points[(i + 1) % n]);
                !((a.x == p.x && p.x == b.x) || (a.y == p.y && p.y == b.y))
            };
            out.push((0..n).filter(corner).map(|i| points[i]).collect());
        }
        out
    }

    /// Moves the region by `d`.
    pub fn translated(&self, d: Point) -> Region {
        Region {
            slabs: self
                .slabs
                .iter()
                .map(|s| Slab {
                    x0: s.x0 + d.x,
                    x1: s.x1 + d.x,
                    ys: s.ys.iter().map(|&(a, b)| (a + d.y, b + d.y)).collect(),
                })
                .collect(),
        }
    }

    /// Applies a transform (rotation/mirror/translation).
    pub fn transformed(&self, t: &Transform) -> Region {
        Region::from_rects(self.rects().map(|r| t.apply_rect(&r)))
    }

    /// Grows (`d > 0`) or shrinks (`d < 0`) the region by `|d|` on every edge.
    ///
    /// Growing is the union of every piece expanded by `d` (a Minkowski sum
    /// with a square). Shrinking is the exact inverse operation (erosion), so
    /// features narrower than `2·|d|` disappear. DRC width and spacing checks
    /// are built on this.
    pub fn sized(&self, d: Coord) -> Region {
        match d {
            0 => self.clone(),
            d if d > 0 => Region::from_rects(self.rects().filter_map(|r| r.expanded(d))),
            d => {
                let Some(bbox) = self.bbox() else {
                    return Region::new();
                };
                let frame = bbox.expanded(-d).expect("expanding by a positive amount");
                let outside = Region::from_rect(frame).difference(self);
                self.difference(&outside.sized(-d))
            }
        }
    }
}

impl FromIterator<Rect> for Region {
    fn from_iter<I: IntoIterator<Item = Rect>>(iter: I) -> Self {
        Region::from_rects(iter)
    }
}

/// Sorts and merges overlapping or touching intervals in place.
fn merge_intervals(ivs: &mut Vec<(Coord, Coord)>) {
    ivs.retain(|&(a, b)| a < b);
    ivs.sort_unstable();
    let mut out: Vec<(Coord, Coord)> = Vec::with_capacity(ivs.len());
    for &(a, b) in ivs.iter() {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    *ivs = out;
}

/// The y intervals of the slab covering `x`, advancing `idx` monotonically.
fn slab_at<'a>(slabs: &'a [Slab], idx: &mut usize, x: Coord) -> &'a [(Coord, Coord)] {
    while *idx < slabs.len() && slabs[*idx].x1 <= x {
        *idx += 1;
    }
    match slabs.get(*idx) {
        Some(s) if s.x0 <= x => &s.ys,
        _ => &[],
    }
}

/// Combines two sorted, disjoint interval lists with a boolean operation.
fn interval_bool(
    a: &[(Coord, Coord)],
    b: &[(Coord, Coord)],
    op: fn(bool, bool) -> bool,
) -> Vec<(Coord, Coord)> {
    let mut pts: Vec<Coord> = a.iter().chain(b).flat_map(|&(l, h)| [l, h]).collect();
    pts.sort_unstable();
    pts.dedup();
    let (mut i, mut j) = (0, 0);
    let mut out: Vec<(Coord, Coord)> = Vec::new();
    for w in pts.windows(2) {
        let (p, q) = (w[0], w[1]);
        while i < a.len() && a[i].1 <= p {
            i += 1;
        }
        while j < b.len() && b[j].1 <= p {
            j += 1;
        }
        let in_a = i < a.len() && a[i].0 <= p;
        let in_b = j < b.len() && b[j].0 <= p;
        if op(in_a, in_b) {
            match out.last_mut() {
                Some(last) if last.1 == p => last.1 = q,
                _ => out.push((p, q)),
            }
        }
    }
    out
}
