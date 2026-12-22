// SPDX-License-Identifier: GPL-2.0-or-later
//! The "Show me what happens" window: plays what could go wrong in the
//! factory because of one problem. `iclp_drc::what_happens` works it out;
//! this draws it.

use crate::canvas::BACKGROUND;
use crate::checker::Key;
use crate::palette;
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke};
use eframe::egui::{StrokeKind, Vec2};
use iclp_drc::what_happens::{Drawn, Hole, Story, WhatHappens};
use iclp_geom::Region;
use iclp_tech::Technology;

/// How long it takes to play, in seconds.
const LENGTH: f64 = 2.5;
/// The still picture at the start, to take in what was drawn.
const PAUSE: f64 = 0.6;
const INK: Color32 = Color32::from_gray(40);
const HARM: Color32 = Color32::from_rgb(255, 210, 0);

/// An open window.
pub struct Window {
    what: WhatHappens,
    /// The state of the design it was worked out from.
    pub key: Key,
    /// When it started playing, or `None` while the slider is in charge.
    started: Option<f64>,
    /// How far along it is, from 0 to 1.
    time: f64,
}

impl Window {
    pub fn new(what: WhatHappens, key: Key, now: f64) -> Self {
        Window {
            what,
            key,
            started: Some(now),
            time: 0.0,
        }
    }

    /// Shows the window. Returns false once it has been closed.
    pub fn show(&mut self, ctx: &egui::Context, tech: &Technology) -> bool {
        let mut open = true;
        egui::Window::new("What happens in the factory")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().left_top() + Vec2::new(230.0, 90.0))
            .show(ctx, |ui| self.contents(ui, tech));
        open
    }

    fn contents(&mut self, ui: &mut egui::Ui, tech: &Technology) {
        if let Some(start) = self.started {
            let t = (ui.input(|i| i.time) - start - PAUSE) / LENGTH;
            self.time = t.clamp(0.0, 1.0);
            if t >= 1.0 {
                self.started = None;
            } else {
                ui.request_repaint();
            }
        }
        let size = Vec2::new(480.0, 360.0);
        ui.set_width(size.x);
        ui.label(&self.what.cause);
        ui.add_space(4.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BACKGROUND);
        draw(&painter, rect, &self.what, self.time, tech);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Play again").clicked() {
                self.started = Some(ui.input(|i| i.time));
                self.time = 0.0;
                ui.request_repaint();
            }
            ui.label("As drawn");
            ui.spacing_mut().slider_width = 200.0;
            let slider = egui::Slider::new(&mut self.time, 0.0..=1.0).show_value(false);
            if ui.add(slider).changed() {
                self.started = None;
            }
            ui.label("On a bad day");
        });
        ui.add_space(4.0);
        // Its space is kept from the start, so that nothing jumps.
        let result = egui::Label::new(egui::RichText::new(&self.what.result).strong());
        ui.add_visible(self.time >= 1.0, result);
        ui.label(
            egui::RichText::new(
                "This shows the worst the factory might do. Most chips would do better, but \
                 a rule has to work for nearly all of them.",
            )
            .small()
            .weak(),
        );
    }
}

/// Maps the design onto the picture.
struct Frame<'a> {
    painter: &'a Painter,
    rect: Rect,
    view: iclp_geom::Rect,
    tech: &'a Technology,
}

impl Frame<'_> {
    fn at(&self, x: f64, y: f64) -> Pos2 {
        let u = (x - self.view.x0 as f64) / self.view.width() as f64;
        let v = (y - self.view.y0 as f64) / self.view.height() as f64;
        Pos2::new(
            self.rect.left() + self.rect.width() * u as f32,
            self.rect.bottom() - self.rect.height() * v as f32,
        )
    }

    fn place(&self, r: iclp_geom::Rect) -> Rect {
        Rect::from_two_pos(
            self.at(r.x0 as f64, r.y0 as f64),
            self.at(r.x1 as f64, r.y1 as f64),
        )
    }

    fn fill(&self, region: &Region, color: Color32) {
        for r in region.rects() {
            self.painter.rect_filled(self.place(r), 0.0, color);
        }
    }

    fn dashed(&self, region: &Region) {
        for (a, b) in region.outline() {
            let line = [
                self.at(a.x as f64, a.y as f64),
                self.at(b.x as f64, b.y as f64),
            ];
            self.painter
                .extend(Shape::dashed_line(&line, Stroke::new(1.5, INK), 5.0, 4.0));
        }
    }

    fn color(&self, layer: iclp_tech::LayerIndex, alpha: f32) -> Color32 {
        palette::color(&self.tech.layers[layer.0].style, alpha)
    }

    /// Names a layer in a corner of the picture.
    fn key(&self, row: usize, drawn: &Drawn) {
        let corner = self.rect.left_top() + Vec2::new(8.0, 8.0 + 18.0 * row as f32);
        let square = Rect::from_min_size(corner, Vec2::splat(12.0));
        self.painter.rect(
            square,
            0.0,
            self.color(drawn.0, 0.7),
            Stroke::new(1.0, INK),
            StrokeKind::Inside,
        );
        self.painter.text(
            square.right_center() + Vec2::new(5.0, 0.0),
            Align2::LEFT_CENTER,
            &self.tech.layers[drawn.0.0].name,
            FontId::proportional(13.0),
            INK,
        );
    }
}

