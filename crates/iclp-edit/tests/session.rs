// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{Document, Generated, Instance, Library, Shape};
use iclp_edit::{
    CutRequest, EditSession, Item, Modifiers, Overlay, Pointer, Stamp, Tool, Viewport,
};
use iclp_geom::{Point, Rect, Transform};

const L: f64 = 100.0; // one lambda in DBU; the session's default grid

fn at(x: f64, y: f64) -> [f64; 2] {
    [x * L, y * L]
}

fn new_session() -> EditSession {
    EditSession::open(Library::new("t", 1000), "metal1")
}

fn drag(s: &mut EditSession, from: [f64; 2], to: [f64; 2], m: Modifiers) {
    s.pointer(Pointer::Down, from, m);
    s.pointer(
        Pointer::Move,
        [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0],
        m,
    );
    s.pointer(Pointer::Move, to, m);
    s.pointer(Pointer::Up, to, m);
}

fn click(s: &mut EditSession, p: [f64; 2], m: Modifiers) {
    s.pointer(Pointer::Down, p, m);
    s.pointer(Pointer::Up, p, m);
}

fn rects(s: &EditSession) -> Vec<(String, Rect)> {
    let lib = s.library();
    let mut v: Vec<_> = lib
        .cell(s.cell())
        .unwrap()
        .shapes()
        .map(|(_, l, sh)| (lib.layer_name(l).unwrap().to_owned(), sh.bbox()))
        .collect();
    v.sort_by_key(|(n, r)| (n.clone(), r.x0, r.y0));
    v
}

fn r(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
    Rect::new(
        (x0 * L) as i64,
        (y0 * L) as i64,
        (x1 * L) as i64,
        (y1 * L) as i64,
    )
}

/// A metal plate with a contact on it, and a poly strip off to the side.
fn plate_and_contact() -> EditSession {
    let mut s = new_session();
    s.set_tool(Tool::Box);
    drag(&mut s, at(0.0, 0.0), at(10.0, 10.0), Modifiers::NONE);
    s.set_active_layer("contact");
    drag(&mut s, at(4.0, 4.0), at(6.0, 6.0), Modifiers::NONE);
    s.set_active_layer("poly");
    drag(&mut s, at(20.0, 0.0), at(22.0, 10.0), Modifiers::NONE);
    s.set_tool(Tool::Select);
    s.cancel();
    s
}

fn selected_layers(s: &EditSession) -> Vec<String> {
    let lib = s.library();
    let cell = lib.cell(s.cell()).unwrap();
    s.selection()
        .iter()
        .map(|i| match i {
            Item::Shape(id) => lib
                .layer_name(cell.shape(id).unwrap().0)
                .unwrap()
                .to_owned(),
            Item::Instance(_) => "instance".to_owned(),
            Item::Label(_) => "label".to_owned(),
        })
        .collect()
}

// ------------------------------------------------------------------ box tool

#[test]
fn box_tool_draws_a_snapped_rectangle_by_dragging() {
    let mut s = new_session();
    s.set_tool(Tool::Box);
    // Cursor positions slightly off-grid snap to whole lambdas.
    drag(&mut s, [-12.0, 38.0], [412.0, 260.0], Modifiers::NONE);
    assert_eq!(rects(&s), [("metal1".into(), Rect::new(0, 0, 400, 300))]);
    assert_eq!(s.selection().len(), 1);
    assert_eq!(
        s.message(),
        Some("Drew a 400 nm × 300 nm rectangle on metal1")
    );
    assert_eq!(s.document().undo_label(), Some("Draw rectangle on metal1"));
}

#[test]
fn box_tool_also_works_with_two_clicks() {
    let mut s = new_session();
    s.set_tool(Tool::Box);
    click(&mut s, at(1.0, 1.0), Modifiers::NONE);
    assert!(rects(&s).is_empty());
    assert_eq!(
        s.message(),
        Some("Click again to place the opposite corner")
    );
    s.pointer(Pointer::Move, at(5.0, 3.0), Modifiers::NONE);
    assert_eq!(
        s.overlays()[0],
        Overlay::Ghost {
            layer: s.active_layer(),
            rect: r(1.0, 1.0, 5.0, 3.0)
        }
    );
    click(&mut s, at(5.0, 3.0), Modifiers::NONE);
    assert_eq!(rects(&s), [("metal1".into(), r(1.0, 1.0, 5.0, 3.0))]);
}

