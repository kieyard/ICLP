// SPDX-License-Identifier: GPL-2.0-or-later
//! The small bar in the corner of the canvas: how to use the polygon and wire
//! tools, and which placed cell is open.

use eframe::egui::{self, DragValue, RichText};
use iclp_db::InstanceId;
use iclp_edit::{EditSession, Tool};
use iclp_tech::{RuleCheck, Technology};
use std::collections::BTreeMap;

/// What was clicked in the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Open the selected cell.
    Enter(InstanceId),
    /// Go back out through this many cells.
    Leave(usize),
}

/// The widths wires are drawn with.
#[derive(Default)]
pub struct Widths {
    /// Chosen by the user, by layer.
    chosen: BTreeMap<String, i64>,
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
        RuleCheck::Width { layer, min } if Some(*layer) == index => Some(*min),
        RuleCheck::ExactSize { layer, size } if Some(*layer) == index => Some(*size),
        _ => None,
    });
    least.max().unwrap_or(2 * tech.lambda.unwrap_or(100))
}

/// Shows the bar at the bottom left of `canvas`, if there is anything to say.
pub fn show(
    ctx: &egui::Context,
    canvas: egui::Rect,
    session: &mut EditSession,
    tech: &Technology,
    widths: &mut Widths,
) -> Option<Action> {
    let cells = session.open_cells();
    let tool = session.tool();
    let selected = (tool == Tool::Select).then(|| session.selected_cell());
    let selected = selected.flatten();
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
                if let Some(id) = selected {
                    ui.horizontal(|ui| {
                        let lib = session.library();
                        let placed = lib.cell(session.cell()).and_then(|c| c.instance(id));
                        let name = placed
                            .and_then(|p| lib.cell(p.cell))
                            .map_or("", |c| c.name());
                        ui.label("Placed cell");
                        ui.strong(name);
                        let tip = "E: open this cell and change it where it is";
                        if ui.button("Edit").on_hover_text(tip).clicked() {
                            action = Some(Action::Enter(id));
                        }
                    });
                }
                if cells.len() > 1 {
                    action = action.or(path_row(ui, session, &cells));
                }
            });
        });
    action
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
        let step = tech.lambda.unwrap_or(100) as f64 / dbu;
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
