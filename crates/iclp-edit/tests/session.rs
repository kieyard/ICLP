// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{
    Array, CellId, Document, Generated, Instance, Library, Schematic, SchematicPart, Shape, Symbol,
};
use iclp_edit::{
    Copied, CutRequest, EditSession, Item, Modifiers, Overlay, Pointer, Stamp, Tool, Turn, Viewport,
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

fn trace(s: &mut EditSession, corners: &[(f64, f64)]) {
    for (x, y) in corners {
        s.pointer(Pointer::Move, at(*x, *y), Modifiers::NONE);
        click(s, at(*x, *y), Modifiers::NONE);
    }
}

fn only_shape(s: &EditSession) -> Shape {
    let cell = s.library().cell(s.cell()).unwrap();
    assert_eq!(cell.shape_count(), 1);
    cell.shapes().next().unwrap().2.clone()
}

#[test]
fn a_polygon_is_drawn_corner_by_corner() {
    let mut s = new_session();
    s.set_tool(Tool::Polygon);
    let l_shape = [(0.0, 0.0), (6.0, 1.0), (6.0, 2.0), (2.0, 2.4), (2.0, 5.0)];
    trace(&mut s, &l_shape);
    assert!(s.is_tracing());
    // The last corner is worked out.
    trace(&mut s, &[(0.0, 0.0)]);
    assert!(!s.is_tracing());
    let area = only_shape(&s).to_region().unwrap();
    let whole = [r(0.0, 0.0, 6.0, 2.0), r(0.0, 2.0, 2.0, 5.0)];
    assert_eq!(area, iclp_geom::Region::from_rects(whole));
    s.undo();
    assert!(rects(&s).is_empty(), "one step");

    // Four corners make an ordinary rectangle.
    trace(&mut s, &[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)]);
    s.finish();
    assert_eq!(only_shape(&s), Shape::Rect(r(0.0, 0.0, 4.0, 3.0)));
}

#[test]
fn a_polygon_that_crosses_itself_is_refused() {
    let mut s = new_session();
    s.set_tool(Tool::Polygon);
    trace(&mut s, &[(0.0, 0.0), (4.0, 0.0)]);
    s.finish();
    assert!(s.message().unwrap().contains("more corners"));
    trace(&mut s, &[(4.0, 4.0), (2.0, 4.0), (2.0, -4.0), (0.0, -4.0)]);
    s.finish();
    assert!(s.message().unwrap().contains("cross"));
    assert!(s.is_tracing() && rects(&s).is_empty());
    let half_done = s.overlays();
    let bad = |o: &Overlay| matches!(o, Overlay::Trace { shape: None, .. });
    assert!(half_done.iter().any(bad));
    // Taking corners back makes it right again.
    s.step_back();
    s.undo();
    s.finish();
    assert_eq!(only_shape(&s), Shape::Rect(r(0.0, 0.0, 4.0, 4.0)));
}

#[test]
fn a_wire_has_its_edges_on_the_grid() {
    let mut s = new_session();
    s.set_tool(Tool::Wire);
    s.set_wire_width(300);
    trace(&mut s, &[(0.0, 0.0), (5.0, 0.0), (5.0, 7.0)]);
    // Twice in the same place ends it.
    trace(&mut s, &[(5.0, 7.0)]);
    let Shape::Path(wire) = only_shape(&s) else {
        panic!("a wire");
    };
    assert_eq!((wire.width, wire.points.len()), (300, 3));
    for q in wire.to_region().unwrap().rects() {
        assert!(
            [q.x0, q.y0, q.x1, q.y1].iter().all(|v| v % 100 == 0),
            "{q:?}"
        );
    }
    s.undo();
    // Dragging makes a straight one, and Escape gives up.
    s.set_wire_width(400);
    drag(&mut s, at(0.0, 0.0), at(8.0, 1.0), Modifiers::NONE);
    s.finish();
    assert_eq!(only_shape(&s).bbox(), r(-2.0, -2.0, 10.0, 2.0));
    s.undo();
    trace(&mut s, &[(0.0, 0.0), (5.0, 0.0)]);
    s.cancel();
    assert!(!s.is_tracing() && rects(&s).is_empty());
    s.set_wire_width(301);
    assert_eq!(s.wire_width(), 302);
}

