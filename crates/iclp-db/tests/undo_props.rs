// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]
//! Random edit sequences: undo/redo must restore exact states, and the
//! spatial index must always agree with the stored shapes.
use iclp_db::*;
use iclp_geom::{Orientation, Point, Rect, Transform};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Op {
    AddShape {
        cell: usize,
        layer: usize,
        r: (i64, i64, i64, i64),
    },
    RemoveShape {
        cell: usize,
        pick: usize,
    },
    MoveShape {
        cell: usize,
        pick: usize,
        dx: i64,
    },
    AddInstance {
        parent: usize,
        child: usize,
        orient: usize,
    },
    RemoveInstance {
        cell: usize,
        pick: usize,
    },
    Undo,
    Redo,
}

fn arb_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0..3usize, 0..2usize, (0..50i64, 0..50i64, 0..50i64, 0..50i64))
            .prop_map(|(cell, layer, r)| Op::AddShape { cell, layer, r }),
        2 => (0..3usize, any::<usize>()).prop_map(|(cell, pick)| Op::RemoveShape { cell, pick }),
        2 => (0..3usize, any::<usize>(), -20..20i64)
            .prop_map(|(cell, pick, dx)| Op::MoveShape { cell, pick, dx }),
        2 => (0..3usize, 0..3usize, 0..8usize)
            .prop_map(|(parent, child, orient)| Op::AddInstance { parent, child, orient }),
        1 => (0..3usize, any::<usize>()).prop_map(|(cell, pick)| Op::RemoveInstance { cell, pick }),
        2 => Just(Op::Undo),
        1 => Just(Op::Redo),
    ]
}

type Snapshot = Vec<(
    String,
    Vec<(ShapeId, LayerId, Shape)>,
    Vec<(InstanceId, Instance)>,
)>;

fn snapshot(lib: &Library) -> Snapshot {
    lib.cells()
        .map(|(_, c)| {
            (
                c.name().to_owned(),
                c.shapes().map(|(i, l, s)| (i, l, s.clone())).collect(),
                c.instances().map(|(i, inst)| (i, inst.clone())).collect(),
            )
        })
        .collect()
}

fn check_index(lib: &Library) {
    for (_, cell) in lib.cells() {
        for (id, layer, shape) in cell.shapes() {
            assert!(
                cell.shapes_touching(layer, shape.bbox())
                    .any(|(i, _)| i == id),
                "shape {id:?} missing from index"
            );
        }
        let indexed: usize = cell
            .layers()
            .map(|l| {
                cell.shapes_touching(l, Rect::new(-1000, -1000, 1000, 1000))
                    .count()
            })
            .sum();
        assert_eq!(indexed, cell.shape_count(), "stale index entries");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn undo_redo_restores_exact_states(ops in prop::collection::vec(arb_op(), 1..40)) {
        let mut doc = Document::new(Library::new("l", 1000));
        let layers = [doc.layer("a"), doc.layer("b")];
        let mut ed = doc.edit("setup");
        let cells = [ed.create_cell("c0").unwrap(), ed.create_cell("c1").unwrap(), ed.create_cell("c2").unwrap()];
        ed.commit();
        let base = snapshot(doc.library());

        // history[i] = snapshot after i committed transactions on the current branch.
        let mut history = vec![base];
        let mut pos = 0;

        for op in ops {
            match op {
                Op::Undo => {
                    // The setup transaction is position 0; don't undo past it.
                    if pos > 0 { doc.undo(); pos -= 1; }
                }
                Op::Redo => {
                    if doc.redo().is_some() { pos += 1; }
                }
                other => {
                    let mut ed = doc.edit("op");
                    let ok = match other {
                        Op::AddShape { cell, layer, r } => {
                            let rect = Rect::new(r.0, r.1, r.2, r.3);
                            ed.add_shape(cells[cell], layers[layer], Shape::Rect(rect)).is_ok()
                        }
                        Op::RemoveShape { cell, pick } => {
                            let ids: Vec<_> = ed.library().cell(cells[cell]).unwrap().shapes().map(|s| s.0).collect();
                            !ids.is_empty() && ed.remove_shape(cells[cell], ids[pick % ids.len()]).is_ok()
                        }
                        Op::MoveShape { cell, pick, dx } => {
                            let ids: Vec<_> = ed.library().cell(cells[cell]).unwrap().shapes().map(|s| s.0).collect();
                            !ids.is_empty()
                                && ed.transform_shape(cells[cell], ids[pick % ids.len()], &Transform::translate(dx, 0)).is_ok()
                        }
                        Op::AddInstance { parent, child, orient } => {
                            let t = Transform::new(Orientation::ALL[orient], Point::new(5, 5));
                            ed.add_instance(cells[parent], Instance::new(cells[child], t)).is_ok()
                        }
                        Op::RemoveInstance { cell, pick } => {
                            let ids: Vec<_> = ed.library().cell(cells[cell]).unwrap().instances().map(|i| i.0).collect();
                            !ids.is_empty() && ed.remove_instance(cells[cell], ids[pick % ids.len()]).is_ok()
                        }
                        Op::Undo | Op::Redo => unreachable!(),
                    };
                    if ok {
                        ed.commit();
                        history.truncate(pos + 1);
                        pos += 1;
                        history.push(snapshot(doc.library()));
                    } else {
                        drop(ed);
                    }
                }
            }
            prop_assert_eq!(&snapshot(doc.library()), &history[pos]);
            check_index(doc.library());
            // No cell ever contains itself.
            for &c in &cells {
                for (_, inst) in doc.library().cell(c).unwrap().instances() {
                    prop_assert!(!doc.library().contains_cell(inst.cell, c));
                }
            }
        }

        while pos > 0 { doc.undo(); pos -= 1; }
        prop_assert_eq!(&snapshot(doc.library()), &history[0]);
    }
}
