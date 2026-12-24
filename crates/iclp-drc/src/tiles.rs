// SPDX-License-Identifier: GPL-2.0-or-later
//! The layout cut into square tiles, so that a check only ever looks at a small
//! part of it. That keeps the work in step with the size of the design, and
//! lets every processor core take some of it.

use iclp_db::{CellId, Library};
use iclp_geom::{Coord, Rect, Region};
use iclp_tech::{LayerIndex, Technology};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many rectangles to put in each tile. Fewer means more work at the edges
/// of tiles, and more means more work in them.
pub(crate) const PER_TILE: u32 = 150;

/// Which tile: how many there are to the left of it and below it.
pub(crate) type At = (Coord, Coord);

/// Every layer of a cell, drawn or derived, cut into tiles.
pub(crate) struct Tiles {
    side: Coord,
    /// The tiles that have something in them, with each layer's part.
    tiles: BTreeMap<At, Vec<Region>>,
    /// Layers with diagonal edges, or that depend on one.
    missing: Vec<bool>,
}

/// Connected shapes of a layer, or several that are near each other.
#[derive(Debug, Clone)]
pub(crate) struct Piece {
    pub rects: Vec<Rect>,
    pub bbox: Rect,
}

/// Tells pieces of a layer apart.
pub(crate) type Name = (Rect, Rect, usize);

impl Piece {
    /// If nothing changed around a piece and there is still one with the same
    /// name, it is the same piece.
    pub fn name(&self) -> Name {
        (self.rects[0], self.bbox, self.rects.len())
    }

    pub fn region(&self) -> Region {
        Region::from_rects(self.rects.iter().copied())
    }
}

impl Tiles {
    /// Cuts up `cell`. The second result has the drawn layers with diagonal
    /// edges, which are left out. About `per_tile` rectangles go in each tile.
    pub fn new(
        lib: &Library,
        cell: CellId,
        tech: &Technology,
        per_tile: u32,
    ) -> (Tiles, Vec<LayerIndex>) {
        let mut unchecked = Vec::new();
        let names: Vec<_> = tech.layers.iter().map(|l| &l.name).collect();
        let drawn: Vec<Option<Vec<Rect>>> = spread(&names, |name| rects(lib, cell, name));
        let all = || drawn.iter().flatten().flatten();
        let count = all().count() as i128;
        let area = all().copied().reduce(|a, b| a.union_bbox(&b));
        // A power of two, so that small changes don't move every tile.
        let mut side: Coord = 1024;
        if let Some(a) = area {
            while i128::from(side) * i128::from(side) * count < a.area() * i128::from(per_tile) {
                side *= 2;
            }
        }
        let mut parts: BTreeMap<At, Vec<(usize, Rect)>> = BTreeMap::new();
        for (l, rects) in drawn.iter().enumerate() {
            for r in rects.iter().flatten() {
                for at in under(r, side) {
                    if let Some(part) = frame(at, side).intersection(r) {
                        parts.entry(at).or_default().push((l, part));
                    }
                }
            }
        }
        let mut missing: Vec<bool> = drawn.iter().map(Option::is_none).collect();
        for (l, _) in missing.iter().enumerate().filter(|(_, m)| **m) {
            unchecked.push(LayerIndex(l));
        }
        for d in &tech.derived {
            missing.push(d.expr.layers().iter().any(|l| missing[l.0]));
        }
        let parts: Vec<_> = parts.into_iter().collect();
        let tiles = spread(&parts, |(at, rects)| {
            let of = |l| rects.iter().filter(move |r| r.0 == l).map(|r| r.1);
            let mut layers: Vec<Region> = (0..drawn.len())
                .map(|l| Region::from_rects(of(l)))
                .collect();
            // Derived layers come after the drawn ones, and each only uses
            // layers before it.
            for d in &tech.derived {
                let region = d.expr.region(&|l| Some(layers[l.0].clone()));
                layers.push(region.unwrap_or_default());
            }
            (*at, layers)
        });
        let tiles = Tiles {
            side,
            tiles: tiles.into_iter().collect(),
            missing,
        };
        (tiles, unchecked)
    }

    /// Whether a layer can be checked.
    pub fn has(&self, layer: LayerIndex) -> bool {
        !self.missing[layer.0]
    }