#[test]
fn a_flat_box_explains_itself_and_changes_nothing() {
    let mut s = new_session();
    s.set_tool(Tool::Box);
    drag(&mut s, at(0.0, 0.0), at(5.0, 0.0), Modifiers::NONE);
    assert!(rects(&s).is_empty());
    assert!(!s.document().can_undo());
    assert!(s.message().unwrap().contains("both a width and a height"));
}

#[test]
fn undo_and_redo_drawing() {
    let mut s = new_session();
    s.set_tool(Tool::Box);
    drag(&mut s, at(0.0, 0.0), at(2.0, 2.0), Modifiers::NONE);
    let rev = s.revision();
    assert_eq!(s.undo().as_deref(), Some("Draw rectangle on metal1"));
    assert!(rects(&s).is_empty());
    // The undone rectangle is no longer selected.
    assert!(s.selection().is_empty());
    assert!(s.revision() > rev);
    s.redo();
    assert_eq!(rects(&s).len(), 1);
    assert_eq!(s.message(), Some("Redid: Draw rectangle on metal1"));
}

// --------------------------------------------------------------- select tool

#[test]
fn clicking_picks_the_smallest_thing_first_and_again_goes_deeper() {
    let mut s = plate_and_contact();
    click(&mut s, at(5.0, 5.0), Modifiers::NONE);
    assert_eq!(selected_layers(&s), ["contact"]);
    assert_eq!(
        s.message(),
        Some("Selected a contact shape, 200 nm × 200 nm")
    );
    // Same place again: the metal underneath.
    click(&mut s, at(5.0, 5.0), Modifiers::NONE);
    assert_eq!(selected_layers(&s), ["metal1"]);
    // And again: back round to the contact.
    click(&mut s, at(5.0, 5.0), Modifiers::NONE);
    assert_eq!(selected_layers(&s), ["contact"]);
    // Somewhere else starts fresh.
    click(&mut s, at(1.0, 1.0), Modifiers::NONE);
    assert_eq!(selected_layers(&s), ["metal1"]);
}

#[test]
fn shift_click_adds_and_removes() {
    let mut s = plate_and_contact();
    click(&mut s, at(1.0, 1.0), Modifiers::NONE);
    click(&mut s, at(21.0, 5.0), Modifiers::SHIFT);
    assert_eq!(s.selection().len(), 2);
    assert_eq!(s.message(), Some("Selected 2 shapes"));
    click(&mut s, at(1.0, 1.0), Modifiers::SHIFT);
    assert_eq!(selected_layers(&s), ["poly"]);
}

#[test]
fn clicking_empty_space_clears_the_selection() {
    let mut s = plate_and_contact();
    click(&mut s, at(1.0, 1.0), Modifiers::NONE);
    click(&mut s, at(50.0, 50.0), Modifiers::NONE);
    assert!(s.selection().is_empty());
    // With shift held, an empty click keeps the selection.
    click(&mut s, at(1.0, 1.0), Modifiers::NONE);
    click(&mut s, at(50.0, 50.0), Modifiers::SHIFT);
    assert_eq!(s.selection().len(), 1);
}

#[test]
fn thin_shapes_are_easy_to_hit_with_tolerance() {
    let mut s = plate_and_contact();
    s.set_pick_tolerance(30);
    // 20 DBU to the right of the poly strip's edge at x = 2200.
    click(&mut s, [2220.0, 500.0], Modifiers::NONE);
    assert_eq!(selected_layers(&s), ["poly"]);
    s.set_pick_tolerance(10);
    click(&mut s, [2220.0, 500.0], Modifiers::NONE);
    assert!(s.selection().is_empty());
}

