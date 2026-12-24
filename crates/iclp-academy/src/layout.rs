// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_db::{CellId, Document, Instance, Label, Library, Shape};
use iclp_geom::{Orientation, Point, Rect, Transform};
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
    /// Where its lower left corner is.
    pub at: Point,
}

impl Layout {
    /// The box around everything.
    pub fn bbox(&self) -> Option<Rect> {
        let shapes = self.shapes.iter().map(|(_, r)| *r);
        let placed = self.placed.iter().filter_map(|p| {
            let r = p.inside.bbox()?;
            let (x, y) = (p.at.x, p.at.y);
            Some(Rect::new(r.x0 + x, r.y0 + y, r.x1 + x, r.y1 + y))
        });
        shapes.chain(placed).reduce(|a, b| a.union_bbox(&b))
    }

    /// Draws it, as a design of its own. The cell has the name `lesson`.
    pub fn to_library(&self, tech: &Technology) -> (Library, CellId) {
        let mut doc = Document::new(Library::new("lesson", tech.dbu_per_micron));
        let cell = self.draw(&mut doc, "lesson");
        (doc.into_library(), cell)
    }

    fn draw(&self, doc: &mut Document, name: &str) -> CellId {
        // Cells that are used go first, each only once.
        let inside: Vec<CellId> = self
            .placed
            .iter()
            .map(|p| match doc.library().find_cell(&p.cell) {
                Some(id) => id,
                None => p.inside.draw(doc, &p.cell),
            })
            .collect();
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
            let there = Transform::new(Orientation::R0, p.at);
            ed.add_instance(cell, Instance::new(id, there))
                .expect("cells never contain themselves");
        }
        ed.commit();
        cell
    }
}
