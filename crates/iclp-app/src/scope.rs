// SPDX-License-Identifier: GPL-2.0-or-later
//! Draws voltages and currents against time, with two lines to measure with.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, pos2, vec2};
use iclp_sim::spice::Curves;

/// Colours for the curves, for a dark and a light background. They can also be
/// told apart by people who are colour blind.
const COLORS: [(u32, u32); MOST_CURVES] = [
    (0x338ced, 0x257de0),
    (0xe76624, 0xf47230),
    (0x00a888, 0x00b894),
    (0xd28e05, 0xf2a600),
    (0xe24d8b, 0xee7fac),
    (0x0aac23, 0x008a17),
    (0x9887ef, 0x6a4ce2),
    (0xeb6263, 0xec4647),
];

/// The most curves to show at once.
pub const MOST_CURVES: usize = 8;

/// The colour of a curve.
pub fn color(ui: &egui::Ui, slot: usize) -> Color32 {
    let (dark, light) = COLORS[slot % MOST_CURVES];
    let c = if ui.visuals().dark_mode { dark } else { light };
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// One curve.
pub struct Line<'a> {
    pub name: &'a str,
    pub slot: usize,
    pub values: &'a [f64],
}

/// Curves drawn on the same axes.
pub struct Lane<'a> {
    pub lines: Vec<Line<'a>>,
    /// The values at the bottom and the top.
    pub low: f64,
    pub high: f64,
    /// The mark to put at the top if there is little room.
    pub top: f64,
    /// Writes a value with its unit.
    pub unit: fn(f64) -> String,
    /// How tall it is, compared with the others.
    pub share: f32,
}

/// What part is shown, and where the lines to measure with are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// The left and right edge.
    pub range: (f64, f64),
    pub cursors: [f64; 2],
    /// The cursor that is being dragged.
    held: Option<usize>,
}

impl View {
    /// Everything, with the cursors out of the way.
    pub fn all(end: f64) -> View {
        View {
            range: (0.0, end),
            cursors: [end * 0.25, end * 0.75],
            held: None,
        }
    }

    /// Moves the cursors, and zooms in on them if they are close together.
    pub fn measure(&mut self, from: f64, to: f64, end: f64) {
        self.cursors = [from, to];
        let room = ((to - from).abs() * 3.0).max(end / 1000.0);
        let (a, b) = (from.min(to) - room, from.max(to) + room);
        self.range = (a.max(0.0), b.min(end));
    }

    fn zoom(&mut self, about: f64, by: f64, end: f64) {
        let (a, b) = self.range;
        let width = ((b - a) * by).clamp(end * 1e-4, end);
        let part = (about - a) / (b - a);
        let left = (about - part * width).clamp(0.0, end - width);
        self.range = (left, left + width);
    }

    fn pan(&mut self, by: f64, end: f64) {
        let (a, b) = self.range;
        let left = (a + by).clamp(0.0, end - (b - a));
        self.range = (left, left + b - a);
    }
}

/// Round numbers for the marks along an axis: at most `most` of them.
fn ticks(from: f64, to: f64, most: usize) -> Vec<f64> {
    let rough = (to - from) / most.max(1) as f64;
    if !(rough > 0.0 && rough.is_finite()) {
        return Vec::new();
    }
    let ten = 10f64.powf(rough.log10().floor());
    let steps = [1.0, 2.0, 5.0, 10.0].map(|s| s * ten);
    let step = steps.into_iter().find(|s| *s >= rough).unwrap_or(rough);
    let first = (from / step).ceil() as i64;
    let last = (to / step + 1e-9).floor() as i64;
    (first..=last).map(|i| i as f64 * step).collect()
}

const LEFT: f32 = 58.0;
const BOTTOM: f32 = 18.0;
const GAP: f32 = 8.0;