#[test]
fn dragging_a_box_selects_what_is_fully_inside() {
    let mut s = plate_and_contact();
    // Covers the contact and half the plate. It starts on the plate, but the
    // plate is not selected, so this selects rather than moves.
    drag(&mut s, at(3.0, 3.0), at(12.0, 7.0), Modifiers::NONE);
    assert_eq!(selected_layers(&s), ["contact"]);
    // Covers everything.
    drag(&mut s, at(-1.0, -1.0), at(30.0, 11.0), Modifiers::NONE);
    assert_eq!(s.selection().len(), 3);
    // While dragging, the rubber band is shown.
    s.pointer(Pointer::Down, at(40.0, 40.0), Modifiers::NONE);
    s.pointer(Pointer::Move, at(45.0, 42.0), Modifiers::NONE);
    assert_eq!(
        s.overlays(),
        [Overlay::RubberBand(r(40.0, 40.0, 45.0, 42.0))]
    );
    s.cancel();
    assert!(s.overlays().is_empty());
}

#[test]
fn dragging_a_shape_moves_it_by_whole_grid_steps() {
    let mut s = plate_and_contact();
    // Select the poly strip, grab it and drag 3.4 λ right, 1.2 λ up: it
    // moves 3 λ, 1 λ.
    click(&mut s, at(21.0, 5.0), Modifiers::NONE);
    s.pointer(Pointer::Down, at(21.0, 5.0), Modifiers::NONE);
    s.pointer(Pointer::Move, at(23.0, 5.5), Modifiers::NONE);
    let moving = s.overlays();
    assert!(matches!(&moving[0], Overlay::Moving { items, offset }
        if items.len() == 1 && *offset == Point::new(200, 100)));
    s.pointer(Pointer::Up, at(24.4, 6.2), Modifiers::NONE);
    assert!(rects(&s).contains(&("poly".into(), r(23.0, 1.0, 25.0, 11.0))));
    assert_eq!(s.document().undo_label(), Some("Move 1 item"));
    s.undo();
    assert!(rects(&s).contains(&("poly".into(), r(20.0, 0.0, 22.0, 10.0))));
}

#[test]
fn dragging_an_unselected_shape_draws_a_box_instead() {
    let mut s = plate_and_contact();
    let undo_before = s.document().undo_label().map(str::to_owned);
    // Starts on the (unselected) plate: nothing moves, and the box selects
    // the one shape fully inside it, the contact.
    drag(&mut s, at(1.0, 1.0), at(30.0, 30.0), Modifiers::NONE);
    assert_eq!(rects(&s)[1], ("metal1".into(), r(0.0, 0.0, 10.0, 10.0)));
    assert_eq!(s.document().undo_label().map(str::to_owned), undo_before);
    assert_eq!(selected_layers(&s), ["contact"]);
}

#[test]
fn dragging_part_of_a_selection_moves_all_of_it() {
    let mut s = plate_and_contact();
    s.select_all();
    drag(&mut s, at(21.0, 5.0), at(21.0, 25.0), Modifiers::NONE);
    assert_eq!(
        rects(&s),
        [
            ("contact".into(), r(4.0, 24.0, 6.0, 26.0)),
            ("metal1".into(), r(0.0, 20.0, 10.0, 30.0)),
            ("poly".into(), r(20.0, 20.0, 22.0, 30.0)),
        ]
    );
    // One undo puts all three back.
    s.undo();
    assert_eq!(rects(&s)[1], ("metal1".into(), r(0.0, 0.0, 10.0, 10.0)));
}

#[test]
fn hidden_layers_cannot_be_selected() {
    let mut s = plate_and_contact();
    s.select_all();
    let contact = s.library().find_layer("contact").unwrap();
    s.set_hidden(contact, true);
    assert_eq!(s.selection().len(), 2);
    click(&mut s, at(5.0, 5.0), Modifiers::NONE);
    assert_eq!(selected_layers(&s), ["metal1"]);
    s.select_all();
    assert_eq!(s.selection().len(), 2);
    s.set_hidden(contact, false);
    s.select_all();
    assert_eq!(s.selection().len(), 3);
}

// ----------------------------------------------------------------- move tool

#[test]
fn move_tool_grabs_what_is_under_the_pointer_if_nothing_is_selected() {
    let mut s = plate_and_contact();
    s.set_tool(Tool::Move);
    drag(&mut s, at(21.0, 5.0), at(21.0, -5.0), Modifiers::NONE);
    assert!(rects(&s).contains(&("poly".into(), r(20.0, -10.0, 22.0, 0.0))));
    // On empty space with nothing selected, it explains what to do.
    s.cancel();
    s.cancel();
    s.pointer(Pointer::Down, at(50.0, 50.0), Modifiers::NONE);
    assert_eq!(s.message(), Some("Select something to move first"));
}

