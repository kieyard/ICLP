// SPDX-License-Identifier: GPL-2.0-or-later
use crate::DrcError;
use crate::gaps::{self, Gap};
use crate::tiles::{At, Name, PER_TILE, Piece, Pieces, Tiles, spread};
use iclp_db::{CellId, Library};
use iclp_geom::{Area, Coord, Point, Rect, Region};
use iclp_tech::{LayerIndex, RuleCheck, Severity, Technology};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// A measurement, in database units (or square database units).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measured {
    /// A distance, rounded down.
    Length(Coord),
    /// The width and height of a shape.
    Size(Coord, Coord),
    /// An area.
    Area(Area),
}

/// One place that breaks a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// Which rule: an index into [`Technology::rules`].
    pub rule: usize,
    /// The areas to highlight. Never empty, but a rectangle can have zero
    /// width or height, for example where two shapes just touch.
    pub markers: Vec<Rect>,
    /// What was found. `None` when the problem isn't a distance, such as a
    /// contact with nothing underneath it.
    pub measured: Option<Measured>,
    /// The two points `measured` was taken between, for a dimension line.
    pub between: Option<(Point, Point)>,
}

impl Violation {
    /// The box around all the markers.
    pub fn bbox(&self) -> Rect {
        self.markers[1..]
            .iter()
            .fold(self.markers[0], |b, r| b.union_bbox(r))
    }
}

/// The result of checking one cell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Every violation, in the order of the technology's rules, then from
    /// left to right.
    pub violations: Vec<Violation>,
    /// Layers with diagonal edges. Rules that involve them were skipped.
    pub unchecked: Vec<LayerIndex>,
}

impl Report {
    /// True if every rule was checked and none of severity
    /// [`Severity::Error`] is broken.
    pub fn is_clean(&self, tech: &Technology) -> bool {
        self.unchecked.is_empty()
            && !self
                .violations
                .iter()
                .any(|v| tech.rules[v.rule].severity == Severity::Error)
    }
}

/// Checks `cell`, with everything inside its instances, against every rule that
/// is `checked`.
pub fn check(lib: &Library, cell: CellId, tech: &Technology) -> Result<Report, DrcError> {
    check_again(&mut Memory::default(), lib, cell, tech)
}

/// What a check found, to save work next time.
#[derive(Default)]
pub struct Memory {
    tiles: Option<Tiles>,
    /// The connected shapes of each layer, with those put together that are this
    /// close to each other.
    pieces: HashMap<(LayerIndex, Coord), Arc<Pieces>>,
    /// Those of the check before, for layers that have changed.
    old: HashMap<(LayerIndex, Coord), Arc<Pieces>>,
    found: Vec<Found>,
}

/// What broke one rule. Each has the area that was looked at to find it.
#[derive(Default)]
struct Found {
    /// The gaps in each tile, for rules about a single layer.
    gaps: Vec<(Rect, Vec<Gap>)>,
    /// The violations around each piece, for the other rules.
    whole: Vec<(Rect, Name, Vec<Violation>)>,
}

/// Like [`check`], but only looks again at what is near a change since the last
/// check with the same `memory`. The result is the same. The technology must be
/// the same each time, but the cell doesn't have to be.
pub fn check_again(
    memory: &mut Memory,
    lib: &Library,
    cell: CellId,
    tech: &Technology,
) -> Result<Report, DrcError> {
    if lib.dbu_per_micron() != tech.dbu_per_micron {
        return Err(DrcError::UnitsDiffer {
            design: lib.dbu_per_micron(),
            technology: tech.dbu_per_micron,
        });
    }
    Ok(in_tiles(memory, lib, cell, tech, PER_TILE))
}

fn in_tiles(
    memory: &mut Memory,
    lib: &Library,
    cell: CellId,
    tech: &Technology,
    per_tile: u32,
) -> Report {
    let (tiles, unchecked) = Tiles::new(lib, cell, tech, per_tile);
    let mut report = Report {
        unchecked,
        ..Report::default()
    };
    // Where each layer is different, if there is something to compare it with.
    let old = memory.tiles.take();
    let changed: Option<Vec<BTreeSet<At>>> = old.and_then(|old| {
        let layers = (0..tech.layers.len() + tech.derived.len()).map(LayerIndex);
        layers.map(|l| tiles.changed(&old, l)).collect()
    });
    match &changed {
        Some(c) => {
            let same = |(l, _): &(LayerIndex, Coord)| c[l.0].is_empty();
            let pieces = std::mem::take(&mut memory.pieces);
            (memory.pieces, memory.old) = pieces.into_iter().partition(|(k, _)| same(k));
        }
        None => *memory = Memory::default(),
    }
    memory.found.resize_with(tech.rules.len(), Found::default);
    for (rule, r) in tech.rules.iter().enumerate().filter(|r| r.1.checked) {
        let mut found = break_rule(&tiles, rule, &r.check, changed.as_deref(), memory);
        found.sort_by_key(|v| {
            let b = v.bbox();
            (b.x0, b.y0, b.x1, b.y1)
        });
        report.violations.append(&mut found);
    }
    memory.tiles = Some(tiles);
    memory.old.clear();
    report
}

