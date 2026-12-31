// SPDX-License-Identifier: GPL-2.0-or-later
//! Draws the Academy's simulations in place of the canvas. The sums are in
//! `iclp_academy::sim`; this only draws them.

mod cpu;
mod devices;
mod factory;
mod logic;
mod rules;

pub use factory::{GLASS, WAFER};

use crate::canvas::BACKGROUND;
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
};
use iclp_academy::Player;
use iclp_academy::sim::{Knob, RC_SUPPLY, Sim, SimKind};

const INK: Color32 = Color32::from_gray(40);
const FAINT: Color32 = Color32::from_gray(190);
const METAL: Color32 = Color32::from_rgb(65, 105, 225);
const POLY: Color32 = Color32::from_rgb(224, 48, 48);
const LIT: Color32 = Color32::from_rgb(255, 190, 40);

/// Shows the simulation the player has on show, with its controls.
pub fn show(ui: &mut egui::Ui, player: &mut Player) {
    let Some(sim) = player.sim().cloned() else {
        return;
    };
    let mut changes = Vec::new();
    egui::Panel::bottom("simulation controls").show(ui, |ui| {
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for r in sim.readings() {
                ui.label(r.label);
                ui.label(egui::RichText::new(r.text).strong().size(18.0));
                ui.add_space(18.0);
            }
        });
        let all = sim.kind().controls();
        let bits = sim.kind() == SimKind::Binary;
        // Bits are switched in the picture itself.
        for &i in player.sim_controls().iter().filter(|_| !bits) {
            let c = &all[i];
            let value = sim.values()[i];
            ui.horizontal(|ui| {
                let left = ui.cursor().left();
                ui.label(c.label);
                ui.add_space((left + 130.0 - ui.cursor().left()).max(0.0));
                match c.knob {
                    Knob::Slider(step) => {
                        let mut v = value;
                        ui.spacing_mut().slider_width = 260.0;
                        let slider = egui::Slider::new(&mut v, c.min..=c.max)
                            .step_by(step)
                            .max_decimals(usize::from(step.fract() != 0.0))
                            .suffix(format!(" {}", c.unit));
                        if ui.add(slider).changed() {
                            changes.push((i, v));
                        }
                    }
                    Knob::Switch => {
                        let mut on = value == 1.0;
                        let text = if on { "On" } else { "Off" };
                        if ui.checkbox(&mut on, text).changed() {
                            changes.push((i, f64::from(on)));
                        }
                    }
                    Knob::Choice(options) => {
                        for (n, o) in options.iter().enumerate() {
                            if ui.selectable_label(value == n as f64, *o).clicked() {
                                changes.push((i, n as f64));
                            }
                        }
                    }
                }
            });
        }
        ui.add_space(8.0);
    });

    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BACKGROUND);
    // Pictures are drawn on a 600 × 400 sheet, scaled to fit.
    let scale = (rect.width() / 640.0).min(rect.height() / 440.0).max(0.1);
    let sheet = Sheet {
        painter: &painter,
        origin: rect.center() - Vec2::new(300.0, 200.0) * scale,
        scale,
    };
    match sim.kind() {
        SimKind::Circuit => circuit(&sheet, &sim),
        SimKind::Wire => wire(&sheet, &sim),
        SimKind::Rc => rc(&sheet, &sim),
        SimKind::Power => power(&sheet, &sim),
        SimKind::Switches => switches(&sheet, &sim),
        SimKind::Silicon => devices::silicon(&sheet, &sim),
        SimKind::Doping => devices::doping(&sheet, &sim),
        SimKind::Junction => devices::junction(&sheet, &sim),
        SimKind::Mosfet => devices::mosfet(&sheet, &sim),
        SimKind::Device => devices::device(&sheet, &sim),
        SimKind::Curves => devices::curves(&sheet, &sim),
        SimKind::Limits => devices::limits(&sheet, &sim),
        SimKind::Wafer => factory::wafer(&sheet, &sim),
        SimKind::Print => factory::print(&sheet, &sim),
        SimKind::Process => factory::process(&sheet, &sim),
        SimKind::Layers => factory::layers(&sheet, &sim),
        SimKind::Stacks => factory::stacks(&sheet, &sim),
        SimKind::Logic => logic::playground(&sheet, &sim),
        SimKind::Nands => logic::nands(&sheet, &sim),
        SimKind::Cmos => logic::cmos(&sheet, &sim),
        SimKind::Sizing => logic::sizing(&sheet, &sim),
        SimKind::Delay => logic::delay(&sheet, &sim),
        SimKind::Adders => logic::adders(&sheet, &sim),
        SimKind::Supply => logic::supply(&sheet, &sim),
        SimKind::Lambda => rules::lambda(&sheet, &sim),
        SimKind::Factories => rules::factories(&sheet, &sim),
        SimKind::Combs => rules::combs(&sheet, &sim),
        SimKind::Chooser => logic::chooser(&sheet, &sim),
        SimKind::CarrySelect => logic::carry_select(&sheet, &sim),
        SimKind::Datapath => cpu::datapath(&sheet, &sim),
        SimKind::Binary => {
            let can_change = !player.sim_controls().is_empty();
            for i in 0..8 {
                let on = sim.values()[i] == 1.0;
                let r = sheet.rect(bit(i));
                let weight = sim.kind().controls()[i].label;
                let id = ui.scope_id().with(("bit", i));
                let response = ui.interact(
                    r,
                    id,
                    if can_change {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::CheckBox,
                        can_change,
                        on,
                        format!("Bit worth {weight}"),
                    )
                });
                draw_bit(&sheet, i, on, weight, can_change && response.hovered());
                if response.clicked() {
                    changes.push((i, f64::from(!on)));
                }
            }
            binary(&sheet, &sim);
        }
    }
    for (i, v) in changes {
        player.set_control(i, v);
    }
}

