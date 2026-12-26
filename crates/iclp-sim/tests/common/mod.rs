// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_extract::{Circuit, Transistor, circuit};
use iclp_geom::{Point, Rect, Region};
use iclp_tech::Technology;

pub fn tech() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

/// A circuit from a list of transistors: kind, gate, source and drain. Wire 0
/// is GND, wire 1 is VDD, and `name` says what the others are called.
pub fn named(
    nets: usize,
    fets: &[(char, usize, usize, usize)],
    name: &dyn Fn(usize) -> Option<String>,
) -> Circuit {
    let mut doc = iclp_db::Document::new(iclp_db::Library::new("t", 1000));
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("top").unwrap();
    let layer = ed.layer("metal1");
    for i in 0..nets as i64 {
        let r = Rect::new(i * 1000, 0, i * 1000 + 300, 300);
        ed.add_shape(cell, layer, iclp_db::Shape::Rect(r)).unwrap();
        let text = match i {
            0 => "GND".to_owned(),
            1 => "VDD".to_owned(),
            _ => match name(i as usize) {
                Some(name) => name,
                None => continue,
            },
        };
        let at = Point::new(i * 1000 + 100, 100);
        let label = iclp_db::Label {
            layer,
            text,
            at,
            pin: true,
        };
        ed.add_label(cell, label).unwrap();
    }
    ed.commit();
    let mut c = circuit(doc.library(), cell, &tech());
    assert_eq!(c.nets.len(), nets);
    c.transistors = fets
        .iter()
        .enumerate()
        .map(|(i, &(kind, gate, source, drain))| Transistor {
            number: i + 1,
            device: usize::from(kind == 'p'),
            channel: Region::new(),
            gate,
            source,
            drain,
            source_at: Point::new(0, 0),
            drain_at: Point::new(0, 0),
            width: 600.0,
            length: 200.0,
        })
        .collect();
    c
}