/// Draws the lanes above each other. `axis` writes a place on the horizontal
/// axis, and `snap` is the level where a cursor sticks to a curve.
pub fn show(
    ui: &mut egui::Ui,
    curves: &Curves,
    lanes: &[Lane],
    view: &mut View,
    axis: &dyn Fn(f64) -> String,
    snap: f64,
) {
    let end = curves.at.last().copied().unwrap_or(1.0);
    let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let plot = Rect::from_min_max(area.min + vec2(LEFT, 10.0), area.max - vec2(12.0, BOTTOM));
    if plot.width() < 20.0 || plot.height() < 20.0 {
        return;
    }
    let span = |v: &View| v.range.1 - v.range.0;

    // Zoom and move before drawing.
    if let Some(p) = response.hover_pos() {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
        let about = view.range.0 + f64::from((p.x - plot.left()) / plot.width()) * span(view);
        let by = f64::from((-scroll.y / 200.0).exp() / zoom);
        if by != 1.0 {
            view.zoom(about.clamp(view.range.0, view.range.1), by, end);
        }
        if scroll.x != 0.0 {
            view.pan(-f64::from(scroll.x / plot.width()) * span(view), end);
        }
    }
    if response.double_clicked() {
        view.range = (0.0, end);
    }
    let (from, width) = (view.range.0, span(view));
    let x_of = |x: f64| plot.left() + ((x - from) / width) as f32 * plot.width();
    let at_x =
        |x: f32| (from + f64::from((x - plot.left()) / plot.width()) * width).clamp(0.0, end);

    // Cursors: the nearest one follows the pointer.
    if let Some(p) = response.interact_pointer_pos() {
        if response.drag_started() || response.clicked() {
            let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
            let far = |i: usize| (x_of(view.cursors[i]) - start.x).abs();
            view.held = Some(usize::from(far(1) < far(0)));
        }
        if let Some(i) = view.held {
            let mut to = at_x(p.x);
            let lines = lanes
                .iter()
                .flat_map(|l| &l.lines)
                .filter(|l| l.slot < MOST_CURVES);
            let halves = lines.flat_map(|l| curves.crossings(l.values, snap));
            let near = halves
                .map(|c| (c.0, (x_of(c.0) - p.x).abs()))
                .filter(|c| c.1 < 7.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((x, _)) = near {
                to = x;
            }
            view.cursors[i] = to;
        }
    }
    if !response.dragged() {
        view.held = None;
    }

    let painter = ui.painter_at(area);
    let v = ui.visuals();
    let (ink, weak) = (v.text_color(), v.weak_text_color());
    let grid = Stroke::new(
        1.0,
        v.widgets.noninteractive.bg_stroke.color.gamma_multiply(0.6),
    );
    let small = FontId::proportional(11.0);
    let shares: f32 = lanes.iter().map(|l| l.share).sum();
    let room = plot.height() - GAP * (lanes.len().max(1) - 1) as f32;
    let marks = ticks(view.range.0, view.range.1, (plot.width() / 90.0) as usize);
    let mut top = plot.top();
    let hover = response.hover_pos().filter(|p| plot.contains(*p));
    let mut says = Vec::new();
    for lane in lanes {
        let height = room * lane.share / shares;
        let box_ = Rect::from_min_size(pos2(plot.left(), top), vec2(plot.width(), height));
        top += height + GAP;
        // A little air above and below, so that no line hides on the edge.
        let inner = box_.shrink2(vec2(0.0, 4.0));
        let y_of = |y: f64| {
            let part = (y - lane.low) / (lane.high - lane.low);
            inner.bottom() - part as f32 * inner.height()
        };
        for x in &marks {
            let x = x_of(*x);
            painter.line_segment([pos2(x, box_.top()), pos2(x, box_.bottom())], grid);
        }
        let levels = match height {
            h if h < 80.0 => vec![0.0, lane.top],
            h => ticks(lane.low, lane.high, (h / 28.0) as usize),
        };
        for y in levels {
            let text = (lane.unit)(y);
            let y = y_of(y);
            painter.line_segment([pos2(box_.left(), y), pos2(box_.right(), y)], grid);
            let place = pos2(box_.left() - 6.0, y);
            painter.text(place, Align2::RIGHT_CENTER, text, small.clone(), weak);
        }
        let inside = painter.with_clip_rect(box_.expand2(vec2(0.0, 2.0)));
        for line in &lane.lines {
            let color = match line.slot < MOST_CURVES {
                true => color(ui, line.slot),
                false => ink,
            };
            let points = visible(curves, line.values, view.range, plot.width());
            let points: Vec<Pos2> = points.map(|(x, y)| pos2(x_of(x), y_of(y))).collect();
            inside.line(points, Stroke::new(2.0, color));
            if let Some(p) = hover {
                let value = curves.value(line.values, at_x(p.x));
                says.push((color, line.name, (lane.unit)(value)));
                let dot = pos2(p.x, y_of(value));
                inside.circle(dot, 4.0, color, Stroke::new(2.0, v.panel_fill));
            }
        }
    }
    for x in &marks {
        let place = pos2(x_of(*x), plot.bottom() + 4.0);
        painter.text(place, Align2::CENTER_TOP, axis(*x), small.clone(), weak);
    }
    for (i, at) in view.cursors.iter().enumerate() {
        let x = x_of(*at);
        if x < plot.left() - 1.0 || x > plot.right() + 1.0 {
            continue;
        }
        let ends = [pos2(x, plot.top() - 2.0), pos2(x, plot.bottom())];
        painter.extend(egui::Shape::dashed_line(
            &ends,
            Stroke::new(1.5, ink),
            5.0,
            3.0,
        ));
        let tag = Rect::from_center_size(pos2(x, plot.top() - 3.0), vec2(14.0, 14.0));
        painter.rect_filled(tag, 3.0, ink);
        let number = (i + 1).to_string();
        let font = small.clone();
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            number,
            font,
            v.panel_fill,
        );
    }
    if let Some(p) = hover {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        let ends = [pos2(p.x, plot.top()), pos2(p.x, plot.bottom())];
        painter.line_segment(ends, Stroke::new(1.0, weak));
        if !response.dragged() {
            response.on_hover_ui_at_pointer(|ui| {
                ui.strong(axis(at_x(p.x)));
                egui::Grid::new("values").num_columns(3).show(ui, |ui| {
                    for (color, name, value) in says {
                        key(ui, color);
                        ui.label(name);
                        ui.label(value);
                        ui.end_row();
                    }
                });
            });
        }
    }
}

