// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_db::{Document, EditError, Label, Library};
use iclp_geom::Point;

#[test]
fn labels_can_be_undone_like_anything_else() {
    let mut doc = Document::new(Library::new("t", 1000));
    let layer = doc.layer("metal1");
    let mut ed = doc.edit("start");
    let cell = ed.create_cell("a").unwrap();
    ed.commit();
    let label = |text: &str| Label {
        layer,
        text: text.into(),
        at: Point::new(1, 2),
        pin: true,
    };
    let names = |doc: &Document| -> Vec<String> {
        let cell = doc.library().cell(cell).unwrap();
        cell.labels().map(|(_, l)| l.text.clone()).collect()
    };
    let mut ed = doc.edit("add");
    let id = ed.add_label(cell, label("A")).unwrap();
    ed.add_label(cell, label("B")).unwrap();
    ed.commit();
    let mut ed = doc.edit("rename");
    ed.replace_label(cell, id, label("C")).unwrap();
    ed.commit();
    assert_eq!(names(&doc), ["C", "B"], "a changed label keeps its place");
    let mut ed = doc.edit("remove");
    ed.remove_label(cell, id).unwrap();
    assert!(matches!(
        ed.remove_label(cell, id),
        Err(EditError::NoSuchLabel { .. })
    ));
    ed.commit();
    assert_eq!(names(&doc), ["B"]);
    doc.undo();
    assert_eq!(names(&doc), ["C", "B"]);
    doc.undo();
    assert_eq!(names(&doc), ["A", "B"]);
    doc.undo();
    assert!(names(&doc).is_empty());
    while doc.redo().is_some() {}
    assert_eq!(names(&doc), ["B"]);

    // A refused change leaves everything alone.
    let id = doc.library().cell(cell).unwrap().labels().next().unwrap().0;
    let mut ed = doc.edit("bad");
    let bad = Err(EditError::InvalidLabel("no good".into()));
    assert_eq!(ed.replace_label(cell, id, label("no good")), bad);
    ed.commit();
    assert_eq!(names(&doc), ["B"]);
}

#[test]
fn names_are_checked_and_cleaned() {
    for good in ["VDD", "A[0]", "A<1>", "VDD!", "Q_bar", "net#5", "Ω"] {
        assert!(Label::is_valid(good), "{good}");
        assert_eq!(Label::clean(good).as_deref(), Some(good));
    }
    let long = "x".repeat(Label::LONGEST + 1);
    for (bad, clean) in [
        ("", None),
        (" \n", None),
        ("a b", Some("a_b")),
        ("f(x);", Some("f_x__")),
        (&long, Some(&long[1..])),
    ] {
        assert!(!Label::is_valid(bad), "{bad}");
        assert_eq!(Label::clean(bad).as_deref(), clean);
        assert!(clean.is_none_or(Label::is_valid));
    }
}