/// A 600 × 400 drawing scaled to the space there is.
struct Sheet<'a> {
    painter: &'a Painter,
    origin: Pos2,
    scale: f32,
}

impl Sheet<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x, y) * self.scale
    }

    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.at(r.min.x, r.min.y), self.at(r.max.x, r.max.y))
    }

    fn line(&self, points: &[(f32, f32)], width: f32, color: Color32) {
        let points: Vec<Pos2> = points.iter().map(|p| self.at(p.0, p.1)).collect();
        self.painter
            .add(Shape::line(points, Stroke::new(width * self.scale, color)));
    }

    fn dashed(&self, a: (f32, f32), b: (f32, f32), color: Color32) {
        self.painter.extend(Shape::dashed_line(
            &[self.at(a.0, a.1), self.at(b.0, b.1)],
            Stroke::new(1.5 * self.scale, color),
            6.0 * self.scale,
            5.0 * self.scale,
        ));
    }

    fn text(&self, x: f32, y: f32, align: Align2, size: f32, text: impl ToString) {
        // Never too small to read, however small the window.
        let font = FontId::proportional((size * self.scale).max(10.0));
        self.painter.text(self.at(x, y), align, text, font, INK);
    }

    fn circle(&self, x: f32, y: f32, r: f32, fill: Color32) {
        self.painter.circle(
            self.at(x, y),
            r * self.scale,
            fill,
            Stroke::new(3.0 * self.scale, INK),
        );
    }

    /// A lamp, from dark (0) to bright (1).
    fn lamp(&self, x: f32, y: f32, glow: f32) {
        for halo in [70.0, 52.0, 38.0] {
            self.painter.circle_filled(
                self.at(x, y),
                halo * self.scale,
                LIT.gamma_multiply(glow * 0.22),
            );
        }
        let glass = Color32::WHITE.lerp_to_gamma(LIT, glow);
        self.circle(x, y, 26.0, glass);
        // The usual symbol for a lamp: a cross in a circle.
        let d = 18.4;
        self.line(&[(x - d, y - d), (x + d, y + d)], 2.5, INK);
        self.line(&[(x - d, y + d), (x + d, y - d)], 2.5, INK);
    }

    fn battery(&self, x: f32, y: f32) {
        self.painter.rect_filled(
            self.rect(Rect::from_min_max(
                Pos2::new(x - 30.0, y - 8.0),
                Pos2::new(x + 30.0, y + 8.0),
            )),
            0.0,
            BACKGROUND,
        );
        self.line(&[(x - 28.0, y - 8.0), (x + 28.0, y - 8.0)], 3.0, INK);
        self.line(&[(x - 14.0, y + 8.0), (x + 14.0, y + 8.0)], 6.0, INK);
        self.text(x - 40.0, y - 10.0, Align2::RIGHT_CENTER, 18.0, "+");
    }
}

