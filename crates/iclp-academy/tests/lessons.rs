// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use iclp_academy::{
    Check, Design, Fault, LESSON_FILES, Layout, Lesson, LessonError, Player, Progress, Screen,
    Setup, Sign, StepKind, Tracing, Update, Voltages, bundled, markdown, rehearse,
};
use iclp_db::{Document, Library, Shape};
use iclp_geom::Rect;
use iclp_tech::Technology;
use std::collections::{BTreeMap, BTreeSet};

fn edu() -> Technology {
    iclp_tech::bundled("iclp-edu").unwrap()
}

/// The lessons, each with its technology.
fn lessons() -> impl Iterator<Item = (Lesson, Technology)> {
    let [edu, sky, gf] = ["iclp-edu", "sky130", "gf180mcu"].map(|t| iclp_tech::bundled(t).unwrap());
    bundled().into_iter().map(move |l| {
        let all = [&edu, &sky, &gf];
        let tech = all.into_iter().find(|t| t.name == l.technology).unwrap();
        let tech = tech.clone();
        (l, tech)
    })
}

/// Calls `f` with a design made of `shapes`, given in lambda.
fn with<T>(shapes: &[(&str, [i64; 4])], tech: &Technology, f: impl FnOnce(&Design) -> T) -> T {
    let mut doc = Document::new(Library::new("t", 1000));
    let mut ed = doc.edit("draw");
    let cell = ed.create_cell("top").unwrap();
    for (layer, [a, b, c, d]) in shapes {
        let l = ed.layer(layer);
        let r = Rect::new(a * 100, b * 100, c * 100, d * 100);
        ed.add_shape(cell, l, Shape::Rect(r)).unwrap();
    }
    ed.commit();
    let report = iclp_drc::check(doc.library(), cell, tech).unwrap();
    f(&Design::new(doc.library(), cell, tech, &report))
}

#[test]
fn every_lesson_can_be_finished() {
    let problems: Vec<String> = lessons()
        .flat_map(|(l, tech)| rehearse(&l, &tech))
        .collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_lesson_file_is_built_in_and_ids_are_unique() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lessons");
    let mut on_disk = BTreeSet::new();
    for module in std::fs::read_dir(&root).unwrap() {
        let module = module.unwrap();
        if module.path().is_dir() {
            for file in std::fs::read_dir(module.path()).unwrap() {
                let name = file.unwrap().file_name().into_string().unwrap();
                if name.ends_with(".toml") {
                    let module = module.file_name().into_string().unwrap();
                    on_disk.insert(format!("{module}/{name}"));
                }
            }
        }
    }
    let built_in: BTreeSet<String> = LESSON_FILES.iter().map(|f| f.0.to_owned()).collect();
    assert_eq!(on_disk, built_in);
    let ids: BTreeSet<String> = bundled().into_iter().map(|l| l.id).collect();
    assert_eq!(ids.len(), LESSON_FILES.len());
}

/// Progress is kept under a lesson's key. A lesson that moves keeps its key, or
/// everybody who finished it would lose it, or have another one ticked instead.
#[test]
fn lessons_that_moved_keep_their_progress() {
    let lessons = bundled();
    let keys: BTreeSet<&str> = lessons.iter().map(|l| l.key.as_str()).collect();
    assert_eq!(keys.len(), lessons.len());
    let moved: Vec<(&str, &str)> = lessons
        .iter()
        .filter(|l| l.key != l.id)
        .map(|l| (l.key.as_str(), l.title.as_str()))
        .collect();
    assert_eq!(
        moved,
        [
            ("D09.choosing", "Choosing with one wire"),
            ("D09.faster-8", "A faster 8-bit adder"),
            ("D09.6", "32 bits and the carry"),
            ("D09.7", "A faster 32-bit adder"),
            ("D09.8", "Subtraction"),
            ("D09.9", "Recap"),
        ]
    );
}

#[test]
fn the_design_rules_module_breaks_every_kind_of_rule() {
    let tech = edu();
    let mut kinds = BTreeSet::new();
    for l in bundled().iter().filter(|l| l.technology == tech.name) {
        for s in &l.steps {
            if let StepKind::Mistake { fault, .. } = &s.kind
                && let Fault::Rule(rule) = fault
            {
                kinds.insert(tech.rules[*rule].check.kind());
            }
        }
    }
    let all: BTreeSet<&str> = tech.rules.iter().map(|r| r.check.kind()).collect();
    assert_eq!(kinds, all);
}

#[test]
fn the_find_the_bugs_lesson_has_as_many_bugs_as_it_says() {
    let tech = edu();
    let l = bundled().into_iter().find(|l| l.id == "B04.10").unwrap();
    assert!(l.steps[0].text.contains("**six**"));
    let shapes: Vec<(&str, [i64; 4])> = l.steps[0]
        .start
        .as_ref()
        .unwrap()
        .shapes
        .iter()
        .map(|(n, r)| (n.as_str(), [r.x0, r.y0, r.x1, r.y1].map(|v| v / 100)))
        .collect();
    let rules: Vec<String> = with(&shapes, &tech, |d| {
        let ids = d.report.violations.iter().map(|v| &tech.rules[v.rule].id);
        ids.cloned().collect()
    });
    assert_eq!(rules.len(), 6, "{rules:?}");
}

#[test]
fn lesson_text_has_no_stray_markup() {
    for l in bundled() {
        let mut texts: Vec<&str> = l.steps.iter().map(|s| s.text.as_str()).collect();
        texts.push(&l.cpu);
        for s in &l.steps {
            match &s.kind {
                StepKind::Mistake { after, hint, .. } => texts.extend([after.as_str(), hint]),
                StepKind::Draw { hint, .. }
                | StepKind::Probe { hint, .. }
                | StepKind::Spice { hint, .. }
                | StepKind::Compare { hint, .. }
                | StepKind::Slice { hint, .. } => texts.push(hint),
                StepKind::WriteRule { task, hint } => {
                    texts.push(hint);
                    texts.extend(task.trials.iter().map(|t| t.about.as_str()));
                }
                StepKind::Quiz { choices } => {
                    texts.extend(choices.iter().flat_map(|c| [c.text.as_str(), &c.reply]));
                }
                StepKind::Experiment { hint, .. } => texts.push(hint),
                StepKind::Number { hint, reply, .. }
                | StepKind::Encode { hint, reply, .. }
                | StepKind::Decode { hint, reply, .. } => texts.extend([hint.as_str(), reply]),
                StepKind::Program { hint, .. } | StepKind::Debug { hint, .. } => {
                    texts.push(hint);
                }
                StepKind::Read => {}
            }
        }
        for text in texts {
            for block in markdown::parse(text) {
                let s = match block {
                    markdown::Block::Paragraph(s)
                    | markdown::Block::Heading(s)
                    | markdown::Block::Item(_, s)
                    | markdown::Block::Note(s) => s,
                    // The panel is about this wide.
                    markdown::Block::Code(s) => {
                        assert!(s.lines().all(|l| l.chars().count() <= 38), "{}: {s}", l.id);
                        continue;
                    }
                };
                for span in s {
                    let stray =
                        span.style != markdown::Style::Code && span.text.contains(['*', '`', '#']);
                    assert!(!stray, "{}: {:?}", l.id, span.text);
                }
            }
        }
    }
}

#[test]
fn checks_answer_questions_about_the_design() {
    let tech = edu();
    let shapes = [
        ("metal1", [0, 0, 20, 4]),
        ("metal1", [0, 4, 4, 10]),
        ("metal1", [30, 0, 34, 4]),
        ("poly", [2, -5, 4, 20]),
    ];
    let ghost = vec![("poly".into(), Rect::new(200, -500, 400, 2000))];
    let ask = |text: &str| {
        let c = Check::parse(text, &tech).unwrap();
        with(&shapes, &tech, |d| {
            c.passes(
                d,
                Tracing {
                    ghost: &ghost,
                    before: &[],
                },
            )
        })
    };
    for (text, expected) in [
        // The L is one piece, 20λ by 10λ.
        (
            "exists(layer='metal1', min_w='20 lambda', min_h='10 lambda')",
            true,
        ),
        ("exists(layer='metal1', min_w='21 lambda')", false),
        ("exists(layer='metal1', min_w='2 um')", true),
        ("exists(layer='ndiff')", false),
        ("pieces(layer='metal1', count=2)", true),
        ("pieces(layer='metal1', count=3)", false),
        ("crosses(a='poly', b='metal1')", true),
        ("crosses(a='poly', b='ndiff')", false),
        ("matches_ghost()", true),
        ("no_violations()", true),
    ] {
        assert_eq!(ask(text), expected, "{text}");
    }
}

#[test]
fn ghosts_allow_one_lambda_of_slack_and_no_more() {
    let tech = edu();
    let ghost = vec![("metal1".into(), Rect::new(0, 0, 2000, 400))];
    let ok = |r: [i64; 4]| {
        with(&[("metal1", r)], &tech, |d| {
            Check::MatchesGhost.passes(
                d,
                Tracing {
                    ghost: &ghost,
                    before: &[],
                },
            )
        })
    };
    assert!(ok([0, 0, 20, 4]));
    assert!(ok([1, 1, 21, 5]));
    assert!(!ok([2, 0, 22, 4]));
    assert!(!ok([0, 0, 10, 4]));
    assert!(!ok([0, 0, 30, 4]));
}

#[test]
fn check_mistakes_are_explained() {
    let tech = edu();
    for (text, message) in [
        ("exists", "should look like"),
        ("exists()", "needs `layer`"),
        ("exists(layer='zinc')", "unknown layer \"zinc\""),
        ("exists(layer='poly', max='3')", "no setting called \"max\""),
        ("exists(layer='poly', layer='poly')", "given twice"),
        ("pieces(layer='poly', count=many)", "whole number"),
        ("no_violations(rule='poly.wdith')", "unknown rule"),
        ("simulate()", "unknown check"),
    ] {
        let e = Check::parse(text, &tech).unwrap_err();
        assert!(e.contains(message), "{text}: {e}");
    }
}

const SAMPLE: &str = r##"
[lesson]
id = "T1"
title = "Test"
module = "Tests"
minutes = 1
technology = "iclp-edu"

[[step]]
kind = "mistake"
title = "Thin"
text = "Draw it."
breaks = "poly.width"
broken = [["poly", 0, 0, 1, 10]]
after = "Found it."
fixed = [["poly", 0, 0, 2, 10]]
hint = "Wider."

[[step]]
kind = "quiz"
title = "Q"
text = "?"
choice = [{ text = "a", reply = "no" }, { text = "b", reply = "yes", right = true }]
"##;