#[test]
fn turning_comes_back_to_where_it_was() {
    let mut s = plate_and_contact();
    s.set_tool(Tool::Box);
    drag(&mut s, at(0.0, 12.0), at(3.0, 14.0), Modifiers::NONE);
    s.select_all();
    let before = rects(&s);
    let corner = s.selection_bbox().unwrap();
    s.turn(Turn::Left);
    assert_ne!(rects(&s), before);
    let b = s.selection_bbox().unwrap();
    assert_eq!((b.width(), b.height()), (corner.height(), corner.width()));
    for (_, r) in rects(&s) {
        assert!([r.x0, r.y0, r.x1, r.y1].iter().all(|v| v % 100 == 0));
    }
    for _ in 0..3 {
        s.turn(Turn::Left);
    }
    assert_eq!(rects(&s), before);
    for t in [Turn::MirrorX, Turn::MirrorY] {
        s.turn(t);
        assert_eq!(s.selection_bbox(), Some(corner), "it stays in its box");
        assert_ne!(rects(&s), before);
        s.undo();
        assert_eq!(rects(&s), before);
    }
}

/// A box of 3 by 2 has its middle between grid points.
#[test]
fn an_uneven_box_does_not_creep_when_it_turns() {
    let mut s = new_session();
    s.set_tool(Tool::Box);
    drag(&mut s, at(1.0, 1.0), at(4.0, 3.0), Modifiers::NONE);
    let before = rects(&s);
    s.turn(Turn::Left);
    s.turn(Turn::Left);
    assert_eq!(rects(&s), before);
    drag(&mut s, at(10.0, 1.0), at(17.0, 3.0), Modifiers::NONE);
    s.select_all();
    let before = rects(&s);
    for _ in 0..4 {
        s.turn(Turn::Left);
    }
    assert_eq!(rects(&s), before);
}

#[test]
fn a_part_can_be_turned_before_it_is_placed() {
    let mut s = new_session();
    s.set_tool(Tool::Place);
    s.set_stamp(Some(stamp(300)));
    s.turn(Turn::Left);
    s.pointer(Pointer::Move, at(5.0, 3.0), Modifiers::NONE);
    let ghosts: Vec<Rect> = s
        .overlays()
        .into_iter()
        .filter_map(|o| match o {
            Overlay::Ghost { rect, .. } => Some(rect),
            _ => None,
        })
        .collect();
    click(&mut s, at(5.0, 3.0), Modifiers::NONE);
    let (id, _) = s.selected_part().unwrap();
    s.take_apart(id).unwrap();
    let mut placed: Vec<Rect> = rects(&s).into_iter().map(|r| r.1).collect();
    let mut ghosts = ghosts;
    ghosts.sort_by_key(|r| (r.x0, r.y0, r.x1));
    placed.sort_by_key(|r| (r.x0, r.y0, r.x1));
    assert_eq!(placed, ghosts);
    assert!(
        placed.contains(&Rect::new(400, 300, 500, 600)),
        "{placed:?}"
    );
}

/// A design that places `part` twice, once turned, and has a plate of its own.
fn two_parts() -> (EditSession, [iclp_db::InstanceId; 2]) {
    let mut doc = Document::new(Library::new("t", 1000));
    let mut ed = doc.edit("Make");
    let top = ed.create_cell("top").unwrap();
    let part = ed.create_cell("part").unwrap();
    let l = ed.layer("metal1");
    ed.add_shape(part, l, Shape::Rect(Rect::new(0, 0, 300, 100)))
        .unwrap();
    ed.add_shape(top, l, Shape::Rect(Rect::new(0, 500, 900, 600)))
        .unwrap();
    let turned = Transform::new(iclp_geom::Orientation::R90, Point::new(2000, 0));
    let ids = [Transform::translate(1000, 0), turned]
        .map(|t| ed.add_instance(top, Instance::new(part, t)).unwrap());
    ed.commit();
    (EditSession::open(doc.into_library(), "metal1"), ids)
}