#[test]
fn move_tool_moves_the_shape_that_is_dragged() {
    let mut s = plate_and_contact();
    click(&mut s, at(1.0, 1.0), Modifiers::NONE); // the plate
    s.set_tool(Tool::Move);
    // Dragging the poly moves the poly, although the plate is selected.
    drag(&mut s, at(21.0, 5.0), at(21.0, -5.0), Modifiers::NONE);
    let now = rects(&s);
    assert!(now.contains(&("poly".into(), r(20.0, -10.0, 22.0, 0.0))));
    assert!(now.contains(&("metal1".into(), r(0.0, 0.0, 10.0, 10.0))));
    // Dragging a selected shape moves everything selected.
    s.select_all();
    drag(&mut s, at(1.0, 1.0), at(2.0, 1.0), Modifiers::NONE);
    let now = rects(&s);
    assert!(now.contains(&("poly".into(), r(21.0, -10.0, 23.0, 0.0))));
    assert!(now.contains(&("metal1".into(), r(1.0, 0.0, 11.0, 10.0))));
}

#[test]
fn replace_all_is_one_undoable_step() {
    let mut s = plate_and_contact();
    let before = rects(&s);
    s.select_all();
    s.replace_all("Show me", &[("poly".into(), r(0.0, 0.0, 2.0, 9.0))]);
    assert_eq!(rects(&s), [("poly".into(), r(0.0, 0.0, 2.0, 9.0))]);
    assert!(s.selection().is_empty());
    assert_eq!(s.undo().as_deref(), Some("Show me"));
    assert_eq!(rects(&s), before);
}

#[test]
fn move_tool_moves_the_selection_from_anywhere() {
    let mut s = plate_and_contact();
    click(&mut s, at(1.0, 1.0), Modifiers::NONE); // the plate
    s.set_tool(Tool::Move);
    drag(&mut s, at(50.0, 50.0), at(52.0, 50.0), Modifiers::NONE);
    assert!(rects(&s).contains(&("metal1".into(), r(2.0, 0.0, 12.0, 10.0))));
}

#[test]
fn instances_are_picked_and_moved_too() {
    let mut doc = Document::new(Library::new("t", 1000));
    let m1 = doc.layer("metal1");
    let mut ed = doc.edit("build");
    let leaf = ed.create_cell("leaf").unwrap();
    ed.add_shape(leaf, m1, Shape::Rect(Rect::new(0, 0, 1000, 1000)))
        .unwrap();
    let top = ed.create_cell("top").unwrap();
    ed.add_instance(top, Instance::new(leaf, Transform::translate(5000, 0)))
        .unwrap();
    ed.commit();
    let mut s = EditSession::open(doc.into_library(), "metal1");
    assert_eq!(s.cell(), top, "the top cell is edited");
    click(&mut s, [5500.0, 500.0], Modifiers::NONE);
    assert_eq!(s.message(), Some("Selected 1 instance"));
    // Dragging the selected instance moves it.
    drag(&mut s, [5500.0, 500.0], [5500.0, 1500.0], Modifiers::NONE);
    let (_, inst) = s.library().cell(top).unwrap().instances().next().unwrap();
    assert_eq!(inst.transform, Transform::translate(5000, 1000));
}

// ------------------------------------------------------------------ commands

#[test]
fn delete_removes_the_selection_in_one_step() {
    let mut s = plate_and_contact();
    s.delete_selection();
    assert_eq!(s.message(), Some("Nothing is selected to delete"));
    drag(&mut s, at(-1.0, -1.0), at(11.0, 11.0), Modifiers::NONE);
    s.delete_selection();
    assert_eq!(rects(&s), [("poly".into(), r(20.0, 0.0, 22.0, 10.0))]);
    assert_eq!(s.document().undo_label(), Some("Delete 2 items"));
    s.undo();
    assert_eq!(rects(&s).len(), 3);
}

#[test]
fn deleting_with_the_button_held_does_not_reselect_the_deleted_shape() {
    // Found by the property test: press on a shape, press Delete, release.
    let mut s = plate_and_contact();
    click(&mut s, at(21.0, 5.0), Modifiers::NONE);
    s.pointer(Pointer::Down, at(21.0, 5.0), Modifiers::NONE);
    s.delete_selection();
    s.pointer(Pointer::Up, at(21.0, 5.0), Modifiers::NONE);
    assert!(s.selection().is_empty());
    assert_eq!(rects(&s).len(), 2);
}