/// The places that break one rule. None if a layer that the rule needs has
/// diagonal edges. `changed` has the tiles that are different on each layer
/// since the last time, or nothing if there was none.
fn break_rule(
    tiles: &Tiles,
    rule: usize,
    check: &RuleCheck,
    changed: Option<&[BTreeSet<At>]>,
    memory: &mut Memory,
) -> Vec<Violation> {
    let (layer, others) = involved(check);
    if !tiles.has(layer) || !others.iter().all(|l| tiles.has(*l)) {
        return Vec::new();
    }
    // Far enough to see everything that is too close, and that a shape cut off
    // there makes no difference.
    let reach = reach(check);
    let around = |r: Rect| r.expanded(reach).unwrap_or(r);
    let changed: Option<BTreeSet<At>> = changed.map(|c| {
        let layers = others.iter().chain([&layer]);
        layers.flat_map(|l| c[l.0].iter().copied()).collect()
    });
    let is_new = |area: &Rect| (changed.as_ref()).is_none_or(|c| tiles.touches(area, c));

    if let RuleCheck::Width {
        min, along: None, ..
    }
    | RuleCheck::Spacing {
        other: None,
        min,
        wider_than: None,
        touching: None,
        not_in_one: false,
        ..
    } = check
    {
        let mut frames = tiles.frames(layer);
        frames.retain(|f| is_new(&around(*f)));
        let gaps = spread(&frames, |tile| {
            let area = around(*tile);
            let shapes = tiles.within(layer, area);
            let gaps = match check {
                RuleCheck::Width { .. } => gaps::narrow(&shapes, *min, Some(*tile)),
                _ => gaps::within(&shapes, *min, Some(*tile)),
            };
            (area, gaps)
        });
        let known = &mut memory.found[rule].gaps;
        known.retain(|(area, _)| !is_new(area));
        known.extend(gaps.into_iter().filter(|g| !g.1.is_empty()));
        let mut out = Vec::new();
        let all = known.iter().flat_map(|g| &g.1).copied().collect();
        group(rule, all, &mut out);
        return out;
    }

    if changed.as_ref().is_some_and(BTreeSet::is_empty) {
        let found = &memory.found[rule].whole;
        return found.iter().flat_map(|f| &f.2).cloned().collect();
    }
    // Shapes near each other can be part of the same problem.
    let now = memory.pieces(tiles, layer, reach);
    // The same as now if this layer hasn't changed.
    let before = memory.old.get(&(layer, reach)).unwrap_or(&now);
    let found = &mut memory.found[rule].whole;
    found.retain(|(area, name, _)| now.names.contains(name) && !is_new(area));
    let mut pieces: Vec<&Piece> = now.all.iter().collect();
    if let RuleCheck::Area { min, .. } = check {
        // Most are large enough at first sight.
        pieces.retain(|p| p.rects.iter().all(|r| r.area() < *min));
    }
    pieces.retain(|p| is_new(&around(p.bbox)) || !before.names.contains(&p.name()));
    let new = spread(&pieces, |p| {
        let area = around(p.bbox);
        let near: Vec<Region> = others.iter().map(|l| tiles.within(*l, area)).collect();
        let mut out = Vec::new();
        judge(check, rule, &p.region(), &near, &mut out);
        (area, p.name(), out)
    });
    found.extend(new.into_iter().filter(|f| !f.2.is_empty()));
    found.iter().flat_map(|f| &f.2).cloned().collect()
}

impl Memory {
    /// The connected shapes of a layer, with those put together that are no
    /// further apart than `reach`, if it isn't 0.
    fn pieces(&mut self, tiles: &Tiles, layer: LayerIndex, reach: Coord) -> Arc<Pieces> {
        if let Some(p) = self.pieces.get(&(layer, reach)) {
            return p.clone();
        }
        let pieces = match reach {
            0 => tiles.pieces(layer),
            _ => tiles.clusters(&self.pieces(tiles, layer, 0).all, reach),
        };
        let pieces = Arc::new(Pieces::from(pieces));
        self.pieces.insert((layer, reach), pieces.clone());
        pieces
    }
}