    /// The tiles where there is something on a layer, and those next to them, as
    /// a gap can start right on the border.
    pub fn frames(&self, layer: LayerIndex) -> Vec<Rect> {
        let used = self.tiles.iter().filter(|t| !t.1[layer.0].is_empty());
        let near = |v: Coord| v - 1..=v + 1;
        let all: BTreeSet<At> = used
            .flat_map(|(&(x, y), _)| near(x).flat_map(move |x| near(y).map(move |y| (x, y))))
            .collect();
        all.into_iter().map(|at| frame(at, self.side)).collect()
    }

    /// The tiles where a layer is not the same as in `old`. `None` if everything
    /// has to be looked at again.
    pub fn changed(&self, old: &Tiles, layer: LayerIndex) -> Option<BTreeSet<At>> {
        if self.side != old.side || self.missing != old.missing {
            return None;
        }
        let nothing = Region::new();
        let differ = |at: &&At| {
            let new = self.tiles.get(*at).map_or(&nothing, |l| &l[layer.0]);
            let old = old.tiles.get(*at).map_or(&nothing, |l| &l[layer.0]);
            new != old
        };
        let all: BTreeSet<&At> = self.tiles.keys().chain(old.tiles.keys()).collect();
        Some(all.into_iter().filter(differ).copied().collect())
    }

    /// Whether `area` is in or touches one of these tiles.
    pub fn touches(&self, area: &Rect, tiles: &BTreeSet<At>) -> bool {
        !tiles.is_empty() && tiles.iter().any(|at| frame(*at, self.side).touches(area))
    }

    /// The part of a layer that is inside `area`.
    pub fn within(&self, layer: LayerIndex, area: Rect) -> Region {
        let near = under(&area, self.side).filter_map(|at| self.tiles.get(&at));
        let rects = near.flat_map(|t| t[layer.0].rects());
        Region::from_rects(rects.filter_map(|r| r.intersection(&area)))
    }

    /// The connected shapes of a layer. Shapes that only touch at a corner are
    /// not connected.
    pub fn pieces(&self, layer: LayerIndex) -> Vec<Piece> {
        let mut rects = Vec::new();
        let mut starts = HashMap::new();
        for (at, layers) in &self.tiles {
            let start = rects.len();
            rects.extend(layers[layer.0].rects());
            starts.insert(*at, start..rects.len());
        }
        let mut groups = Groups::new(rects.len());
        for (&(x, y), own) in &starts {
            let edge = frame((x, y), self.side);
            let next = |at: At, near: &dyn Fn(&Rect) -> bool| -> Vec<usize> {
                let there = starts.get(&at).cloned().into_iter().flatten();
                there.filter(|i| near(&rects[*i])).collect()
            };
            // Shapes that carry on in the tile to the right, or the one above.
            let mut here: Vec<usize> = own.clone().collect();
            here.extend(next((x + 1, y), &|r| r.x0 == edge.x1));
            here.extend(next((x, y + 1), &|r| r.y0 == edge.y1));
            pairs(&rects, here, 0, &mut |a, b| {
                let (r, s) = (rects[a], rects[b]);
                let w = r.x1.min(s.x1) - r.x0.max(s.x0);
                let h = r.y1.min(s.y1) - r.y0.max(s.y0);
                if w + h > 0 {
                    groups.join(a, b);
                }
            });
        }
        let single = rects.iter().map(|r| Piece {
            rects: vec![*r],
            bbox: *r,
        });
        groups.merge(single)
    }

    /// Puts pieces together that are no further apart than `reach`.
    pub fn clusters(&self, pieces: &[Piece], reach: Coord) -> Vec<Piece> {
        let boxes: Vec<Rect> = pieces.iter().map(|p| p.bbox).collect();
        let mut near: BTreeMap<At, Vec<usize>> = BTreeMap::new();
        for (i, b) in boxes.iter().enumerate() {
            for at in under(&b.expanded(reach).unwrap_or(*b), self.side) {
                // Nothing is anywhere else.
                near.entry(at).or_default().push(i);
            }
        }
        let mut groups = Groups::new(boxes.len());
        for here in near.into_values() {
            pairs(&boxes, here, reach, &mut |a, b| groups.join(a, b));
        }
        groups.merge(pieces.iter().cloned())
    }
}

