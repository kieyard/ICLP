// SPDX-License-Identifier: GPL-2.0-or-later
//! Black boxes: placed cells shown as a box with their name and pins, as if
//! what is inside were of no concern.

use iclp_db::{CellId, LayerId, Library, Pin};
use iclp_geom::{Point, Rect, Transform};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

/// More boxes than this aren't followed further down.
const MOST: usize = 200_000;

/// Which cells are shown as black boxes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    /// All of them.
    pub all: bool,
    /// Cells for which it is the other way round.
    other: BTreeSet<CellId>,
}

impl Choice {
    /// Whether a cell is a black box wherever it is placed. Generated parts
    /// never are, as they stand for the transistors of the cell they are in.
    pub fn is_box(&self, lib: &Library, cell: CellId) -> bool {
        self.all != self.other.contains(&cell)
            && lib.cell(cell).is_some_and(|c| c.generated().is_none())
    }

    /// Shows or hides what is inside one cell.
    pub fn switch(&mut self, cell: CellId) {
        if !self.other.remove(&cell) {
            self.other.insert(cell);
        }
    }

    /// Shows or hides what is inside every cell.
    pub fn switch_all(&mut self) {
        self.all = !self.all;
        self.other.clear();
    }

    /// Whether nothing can be a box.
    fn is_off(&self) -> bool {
        !self.all && self.other.is_empty()
    }
}

/// What is shown of a cell.
struct Front {
    name: String,
    pins: Vec<Pin>,
}

/// One box on the canvas.
struct Placed {
    area: Rect,
    transform: Transform,
    front: usize,
}

/// The black boxes in the open cell.
#[derive(Default)]
pub struct Boxes {
    fronts: Vec<Front>,
    /// From left to right.
    placed: Vec<Placed>,
    widest: i64,
    /// What [`hides`](Self::hides) has found out.
    known: RefCell<HashMap<(LayerId, Rect), bool>>,
}

impl Boxes {
    pub fn new(lib: &Library, top: CellId, choice: &Choice) -> Self {
        let mut out = Boxes::default();
        if choice.is_off() {
            return out;
        }
        let mut fronts = HashMap::new();
        let mut areas = HashMap::new();
        out.look(
            lib,
            top,
            Transform::IDENTITY,
            choice,
            &mut fronts,
            &mut areas,
        );
        out.placed.sort_by_key(|p| p.area.x0);
        out.widest = out.placed.iter().map(|p| p.area.width()).max().unwrap_or(0);
        out
    }