#[test]
fn a_mistake_must_be_made_and_then_really_fixed() {
    let tech = edu();
    let mut p = Player::new(Lesson::from_toml(SAMPLE, &tech).unwrap(), 0);
    let draw = |p: &mut Player, shapes: &[(&str, [i64; 4])]| with(shapes, &tech, |d| p.update(d));
    // Doing it properly first isn't what was asked.
    assert_eq!(draw(&mut p, &[("poly", [0, 0, 2, 10])]), Update::None);
    assert!(!p.done());
    assert_eq!(
        draw(&mut p, &[("poly", [0, 0, 1, 10])]),
        Update::MistakeMade(Some(0))
    );
    assert!(p.mistake_made() && !p.done());
    assert_eq!(p.hint(), Some("Wider."));
    // It is only announced once.
    assert_eq!(draw(&mut p, &[("poly", [0, 0, 1, 11])]), Update::None);
    // Deleting everything isn't a fix.
    draw(&mut p, &[]);
    assert!(!p.done());
    assert!(p.next_step().is_none());
    assert_eq!(p.step(), 0);
    draw(&mut p, &[("poly", [0, 0, 2, 10])]);
    assert!(p.done());

    p.next_step();
    assert_eq!(p.step(), 1);
    assert!(!p.choose(0) && !p.done());
    assert!(p.choose(1) && p.done() && p.is_last());
    // Going back restores the design from there.
    assert_eq!(p.previous_step(), Some(Layout::default()));
    assert!(!p.mistake_made());
}

#[test]
fn lessons_that_cannot_be_finished_are_caught() {
    let tech = edu();
    let rehearsed = |from: &str, to: &str| {
        assert!(SAMPLE.contains(from));
        let lesson = Lesson::from_toml(&SAMPLE.replacen(from, to, 1), &tech).unwrap();
        rehearse(&lesson, &tech).join("\n")
    };
    assert_eq!(rehearsed("T1", "T2"), "");
    let e = rehearsed("0, 0, 1, 10", "0, 0, 2, 10");
    assert!(e.contains("doesn't break poly.width"), "{e}");
    let e = rehearsed("0, 0, 2, 10", "0, 0, 1.5, 10");
    assert!(e.contains("the fix still breaks"), "{e}");
    let e = rehearsed(
        "[[\"poly\", 0, 0, 1, 10]]",
        "[[\"poly\", 0, 0, 1, 10], [\"metal1\", 9, 0, 11, 10]]",
    );
    assert!(e.contains("also breaks [\"metal1.width\"]"), "{e}");
}

#[test]
fn every_problem_in_a_lesson_file_is_listed() {
    let src = SAMPLE
        .replace("breaks = \"poly.width\"", "breaks = \"poly.size\"")
        .replace(
            "[[\"poly\", 0, 0, 2, 10]]",
            "[[\"zinc\", 0, 0, 2, 10], [\"poly\", 5, 0, 2, 10]]",
        )
        .replace(", right = true", "");
    let e = Lesson::from_toml(&src, &edu()).unwrap_err().to_string();
    for part in [
        "4 problem(s)",
        "step 1: unknown rule \"poly.size\"",
        "step 1: unknown layer \"zinc\"",
        "left, bottom, right and top",
        "step 2: needs at least two choices",
    ] {
        assert!(e.contains(part), "{e}");
    }
}

#[test]
fn progress_survives_a_round_trip() {
    let lessons = bundled();
    let lesson = |id: &str| lessons.iter().find(|l| l.id == id).unwrap();
    let mut p = Progress::default();
    p.reach(lesson("A00.3"), 2);
    p.reach(lesson("A00.4"), 1);
    p.reach(lesson("D09.9"), 3);
    p.finish(lesson("A00.3"));
    p.finish(lesson("D09.8"));
    p.rules_met.insert("metal1.spacing".into());
    let back = Progress::from_text(&p.to_text()).unwrap();
    assert_eq!(back, p);
    assert!(back.finished.contains("A00.3") && !back.reached.contains_key("A00.3"));
    assert_eq!(back.resume(lesson("D09.9")), Some(3));
    // From a newer version, or empty.
    assert_eq!(
        Progress::from_text("streak = 4").unwrap(),
        Progress::default()
    );
    assert!(Progress::from_text("finished = 3").is_err());
}

#[test]
fn a_lesson_that_changed_says_so_until_it_is_finished_again() {
    let old = bundled().swap_remove(3);
    let new = Lesson {
        edition: old.edition + 1,
        ..old.clone()
    };
    let mut p = Progress::default();
    // Nobody has to know who hasn't been there yet, or only had a look.
    assert!(!p.updated(&new));
    p.reach(&old, 0);
    assert!(!p.updated(&new));
    // Left in the middle: the steps are no longer the same.
    p.reach(&old, 2);
    assert_eq!((p.resume(&old), p.updated(&old)), (Some(2), false));
    assert_eq!((p.resume(&new), p.updated(&new)), (None, true));
    // Finished: it stays finished.
    p.finish(&old);
    assert!(!p.updated(&old));
    assert!(p.updated(&new) && p.has_finished(&new));
    // A look at the new one isn't enough, but doing it is.
    p.reach(&new, 1);
    assert!(p.updated(&new) && p.resume(&new) == Some(1));
    p.finish(&new);
    assert!(!p.updated(&new) && p.has_finished(&new));
}

const TRY_IT: &str = r#"
[lesson]
id = "T2"
title = "Test"
module = "Tests"
minutes = 1
technology = "iclp-edu"
cpu = "Nowhere."

[[step]]
kind = "experiment"
title = "Try it"
text = "Reach 1 A."
sim = "circuit"
controls = ["voltage"]
hint = "Up."
[step.solution]
voltage = 12
[[step.aim]]
text = "1 A"
reading = "current"
min = 1

[[step]]
kind = "number"
title = "Count"
text = "What is 0101 + 0011 in binary?"
answer = 8
base = 2
reply = "Yes."
hint = "Carry."
"#;

#[test]
fn an_experiment_is_done_while_its_aims_are_met() {
    let mut p = Player::new(Lesson::from_toml(TRY_IT, &edu()).unwrap(), 0);
    assert!(!p.done());
    // The resistance isn't offered, so it can't be changed.
    p.set_control(1, 1.0);
    assert!(!p.done());
    p.set_control(0, 12.0);
    assert!(p.done());
    p.set_control(0, 11.5);
    assert!(!p.done(), "moving away again undoes it");
    p.solve_sim();
    p.next_step();
    assert_eq!(p.step(), 1);
    assert!(p.sim().is_some(), "it stays to look at");
    p.set_control(0, 0.0);
    assert_eq!(p.sim().unwrap().value("current"), Some(1.0));

    assert_eq!(p.enter_number("eight"), None);
    assert!(!p.wrong());
    assert_eq!(p.enter_number("0111"), Some(false));
    assert!(p.wrong() && !p.done());
    assert_eq!(p.enter_number("1000"), Some(true));
    assert!(p.done() && !p.wrong());

    // Starting in the middle shows the same simulation.
    let lesson = Lesson::from_toml(TRY_IT, &edu()).unwrap();
    let p = Player::new(lesson, 1);
    assert_eq!(p.sim().unwrap().value("current"), Some(1.0));
}

#[test]
fn problems_in_experiments_are_explained() {
    for (from, to, expected) in [
        ("\"circuit\"", "\"river\"", "unknown simulation \"river\""),
        ("voltage = 12", "voltage = 13", "voltage can't be 13"),
        ("voltage = 12", "resistance = 3", "which isn't shown"),
        ("\"current\"", "\"flow\"", "no reading \"flow\""),
        ("min = 1\n", "", "needs `min` or `max`"),
        ("base = 2", "base = 3", "base must be"),
        ("answer = 8", "answer = 8.5", "whole number"),
    ] {
        let src = TRY_IT.replacen(from, to, 1);
        assert_ne!(src, TRY_IT);
        let e = Lesson::from_toml(&src, &edu()).unwrap_err().to_string();
        assert!(e.contains(expected), "{e}");
    }
    let check = |from: &str, to: &str| {
        let lesson = Lesson::from_toml(&TRY_IT.replacen(from, to, 1), &edu()).unwrap();
        rehearse(&lesson, &edu()).join("\n")
    };
    assert_eq!(check("T2", "T3"), "");
    assert!(check("voltage = 12", "voltage = 11").contains("doesn't reach \"1 A\""));
    assert!(check("min = 1\n", "min = 0\n").contains("already complete"));
}

/// Every mistake a lesson asks for has a picture in which it goes wrong.
#[test]
fn every_mistake_shows_what_happens() {
    for (lesson, tech) in lessons() {
        for s in &lesson.steps {
            let StepKind::Mistake { fault, broken, .. } = &s.kind else {
                continue;
            };
            // Other mistakes aren't about what the factory can make.
            let Fault::Rule(rule) = fault else {
                continue;
            };
            let (lib, cell) = broken.to_library(&tech);
            let report = iclp_drc::check(&lib, cell, &tech).unwrap();
            for v in report.violations.iter().filter(|v| v.rule == *rule) {
                let w = iclp_drc::what_happens(v, &lib, cell, &tech);
                assert_eq!(w.is_some(), iclp_drc::has_picture(*rule, &tech));
                let Some(w) = w else {
                    // Only a real process has rules without one.
                    assert_ne!(lesson.technology, "iclp-edu", "{}", s.title);
                    continue;
                };
                // Corners 2.8λ apart where 3λ is needed just survive the blur.
                let close = s.title == "Corner to corner";
                assert!(w.fails || close, "{} {}: {}", lesson.id, s.title, w.result);
            }
        }
    }
}

/// The gates that lessons place are the ones that the learner drew.
#[test]
fn placed_cells_are_the_gates_from_their_lessons() {
    let lessons = bundled();
    let sorted = |l: &Layout| {
        // As areas, as a shape may be drawn in several boxes.
        let mut layers: Vec<&str> = l.shapes.iter().map(|s| s.0.as_str()).collect();
        layers.sort_unstable();
        layers.dedup();
        let area = |layer: &&str| {
            let rects = l.shapes.iter().filter(|s| s.0 == *layer).map(|s| s.1);
            iclp_geom::Region::from_rects(rects)
        };
        let areas: Vec<_> = layers.iter().map(|l| (l.to_string(), area(l))).collect();
        let mut names: Vec<_> = l.labels.iter().map(|n| format!("{n:?}")).collect();
        names.sort();
        (areas, names)
    };
    let mut used = BTreeSet::new();
    let edu = lessons.iter().filter(|l| l.technology == "iclp-edu");
    for placed in edu.flat_map(|l| &l.steps).filter_map(|s| {
        let start = s.start.as_ref()?;
        Some(&start.placed)
    }) {
        for p in placed {
            // The first step that starts with the finished gate or probes it.
            let id = match p.cell.as_str() {
                "inv" => "C06.3",
                "nand2" => "C06.5",
                "nor2" => "C06.6",
                // From an example, and checked in a test of its own.
                "full_adder" | "xor2_core" => continue,
                other => panic!("which lesson is {other} from?"),
            };
            let lesson = lessons.iter().find(|l| l.id == id).unwrap();
            let probed = |s: &iclp_academy::Step| matches!(s.kind, StepKind::Probe { .. });
            let step = lesson.steps.iter().position(probed).unwrap();
            assert_eq!(sorted(&p.inside), sorted(&lesson.layout_at(step)), "{id}");
            used.insert(p.cell.clone());
        }
    }
    assert_eq!(used.len(), 3);
}

