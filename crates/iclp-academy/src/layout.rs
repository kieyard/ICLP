// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_db::{
    Array, CellId, Document, Instance, Label, Library, Schematic, SchematicPart, Segment, Shape,
    Symbol,
};
use iclp_geom::{Coord, Orientation, Point, Rect, Transform};
use iclp_tech::Technology;

/// What is on the canvas in a lesson, in database units.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    /// Rectangles, by layer name.
    pub shapes: Vec<(String, Rect)>,
    /// Names of wires.
    pub labels: Vec<Name>,
    /// Cells placed in it.
    pub placed: Vec<Placed>,
    /// Cells that the design has, for the learner to place. They are left out
    /// of the drawing.
    pub spare: Vec<(String, Layout)>,
    /// The symbols of the schematic.
    pub signs: Vec<Sign>,
    /// The wires of the schematic.
    pub wires: Vec<Segment>,
}

/// A symbol in the schematic of a lesson.
#[derive(Debug, Clone, PartialEq)]
pub enum Sign {
    /// A transistor, a pin or a name.
    Plain(SchematicPart),
    /// A cell that is placed or spare, by name, and how many of them.
    Cell(String, Transform, u32),
}

/// The name of a wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    /// The name.
    pub text: String,
    /// The layer of the wire.
    pub layer: String,
    /// Where it is.
    pub at: Point,
}

/// A gate from an earlier lesson, used as one piece.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// The cell's name.
    pub cell: String,
    /// What is in it.
    pub inside: Layout,
    /// Where the cell's own origin goes: its lower left corner, unless it is
    /// turned.
    pub at: Point,
    /// Which way round it is.
    pub turn: Orientation,
    /// More copies of it, if there are.
    pub array: Option<Array>,
}

impl Placed {
    /// How the cell's own coordinates become those of the canvas.
    fn transform(&self) -> Transform {
        Transform::new(self.turn, self.at)
    }

    /// Where the origin of every copy goes.
    fn copies(&self) -> impl Iterator<Item = Transform> {
        let count = self.array.map_or(1, |a| a.len());
        let (columns, pitch) = self
            .array
            .map_or((1, Point::new(0, 0)), |a| (a.columns as usize, a.pitch));
        (0..count).map(move |i| {
            let (c, r) = ((i % columns) as Coord, (i / columns) as Coord);
            let at = Point::new(self.at.x + c * pitch.x, self.at.y + r * pitch.y);
            Transform::new(self.turn, at)
        })
    }
}

impl Layout {
    /// The box around everything.
    pub fn bbox(&self) -> Option<Rect> {
        let shapes = self.shapes.iter().map(|(_, r)| *r);
        let placed = self.placed.iter().flat_map(|p| {
            let inside = p.inside.bbox();
            let copies = p.copies();
            copies.filter_map(move |c| Some(c.apply_rect(&inside?)))
        });
        shapes.chain(placed).reduce(|a, b| a.union_bbox(&b))
    }

    /// All rectangles, with those in the cells placed in it.
    pub fn flat_shapes(&self) -> Vec<(String, Rect)> {
        let mut out = self.shapes.clone();
        for p in &self.placed {
            let inside = p.inside.flat_shapes();
            for to in p.copies() {
                let copy = inside.iter();
                out.extend(copy.map(|(layer, r)| (layer.clone(), to.apply_rect(r))));
            }
        }
        out
    }

    /// Draws it, as a design of its own. The cell has the name `lesson`.
    pub fn to_library(&self, tech: &Technology) -> (Library, CellId) {
        let mut doc = Document::new(Library::new("lesson", tech.dbu_per_micron));
        let cell = self.draw(&mut doc, "lesson", tech);
        (doc.into_library(), cell)
    }

    fn draw(&self, doc: &mut Document, name: &str, tech: &Technology) -> CellId {
        // Cells that are used go first, each only once.
        let mut one = |name: &str, inside: &Layout| match doc.library().find_cell(name) {
            Some(id) => id,
            None => inside.draw(doc, name, tech),
        };
        let placed = self.placed.iter();
        let inside: Vec<CellId> = placed.map(|p| one(&p.cell, &p.inside)).collect();
        for (name, inside) in &self.spare {
            one(name, inside);
        }
        let lib = doc.library();
        let parts = self.signs.iter().filter_map(|s| match s {
            Sign::Plain(p) => Some(p.clone()),
            // Lessons are only read if there is such a cell with pins.
            Sign::Cell(name, place, count) => {
                let symbol = iclp_schematic::symbol_of(lib, lib.find_cell(name)?, tech);
                let mut symbol = symbol.ok()?;
                if let Symbol::Cell { copies, .. } = &mut symbol {
                    *copies = *count;
                }
                Some(SchematicPart {
                    symbol,
                    place: *place,
                })
            }
        });
        let schematic = Schematic {
            parts: parts.collect(),
            wires: self.wires.clone(),
        };
        let mut ed = doc.edit("lesson");
        let cell = ed.create_cell(name).expect("no cell has this name yet");
        for (layer, rect) in &self.shapes {
            let layer = ed.layer(layer);
            ed.add_shape(cell, layer, Shape::Rect(*rect))
                .expect("lesson shapes are never empty");
        }
        for l in &self.labels {
            let label = Label {
                layer: ed.layer(&l.layer),
                text: l.text.clone(),
                at: l.at,
                pin: true,
            };
            ed.add_label(cell, label)
                .expect("names were checked when the lesson was read");
        }
        for (p, id) in self.placed.iter().zip(inside) {
            let placed = Instance {
                array: p.array,
                ..Instance::new(id, p.transform())
            };
            ed.add_instance(cell, placed)
                .expect("cells never contain themselves");
        }
        ed.set_schematic(cell, Some(schematic))
            .expect("symbols were checked when the lesson was read");
        ed.commit();
        cell
    }
}
