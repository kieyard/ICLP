// SPDX-License-Identifier: GPL-2.0-or-later
//! The design check panel: lists the rules that are broken and explains the
//! chosen problem.

use crate::checker::{Checker, Key, LIVE_LIMIT};
use eframe::egui::{self, Color32, RichText};
use iclp_drc::{Report, describe};
use iclp_tech::{Severity, Technology};

/// The most problems listed and marked at once. Fixing a few usually clears
/// many, and thousands of rows help nobody.
pub const MOST_SHOWN: usize = 500;

/// What the user did in the panel this frame.
#[derive(Debug, Default, PartialEq)]
pub struct Actions {
    /// Check the design now.
    pub check: bool,
    /// Explain this problem and bring it into view.
    pub select: Option<usize>,
    /// Show what could go wrong because of the chosen problem.
    pub show_what_happens: bool,
}

/// Explains the chosen problem: the rule, why it matters and the fix. Returns
/// true if the user wants to see what could happen.
fn explanation(ui: &mut egui::Ui, v: &iclp_drc::Violation, tech: &Technology) -> bool {
    let rule = &tech.rules[v.rule];
    // Above the text, which can be long enough to need scrolling.
    ui.add_space(4.0);
    let show = iclp_drc::has_picture(v.rule, tech) && ui.button("Show me what happens").clicked();
    for (title, text) in [
        ("The rule", &rule.summary),
        ("Why it matters", &rule.why),
        ("How to fix it", &rule.fix),
    ] {
        if !text.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(title).weak());
            ui.label(text.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }
    if !rule.references.is_empty() {
        ui.add_space(8.0);
        let names = format!("Source: {}", rule.references.join(", "));
        ui.label(RichText::new(names).weak());
    }
    show
}

/// The short version shown below a lesson: just the problems, with the
/// chosen one explained in place.
pub fn show_in_lesson(ui: &mut egui::Ui, checker: &Checker, tech: &Technology) -> Actions {
    let mut actions = Actions::default();
    let Some(report) = checker.report() else {
        return actions;
    };
    ui.strong("Design check");
    summary(ui, report, tech);

    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            for (i, v) in report.violations.iter().take(MOST_SHOWN).enumerate() {
                let chosen = checker.selected() == Some(i);
                if row(ui, chosen, sentence(&describe(v, tech))) {
                    actions.select = Some(i);
                }
                if chosen {
                    actions.show_what_happens = ui
                        .indent("explanation", |ui| explanation(ui, v, tech))
                        .inner;
                }
            }
        });
    actions
}

fn row(ui: &mut egui::Ui, chosen: bool, text: String) -> bool {
    let button = egui::Button::selectable(chosen, text)
        .wrap()
        .min_size(egui::vec2(ui.available_width(), 0.0));
    ui.add(button).clicked()
}

/// Shows the panel. `now` is the design's current state, and `too_big` says
/// it has too many shapes to check while drawing.
pub fn show(
    ui: &mut egui::Ui,
    checker: &mut Checker,
    tech: &Technology,
    now: Key,
    too_big: bool,
    empty: bool,
) -> Actions {
    let mut actions = Actions::default();
    ui.heading("Design check");
    ui.horizontal(|ui| {
        ui.checkbox(&mut checker.live, "Check as I draw")
            .on_hover_text("Look for broken design rules after every change.");
        let auto = checker.live && !too_big;
        if ui
            .add_enabled(!auto && !checker.busy(), egui::Button::new("Check now"))
            .on_hover_text("F5")
            .clicked()
        {
            actions.check = true;
        }
    });
    if checker.live && too_big {
        ui.label(
            RichText::new(format!(
                "This design has more than {LIVE_LIMIT} shapes, so it is only checked when \
                 you press Check now."
            ))
            .small()
            .weak(),
        );
    }
    ui.separator();

    let report = match checker.result() {
        _ if empty => {
            ui.label("Nothing to check yet. Draw something!");
            return actions;
        }
        None if checker.busy() => {
            ui.label("Checking…");
            return actions;
        }
        None => {
            ui.label("Not checked yet.");
            return actions;
        }
        Some(Err(message)) => {
            ui.colored_label(ui.visuals().error_fg_color, "The check could not run");
            ui.label(message);
            return actions;
        }
        Some(Ok(report)) => report,
    };

    summary(ui, report, tech);
    if checker.busy() {
        ui.label(RichText::new("Checking your latest change…").small().weak());
    } else if !checker.is_current(now) {
        ui.label(
            RichText::new("The design has changed since this check.")
                .small()
                .weak(),
        );
    }
    if report.violations.is_empty() {
        return actions;
    }

    if let Some(v) = checker.selected_violation() {
        egui::Panel::bottom("explanation")
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.add_space(6.0);
                        ui.strong(sentence(&describe(v, tech)));
                        actions.show_what_happens = explanation(ui, v, tech);
                    });
            });
    }
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            if checker.selected().is_none() {
                ui.label(
                    RichText::new("Click a problem to see where it is and how to fix it.")
                        .small()
                        .weak(),
                );
            }
            let mut last = None;
            for (i, v) in report.violations.iter().take(MOST_SHOWN).enumerate() {
                let rule = &tech.rules[v.rule];
                if last != Some(v.rule) {
                    last = Some(v.rule);
                    ui.add_space(6.0);
                    ui.label(RichText::new(&rule.id).monospace().weak());
                }
                if row(
                    ui,
                    checker.selected() == Some(i),
                    sentence(&describe(v, tech)),
                ) {
                    actions.select = Some(i);
                }
            }
            if report.violations.len() > MOST_SHOWN {
                ui.add_space(6.0);
                ui.label(format!(
                    "…and {} more. Fix some of these first.",
                    report.violations.len() - MOST_SHOWN
                ));
            }
        });
    actions
}

fn summary(ui: &mut egui::Ui, report: &Report, tech: &Technology) {
    let must_fix = report
        .violations
        .iter()
        .filter(|v| tech.rules[v.rule].severity == Severity::Error)
        .count();
    let other = report.violations.len() - must_fix;
    if must_fix > 0 {
        let s = if must_fix == 1 { "" } else { "s" };
        ui.colored_label(
            ui.visuals().error_fg_color,
            format!("{must_fix} problem{s} to fix"),
        );
    } else if report.unchecked.is_empty() {
        let green = if ui.visuals().dark_mode {
            Color32::from_rgb(110, 200, 120)
        } else {
            Color32::from_rgb(20, 120, 50)
        };
        ui.colored_label(green, "No rules broken");
    } else {
        ui.label("No problems in the layers that could be checked");
    }
    if other > 0 {
        ui.label(format!("{other} smaller suggestions"));
    }
    if !report.unchecked.is_empty() {
        let names: Vec<&str> = report
            .unchecked
            .iter()
            .map(|l| tech.layer_name(*l))
            .collect();
        ui.label(format!(
            "Not checked, because they contain diagonal edges: {}",
            names.join(", ")
        ));
    }
}

/// Starts a description with a capital, unless it starts with a layer name.
fn sentence(text: &str) -> String {
    match text.strip_prefix("two ").map(|t| ("Two ", t)) {
        Some((a, b)) => format!("{a}{b}"),
        None => match text.strip_prefix("gap ") {
            Some(rest) => format!("Gap {rest}"),
            None => text.to_string(),
        },
    }
}