#[test]
fn a_placed_cell_is_edited_where_it_is() {
    let (mut s, [first, turned]) = two_parts();
    let top = s.cell();
    s.set_tool(Tool::Select);
    click(&mut s, [1050.0, 50.0], Modifiers::NONE);
    assert_eq!(s.selected_cell(), Some(first));
    assert!(s.enter(turned));
    assert_eq!((s.open_cells().len(), s.times_placed()), (2, 2));
    // The same place in both cells.
    let there = s.take_view_change().unwrap();
    assert_eq!(there.apply(Point::new(2000, 0)), Point::new(0, 0));
    assert_eq!(there.apply(Point::new(2000, 300)), Point::new(300, 0));
    assert_eq!(s.take_view_change(), None);

    // Around it are the plate and the other part, but not itself.
    let metal = s.active_layer();
    let everywhere = Rect::new(-9000, -9000, 9000, 9000);
    let mut around: Vec<Rect> = s
        .surroundings(metal, everywhere)
        .iter()
        .map(Shape::bbox)
        .collect();
    around.sort_by_key(|r| r.y0);
    assert_eq!(
        around,
        [
            Rect::new(500, 1100, 600, 2000),
            Rect::new(0, 700, 100, 1000)
        ]
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
    );

    // An edit shows in both places.
    s.set_tool(Tool::Box);
    drag(&mut s, at(0.0, 4.0), at(3.0, 6.0), Modifiers::NONE);
    assert!(s.leave());
    assert_eq!(s.cell(), top);
    assert!(s.selection().contains(Item::Instance(turned)));
    assert_eq!(s.library().flat_shape_count(top), 5);
    assert_eq!(
        s.take_view_change().map(|t| t.apply(Point::ORIGIN)),
        Some(Point::new(2000, 0))
    );
    assert!(!s.leave(), "nothing to go back to");
    assert!(s.surroundings(metal, everywhere).is_empty());
}

#[test]
fn undoing_a_placement_leaves_the_cell() {
    let (mut s, [first, _]) = two_parts();
    let top = s.cell();
    click(&mut s, [1050.0, 50.0], Modifiers::NONE);
    let id = first;
    s.delete_selection();
    s.undo();
    assert!(s.enter(id));
    s.redo();
    assert_eq!(s.cell(), top, "the cell it was opened from");
    assert_eq!(s.open_cells(), [top]);
}

#[test]
fn generated_parts_are_not_opened() {
    let mut s = new_session();
    s.set_tool(Tool::Place);
    s.set_stamp(Some(stamp(300)));
    click(&mut s, at(5.0, 3.0), Modifiers::NONE);
    let (id, _) = s.selected_part().unwrap();
    assert_eq!(s.selected_cell(), None);
    assert!(!s.enter(id));
    assert_eq!(s.open_cells().len(), 1);
}

#[test]
fn replace_with_brings_placed_cells_along() {
    use iclp_db::Label;
    // Another design, in which a cell called `inside` is placed twice.
    let mut doc = Document::new(Library::new("other", 1000));
    let mut ed = doc.edit("draw");
    let inside = ed.create_cell("inside").unwrap();
    // Its layers are numbered differently.
    ed.layer("zinc");
    let poly = ed.layer("poly");
    ed.add_shape(inside, poly, Shape::Rect(Rect::new(0, 0, 200, 900)))
        .unwrap();
    let top = ed.create_cell("other_top").unwrap();
    for x in [0, 1000] {
        let there = Transform::new(iclp_geom::Orientation::R0, Point::new(x, 0));
        ed.add_instance(top, Instance::new(inside, there)).unwrap();
    }
    let label = Label {
        layer: poly,
        text: "A".into(),
        at: Point::new(100, 100),
        pin: true,
    };
    ed.add_label(top, label).unwrap();
    ed.commit();

    let mut s = EditSession::open(Library::new("t", 1000), "metal1");
    s.replace_all("draw", &[("metal1".into(), Rect::new(0, 0, 400, 400))]);
    for _ in 0..2 {
        // The second time, the cells are already there and are used again.
        s.replace_with("Show me", doc.library(), top);
        let lib = s.library();
        let c = lib.cell(s.cell()).unwrap();
        assert_eq!(
            (
                c.shapes().count(),
                c.instances().count(),
                c.labels().count()
            ),
            (0, 2, 1)
        );
        assert_eq!(lib.cells().count(), 2);
        let poly = lib.find_layer("poly").unwrap();
        assert_eq!(lib.region(s.cell(), poly).unwrap().area(), 2 * 200 * 900);
        assert_eq!(c.labels().next().unwrap().1.layer, poly);
    }
    s.undo();
    s.undo();
    assert_eq!(s.library().cell(s.cell()).unwrap().shapes().count(), 1);
}

