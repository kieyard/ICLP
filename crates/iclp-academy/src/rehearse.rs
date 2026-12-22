// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Design, Layout, Lesson, Player, StepKind, Update};
use iclp_db::{CellId, Document, Library, Shape};
use iclp_drc::Report;
use iclp_tech::Technology;

fn build(layout: &Layout, tech: &Technology) -> (Library, CellId, Report) {
    let mut doc = Document::new(Library::new("lesson", tech.dbu_per_micron));
    let mut ed = doc.edit("lesson");
    let cell = ed.create_cell("lesson").expect("the library is empty");
    for (layer, rect) in layout {
        let layer = ed.layer(layer);
        ed.add_shape(cell, layer, Shape::Rect(*rect))
            .expect("lesson shapes are never empty");
    }
    ed.commit();
    let lib = doc.into_library();
    let report = iclp_drc::check(&lib, cell, tech).expect("the units match");
    (lib, cell, report)
}

/// Plays a lesson from start to finish with its own model answers. Returns
/// everything that would confuse or block a learner.
pub fn rehearse(lesson: &Lesson, tech: &Technology) -> Vec<String> {
    let mut problems = Vec::new();
    let mut player = Player::new(lesson.clone(), 0);
    let mut canvas = lesson.layout_at(0);
    loop {
        let at = format!("{} step {}", lesson.id, player.step() + 1);
        let mut problem = |text: String| problems.push(format!("{at}: {text}"));
        let show = |player: &mut Player, layout: &Layout| {
            let (lib, cell, report) = build(layout, tech);
            let broken: Vec<String> = report
                .violations
                .iter()
                .map(|v| tech.rules[v.rule].id.clone())
                .collect();
            let update = player.update(&Design {
                lib: &lib,
                cell,
                tech,
                report: &report,
            });
            (update, broken)
        };
        match &lesson.steps[player.step()].kind {
            StepKind::Read => {}
            StepKind::Quiz { choices } => {
                for (i, c) in choices.iter().enumerate() {
                    if player.choose(i) != c.right || player.done() != c.right {
                        problem(format!("answer {} is marked wrongly", i + 1));
                    }
                }
                if let Some(i) = choices.iter().position(|c| c.right) {
                    player.choose(i);
                }
            }
            StepKind::Experiment { .. } => {
                if player.done() {
                    problem("is already complete before anything is changed".into());
                }
                player.solve_sim();
                for g in player.goals().iter().filter(|g| !g.met) {
                    problem(format!("the solution doesn't reach {:?}", g.text));
                }
            }
            StepKind::Number { answer, base, .. } => {
                let write = |v: f64| match base {
                    2 => format!("{:b}", v as u32),
                    16 => format!("{:x}", v as u32),
                    _ => v.to_string(),
                };
                if player.enter_number(&write(answer * 2.0 + 1.0)) != Some(false) {
                    problem("accepts a wrong answer".into());
                }
                if player.enter_number(&write(*answer)) != Some(true) {
                    problem("doesn't accept its own answer".into());
                }
            }
            StepKind::Draw { solution, .. } => {
                show(&mut player, &canvas);
                if player.done() {
                    problem("is already complete before anything is drawn".into());
                }
                show(&mut player, solution);
                for g in player.goals().iter().filter(|g| !g.met) {
                    problem(format!("the solution doesn't meet the goal {:?}", g.text));
                }
                canvas.clone_from(solution);
            }
            StepKind::Mistake {
                rule,
                broken,
                fixed,
                ..
            } => {
                let id = &tech.rules[*rule].id;
                show(&mut player, &canvas);
                if player.mistake_made() {
                    problem(format!("{id} is already broken when the step begins"));
                }
                let (update, others) = show(&mut player, broken);
                if !matches!(update, Update::MistakeMade(_)) && !player.mistake_made() {
                    problem(format!("the mistake doesn't break {id}"));
                }
                let others: Vec<&String> = others.iter().filter(|o| *o != id).collect();
                if !others.is_empty() {
                    problem(format!("the mistake also breaks {others:?}"));
                }
                let (_, left) = show(&mut player, fixed);
                if !player.done() {
                    problem(format!("the fix still breaks {left:?}"));
                }
                canvas.clone_from(fixed);
            }
        }
        if !player.done() {
            return problems;
        }
        if player.is_last() {
            return problems;
        }
        if let Some(start) = player.next_step() {
            canvas = start;
        }
        if canvas != lesson.layout_at(player.step()) {
            problems.push(format!(
                "{at}: picking the lesson up here shows the wrong design"
            ));
        }
    }
}