/// The layer whose shapes a rule is about, and what it compares them with.
pub(crate) fn involved(check: &RuleCheck) -> (LayerIndex, Vec<LayerIndex>) {
    match check {
        RuleCheck::Spacing {
            layer,
            other: Some(other),
            ..
        } => (*other, vec![*layer]),
        RuleCheck::Enclosure { inner, outer, .. } => (*inner, vec![*outer]),
        RuleCheck::Extension { layer, past, .. } => (*past, vec![*layer]),
        RuleCheck::Landing { layer, on } => (*layer, on.clone()),
        RuleCheck::Width { layer, along, .. } => (*layer, along.iter().copied().collect()),
        RuleCheck::Spacing {
            layer, touching, ..
        } => (*layer, touching.iter().copied().collect()),
        RuleCheck::ExactSize { layer, .. }
        | RuleCheck::Area { layer, .. }
        | RuleCheck::EnclosedArea { layer, .. }
        | RuleCheck::Rectangle { layer }
        | RuleCheck::Grid { layer, .. } => (*layer, Vec::new()),
    }
}

/// How far from a shape a rule looks. 0 if it is only about the shape itself.
fn reach(check: &RuleCheck) -> Coord {
    match check {
        RuleCheck::Width { min, .. }
        | RuleCheck::Spacing { min, .. }
        | RuleCheck::Enclosure { min, .. }
        | RuleCheck::Extension { min, .. } => 2 * min + 2,
        RuleCheck::ExactSize { .. }
        | RuleCheck::Area { .. }
        | RuleCheck::EnclosedArea { .. }
        | RuleCheck::Rectangle { .. }
        | RuleCheck::Grid { .. }
        | RuleCheck::Landing { .. } => 0,
    }
}

/// Checks some shapes against a rule. `near` has the other layers around them,
/// both as [`involved`] gives them.
fn judge(
    check: &RuleCheck,
    rule: usize,
    shapes: &Region,
    near: &[Region],
    out: &mut Vec<Violation>,
) {
    let whole = |region: &Region, measured| Violation {
        rule,
        markers: region.rects().collect(),
        measured,
        between: None,
    };
    match check {
        RuleCheck::Width { min, along, .. } => {
            let mut found = gaps::narrow(shapes, *min, None);
            if along.is_some() {
                let along = &near[0];
                found.retain(|g| goes_on(along, g));
            }
            group(rule, found, out);
        }
        RuleCheck::Spacing {
            other: None,
            min,
            wider_than,
            touching,
            not_in_one,
            ..
        } => {
            let mut found = Vec::new();
            match wider_than {
                None => {
                    let all = shapes.components();
                    let special = |c: &Region| match touching {
                        Some(_) => !c.intersection(&near[0]).is_empty(),
                        None => true,
                    };
                    let special: Vec<bool> = all.iter().map(special).collect();
                    if special.contains(&true) && !(*not_in_one && all.len() < 2) {
                        found = gaps::within(shapes, *min, None);
                        found.retain(|g| {
                            let beside = |c: &Region| c.rects().any(|r| faces(&r, &g.area));
                            let ends = (0..all.len()).filter(|i| beside(&all[*i]));
                            let ends: Vec<usize> = ends.collect();
                            (!*not_in_one || ends.len() > 1) && ends.iter().any(|i| special[*i])
                        });
                    }
                }
                Some(limit) => {
                    let wide = wide_parts(shapes, *limit);
                    if !wide.is_empty() {
                        found = gaps::within(shapes, *min, None);
                        found.retain(|g| wide.rects().any(|w| faces(&w, &g.area)));
                    }
                }
            }
            group(rule, found, out);
        }
        RuleCheck::Spacing {
            min,
            may_cross,
            even_inside,
            ..
        } => {
            let a = &near[0];
            let b: Region = shapes
                .components()
                .iter()
                .filter(|c| *even_inside || !c.difference(a).is_empty())
                .flat_map(|c| c.rects().collect::<Vec<_>>())
                .collect();
            separate(rule, a, &b, *min, *may_cross, out);
        }
        RuleCheck::Enclosure {
            min,
            where_overlapping,
            two_sides,
            or_all_round,
            ..
        } => {
            let outer = &near[0];
            let mut inner = shapes.clone();
            if *where_overlapping {
                inner = inner
                    .components()
                    .iter()
                    .filter(|c| !c.intersection(outer).is_empty())
                    .flat_map(|c| c.rects().collect::<Vec<_>>())
                    .collect();
            }
            if *two_sides {
                out.extend(
                    inner
                        .components()
                        .iter()
                        .filter_map(|c| match or_all_round {
                            Some(d) => two_sides_or_all(rule, c, outer, *min, *d),
                            None => one_way(rule, c, outer, *min),
                        }),
                );
                return;
            }
            let outside = gaps::outside(outer, &inner, *min);
            let mut found = Vec::new();
            separate(rule, &inner, &outside, *min, false, &mut found);
            out.extend(one_per_piece(found, &inner));
        }
        RuleCheck::Extension { min, .. } => extension(rule, &near[0], shapes, *min, out),
        RuleCheck::ExactSize { size, .. } => {
            for c in shapes.components() {
                let b = c.bbox().expect("components are never empty");
                let (w, h) = (b.width(), b.height());
                if (w, h) != (*size, *size) || c.area() != b.area() {
                    out.push(whole(&c, Some(Measured::Size(w, h))));
                }
            }
        }
        RuleCheck::Area { min, .. } => {
            for c in shapes.components() {
                if c.area() < *min {
                    out.push(whole(&c, Some(Measured::Area(c.area()))));
                }
            }
        }
        RuleCheck::EnclosedArea { min, .. } => {
            for c in shapes.components() {
                let around = gaps::outside(&c, &c, 1);
                let edge = around.bbox().expect("it is larger than the shape");
                for hole in around.components() {
                    let open = hole.bbox() == Some(edge);
                    if !open && hole.area() < *min {
                        out.push(whole(&hole, Some(Measured::Area(hole.area()))));
                    }
                }
            }
        }
        RuleCheck::Rectangle { .. } => {
            for c in shapes.components() {
                let full = c.bbox().map(|b| Region::from_rect(b).area());
                if full != Some(c.area()) {
                    out.push(whole(&c, None));
                }
            }
        }
        RuleCheck::Grid { step, .. } => {
            let off = |v: Coord| v.rem_euclid(*step) != 0;
            // One mark for each shape, at its corners that are off the grid.
            for c in shapes.components() {
                let points = c.contours().into_iter().flatten();
                let markers: Vec<Rect> = points
                    .filter(|p| off(p.x) || off(p.y))
                    .map(|p| Rect::new(p.x - step, p.y - step, p.x + step, p.y + step))
                    .collect();
                if !markers.is_empty() {
                    out.push(Violation {
                        rule,
                        markers,
                        measured: None,
                        between: None,
                    });
                }
            }
        }
        RuleCheck::Landing { .. } => {
            for c in shapes.components() {
                let touched: Vec<&Region> = near
                    .iter()
                    .filter(|r| !c.intersection(r).is_empty())
                    .collect();
                let good = matches!(touched[..], [one] if c.difference(one).is_empty());
                if !good {
                    out.push(whole(&c, None));
                }
            }
        }
    }
}