fn reading(sim: &Sim, name: &str) -> f64 {
    sim.value(name).unwrap_or(0.0)
}

fn shown(sim: &Sim, name: &str) -> String {
    sim.readings()
        .into_iter()
        .find(|r| r.name == name)
        .map(|r| r.text)
        .unwrap_or_default()
}

fn circuit(s: &Sheet, sim: &Sim) {
    let current = reading(sim, "current") as f32;
    s.line(
        &[
            (120.0, 60.0),
            (480.0, 60.0),
            (480.0, 340.0),
            (120.0, 340.0),
            (120.0, 60.0),
        ],
        3.0,
        INK,
    );
    s.battery(120.0, 200.0);
    s.text(
        160.0,
        200.0,
        Align2::LEFT_CENTER,
        18.0,
        format!("{} V", sim.values()[0]),
    );
    s.lamp(
        480.0,
        200.0,
        (reading(sim, "power") as f32 / 12.0).sqrt().min(1.0),
    );
    s.text(
        440.0,
        200.0,
        Align2::RIGHT_CENTER,
        18.0,
        format!("{} Ω", sim.values()[1]),
    );
    if current > 0.0 {
        // Arrows get bigger with the current.
        let size = 7.0 + 9.0 * (current / 2.0).sqrt().min(1.6);
        for (x, y, dx, dy) in [
            (230.0, 60.0, 1.0, 0.0),
            (370.0, 60.0, 1.0, 0.0),
            (370.0, 340.0, -1.0, 0.0),
            (230.0, 340.0, -1.0, 0.0),
        ] {
            let (px, py) = (-dy, dx);
            let tip = s.at(x + dx * size, y + dy * size);
            let a = s.at(x - dx * size + px * size, y - dy * size + py * size);
            let b = s.at(x - dx * size - px * size, y - dy * size - py * size);
            s.painter
                .add(Shape::convex_polygon(vec![tip, a, b], METAL, Stroke::NONE));
        }
    }
    s.text(
        300.0,
        95.0,
        Align2::CENTER_CENTER,
        18.0,
        if current > 0.0 {
            format!("Current: {}", shown(sim, "current"))
        } else {
            "No current".into()
        },
    );
}

fn wire(s: &Sheet, sim: &Sim) {
    let (length, width) = (sim.values()[0] as f32, sim.values()[1] as f32);
    let poly = sim.values()[2] == 1.0;
    let color = if poly { POLY } else { METAL };
    // 200λ across the sheet.
    let k = 2.8;
    let (w, h) = (length * k, width * k);
    let (x0, y0) = (300.0 - w / 2.0, 190.0 - h / 2.0);
    let body = s.rect(Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(w, h)));
    s.painter.rect_filled(body, 0.0, color.gamma_multiply(0.35));
    s.painter.rect_stroke(
        body,
        0.0,
        Stroke::new(2.0 * s.scale, color),
        StrokeKind::Inside,
    );
    let mut x = x0 + h;
    while x < x0 + w - 0.5 {
        s.line(&[(x, y0), (x, y0 + h)], 1.5, color);
        x += h;
    }
    s.text(
        300.0,
        y0 - 16.0,
        Align2::CENTER_BOTTOM,
        18.0,
        format!("{length}λ long, {width}λ wide"),
    );
    s.text(
        300.0,
        y0 + h + 16.0,
        Align2::CENTER_TOP,
        18.0,
        format!(
            "{} squares of {}: {}",
            shown(sim, "squares"),
            if poly { "poly" } else { "metal1" },
            shown(sim, "ohms")
        ),
    );
}