/// A design with a cell `inv`: a wide box that isn't drawn from 0, with a
/// smaller cell in it.
fn other_design(width: i64) -> (std::sync::Arc<Library>, CellId) {
    let mut doc = Document::new(Library::new("other", 1000));
    let poly = doc.layer("poly");
    let mut ed = doc.edit("Make");
    let inv = ed.create_cell("inv").unwrap();
    let dot = ed.create_cell("dot").unwrap();
    let area = Rect::new(1000, 2000, 1000 + width, 2100);
    ed.add_shape(inv, poly, Shape::Rect(area)).unwrap();
    let edge = ed.layer("outline");
    let area = Rect::new(1050, 2000, 1250, 2100);
    ed.add_shape(inv, edge, Shape::Rect(area)).unwrap();
    ed.add_shape(dot, poly, Shape::Rect(Rect::new(0, 0, width / 2, 50)))
        .unwrap();
    ed.add_instance(inv, Instance::new(dot, Transform::translate(1000, 2000)))
        .unwrap();
    ed.commit();
    (std::sync::Arc::new(doc.into_library()), inv)
}

#[test]
fn cells_from_other_designs_are_held_by_their_corner() {
    let mut s = new_session();
    let (from, cell) = other_design(300);
    let from = Some(from);
    s.set_tool(Tool::Place);
    s.set_cell_stamp(Copied { from, cell });
    s.turn(Turn::Left);
    click(&mut s, at(5.0, 3.0), Modifiers::NONE);
    assert_eq!(parts(&s), ["inv", "dot"]);
    let turned = Rect::new(400, 300, 500, 600);
    assert_eq!(s.library().bbox(s.cell()), Some(turned));
    s.pointer(Pointer::Move, at(5.0, 3.0), Modifiers::NONE);
    let ghost = s.overlays().into_iter().find_map(|o| match o {
        Overlay::Ghost { rect, .. } => Some(rect),
        _ => None,
    });
    assert_eq!(ghost, Some(turned), "shown where it goes");
    // Twice shares one cell, and one undo takes away everything it brought.
    click(&mut s, at(15.0, 3.0), Modifiers::NONE);
    assert_eq!(parts(&s), ["inv", "dot"]);
    s.undo();
    s.undo();
    assert!(parts(&s).is_empty());
}

#[test]
fn a_cell_to_place_follows_a_change_of_grid() {
    let mut s = new_session();
    let mut doc = Document::new(Library::new("other", 1000));
    let layer = doc.layer("metal1");
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("gate").unwrap();
    // It sticks out past its origin.
    let shape = Rect::new(-190, -240, 1000, 1000);
    ed.add_shape(cell, layer, Shape::Rect(shape)).unwrap();
    ed.commit();
    let from = Some(std::sync::Arc::new(doc.into_library()));
    s.set_tool(Tool::Place);
    s.grid_mut().set_pitch(5);
    s.set_cell_stamp(Copied {
        from: from.clone(),
        cell,
    });
    s.grid_mut().set_pitch(460);
    s.set_cell_stamp(Copied { from, cell });
    click(&mut s, at(0.0, 0.0), Modifiers::NONE);
    let (_, placed) = s
        .library()
        .cell(s.cell())
        .unwrap()
        .instances()
        .next()
        .unwrap();
    assert_eq!(placed.transform.offset, Point::new(460, 460));
}

