// SPDX-License-Identifier: GPL-2.0-or-later
//! The layer palette: one row per layer with a swatch, its name, an eye to
//! show or hide it, and a tooltip explaining what the layer is.

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Sense, Stroke, Vec2};
use iclp_tech::{FillPattern, LayerStyle, Technology};
use std::collections::BTreeSet;

/// Converts a technology colour to egui's, with an opacity from 0 to 1.
pub fn color(style: &LayerStyle, alpha: f32) -> Color32 {
    let c = style.color;
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Clips the line `x + k*y = c` (k = ±1) to a square, for hatch swatches.
fn diagonal(rect: Rect, c: f32, rising: bool) -> Option<[Pos2; 2]> {
    // In swatch-local coordinates (0..s, y down) a rising hatch is u + v = c
    // with v measured upwards, i.e. u - y = c - s.
    let s = rect.width();
    let mut pts = Vec::with_capacity(2);
    for (u, v) in [(0.0, c), (s, c - s), (c, 0.0), (c - s, s)] {
        if (0.0..=s).contains(&u) && (0.0..=s).contains(&v) {
            let p = if rising {
                Pos2::new(rect.min.x + u, rect.max.y - v)
            } else {
                Pos2::new(rect.min.x + u, rect.min.y + v)
            };
            if !pts.iter().any(|q: &Pos2| q.distance(p) < 0.01) {
                pts.push(p);
            }
        }
    }
    (pts.len() == 2).then(|| [pts[0], pts[1]])
}

/// Paints a small square showing a layer's colour and fill pattern, the
/// same way the canvas draws it.
pub fn swatch(painter: &Painter, rect: Rect, style: &LayerStyle) {
    let line = Stroke::new(1.0, color(style, 1.0));
    let wash = color(style, style.alpha * 0.3);
    // On the canvas colour, so dark layers stay visible in a dark theme.
    painter.rect_filled(rect, 0.0, crate::canvas::BACKGROUND);
    match style.pattern {
        FillPattern::Solid => {
            painter.rect_filled(rect, 0.0, color(style, style.alpha));
        }
        FillPattern::Outline => {}
        FillPattern::Dots => {
            painter.rect_filled(rect, 0.0, wash);
            let mut y = rect.min.y + 2.0;
            while y < rect.max.y - 1.0 {
                let mut x = rect.min.x + 2.0;
                while x < rect.max.x - 1.0 {
                    painter.rect_filled(
                        Rect::from_min_size(Pos2::new(x, y), Vec2::splat(1.5)),
                        0.0,
                        color(style, 0.9),
                    );
                    x += 4.0;
                }
                y += 4.0;
            }
        }
        pattern => {
            painter.rect_filled(rect, 0.0, wash);
            let rising = matches!(pattern, FillPattern::Hatch | FillPattern::CrossHatch);
            let falling = matches!(pattern, FillPattern::BackHatch | FillPattern::CrossHatch);
            let mut c = 4.0;
            while c < rect.width() * 2.0 {
                for (on, dir) in [(rising, true), (falling, false)] {
                    if on && let Some(seg) = diagonal(rect, c, dir) {
                        painter.line_segment(seg, line);
                    }
                }
                c += 6.0;
            }
        }
    }
    painter.rect_stroke(rect, 0.0, line, egui::StrokeKind::Inside);
}

/// What the user did in the palette this frame.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    /// The layer to draw on next.
    pub activate: Option<String>,
    /// A layer whose eye was clicked.
    pub toggle_visible: Option<String>,
    /// A derived layer to show or hide.
    pub toggle_derived: Option<String>,
}