fn rc(s: &Sheet, sim: &Sim) {
    const SPAN_NS: f32 = 100.0;
    let (left, right, top, bottom) = (70.0, 570.0, 50.0, 330.0);
    let tau = reading(sim, "tau") as f32;
    let half = reading(sim, "half") as f32;
    let x = |t: f32| left + (right - left) * t / SPAN_NS;
    let y = |v: f32| bottom - (bottom - top) * v;
    s.line(
        &[(left, top - 15.0), (left, bottom), (right, bottom)],
        2.0,
        INK,
    );
    for t in [0, 25, 50, 75, 100] {
        let at = x(t as f32);
        s.line(&[(at, bottom), (at, bottom + 6.0)], 2.0, INK);
        s.text(
            at,
            bottom + 10.0,
            Align2::CENTER_TOP,
            14.0,
            format!("{t} ns"),
        );
    }
    for (v, text) in [(0.0, "0 V".to_owned()), (1.0, format!("{RC_SUPPLY} V"))] {
        s.text(left - 8.0, y(v), Align2::RIGHT_CENTER, 14.0, text);
    }
    s.line(&[(left, y(1.0)), (right, y(1.0))], 1.0, FAINT);
    s.dashed((left, y(0.5)), (right, y(0.5)), INK);
    s.text(right, y(0.5) - 4.0, Align2::RIGHT_BOTTOM, 14.0, "half way");
    let curve: Vec<(f32, f32)> = (0..=200)
        .map(|i| {
            let t = SPAN_NS * i as f32 / 200.0;
            (x(t), y(1.0 - (-t / tau).exp()))
        })
        .collect();
    s.line(&curve, 3.0, METAL);
    s.dashed((x(half), y(0.5)), (x(half), bottom), METAL);
    s.circle(x(half), y(0.5), 5.0, METAL);
    s.text(
        x(half) + 10.0,
        y(0.5) + 8.0,
        Align2::LEFT_TOP,
        16.0,
        shown(sim, "half"),
    );
    s.text(
        (left + right) / 2.0,
        bottom + 40.0,
        Align2::CENTER_TOP,
        16.0,
        "Voltage at the end of the wire, after the signal is switched on",
    );
}

fn power(s: &Sheet, sim: &Sim) {
    let watts = reading(sim, "power") as f32;
    // A square root scale, so that small and large both fit.
    let most = 81.0_f32;
    let (left, right) = (40.0, 560.0);
    let x = |w: f32| left + (right - left) * (w / most).sqrt().min(1.0);
    let bar = |to: f32| {
        s.rect(Rect::from_min_max(
            Pos2::new(left, 170.0),
            Pos2::new(to, 220.0),
        ))
    };
    let hot = ((watts - 4.0) / 40.0).clamp(0.0, 1.0);
    s.painter
        .rect_filled(bar(x(watts)), 0.0, LIT.lerp_to_gamma(POLY, hot));
    s.painter.rect_stroke(
        bar(right),
        0.0,
        Stroke::new(2.0 * s.scale, INK),
        StrokeKind::Outside,
    );
    for (limit, name) in [(4.0, "phone"), (25.0, "laptop"), (81.0, "desktop")] {
        s.dashed((x(limit), 150.0), (x(limit), 240.0), INK);
        s.text(x(limit), 246.0, Align2::CENTER_TOP, 15.0, name);
        s.text(
            x(limit),
            266.0,
            Align2::CENTER_TOP,
            15.0,
            format!("{limit} W"),
        );
    }
    s.text(
        300.0,
        110.0,
        Align2::CENTER_CENTER,
        24.0,
        format!("This chip uses {}", shown(sim, "power")),
    );
    s.text(
        300.0,
        310.0,
        Align2::CENTER_CENTER,
        15.0,
        "Marks show roughly how much heat each can get rid of",
    );
}

fn switches(s: &Sheet, sim: &Sim) {
    let v = sim.values();
    let (a, b) = (v[1] == 1.0, v[2] == 1.0);
    let lit = reading(sim, "lamp") == 1.0;
    let one_switch = |x: f32, y: f32, on: bool, name: &str| {
        let gap = s.rect(Rect::from_min_max(
            Pos2::new(x - 30.0, y - 4.0),
            Pos2::new(x + 30.0, y + 4.0),
        ));
        s.painter.rect_filled(gap, 0.0, BACKGROUND);
        let lift = if on { 0.0 } else { 26.0 };
        s.line(&[(x - 30.0, y), (x + 30.0, y - lift)], 4.0, INK);
        s.circle(x - 30.0, y, 4.0, INK);
        s.circle(x + 30.0, y, 4.0, INK);
        let state = if on { "on" } else { "off" };
        s.text(
            x,
            y + 10.0,
            Align2::CENTER_TOP,
            16.0,
            format!("{name}: {state}"),
        );
    };
    let frame = [
        (100.0, 100.0),
        (500.0, 100.0),
        (500.0, 340.0),
        (100.0, 340.0),
        (100.0, 100.0),
    ];
    if v[0] == 0.0 {
        s.line(&frame, 3.0, INK);
        one_switch(210.0, 100.0, a, "A");
        one_switch(390.0, 100.0, b, "B");
    } else {
        s.line(&[(200.0, 100.0), (100.0, 100.0), (100.0, 340.0)], 3.0, INK);
        s.line(&[(400.0, 100.0), (500.0, 100.0), (500.0, 340.0)], 3.0, INK);
        s.line(&[(100.0, 340.0), (500.0, 340.0)], 3.0, INK);
        s.line(
            &[
                (200.0, 60.0),
                (400.0, 60.0),
                (400.0, 150.0),
                (200.0, 150.0),
                (200.0, 60.0),
            ],
            3.0,
            INK,
        );
        one_switch(300.0, 60.0, a, "A");
        one_switch(300.0, 150.0, b, "B");
    }
    s.battery(100.0, 220.0);
    s.lamp(500.0, 220.0, f32::from(u8::from(lit)));
    s.text(
        455.0,
        220.0,
        Align2::RIGHT_CENTER,
        18.0,
        format!("Lamp: {}", shown(sim, "lamp")),
    );
}