fn draw(painter: &Painter, rect: Rect, what: &WhatHappens, t: f64, tech: &Technology) {
    let f = Frame {
        painter,
        rect,
        view: what.view,
        tech,
    };
    match &what.story {
        Story::Blur(b) => {
            let (nx, ny) = (160, 120);
            let printed = b.printed(what.view, nx, ny, t);
            let color = f.color(b.drawn.0, 0.8);
            let cell = Vec2::new(rect.width() / nx as f32, rect.height() / ny as f32);
            for (j, row) in printed.chunks(nx).enumerate() {
                // Neighbouring cells are drawn together as one strip.
                let mut x = 0;
                for strip in row.chunk_by(|a, b| a == b) {
                    if strip[0] {
                        let min = Pos2::new(
                            rect.left() + x as f32 * cell.x,
                            rect.bottom() - (j + 1) as f32 * cell.y,
                        );
                        let size = Vec2::new(strip.len() as f32 * cell.x, cell.y);
                        painter.rect_filled(Rect::from_min_size(min, size), 0.0, color);
                    }
                    x += strip.len();
                }
            }
            f.dashed(&b.drawn.1);
            f.key(0, &b.drawn);
        }
        Story::Slip(s) => {
            f.fill(&s.fixed.1, f.color(s.fixed.0, 0.55));
            f.fill(
                &s.moving.1.translated(s.offset(t)),
                f.color(s.moving.0, 0.7),
            );
            f.dashed(&s.moving.1);
            harm(&f, &s.harm(t));
            f.key(0, &s.moving);
            f.key(1, &s.fixed);
        }
        Story::Spread(s) => {
            for (i, l) in s.layers.iter().enumerate() {
                f.fill(&l.1.sized(s.distance(t)), f.color(l.0, 0.25));
                f.fill(&l.1, f.color(l.0, 0.5));
                f.dashed(&l.1);
                f.key(i, l);
            }
            harm(&f, &s.harm(t));
        }
        Story::Hole(h) => hole(painter, rect, *h, t as f32),
    }
}

fn harm(f: &Frame, region: &Region) {
    f.fill(region, HARM);
    for (a, b) in region.outline() {
        f.painter.line_segment(
            [f.at(a.x as f64, a.y as f64), f.at(b.x as f64, b.y as f64)],
            Stroke::new(2.5, Color32::from_rgb(200, 30, 30)),
        );
    }
}