#[test]
fn replacing_brings_the_schematic_and_the_other_cells() {
    let mut doc = Document::new(Library::new("other", 1000));
    let mut ed = doc.edit("draw");
    let gate = ed.create_cell("gate").unwrap();
    ed.create_cell("spare").unwrap();
    let top = ed.create_cell("lesson").unwrap();
    let symbol = Symbol::Cell {
        cell: gate,
        left: vec!["A".into()],
        right: vec!["Y".into()],
        copies: 1,
    };
    let part = SchematicPart {
        symbol,
        place: Transform::IDENTITY,
    };
    let schematic = Schematic {
        parts: vec![part],
        wires: Vec::new(),
    };
    ed.set_schematic(top, Some(schematic)).unwrap();
    ed.commit();
    let mut s = new_session();
    s.replace_with("Lesson", doc.library(), top);
    let lib = s.library();
    let gate = lib.find_cell("gate").unwrap();
    assert!(lib.find_cell("spare").is_some());
    assert_eq!(
        lib.cell(s.cell()).unwrap().uses().collect::<Vec<_>>(),
        [gate]
    );
    s.undo();
    assert!(s.library().find_cell("gate").is_none());
}

#[test]
fn a_cell_of_the_design_can_be_placed_again_but_not_in_itself() {
    let mut s = new_session();
    let (from, cell) = other_design(300);
    s.set_tool(Tool::Place);
    s.set_cell_stamp(Copied {
        from: Some(from),
        cell,
    });
    click(&mut s, at(0.0, 0.0), Modifiers::NONE);
    let inv = s.library().find_cell("inv").unwrap();
    let own = Copied {
        from: None,
        cell: inv,
    };
    s.set_cell_stamp(own.clone());
    click(&mut s, at(10.0, 0.0), Modifiers::NONE);
    assert_eq!(s.message(), Some("Placed inv"));
    s.enter(s.selected_cell().unwrap());
    s.set_cell_stamp(own);
    click(&mut s, at(10.0, 0.0), Modifiers::NONE);
    assert_eq!(s.message(), Some("inv can't be placed inside itself"));
}

#[test]
fn a_different_cell_with_the_same_name_is_numbered_until_it_is_updated() {
    let mut s = new_session();
    s.set_tool(Tool::Place);
    let (old, cell) = other_design(300);
    s.set_cell_stamp(Copied {
        from: Some(old),
        cell,
    });
    click(&mut s, at(0.0, 0.0), Modifiers::NONE);
    let (new, cell) = other_design(600);
    let newer = Copied {
        from: Some(new.clone()),
        cell,
    };
    s.set_cell_stamp(newer);
    click(&mut s, at(10.0, 0.0), Modifiers::NONE);
    let message = "Placed inv as inv_2, as this design has a different inv";
    assert_eq!(s.message(), Some(message));
    s.undo();

    let inv = s.library().find_cell("inv").unwrap();
    s.update_cell(inv, &new, cell).unwrap();
    assert!(s.library().same_cell(inv, &new, cell));
    assert_eq!(parts(&s), ["inv", "dot_2"], "the old dot is gone");
    assert_eq!(s.library().bbox(s.cell()), Some(Rect::new(0, 0, 600, 100)));
    s.undo();
    assert_eq!(parts(&s), ["inv", "dot"]);

    // If the open cell goes, the one it was in takes its place.
    s.select_all();
    s.enter(s.selected_cell().unwrap());
    let dot = s.library().find_cell("dot").unwrap();
    let mut inside = s.library().cell(inv).unwrap().instances();
    let id = inside.find(|(_, i)| i.cell == dot).unwrap().0;
    drop(inside);
    s.enter(id);
    s.update_cell(inv, &new, cell).unwrap();
    assert_eq!(s.cell(), inv);
    assert_eq!(parts(&s), ["top", "dot_2"]);
}

