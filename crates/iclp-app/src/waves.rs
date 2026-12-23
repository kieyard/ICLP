// SPDX-License-Identifier: GPL-2.0-or-later
//! The waveform viewer: how the levels change from step to step.

use crate::probe::color;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, vec2};
use iclp_sim::Level;

/// One signal, with its level at every step.
pub struct Wave {
    pub name: String,
    pub levels: Vec<Level>,
}

const ROW: f32 = 26.0;
const STEP: f32 = 36.0;
const NAMES: f32 = 90.0;

/// Draws the waves. Returns a step that was clicked.
pub fn show(ui: &mut egui::Ui, waves: &[Wave], at: usize) -> Option<usize> {
    let steps = waves.iter().map(|w| w.levels.len()).max()?;
    let height = ROW * (waves.len() + 1) as f32;
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("wave rows")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let (area, _) = ui.allocate_exact_size(vec2(NAMES, height), Sense::hover());
                let font = egui::TextStyle::Body.resolve(ui.style());
                let ink = ui.visuals().text_color();
                let painter = ui.painter_at(area);
                for (i, wave) in waves.iter().enumerate() {
                    let y = area.top() + ROW * (i as f32 + 1.5);
                    let place = egui::pos2(area.left(), y);
                    painter.text(place, Align2::LEFT_CENTER, &wave.name, font.clone(), ink);
                }
                egui::ScrollArea::horizontal()
                    .id_salt("wave steps")
                    .auto_shrink(false)
                    .stick_to_right(true)
                    .show(ui, |ui| clicked = plot(ui, waves, steps, at, height));
            });
        });
    clicked
}

fn plot(ui: &mut egui::Ui, waves: &[Wave], steps: usize, at: usize, height: f32) -> Option<usize> {
    let size = vec2(STEP * steps as f32, height);
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(area);
    let column = |i: usize| area.left() + STEP * i as f32;
    let step_at = |p: Pos2| (((p.x - area.left()) / STEP).max(0.0) as usize).min(steps - 1);
    let band =
        |i: usize| Rect::from_min_size(egui::pos2(column(i), area.top()), vec2(STEP, height));
    let chosen = ui.visuals().selection.bg_fill;
    painter.rect_filled(band(at), 3.0, chosen.gamma_multiply(0.45));
    if let Some(p) = response.hover_pos() {
        painter.rect_filled(band(step_at(p)), 3.0, chosen.gamma_multiply(0.2));
    }
    // The canvas is always light, but this panel may be dark.
    let dark = ui.visuals().dark_mode;
    let ink = |l: Level| match dark {
        true => color(l).lerp_to_gamma(egui::Color32::WHITE, 0.35),
        false => color(l),
    };
    let weak = ui.visuals().weak_text_color();
    let small = FontId::proportional(11.0);
    for i in 0..steps {
        let place = egui::pos2(column(i) + STEP / 2.0, area.top() + ROW / 2.0);
        let number = (i + 1).to_string();
        painter.text(place, Align2::CENTER_CENTER, number, small.clone(), weak);
    }
    for (row, wave) in waves.iter().enumerate() {
        let top = area.top() + ROW * (row + 1) as f32;
        // Where a level is drawn: 1 high, 0 low, and the others between.
        let y = |l: Level| match l {
            Level::One => top + 5.0,
            Level::Zero => top + ROW - 5.0,
            _ => top + ROW / 2.0,
        };
        let mut before = None;
        for (i, level) in wave.levels.iter().copied().enumerate() {
            let (x, line) = (column(i), Stroke::new(2.0, ink(level)));
            if let Some(old) = before.filter(|old| *old != level) {
                painter.line_segment([egui::pos2(x, y(old)), egui::pos2(x, y(level))], line);
            }
            let ends = [egui::pos2(x, y(level)), egui::pos2(x + STEP, y(level))];
            match level {
                Level::One | Level::Zero => {
                    painter.line_segment(ends, line);
                }
                Level::Floating => {
                    painter.extend(egui::Shape::dashed_line(&ends, line, 4.0, 4.0));
                }
                Level::Fight | Level::Unknown => {
                    // Slanted lines, as in other waveform viewers.
                    for k in 0..6 {
                        let x = x + STEP / 6.0 * k as f32;
                        let (low, high) = (y(Level::Zero), y(Level::One));
                        let ends = [egui::pos2(x, low), egui::pos2(x + STEP / 6.0, high)];
                        painter.line_segment(ends, Stroke::new(1.0, line.color));
                    }
                }
            }
            if level.bit().is_none() && before != Some(level) {
                let place = egui::pos2(x + STEP / 2.0, y(level));
                let text = painter.layout_no_wrap(level.symbol().into(), small.clone(), line.color);
                let back = Rect::from_center_size(place, text.size() + vec2(4.0, 0.0));
                painter.rect_filled(back, 2.0, ui.visuals().panel_fill);
                painter.galley(back.min + vec2(2.0, 0.0), text, line.color);
            }
            before = Some(level);
        }
    }
    response
        .interact_pointer_pos()
        .filter(|_| response.clicked())
        .map(step_at)
}