/// Shows the palette. `extra` lists layers in the design that the
/// technology does not define (from a GDSII file, say), and `derived` the derived
/// layers that are showing.
pub fn show(
    ui: &mut egui::Ui,
    tech: &Technology,
    extra: &[String],
    active: &str,
    hidden: &BTreeSet<String>,
    derived: &BTreeSet<String>,
) -> Changes {
    let mut changes = Changes::default();
    ui.heading("Layers");
    ui.label(
        egui::RichText::new("Click a layer to draw on it.")
            .small()
            .weak(),
    );
    ui.add_space(4.0);
    for layer in &tech.layers {
        let mut tip = format!(
            "{}\n\nGDSII layer {} / datatype {}",
            layer.description, layer.gds.layer, layer.gds.datatype
        );
        if let Some(link) = &layer.explain {
            tip.push_str(&format!("\nLearn more: {link}"));
        }
        row(
            ui,
            &layer.name,
            &layer.style,
            &tip,
            active,
            hidden,
            &mut changes,
        );
    }
    if !tech.derived.is_empty() {
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Worked out for you").strong());
        ui.label(egui::RichText::new("Tick one to see it.").small().weak());
        for d in &tech.derived {
            ui.horizontal(|ui| {
                let mut on = derived.contains(&d.name);
                let tick = ui.checkbox(&mut on, "");
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                swatch(ui.painter(), rect, &d.style);
                // Clicking the name is as good as clicking the box.
                let name = ui.selectable_label(false, &d.name);
                if tick.changed() || name.clicked() {
                    changes.toggle_derived = Some(d.name.clone());
                }
                let tip = format!(
                    "{}\n\n{} = {}\n\nYou can't draw on this layer: ICLP works it out from the \
                     others. Shapes with diagonal edges aren't included yet.",
                    d.description, d.name, d.formula
                );
                name.on_hover_text(tip);
            });
        }
    }
    if !extra.is_empty() {
        ui.separator();
        ui.label(egui::RichText::new("Not in this technology").small().weak());
        let grey = LayerStyle {
            color: iclp_tech::Color {
                r: 128,
                g: 128,
                b: 128,
            },
            pattern: FillPattern::Outline,
            alpha: 0.5,
        };
        for name in extra {
            let tip = "This layer is in the design but the technology does not describe it, \
                       so it is drawn as a grey outline and is not exported with a known \
                       GDSII number.";
            row(ui, name, &grey, tip, active, hidden, &mut changes);
        }
    }
    changes
}

fn row(
    ui: &mut egui::Ui,
    name: &str,
    style: &LayerStyle,
    tip: &str,
    active: &str,
    hidden: &BTreeSet<String>,
    changes: &mut Changes,
) {
    let is_hidden = hidden.contains(name);
    ui.horizontal(|ui| {
        let mut visible = !is_hidden;
        let eye = ui.checkbox(&mut visible, "").on_hover_text(if is_hidden {
            "Hidden: tick to show"
        } else {
            "Visible: untick to hide"
        });
        if eye.changed() {
            changes.toggle_visible = Some(name.to_string());
        }
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
        swatch(ui.painter(), rect, style);
        let label = if is_hidden {
            egui::RichText::new(name).weak()
        } else {
            egui::RichText::new(name)
        };
        let resp = ui
            .selectable_label(name == active, label)
            .on_hover_text(tip);
        if resp.clicked() {
            changes.activate = Some(name.to_string());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hatch_lines_are_clipped_to_the_swatch() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::splat(18.0));
        for c in [1.0, 9.0, 18.0, 27.0, 35.0] {
            for rising in [true, false] {
                let [a, b] = diagonal(rect, c, rising).unwrap();
                for p in [a, b] {
                    assert!(rect.expand(0.001).contains(p), "{p:?} outside for c={c}");
                }
                // 45 degree lines.
                assert!(((a.x - b.x).abs() - (a.y - b.y).abs()).abs() < 1e-3);
            }
        }
        assert!(diagonal(rect, 40.0, true).is_none());
    }

    #[test]
    fn palette_lists_every_layer_without_changing_anything() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let ctx = egui::Context::default();
        let hidden: BTreeSet<String> = ["poly".to_string()].into();
        let extra = vec!["gds_63_0".to_string()];
        let mut changes = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            changes = Some(show(ui, &tech, &extra, "metal1", &hidden, &BTreeSet::new()));
        });
        // No renderer here to upload the font texture to.
        output.textures_delta.clear();
        assert_eq!(changes, Some(Changes::default()));
    }
}