/// A short piece of a curve's line, to say which one is meant.
pub fn key(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    let ends = [r.left_center(), r.right_center()];
    ui.painter().line_segment(ends, Stroke::new(3.0, color));
}

/// The points of a curve that can be seen, with the first one outside on each
/// side. Where there are many for one pixel, only the lowest and highest.
fn visible<'a>(
    curves: &'a Curves,
    values: &'a [f64],
    (from, to): (f64, f64),
    pixels: f32,
) -> impl Iterator<Item = (f64, f64)> + 'a {
    let at = &curves.at[..curves.at.len().min(values.len())];
    let first = at.partition_point(|x| *x < from).saturating_sub(1);
    let last = (at.partition_point(|x| *x <= to) + 1).min(at.len());
    let group = ((last.max(first) - first) / (2 * pixels.max(1.0) as usize)).max(1);
    (first..last).step_by(group).flat_map(move |i| {
        let part = i..(i + group).min(last);
        let by = |a: &usize, b: &usize| values[*a].total_cmp(&values[*b]);
        let low = part.clone().min_by(by).unwrap_or(i);
        let high = part.max_by(by).unwrap_or(i);
        let (a, b) = (low.min(high), low.max(high));
        let both = [Some(a), (a != b).then_some(b)];
        both.into_iter().flatten().map(|i| (at[i], values[i]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_at_round_numbers() {
        assert_eq!(
            ticks(0.0, 1.0, 5),
            [0.0, 0.2, 0.4, 0.6000000000000001, 0.8, 1.0]
        );
        assert_eq!(ticks(3.0, 17.0, 3), [5.0, 10.0, 15.0]);
        assert!(ticks(1.0, 1.0, 5).is_empty());
    }

    #[test]
    fn zooming_stays_inside_and_keeps_its_place() {
        let mut v = View::all(10.0);
        v.zoom(5.0, 0.5, 10.0);
        assert_eq!(v.range, (2.5, 7.5));
        v.pan(100.0, 10.0);
        assert_eq!(v.range, (5.0, 10.0));
        v.zoom(9.0, 100.0, 10.0);
        assert_eq!(v.range, (0.0, 10.0));
        v.measure(1.0, 1.1, 10.0);
        assert!(v.range.0 < 1.0 && v.range.1 > 1.1 && v.range.1 < 2.0);
    }
}
