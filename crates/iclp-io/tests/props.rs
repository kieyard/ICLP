// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{Document, Instance, Library, Shape};
use iclp_geom::{Orientation, Point, Rect, Transform};
use iclp_io::cif;
use iclp_io::gds::{self, LayerMap, Timestamp, WriteOptions};
use iclp_io::{native, oasis};
use proptest::prelude::*;

#[derive(Debug, Clone)]
struct CellSpec {
    rects: Vec<(usize, i64, i64, i64, i64)>,
    /// (index of an earlier cell, orientation, x, y)
    instances: Vec<(usize, usize, i64, i64)>,
}

fn cell_spec() -> impl Strategy<Value = CellSpec> {
    let coord = -1_000_000i64..1_000_000;
    let rects = prop::collection::vec(
        (
            0usize..3,
            coord.clone(),
            coord.clone(),
            1i64..5000,
            1i64..5000,
        ),
        0..6,
    );
    let insts = prop::collection::vec((0usize..64, 0usize..8, coord.clone(), coord), 0..4);
    (rects, insts).prop_map(|(rects, instances)| CellSpec { rects, instances })
}

fn build(specs: &[CellSpec]) -> Library {
    let mut doc = Document::new(Library::new("prop", 1000).with_technology("iclp-edu"));
    let layers = [doc.layer("poly"), doc.layer("metal1"), doc.layer("ndiff")];
    let mut ed = doc.edit("build");
    let mut ids = Vec::new();
    for (i, spec) in specs.iter().enumerate() {
        let id = ed.create_cell(&format!("C{i}")).unwrap();
        for &(l, x, y, w, h) in &spec.rects {
            ed.add_shape(id, layers[l], Shape::Rect(Rect::new(x, y, x + w, y + h)))
                .unwrap();
        }
        if !ids.is_empty() {
            for &(target, o, x, y) in &spec.instances {
                let master = ids[target % ids.len()];
                let t = Transform::new(Orientation::ALL[o], Point::new(x, y));
                let mut inst = Instance::new(master, t);
                inst.name = Some(format!("I{x}"));
                ed.add_instance(id, inst).unwrap();
            }
        }
        ids.push(id);
    }
    ed.commit();
    doc.into_library()
}

fn summary(lib: &Library, names: bool) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<_> = lib
        .cells()
        .map(|(_, c)| {
            let mut items: Vec<String> = c
                .shapes()
                .map(|(_, l, s)| format!("{} {s:?}", lib.layer_name(l).unwrap()))
                .chain(c.instances().map(|(_, i)| {
                    let n = if names { i.name.clone() } else { None };
                    format!(
                        "{} {:?} {n:?}",
                        lib.cell(i.cell).unwrap().name(),
                        i.transform
                    )
                }))
                .collect();
            items.sort();
            (c.name().to_owned(), items)
        })
        .collect();
    out.sort();
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn random_designs_survive_every_format(specs in prop::collection::vec(cell_spec(), 1..6)) {
        let lib = build(&specs);

        let text = native::to_string(&lib);
        let back = native::from_str(&text).unwrap().library;
        prop_assert_eq!(summary(&back, true), summary(&lib, true));

        let map = LayerMap::from_technology(&iclp_tech::bundled("iclp-edu").unwrap());
        let opts = WriteOptions { timestamp: Timestamp::from_unix(0) };
        let bytes = gds::write(&lib, &map, &opts).unwrap();
        let back = gds::read(&bytes, &map).unwrap().library;
        prop_assert_eq!(summary(&back, false), summary(&lib, false));
        // Writing what was read gives the same bytes.
        prop_assert_eq!(gds::write(&back, &map, &opts).unwrap(), bytes);

        let bytes = oasis::write(&lib, &map).unwrap();
        let back = oasis::read(&bytes, &map).unwrap().library;
        prop_assert_eq!(summary(&back, false), summary(&lib, false));
        prop_assert_eq!(oasis::write(&back, &map).unwrap(), bytes);

        let map = cif::LayerMap::from_technology(&iclp_tech::bundled("iclp-edu").unwrap());
        let text = cif::write(&lib, &map).unwrap();
        let back = cif::read(text.as_bytes(), &map).unwrap().library;
        prop_assert_eq!(summary(&back, false), summary(&lib, false));
    }

    #[test]
    fn readers_never_panic_on_garbage(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        let _ = gds::read(&bytes, &LayerMap::new());
        let _ = cif::read(&bytes, &cif::LayerMap::new());
        let _ = native::from_str(&String::from_utf8_lossy(&bytes));
        // Behind a good start, so that the records themselves are read.
        let mut file = b"%SEMI-OASIS\r\n\x01\x031.0\x00\x64\x01\x0e\x01A".to_vec();
        file.extend(&bytes);
        let _ = oasis::read(&file, &LayerMap::new());
    }

    #[test]
    fn readers_never_panic_on_corrupted_files(
        specs in prop::collection::vec(cell_spec(), 1..4),
        flips in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
    ) {
        let lib = build(&specs);
        let map = LayerMap::new();
        let mut named = LayerMap::new();
        named.insert("poly", 1, 0);
        named.insert("metal1", 2, 0);
        named.insert("ndiff", 3, 0);
        let mut bytes = gds::write(&lib, &named, &WriteOptions::default()).unwrap();
        let mut text = native::to_string(&lib).into_bytes();
        let edu = cif::LayerMap::from_technology(&iclp_tech::bundled("iclp-edu").unwrap());
        let mut cif_text = cif::write(&lib, &edu).unwrap().into_bytes();
        let mut oas = oasis::write(&lib, &named).unwrap();
        for (i, b) in &flips {
            let n = oas.len();
            oas[i.index(n)] = *b;
            let n = bytes.len();
            bytes[i.index(n)] = *b;
            let n = text.len();
            text[i.index(n)] = *b;
            let n = cif_text.len();
            cif_text[i.index(n)] = *b;
        }
        let _ = cif::read(&cif_text, &edu);
        let _ = gds::read(&bytes, &map);
        let _ = oasis::read(&oas, &map);
        let _ = native::from_str(&String::from_utf8_lossy(&text));
    }
}