const CIRCUIT: &str = r#"
[lesson]
id = "T3"
title = "Test"
module = "Tests"
minutes = 1
technology = "iclp-edu"

[[step]]
kind = "mistake"
title = "Cross"
text = "Join them."
start = [["metal1", 0, 0, 20, 4], ["metal1", 0, 10, 20, 14], { label = "A", on = "metal1", at = [1, 1] }, { label = "B", on = "metal1", at = [1, 11] }]
makes = "joined(a='A', b='B')"
broken = [["metal1", 0, 0, 20, 14], { label = "A", on = "metal1", at = [1, 1] }, { label = "B", on = "metal1", at = [1, 11] }]
after = "A short."
check = ["apart(a='A', b='B')"]
fixed = [["metal1", 0, 0, 20, 4], ["metal1", 0, 10, 20, 14], { label = "A", on = "metal1", at = [1, 1] }, { label = "B", on = "metal1", at = [1, 11] }]
hint = "Undo."

[[step]]
kind = "probe"
title = "Try it"
text = "Switch A."
start = [{ cell = "inv", at = [30, 0] }, { label = "A", on = "metal1", at = [34, 18] }, { label = "Y", on = "metal1", at = [45, 30] }, { label = "VDD", on = "metal1", at = [41, 47] }, { label = "GND", on = "metal1", at = [41, 2] }]
rows = ["A=0", "A=1"]
wire = "Y"
gives = ["1", "0"]
hint = "Click A."

[[step]]
kind = "slice"
title = "Cut it"
text = "Cut."
through = ["ndiff", "poly"]
line = [30, 10, 52, 10]
hint = "Across."
"#;

#[test]
fn a_mistake_can_be_one_that_breaks_no_rule() {
    let tech = edu();
    let lesson = Lesson::from_toml(CIRCUIT, &tech).unwrap();
    let mut p = Player::new(lesson.clone(), 0);
    let show = |p: &mut Player, layout: &Layout| {
        let (lib, cell) = layout.to_library(&tech);
        let report = iclp_drc::check(&lib, cell, &tech).unwrap();
        p.update(&Design::new(&lib, cell, &tech, &report))
    };
    let StepKind::Mistake { broken, fixed, .. } = &lesson.steps[0].kind else {
        panic!("it is a mistake");
    };
    // The fix is where the step starts, but the mistake has to be made first.
    assert_eq!(show(&mut p, fixed), Update::None);
    assert!(p.goals().iter().all(|g| !g.met));
    assert_eq!(show(&mut p, broken), Update::MistakeMade(None));
    assert!(p.mistake_made() && !p.done());
    show(&mut p, fixed);
    assert!(p.done());
}

#[test]
fn a_probe_step_wants_every_row_and_the_wire() {
    let tech = edu();
    let mut p = Player::new(Lesson::from_toml(CIRCUIT, &tech).unwrap(), 1);
    let (a, y) = (|on| [("A".to_owned(), Some(on))], ["Y".to_owned()]);
    p.probed(&a(false), None);
    p.probed(&a(false), Some((&["A".to_owned()], "0")));
    assert!(p.goals().iter().all(|g| !g.met), "Y wasn't clicked");
    assert_eq!(p.next_row().unwrap().0, a(false));
    p.probed(&a(false), Some((&y, "1")));
    assert_eq!(p.goals()[0].text, "A = 0: Y is 1");
    assert!(!p.done());
    assert_eq!(p.next_row().unwrap().0, a(true));
    p.probed(&a(true), Some((&y, "0")));
    assert!(p.done() && p.next_row().is_none());

    p.next_step();
    p.sliced(&["ndiff".into()]);
    assert!(!p.done());
    p.sliced(&["metal1".into(), "ndiff".into(), "poly".into()]);
    assert!(p.done());
}

#[test]
fn rows_can_have_to_be_tried_in_order() {
    let tech = edu();
    let text = CIRCUIT.replace("[\"A=0\", \"A=1\"]", "[\"A=0\", \"A=1\", \"A=0\"]");
    let text = text.replace("[\"1\", \"0\"]", "[\"1\", \"0\", \"1\"]\nin_order = true");
    let lesson = Lesson::from_toml(&text, &tech).unwrap();
    assert_eq!(rehearse(&lesson, &tech), [""; 0]);
    let mut p = Player::new(lesson, 1);
    let mut met = |on, level| {
        p.probed(
            &[("A".to_owned(), Some(on))],
            Some((&["Y".to_owned()], level)),
        );
        p.goals().iter().filter(|g| g.met).count()
    };
    assert_eq!(met(true, "0"), 0, "not the first row");
    assert_eq!(met(false, "X"), 0, "not what the row gives");
    assert_eq!(met(false, "1"), 1);
    assert_eq!(met(false, "1"), 1);
    assert_eq!(met(true, "0"), 2);
    assert_eq!(met(false, "1"), 3);
    assert!(p.done());

    let any = text.replace("[\"1\", \"0\", \"1\"]", "[\"?\", \"0\", \"1\"]");
    let mut p = Player::new(Lesson::from_toml(&any, &tech).unwrap(), 1);
    p.probed(
        &[("A".to_owned(), Some(false))],
        Some((&["Y".to_owned()], "X")),
    );
    assert!(p.goals()[0].met, "any level will do for the first row");

    let same = text.replace("\"A=1\", \"A=0\"]", "\"A=0\", \"A=0\"]");
    let e = Lesson::from_toml(&same, &tech).unwrap_err().to_string();
    assert!(e.contains("two rows after each other are the same"), "{e}");
}

#[test]
fn checks_follow_a_circuit_that_remembers() {
    let tech = edu();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/counter4.iclp");
    let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
    let cell = lib.find_cell("counter4").unwrap();
    let report = iclp_drc::check(&lib, cell, &tech).unwrap();
    let d = Design::new(&lib, cell, &tech, &report);
    let try_it = |text: &str| {
        let check = Check::parse(text, &tech).unwrap();
        let trouble = check.trouble(&d);
        assert_eq!(
            check.passes(&d, Tracing::default()),
            trouble.is_none(),
            "{text}"
        );
        (check.goal(&tech), trouble.unwrap_or_default())
    };
    let (goal, trouble) = try_it("counts(wire='Q', bits=4, by=1, reset='RST')");
    assert_eq!(
        goal,
        "Q goes up by 1 when CLK rises, and starts at 0 after RST"
    );
    assert_eq!(trouble, "");
    let (_, trouble) = try_it("counts(wire='Q', bits=4, by=2, reset='RST')");
    assert!(trouble.contains("Q0 should be 0, but it is 1"), "{trouble}");
    let (goal, trouble) = try_it("clocked(wire='Q1', next='(not RST) and (Q0 xor Q1)')");
    assert!(goal.starts_with("Q1 becomes (not RST) and"), "{goal}");
    assert_eq!(trouble, "");
    let (goal, trouble) = try_it("follows(wire='Q0', is='CLK', when='RST')");
    assert_eq!(goal, "Q0 is CLK while RST is 1, and then keeps it");
    assert!(trouble.starts_with("With CLK = "), "{trouble}");
    let (goal, trouble) = try_it("runs_at(ns=2.5)");
    assert_eq!((&*goal, &*trouble), ("Its clock can tick every 2.5 ns", ""));
    let (_, trouble) = try_it("runs_at(ns=1)");
    assert!(trouble.contains("every 1.87 ns"));
    let (_, trouble) = try_it("clocked(wire='Q', bits=5, next='D')");
    assert_eq!(trouble, "There is no pin called Q yet.");
    for (text, expected) in [
        ("runs_at(ns=0)", "more than 0"),
        ("runs_at()", "needs `ns`"),
        ("clocked(wire='Q')", "needs `next`"),
        ("counts(wire='Q', reset='RST')", "needs `by`"),
        ("clocked(wire='Q', next='D', bits=65)", "1 to 64"),
    ] {
        let e = Check::parse(text, &tech).unwrap_err();
        assert!(e.contains(expected), "{e}");
    }
}

#[test]
fn circuit_steps_that_cannot_be_finished_are_caught() {
    let tech = edu();
    let rehearsed = |from: &str, to: &str| {
        assert!(CIRCUIT.contains(from), "{from}");
        let lesson = Lesson::from_toml(&CIRCUIT.replacen(from, to, 1), &tech).unwrap();
        rehearse(&lesson, &tech).join("\n")
    };
    assert_eq!(rehearsed("T3", "T4"), "");
    for (from, to, expected) in [
        ("0, 0, 20, 14]", "0, 0, 20, 4]", "doesn't lead to"),
        ("[\"1\", \"0\"]", "[\"1\", \"1\"]", "Y is 0 in row 2, not 1"),
        ("wire = \"Y\"", "wire = \"A\"", "can't be explained"),
        ("[\"A=0\"", "[\"A=0, B=1\"", "every input: A"),
        ("30, 10, 52, 10", "30, 24, 52, 24", "doesn't go through"),
    ] {
        let e = rehearsed(from, to);
        let e = e.replace("isn't a wire whose level can", "can't");
        assert!(e.contains(expected), "{e}");
    }
    for (from, to, expected) in [
        (
            "cell = \"inv\"",
            "cell = \"nand9\"",
            "use one of adder8, full_adder, inv",
        ),
        ("label = \"A\"", "label = \"A B\"", "can't be a label"),
        ("\"A=1\"]", "\"A=2\"]", "should look like A=1"),
        ("[\"1\", \"0\"]", "[\"1\"]", "one level for each row"),
        ("makes", "breaks", "unknown rule"),
        (
            "through = [\"ndiff\"",
            "through = [\"zinc\"",
            "unknown layer",
        ),
        ("at = [30, 0]", "to = [30, 0]", "each thing on the canvas"),
    ] {
        let src = CIRCUIT.replacen(from, to, 1);
        assert_ne!(src, CIRCUIT);
        let e = Lesson::from_toml(&src, &tech).unwrap_err().to_string();
        assert!(e.contains(expected), "{e}");
    }
}