#[test]
fn escape_cancels_then_clears() {
    let mut s = plate_and_contact();
    s.select_all();
    s.set_tool(Tool::Box);
    s.pointer(Pointer::Down, at(30.0, 30.0), Modifiers::NONE);
    s.pointer(Pointer::Move, at(33.0, 33.0), Modifiers::NONE);
    s.cancel(); // abandons the box
    s.pointer(Pointer::Up, at(33.0, 33.0), Modifiers::NONE);
    assert_eq!(rects(&s).len(), 3);
    assert_eq!(s.selection().len(), 3);
    s.cancel(); // nothing in progress: clears the selection
    assert!(s.selection().is_empty());
}

#[test]
fn snapping_can_be_turned_off() {
    let mut s = new_session();
    s.grid_mut().snap = false;
    s.set_tool(Tool::Box);
    drag(&mut s, [3.0, 7.0], [155.4, 81.6], Modifiers::NONE);
    assert_eq!(rects(&s), [("metal1".into(), Rect::new(3, 7, 155, 82))]);
}

#[test]
fn an_empty_library_gets_a_top_cell_without_undo_history() {
    let s = new_session();
    assert_eq!(s.library().cell(s.cell()).unwrap().name(), "top");
    assert!(!s.document().can_undo());
}

// --------------------------------------------- the old NOT gate in a session

#[test]
fn the_imported_not_gate_can_be_edited() {
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../iclp-io/tests/fixtures/legacy/NOT_GATE.txt");
    let lib = iclp_io::legacy::load(&path, &tech).unwrap().library;
    let mut s = EditSession::open(lib, "metal1");
    s.select_all();
    assert_eq!(s.selection().len(), 14);

    // Fit the gate in an 800 × 600 canvas, then click on the poly gate
    // between the two transistors, through screen coordinates.
    let mut view = Viewport::new([800.0, 600.0]);
    view.fit(s.extent().unwrap());
    s.set_pick_tolerance(view.pixels_to_dbu(4.0).round() as i64);
    let poly_gate = view.to_screen([1300.0, -1000.0]);
    s.cancel();
    s.pointer(Pointer::Down, view.to_world(poly_gate), Modifiers::NONE);
    s.pointer(Pointer::Up, view.to_world(poly_gate), Modifiers::NONE);
    assert_eq!(selected_layers(&s), ["poly"]);
    assert_eq!(s.message(), Some("Selected a poly shape, 200 nm × 1.4 µm"));
}

#[test]
fn labels_are_added_picked_moved_and_deleted() {
    let mut s = EditSession::open(Library::new("t", 1000), "metal1");
    s.replace_all("draw", &[("metal1".into(), Rect::new(0, 0, 4000, 1000))]);
    s.set_pick_tolerance(20);
    let click = |s: &mut EditSession, x: f64, y: f64| {
        s.pointer(Pointer::Down, [x, y], Modifiers::NONE);
        s.pointer(Pointer::Up, [x, y], Modifiers::NONE);
    };
    s.set_tool(Tool::Label);
    click(&mut s, 510.0, 480.0);
    let request = s.take_label_request().unwrap();
    assert_eq!((request.at, request.existing), (Point::new(500, 500), None));
    assert!(s.take_label_request().is_none(), "only once");
    let metal1 = s.active_layer();
    assert_eq!(s.layers_at(request.at), [metal1]);
    assert_eq!(
        s.layers_at(Point::new(4000, 1000)),
        [metal1],
        "an edge counts"
    );
    assert!(s.layers_at(Point::new(5000, 500)).is_empty());
    s.put_label(None, "metal1", "VDD", request.at, true)
        .unwrap();
    assert_eq!(s.message(), Some("Added the label VDD"));

    // Clicking its text finds it again, though the shape is there too.
    click(&mut s, 560.0, 520.0);
    let id = s.take_label_request().unwrap().existing;
    assert!(id.is_some());
    let before = s.revision();
    s.put_label(id, "metal1", "VDD", request.at, true).unwrap();
    assert_eq!(s.revision(), before, "nothing changed");

    s.set_tool(Tool::Select);
    click(&mut s, 510.0, 480.0);
    assert_eq!(s.message(), Some("Selected the label VDD on metal1"));
    s.move_selection(Point::new(1000, 0));
    let at = |s: &EditSession| {
        let cell = s.library().cell(s.cell()).unwrap();
        cell.labels().map(|(_, l)| l.at).next()
    };
    assert_eq!(at(&s), Some(Point::new(1500, 500)));

    // Hiding the wire hides its label.
    s.set_hidden(metal1, true);
    assert!(s.selection().is_empty());
    click(&mut s, 1500.0, 500.0);
    assert!(s.selection().is_empty());
    s.set_hidden(metal1, false);

    s.select_all();
    assert_eq!(s.selection().len(), 2);
    s.delete_selection();
    assert_eq!(at(&s), None);
    s.undo();
    assert_eq!(at(&s), Some(Point::new(1500, 500)));
    s.replace_all("Show me", &[]);
    assert_eq!(at(&s), None, "a model answer starts from nothing");
}

