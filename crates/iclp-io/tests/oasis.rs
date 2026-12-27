// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{Array, Document, Instance, Label, Library, Shape};
use iclp_geom::{Orientation, Path, PathEnd, Point, Polygon, Rect, Transform};
use iclp_io::gds::LayerMap;
use iclp_io::{Error, Loaded, oasis};

/// A file with a cell `A` that has a 10 × 10 square on layer 1/0, and a cell
/// `TOP` with these bytes in it. It has no checksum.
fn file(top: &[u8]) -> Vec<u8> {
    let mut f = b"%SEMI-OASIS\r\n\x01\x031.0\x00\xe8\x07".to_vec();
    f.extend([0; 13]);
    f.extend(b"\x0e\x01A\x14\xdb\x01\x00\x0a\x00\x00");
    f.extend(b"\x0e\x03TOP");
    f.extend(top);
    f.extend([2, 0, 0]);
    f
}

fn read(top: &[u8]) -> Result<Loaded, Error> {
    oasis::read(&file(top), &LayerMap::new())
}

fn shapes(loaded: &Loaded) -> Vec<Shape> {
    let lib = &loaded.library;
    let top = lib.cell(lib.find_cell("TOP").unwrap()).unwrap();
    top.shapes().map(|(_, _, s)| s.clone()).collect()
}

fn problem(top: &[u8]) -> String {
    read(top).unwrap_err().to_string()
}

fn p(x: i64, y: i64) -> Point {
    Point::new(x, y)
}

/// One of everything that ICLP can draw.
fn full() -> Library {
    let mut doc = Document::new(Library::new("library", 1000));
    let (one, two) = (doc.layer("1/0"), doc.layer("2/5"));
    let mut ed = doc.edit("draw");
    let a = ed.create_cell("A").unwrap();
    for x in 0..5 {
        for y in 0..3 {
            let r = Rect::new(x * 40, y * 50, x * 40 + 20, y * 50 + 20);
            ed.add_shape(a, one, Shape::Rect(r)).unwrap();
        }
    }
    for (x, y) in [(300, 7), (900, 7), (310, 90)] {
        ed.add_shape(a, two, Shape::Rect(Rect::new(x, y, x + 20, y + 70)))
            .unwrap();
    }
    let bend = vec![p(0, 0), p(90, 0), p(90, 30), p(30, 30), p(30, 80), p(0, 80)];
    let slope = vec![p(-5, 0), p(90, 10), p(20, 77)];
    for points in [bend.clone(), slope] {
        let shape = Shape::Polygon(Polygon::new(points).unwrap());
        ed.add_shape(a, two, shape).unwrap();
    }
    for end in [PathEnd::Flush, PathEnd::Square] {
        let wire = Path::new(bend[..4].to_vec(), 20, end).unwrap();
        ed.add_shape(a, one, Shape::Path(wire)).unwrap();
    }
    for (text, layer, at) in [("A[0]", one, p(5, 5)), ("VDD", two, p(-9, 60))] {
        let label = Label {
            layer,
            text: text.into(),
            at,
            pin: true,
        };
        ed.add_label(a, label).unwrap();
    }
    let b = ed.create_cell("B").unwrap();
    for (i, o) in Orientation::ALL.into_iter().enumerate() {
        let t = Transform::new(o, p(i as i64 * 1000, -70));
        ed.add_instance(b, Instance::new(a, t)).unwrap();
    }
    for (columns, rows, pitch) in [
        (4, 3, p(500, 600)),
        (4, 3, p(-500, 600)),
        (4, 1, p(500, 0)),
        (4, 1, p(-500, 0)),
        (1, 3, p(0, 600)),
        (1, 3, p(0, -600)),
    ] {
        let t = Transform::new(Orientation::MXR90, p(9000, 0));
        let mut i = Instance::new(a, t);
        i.array = Array::new(columns, rows, pitch);
        ed.add_instance(b, i).unwrap();
    }
    ed.commit();
    doc.into_library()
}

/// What is in a design, in an order that doesn't depend on the file.
fn contents(lib: &Library) -> Vec<String> {
    let mut all = Vec::new();
    for (_, c) in lib.cells() {
        let layer = |l| lib.layer_name(l).unwrap();
        let shapes = c.shapes().map(|(_, l, s)| format!("{} {s:?}", layer(l)));
        let labels = c.labels().map(|(_, l)| {
            let (text, pin) = (&l.text, l.pin);
            format!("{} {text} {:?} {pin}", layer(l.layer), l.at)
        });
        let placed = c.instances().map(|(_, i)| {
            let name = lib.cell(i.cell).unwrap().name();
            format!("{name} {:?} {:?}", i.transform, i.array)
        });
        let items = shapes.chain(labels).chain(placed);
        all.extend(items.map(|i| format!("{}: {i}", c.name())));
        all.push(c.name().to_owned());
    }
    all.sort();
    all
}

