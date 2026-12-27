// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{Document, Instance, Library, Shape};
use iclp_geom::{Orientation, Path, PathEnd, Point, Polygon, Rect, Transform};
use iclp_io::gds::{self, LayerMap, Timestamp, WriteOptions};
use iclp_io::{Error, Format, legacy, native};
use std::collections::BTreeMap;

const L: i64 = 100; // one lambda in iclp-edu, in DBU

fn tech() -> iclp_tech::Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

fn fixed_time() -> WriteOptions {
    WriteOptions {
        timestamp: Timestamp::from_unix(1_798_761_600), // 2027-01-01 00:00:00
    }
}

/// A design using every feature the formats must carry: hierarchy three
/// levels deep, all eight orientations, rectangles, polygons and paths.
fn sample() -> Library {
    let mut doc = Document::new(Library::new("sample", 1000).with_technology("iclp-edu"));
    let poly = doc.layer("poly");
    let ndiff = doc.layer("ndiff");
    let m1 = doc.layer("metal1");
    let mut ed = doc.edit("build");
    let inv = ed.create_cell("inv").unwrap();
    ed.add_shape(inv, ndiff, Shape::Rect(Rect::new(0, 0, 8 * L, 4 * L)))
        .unwrap();
    ed.add_shape(
        inv,
        poly,
        Shape::Rect(Rect::new(3 * L, -2 * L, 5 * L, 12 * L)),
    )
    .unwrap();
    let ell = Polygon::new(vec![
        Point::new(0, 0),
        Point::new(6 * L, 0),
        Point::new(6 * L, 2 * L),
        Point::new(2 * L, 2 * L),
        Point::new(2 * L, 6 * L),
        Point::new(0, 6 * L),
    ])
    .unwrap();
    ed.add_shape(inv, m1, Shape::Polygon(ell)).unwrap();
    let wire = Path::new(
        vec![
            Point::new(0, 10 * L),
            Point::new(8 * L, 10 * L),
            Point::new(8 * L, 20 * L),
        ],
        4 * L,
        PathEnd::Square,
    )
    .unwrap();
    ed.add_shape(inv, m1, Shape::Path(wire)).unwrap();
    let flush = Path::new(
        vec![Point::new(-L, 0), Point::new(-L, 9 * L)],
        2 * L,
        PathEnd::Flush,
    )
    .unwrap();
    ed.add_shape(inv, poly, Shape::Path(flush)).unwrap();

    let row = ed.create_cell("row").unwrap();
    for (i, o) in Orientation::ALL.into_iter().enumerate() {
        let mut inst = Instance::new(inv, Transform::new(o, Point::new(i as i64 * 30 * L, 0)));
        inst.name = Some(format!("U{i}"));
        ed.add_instance(row, inst).unwrap();
    }
    let top = ed.create_cell("top").unwrap();
    ed.add_instance(top, Instance::new(row, Transform::translate(0, 0)))
        .unwrap();
    ed.add_instance(
        top,
        Instance::new(
            row,
            Transform::new(Orientation::MX, Point::new(5 * L, -40 * L)),
        ),
    )
    .unwrap();
    ed.add_shape(
        top,
        m1,
        Shape::Rect(Rect::new(-10 * L, -60 * L, 300 * L, -55 * L)),
    )
    .unwrap();
    ed.commit();
    doc.into_library()
}

/// Everything that matters about a design, independent of ids and of the
/// order things were stored in. Rectangular polygons count as rectangles.
/// Instance names are left out when `names` is false (GDSII has none).
fn fingerprint(lib: &Library, names: bool) -> BTreeMap<String, Vec<String>> {
    lib.cells()
        .map(|(_, cell)| {
            let mut items: Vec<String> = cell
                .shapes()
                .map(|(_, l, s)| {
                    let s = match s {
                        Shape::Polygon(p)
                            if p.points().len() == 4 && p.area() == p.bbox().area() =>
                        {
                            Shape::Rect(p.bbox())
                        }
                        other => other.clone(),
                    };
                    format!("{}: {s:?}", lib.layer_name(l).unwrap())
                })
                .chain(cell.instances().map(|(_, i)| {
                    let master = lib.cell(i.cell).unwrap().name();
                    let name = if names { i.name.clone() } else { None };
                    format!("{master} {:?} {:?}", i.transform, name)
                }))
                .collect();
            items.sort();
            (cell.name().to_owned(), items)
        })
        .collect()
}