/// Whether `along` covers the ground just past both ends of a gap.
fn goes_on(along: &Region, g: &Gap) -> bool {
    let (dx, dy) = ((g.to.x - g.from.x).signum(), (g.to.y - g.from.y).signum());
    let covered = |r: Rect| Region::from_rect(r).difference(along).is_empty();
    let a = g.area;
    match (dx, dy) {
        (0, _) => {
            covered(Rect::new(a.x0, a.y0 - 1, a.x1, a.y0))
                && covered(Rect::new(a.x0, a.y1, a.x1, a.y1 + 1))
        }
        (_, 0) => {
            covered(Rect::new(a.x0 - 1, a.y0, a.x0, a.y1))
                && covered(Rect::new(a.x1, a.y0, a.x1 + 1, a.y1))
        }
        _ => false,
    }
}

/// The parts of `shapes` that are wider than `limit`, both ways.
fn wide_parts(shapes: &Region, limit: Coord) -> Region {
    let large = |c: &Region| c.bbox().is_some_and(|b| b.width().min(b.height()) > limit);
    // Twice the size, so that half of `limit` is a whole number.
    let twice = |r: Rect| Rect::new(2 * r.x0, 2 * r.y0, 2 * r.x1, 2 * r.y1);
    let half = |v: Coord| v.div_euclid(2);
    shapes
        .components()
        .iter()
        .filter(|c| large(c))
        .flat_map(|c| {
            let big: Region = c.rects().map(twice).collect();
            let wide = big.sized(-limit).sized(limit);
            let back = |r: Rect| Rect::new(half(r.x0), half(r.y0), half(r.x1), half(r.y1));
            wide.rects().map(back).collect::<Vec<_>>()
        })
        .collect()
}

/// Whether a gap starts or ends at the edge of `r`, or at its corner.
fn faces(r: &Rect, gap: &Rect) -> bool {
    share_edge(r, gap) || corners(r).iter().any(|p| corners(gap).contains(p))
}

fn corners(r: &Rect) -> [Point; 4] {
    [(r.x0, r.y0), (r.x0, r.y1), (r.x1, r.y0), (r.x1, r.y1)].map(|(x, y)| Point::new(x, y))
}