/// A contact seen from the side. First the hole is etched, then it is filled.
fn hole(p: &Painter, rect: Rect, kind: Hole, t: f32) {
    let glass = Color32::from_rgb(214, 230, 242);
    let silicon = Color32::from_rgb(246, 236, 214);
    let doped = Color32::from_rgb(95, 180, 120);
    let poly = Color32::from_rgb(224, 80, 80);
    let metal = Color32::from_gray(110);
    // On a sheet 480 wide and 360 high, like the window.
    let at = |x: f32, y: f32| rect.min + Vec2::new(x, y);
    let block = |x0: f32, y0: f32, x1: f32, y1: f32, c: Color32| {
        if x1 > x0 && y1 > y0 {
            p.rect_filled(Rect::from_min_max(at(x0, y0), at(x1, y1)), 0.0, c);
        }
    };
    let text = |x: f32, y: f32, s: &str| {
        p.text(
            at(x, y),
            Align2::CENTER_CENTER,
            s,
            FontId::proportional(15.0),
            INK,
        );
    };
    const SURFACE: f32 = 250.0;
    let below = kind == Hole::NothingBelow;
    block(0.0, SURFACE, 480.0, 360.0, silicon);
    if below {
        // Between transistors the surface is glass too.
        block(60.0, SURFACE, 420.0, 300.0, glass);
    } else {
        block(60.0, SURFACE, 420.0, 285.0, doped);
    }
    block(0.0, 110.0, 480.0, SURFACE, glass);
    if kind == Hole::OnGate {
        block(180.0, SURFACE, 300.0, 285.0, silicon);
        block(180.0, 205.0, 300.0, 244.0, poly);
        text(130.0, 225.0, "gate");
    }
    let half = match kind {
        Hole::TooSmall => 9.0,
        Hole::TooBig => 90.0,
        Hole::NothingBelow | Hole::OnGate => 24.0,
    };
    let bottom = match kind {
        Hole::TooSmall => 195.0,
        Hole::TooBig => SURFACE,
        Hole::NothingBelow => 325.0,
        Hole::OnGate => 262.0,
    };
    let etched = (t / 0.5).min(1.0);
    let filled = ((t - 0.5) / 0.5).clamp(0.0, 1.0);
    let depth = 110.0 + (bottom - 110.0) * etched;
    let (x0, x1) = (240.0 - half, 240.0 + half);
    block(x0, 110.0, x1, depth, BACKGROUND);
    if kind == Hole::TooBig {
        // The metal coats the walls and floor, but the middle stays open.
        let coat = 24.0 * filled;
        block(x0, 110.0, x0 + coat, depth, metal);
        block(x1 - coat, 110.0, x1, depth, metal);
        block(x0, depth - coat, x1, depth, metal);
    } else {
        block(x0, depth - (depth - 110.0) * filled, x1, depth, metal);
    }
    let trouble = match kind {
        Hole::TooSmall => (240.0, 222.0),
        Hole::TooBig => (240.0, 165.0),
        Hole::NothingBelow => (240.0, 312.0),
        Hole::OnGate => (240.0, 250.0),
    };
    if t >= 1.0 {
        let red = Stroke::new(3.0, Color32::from_rgb(200, 30, 30));
        p.circle_stroke(at(trouble.0, trouble.1), 34.0, red);
    }
    text(50.0, 180.0, "glass");
    let floor = if below { "glass" } else { "source or drain" };
    text(if below { 110.0 } else { 120.0 }, 268.0, floor);
    text(60.0, 335.0, "silicon");
    text(
        240.0,
        40.0,
        if t < 0.5 {
            "Etching the hole"
        } else {
            "Filling it with metal"
        },
    );
    text(240.0, 62.0, "Seen from the side");
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_db::{Document, Library, Shape as Drawing};

    /// Plays the window for every kind of rule, from start to end.
    #[test]
    fn every_story_can_be_drawn() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let mut doc = Document::new(Library::new("t", tech.dbu_per_micron));
        let mut ed = doc.edit("draw");
        let cell = ed.create_cell("top").unwrap();
        for (layer, [x0, y0, x1, y1]) in [
            // Too thin, too close, and contacts of the wrong size.
            ("metal1", [0, 0, 200, 2000]),
            ("metal1", [300, 0, 900, 2000]),
            ("contact", [450, 100, 550, 200]),
            ("contact", [450, 900, 850, 1300]),
            // A gate that stops short, and too little diffusion beside it.
            ("ndiff", [3000, 0, 4000, 400]),
            ("poly", [3100, -300, 3300, 400]),
            // A contact on a gate, off centre.
            ("contact", [3120, 100, 3320, 300]),
            // Wells too close together, and diffusion too close to one.
            ("nwell", [8000, 0, 10000, 2000]),
            ("nwell", [10300, 0, 12000, 2000]),
            ("ndiff", [12200, 0, 13000, 1000]),
        ] {
            let l = ed.layer(layer);
            let r = iclp_geom::Rect::new(x0, y0, x1, y1);
            ed.add_shape(cell, l, Drawing::Rect(r)).unwrap();
        }
        ed.commit();
        let report = iclp_drc::check(doc.library(), cell, &tech).unwrap();
        let key = Key {
            design: 0,
            revision: 0,
            cell,
        };
        let ctx = egui::Context::default();
        let mut seen = std::collections::BTreeSet::new();
        for v in &report.violations {
            let what = iclp_drc::what_happens(v, doc.library(), cell, &tech).unwrap();
            seen.insert(match &what.story {
                Story::Blur(_) => "blur",
                Story::Slip(_) => "slip",
                Story::Spread(_) => "spread",
                Story::Hole(Hole::TooSmall) => "small hole",
                Story::Hole(Hole::TooBig) => "big hole",
                Story::Hole(Hole::NothingBelow) => "nothing below",
                Story::Hole(Hole::OnGate) => "on gate",
            });
            let mut window = Window::new(what, key, 0.0);
            for time in [0.0, 1.0, 2.0, 10.0] {
                let input = egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                };
                let mut open = true;
                let mut output = ctx.run_ui(input, |ui| open = window.show(ui.ctx(), &tech));
                output.textures_delta.clear();
                assert!(open);
            }
            assert_eq!(window.time, 1.0, "it has played to the end");
        }
        assert_eq!(seen.len(), 7, "{seen:?}");
    }
}
