// SPDX-License-Identifier: GPL-2.0-or-later
//! Drawing circuits, and what they turn out to be.

use iclp_db::{Document, Library, Schematic, SchematicPart, Segment, Symbol};
use iclp_edit::{Pointer, Turn};
use iclp_extract::Netlist;
use iclp_geom::{Orientation, Point, Transform};
use iclp_schematic::{Editor, Item, Tool, Wiring, circuit, pins};
use iclp_tech::Technology;
use proptest::prelude::*;

fn tech() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn transistor(device: &str) -> Symbol {
    Symbol::Transistor {
        device: device.into(),
        width: 800,
        length: 200,
    }
}

struct Pad {
    tech: Technology,
    now: Schematic,
    ed: Editor,
}

impl Pad {
    fn new() -> Pad {
        Pad {
            tech: tech(),
            now: Schematic::default(),
            ed: Editor::default(),
        }
    }

    fn send(&mut self, kind: Pointer, x: f64, y: f64) -> Option<String> {
        let edit = self
            .ed
            .pointer(&self.now, &self.tech, kind, [x, y], (false, 0.3))?;
        self.now = edit.to;
        Some(edit.label)
    }

    fn click(&mut self, x: i64, y: i64) {
        self.drag((x, y), (x, y));
    }

    fn drag(&mut self, from: (i64, i64), to: (i64, i64)) {
        self.send(Pointer::Down, from.0 as f64, from.1 as f64);
        self.send(Pointer::Move, to.0 as f64, to.1 as f64);
        self.send(Pointer::Up, to.0 as f64, to.1 as f64);
    }

    fn place(&mut self, symbol: Symbol, x: i64, y: i64) {
        self.ed.set_tool(Tool::Place(symbol));
        self.click(x, y);
    }

    fn wire(&mut self, points: &[(i64, i64)]) {
        self.ed.set_tool(Tool::Wire);
        points.iter().for_each(|p| self.click(p.0, p.1));
        assert!(!self.ed.is_wiring(), "the wire should have ended");
    }

    fn wiring(&self) -> Wiring {
        Wiring::new(&self.now, &self.tech)
    }

    fn netlist(&self, name: &str) -> Result<Netlist, String> {
        let mut doc = Document::new(Library::new("t", 1000));
        let mut ed = doc.edit("draw");
        let cell = ed.create_cell(name).unwrap();
        ed.set_schematic(cell, Some(self.now.clone())).unwrap();
        ed.commit();
        circuit(doc.library(), cell, &self.tech).map(|d| d.netlist)
    }

    fn inverter() -> Pad {
        let mut p = Pad::new();
        p.place(transistor("pmos"), 0, 4);
        p.place(transistor("nmos"), 0, -4);
        p.place(Symbol::Supply("VDD".into()), 0, 6);
        p.place(Symbol::Supply("GND".into()), 0, -6);
        p.place(Symbol::Pin("A".into()), -6, 0);
        p.place(Symbol::Pin("Y".into()), 6, 0);
        p.wire(&[(0, 2), (0, -2)]);
        p.wire(&[(-2, 4), (-4, 0), (-2, -4)]);
        p.wire(&[(-6, 0), (-4, 0)]);
        p.wire(&[(0, 0), (6, 0)]);
        p.ed.set_tool(Tool::Select);
        p
    }
}

#[test]
fn an_inverter_drawn_by_hand_is_an_inverter() {
    let p = Pad::inverter();
    let w = p.wiring();
    assert_eq!(w.problems, []);
    assert_eq!(w.dots, [Point::new(-4, 0), Point::new(0, 0)]);
    let n = p.netlist("inv").unwrap();
    let text = n.to_spice(&p.tech);
    assert!(text.contains(".subckt inv A Y GND VDD\n"), "{text}");
    assert!(
        text.contains("M1 VDD A Y VDD pmos W=0.8u L=0.2u\n"),
        "{text}"
    );
    assert!(
        text.contains("M2 Y A GND GND nmos W=0.8u L=0.2u\n"),
        "{text}"
    );

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/inverter.iclp");
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let circuit = iclp_extract::circuit(&lib, lib.top_cells()[0], &p.tech);
    let kinds = |n: &Netlist| {
        let c = iclp_extract::compare(&circuit, n, &p.tech);
        c.differences.iter().map(|d| d.kind).collect::<Vec<_>>()
    };
    // The example has other names and sizes, so only those can differ.
    let read = Netlist::from_spice(&text, None, &p.tech).unwrap();
    assert_eq!(kinds(&n), kinds(&read));
}

#[test]
fn wires_that_cross_are_only_joined_at_an_end() {
    let pin = |n: &str, x, y| SchematicPart {
        symbol: Symbol::Pin(n.into()),
        place: Transform::translate(x, y),
    };
    let mut p = Pad::new();
    p.now.parts = vec![
        pin("A", -4, 0),
        pin("B", 4, 0),
        pin("C", 0, 4),
        pin("D", 0, -4),
    ];
    p.wire(&[(0, 4), (0, -4)]);
    p.wire(&[(-4, 0), (0, 0)]);
    assert_eq!(p.wiring().nets.len(), 2);
    p.wire(&[(4, 0), (0, 0)]);
    assert_eq!(p.wiring().nets.len(), 1);
    assert_eq!(p.wiring().dots, [Point::new(0, 0)]);

    let seg = |a: (i64, i64), b: (i64, i64)| Segment::new(a.into(), b.into()).unwrap();
    p.now.wires = vec![seg((-4, 0), (4, 0)), seg((0, -4), (0, 4))];
    let w = p.wiring();
    assert_eq!((w.nets.len(), w.dots.len()), (2, 0));
    assert!(w.problems.is_empty() || w.problems.iter().all(|p| p.text.contains("same wire")));
}

