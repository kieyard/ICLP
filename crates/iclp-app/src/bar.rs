// SPDX-License-Identifier: GPL-2.0-or-later
//! The small bar in the corner of the canvas: how to use the polygon and wire
//! tools, and which placed cell is open.

use crate::boxes;
use eframe::egui::{self, DragValue, RichText};
use iclp_db::{Array, CellId, InstanceId};
use iclp_edit::{EditSession, Tool};
use iclp_tech::{RuleCheck, Technology};
use std::collections::BTreeMap;

/// What was clicked in the bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Open the selected cell.
    Enter(InstanceId),
    /// Show or hide what is inside a cell.
    Switch(CellId),
    /// Go back out through this many cells.
    Leave(usize),
    /// Something couldn't be done.
    Failed(String),
}

/// The widths wires are drawn with.
#[derive(Default)]
pub struct Widths {
    /// Chosen by the user, by layer.
    chosen: BTreeMap<String, i64>,
    /// A number of an array is being dragged, and has been changed already.
    dragging: bool,
}

impl Widths {
    /// The width for a layer: the last one chosen, or the narrowest allowed.
    pub fn get(&self, layer: &str, tech: &Technology) -> i64 {
        let chosen = self.chosen.get(layer).copied();
        chosen.unwrap_or_else(|| narrowest(layer, tech))
    }
}

fn narrowest(layer: &str, tech: &Technology) -> i64 {
    let index = tech.layer(layer);
    let least = tech.rules.iter().filter_map(|r| match &r.check {
        RuleCheck::Width { layer, min, .. } if Some(*layer) == index => Some(*min),
        RuleCheck::ExactSize { layer, size } if Some(*layer) == index => Some(*size),
        _ => None,
    });
    least.max().unwrap_or(2 * tech.unit())
}

/// Shows the bar at the bottom left of `canvas`, if there is anything to say.
pub fn show(
    ctx: &egui::Context,
    canvas: egui::Rect,
    session: &mut EditSession,
    tech: &Technology,
    widths: &mut Widths,
    boxes: &boxes::Choice,
) -> Option<Action> {
    let cells = session.open_cells();
    let tool = session.tool();
    let placing = tool == Tool::Place;
    let selected = session
        .selected_instance()
        .filter(|_| tool == Tool::Select || placing);
    let selected = selected.map(|(id, i)| (id, i.cell));
    let tracing = matches!(tool, Tool::Wire | Tool::Polygon);
    if cells.len() < 2 && selected.is_none() && !tracing {
        return None;
    }
    let mut action = None;
    egui::Area::new(egui::Id::unique("canvas bar"))
        .fixed_pos(canvas.left_bottom() + egui::vec2(8.0, -8.0))
        .pivot(egui::Align2::LEFT_BOTTOM)
        .constrain_to(canvas)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width((canvas.width() - 40.0).max(100.0));
                if tracing {
                    trace_row(ui, session, tech, widths);
                }
                if let Some((id, cell)) = selected {
                    let lib = session.library();
                    let shown = lib.cell(cell);
                    let drawn = shown.is_some_and(|c| c.generated().is_none());
                    if drawn {
                        ui.horizontal(|ui| {
                            ui.label("Placed cell");
                            ui.strong(shown.map_or("", |c| c.name()));
                            let tip = "E: open this cell and change it where it is";
                            if ui.button("Edit").on_hover_text(tip).clicked() {
                                action = Some(Action::Enter(id));
                            }
                            let (text, tip) = if boxes.is_box(lib, cell) {
                                ("Show inside", "Show everything that is in this cell")
                            } else {
                                (
                                    "Black box",
                                    "Show only the pins of this cell. K does it to all placed cells",
                                )
                            };
                            if ui.button(text).on_hover_text(tip).clicked() {
                                action = Some(Action::Switch(cell));
                            }
                        });
                    }
                    action = array_row(ui, session, id, tech, widths).or(action.take());
                }
                if cells.len() > 1 {
                    action = action.take().or(path_row(ui, session, &cells));
                }
            });
        });
    action
}