/// Checks that `outer` reaches at least `min` past all of two opposite sides of one
/// shape, or at least `all_round` past every side.
fn two_sides_or_all(
    rule: usize,
    shape: &Region,
    outer: &Region,
    min: Coord,
    all_round: Coord,
) -> Option<Violation> {
    let b = shape.bbox()?;
    let far = min.max(all_round);
    // What `outer` misses beside each side, with how far away the nearest of it is.
    let look = |strip: Rect, away: &dyn Fn(Rect) -> Coord| {
        let missed = Region::from_rect(strip).difference(outer);
        let margin = missed.rects().map(away).min().unwrap_or(far);
        (margin, missed)
    };
    let left = look(Rect::new(b.x0 - far, b.y0, b.x0, b.y1), &|r| b.x0 - r.x1);
    let right = look(Rect::new(b.x1, b.y0, b.x1 + far, b.y1), &|r| r.x0 - b.x1);
    let below = look(Rect::new(b.x0, b.y0 - far, b.x1, b.y0), &|r| b.y0 - r.y1);
    let above = look(Rect::new(b.x0, b.y1, b.x1, b.y1 + far), &|r| r.y0 - b.y1);
    let (across, up) = (left.0.min(right.0), below.0.min(above.0));
    if across.max(up) >= min || across.min(up) >= all_round {
        return None;
    }
    // Show what needs the least: a side that is short of `all_round`, or a pair.
    let nearly_round = all_round - across.min(up) < min - across.max(up);
    let shows_across = (across >= up) != nearly_round;
    let (x, y) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
    let (from, to, missed) = match (shows_across, left.0 <= right.0, below.0 <= above.0) {
        (true, true, _) => (Point::new(b.x0, y), Point::new(b.x0 - across, y), left.1),
        (true, false, _) => (Point::new(b.x1, y), Point::new(b.x1 + across, y), right.1),
        (false, _, true) => (Point::new(x, b.y0), Point::new(x, b.y0 - up), below.1),
        (false, _, false) => (Point::new(x, b.y1), Point::new(x, b.y1 + up), above.1),
    };
    Some(Violation {
        rule,
        markers: missed.rects().collect(),
        measured: Some(Measured::Length(if shows_across { across } else { up })),
        between: Some((from, to)),
    })
}

/// Checks that `outer` reaches at least `min` past one shape on two opposite
/// sides. A side can be short along part of its length, so this looks at the
/// corners: where two sides meet, one of them has to be long enough.
fn one_way(rule: usize, shape: &Region, outer: &Region, min: Coord) -> Option<Violation> {
    let b = shape.bbox()?;
    let mut worst: Option<(Coord, Point, Point, Vec<Rect>)> = None;
    for (left, below) in [(true, true), (true, false), (false, true), (false, false)] {
        // The ground beside the corner on each side, and what `outer` misses.
        let x = if left { b.x0 } else { b.x1 - 1 };
        let y = if below { b.y0 } else { b.y1 - 1 };
        let beside = match left {
            true => Rect::new(b.x0 - min, y, b.x0, y + 1),
            false => Rect::new(b.x1, y, b.x1 + min, y + 1),
        };
        let under = match below {
            true => Rect::new(x, b.y0 - min, x + 1, b.y0),
            false => Rect::new(x, b.y1, x + 1, b.y1 + min),
        };
        let missed = |r: Rect| Region::from_rect(r).difference(outer).bbox();
        let (Some(across), Some(up)) = (missed(beside), missed(under)) else {
            continue;
        };
        let across = if left {
            b.x0 - across.x1
        } else {
            across.x0 - b.x1
        };
        let up = if below { b.y0 - up.y1 } else { up.y0 - b.y1 };
        let margin = across.max(up);
        if worst.as_ref().is_some_and(|w| w.0 <= margin) {
            continue;
        }
        let corner = Point::new(
            if left { b.x0 } else { b.x1 },
            if below { b.y0 } else { b.y1 },
        );
        // Show the side that needs the least.
        let (to, side) = if across >= up {
            let by = if left { -across } else { across };
            let side = match left {
                true => Rect::new(b.x0 - min, b.y0, b.x0, b.y1),
                false => Rect::new(b.x1, b.y0, b.x1 + min, b.y1),
            };
            (Point::new(corner.x + by, corner.y), side)
        } else {
            let by = if below { -up } else { up };
            let side = match below {
                true => Rect::new(b.x0, b.y0 - min, b.x1, b.y0),
                false => Rect::new(b.x0, b.y1, b.x1, b.y1 + min),
            };
            (Point::new(corner.x, corner.y + by), side)
        };
        let markers = Region::from_rect(side).difference(outer);
        worst = Some((margin, corner, to, markers.rects().collect()));
    }
    let (margin, from, to, markers) = worst?;
    Some(Violation {
        rule,
        markers,
        measured: Some(Measured::Length(margin)),
        between: Some((from, to)),
    })
}