#[test]
fn checks_answer_questions_about_the_circuit() {
    let tech = edu();
    let lessons = bundled();
    let find = |id: &str| lessons.iter().find(|l| l.id == id).unwrap();
    let ask = |layout: &Layout, text: &str| {
        let (lib, cell) = layout.to_library(&tech);
        let report = iclp_drc::check(&lib, cell, &tech).unwrap();
        let c = Check::parse(text, &tech).unwrap();
        c.passes(&Design::new(&lib, cell, &tech, &report), Tracing::default())
    };
    let inverter = find("C06.3").layout_at(8);
    for (text, expected) in [
        ("transistors(device='nmos', count=1)", true),
        ("transistors(device='pmos', count=2)", false),
        (
            "transistors(device='pmos', count=1, w='8 lambda', l='2 lambda')",
            true,
        ),
        ("transistors(device='pmos', count=1, w='6 lambda')", false),
        ("transistors(device='pmos', count=0, w='6 lambda')", true),
        ("wired(device='nmos')", true),
        ("side_by_side(device='nmos', count=2)", false),
        ("label(name='A')", true),
        ("label(name='A', count=2)", false),
        ("label(name='Q')", false),
        ("joined(a='A', b='Y')", false),
        ("joined(a='Y', b='Y')", true),
        ("apart(a='A', b='Y')", true),
        ("apart(a='A', b='Q')", false),
        ("whole(name='VDD')", true),
        ("whole(name='Q')", false),
        ("truth(wire='Y', is='not A')", true),
        ("truth(wire='Y', is='A')", false),
        ("truth(wire='A', is='A')", false),
        ("truth(wire='Y', is='not B')", false),
        ("fits(w='22 lambda', h='49 lambda')", true),
        ("fits(w='21 lambda', h='49 lambda')", false),
        ("placed(cell='inv', count=0)", true),
        ("matches(circuit='inverter')", true),
        ("matches(circuit='inverter_sized')", true),
        ("matches(circuit='nand2')", false),
        ("differs(circuit='inverter')", false),
        ("differs(circuit='nand2')", true),
    ] {
        assert_eq!(ask(&inverter, text), expected, "{text}");
    }
    let two_apart = find("C05.6").layout_at(3);
    assert!(!ask(&two_apart, "whole(name='B')"));
    let and = find("C06.7").layout_at(5);
    assert!(ask(&and, "placed(cell='nand2', count=1)"));
    assert!(ask(&and, "transistors(device='nmos', count=3)"));
    let empty = Layout::default();
    assert!(!ask(&empty, "wired(device='nmos')"));
    assert!(!ask(&empty, "matches(circuit='nand2')"));
    assert!(!ask(&empty, "differs(circuit='nand2')"));
    assert!(!ask(&empty, "truth(wire='Y', is='not A')"));
    for (text, message) in [
        ("transistors(device='jfet', count=1)", "unknown device"),
        ("transistors(device='nmos')", "needs `count`"),
        ("truth(wire='Y', is='A and B or C')", "bracket"),
        ("joined(a='A')", "needs `b`"),
        ("matches(circuit='nand9')", "use one of inverter, "),
    ] {
        let e = Check::parse(text, &tech).unwrap_err();
        assert!(e.contains(message), "{text}: {e}");
    }
}

#[test]
fn outlines_go_away_as_they_are_traced() {
    let tech = edu();
    let lessons = bundled();
    let lesson = lessons.iter().find(|l| l.id == "C05.2").unwrap();
    let mut p = Player::new(lesson.clone(), 3);
    let mut layout = lesson.layout_at(3);
    let square = Rect::new(500, 800, 900, 1200);
    let mut left = |p: &mut Player, add: Option<Rect>| {
        layout.shapes.extend(add.map(|r| ("metal1".to_owned(), r)));
        let (lib, cell) = layout.to_library(&tech);
        let report = iclp_drc::check(&lib, cell, &tech).unwrap();
        p.update(&Design::new(&lib, cell, &tech, &report));
        p.ghost().to_vec()
    };
    let before = left(&mut p, None);
    // Only the three metal squares are new in this step.
    assert_eq!(before.len(), 3);
    assert!(before.iter().any(|g| g.1 == square));
    let after = left(&mut p, Some(square));
    assert_eq!(after.len(), 2);
    assert!(after.iter().all(|g| g.1 != square));
}

#[test]
fn the_view_fits_what_is_on_the_canvas_in_that_step() {
    let lessons = bundled();
    let lesson = lessons.iter().find(|l| l.id == "C05.6").unwrap();
    // Two transistors, then two wires that cross, then two inverters.
    let tall = lesson.extent(0).unwrap();
    let wires = lesson.extent(2).unwrap();
    assert_eq!(lesson.extent(3), Some(wires));
    assert!(tall.contains_rect(&Rect::new(500, 700, 1700, 4400)));
    assert_eq!(wires, Rect::new(0, 0, 3000, 2400));
    assert_eq!(lesson.extent(5).unwrap(), Rect::new(0, 0, 4400, 4900));
}

#[test]
fn a_compare_step_wants_the_right_circuit() {
    let tech = edu();
    let lessons = bundled();
    let lesson = lessons.iter().find(|l| l.id == "C07.3").unwrap();
    let mut p = Player::new(lesson.clone(), 1);
    p.compared("nor2", 4);
    assert!(!p.done());
    p.compared("nand2", 0);
    assert!(p.done());
    assert!(p.goals()[0].text.ends_with("the same circuit"));

    // A lesson that says the wrong thing about it is caught.
    let mut wrong = lesson.clone();
    let StepKind::Compare { same, .. } = &mut wrong.steps[1].kind else {
        panic!("it is a comparison");
    };
    *same = false;
    let problems = rehearse(&wrong, &tech).join("\n");
    assert!(problems.contains("there are 0 differences"), "{problems}");
    // The rounds after it are compared for the learner.
    assert_eq!(lesson.steps[3].compared_with().unwrap().name, "nand2");
    assert_eq!(lesson.steps[2].compared_with(), None);
}

/// C07.2 explains a netlist line by line, so it has to be the real one.
#[test]
fn the_netlists_are_as_the_lesson_says() {
    let tech = edu();
    let lessons = bundled();
    let lesson = lessons.iter().find(|l| l.id == "C07.2").unwrap();
    let netlist = |step: usize| {
        assert!(lesson.steps[step].netlist);
        let (lib, cell) = lesson.layout_at(step).to_library(&tech);
        let circuit = iclp_extract::circuit(&lib, cell, &tech);
        iclp_extract::spice(&circuit, &lib, cell, &tech)
    };
    let line = "M1 Y A GND GND nmos W=0.6u L=0.2u";
    assert!(lesson.steps[1].text.contains(line));
    assert!(netlist(1).contains(line), "{}", netlist(1));
    let nand = netlist(4);
    assert!(nand.contains(" n1 ") && !nand.contains("n2"), "{nand}");
}

/// Nobody should get through by always clicking the same place.
#[test]
fn right_answers_are_not_always_in_the_same_place() {
    let mut places: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for l in bundled() {
        for s in &l.steps {
            if let StepKind::Quiz { choices } = &s.kind {
                let right = choices.iter().position(|c| c.right).unwrap();
                places.entry(l.module.clone()).or_default().push(right);
            }
        }
    }
    for (module, places) in places {
        for place in 0..3 {
            let same = places.iter().filter(|p| **p == place).count();
            assert!(same * 3 <= places.len() * 2, "{module}: {places:?}");
        }
    }
}

/// Learners build on the cells they keep, so these must be worth keeping.
#[test]
fn cells_worth_keeping_are_finished() {
    let mut names = Vec::new();
    for (lesson, tech) in lessons() {
        for (i, step) in lesson.steps.iter().enumerate() {
            let Some(name) = &step.keep else { continue };
            let at = format!("{} step {}", lesson.id, i + 1);
            let layout = match &step.kind {
                StepKind::Draw { solution, .. } => (**solution).clone(),
                _ => lesson.layout_at(i),
            };
            let (lib, cell) = layout.to_library(&tech);
            assert!(name.starts_with("my_"), "{at}: {name}");
            names.push(name.clone());
            if lib.bbox(cell).is_none() {
                // The parts of the processor only have a schematic at first.
                let drawn = lib.cell(cell).unwrap().schematic();
                let drawn = drawn.unwrap_or_else(|| panic!("{at}: empty"));
                let wiring = iclp_schematic::Wiring::new(drawn, &tech);
                let odd: Vec<&str> = wiring.problems.iter().map(|p| p.text.as_str()).collect();
                assert!(odd.is_empty(), "{at}: {odd:?}");
                let is_pin =
                    |p: &iclp_db::SchematicPart| matches!(p.symbol, iclp_db::Symbol::Pin(_));
                assert!(drawn.parts.iter().any(is_pin), "{at}: no pins");
                continue;
            }
            let report = iclp_drc::check(&lib, cell, &tech).unwrap();
            assert!(
                report.violations.is_empty(),
                "{at}: {:?}",
                report.violations
            );
            let circuit = iclp_extract::circuit(&lib, cell, &tech);
            assert!(!circuit.transistors.is_empty(), "{at}");
            let pins: Vec<&str> = lib
                .cell(cell)
                .unwrap()
                .labels()
                .map(|(_, l)| l.text.as_str())
                .collect();
            for pin in ["VDD", "GND"] {
                assert!(pins.contains(&pin), "{at}: no {pin}");
            }
            let out = [
                "Y", "Y0", "S", "S0", "Q", "Q0", "A0", "PC0", "OR", "OR0", "LT",
            ]
            .iter()
            .any(|p| pins.contains(p));
            assert!(out, "{at}: no output");
        }
    }
    let all = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), all, "a name is used twice");
    assert!(all >= 7);
}