/// How many copies of the selected cell there are, and how far apart.
fn array_row(
    ui: &mut egui::Ui,
    session: &mut EditSession,
    id: InstanceId,
    tech: &Technology,
    widths: &mut Widths,
) -> Option<Action> {
    let now = session.selected_instance()?.1.array;
    let unit = f64::from(tech.dbu_per_micron);
    let step = session.grid().pitch().max(1);
    let mut a = now.unwrap_or_else(|| Array {
        columns: 1,
        rows: 1,
        pitch: session.snug_pitch(id, tech.outline.map(|l| tech.layer_name(l))),
    });
    let before = a;
    let mut dragged = false;
    let mut split = false;
    ui.horizontal(|ui| {
        let mut number = |ui: &mut egui::Ui, name: &str, tip: &str, value: &mut u32| {
            ui.label(name);
            let field = DragValue::new(value).speed(0.05).range(1..=1000);
            let field = ui.add(field.update_while_editing(false)).on_hover_text(tip);
            dragged |= field.dragged();
        };
        number(ui, "Columns", "Copies side by side", &mut a.columns);
        number(ui, "Rows", "Copies above each other", &mut a.rows);
        let mut apart = |ui: &mut egui::Ui, name: &str, tip: &str, value: &mut i64| {
            let mut microns = *value as f64 / unit;
            let field = DragValue::new(&mut microns)
                .speed(step as f64 / unit / 4.0)
                .max_decimals(3)
                .prefix(name)
                .suffix(" µm");
            let field = ui.add(field.update_while_editing(false)).on_hover_text(tip);
            dragged |= field.dragged();
            if field.changed() {
                *value = (microns * unit / step as f64).round() as i64 * step;
            }
        };
        if a.columns > 1 {
            let tip = "From one column to the next";
            apart(ui, "across ", tip, &mut a.pitch.x);
        }
        if a.rows > 1 {
            let tip = "From one row to the next";
            apart(ui, "up ", tip, &mut a.pitch.y);
        }
        if now.is_some() {
            let tip = "Turn the array into cells placed one by one";
            split = ui.button("Split").on_hover_text(tip).clicked();
        }
    });
    let mut failed = None;
    if a != before {
        // A whole drag is one step to undo.
        let array = Array::new(a.columns, a.rows, a.pitch);
        let result = session.set_array(id, array, widths.dragging);
        widths.dragging = dragged;
        failed = result.err();
    } else if !dragged {
        widths.dragging = false;
    }
    if split {
        failed = session.split_array(id).err();
    }
    failed.map(|e| Action::Failed(e.to_string()))
}

fn trace_row(ui: &mut egui::Ui, session: &EditSession, tech: &Technology, widths: &mut Widths) {
    ui.horizontal(|ui| {
        let small = |text: &str| RichText::new(text).small();
        if session.tool() == Tool::Polygon {
            ui.label(small(
                "Click each corner, then the first again. Backspace: undo a corner. Esc: give up",
            ));
            return;
        }
        let layer = session.library().layer_name(session.active_layer());
        let layer = layer.unwrap_or("").to_owned();
        let dbu = f64::from(tech.dbu_per_micron);
        let mut width = widths.get(&layer, tech) as f64 / dbu;
        ui.label("Width");
        let step = tech.unit() as f64 / dbu;
        let field = DragValue::new(&mut width)
            .range(2.0 / dbu..=1000.0)
            .speed(step / 10.0)
            .max_decimals(3)
            .suffix(" µm");
        if ui.add(field).changed() {
            let width = (width * dbu / 2.0).round() as i64 * 2;
            widths.chosen.insert(layer, width);
        }
        ui.label(small(
            "Click each turn, and twice at the end. Backspace: undo a corner. Esc: give up",
        ));
    });
}

/// The cells that are open, from the outermost one.
fn path_row(ui: &mut egui::Ui, session: &EditSession, cells: &[iclp_db::CellId]) -> Option<Action> {
    let mut action = None;
    let name = |id| session.library().cell(id).map_or("?", |c| c.name());
    ui.horizontal(|ui| {
        ui.label("Editing");
        let deepest = cells.len() - 1;
        for (i, id) in cells.iter().enumerate() {
            if i == deepest {
                ui.strong(name(*id));
            } else {
                if ui.link(name(*id)).clicked() {
                    action = Some(Action::Leave(deepest - i));
                }
                ui.label("›");
            }
        }
        if ui.button("Done").on_hover_text("Shift+E").clicked() {
            action = Some(Action::Leave(1));
        }
    });
    let n = session.times_placed();
    if n > 1 {
        let note = format!("It is placed {n} times, and they all change together.");
        ui.label(RichText::new(note).small());
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wires_start_as_narrow_as_the_rules_allow() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let mut widths = Widths::default();
        assert_eq!(widths.get("poly", &tech), 200);
        assert_eq!(widths.get("metal1", &tech), 300);
        assert_eq!(widths.get("contact", &tech), 200);
        assert_eq!(widths.get("unheard of", &tech), 200);
        widths.chosen.insert("metal1".into(), 500);
        assert_eq!(widths.get("metal1", &tech), 500);
        assert_eq!(widths.get("poly", &tech), 200);
    }
}