// ---------------------------------------------------------------- native --

#[test]
fn native_round_trip_is_exact() {
    let lib = sample();
    let text = native::to_string(&lib);
    let loaded = native::from_str(&text).unwrap();
    assert!(loaded.warnings.is_empty());
    assert_eq!(fingerprint(&loaded.library, true), fingerprint(&lib, true));
    assert_eq!(loaded.library.technology(), Some("iclp-edu"));
    assert_eq!(loaded.library.dbu_per_micron(), 1000);
    // Saving again gives identical text, so files do not churn in version control.
    assert_eq!(native::to_string(&loaded.library), text);
}

#[test]
fn native_text_is_readable() {
    let text = native::to_string(&sample());
    // Same bytes on every OS: no Windows line endings.
    assert!(!text.contains('\r'));
    assert!(text.starts_with("(\n    format: \"iclp-layout\",\n    format_version: 1,\n"));
    assert!(
        text.contains("Rect(layer: \"poly\", rect: (300, -200, 500, 1200))"),
        "{text}"
    );
    assert!(text.contains("(cell: \"inv\", name: Some(\"U5\"), orient: MXR90, at: (15000, 0))"));
}

#[test]
fn native_accepts_hand_written_files_with_defaults() {
    let text = r#"(
        format: "iclp-layout",
        format_version: 1,
        name: "hand",
        dbu_per_micron: 1000,
        cells: [
            (name: "a", shapes: [Rect(layer: "poly", rect: (0, 0, 200, 200))]),
            (name: "b", instances: [(cell: "a", at: (1000, 0))]),
        ],
    )"#;
    let lib = native::from_str(text).unwrap().library;
    assert_eq!(lib.technology(), None);
    let b = lib.cell(lib.find_cell("b").unwrap()).unwrap();
    let (_, inst) = b.instances().next().unwrap();
    assert_eq!(inst.transform, Transform::translate(1000, 0));
}

#[test]
fn native_rejects_newer_versions_clearly() {
    let text = native::to_string(&sample()).replace("format_version: 1", "format_version: 7");
    let err = native::from_str(&text).unwrap_err().to_string();
    assert!(err.contains("newer ICLP") && err.contains('7'), "{err}");
}

#[test]
fn native_rejects_bad_files() {
    let base = |cells: &str| {
        format!(
            "(format: \"iclp-layout\", format_version: 1, name: \"x\", dbu_per_micron: 1000, cells: [{cells}])"
        )
    };
    let cases = [
        (base("(name: \"a\"), (name: \"a\")"), "two cells"),
        (
            base("(name: \"a\", instances: [(cell: \"zz\", at: (0, 0))])"),
            "not in the file",
        ),
        (
            base("(name: \"a\", instances: [(cell: \"a\", at: (0, 0))])"),
            "containing itself",
        ),
        (
            base("(name: \"a\", shapes: [Path(layer: \"m\", width: 3, points: [(0,0),(9,0)])])"),
            "even width",
        ),
        (base("(name: \"a\", colour: 3)"), "colour"),
        (
            "(format: \"something-else\", format_version: 1)".to_owned(),
            "something-else",
        ),
        ("not ron at all".to_owned(), "not a valid .iclp file"),
    ];
    for (text, needle) in cases {
        let err = native::from_str(&text).unwrap_err().to_string();
        assert!(err.contains(needle), "{needle:?} not in {err:?}");
    }
}