/// Reports where `a` and `b` come closer than `min`, or overlap, unless they
/// may cross.
fn separate(
    rule: usize,
    a: &Region,
    b: &Region,
    min: Coord,
    may_cross: bool,
    out: &mut Vec<Violation>,
) {
    let overlap = a.intersection(b);
    for c in overlap.components().into_iter().filter(|_| !may_cross) {
        out.push(Violation {
            rule,
            markers: c.rects().collect(),
            measured: Some(Measured::Length(0)),
            between: None,
        });
    }
    // What is left of `a` and `b` always touches along the edge of an overlap,
    // which says nothing new, so those gaps are dropped.
    let (a, b) = if overlap.is_empty() {
        (a.clone(), b.clone())
    } else {
        (a.difference(&overlap), b.difference(&overlap))
    };
    let mut found = gaps::between(&a, &b, min);
    if !overlap.is_empty() {
        let hit: Vec<Rect> = overlap.rects().collect();
        found.retain(|g| {
            // Where they touch side by side, that isn't the crossing's doing.
            let beside = may_cross && g.area.width().max(g.area.height()) > 0;
            let point = g.from == g.to && !beside;
            !hit.iter()
                .any(|r| share_edge(r, &g.area) || point && r.touches(&g.area))
        });
    }
    group(rule, found, out);
}

/// Joins the violations around each piece of `inner`, so that a contact with
/// too little margin on three sides is one problem, not three.
fn one_per_piece(found: Vec<Violation>, inner: &Region) -> Vec<Violation> {
    if found.len() < 2 {
        return found;
    }
    let pieces = inner.components();
    let boxes: Vec<Rect> = pieces.iter().filter_map(Region::bbox).collect();
    let mut joined: std::collections::BTreeMap<usize, Violation> = Default::default();
    let mut rest = Vec::new();
    for v in found {
        let owner = (0..pieces.len()).find(|&i| {
            v.markers
                .iter()
                .any(|m| m.touches(&boxes[i]) && pieces[i].rects().any(|r| share_edge(&r, m)))
        });
        let Some(i) = owner else {
            rest.push(v);
            continue;
        };
        match joined.entry(i) {
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(v);
            }
            std::collections::btree_map::Entry::Occupied(mut e) => {
                let old = e.get_mut();
                old.markers.extend(v.markers);
                if length_of(v.measured) < length_of(old.measured) {
                    old.measured = v.measured;
                    old.between = v.between;
                }
            }
        }
    }
    rest.extend(joined.into_values());
    rest
}

fn length_of(m: Option<Measured>) -> Coord {
    match m {
        Some(Measured::Length(d)) => d,
        _ => Coord::MAX,
    }
}

