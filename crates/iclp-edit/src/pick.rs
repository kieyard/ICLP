// SPDX-License-Identifier: GPL-2.0-or-later
use crate::Item;
use iclp_db::{CellId, LayerId, Library, Shape};
use iclp_geom::{Area, Coord, Point, Rect, Region};

/// The bounding box of an item in its cell's coordinates. A label is a point.
pub(crate) fn item_bbox(lib: &Library, cell: CellId, item: Item) -> Option<Rect> {
    let c = lib.cell(cell)?;
    match item {
        Item::Shape(id) => c.shape(id).map(|(_, s)| s.bbox()),
        Item::Instance(id) => {
            let inst = c.instance(id)?;
            lib.bbox(inst.cell).map(|b| inst.transform.apply_rect(&b))
        }
        Item::Label(id) => c.label(id).map(|l| Rect::from_points(l.at, l.at)),
    }
}

/// How far a label reaches to each side of its point and above and below it, as
/// a multiple of the picking tolerance. Labels are the same size on screen at
/// every zoom, and so is the tolerance.
fn label_reach(text: &str) -> (Coord, Coord) {
    (text.chars().count() as Coord + 1, 2)
}

/// True if the shape covers any part of `probe`.
pub(crate) fn shape_hits(shape: &Shape, probe: &Rect) -> bool {
    match shape {
        Shape::Rect(r) => r.overlaps(probe) || (r.is_empty() && r.touches(probe)),
        other => match other.to_region() {
            Some(region) => region.intersection(&Region::from_rect(*probe)).area() > 0,
            // Diagonal edges are not supported by regions yet: use the box.
            None => other.bbox().overlaps(probe),
        },
    }
}

/// Everything in `cell` under the point `p`, best match first.
///
/// `tolerance` (in database units, normally a few pixels' worth at the
/// current zoom) makes thin wires and small contacts easy to click. Only
/// shapes on layers for which `selectable` returns true are considered;
/// instances are picked by their bounding box. Labels come before anything
/// else, as they are drawn on top. Smaller items come first, so
/// clicking on a contact inside a large metal plate picks the contact, and
/// clicking again with the next candidate lets the user reach what is
/// underneath.
pub fn pick(
    lib: &Library,
    cell: CellId,
    p: Point,
    tolerance: Coord,
    selectable: &dyn Fn(LayerId) -> bool,
) -> Vec<Item> {
    let Some(c) = lib.cell(cell) else {
        return Vec::new();
    };
    let t = tolerance.max(1);
    let probe = Rect::new(p.x - t, p.y - t, p.x + t, p.y + t);
    let mut hits: Vec<(Area, Item)> = Vec::new();
    for layer in c.layers().filter(|&l| selectable(l)) {
        for (id, shape) in c.shapes_touching(layer, probe) {
            if shape_hits(shape, &probe) {
                hits.push((shape.bbox().area(), Item::Shape(id)));
            }
        }
    }
    for (id, _) in c.instances() {
        let item = Item::Instance(id);
        if let Some(b) = item_bbox(lib, cell, item)
            && b.touches(&probe)
        {
            hits.push((b.area(), item));
        }
    }
    for (id, l) in c.labels().filter(|(_, l)| selectable(l.layer)) {
        let (w, h) = label_reach(&l.text);
        if (l.at.x - p.x).abs() <= w * t && (l.at.y - p.y).abs() <= h * t {
            hits.push((0, Item::Label(id)));
        }
    }
    hits.sort();
    hits.into_iter().map(|(_, item)| item).collect()
}

/// Everything in `cell` lying entirely inside `area` (a "window" selection
/// dragged with the select tool).
pub fn pick_in_rect(
    lib: &Library,
    cell: CellId,
    area: Rect,
    selectable: &dyn Fn(LayerId) -> bool,
) -> Vec<Item> {
    let Some(c) = lib.cell(cell) else {
        return Vec::new();
    };
    let mut items: Vec<Item> = Vec::new();
    for layer in c.layers().filter(|&l| selectable(l)) {
        items.extend(
            c.shapes_touching(layer, area)
                .filter(|(_, s)| area.contains_rect(&s.bbox()))
                .map(|(id, _)| Item::Shape(id)),
        );
    }
    for (id, _) in c.instances() {
        let item = Item::Instance(id);
        if item_bbox(lib, cell, item).is_some_and(|b| area.contains_rect(&b)) {
            items.push(item);
        }
    }
    items.extend(
        c.labels()
            .filter(|(_, l)| {
                selectable(l.layer) && area.contains_rect(&Rect::from_points(l.at, l.at))
            })
            .map(|(id, _)| Item::Label(id)),
    );
    items.sort();
    items
}