#[test]
fn everything_that_can_be_drawn_survives() {
    let lib = full();
    let bytes = oasis::write(&lib, &LayerMap::new()).unwrap();
    let back = oasis::read(&bytes, &LayerMap::new()).unwrap();
    assert_eq!(back.warnings, Vec::<String>::new());
    assert_eq!(contents(&back.library), contents(&lib));
    assert_eq!(
        oasis::write(&back.library, &LayerMap::new()).unwrap(),
        bytes
    );
}

#[test]
fn labels_have_numbers_of_their_own() {
    let tech = iclp_tech::bundled("sky130").unwrap();
    let mut doc = Document::new(Library::new("library", 1000).with_technology("sky130"));
    let layer = doc.layer("met1");
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("A").unwrap();
    let label = Label {
        layer,
        text: "Y".into(),
        at: p(1, 2),
        pin: true,
    };
    ed.add_label(cell, label).unwrap();
    ed.commit();
    let map = LayerMap::from_technology(&tech);
    let bytes = oasis::write(doc.library(), &map).unwrap();
    let plain = oasis::read(&bytes, &LayerMap::new()).unwrap().library;
    assert_eq!(contents(&plain)[1], "A: 68/5 Y Point { x: 1, y: 2 } true");
    let back = oasis::read(&bytes, &map).unwrap().library;
    assert_eq!(contents(&back), contents(doc.library()));
    assert_eq!(back.technology(), Some("sky130"));
}

#[test]
fn a_big_block_of_copies_takes_little_space() {
    let mut doc = Document::new(Library::new("library", 1000));
    let layer = doc.layer("1/0");
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("A").unwrap();
    for x in 0..200 {
        for y in 0..100 {
            let r = Rect::new(x * 30, y * 30, x * 30 + 10, y * 30 + 10);
            ed.add_shape(cell, layer, Shape::Rect(r)).unwrap();
        }
    }
    ed.commit();
    let bytes = oasis::write(doc.library(), &LayerMap::new()).unwrap();
    // 256 bytes are the last record, whatever is in the file.
    assert!(bytes.len() < 256 + 60, "{} bytes", bytes.len());
    let back = oasis::read(&bytes, &LayerMap::new()).unwrap().library;
    assert_eq!(contents(&back), contents(doc.library()));
}

#[test]
fn a_damaged_file_is_noticed() {
    let bytes = oasis::write(&full(), &LayerMap::new()).unwrap();
    for i in 0..bytes.len() {
        // This byte says that some empty tables are at the end instead, which
        // changes nothing in the design.
        if i == 21 {
            continue;
        }
        let mut bad = bytes.clone();
        bad[i] ^= 1;
        assert!(oasis::read(&bad, &LayerMap::new()).is_err(), "byte {i}");
    }
    let cut = oasis::read(&bytes[..bytes.len() - 300], &LayerMap::new());
    assert!(cut.is_err());
    let other = oasis::read(b"HEADER", &LayerMap::new()).unwrap_err();
    assert!(other.to_string().contains("not an OASIS file"));
    // The sum of all bytes is another kind of checksum.
    let mut sum = file(&[]);
    *sum.last_mut().unwrap() = 2;
    let total: u32 = sum.iter().map(|&b| u32::from(b)).sum();
    sum.extend(total.to_le_bytes());
    assert!(oasis::read(&sum, &LayerMap::new()).is_ok());
    *sum.last_mut().unwrap() ^= 1;
    let e = oasis::read(&sum, &LayerMap::new()).unwrap_err().to_string();
    assert!(e.contains("checksum") && !e.contains("in cell"), "{e}");
}

#[test]
fn records_leave_out_what_stays_the_same() {
    // A 20 × 10 rectangle at 5, 6, then one that only moves by x, with relative
    // positions, and then a square.
    let loaded = read(&[
        20, 0x7B, 1, 0, 20, 10, 10, 12, // all of it
        16, 20, 0x10, 200, 1, // 100 to the right
        15, 20, 0xD0, 7, 0,
    ])
    .unwrap();
    let r = |x, y, w, h| Shape::Rect(Rect::new(x, y, x + w, y + h));
    let want = [r(5, 6, 20, 10), r(105, 6, 20, 10), r(0, 6, 7, 7)];
    assert_eq!(shapes(&loaded), want);
    // The next cell starts afresh.
    let e = problem(b"\x14\x7b\x01\x00\x14\x0a\x0a\x0c\x0e\x01B\x14\x18\x00\x00");
    assert!(e.contains("in cell \"B\"") && e.contains("layer"), "{e}");
}