/// Where bit `i` goes on the sheet, counting from the left.
fn bit(i: usize) -> Rect {
    // A wider space in the middle separates the two hex digits.
    let x = 26.0 + i as f32 * 67.0 + if i >= 4 { 20.0 } else { 0.0 };
    Rect::from_min_size(Pos2::new(x, 120.0), Vec2::splat(58.0))
}

fn draw_bit(s: &Sheet, i: usize, on: bool, weight: &str, hovered: bool) {
    let r = bit(i);
    let fill = if on { LIT } else { Color32::WHITE };
    s.painter.rect(
        s.rect(r),
        6.0 * s.scale,
        fill,
        Stroke::new(if hovered { 4.0 } else { 2.0 } * s.scale, INK),
        StrokeKind::Inside,
    );
    let c = r.center();
    s.text(
        c.x,
        c.y,
        Align2::CENTER_CENTER,
        30.0,
        if on { "1" } else { "0" },
    );
    s.text(c.x, r.min.y - 8.0, Align2::CENTER_BOTTOM, 17.0, weight);
}

fn binary(s: &Sheet, sim: &Sim) {
    let on: Vec<&str> = sim
        .kind()
        .controls()
        .iter()
        .zip(sim.values())
        .filter(|(_, v)| **v == 1.0)
        .map(|(c, _)| c.label)
        .collect();
    let sum = match on.len() {
        0 => "0".to_owned(),
        1 => on[0].to_owned(),
        _ => format!("{} = {}", on.join(" + "), shown(sim, "value")),
    };
    s.text(300.0, 235.0, Align2::CENTER_CENTER, 22.0, sum);
    let value = reading(sim, "value") as u32;
    for (digit, bits) in [(value >> 4, 0..4), (value & 15, 4..8)] {
        let (a, b) = (bit(bits.start), bit(bits.end - 1));
        let y = 290.0;
        s.line(
            &[
                (a.min.x, y - 8.0),
                (a.min.x, y),
                (b.max.x, y),
                (b.max.x, y - 8.0),
            ],
            2.0,
            INK,
        );
        s.text(
            (a.min.x + b.max.x) / 2.0,
            y + 8.0,
            Align2::CENTER_TOP,
            22.0,
            format!("hex {digit:X}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_academy::StepKind;

    #[test]
    fn every_experiment_can_be_drawn_at_any_size() {
        let ctx = egui::Context::default();
        let mut drawn = std::collections::HashSet::new();
        for lesson in iclp_academy::bundled() {
            for (i, step) in lesson.steps.iter().enumerate() {
                if !matches!(step.kind, StepKind::Experiment { .. }) {
                    continue;
                }
                let mut player = Player::new(lesson.clone(), i);
                for solved in [false, true] {
                    if solved {
                        player.solve_sim();
                    }
                    let before = player.clone();
                    for size in [Vec2::new(1200.0, 900.0), Vec2::new(200.0, 160.0)] {
                        let input = egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                            ..Default::default()
                        };
                        let mut output = ctx.run_ui(input, |ui| show(ui, &mut player));
                        output.textures_delta.clear();
                    }
                    assert_eq!(player, before, "drawing must not change anything");
                }
                drawn.insert(player.sim().unwrap().kind());
            }
        }
        assert_eq!(drawn.len(), SimKind::ALL.len(), "every simulation is used");
    }
}