/// Joins gaps that are parts of the same problem (their areas share an edge
/// or overlap) and reports each group once, with its smallest distance.
fn group(rule: usize, mut found: Vec<Gap>, out: &mut Vec<Violation>) {
    found.sort_unstable_by_key(|g| (g.area.x0, g.area.y0, g.area.x1, g.area.y1));
    let mut parent: Vec<usize> = (0..found.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut open: Vec<usize> = Vec::new();
    for i in 0..found.len() {
        let area = found[i].area;
        open.retain(|&j| found[j].area.x1 >= area.x0);
        for &j in &open {
            if share_edge(&found[j].area, &area) {
                let (a, b) = (find(&mut parent, j), find(&mut parent, i));
                parent[a.max(b)] = a.min(b);
            }
        }
        open.push(i);
    }
    let mut slots: Vec<Option<(usize, i128)>> = vec![None; found.len()];
    for (i, g) in found.iter().enumerate() {
        let root = find(&mut parent, i);
        let d = g.distance_squared();
        let (slot, best) = *slots[root].get_or_insert_with(|| {
            out.push(Violation {
                rule,
                markers: Vec::new(),
                measured: None,
                between: None,
            });
            (out.len() - 1, i128::MAX)
        });
        let v = &mut out[slot];
        v.markers.push(g.area);
        if d < best {
            v.measured = Some(Measured::Length(g.distance()));
            v.between = Some((g.from, g.to));
            slots[root] = Some((slot, d));
        }
    }
}

/// True if two rectangles overlap or touch along more than a single point.
fn share_edge(a: &Rect, b: &Rect) -> bool {
    let w = a.x1.min(b.x1) - a.x0.max(b.x0);
    let h = a.y1.min(b.y1) - a.y0.max(b.y0);
    w >= 0 && h >= 0 && (w > 0 || h > 0) || a == b
}

/// Checks that where `layer` crosses `past`, it carries on for at least `min`
/// beyond every edge it crosses, and that it does cross rather than stop.
fn extension(rule: usize, layer: &Region, past: &Region, min: Coord, out: &mut Vec<Violation>) {
    let crossing = layer.intersection(past);
    if crossing.is_empty() {
        return;
    }
    let ends: Vec<Point> = layer
        .convex_corners()
        .iter()
        .filter(|(p, _)| strictly_inside(past, *p))
        .map(|(p, _)| *p)
        .collect();
    let split = past.difference(layer).components();
    for c in crossing.components() {
        // A layer that crosses `past` cuts it into pieces on either side. If
        // there is one piece or none, and a corner of the layer lies inside
        // `past`, the layer stopped part-way.
        let stops = ends.iter().any(|&p| on_closed(&c, p))
            && split.iter().filter(|s| edge_neighbours(s, &c)).count() < 2;
        if stops {
            out.push(Violation {
                rule,
                markers: c.rects().collect(),
                measured: Some(Measured::Length(0)),
                between: None,
            });
        }
    }

    let mut found = Vec::new();
    overhang(layer, past, &crossing, min, &mut found, |r| r);
    let t = |r: &Region| r.transposed();
    overhang(&t(layer), &t(past), &t(&crossing), min, &mut found, |r| {
        Rect::new(r.y0, r.x0, r.y1, r.x1)
    });
    group(rule, found, out);
}

/// Measures how far `layer` reaches beyond the top and bottom edges of `past`.
fn overhang(
    layer: &Region,
    past: &Region,
    crossing: &Region,
    min: Coord,
    out: &mut Vec<Gap>,
    turn: fn(Rect) -> Rect,
) {
    // The marker covers what is missing: from where the layer ends to where it
    // should have reached.
    let mut push = |x0: Coord, x1: Coord, edge: Coord, end: Coord, goal: Coord| {
        let mid = x0 + (x1 - x0) / 2;
        let line = turn(Rect::new(mid, edge, mid, end));
        out.push(Gap {
            area: turn(Rect::new(x0, end, x1, goal)),
            from: line.min(),
            to: line.max(),
        });
    };
    let past_strips: Vec<_> = past.strips().collect();
    let layer_strips: Vec<_> = layer.strips().collect();
    for (cx0, cx1, cys) in crossing.strips() {
        for &(px0, px1, pys) in overlapping(&past_strips, cx0, cx1) {
            for &(lx0, lx1, lys) in overlapping(&layer_strips, cx0.max(px0), cx1.min(px1)) {
                let (x0, x1) = (cx0.max(px0).max(lx0), cx1.min(px1).min(lx1));
                for &(c0, c1) in cys {
                    // The layer's own extent here contains the crossing.
                    let Some(&(l0, l1)) = lys.iter().find(|l| l.0 <= c0 && c1 <= l.1) else {
                        continue;
                    };
                    let (starts, ends) =
                        (pys.iter().any(|p| p.0 == c0), pys.iter().any(|p| p.1 == c1));
                    // Where both layers end on the same line, blame the one
                    // that runs this way. If the layer stops at the opposite
                    // end and `past` doesn't, `past` is the one running.
                    if ends && l1 - c1 < min && !(l1 == c1 && l0 == c0 && !starts) {
                        push(x0, x1, c1, l1, c1 + min);
                    }
                    if starts && c0 - l0 < min && !(l0 == c0 && l1 == c1 && !ends) {
                        push(x0, x1, c0, l0, c0 - min);
                    }
                }
            }
        }
    }
}

type Strip<'a> = (Coord, Coord, &'a [(Coord, Coord)]);

/// The strips that overlap `x0..x1`.
fn overlapping<'a, 'b>(strips: &'b [Strip<'a>], x0: Coord, x1: Coord) -> &'b [Strip<'a>] {
    let a = strips.partition_point(|s| s.1 <= x0);
    let b = strips.partition_point(|s| s.0 < x1);
    &strips[a..b.max(a)]
}

/// The four unit squares around `p`, as offsets of their lower-left corners.
const AROUND: [(Coord, Coord); 4] = [(-1, -1), (0, -1), (-1, 0), (0, 0)];

fn strictly_inside(r: &Region, p: Point) -> bool {
    AROUND
        .iter()
        .all(|(dx, dy)| r.contains(Point::new(p.x + dx, p.y + dy)))
}

fn on_closed(r: &Region, p: Point) -> bool {
    AROUND
        .iter()
        .any(|(dx, dy)| r.contains(Point::new(p.x + dx, p.y + dy)))
}