#[test]
fn what_was_just_clicked_can_be_dragged() {
    // Two shapes on top of each other: a second press in the same place would
    // pick the one underneath, but a drag should move the selected one.
    let mut s = new_session();
    s.replace_all(
        "draw",
        &[
            ("metal1".into(), Rect::new(0, 0, 4000, 1000)),
            ("poly".into(), Rect::new(400, 400, 600, 600)),
        ],
    );
    let p = at(5.0, 5.0);
    s.pointer(Pointer::Down, p, Modifiers::NONE);
    s.pointer(Pointer::Up, p, Modifiers::NONE);
    drag(&mut s, p, at(8.0, 5.0), Modifiers::NONE);
    let cell = s.library().cell(s.cell()).unwrap();
    let boxes: Vec<_> = cell.shapes().map(|(_, _, b)| b.bbox().x0).collect();
    assert_eq!(boxes, [0, 700]);
}

/// A made-up part: a piece of poly as wide as asked.
fn stamp(width: i64) -> Stamp {
    Stamp {
        name: "bar".into(),
        generated: Generated {
            generator: "bar".into(),
            version: 1,
            params: [("width".to_owned(), width.to_string())].into(),
        },
        shapes: vec![
            ("poly".into(), Rect::new(0, 0, width, 100)),
            ("contact".into(), Rect::new(0, 0, 50, 50)),
        ],
    }
}

/// The names of all the cells but the one being edited.
fn parts(s: &EditSession) -> Vec<String> {
    let others = s.library().cells().filter(|(id, _)| *id != s.cell());
    others.map(|(_, c)| c.name().to_owned()).collect()
}

#[test]
fn placing_a_part_follows_the_pointer_and_shares_one_cell() {
    let mut s = new_session();
    s.set_tool(Tool::Place);
    s.pointer(Pointer::Move, at(1.0, 1.0), Modifiers::NONE);
    click(&mut s, at(1.0, 1.0), Modifiers::NONE);
    assert_eq!(s.message(), Some("There is nothing to place yet"));
    s.set_stamp(Some(stamp(300)));
    s.pointer(Pointer::Move, at(5.2, 2.9), Modifiers::NONE);
    let ghosts: Vec<Rect> = s
        .overlays()
        .into_iter()
        .filter_map(|o| match o {
            Overlay::Ghost { rect, .. } => Some(rect),
            _ => None,
        })
        .collect();
    assert_eq!(ghosts[0], Rect::new(500, 300, 800, 400), "on the grid");

    click(&mut s, at(5.0, 3.0), Modifiers::NONE);
    click(&mut s, at(20.0, 3.0), Modifiers::NONE);
    assert_eq!(parts(&s), ["bar"], "both show the same cell");
    assert_eq!(
        s.library().bbox(s.cell()),
        Some(Rect::new(500, 300, 2300, 400))
    );
    let (_, made) = s.selected_part().unwrap();
    assert_eq!(made, &stamp(300).generated);

    s.undo();
    assert_eq!(parts(&s), ["bar"]);
    s.undo();
    assert!(parts(&s).is_empty());
    assert!(!s.document().can_undo());
}

