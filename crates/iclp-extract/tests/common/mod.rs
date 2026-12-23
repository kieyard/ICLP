// SPDX-License-Identifier: GPL-2.0-or-later
//! Makes small designs to extract.

use iclp_db::{CellId, Document, Label, Library, Shape};
use iclp_geom::{Point, Rect};

pub type Wire<'a> = (&'a str, [i64; 4]);
pub type Name<'a> = (&'a str, &'a str, [i64; 2]);

pub fn design(shapes: &[Wire], labels: &[Name]) -> (Library, CellId) {
    let mut doc = Document::new(Library::new("t", 1000));
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("top").unwrap();
    for (layer, [x0, y0, x1, y1]) in shapes {
        let layer = ed.layer(layer);
        let shape = Shape::Rect(Rect::new(*x0, *y0, *x1, *y1));
        ed.add_shape(cell, layer, shape).unwrap();
    }
    for (text, layer, [x, y]) in labels {
        let layer = ed.layer(layer);
        let label = Label {
            layer,
            text: (*text).into(),
            at: Point::new(*x, *y),
            pin: true,
        };
        ed.add_label(cell, label).unwrap();
    }
    ed.commit();
    (doc.library().clone(), cell)
}