#[test]
fn native_save_and_load_files() {
    let dir = std::env::temp_dir().join(format!("iclp-io-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sample.iclp");
    native::save(&sample(), &path).unwrap();
    let back = native::load(&path).unwrap().library;
    assert_eq!(fingerprint(&back, true), fingerprint(&sample(), true));
    assert!(!dir.join("sample.iclp.tmp").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

// ------------------------------------------------------------------ GDSII --

#[test]
fn gds_round_trip_preserves_geometry_and_hierarchy() {
    let lib = sample();
    let map = LayerMap::from_technology(&tech());
    let bytes = gds::write(&lib, &map, &fixed_time()).unwrap();
    let loaded = gds::read(&bytes, &map).unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(
        fingerprint(&loaded.library, false),
        fingerprint(&lib, false)
    );
    assert_eq!(loaded.library.name(), "sample");
    assert_eq!(loaded.library.dbu_per_micron(), 1000);
    assert_eq!(loaded.library.technology(), Some("iclp-edu"));
}

#[test]
fn gds_output_is_reproducible_and_well_formed() {
    let lib = sample();
    let map = LayerMap::from_technology(&tech());
    let a = gds::write(&lib, &map, &fixed_time()).unwrap();
    let b = gds::write(&lib, &map, &fixed_time()).unwrap();
    assert_eq!(a, b);
    // HEADER record, version 600.
    assert_eq!(&a[..6], &[0, 6, 0x00, 0x02, 0x02, 0x58]);
    // ENDLIB record at the very end.
    assert_eq!(&a[a.len() - 4..], &[0, 4, 0x04, 0x00]);
    // UNITS: 1e-3 µm and 1e-9 m per database unit, encoded exactly as
    // KLayout encodes them.
    let units = [
        0, 20, 0x03, 0x05, 0x3E, 0x41, 0x89, 0x37, 0x4B, 0xC6, 0xA7, 0xF0, 0x39, 0x44, 0xB8, 0x2F,
        0xA0, 0x9B, 0x5A, 0x54,
    ];
    assert!(a.windows(units.len()).any(|w| w == units));
}

#[test]
fn gds_children_are_written_before_parents() {
    let lib = sample();
    let bytes = gds::write(&lib, &LayerMap::from_technology(&tech()), &fixed_time()).unwrap();
    let pos = |name: &str| {
        let needle: Vec<u8> = name.bytes().collect();
        bytes
            .windows(needle.len())
            .position(|w| w == needle)
            .unwrap()
    };
    assert!(pos("inv") < pos("row") && pos("row") < pos("top"));
}

#[test]
fn gds_unmapped_layers_are_reported_together() {
    let mut doc = Document::new(Library::new("x", 1000));
    let a = doc.layer("mystery");
    let b = doc.layer("enigma");
    let ok = doc.layer("12/3");
    let mut ed = doc.edit("x");
    let c = ed.create_cell("c").unwrap();
    for l in [a, b, ok] {
        ed.add_shape(c, l, Shape::Rect(Rect::new(0, 0, 10, 10)))
            .unwrap();
    }
    ed.commit();
    let err = gds::write(doc.library(), &LayerMap::new(), &fixed_time())
        .unwrap_err()
        .to_string();
    assert!(err.contains("enigma, mystery"), "{err}");
}

#[test]
fn gds_unknown_numbers_become_numeric_layers() {
    let mut doc = Document::new(Library::new("x", 1000));
    let l = doc.layer("12/3");
    let mut ed = doc.edit("x");
    let c = ed.create_cell("c").unwrap();
    ed.add_shape(c, l, Shape::Rect(Rect::new(0, 0, 10, 10)))
        .unwrap();
    ed.commit();
    let bytes = gds::write(doc.library(), &LayerMap::new(), &fixed_time()).unwrap();
    let back = gds::read(&bytes, &LayerMap::from_technology(&tech()))
        .unwrap()
        .library;
    assert!(back.find_layer("12/3").is_some());
}

#[test]
fn gds_rejects_damaged_files() {
    let map = LayerMap::new();
    let good = gds::write(&sample(), &map_for_sample(), &fixed_time()).unwrap();
    assert!(matches!(gds::read(&[], &map), Err(Error::Gds { .. })));
    assert!(matches!(
        gds::read(b"hello world!", &map),
        Err(Error::Gds { .. })
    ));
    let truncated = &good[..good.len() / 2];
    let err = gds::read(truncated, &map).unwrap_err().to_string();
    assert!(
        err.contains("truncated") || err.contains("middle of a record"),
        "{err}"
    );
}

fn map_for_sample() -> LayerMap {
    LayerMap::from_technology(&tech())
}

#[test]
fn coordinates_beyond_32_bits_cannot_be_exported() {
    let mut doc = Document::new(Library::new("x", 1000));
    let l = doc.layer("poly");
    let mut ed = doc.edit("x");
    let c = ed.create_cell("c").unwrap();
    ed.add_shape(c, l, Shape::Rect(Rect::new(0, 0, 5_000_000_000, 10)))
        .unwrap();
    ed.commit();
    let err = gds::write(doc.library(), &map_for_sample(), &fixed_time()).unwrap_err();
    assert!(err.to_string().contains("too large"), "{err}");
}

#[test]
fn timestamps_convert_from_unix_time() {
    let t = Timestamp::from_unix(1_798_761_600 + 86_400 * 59 + 3661);
    assert_eq!((t.year, t.month, t.day), (2027, 3, 1));
    assert_eq!((t.hour, t.minute, t.second), (1, 1, 1));
    let leap = Timestamp::from_unix(951_782_400); // 2000-02-29
    assert_eq!((leap.year, leap.month, leap.day), (2000, 2, 29));
}

// ----------------------------------------------------------------- legacy --

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/legacy")
        .join(name)
}

#[test]
fn legacy_not_gate_imports_exactly() {
    let loaded = legacy::load(&fixture("NOT_GATE.txt"), &tech()).unwrap();
    assert!(loaded.warnings.is_empty());
    let lib = &loaded.library;
    assert_eq!(lib.technology(), Some("iclp-edu"));
    let cell = lib.cell(lib.find_cell("NOT_GATE").unwrap()).unwrap();
    assert_eq!(cell.shape_count(), 14);
    let count = |layer: &str| {
        let l = lib.find_layer(layer).unwrap();
        cell.shapes().filter(|(_, sl, _)| *sl == l).count()
    };
    assert_eq!(
        [
            count("ndiff"),
            count("pdiff"),
            count("poly"),
            count("contact"),
            count("metal1")
        ],
        [1, 1, 2, 4, 6]
    );
    // [240, 100, 280, 380]Poly: 20 px = 1 lambda = 100 nm, y flipped.
    let poly = lib.find_layer("poly").unwrap();
    assert!(cell.shapes().any(
        |(_, l, s)| l == poly && *s == Shape::Rect(Rect::new(12 * L, -19 * L, 14 * L, -5 * L))
    ));
    // The PMOS (p+) sits above the NMOS (n+), as it did on screen.
    let top_of = |layer: &str| {
        let l = lib.find_layer(layer).unwrap();
        cell.shapes()
            .find(|(_, sl, _)| *sl == l)
            .unwrap()
            .2
            .bbox()
            .y1
    };
    assert!(top_of("pdiff") > top_of("ndiff"));
}

#[test]
fn every_legacy_test_file_imports() {
    let mut names: Vec<_> = std::fs::read_dir(fixture(""))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    names.sort();
    assert_eq!(names.len(), 10);
    for path in names {
        let loaded =
            legacy::load(&path, &tech()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let lib = &loaded.library;
        let (_, cell) = lib.cells().next().unwrap();
        assert!(cell.shape_count() > 0, "{}", path.display());
        // And every one survives a trip through GDSII.
        let map = LayerMap::from_technology(&tech());
        let bytes = gds::write(lib, &map, &fixed_time()).unwrap();
        let back = gds::read(&bytes, &map).unwrap().library;
        assert_eq!(
            fingerprint(&back, false),
            fingerprint(lib, false),
            "{}",
            path.display()
        );
    }
}

#[test]
fn legacy_substrate_is_skipped_with_an_explanation() {
    let loaded = legacy::load(&fixture("2_BIT_ADDER.txt"), &tech()).unwrap();
    assert_eq!(loaded.warnings.len(), 1);
    assert!(
        loaded.warnings[0].contains("7 P-substrate rectangles"),
        "{:?}",
        loaded.warnings
    );
    let (_, cell) = loaded.library.cells().next().unwrap();
    assert_eq!(cell.shape_count(), 181 + 318 + 177 + 34 + 34);
}

#[test]
fn legacy_cell_names_are_cleaned_up() {
    let loaded = legacy::load(&fixture("FULL_ADDER(messy).txt"), &tech()).unwrap();
    assert!(loaded.library.find_cell("FULL_ADDER_messy_").is_some());
}

#[test]
fn legacy_errors_name_the_line() {
    let t = tech();
    let head = "1080.0\n1920.0\n20.0\n1.0\n";
    let cases = [
        (
            format!("{head}[0, 0, 20, 20]Poly\n[0, 0, 20, 20]Unobtainium\n"),
            "line 6",
            "Unobtainium",
        ),
        (
            "1080.0\n1920.0\n30.0\n1.0\n[0, 0, 30, 10]Poly\n".to_owned(),
            "line 5",
            "not a whole number of database units",
        ),
        (
            format!("{head}[0, 0, 20]Poly\n"),
            "line 5",
            "expected 4 coordinates",
        ),
        (format!("{head}hello\n"), "line 5", "expected a line like"),
        (
            "1080.0\n1920.0\nbig\n1.0\n".to_owned(),
            "line 3",
            "grid size",
        ),
        ("1080.0\n".to_owned(), "line 0", "ends before"),
    ];
    for (text, line, needle) in cases {
        let err = legacy::import(&text, "x", &t).unwrap_err().to_string();
        assert!(err.contains(line) && err.contains(needle), "{err}");
    }
}

#[test]
fn legacy_import_needs_a_lambda_technology() {
    let mut t = tech();
    t.lambda = None;
    let err = legacy::import("1\n1\n20\n1\n", "x", &t)
        .unwrap_err()
        .to_string();
    assert!(err.contains("no lambda"), "{err}");
}

// ---------------------------------------------------------------- formats --

#[test]
fn formats_are_chosen_by_extension() {
    let f = |p: &str| Format::from_path(std::path::Path::new(p));
    assert_eq!(f("a/b.iclp").unwrap(), Format::Native);
    assert_eq!(f("chip.GDS").unwrap(), Format::Gds);
    assert_eq!(f("chip.oas").unwrap(), Format::Oasis);
    assert_eq!(f("chip.OASIS").unwrap(), Format::Oasis);
    assert_eq!(f("chip.cif").unwrap(), Format::Cif);
    assert_eq!(f("old.txt").unwrap(), Format::Legacy);
    assert!(f("photo.png").is_err());
}

#[test]
#[ignore = "prints the sample design, used to refresh fixtures/orientations.iclp"]
fn print_sample() {
    print!("{}", native::to_string(&sample()));
}

/// Every bundled example opens cleanly, is saved exactly as ICLP would save
/// it, uses only its technology's layers, and has one top cell named after the file.
#[test]
fn examples_are_well_formed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "iclp") {
            continue;
        }
        let name = path.file_stem().unwrap().to_str().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lib = native::from_str(&text)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .library;
        assert_eq!(native::to_string(&lib), text, "{name}: not in saved form");
        assert_eq!(lib.name(), name);
        let real = ["sky130", "gf180mcu"].into_iter();
        let mut real = real.filter(|t| name.starts_with(&format!("{t}_")));
        let technology = real.next().unwrap_or("iclp-edu");
        assert_eq!(lib.technology(), Some(technology), "{name}");
        let tech = iclp_tech::bundled(technology).unwrap();
        for (_, layer) in lib.layer_names() {
            assert!(tech.layer(layer).is_some(), "{name}: unknown layer {layer}");
        }
        let tops = lib.top_cells();
        assert_eq!(tops.len(), 1, "{name}: expected one top cell");
        assert_eq!(lib.cell(tops[0]).unwrap().name(), name);
        // A processor is only a schematic.
        let drawn = match name {
            "riscv32" => lib.cell(tops[0]).unwrap().schematic().is_some(),
            _ => lib.flat_shape_count(tops[0]) > 0,
        };
        assert!(drawn, "{name} is empty");
        seen += 1;
    }
    assert!(seen >= 10, "only {seen} examples found");
}