/// True if two regions that don't overlap share part of an edge.
fn edge_neighbours(a: &Region, b: &Region) -> bool {
    a.rects().any(|r| {
        b.rects().any(|s| {
            let w = r.x1.min(s.x1) - r.x0.max(s.x0);
            let h = r.y1.min(s.y1) - r.y0.max(s.y0);
            w >= 0 && h >= 0 && w + h > 0
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_db::{Document, Shape};
    use proptest::prelude::*;

    /// A violation without how it was cut up.
    type Plain = (usize, Rect, Vec<Rect>, Option<Measured>);

    fn plain(v: &Violation) -> Plain {
        let flat = |r: &&Rect| r.is_empty();
        let mut markers: Vec<Rect> = v.markers.iter().filter(flat).copied().collect();
        markers.extend(Region::from_rects(v.markers.iter().copied()).rects());
        markers.sort_unstable_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
        markers.dedup();
        (v.rule, v.bbox(), markers, v.measured)
    }

    fn sorted(all: &[Violation]) -> Vec<Plain> {
        let mut out: Vec<Plain> = all.iter().map(plain).collect();
        out.sort_by_key(|p| (p.0, format!("{p:?}")));
        out
    }

    /// Checks a cell in one go, which is slow but leaves little to go wrong.
    fn in_one_go(lib: &Library, cell: CellId, tech: &Technology) -> Vec<Violation> {
        let mut regions: Vec<Region> = Vec::new();
        for l in &tech.layers {
            let id = lib.find_layer(&l.name);
            regions.push(id.map_or(Region::new(), |id| lib.region(cell, id).unwrap()));
        }
        for d in &tech.derived {
            let region = d.expr.region(&|l| Some(regions[l.0].clone()));
            regions.push(region.unwrap());
        }
        let mut out = Vec::new();
        for (rule, r) in tech.rules.iter().enumerate().filter(|r| r.1.checked) {
            let (layer, others) = involved(&r.check);
            let near: Vec<Region> = others.iter().map(|l| regions[l.0].clone()).collect();
            judge(&r.check, rule, &regions[layer.0], &near, &mut out);
        }
        out
    }

    fn tech() -> Technology {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/my-tech.toml");
        Technology::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// The gap starts on the border of a tile with nothing in it.
    #[test]
    fn a_gap_on_the_border_of_an_empty_tile_is_found() {
        let tech = tech();
        let mut doc = Document::new(Library::new("t", 1000));
        let mut ed = doc.edit("draw");
        let cell = ed.create_cell("top").unwrap();
        let layer = ed.layer(&tech.layers[0].name);
        for r in [Rect::new(0, 0, 800, 100), Rect::new(-500, -1100, 0, -300)] {
            ed.add_shape(cell, layer, Shape::Rect(r)).unwrap();
        }
        ed.commit();
        let found = in_tiles(&mut Memory::default(), doc.library(), cell, &tech, 1);
        let want = in_one_go(doc.library(), cell, &tech);
        assert_eq!(sorted(&found.violations), sorted(&want));
        assert!(
            want.iter()
                .any(|v| v.between == Some((Point::new(0, -300), Point::new(0, 0))))
        );
    }

    type Drawn = (usize, i64, i64, i64, i64, u8);

    /// Some shapes. A few reach across many tiles.
    fn some(most: usize) -> impl Strategy<Value = Vec<Drawn>> {
        let one = (
            0..36usize,
            -60..60i64,
            -60..60i64,
            1..14i64,
            1..14i64,
            0..6u8,
        );
        proptest::collection::vec(one, 1..most)
    }

    fn shape((_, x, y, w, h, long): Drawn, step: i64) -> Shape {
        let (w, h) = match long {
            0 => (w * 8, h),
            1 => (w, h * 8),
            _ => (w, h),
        };
        let r = Rect::new(x * step, y * step, (x + w) * step, (y + h) * step);
        Shape::Rect(r)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]
        #[test]
        fn tiles_find_the_same_as_one_go(
            shapes in some(140),
            later in proptest::collection::vec((some(4), 0..4usize), 0..4),
            per_tile in 1..30u32,
            step in prop_oneof![Just(100i64), Just(50), Just(37)],
            which in 0..3usize,
        ) {
            let real = |name| iclp_tech::bundled(name).unwrap();
            let tech = match which {
                0 => tech(),
                1 => real("sky130"),
                _ => real("gf180mcu"),
            };
            let mut doc = Document::new(Library::new("t", 1000));
            let mut ed = doc.edit("draw");
            let cell = ed.create_cell("top").unwrap();
            let layer = |l: usize| &tech.layers[l % tech.layers.len()].name;
            for s in shapes {
                let l = ed.layer(layer(s.0));
                ed.add_shape(cell, l, shape(s, step)).unwrap();
            }
            ed.commit();
            let mut memory = Memory::default();
            let mut compare = |doc: &Document| {
                let lib = doc.library();
                let found = in_tiles(&mut memory, lib, cell, &tech, per_tile).violations;
                (sorted(&found), sorted(&in_one_go(lib, cell, &tech)))
            };
            let (found, want) = compare(&doc);
            prop_assert_eq!(found, want);
            // Then with a few changes, which only looks again near those.
            for (more, fewer) in later {
                let lib = doc.library();
                let old: Vec<_> = lib.cell(cell).unwrap().shapes().map(|s| s.0).collect();
                let mut ed = doc.edit("change");
                for id in old.into_iter().step_by(17).take(fewer) {
                    ed.remove_shape(cell, id).unwrap();
                }
                for s in more {
                    let l = ed.layer(layer(s.0));
                    ed.add_shape(cell, l, shape(s, step)).unwrap();
                }
                ed.commit();
                let (found, want) = compare(&doc);
                prop_assert_eq!(found, want);
            }
        }
    }
}