#[test]
fn arrays_grow_turn_open_and_split() {
    let mut s = new_session();
    let (from, cell) = other_design(300);
    s.set_tool(Tool::Place);
    s.set_cell_stamp(Copied {
        from: Some(from),
        cell,
    });
    click(&mut s, at(0.0, 0.0), Modifiers::NONE);
    s.set_tool(Tool::Select);
    let (id, _) = s.selected_instance().unwrap();
    assert_eq!(s.snug_pitch(id, None), Point::new(300, 100));
    // If the cell has an outline, its copies touch there.
    assert_eq!(s.snug_pitch(id, Some("metal1")), Point::new(300, 100));
    assert_eq!(s.snug_pitch(id, Some("outline")), Point::new(200, 100));
    let array = |c, r| Array::new(c, r, Point::new(500, 200));
    // Trying a few numbers is one step to undo.
    s.set_array(id, array(2, 1), false).unwrap();
    s.set_array(id, array(3, 1), true).unwrap();
    s.set_array(id, array(3, 2), true).unwrap();
    assert_eq!(s.selection_bbox(), Some(Rect::new(0, 0, 1300, 300)));
    s.undo();
    assert_eq!(s.selection_bbox(), Some(Rect::new(0, 0, 300, 100)));
    s.redo();

    s.turn(Turn::Left);
    let b = s.selection_bbox().unwrap();
    assert_eq!((b.width(), b.height()), (300, 1300));
    s.turn(Turn::Left);
    s.turn(Turn::Left);
    s.turn(Turn::Left);
    assert_eq!(s.selection_bbox(), Some(Rect::new(0, 0, 1300, 300)));

    // The copy that was clicked is the one that opens. The others are around it.
    s.cancel();
    click(&mut s, at(11.0, 2.5), Modifiers::NONE);
    assert!(s.enter(s.selected_cell().unwrap()));
    let change = s.take_view_change().unwrap();
    assert_eq!(change.apply(Point::new(1000, 200)), Point::new(1000, 2000));
    assert_eq!(s.times_placed(), 6);
    let poly = s.library().find_layer("poly").unwrap();
    let all = Rect::new(-9000, -9000, 9000, 9000);
    assert_eq!(s.surroundings(poly, all).len(), 5 * 2);
    s.leave();

    s.split_array(id).unwrap();
    assert_eq!(s.selection().len(), 6);
    assert_eq!(s.selection_bbox(), Some(Rect::new(0, 0, 1300, 300)));
}

#[test]
fn the_box_tool_sticks_to_the_corners_of_outlines() {
    let mut s = new_session();
    s.set_tool(Tool::Box);
    let outline = Rect::new(1013, 2027, 1183, 2197);
    s.set_guides([outline], 60);
    // A little off at both ends, and not on the grid.
    let drawn = |s: &mut EditSession| {
        drag(s, [980.0, 2060.0], [1200.0, 2230.0], Modifiers::default());
        let all = rects(s);
        s.undo();
        assert_eq!(all.len(), 1);
        all[0].1
    };
    assert_eq!(drawn(&mut s), outline);
    // Too far away, and everything is on the grid again.
    s.set_guides([outline], 10);
    assert_eq!(drawn(&mut s), Rect::new(1000, 2100, 1200, 2200));
    // Without snapping, nothing sticks.
    s.set_guides([outline], 60);
    s.grid_mut().snap = false;
    assert_eq!(drawn(&mut s), Rect::new(980, 2060, 1200, 2230));
}

#[test]
fn a_cell_of_another_design_comes_along_with_its_symbol_and_goes_with_undo() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/nand2.iclp");
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let cell = lib.top_cells()[0];
    let copied = Copied {
        from: Some(std::sync::Arc::new(lib)),
        cell,
    };
    let mut s = new_session();
    let place = |s: &mut EditSession, x: i64| {
        let own = s.library().cell(s.cell()).unwrap();
        let mut to = own.schematic().cloned().unwrap_or_default();
        to.parts.push(iclp_db::SchematicPart {
            symbol: iclp_db::Symbol::Cell {
                cell,
                left: vec!["A".into(), "B".into()],
                right: vec!["Y".into()],
                copies: 1,
            },
            place: Transform::translate(x, 0),
        });
        s.place_symbol("Place nand2", to, &copied).unwrap();
    };
    place(&mut s, 0);
    place(&mut s, 20);
    let nand = s.library().find_cell("nand2").unwrap();
    assert_eq!(s.library().cells().count(), 2, "both share one cell");
    let drawn = s.library().cell(s.cell()).unwrap().schematic().unwrap();
    assert_eq!(drawn.cells().collect::<Vec<_>>(), [nand, nand]);
    s.undo();
    assert_eq!(s.library().cells().count(), 2);
    s.undo();
    assert_eq!(s.library().cells().count(), 1);
    s.redo();
    assert!(s.library().find_cell("nand2").is_some());
}