#[test]
fn copies_can_be_anywhere() {
    let places = |repeat: &[u8]| -> Vec<(i64, i64)> {
        let mut top = vec![20, 0x7F, 1, 0, 4, 2, 0, 0];
        top.extend(repeat);
        let all = shapes(&read(&top).unwrap());
        all.iter().map(|s| (s.bbox().x0, s.bbox().y0)).collect()
    };
    assert_eq!(places(&[1, 0, 0, 9, 8]), [(0, 0), (9, 0), (0, 8), (9, 8)]);
    assert_eq!(places(&[2, 1, 9]), [(0, 0), (9, 0), (18, 0)]);
    assert_eq!(places(&[3, 0, 9]), [(0, 0), (0, 9)]);
    assert_eq!(places(&[4, 1, 9, 5]), [(0, 0), (9, 0), (14, 0)]);
    assert_eq!(places(&[5, 1, 10, 9, 5]), [(0, 0), (90, 0), (140, 0)]);
    assert_eq!(places(&[6, 1, 9, 5]), [(0, 0), (0, 9), (0, 14)]);
    assert_eq!(places(&[7, 0, 10, 9]), [(0, 0), (0, 90)]);
    // Up and to the right by 3, and down by 5.
    let slanted = [(0, 0), (3, 3), (0, -5), (3, -2)];
    assert_eq!(places(&[8, 0, 0, 0x38, 0x56]), slanted);
    assert_eq!(places(&[9, 1, 0x38]), [(0, 0), (3, 3), (6, 6)]);
    assert_eq!(places(&[10, 1, 0x38, 0x56]), [(0, 0), (3, 3), (3, -2)]);
    assert_eq!(places(&[11, 0, 10, 0x38]), [(0, 0), (30, 30)]);
    // The same copies as before.
    assert_eq!(places(&[2, 0, 9, 20, 0x0C, 200, 1, 0]).len(), 4);
}

#[test]
fn names_can_come_later() {
    let loaded =
        read(b"\x11\xf0\x07\x0a\x0c\x13\x7b\x03\x01\x02\x00\x00\x04\x01A\x07\x06\x03out\x03");
    // The number 7 is given twice: as a name for A, whose cell has its own.
    let lib = loaded.unwrap().library;
    let top = lib.cell(lib.find_cell("TOP").unwrap()).unwrap();
    assert_eq!(top.instances().next().unwrap().1.transform.offset, p(5, 6));
    assert_eq!(top.labels().next().unwrap().1.text, "out");
    let e = problem(b"\x11\xf0\x07\x0a\x0c");
    assert!(e.contains("name number 7 is missing"), "{e}");
}

#[test]
fn trapezoids_become_polygons() {
    let polygon = |points: &[(i64, i64)]| {
        let points = points.iter().map(|&(x, y)| p(x, y)).collect();
        Shape::Polygon(Polygon::new(points).unwrap())
    };
    // 30 wide and 10 high, with a top that starts 5 further in and ends 6 before.
    let one = shapes(&read(&[23, 0x7B, 1, 0, 30, 10, 10, 13, 0, 0]).unwrap());
    assert_eq!(one, [polygon(&[(5, 10), (24, 10), (30, 0), (0, 0)])]);
    // Upright, and only one side slants.
    let two = shapes(&read(&[24, 0xFB, 1, 0, 10, 30, 10, 0, 0]).unwrap());
    assert_eq!(two, [polygon(&[(0, 5), (0, 30), (10, 30), (10, 0)])]);
    // A triangle with a number, which only has a width.
    let three = shapes(&read(&[26, 0xDB, 1, 0, 16, 10, 0, 0]).unwrap());
    assert_eq!(three, [polygon(&[(0, 0), (0, 10), (10, 0)])]);
    let e = problem(&[26, 0xFB, 1, 0, 4, 10, 8, 0, 0]);
    assert!(e.contains("doesn't fit in its box"), "{e}");
}