/// Makes `lessons/spice` with the ngspice that is installed, if `ICLP_SAVE` is
/// set, and otherwise compares the two.
#[test]
#[ignore = "needs ngspice"]
fn the_saved_voltages_are_what_ngspice_gives() {
    use iclp_sim::spice::{Curves, Ngspice, thresholds};
    let ngspice = Ngspice::find(None).expect("ngspice is installed");
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../lessons/spice/");
    for (l, tech) in lessons() {
        for (i, s) in l.steps.iter().enumerate() {
            let StepKind::Spice { setup, .. } = &s.kind else {
                continue;
            };
            let (bench, deck) = iclp_academy::spice_deck(&l.layout_at(i), setup, &tech).unwrap();
            let limit = std::time::Duration::from_secs(60);
            let raw = ngspice.raw(&deck, limit, &|| false).unwrap();
            let name = format!("{folder}{}-{}", l.id, i + 1);
            if std::env::var_os("ICLP_SAVE").is_some() {
                std::fs::write(format!("{name}.cir"), &deck).unwrap();
                std::fs::write(format!("{name}.raw"), &raw).unwrap();
                continue;
            }
            let old = iclp_academy::saved_curves(&deck).expect("saved");
            let new = Curves::from_raw(&raw).unwrap();
            for net in &bench.outputs {
                let (old_net, new_net) = (old.net(*net).unwrap(), new.net(*net).unwrap());
                for (x, v) in old.at.iter().zip(old_net) {
                    assert!((new.value(new_net, *x) - v).abs() < 0.02, "{name} at {x}");
                }
            }
            if setup.what == Voltages::Rest {
                for (a, b) in old.supply.iter().zip(&new.supply) {
                    assert!((a / b - 1.0).abs() < 0.05, "{name}: {a} A, {b} A");
                }
            }
            let supply = tech.supply.unwrap();
            let both = [&old, &new].map(|c| thresholds(c, &bench.outputs, supply).len());
            assert_eq!(both[0], both[1]);
        }
    }
}

/// C07.5 asks for numbers that the learner measures.
#[test]
fn the_voltages_are_as_the_lesson_says() {
    use iclp_sim::spice::{changes, thresholds};
    let tech = edu();
    let supply = tech.supply.unwrap();
    let lessons = bundled();
    let lesson = lessons.iter().find(|l| l.id == "C07.5").unwrap();
    let result = |step: usize, raise: Option<&str>| {
        let canvas = lesson.layout_at(step - 1);
        let what = raise.map_or(Voltages::All, |r| Voltages::Raise(r.into()));
        let setup = Setup { what, load: None };
        let (bench, deck) = iclp_academy::spice_deck(&canvas, &setup, &tech).unwrap();
        (iclp_academy::saved_curves(&deck).expect("saved"), bench)
    };
    let answer = |step: usize| match &lesson.steps[step - 1].kind {
        StepKind::Number {
            answer, tolerance, ..
        } => (*answer, *tolerance),
        other => panic!("{other:?}"),
    };
    let (curves, bench) = result(3, None);
    let found = changes(&curves, &bench, &bench.outputs, supply);
    let [fall, rise] = &found[..] else {
        panic!("{found:?}");
    };
    assert!(!fall.rises && rise.rises);
    let (want, slack) = answer(4);
    let delays = [fall.delay(), rise.delay()].map(|d| d * 1e12);
    assert!((delays[0] - want).abs() < slack / 2.0, "{delays:?}");
    assert!(delays[1] > delays[0] * 1.3, "{delays:?}");

    let at = |step| {
        let (curves, bench) = result(step, Some("A"));
        let found = thresholds(&curves, &bench.outputs, supply);
        assert_eq!(found.len(), 1);
        found[0].at
    };
    let (want, slack) = answer(8);
    assert!((at(7) - want).abs() < slack / 2.0, "{}", at(7));
    assert!((at(9) - supply / 2.0).abs() < 0.015, "{}", at(9));
}

/// Names `wires` in a cell, places it on its own and gives its truth table.
fn table_of(cell: &str, tech: &Technology) -> (usize, iclp_sim::TruthTable) {
    let (lib, top) = cell_of(cell, tech);
    let report = iclp_drc::check(&lib, top, tech).unwrap();
    assert!(report.violations.is_empty(), "{cell}: {report:?}");
    let circuit = iclp_extract::circuit(&lib, top, tech);
    let table = iclp_sim::TruthTable::new(&circuit, tech).unwrap();
    (circuit.transistors.len(), table)
}

/// What is in a ready-made cell, as a design of its own.
fn cell_of(cell: &str, tech: &Technology) -> (iclp_db::Library, iclp_db::CellId) {
    let src = format!(
        "[lesson]\nid = \"T\"\ntitle = \"T\"\nmodule = \"T\"\nminutes = 1\n\
         technology = \"{}\"\nstart = [{{ cell = \"{cell}\", at = [0, 0] }}]\n\
         [[step]]\nkind = \"read\"\ntitle = \"T\"\ntext = \"T\"\n",
        tech.name
    );
    let layout = Lesson::from_toml(&src, tech).unwrap().start;
    // Labels only count in the open cell, so that is what is looked at.
    layout.placed[0].inside.to_library(tech)
}

#[test]
fn ready_made_cells_for_later_lessons_work() {
    let (edu, sky) = (edu(), iclp_tech::bundled("sky130").unwrap());
    for (cell, tech, transistors, formula) in [
        ("inv_wide", &edu, 2, "not A"),
        ("inv", &sky, 2, "not A"),
        ("nand2", &sky, 4, "not (A and B)"),
        ("and2", &sky, 6, "A and B"),
        ("or2", &sky, 6, "A or B"),
        ("xor2", &sky, 10, "A xor B"),
        ("mux2", &sky, 14, "(A and not SEL) or (B and SEL)"),
    ] {
        let (count, table) = table_of(cell, tech);
        assert_eq!(count, transistors);
        let formula = iclp_sim::Formula::parse(formula).unwrap();
        let want = table.expected(&formula).unwrap();
        for (row, want) in table.rows.iter().zip(want) {
            assert_eq!(row.outputs[0].bit(), Some(want), "{cell}");
        }
    }
    for (cell, tech, carry) in [
        ("full_adder", &edu, "COUT"),
        ("half_adder", &sky, "C"),
        ("full_adder", &sky, "COUT"),
    ] {
        let (_, table) = table_of(cell, tech);
        let outputs = table.pins.outputs.iter();
        let names: Vec<&str> = outputs.map(|p| p.name.as_str()).collect();
        for row in &table.rows {
            let ones = row.inputs.iter().filter(|i| **i).count();
            let bit = |name: &str| {
                let place = names.iter().position(|n| *n == name).unwrap();
                usize::from(row.outputs[place].bit().unwrap())
            };
            assert_eq!(2 * bit(carry) + bit("S"), ones);
        }
    }
}

/// What a latch or a flip-flop does can't be said in a truth table.
#[test]
fn ready_made_cells_that_remember_work() {
    let sky = iclp_tech::bundled("sky130").unwrap();
    let (count, table) = table_of("switches", &sky);
    // Both switches closed, or both open, is not for this cell to decide.
    assert_eq!((count, table.pins.inputs.len()), (4, 4));
    for (cell, transistors, check) in [
        (
            "sr_latch",
            8,
            "follows(wire='Q', is='not SN', when='not (SN and RN)')",
        ),
        ("d_latch_nands", 16, "follows(wire='Q', is='D', when='EN')"),
        ("d_latch", 10, "follows(wire='Q', is='D', when='EN')"),
        ("dff", 22, "clocked(wire='Q', next='D')"),
        (
            "reg_bit",
            44,
            "clocked(wire='Q', next='(not RST) and ((EN and D) or ((not EN) and Q))')",
        ),
        (
            "reg32",
            1408,
            "clocked(wire='Q', bits=32, next='(not RST) and ((EN and D) or ((not EN) and Q))')",
        ),
        ("count_bit", 68, "whole(name='Q')"),
        ("count4", 272, "counts(wire='Q', bits=4, by=1, reset='RST')"),
        ("pc8", 544, "counts(wire='PC', bits=8, by=4, reset='RST')"),
        (
            "pc32",
            2176,
            "counts(wire='PC', bits=32, by=4, reset='RST')",
        ),
        ("traffic_lights", 78, "clocked(wire='S1', next='S0')"),
    ] {
        let (lib, top) = cell_of(cell, &sky);
        let report = iclp_drc::check(&lib, top, &sky).unwrap();
        assert!(report.violations.is_empty(), "{cell}: {report:?}");
        let circuit = iclp_extract::circuit(&lib, top, &sky);
        assert_eq!(circuit.transistors.len(), transistors, "{cell}");
        let check = Check::parse(check, &sky).unwrap();
        let design = Design::new(&lib, top, &sky, &report);
        assert!(
            check.passes(&design, Tracing::default()),
            "{cell}: {:?}",
            check.trouble(&design)
        );
    }
}

/// E10.5 and E10.7 ask for the time between two ticks that ICLP gives.
#[test]
fn lessons_know_how_fast_the_counters_are() {
    let sky = iclp_tech::bundled("sky130").unwrap();
    for (id, cell) in [("E10.5", "count4"), ("E10.7", "pc32")] {
        let (lib, top) = cell_of(cell, &sky);
        let circuit = iclp_extract::circuit(&lib, top, &sky);
        let speed = iclp_sim::Speed::new(&circuit, &sky).unwrap();
        let period = speed.clocked.unwrap().period * 1e9;
        let (lesson, _) = lessons().into_iter().find(|(l, _)| l.id == id).unwrap();
        let asked = lesson.steps.iter().any(|s| match &s.kind {
            StepKind::Number {
                answer, tolerance, ..
            } => (answer - period).abs() <= tolerance / 2.0,
            _ => false,
        });
        assert!(asked, "{id}: {cell} takes {period} ns");
    }
}

/// One symbol for eight inverters, and a line for eight wires.
#[test]
fn a_lesson_can_have_buses_in_its_schematic() {
    let text = r#"
[lesson]
id = "T1"
title = "Buses"
module = "Test"
minutes = 1
technology = "sky130"
cpu = "None."

[[step]]
kind = "read"
title = "Eight at once"
text = "Look."
view = "schematic"
start = [
  { spare = "inv" },
  { pin = "A[7:0]", at = [-8, 0] },
  { symbol = "inv", at = [0, 0], copies = 8 },
  { name = "GND,Y[6:0]", at = [8, 0] },
  { wire = [[-8, 0], [-3, 0]] },
  { wire = [[3, 0], [8, 0]] },
]
"#;
    let sky = iclp_tech::bundled("sky130").unwrap();
    let lesson = Lesson::from_toml(text, &sky).unwrap();
    let (lib, top) = lesson.layout_at(0).to_library(&sky);
    let drawn = iclp_schematic::circuit(&lib, top, &sky).unwrap().netlist;
    assert_eq!(drawn.parts.len(), 16);
    let drives_ground = drawn.parts.iter().filter(|p| {
        let on = |n: &usize| drawn.nets[*n] == "GND";
        p.ends.iter().all(on)
    });
    assert_eq!(drives_ground.count(), 1, "the highest bit");

    for (from, to, about) in [
        ("copies = 8", "copies = 0", "0 copies"),
        ("GND,Y[6:0]", "GND,,Y", "can't be the name"),
        ("A[7:0]", "A[9999:0]", "can't be a pin"),
    ] {
        let e = Lesson::from_toml(&text.replace(from, to), &sky).unwrap_err();
        assert!(e.to_string().contains(about), "{e}");
    }
}

