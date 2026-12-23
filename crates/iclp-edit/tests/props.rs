// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::Library;
use iclp_edit::{EditSession, Item, Modifiers, Pointer, Tool};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Action {
    Tool(u8),
    Layer(u8),
    Pointer(u8, i16, i16, bool),
    Undo,
    Redo,
    Delete,
    SelectAll,
    Cancel,
    Hide(u8, bool),
    Snap(bool),
}

fn action() -> impl Strategy<Value = Action> {
    prop_oneof![
        1 => (0u8..3).prop_map(Action::Tool),
        1 => (0u8..3).prop_map(Action::Layer),
        12 => (0u8..3, -30i16..30, -30i16..30, any::<bool>())
            .prop_map(|(k, x, y, s)| Action::Pointer(k, x, y, s)),
        2 => Just(Action::Undo),
        1 => Just(Action::Redo),
        1 => Just(Action::Delete),
        1 => Just(Action::SelectAll),
        1 => Just(Action::Cancel),
        1 => (0u8..3, any::<bool>()).prop_map(|(l, h)| Action::Hide(l, h)),
        1 => any::<bool>().prop_map(Action::Snap),
    ]
}

/// Everything about the edited cell, independent of ids.
fn snapshot(s: &EditSession) -> Vec<String> {
    let lib = s.library();
    let mut v: Vec<String> = lib
        .cell(s.cell())
        .unwrap()
        .shapes()
        .map(|(_, l, sh)| format!("{} {:?}", lib.layer_name(l).unwrap(), sh))
        .collect();
    v.sort();
    v
}

const LAYERS: [&str; 3] = ["metal1", "poly", "contact"];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn random_editing_keeps_the_session_consistent(actions in prop::collection::vec(action(), 1..80)) {
        let mut s = EditSession::open(Library::new("p", 1000), "metal1");
        s.set_pick_tolerance(20);
        let initial = snapshot(&s);
        for a in &actions {
            match *a {
                Action::Tool(t) => s.set_tool([Tool::Select, Tool::Box, Tool::Move][t as usize]),
                Action::Layer(l) => s.set_active_layer(LAYERS[l as usize]),
                Action::Pointer(k, x, y, shift) => {
                    let kind = [Pointer::Down, Pointer::Move, Pointer::Up][k as usize];
                    let m = if shift { Modifiers::SHIFT } else { Modifiers::NONE };
                    s.pointer(kind, [f64::from(x) * 37.0, f64::from(y) * 41.0], m);
                }
                Action::Undo => { s.undo(); }
                Action::Redo => { s.redo(); }
                Action::Delete => s.delete_selection(),
                Action::SelectAll => s.select_all(),
                Action::Cancel => s.cancel(),
                Action::Hide(l, h) => {
                    let id = s.library().find_layer(LAYERS[l as usize]);
                    if let Some(id) = id { s.set_hidden(id, h); }
                }
                Action::Snap(on) => s.grid_mut().snap = on,
            }
            // The selection only ever refers to things that exist.
            let cell = s.library().cell(s.cell()).unwrap();
            for item in s.selection().iter() {
                match item {
                    Item::Shape(id) => prop_assert!(cell.shape(id).is_some()),
                    Item::Instance(id) => prop_assert!(cell.instance(id).is_some()),
                    Item::Label(id) => prop_assert!(cell.label(id).is_some()),
                }
            }
            // Every drawn rectangle has an area.
            for (_, _, sh) in cell.shapes() {
                prop_assert!(!sh.bbox().is_empty());
            }
        }
        // Undoing everything returns to the start; redoing the same number
        // of steps returns to the end. (Edits already undone during the run
        // stay on the redo stack beyond that, so "redo everything" would go
        // further.)
        let end = snapshot(&s);
        let mut undone = 0;
        while s.undo().is_some() {
            undone += 1;
        }
        prop_assert_eq!(snapshot(&s), initial);
        for _ in 0..undone {
            prop_assert!(s.redo().is_some());
        }
        prop_assert_eq!(snapshot(&s), end);
    }
}