#[test]
fn names_join_wires_and_two_names_on_one_wire_are_pointed_out() {
    let mut p = Pad::inverter();
    p.place(Symbol::Name("a".into()), -4, 2);
    assert_eq!(p.wiring().problems, []);
    p.ed.set_tool(Tool::Wire);
    for (x, y) in [(6, 0), (6, 3), (6, 3)] {
        p.click(x, y);
    }
    let loose = &p.wiring().problems[..];
    assert!(
        loose.len() == 1 && loose[0].at == [Point::new(6, 3)],
        "{loose:?}"
    );
    p.now.wires.pop();
    p.place(Symbol::Name("carry".into()), 0, 1);
    let w = p.wiring();
    assert_eq!(w.problems[0].text, "Y and carry are on the same wire.");
    p.place(transistor("nmos"), 20, 0);
    let texts: Vec<String> = p.wiring().problems.into_iter().map(|p| p.text).collect();
    assert!(
        texts.contains(&"M3 isn't joined to anything.".to_owned()),
        "{texts:?}"
    );
    p.place(transistor("finfet"), 30, 0);
    assert!(p.netlist("x").unwrap_err().contains("finfet"));
}

#[test]
fn wires_follow_a_part_that_is_moved_turned_and_put_back() {
    let mut p = Pad::inverter();
    let before = p.netlist("inv").unwrap();
    let drawn = p.now.clone();
    let same = |p: &Pad| {
        let now = p.netlist("inv").unwrap();
        let joins = |n: &Netlist| {
            let name = |i: usize| n.nets[i].clone();
            let parts = n.parts.iter();
            parts
                .map(|p| (name(p.gate), p.ends.map(name)))
                .collect::<Vec<_>>()
        };
        assert_eq!(joins(&now), joins(&before));
    };
    // The supply was put right on the transistor, without a wire.
    p.drag((0, 4), (3, 5));
    assert_eq!(p.now.parts[0].place.offset, Point::new(3, 5));
    same(&p);
    p.drag((3, 5), (0, 4));
    same(&p);
    let edit = p.ed.turn(&p.now, &p.tech, Turn::MirrorX).unwrap();
    p.now = edit.to;
    same(&p);
    p.ed.select_all(&p.now);
    p.drag((0, 4), (10, 14));
    same(&p);

    // Moved along the way that its wires go, it comes back as it was.
    p.now = drawn.clone();
    p.ed.forget();
    p.drag((6, 0), (9, 0));
    p.drag((9, 0), (6, 0));
    assert_eq!(p.now, drawn);
}

#[test]
fn parts_are_picked_changed_and_deleted() {
    let mut p = Pad::inverter();
    p.click(0, 4);
    assert_eq!(p.ed.selected_part(), Some(0));
    p.click(3, 0);
    assert!(matches!(p.ed.selection().first(), Some(Item::Wire(_))));
    let edit = p.ed.delete(&p.now).unwrap();
    assert_eq!(edit.label, "Delete 1 item");
    p.now = edit.to;
    p.drag((-8, 8), (8, -9));
    assert_eq!(
        p.ed.selection().len(),
        p.now.parts.len() + p.now.wires.len()
    );
    p.now = p.ed.delete(&p.now).unwrap().to;
    assert!(p.now.is_empty() && p.ed.delete(&p.now).is_none());
}

#[test]
fn the_symbol_to_be_placed_can_be_turned() {
    let mut p = Pad::new();
    p.ed.set_tool(Tool::Place(transistor("nmos")));
    assert!(p.ed.turn(&p.now, &p.tech, Turn::Left).is_none());
    p.click(5, 5);
    assert_eq!(p.now.parts[0].place.orient, Orientation::R90);
    assert_eq!(pins(&p.now.parts[0])[0], Point::new(5, 3));
}

fn joined(s: &Schematic) -> Vec<Vec<bool>> {
    let nets = Wiring::new(s, &tech()).parts.concat();
    let row = |a: &Vec<usize>| nets.iter().map(|b| a == b).collect();
    nets.iter().map(row).collect()
}

proptest! {
    /// Parts far apart keep their connections wherever they go, as long as they
    /// don't land on something.
    #[test]
    fn moving_never_loses_a_connection(
        wires in prop::collection::vec((0usize..12, 0usize..12), 0..8),
        which in 0usize..4,
        by in (-9i64..9, -9i64..9),
    ) {
        let mut p = Pad::new();
        for i in 0..4 {
            p.now.parts.push(SchematicPart {
                symbol: transistor("nmos"),
                place: Transform::translate(i * 9, i % 2 * 7),
            });
        }
        for (a, b) in wires {
            let at: Vec<Point> = p.now.parts.iter().flat_map(pins).collect();
            if a != b {
                p.ed.set_tool(Tool::Wire);
                p.click(at[a].x, at[a].y);
                p.click(at[b].x, at[b].y);
                p.ed.set_tool(Tool::Select);
            }
        }
        let before = joined(&p.now);
        let at = p.now.parts[which].place.offset;
        p.ed.forget();
        p.drag((at.x, at.y), (at.x + by.0, at.y + by.1));
        let after = joined(&p.now);
        for (a, b) in before.iter().flatten().zip(after.iter().flatten()) {
            prop_assert!(!a | b, "a connection was lost");
        }
    }
}