/// Everything on one layer. `None` if any of it has diagonal edges.
fn rects(lib: &Library, cell: CellId, layer: &str) -> Option<Vec<Rect>> {
    let (Some(id), Some(area)) = (lib.find_layer(layer), lib.bbox(cell)) else {
        return Some(Vec::new());
    };
    let mut out = Vec::new();
    for f in lib.query(cell, id, area) {
        match f.shape {
            iclp_db::Shape::Rect(r) => out.push(r),
            ref other => out.extend(other.to_region()?.rects()),
        }
    }
    out.retain(|r| !r.is_empty());
    Some(out)
}

/// The tiles that a rectangle is in or touches.
fn under(r: &Rect, side: Coord) -> impl Iterator<Item = At> + use<> {
    let r = *r;
    let xs = r.x0.div_euclid(side)..=r.x1.div_euclid(side);
    xs.flat_map(move |x| (r.y0.div_euclid(side)..=r.y1.div_euclid(side)).map(move |y| (x, y)))
}

fn frame((x, y): At, side: Coord) -> Rect {
    Rect::new(x * side, y * side, (x + 1) * side, (y + 1) * side)
}

/// Finds the pairs of rectangles that are no further apart than `reach`, both
/// across and up.
fn pairs(rects: &[Rect], mut of: Vec<usize>, reach: Coord, found: &mut dyn FnMut(usize, usize)) {
    of.sort_unstable_by_key(|i| (rects[*i].x0, *i));
    for (n, &a) in of.iter().enumerate() {
        let r = rects[a];
        let near = of[n + 1..]
            .iter()
            .take_while(|b| rects[**b].x0 <= r.x1 + reach);
        for &b in near {
            let s = rects[b];
            if s.y0 <= r.y1 + reach && r.y0 <= s.y1 + reach {
                found(a, b);
            }
        }
    }
}

/// Things that are joined to each other.
struct Groups(Vec<usize>);

impl Groups {
    fn new(count: usize) -> Self {
        Groups((0..count).collect())
    }

    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }

    /// One piece for each group, in the order of their first members.
    fn merge(mut self, pieces: impl Iterator<Item = Piece>) -> Vec<Piece> {
        let mut out: Vec<Piece> = Vec::new();
        let mut places = vec![0; self.0.len()];
        for (i, p) in pieces.enumerate() {
            let root = self.root(i);
            if root == i {
                places[i] = out.len();
                out.push(p);
            } else {
                let whole = &mut out[places[root]];
                whole.bbox = whole.bbox.union_bbox(&p.bbox);
                whole.rects.extend(p.rects);
            }
        }
        out
    }
}

/// All pieces of a layer, in some order.
#[derive(Default)]
pub(crate) struct Pieces {
    pub all: Vec<Piece>,
    pub names: HashSet<Name>,
}

impl From<Vec<Piece>> for Pieces {
    fn from(all: Vec<Piece>) -> Self {
        let names = all.iter().map(Piece::name).collect();
        Pieces { all, names }
    }
}

/// Does some work for every item, on all processor cores. The results are in
/// the order of the items.
pub(crate) fn spread<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    // Starting a thread takes longer than a few items do.
    const ENOUGH: usize = 16;
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    if cores == 1 || items.len() < ENOUGH {
        return items.iter().map(work).collect();
    }
    let step = (items.len() / (cores * 8)).max(1);
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut done = Vec::new();
        loop {
            let start = next.fetch_add(step, Ordering::Relaxed);
            if start >= items.len() {
                return done;
            }
            let end = (start + step).min(items.len());
            done.push((
                start,
                items[start..end].iter().map(&work).collect::<Vec<R>>(),
            ));
        }
    };
    let mut done = std::thread::scope(|s| {
        let threads: Vec<_> = (0..cores).map(|_| s.spawn(worker)).collect();
        let done = threads.into_iter().map(|t| match t.join() {
            Ok(d) => d,
            Err(panic) => std::panic::resume_unwind(panic),
        });
        done.flatten().collect::<Vec<_>>()
    });
    done.sort_unstable_by_key(|d| d.0);
    done.into_iter().flat_map(|d| d.1).collect()
}