#[test]
fn changing_a_part_leaves_the_others_and_no_unused_cells() {
    let mut s = new_session();
    s.set_tool(Tool::Place);
    s.set_stamp(Some(stamp(300)));
    click(&mut s, at(0.0, 0.0), Modifiers::NONE);
    click(&mut s, at(10.0, 0.0), Modifiers::NONE);
    let (second, _) = s.selected_part().unwrap();
    s.change_part(second, &stamp(600)).unwrap();
    assert_eq!(parts(&s), ["bar", "bar_2"], "a new name, as bar is taken");
    assert_eq!(s.library().bbox(s.cell()), Some(Rect::new(0, 0, 1600, 100)));
    assert_eq!(
        s.selected_part().unwrap().1,
        &stamp(600).generated,
        "still selected"
    );

    s.change_part(second, &stamp(300)).unwrap();
    assert_eq!(parts(&s), ["bar"]);
    s.undo();
    assert_eq!(parts(&s), ["bar", "bar_2"]);

    // Deleting the last one deletes its cell, and undo brings back both.
    s.set_tool(Tool::Select);
    s.select_all();
    assert_eq!(s.selected_part(), None, "two are selected");
    s.delete_selection();
    assert!(parts(&s).is_empty());
    s.undo();
    assert_eq!(parts(&s), ["bar", "bar_2"]);
}

#[test]
fn taking_a_part_apart_changes_nothing_you_can_see() {
    let mut s = new_session();
    s.set_tool(Tool::Place);
    s.set_stamp(Some(stamp(300)));
    click(&mut s, at(5.0, 3.0), Modifiers::NONE);
    let (id, _) = s.selected_part().unwrap();
    s.take_apart(id).unwrap();
    assert_eq!(
        rects(&s),
        [
            ("contact".to_owned(), Rect::new(500, 300, 550, 350)),
            ("poly".to_owned(), Rect::new(500, 300, 800, 400)),
        ]
    );
    assert!(parts(&s).is_empty());
    assert_eq!(s.selection().len(), 2);
    assert!(s.take_apart(id).is_err(), "it's gone");
    s.undo();
    assert_eq!(parts(&s), ["bar"]);
    assert!(rects(&s).is_empty());
}

/// Cells people drew are never tidied away, even if nothing uses them.
#[test]
fn only_generated_cells_are_tidied_away() {
    let mut doc = Document::new(Library::new("t", 1000));
    let mut ed = doc.edit("Make");
    let top = ed.create_cell("top").unwrap();
    let drawn = ed.create_cell("drawn").unwrap();
    ed.add_instance(top, Instance::new(drawn, Transform::IDENTITY))
        .unwrap();
    ed.commit();
    let mut s = EditSession::open(doc.into_library(), "metal1");
    s.select_all();
    let item = s.library().cell(top).unwrap().instances().next().unwrap().0;
    assert_eq!(s.selected_part(), None);
    s.take_apart(item).unwrap();
    assert_eq!(parts(&s), ["drawn"]);
}

#[test]
fn the_slice_tool_asks_for_a_cut_off_the_grid() {
    let mut s = new_session();
    s.set_tool(Tool::Slice);
    assert_eq!(s.take_cut_request(), None);
    let (from, to) = (Point::new(130, 240), Point::new(910, 250));
    let world = |p: Point| [p.x as f64, p.y as f64];
    let shift = false;
    drag(&mut s, world(from), world(to), Modifiers::NONE);
    assert_eq!(s.take_cut_request(), Some(CutRequest { from, to, shift }));
    assert_eq!(s.take_cut_request(), None, "only once");

    let shift = true;
    click(&mut s, world(from), Modifiers { shift });
    let to = from;
    assert_eq!(s.take_cut_request(), Some(CutRequest { from, to, shift }));

    s.pointer(Pointer::Down, world(from), Modifiers::NONE);
    s.pointer(Pointer::Move, [900.0, 240.0], Modifiers::NONE);
    assert!(s.overlays().iter().any(|o| matches!(o, Overlay::Cut(..))));
    s.cancel();
    s.pointer(Pointer::Up, [900.0, 240.0], Modifiers::NONE);
    assert_eq!(s.take_cut_request(), None, "Escape gives up");
    assert!(rects(&s).is_empty() && s.revision() == 0);
}
