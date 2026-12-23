// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{Document, Instance, Library, Shape};
use iclp_geom::{Orientation, Path, PathEnd, Point, Polygon, Rect, Transform};
use iclp_io::Loaded;
use iclp_io::cif::{self, LayerMap};

fn map() -> LayerMap {
    LayerMap::from_technology(&iclp_tech::bundled("iclp-edu").unwrap())
}

fn read(text: &str) -> Loaded {
    cif::read(text.as_bytes(), &map()).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

fn refused(text: &str) -> String {
    cif::read(text.as_bytes(), &map()).unwrap_err().to_string()
}

/// One symbol with these commands in it.
fn symbol(body: &str) -> String {
    format!("DS 1 1 1; 9 a; {body} DF; C 1; E")
}

/// The shapes in the only cell, as text.
fn shapes(l: &Loaded) -> Vec<String> {
    let lib = &l.library;
    let (_, cell) = lib.cells().next().unwrap();
    cell.shapes()
        .map(|(_, l, s)| format!("{} {:?}", lib.layer_name(l).unwrap(), s.bbox()))
        .collect()
}

fn rect(layer: &str, r: Rect) -> String {
    format!("{layer} {r:?}")
}

/// A library with one cell per item, holding that shape on poly.
fn holding(dbu: u32, list: &[Shape]) -> Library {
    let mut doc = Document::new(Library::new("t", dbu));
    let poly = doc.layer("poly");
    let mut ed = doc.edit("draw");
    for (i, s) in list.iter().enumerate() {
        let id = ed.create_cell(&format!("c{i}")).unwrap();
        ed.add_shape(id, poly, s.clone()).unwrap();
    }
    ed.commit();
    doc.into_library()
}

#[test]
fn a_file_is_short_and_readable() {
    let lib = holding(1000, &[Shape::Rect(Rect::new(300, -200, 500, 1200))]);
    assert_eq!(
        cif::write(&lib, &map()).unwrap(),
        "(Layout in Caltech Intermediate Form, written by ICLP);\n\
         DS 1 10 1;\n9 c0;\nL PO;\nB 2 14 4 5;\nDF;\nC 1;\nE\n"
    );
}

#[test]
fn every_orientation_survives() {
    let mut doc = Document::new(Library::new("t", 1000));
    let poly = doc.layer("poly");
    let mut ed = doc.edit("draw");
    let child = ed.create_cell("child").unwrap();
    ed.add_shape(child, poly, Shape::Rect(Rect::new(0, 0, 300, 100)))
        .unwrap();
    let top = ed.create_cell("top").unwrap();
    let placed: Vec<_> = Orientation::ALL
        .iter()
        .enumerate()
        .map(|(i, o)| Transform::new(*o, Point::new(1000 * i as i64, -50)))
        .collect();
    for t in &placed {
        ed.add_instance(top, Instance::new(child, *t)).unwrap();
    }
    ed.commit();
    let text = cif::write(doc.library(), &map()).unwrap();
    let back = read(&text);
    assert!(back.warnings.is_empty());
    let lib = &back.library;
    let top = lib.cell(lib.find_cell("top").unwrap()).unwrap();
    let found: Vec<_> = top.instances().map(|(_, i)| i.transform).collect();
    assert_eq!(found, placed);
    assert_eq!(lib.cells().count(), 2, "no extra top cell");
}

#[test]
fn turns_and_moves_apply_in_order() {
    let at = |call: &str| {
        let l = read(&format!(
            "DS 1; 9 a; L PO; B 2 2 1 1; DF; DS 2; 9 b; {call} DF; E"
        ));
        let b = l.library.find_cell("b").unwrap();
        let cell = l.library.cell(b).unwrap();
        cell.instances().next().unwrap().1.transform
    };
    let t = |o, x, y| Transform::new(o, Point::new(x, y));
    assert_eq!(at("C 1 T 5 0 R 0 1;"), t(Orientation::R90, 0, 50));
    assert_eq!(at("C 1 R 0 1 T 5 0;"), t(Orientation::R90, 50, 0));
    assert_eq!(at("C 1 T 5 7 MX;"), t(Orientation::MY, -50, 70));
    assert_eq!(at("C 1 T 5 7 MY;"), t(Orientation::MX, 50, -70));
    assert_eq!(at("C 1 R -3 0;"), t(Orientation::R180, 0, 0));
}

#[test]
fn loose_formatting_and_comments_are_fine() {
    let l = read(
        "(a (nested) comment); DS1 100 2;9 a;LPO;Box 4 length,6 width,2,3;;\
         L M1 (why not);B 4 6 2 3 0 1;DF;C1;End of file ( anything )",
    );
    assert_eq!(
        shapes(&l),
        [
            rect("poly", Rect::new(0, 0, 2000, 3000)),
            rect("metal1", Rect::new(-500, 500, 2500, 2500)),
        ]
    );
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
}

#[test]
fn finer_units_are_used_only_when_needed() {
    // An odd size puts the edges half a CIF unit (5 nm) out.
    let l = read(&symbol("L PO; B 3 2 0 0;"));
    assert_eq!(l.library.dbu_per_micron(), 1000);
    assert_eq!(shapes(&l), [rect("poly", Rect::new(-15, -10, 15, 10))]);
    // A quarter of a nanometre.
    let l = read("DS 1 1 40; 9 a; L PO; B 2 2 0 0; DF; E");
    assert_eq!(l.library.dbu_per_micron(), 4000);
    assert!(refused("DS 1 1 3; 9 a; L PO; B 2 2 0 0; DF; E").contains("finer"));
}

#[test]
fn wires_are_read_with_square_ends_and_a_warning() {
    let l = read(&symbol("L M1; W 4 0 0 10 0 10 20; W 4 50 50;"));
    assert_eq!(
        shapes(&l),
        [
            rect("metal1", Rect::new(-20, -20, 120, 220)),
            rect("metal1", Rect::new(480, 480, 520, 520)),
        ]
    );
    assert_eq!(l.warnings.len(), 1);
    assert!(l.warnings[0].contains("2 wires"), "{:?}", l.warnings);
}

#[test]
fn wires_are_written_as_boxes() {
    let points = |list: &[(i64, i64)]| list.iter().map(|p| Point::from(*p)).collect();
    for end in [PathEnd::Flush, PathEnd::Square] {
        let wire = Path::new(points(&[(0, 0), (1000, 0), (1000, 700)]), 200, end).unwrap();
        let lib = holding(1000, &[Shape::Path(wire.clone())]);
        let text = cif::write(&lib, &map()).unwrap();
        assert!(!text.contains("\nW"), "{text}");
        let back = read(&text).library;
        let (id, poly) = (back.top_cells()[0], back.find_layer("poly").unwrap());
        assert_eq!(back.region(id, poly).unwrap(), wire.to_region().unwrap());
    }
    let slanted = Path::new(points(&[(0, 0), (1000, 500)]), 200, PathEnd::Flush).unwrap();
    let e = cif::write(&holding(1000, &[Shape::Path(slanted)]), &map()).unwrap_err();
    assert!(e.to_string().contains("diagonal"), "{e}");
}

#[test]
fn polygons_survive() {
    let p = Polygon::new(vec![
        Point::new(0, 0),
        Point::new(705, 0),
        Point::new(300, 401),
    ])
    .unwrap();
    let lib = holding(1000, &[Shape::Polygon(p.clone())]);
    let back = read(&cif::write(&lib, &map()).unwrap()).library;
    let (_, cell) = back.cells().next().unwrap();
    assert_eq!(cell.shapes().next().unwrap().2, &Shape::Polygon(p));
}

#[test]
fn layers_keep_their_names() {
    let l = read(&symbol(
        "L PO; B 2 2 1 1; L L66D20; B 2 2 1 1; L CPG; B 2 2 1 1;",
    ));
    let names: Vec<_> = l.library.layer_names().map(|(_, n)| n).collect();
    assert_eq!(names, ["poly", "66/20", "CPG"]);
    let text = cif::write(&l.library, &map()).unwrap();
    for name in ["L PO;", "L L66D20;", "L CPG;"] {
        assert!(text.contains(name), "{text}");
    }

    let e = cif::write(&l.library, &LayerMap::new()).unwrap_err();
    assert!(e.to_string().contains("poly"), "{e}");
    // `PO` in the file means poly, so a second layer can't have the name.
    let mut doc = Document::new(holding(1000, &[Shape::Rect(Rect::new(0, 0, 10, 10))]));
    let po = doc.layer("PO");
    let id = doc.library().top_cells()[0];
    let mut ed = doc.edit("draw");
    ed.add_shape(id, po, Shape::Rect(Rect::new(0, 0, 10, 10)))
        .unwrap();
    ed.commit();
    let e = cif::write(doc.library(), &map()).unwrap_err().to_string();
    assert!(e.contains("both be called PO"), "{e}");
}

#[test]
fn shapes_outside_symbols_get_a_cell() {
    let l = read("DS 1; 9 top; L PO; B 2 2 1 1; DF; C 1 T 5 5; L M1; B 2 2 1 1; E");
    let lib = &l.library;
    let id = lib.find_cell("top_2").expect("a name that isn't taken");
    assert_eq!(lib.top_cells(), [id]);
    assert_eq!(lib.flat_shape_count(id), 2);
}

#[test]
fn oddities_are_reported() {
    let l = read(
        "DS 1; 9 my cell; L PO; B 2 2 1 1; B 0 4 0 0; 94 in; 94 a b 3 4; 95 x; DF;\
         DS 2; L PO; B 2 2 1 1; DF; E",
    );
    let names: Vec<_> = l.library.cells().map(|(_, c)| c.name()).collect();
    assert_eq!(names, ["my_cell", "symbol2"]);
    let all = l.warnings.join("\n");
    for part in [
        "my_cell",
        "2 text labels",
        "1 command",
        "1 shape with no area",
    ] {
        assert!(all.contains(part), "{part} is missing from: {all}");
    }
}

#[test]
fn problems_are_explained() {
    for (text, part) in [
        ("", "before its E command"),
        ("DS 1; L PO; B 2 2 1 1;\n(oops", "line 2: this comment"),
        ("DS 1; L PO; B 2 2 1; DF; E", "expected a number"),
        ("DS 1; L PO; B 2 2 1 1 DF; E", "expected a semicolon"),
        ("DS 1; B 2 2 1 1; DF; E", "no layer"),
        ("DS 1; L PO; B 2 2 1 1 1 1; DF; E", "quarter turns"),
        ("DS 1; L PO; B -2 2 1 1; DF; E", "negative size"),
        ("DS 1; L PO; R 4 0 0; DF; E", "circles"),
        ("DS 1; L PO; B 2 2 1 1; E", "DF is missing"),
        ("DS 1; DS 2; DF; E", "DF is missing"),
        ("DF; E", "doesn't end any symbol"),
        ("DS 1; DF; DS 1; DF; E", "defined twice"),
        ("DS 1 0 1; DF; E", "positive"),
        ("DS 1; C 7; DF; E", "symbol 7"),
        ("DS 1; C 1; DF; E", "containing itself"),
        ("DS 1; DF; C 1 MZ; E", "MX or MY"),
        ("DD 1; E", "DD"),
        ("DS 1; L ; DF; E", "layer name"),
        ("X; E", "not a CIF command"),
        ("DS 99999999999999999999; DF; E", "too big"),
        ("DS 1 1000000 1; L PO; B 2 2 9999999999 0; DF; E", "too far"),
    ] {
        let e = refused(text);
        assert!(e.contains(part), "{text:?} gave: {e}");
    }
    let mut doc = Document::new(Library::new("t", 1000));
    let mut ed = doc.edit("draw");
    ed.create_cell("a(b)").unwrap();
    ed.commit();
    let e = cif::write(doc.library(), &map()).unwrap_err().to_string();
    assert!(e.contains("rename"), "{e}");
}

#[test]
fn labels_survive_and_every_dialect_is_understood() {
    let labels = |lib: &Library| -> Vec<String> {
        let (_, cell) = lib.cells().next().unwrap();
        cell.labels()
            .map(|(_, l)| {
                let on = lib.layer_name(l.layer).unwrap();
                format!("{} {on} {} {} {}", l.text, l.at.x, l.at.y, l.pin)
            })
            .collect()
    };
    let body =
        "L PO; B 2 2 1 1; 94 A 1 1; 94 B[0] 1 1 M1; 94 'C' 1,-1 0; 94 \"two words\" 2 2 2.5;";
    let l = read(&symbol(body));
    let want = [
        "A poly 10 10 true",
        "B[0] metal1 10 10 true",
        "C poly 10 -10 true",
        "two_words poly 20 20 true",
    ];
    assert_eq!(labels(&l.library), want);
    assert_eq!(l.warnings.len(), 1, "{:?}", l.warnings);
    let text = cif::write(&l.library, &map()).unwrap();
    assert!(
        text.contains("94 A 1 1;\nL M1;\n94 B[0] 1 1;\nL PO;\n"),
        "{text}"
    );
    let again = read(&text);
    assert_eq!(labels(&again.library), want);
    assert!(again.warnings.is_empty());
}