    fn look(
        &mut self,
        lib: &Library,
        cell: CellId,
        t: Transform,
        choice: &Choice,
        fronts: &mut HashMap<CellId, usize>,
        areas: &mut HashMap<CellId, Option<Rect>>,
    ) {
        let Some(c) = lib.cell(cell) else { return };
        for (_, i) in c.instances() {
            let area = *areas.entry(i.cell).or_insert_with(|| lib.bbox(i.cell));
            let Some(area) = area else { continue };
            let is_box = choice.is_box(lib, i.cell);
            if !is_box
                && lib
                    .cell(i.cell)
                    .is_none_or(|c| c.instances().next().is_none())
            {
                continue;
            }
            for place in i.places() {
                if self.placed.len() >= MOST {
                    return;
                }
                let transform = t.compose(&place);
                if !is_box {
                    self.look(lib, i.cell, transform, choice, fronts, areas);
                    continue;
                }
                let front = *fronts.entry(i.cell).or_insert_with(|| {
                    self.fronts.push(Front {
                        name: lib.cell(i.cell).map_or("", |c| c.name()).to_owned(),
                        pins: lib.pins(i.cell),
                    });
                    self.fronts.len() - 1
                });
                self.placed.push(Placed {
                    area: transform.apply_rect(&area),
                    transform,
                    front,
                });
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.placed.is_empty()
    }

    /// The boxes that touch `area`: how big they are, and the cell's name.
    pub fn seen(&self, area: Rect) -> impl Iterator<Item = (Rect, &str)> {
        let near = self.near(area).filter(move |p| p.area.touches(&area));
        near.map(|p| (p.area, self.fronts[p.front].name.as_str()))
    }

    /// The names of the pins of the boxes that touch `area`, with their places.
    pub fn pins(&self, area: Rect) -> impl Iterator<Item = (Rect, &Pin, Point)> {
        let near = self.near(area).filter(move |p| p.area.touches(&area));
        near.flat_map(|p| {
            let pins = self.fronts[p.front].pins.iter();
            pins.map(|pin| (p.area, pin, p.transform.apply(pin.at)))
        })
    }

    /// What is drawn of the pins.
    pub fn metal(&self) -> Vec<(LayerId, Rect)> {
        let mut out = Vec::new();
        for p in &self.placed {
            for pin in &self.fronts[p.front].pins {
                let rects = pin.metal.iter().map(|r| p.transform.apply_rect(r));
                out.extend(rects.map(|r| (pin.layer, r)));
            }
        }
        out.sort_unstable_by_key(|(l, r)| (*l, r.x0, r.y0, r.x1, r.y1));
        // Two names on one wire.
        out.dedup();
        out
    }

    fn near(&self, area: Rect) -> impl Iterator<Item = &Placed> {
        let from = self
            .placed
            .partition_point(|p| p.area.x0 < area.x0.saturating_sub(self.widest));
        let to = area.x1;
        self.placed[from..]
            .iter()
            .take_while(move |p| p.area.x0 <= to)
    }

    fn holds(&self, r: &Rect) -> Option<&Placed> {
        self.near(*r).find(|p| p.area.contains_rect(r))
    }

    /// Whether something is inside a box, on any layer.
    pub fn covers(&self, r: &Rect) -> bool {
        self.holds(r).is_some()
    }

    /// Whether a piece of a wire is out of sight inside a box: it is neither
    /// part of a pin nor drawn over the box.
    pub fn hides(
        &self,
        lib: &Library,
        top: CellId,
        choice: &Choice,
        layer: LayerId,
        r: &Rect,
    ) -> bool {
        if self.placed.is_empty() {
            return false;
        }
        if let Some(known) = self.known.borrow().get(&(layer, *r)) {
            return *known;
        }
        let hidden = self.holds(r).is_some_and(|p| {
            let back = p.transform.inverse().apply_rect(r);
            let pins = self.fronts[p.front]
                .pins
                .iter()
                .filter(|p| p.layer == layer);
            let on_pin = pins.flat_map(|p| &p.metal).any(|m| meets(m, &back));
            let open = |c| !choice.is_box(lib, c);
            let over = || lib.query_open(top, layer, *r, &open);
            !on_pin && !over().iter().any(|f| meets(&f.shape.bbox(), r))
        });
        self.known.borrow_mut().insert((layer, *r), hidden);
        hidden
    }
}

/// Whether a wire covers part of `r`, which can also be an edge.
fn meets(wire: &Rect, r: &Rect) -> bool {
    wire.overlaps(r) || (r.is_empty() && wire.touches(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(name: &str) -> (Library, CellId) {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/");
        let path = format!("{folder}{name}.iclp");
        let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
        let top = lib.top_cells()[0];
        (lib, top)
    }

    #[test]
    fn boxes_go_down_one_level_at_a_time() {
        let (lib, top) = example("full_adder");
        let mut choice = Choice::default();
        assert!(Boxes::new(&lib, top, &choice).is_empty());
        choice.switch_all();
        let outer = Boxes::new(&lib, top, &choice);
        let placed = lib.cell(top).unwrap().instances().count();
        assert_eq!(outer.placed.len(), placed);
        // Opening one kind shows what is in it.
        let first = lib.cell(top).unwrap().instances().next().unwrap().1.cell;
        choice.switch(first);
        assert!(!choice.is_box(&lib, first));
        choice.switch(first);
        assert!(choice.is_box(&lib, first));
        choice.switch(first);
        choice.switch_all();
        assert!(choice.is_off(), "starts afresh");
    }

    #[test]
    fn only_pins_and_wires_over_a_box_can_be_seen() {
        let (lib, top) = example("full_adder");
        let mut choice = Choice::default();
        choice.switch_all();
        let boxes = Boxes::new(&lib, top, &choice);
        let everywhere = lib.bbox(top).unwrap();
        assert!(boxes.pins(everywhere).count() > boxes.placed.len());
        let hides = |layer: &str, r: &Rect| {
            boxes.hides(&lib, top, &choice, lib.find_layer(layer).unwrap(), r)
        };
        for (layer, r) in boxes.metal() {
            let layer = lib.layer_name(layer).unwrap();
            assert!(!hides(layer, &r), "{layer} {r:?} is part of a pin");
        }
        let all = |layer: &str| lib.query(top, lib.find_layer(layer).unwrap(), everywhere);
        for f in all("contact") {
            assert!(hides("contact", &f.shape.bbox()));
        }
        for f in all("metal1").iter().filter(|f| f.path.is_empty()) {
            assert!(!hides("metal1", &f.shape.bbox()), "a wire of the adder");
        }
    }
}