#[test]
fn what_cant_be_shown_exactly_is_refused() {
    let e = problem(&[27, 0x3B, 1, 0, 10, 0, 0]);
    assert!(e.contains("in cell \"TOP\": circles"), "{e}");
    // Twice as large, and turned by 45°.
    let e = problem(b"\x12\xb4\x01A\x00\x02\x00\x00");
    assert!(e.contains("magnified ×2"), "{e}");
    let e = problem(b"\x12\xb2\x01A\x00\x2d\x00\x00");
    assert!(e.contains("rotated 45°"), "{e}");
    let turned = read(b"\x12\xb2\x01A\x00\x5a\x00\x00").unwrap().library;
    let top = turned.cell(turned.find_cell("TOP").unwrap()).unwrap();
    let placed = top.instances().next().unwrap().1;
    assert_eq!(placed.transform.orient, Orientation::R90);
    // A wire that goes on for 3 at its start only.
    let e = problem(&[22, 0xFB, 1, 0, 5, 13, 6, 0, 1, 40, 0, 0]);
    assert!(e.contains("custom end extensions (3 and 0)"), "{e}");
}

#[test]
fn what_is_skipped_is_counted() {
    let loaded = read(
        b"\x14\x7b\x01\x00\x14\x0a\x00\x00\x1c\x14\x01p\x08\x05\x1d\
          \x14\x7b\x01\x00\x00\x0a\x00\x00\x20\x01\x02hi\x00",
    )
    .unwrap();
    assert_eq!(shapes(&loaded).len(), 1);
    assert_eq!(
        loaded.warnings,
        [
            "ignored 2 element properties",
            "skipped 1 shape with no area",
            "skipped 1 record that only some other program understands",
        ]
    );
}

#[test]
fn a_few_bytes_cant_fill_the_memory() {
    // A million copies of a rectangle, again and again.
    let mut top = vec![20, 0x7F, 1, 0, 4, 2, 0, 0, 1];
    top.extend([0xE6, 7, 0xE6, 7, 5, 5]);
    for _ in 0..200 {
        top.extend([20, 4, 0]);
    }
    let e = problem(&top);
    assert!(e.contains("too large"), "{e}");
    let e = problem(&[20, 0x7F, 1, 0, 4, 2, 0, 0, 1, 0xFF, 0x7F, 0xFF, 0x7F, 5, 5]);
    assert!(e.contains("16385 × 16385 copies"), "{e}");
}

#[test]
fn shapes_can_be_as_far_apart_as_designs_allow() {
    let (low, high) = (i64::from(i32::MIN), i64::from(i32::MAX));
    let mut doc = Document::new(Library::new("library", 1000));
    let layer = doc.layer("1/0");
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("A").unwrap();
    let r = |x0, y0, x1, y1| Shape::Rect(Rect::new(x0, y0, x1, y1));
    let slope = vec![p(low, low), p(high, low), p(low + 1, high)];
    for shape in [
        r(low, low, high, high),
        r(low, low, low + 2, low + 2),
        r(high - 2, high - 2, high, high),
        r(high - 2, low, high, low + 2),
        Shape::Polygon(Polygon::new(slope).unwrap()),
    ] {
        ed.add_shape(cell, layer, shape).unwrap();
    }
    ed.commit();
    let bytes = oasis::write(doc.library(), &LayerMap::new()).unwrap();
    let back = oasis::read(&bytes, &LayerMap::new()).unwrap().library;
    assert_eq!(contents(&back), contents(doc.library()));

    let far = r(high, 0, high + 1, 1);
    let mut ed = doc.edit("draw");
    ed.add_shape(cell, layer, far).unwrap();
    ed.commit();
    let e = oasis::write(doc.library(), &LayerMap::new()).unwrap_err();
    assert!(e.to_string().contains("too far from the origin"), "{e}");
}

#[test]
fn a_cell_placed_too_often_for_an_array_is_placed_one_by_one() {
    // 1,200 × 1,000 copies of A, whose name is given.
    let loaded = read(b"\x11\xb8\x01A\x00\x00\x01\xae\x09\xe6\x07\x14\x14").unwrap();
    let lib = &loaded.library;
    let top = lib.cell(lib.find_cell("TOP").unwrap()).unwrap();
    assert_eq!(top.instances().count(), 1_200_000);
}

#[test]
fn problems_with_layers_are_explained() {
    let mut doc = Document::new(Library::new("library", 1000));
    let layer = doc.layer("magic");
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("A").unwrap();
    let r = Shape::Rect(Rect::new(0, 0, 1, 1));
    ed.add_shape(cell, layer, r).unwrap();
    ed.commit();
    let e = oasis::write(doc.library(), &LayerMap::new()).unwrap_err();
    assert!(e.to_string().contains("no layer numbers for magic"), "{e}");
    let e = problem(&[20, 0x7B, 0x80, 0x80, 4, 0, 4, 2, 0, 0]);
    assert!(e.contains("65536/0"), "{e}");
}