#[test]
fn native_labels_survive_and_need_version_2() {
    let mut doc = Document::new(sample());
    let id = doc.library().top_cells()[0];
    let mut ed = doc.edit("label");
    let layer = ed.layer("metal1");
    for (text, pin) in [("VDD", true), ("carry", false)] {
        let label = iclp_db::Label {
            layer,
            text: text.into(),
            at: Point::new(-5, 7),
            pin,
        };
        ed.add_label(id, label).unwrap();
    }
    ed.commit();
    let text = native::to_string(doc.library());
    // Older versions of ICLP then say that they are too old.
    assert!(text.contains("format_version: 2,"));
    assert!(text.contains(r#"(text: "carry", layer: "metal1", at: (-5, 7), pin: false),"#));
    let back = native::from_str(&text).unwrap().library;
    assert_eq!(native::to_string(&back), text);

    let bad = native::from_str(&text.replace("carry", "two words")).unwrap_err();
    assert!(bad.to_string().contains("two words"), "{bad}");
}

#[test]
fn how_a_cell_was_generated_survives_and_needs_version_3() {
    let mut doc = Document::new(sample());
    let id = doc.library().top_cells()[0];
    let made = iclp_db::Generated {
        generator: "transistor".into(),
        version: 1,
        params: [("device", "nmos"), ("fingers", "2")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into(),
    };
    let mut ed = doc.edit("generate");
    ed.set_generated(id, Some(made.clone())).unwrap();
    ed.commit();
    let text = native::to_string(doc.library());
    assert!(text.contains("format_version: 3,"));
    let back = native::from_str(&text).unwrap().library;
    let cell = back.cell(back.top_cells()[0]).unwrap();
    assert_eq!(cell.generated(), Some(&made));
    assert_eq!(native::to_string(&back), text);
    doc.undo();
    assert_eq!(
        native::to_string(doc.library()),
        native::to_string(&sample())
    );
}

#[test]
fn a_schematic_with_buses_needs_version_6() {
    use iclp_db::{Schematic, SchematicPart, Symbol};
    let sample = sample();
    let (top, inner) = {
        let top = sample.top_cells()[0];
        let mut cells = sample.cells().map(|(id, _)| id);
        (top, cells.find(|c| *c != top).unwrap())
    };
    let cell = |copies| Symbol::Cell {
        cell: inner,
        left: vec!["A".into()],
        right: vec!["Y".into()],
        copies,
    };
    for (symbol, version) in [
        (cell(1), 5),
        (cell(8), 6),
        (Symbol::Pin("A[7]".into()), 5),
        (Symbol::Pin("A[7:0]".into()), 6),
        (Symbol::Name("A,GND*2".into()), 6),
    ] {
        let mut doc = Document::new(sample.clone());
        let drawn = Schematic {
            parts: vec![SchematicPart {
                symbol,
                place: Transform::IDENTITY,
            }],
            wires: Vec::new(),
        };
        let mut ed = doc.edit("draw");
        ed.set_schematic(top, Some(drawn.clone())).unwrap();
        ed.commit();
        let text = native::to_string(doc.library());
        assert!(text.contains(&format!("format_version: {version},")));
        assert_eq!(text.contains("copies"), text.contains("copies: 8"));
        let back = native::from_str(&text).unwrap().library;
        let there = back.cell(back.top_cells()[0]).unwrap();
        let symbols = &there.schematic().unwrap().parts;
        assert_eq!(symbols.len(), 1);
        assert_eq!(native::to_string(&back), text);
    }
}

#[test]
fn a_schematic_survives_and_needs_version_5() {
    use iclp_db::{Schematic, SchematicPart, Segment, Symbol};
    let mut doc = Document::new(sample());
    let id = doc.library().top_cells()[0];
    let part = |symbol, x, y| SchematicPart {
        symbol,
        place: Transform::new(Orientation::MXR90, Point::new(x, y)),
    };
    let device = Symbol::Transistor {
        device: "nmos".into(),
        width: 800,
        length: 200,
    };
    let drawn = Schematic {
        parts: vec![
            part(device, 0, 0),
            part(Symbol::Supply("GND".into()), 0, -2),
            part(Symbol::Pin("A".into()), -4, 0),
            part(Symbol::Name("carry".into()), 0, 3),
        ],
        wires: vec![Segment::new(Point::new(-4, 0), Point::new(-2, 0)).unwrap()],
    };
    let mut ed = doc.edit("draw");
    ed.set_schematic(id, Some(drawn.clone())).unwrap();
    ed.commit();
    let text = native::to_string(doc.library());
    assert!(text.contains("format_version: 5,"));
    assert!(
        text.contains("\n                ((-4, 0), (-2, 0)),\n"),
        "{text}"
    );
    let back = native::from_str(&text).unwrap().library;
    let cell = back.cell(back.top_cells()[0]).unwrap();
    assert_eq!(cell.schematic(), Some(&drawn));
    assert_eq!(native::to_string(&back), text);
    for (from, to) in [
        ("((-4, 0), (-2, 0))", "((-4, 0), (-2, 1))"),
        ("((-4, 0), (-2, 0))", "((-4, 0), (-4, 0))"),
        ("((-4, 0), (-2, 0))", "((-4, 0), (-2000000, 0))"),
        ("Pin(\"A\")", "Pin(\"a b\")"),
        ("width: 800", "width: 0"),
    ] {
        let bad = text.replace(from, to);
        assert_ne!(bad, text);
        assert!(native::from_str(&bad).is_err(), "{to}");
    }
    doc.undo();
    assert_eq!(
        native::to_string(doc.library()),
        native::to_string(&sample())
    );
}

#[test]
fn arrays_survive_in_every_format_and_need_version_4() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/arrays.iclp");
    let lib = native::load(path.as_ref()).unwrap().library;
    let text = native::to_string(&lib);
    assert!(text.contains("format_version: 4,"));
    let back = native::from_str(&text).unwrap().library;
    assert_eq!(native::to_string(&back), text);
    let bad = text.replacen("columns: 2, rows: 1", "columns: 0, rows: 1", 1);
    assert_ne!(bad, text);
    let bad = native::from_str(&bad).unwrap_err().to_string();
    assert!(bad.contains("copies"), "{bad}");

    let map = LayerMap::from_technology(&tech());
    let bytes = gds::write(&lib, &map, &fixed_time()).unwrap();
    let gds = gds::read(&bytes, &map).unwrap();
    assert!(gds.warnings.is_empty(), "{:?}", gds.warnings);
    let top = |l: &Library| l.top_cells()[0];
    let arrays = |l: &Library| {
        let cell = l.cell(top(l)).unwrap();
        cell.instances().filter(|(_, i)| i.array.is_some()).count()
    };
    assert_eq!(arrays(&gds.library), 8);
    for name in ["poly", "metal1"] {
        let of = |l: &Library| l.region(top(l), l.find_layer(name).unwrap()).unwrap();
        assert_eq!(of(&gds.library), of(&lib), "{name}");
    }
}