/// The big adders have too many inputs for a truth table.
#[test]
fn ready_made_adders_add() {
    let sky = iclp_tech::bundled("sky130").unwrap();
    for (cell, transistors, bits, subtracts) in [
        ("adder4", 152, 4, false),
        ("adder8", 304, 8, false),
        ("fast8", 526, 8, false),
        ("adder32", 1216, 32, false),
        ("fast32", 2506, 32, false),
        ("addsub32", 1536, 32, true),
    ] {
        let (lib, top) = cell_of(cell, &sky);
        let report = iclp_drc::check(&lib, top, &sky).unwrap();
        assert!(report.violations.is_empty(), "{cell}: {report:?}");
        let circuit = iclp_extract::circuit(&lib, top, &sky);
        assert_eq!(circuit.transistors.len(), transistors, "{cell}");
        let start = iclp_sim::Simulator::new(&circuit, &sky);
        let pins = iclp_sim::Pins::new(&circuit, &start);
        let adder = iclp_sim::Adder::new(&pins).unwrap();
        assert_eq!((adder.bits(), adder.subtracts()), (bits, subtracts));
        let tested = adder.test(&start, &pins, transistors);
        assert!(
            tested.wrong == 0 && tested.tried > 400,
            "{cell}: {tested:?}"
        );
    }
}

/// The shifter and the ALU of E11. With two pins the wrong way round, they don't
/// pass, and it says which answers are wrong.
#[test]
fn the_ready_made_alu_calculates() {
    let sky = iclp_tech::bundled("sky130").unwrap();
    for (cell, transistors, pins) in [
        ("shifter32", 3142, ["N0", "N1"]),
        ("alu32", 7308, ["F0", "F1"]),
    ] {
        let (lib, top) = cell_of(cell, &sky);
        let circuit = iclp_extract::circuit(&lib, top, &sky);
        assert_eq!(circuit.transistors.len(), transistors, "{cell}");
        let start = iclp_sim::Simulator::new(&circuit, &sky);
        let mut all = iclp_sim::Pins::new(&circuit, &start);
        let alu = iclp_sim::Alu::new(&all).unwrap();
        assert_eq!((alu.bits(), alu.is_shifter()), (32, cell == "shifter32"));
        let tested = alu.test(&start, &all, transistors);
        assert!(
            tested.wrong == 0 && tested.tried > 300,
            "{cell}: {tested:?}"
        );

        let [a, b] = pins.map(|name| all.inputs.iter().position(|p| p.name == name).unwrap());
        let nets = std::mem::take(&mut all.inputs[a].nets);
        let nets = std::mem::replace(&mut all.inputs[b].nets, nets);
        all.inputs[a].nets = nets;
        assert!(!alu.is_right(&start, &all, transistors));
        let tested = alu.test(&start, &all, transistors);
        assert_eq!(tested.examples.len(), 20, "{cell}");
        let mistakes = &tested.examples;
        // The ALU does "less than" instead.
        let mut texts = mistakes.iter().map(|m| &m.text);
        assert!(
            texts.any(|t| t.contains("moved left by 1:")),
            "{mistakes:?}"
        );
    }
}

/// In D09, learners draw the circuit first. One that is only nearly right
/// doesn't pass.
#[test]
fn only_the_right_schematic_passes() {
    let (lesson, tech) = lessons().find(|(l, _)| l.id == "D09.2").unwrap();
    let step = &lesson.steps[1];
    let StepKind::Draw { solution, .. } = &step.kind else {
        panic!("it is a drawing step");
    };
    let passes = |layout: &Layout| {
        let (lib, cell) = layout.to_library(&tech);
        let report = iclp_drc::check(&lib, cell, &tech).unwrap();
        let mut player = Player::new(lesson.clone(), 1);
        player.update(&Design::new(&lib, cell, &tech, &report));
        player.done()
    };
    assert!(passes(solution));
    let mut names_swapped = (**solution).clone();
    for s in &mut names_swapped.signs {
        if let Sign::Plain(p) = s
            && let Some(name @ ("S" | "C")) = p.symbol.name()
        {
            let other = if name == "S" { "C" } else { "S" };
            p.symbol = iclp_db::Symbol::Pin(other.into());
        }
    }
    assert!(!passes(&names_swapped));
    let mut cut = (**solution).clone();
    cut.wires.pop();
    assert!(!passes(&cut));
    let mut other_gate = (**solution).clone();
    for s in &mut other_gate.signs {
        if let Sign::Cell(name, ..) = s
            && name == "and2"
        {
            *name = "xor2".into();
        }
    }
    assert!(!passes(&other_gate));
}

