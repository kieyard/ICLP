// SPDX-License-Identifier: GPL-2.0-or-later
use crate::DrcError;
use crate::gaps::{self, Gap};
use iclp_db::{CellId, Library};
use iclp_geom::{Area, Coord, Point, Rect, Region};
use iclp_tech::{LayerIndex, RuleCheck, Severity, Technology};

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

/// Checks `cell`, with everything inside its instances, against every rule.
pub fn check(lib: &Library, cell: CellId, tech: &Technology) -> Result<Report, DrcError> {
    if lib.dbu_per_micron() != tech.dbu_per_micron {
        return Err(DrcError::UnitsDiffer {
            design: lib.dbu_per_micron(),
            technology: tech.dbu_per_micron,
        });
    }
    let mut report = Report::default();
    let mut regions: Vec<Option<Region>> = tech
        .layers
        .iter()
        .enumerate()
        .map(|(i, layer)| match lib.find_layer(&layer.name) {
            None => Some(Region::new()),
            Some(id) => {
                let region = lib.region(cell, id).ok();
                if region.is_none() {
                    report.unchecked.push(LayerIndex(i));
                }
                region
            }
        })
        .collect();
    // Derived layers come after the drawn ones, and each only uses layers
    // before it.
    for d in &tech.derived {
        let region = d.expr.region(&|l| regions[l.0].clone());
        regions.push(region);
    }
    for (rule, r) in tech.rules.iter().enumerate() {
        let start = report.violations.len();
        // `None` means a layer the rule needs has diagonal edges.
        let _ = run(&r.check, rule, &regions, &mut report.violations);
        report.violations[start..].sort_by_key(|v| {
            let b = v.bbox();
            (b.x0, b.y0, b.x1, b.y1)
        });
    }
    Ok(report)
}

fn run(
    check: &RuleCheck,
    rule: usize,
    regions: &[Option<Region>],
    out: &mut Vec<Violation>,
) -> Option<()> {
    let get = |l: LayerIndex| regions[l.0].as_ref();
    let whole = |region: &Region, measured| Violation {
        rule,
        markers: region.rects().collect(),
        measured,
        between: None,
    };
    match check {
        RuleCheck::Width { layer, min } => {
            group(rule, gaps::narrow(get(*layer)?, *min), out);
        }
        RuleCheck::Spacing {
            layer,
            other: None,
            min,
        } => {
            group(rule, gaps::within(get(*layer)?, *min), out);
        }
        RuleCheck::Spacing {
            layer,
            other: Some(other),
            min,
        } => {
            let a = get(*layer)?;
            let b: Region = get(*other)?
                .components()
                .iter()
                .filter(|c| !c.difference(a).is_empty())
                .flat_map(|c| c.rects().collect::<Vec<_>>())
                .collect();
            separate(rule, a, &b, *min, out);
        }
        RuleCheck::Enclosure {
            inner,
            outer,
            min,
            where_overlapping,
        } => {
            let outer = get(*outer)?;
            let mut inner = get(*inner)?.clone();
            if *where_overlapping {
                inner = inner
                    .components()
                    .iter()
                    .filter(|c| !c.intersection(outer).is_empty())
                    .flat_map(|c| c.rects().collect::<Vec<_>>())
                    .collect();
            }
            let outside = gaps::outside(outer, &inner, *min);
            let mut found = Vec::new();
            separate(rule, &inner, &outside, *min, &mut found);
            out.extend(one_per_piece(found, &inner));
        }
        RuleCheck::Extension { layer, past, min } => {
            extension(rule, get(*layer)?, get(*past)?, *min, out);
        }
        RuleCheck::ExactSize { layer, size } => {
            for c in get(*layer)?.components() {
                let b = c.bbox().expect("components are never empty");
                let (w, h) = (b.width(), b.height());
                if (w, h) != (*size, *size) || c.area() != b.area() {
                    out.push(whole(&c, Some(Measured::Size(w, h))));
                }
            }
        }
        RuleCheck::Area { layer, min } => {
            for c in get(*layer)?.components() {
                if c.area() < *min {
                    out.push(whole(&c, Some(Measured::Area(c.area()))));
                }
            }
        }
        RuleCheck::Landing { layer, on } => {
            let on = on.iter().map(|l| get(*l)).collect::<Option<Vec<_>>>()?;
            for c in get(*layer)?.components() {
                let touched: Vec<&&Region> = on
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
    Some(())
}

/// Reports where `a` and `b` overlap or come closer than `min`.
fn separate(rule: usize, a: &Region, b: &Region, min: Coord, out: &mut Vec<Violation>) {
    let overlap = a.intersection(b);
    for c in overlap.components() {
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
            let point = g.from == g.to;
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
