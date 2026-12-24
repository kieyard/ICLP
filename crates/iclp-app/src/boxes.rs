// SPDX-License-Identifier: GPL-2.0-or-later
//! Black boxes: placed cells shown as a box with their name and pins, as if
//! what is inside were of no concern.

use iclp_db::{CellId, LayerId, Library, Pin};
use iclp_geom::{Point, Rect, Region, Transform};
use iclp_tech::Technology;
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
    pins: Vec<Mark>,
}

/// A pin, and the part of it that is drawn.
struct Mark {
    pin: Pin,
    shape: Option<Rect>,
    rail: bool,
}

/// A pin of a box on the canvas.
pub struct Seen<'a> {
    pub pin: &'a Pin,
    /// Where its label is.
    pub at: Point,
    /// The box it belongs to.
    pub area: Rect,
    /// What is drawn of it: a square, or a strip if it is a rail. Nothing if
    /// there is nothing under the label.
    pub shape: Option<Rect>,
    /// Whether it is a supply, such as VDD.
    pub rail: bool,
    transform: Transform,
}

impl Seen<'_> {
    /// Everywhere a wire on its layer could join it.
    pub fn metal(&self) -> impl Iterator<Item = Rect> {
        let metal = self.pin.metal.iter();
        metal.map(|r| self.transform.apply_rect(r))
    }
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
}

impl Boxes {
    pub fn new(lib: &Library, top: CellId, choice: &Choice, tech: &Technology) -> Self {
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
        for mark in out.fronts.iter_mut().flat_map(|f| &mut f.pins) {
            let mut supplies = tech.devices.iter().map(|d| &d.body);
            mark.rail = supplies.any(|s| s.eq_ignore_ascii_case(&mark.pin.name));
            mark.shape = match mark.rail {
                true => strip(&mark.pin),
                false => square(&mark.pin),
            };
        }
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
                        pins: (lib.pins(i.cell).into_iter())
                            .map(|pin| Mark {
                                pin,
                                shape: None,
                                rail: false,
                            })
                            .collect(),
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

    /// The pins of the boxes that touch `area`.
    pub fn pins(&self, area: Rect) -> impl Iterator<Item = Seen<'_>> {
        let near = self.near(area).filter(move |p| p.area.touches(&area));
        near.flat_map(|p| {
            let marks = self.fronts[p.front].pins.iter();
            marks.map(|m| Seen {
                pin: &m.pin,
                at: p.transform.apply(m.pin.at),
                area: p.area,
                shape: m.shape.map(|r| p.transform.apply_rect(&r)),
                rail: m.rail,
                transform: p.transform,
            })
        })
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
}

/// The part of a wire that is not inside a black box.
pub fn outside(
    lib: &Library,
    top: CellId,
    choice: &Choice,
    layer: LayerId,
    wire: &Region,
) -> Region {
    let Some(area) = wire.bbox() else {
        return Region::new();
    };
    let open = |c| !choice.is_box(lib, c);
    let mut drawn = Vec::new();
    for f in lib.query_open(top, layer, area, &open) {
        match f.shape.to_region() {
            Some(r) => drawn.extend(r.rects()),
            None => drawn.push(f.shape.bbox()),
        }
    }
    wire.intersection(&Region::from_rects(drawn))
}

/// The widest places on a pin's metal that hold its label: one going across and
/// one going up.
fn around(pin: &Pin) -> [Option<Rect>; 2] {
    let metal = Region::from_rects(pin.metal.iter().copied());
    let across = |r: &Region, p: Point| {
        r.rects()
            .find(|r| r.contains_rect(&Rect::from_points(p, p)))
    };
    // Region rectangles go as far across as they can.
    let wide = across(&metal, pin.at);
    let turned = Point::new(pin.at.y, pin.at.x);
    let tall = across(&metal.transposed(), turned);
    [wide, tall.map(|r| Rect::new(r.y0, r.x0, r.y1, r.x1))]
}

/// A square around a pin's label, as wide as the wire there.
fn square(pin: &Pin) -> Option<Rect> {
    let room = |r: &Rect| r.width().min(r.height());
    let r = around(pin).into_iter().flatten().max_by_key(room)?;
    let side = room(&r);
    let x = (pin.at.x - side / 2).clamp(r.x0, r.x1 - side);
    let y = (pin.at.y - side / 2).clamp(r.y0, r.y1 - side);
    Some(Rect::new(x, y, x + side, y + side))
}

/// The rail that a supply's label is on, without what branches off it.
fn strip(pin: &Pin) -> Option<Rect> {
    let long = |r: &Rect| r.width().max(r.height());
    around(pin).into_iter().flatten().max_by_key(long)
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
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let mut choice = Choice::default();
        assert!(Boxes::new(&lib, top, &choice, &tech).is_empty());
        choice.switch_all();
        let outer = Boxes::new(&lib, top, &choice, &tech);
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
    fn pins_are_squares_and_supplies_are_strips() {
        let (lib, top) = example("full_adder");
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let mut choice = Choice::default();
        choice.switch_all();
        let boxes = Boxes::new(&lib, top, &choice, &tech);
        let everywhere = lib.bbox(top).unwrap();
        let mut rails = 0;
        for p in boxes.pins(everywhere) {
            let shape = p.shape.unwrap();
            assert!(
                p.area.contains_rect(&shape) && shape.contains_rect(&Rect::from_points(p.at, p.at))
            );
            assert_eq!(p.rail, ["VDD", "GND"].contains(&&*p.pin.name));
            if p.rail {
                rails += 1;
                assert_eq!((shape.width(), shape.height()), (p.area.width(), 400));
            } else {
                assert_eq!(shape.width(), shape.height());
            }
        }
        assert_eq!(rails, 2 * boxes.placed.len());
    }

    #[test]
    fn only_wires_over_a_box_can_be_seen() {
        let (lib, top) = example("full_adder");
        let mut choice = Choice::default();
        choice.switch_all();
        let seen = |name: &str| {
            let layer = lib.find_layer(name).unwrap();
            let all = lib.region(top, layer).unwrap();
            outside(&lib, top, &choice, layer, &all)
        };
        assert!(seen("contact").is_empty());
        let own = lib.cell(top).unwrap().shapes();
        let metal2 = lib.find_layer("metal2").unwrap();
        let own = own.filter(|(_, l, _)| *l == metal2);
        let own = Region::from_rects(own.map(|(_, _, s)| s.bbox()));
        assert_eq!(seen("metal2"), own);
    }
}