#[test]
fn mistakes_in_a_schematic_are_found_when_a_lesson_is_read() {
    let read = |items: &str| {
        let text = format!(
            "[lesson]\nid = \"X\"\ntitle = \"t\"\nmodule = \"m\"\nminutes = 1\n\
             technology = \"sky130\"\n[[step]]\nkind = \"read\"\ntitle = \"t\"\n\
             text = \"t\"\nstart = [{items}]\n"
        );
        Lesson::read(&text).map(|_| ()).map_err(|e| e.to_string())
    };
    read(r#"{ spare = "and2" }, { symbol = "and2", at = [0, 0] }"#).unwrap();
    for (items, problem) in [
        (r#"{ symbol = "and2", at = [0, 0] }"#, "placed or spare"),
        (r#"{ spare = "nothing" }"#, "unknown cell"),
        (
            r#"{ spare = "tap" }, { symbol = "tap", at = [0, 0] }"#,
            "no pins",
        ),
        ("{ wire = [[0, 0], [3, 2]] }", "level or upright"),
    ] {
        let found = read(items).unwrap_err();
        assert!(found.contains(problem), "{items}: {found}");
    }
}

/// D08.1 shows the adder that comes with ICLP, not one that only looks like it.
#[test]
fn the_adder_has_no_broken_rules_and_eight_full_adders() {
    let lesson = bundled().into_iter().find(|l| l.id == "D08.1").unwrap();
    let adder = lesson.layout_at(3);
    let full = adder.placed.iter().filter(|p| p.cell == "full_adder");
    assert_eq!(full.count(), 8);
    let tech = edu();
    let (lib, cell) = adder.to_library(&tech);
    let report = iclp_drc::check(&lib, cell, &tech).unwrap();
    assert!(report.violations.is_empty());
}

/// Tracing on a layer that already has something on it.
#[test]
fn what_was_there_before_does_not_count_as_drawn_too_much() {
    let (lesson, tech) = lessons().find(|(l, _)| l.id == "D08.4").unwrap();
    let step = 3;
    let StepKind::Draw { ghost, .. } = &lesson.steps[step].kind else {
        panic!("it is a drawing step");
    };
    let mut p = Player::new(lesson.clone(), step);
    let mut layout = lesson.layout_at(step);
    let left = |p: &mut Player, layout: &Layout| {
        let (lib, cell) = layout.to_library(&tech);
        let report = iclp_drc::check(&lib, cell, &tech).unwrap();
        p.update(&Design::new(&lib, cell, &tech, &report));
        p.ghost().len()
    };
    assert_eq!(left(&mut p, &layout), 4);
    layout.shapes.push(ghost.shapes[0].clone());
    assert_eq!(left(&mut p, &layout), 3);
    // Something that nobody asked for brings all of them back.
    let stray = Rect::new(2000, 0, 2170, 170);
    layout.shapes.push(("licon1".into(), stray));
    assert_eq!(left(&mut p, &layout), 4);
}

#[test]
fn a_cell_can_be_placed_upside_down() {
    let lesson = bundled().into_iter().find(|l| l.id == "D08.2").unwrap();
    let StepKind::Draw { solution, .. } = &lesson.steps[4].kind else {
        panic!("it is a drawing step");
    };
    assert_eq!(solution.bbox(), Some(Rect::new(0, 0, 2200, 9400)));
}

#[test]
fn shapes_in_cells_do_not_count_as_too_much() {
    let (lesson, tech) = lessons().into_iter().find(|l| l.0.id == "D08.7").unwrap();
    let tech = &tech;
    let step = 2;
    let StepKind::Draw { ghost, .. } = &lesson.steps[step].kind else {
        panic!("{:?}", lesson.steps[step]);
    };
    let ghost = &ghost.shapes;
    let mut canvas = lesson.layout_at(step);
    assert_eq!(canvas.placed.len(), 3);
    let mut p = Player::new(lesson.clone(), step);
    let left = |p: &mut Player, canvas: &iclp_academy::Layout| {
        let (lib, cell) = canvas.to_library(tech);
        let report = iclp_drc::check(&lib, cell, tech).unwrap();
        p.update(&Design::new(&lib, cell, tech, &report));
        p.ghost().len()
    };
    // Both rails and one of the outlines are on met1.
    assert_eq!(left(&mut p, &canvas), 3);
    canvas.shapes.extend(ghost.iter().cloned());
    assert_eq!(left(&mut p, &canvas), 0);
    // A stray piece still does.
    let stray = Rect::new(1000, 1500, 1200, 1700);
    canvas.shapes.push(("met1".into(), stray));
    assert_eq!(left(&mut p, &canvas), 1);
}

/// D08.8 asks for numbers that the learner measures.
#[test]
fn the_data_sheet_is_as_the_lesson_says() {
    use iclp_sim::spice::changes;
    let (lesson, tech) = lessons().into_iter().find(|l| l.0.id == "D08.8").unwrap();
    let step = |title: &str| lesson.steps.iter().position(|s| s.title == title).unwrap();
    let result = |title: &str| {
        let i = step(title);
        let StepKind::Spice { setup, .. } = &lesson.steps[i].kind else {
            panic!("{title}");
        };
        let (bench, deck) = iclp_academy::spice_deck(&lesson.layout_at(i), setup, &tech).unwrap();
        (iclp_academy::saved_curves(&deck).expect("saved"), bench)
    };
    let rise = |title: &str| {
        let (curves, bench) = result(title);
        let found = changes(&curves, &bench, &bench.outputs, tech.supply.unwrap());
        found.iter().find(|c| c.rises).unwrap().delay() * 1e12
    };
    // With A = 1, in pA.
    let leak = |title: &str| result(title).0.supply[1] * 1e12;
    let near = |title: &str, value: f64| match &lesson.steps[step(title)].kind {
        StepKind::Number {
            answer, tolerance, ..
        } => assert!((value - answer).abs() < tolerance / 2.0, "{title}: {value}"),
        other => panic!("{other:?}"),
    };
    let (small, big) = (rise("A small load"), rise("A bigger load"));
    near("Write it down", small);
    near("The second entry", big);
    near("Now predict", small + (big - small) * 7.0 / 17.0);
    near("The price", rise("What does it cost?"));
    let (usual, high) = (leak("Now do nothing"), leak("At rest again"));
    assert!((usual - 319.0).abs() < 1.0, "{usual}");
    near("How much better?", usual / high);
    assert!(usual > 2000.0 * result("Now do nothing").0.supply[0] * 1e12);
}

/// The player at the step of a lesson that asks for the rule `id`.
fn writing(lesson: &str, id: &str) -> Player {
    let l = bundled().into_iter().find(|l| l.id == lesson).unwrap();
    let asks = |s: &iclp_academy::Step| matches!(&s.kind, StepKind::WriteRule { task, .. } if task.given.rule.id == id);
    let step = l.steps.iter().position(asks).unwrap();
    Player::new(l, step)
}

#[test]
fn a_rule_is_right_about_every_hidden_layout_or_the_step_goes_on() {
    let tech = edu();
    let mut p = writing("B04.17", "gate.length");
    let task = p.task().unwrap().clone();
    assert_eq!(
        task.given.missing(),
        Some("Choose what the rule checks first.")
    );
    p.test_rule(&task.given, &tech);
    assert!(p.tested().unwrap().is_err() && !p.done());

    // Poly finds the short gates, but the wires as well.
    let mut mine = task.solution.clone();
    mine.rule.layer = "poly".into();
    p.test_rule(&mine, &tech);
    let met: Vec<bool> = p.goals().iter().map(|g| g.met).collect();
    assert_eq!(met, [false, true]);
    assert!(p.goals()[0].text.ends_with("1 of 3"), "{:?}", p.goals());
    assert!(!p.done());

    p.test_rule(&task.solution, &tech);
    assert!(p.done());
    // Changing it for the worse is noticed as well.
    p.test_rule(&mine, &tech);
    assert!(!p.done());
}

#[test]
fn a_rule_can_need_a_layer_a_reason_and_examples() {
    let tech = edu();
    let mut p = writing("B04.17", "contact.place");
    let mut mine = p.task().unwrap().solution.clone();
    let formula =
        |w: &mut iclp_academy::Written, f: &str| w.layer.as_mut().unwrap().formula = f.into();
    for (f, met) in [
        // No tap, no `not`, and the wrong way round.
        ("(poly or ndiff or pdiff) not gate", [false, true]),
        ("poly or ndiff or pdiff or tap", [true, false]),
        ("(poly or ndiff or pdiff or tap) not gate", [true, true]),
    ] {
        formula(&mut mine, f);
        p.test_rule(&mine, &tech);
        let found: Vec<bool> = p.goals().iter().map(|g| g.met).collect();
        assert_eq!(found, met, "{f}");
    }
    for bad in ["", "poly and", "poly and oxide"] {
        formula(&mut mine, bad);
        p.test_rule(&mine, &tech);
        assert!(p.tested().unwrap().is_err(), "{bad}");
    }

    let mut p = writing("B04.16", "metal2.wide");
    let good = p.task().unwrap().solution.clone();
    let mut mine = good.clone();
    mine.rule.why = "Because.".into();
    p.test_rule(&mine, &tech);
    assert!(!p.done());
    let mut mine = good.clone();
    mine.rule.examples.pop();
    p.test_rule(&mine, &tech);
    assert!(!p.done());
    // An example that doesn't show what it says.
    let mut mine = good.clone();
    mine.rule.examples[1].keeps = true;
    p.test_rule(&mine, &tech);
    assert!(!p.done());
    p.test_rule(&good, &tech);
    assert!(p.done());
}

#[test]
fn a_rule_that_cannot_be_written_is_caught() {
    let step = |solution: &str, fine: &str| {
        format!(
            r#"
            [lesson]
            id = "T"
            title = "T"
            module = "T"
            minutes = 1
            technology = "iclp-edu"
            [[step]]
            kind = "write_rule"
            title = "T"
            text = "T"
            hint = "T"
            rule = "t.t"
            solution = {solution}
            fine = [{fine}]
            wrong = [{{ about = "narrow", shapes = [["metal1", 0, 0, 9, 2]] }}]
            "#
        )
    };
    let wide = r#"{ kind = "width", layer = "metal1", amount = "3 lambda" }"#;
    let good = r#"{ about = "wide", shapes = [["metal1", 0, 0, 9, 3]] }"#;
    let read = |s: String| Lesson::from_toml(&s, &edu());
    assert!(rehearse(&read(step(wide, good)).unwrap(), &edu()).is_empty());
    let narrow = r#"{ about = "too narrow", shapes = [["metal1", 0, 0, 9, 1]] }"#;
    let problems = rehearse(&read(step(wide, narrow)).unwrap(), &edu());
    assert!(
        problems.iter().any(|p| p.contains("too narrow")),
        "{problems:?}"
    );
    let bad = wide.replace("metal1", "metal9");
    for (s, why) in [
        (step(&bad, good), "metal9"),
        (step(wide, ""), "fine"),
        (step(wide, &good.replace("metal1", "oxide")), "oxide"),
    ] {
        let e = read(s).unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn the_rule_lessons_say_what_the_simulations_show() {
    use iclp_academy::sim::{Sim, SimKind};
    let value = |kind, set: &[(&str, f64)], name: &str| {
        let mut sim = Sim::new(kind);
        for (n, v) in set {
            sim.set_named(n, *v).unwrap();
        }
        sim.value(name).unwrap()
    };
    // 215 nm is the smallest λ that keeps all of SKY130's rules.
    assert_eq!(value(SimKind::Lambda, &[("lambda", 215.0)], "kept"), 7.0);
    assert_eq!(value(SimKind::Lambda, &[("lambda", 210.0)], "kept"), 6.0);
    assert!(value(SimKind::Lambda, &[("lambda", 215.0)], "room") > 4.0);
    let at = |rule, volts, name| {
        let set = [("rule", rule), ("volts", volts)];
        value(SimKind::Factories, &set, name)
    };
    // Only the well is about the same. Only gates and wells depend on the voltage.
    let close = |r: &f64| at(*r, 0.0, "times") < 1.05;
    let all = || (0..7).map(f64::from);
    assert_eq!(all().filter(close).collect::<Vec<_>>(), [5.0]);
    let grows = |r: &f64| at(*r, 1.0, "gf180mcu") > at(*r, 0.0, "gf180mcu");
    assert_eq!(all().filter(grows).collect::<Vec<_>>(), [0.0, 6.0]);
    assert!(all().skip(1).all(|r| at(r, 1.0, "times") < 4.0));
    assert!(at(0.0, 1.0, "times") > 4.5);
    // Ten wafers: nothing at 4λ, but one short at 5λ.
    let of = |wafers, gap, name| value(SimKind::Combs, &[("wafers", wafers), ("gap", gap)], name);
    assert!(of(0.0, 3.0, "shorts") > 0.0);
    assert_eq!(of(0.0, 4.0, "shorts"), 0.0);
    assert_eq!(of(0.0, 5.0, "shorts"), 1.0);
    // A thousand: 97 in 100 work at 4λ, half as many shorts at 5λ, and 75
    // fewer places.
    assert_eq!(of(2.0, 4.0, "shorts"), 30.0);
    assert_eq!(of(2.0, 4.0, "yield").round(), 97.0);
    assert!((45.0..60.0).contains(&of(2.0, 3.0, "yield")));
    assert!((98.0..99.0).contains(&of(2.0, 5.0, "yield")));
    assert_eq!(of(2.0, 5.0, "shorts"), 16.0);
}

/// E12.2 asks how far reading lifts the 0 in a memory cell.
#[test]
fn the_memory_is_as_the_lessons_say() {
    use iclp_sim::spice::readings;
    use iclp_sim::{Pins, Ram, Simulator};
    let (l, tech) = lessons().find(|l| l.0.id == "E12.2").unwrap();
    let tech = &tech;
    let mut steps = l.steps.iter();
    let at = steps.position(|s| matches!(s.kind, StepKind::Spice { .. }));
    let at = at.unwrap();
    let StepKind::Spice { setup, .. } = &l.steps[at].kind else {
        unreachable!()
    };
    let canvas = l.layout_at(at);
    let (bench, deck) = iclp_academy::spice_deck(&canvas, setup, tech).unwrap();
    let curves = iclp_academy::saved_curves(&deck).unwrap();
    let (lib, cell) = canvas.to_library(tech);
    let circuit = iclp_extract::circuit(&lib, cell, tech);
    let sim = Simulator::new(&circuit, tech);
    let Some(Ram::Cell { inside, .. }) = Ram::new(&Pins::new(&circuit, &sim), &sim) else {
        panic!("not a memory cell");
    };
    assert_eq!(inside.map(|n| circuit.nets.name(n)), ["Q", "QB"]);
    let found = readings(&curves, &bench, inside, tech.supply.unwrap());
    let [zero, one] = &found[..] else {
        panic!("{found:?}")
    };
    assert_eq!((zero.lifted.0, one.lifted.0), (inside[0], inside[1]));
    let StepKind::Number { answer, .. } = l.steps[at + 1].kind else {
        panic!("the question comes next");
    };
    for r in [zero, one] {
        assert!((r.lifted.2 - answer).abs() < 0.02, "{r:?}");
        assert!(r.line.1.is_some(), "{r:?}");
    }
}

/// A lesson about programs with these steps.
fn code_lesson(steps: &str) -> Result<Lesson, LessonError> {
    let head = "[lesson]\nid = \"T\"\ntitle = \"T\"\nmodule = \"T\"\nminutes = 1\n\
                technology = \"iclp-edu\"\n";
    Lesson::from_toml(&format!("{head}{steps}"), &edu())
}

/// Runs a program in the current step, and returns what is still wrong.
fn run_program(player: &mut Player, text: &str) -> Vec<String> {
    let program = iclp_riscv::assemble(text).unwrap();
    let mut cpu = iclp_riscv::Machine::new(&program);
    assert!(cpu.run(10_000));
    player.ran(&program, &cpu);
    let open = player.goals().iter().filter(|g| !g.met);
    open.map(|g| g.trouble.clone().unwrap_or_default())
        .collect()
}

#[test]
fn a_function_is_called_to_see_if_it_works() {
    let lesson = code_lesson(
        r#"
        [[step]]
        kind = "program"
        title = "Twice"
        text = "Write it"
        program = "nop"
        solution = "twice: add a0, a0, a0\nret"
        hint = "Add"
        try = [{ call = "twice", with = [21], gives = 42 }]
        [[step]]
        kind = "program"
        title = "Swap"
        text = "Write it"
        solution = """
        swap: lw t0, 0(a0)
        lw t1, 4(a0)
        sw t1, 0(a0)
        sw t0, 4(a0)
        ret"""
        hint = "Load both"
        try = [{ call = "swap", list = [3, -4], leaves = [-4, 3] }]
        "#,
    )
    .unwrap();
    assert_eq!(rehearse(&lesson, &edu()), Vec::<String>::new());
    let mut p = Player::new(lesson, 0);
    assert_eq!(p.goals()[0].text, "twice gives 42 for 21");
    for (text, why) in [
        ("nop", "There is no label twice."),
        ("nop\ntwice: ret", "It gave 21."),
        ("ret\ntwice: li a7, 10\necall", "It didn't return"),
        ("ret\ntwice: j twice", "didn't come to an end"),
        ("ret\ntwice: nop\nj twice", "didn't come to an end"),
        ("ret\ntwice: lw a0, 1(zero)\nret", "0x1"),
        (
            "ret\ntwice: addi sp, sp, -4\nadd a0, a0, a0\nret",
            "sp isn't back",
        ),
        (
            "ret\ntwice: mv s1, a0\nadd a0, s1, s1\nret",
            "It changed s1",
        ),
    ] {
        let open = run_program(&mut p, text);
        assert!(open.len() == 1 && open[0].contains(why), "{text}: {open:?}");
        assert!(!p.done());
    }
    let good = "li a0, 1\ntwice: slli a0, a0, 1\nret";
    assert!(run_program(&mut p, good).is_empty() && p.done());
    // Playing on doesn't take it back.
    run_program(&mut p, "nop");
    assert!(p.done());
    p.next_step();
    assert_eq!(
        p.goals()[0].text,
        "swap makes \u{2212}4, 3 for the list 3, \u{2212}4"
    );
    let open = run_program(&mut p, "swap: ret");
    assert_eq!(open, ["It left 3, \u{2212}4."]);
}

#[test]
fn a_program_is_marked_by_what_it_leaves_and_prints() {
    let lesson = code_lesson(
        r#"
        [[step]]
        kind = "program"
        title = "T"
        text = "T"
        program = ""
        solution = """
        .data
        a: .word 1, 2
        .text
        la t0, a
        sw zero, 4(t0)"""
        leaves = { a = [1, 0] }
        hint = "T"
        [[step]]
        kind = "program"
        title = "T"
        text = "T"
        program = "li a0, 3"
        gives = { a0 = -5 }
        prints = "-5"
        uses = ["sub"]
        solution = """
        li t0, 5
        sub a0, zero, t0
        li a7, 1
        ecall"""
        hint = "T"
        "#,
    )
    .unwrap();
    assert_eq!(rehearse(&lesson, &edu()), Vec::<String>::new());
    let mut p = Player::new(lesson.clone(), 0);
    assert_eq!(p.goals()[0].text, "At the end, a in memory is 1, 0");
    assert_eq!(run_program(&mut p, "nop"), ["There is no label a."]);
    let same = ".data\na: .word 1, 2\n.text\nnop";
    assert_eq!(run_program(&mut p, same), ["It was 1, 2."]);
    let mut p = Player::new(lesson, 1);
    let open = run_program(&mut p, "li a0, 3");
    assert_eq!(
        open,
        [
            "It was 3.",
            "It printed nothing.",
            "It isn't in your program."
        ]
    );
    // One that went wrong has no result.
    assert_eq!(
        run_program(&mut p, "li a0, -5\nlw a1, 2(zero)"),
        ["", "", ""]
    );
}

#[test]
fn what_is_on_show_stays_until_something_else_comes() {
    let lesson = code_lesson(
        r#"
        [[step]]
        kind = "read"
        title = "T"
        text = "T"
        [[step]]
        kind = "program"
        title = "T"
        text = "T"
        program = "nop"
        solution = "li a0, 1"
        gives = { a0 = 1 }
        hint = "T"
        [[step]]
        kind = "read"
        title = "T"
        text = "T"
        [[step]]
        kind = "encode"
        title = "T"
        text = "T"
        shows = "0x13"
        target = "li a0, -2"
        reply = "T"
        hint = "T"
        [[step]]
        kind = "read"
        title = "T"
        text = "T"
        [[step]]
        kind = "decode"
        title = "T"
        text = "T"
        shows = "add a0, a1, a2"
        reply = "T"
        hint = "T"
        "#,
    )
    .unwrap();
    assert_eq!(rehearse(&lesson, &edu()), Vec::<String>::new());
    let at = |step| Player::new(lesson.clone(), step).screen().cloned();
    let program = |t: &str| Some(Screen::Program(t.into()));
    let bits = |w| Some(Screen::Bits(w));
    assert_eq!(at(0), None);
    assert_eq!((at(1), at(2)), (program("nop"), program("li a0, 1")));
    assert_eq!((at(3), at(4)), (bits(0x13), bits(0xffe0_0513)));

    let mut p = Player::new(lesson.clone(), 3);
    p.set_bits(0xffe0_0013);
    let met: Vec<bool> = p.goals().iter().map(|g| g.met).collect();
    assert_eq!(
        (met, p.done()),
        (vec![true, true, false, true, true], false)
    );
    p.set_bits(0xffe0_0513);
    assert!(p.done() && p.goals().last().unwrap().text.ends_with("\u{2212}2"));
    // Bits to play with can be changed, and those to read can't.
    p.next_step();
    p.set_bits(1);
    assert_eq!(p.screen(), Some(&Screen::Bits(1)));
    p.next_step();
    p.set_bits(1);
    assert_eq!(p.screen(), Some(&Screen::Bits(0x00c5_8533)));
    assert!(p.enter_instruction("add a0, a1").is_err());
    assert_eq!(p.enter_instruction("add a0, a2, a1"), Ok(false));
    assert!(p.wrong());
    assert_eq!(p.enter_instruction("add x10, x11, x12"), Ok(true));
    // Back at the program, it is there again.
    let mut p = Player::new(lesson, 3);
    p.previous_step();
    assert_eq!(p.screen().cloned(), program("li a0, 1"));
}

#[test]
fn mistakes_in_program_steps_are_reported() {
    let bad = |steps: &str| code_lesson(steps).unwrap_err().to_string();
    let step = "[[step]]\ntitle = \"T\"\ntext = \"T\"\nhint = \"T\"\n";
    let text = bad(&format!(
        "{step}kind = \"program\"\ngives = {{ b7 = 1 }}\nuses = [\"mul\"]\n\
         {step}kind = \"decode\"\nshows = \"add a0\"\nreply = \"T\"\n"
    ));
    for part in ["`solution`", "\"b7\"", "\"mul\"", "step 2: \"add a0\""] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

/// Schematics with buses, copies and cells in cells come back from Verilog as
/// they were.
#[test]
fn schematics_of_lessons_can_be_written_as_verilog() {
    let (mut written, mut most) = (0, 0);
    for (lesson, tech) in lessons() {
        let mut before = None;
        for step in 0..lesson.steps.len() {
            // With what the learner should draw, if there is something.
            let player = Player::new(lesson.clone(), step);
            let layout = match player.solution() {
                Some(l) => l.clone(),
                None => lesson.layout_at(step),
            };
            let (lib, top) = layout.to_library(&tech);
            let cell = lib.cell(top).unwrap();
            let now = cell.schematic().cloned();
            if now.is_none() || now == before {
                continue;
            }
            before = now;
            // Some are only begun.
            let Ok(drawn) = iclp_schematic::circuit(&lib, top, &tech) else {
                continue;
            };
            let text = iclp_verilog::write(&lib, top, &tech).unwrap();
            let id = format!("{}-{}", lesson.id, step + 1);
            // To try them with other tools.
            if let Some(folder) = std::env::var_os("ICLP_WRITE_VERILOG") {
                let path = std::path::Path::new(&folder).join(format!("{id}.v"));
                std::fs::write(path, &text).unwrap();
            }
            let read = iclp_verilog::netlist(&text, Some(cell.name()), &tech, &|_| None).unwrap();
            assert_eq!(read.parts.len(), drawn.netlist.parts.len(), "{id}");
            assert!(read.is_same(&drawn.netlist, &tech), "{id}: {text}");
            written += 1;
            most = most.max(read.parts.len());
        }
    }
    assert!(
        written > 20 && most > 5_000,
        "{written}, {most} transistors"
    );
}

/// The gate-level simulator gives the same on every wire as the one that looks
/// at every transistor.
#[test]
fn whole_gates_do_the_same_as_their_transistors() {
    let sky = iclp_tech::bundled("sky130").unwrap();
    for (cell, cycles) in [("pc32", 8), ("alu32", 12), ("regfile32", 3)] {
        let (lib, top) = cell_of(cell, &sky);
        let circuit = iclp_extract::circuit(&lib, top, &sky);
        let mut slow = iclp_sim::Simulator::new(&circuit, &sky);
        let pins = iclp_sim::Pins::new(&circuit, &slow);
        let clock = pins.clock();
        let of = |clocks: bool| {
            let all = pins.inputs.iter().enumerate();
            let some = all.filter(move |(i, _)| (Some(*i) == clock) == clocks);
            some.flat_map(|(_, p)| p.nets.clone())
                .collect::<Vec<usize>>()
        };
        let (clock, others) = (of(true), of(false));
        let mut quick = iclp_sim::Network::from_circuit(&circuit, &sky, true)
            .unwrap()
            .finish();
        for net in clock.iter().chain(&others) {
            slow.set(*net, Some(false));
            quick.set(*net, Some(false));
        }
        slow.settle();
        // What is in the registers at first.
        quick.wake(|net| slow.level(net).bit());
        assert!(quick.settle());
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state >> 30 & 1 == 1
        };
        let mut seen = 0;
        for step in 0..3 * cycles {
            let mut changes: Vec<(usize, bool)> = Vec::new();
            match step % 3 {
                0 => changes.extend(others.iter().map(|n| (*n, random()))),
                n => changes.extend(clock.iter().map(|c| (*c, n == 1))),
            }
            for (net, level) in changes {
                slow.set(net, Some(level));
                quick.set(net, Some(level));
            }
            slow.settle();
            assert!(quick.settle());
            for net in 0..circuit.nets.len() {
                let Some(level) = quick.level(net) else {
                    continue;
                };
                let name = circuit.nets.name(net);
                assert_eq!(level, slow.level(net), "{cell}, step {step}: {name}");
                seen += 1;
            }
        }
        assert!(seen > 1000, "{cell}: {seen}");
    }
}
