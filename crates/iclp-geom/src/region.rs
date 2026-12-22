// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Area, Coord, Point, Polygon, Rect, Transform};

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
