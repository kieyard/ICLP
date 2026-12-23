// SPDX-License-Identifier: GPL-2.0-or-later
//! The window that asks what to call a wire.

use eframe::egui;
use iclp_db::{Label, LabelId};
use iclp_edit::{EditSession, LabelRequest};
use iclp_geom::Point;
use iclp_tech::Technology;

/// Names to pick with one click, as nearly every cell uses some of them.
const COMMON: [&str; 5] = ["VDD", "GND", "A", "B", "Y"];

pub struct Window {
    at: Point,
    existing: Option<LabelId>,
    text: String,
    layer: String,
    pin: bool,
    /// Layers that can be named here.
    layers: Vec<String>,
    /// Whether there is a wire here at all.
    on_wire: bool,
    /// Common names the cell doesn't have yet.
    common: Vec<&'static str>,
    /// The design it was opened on, which must not change underneath it.
    key: (u64, u64),
    /// Give the text box the keyboard on the first frame.
    fresh: bool,
}

/// What the user decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Apply,
    Remove,
    Cancel,
}

impl Window {
    /// `design` is the number of the open design.
    pub fn new(
        request: LabelRequest,
        session: &EditSession,
        tech: &Technology,
        design: u64,
    ) -> Self {
        let lib = session.library();
        let name = |l| lib.layer_name(l).unwrap_or("?").to_owned();
        let cell = lib.cell(session.cell());
        let existing = request.existing.and_then(|id| cell?.label(id));

        // The top wire first, as that's the one you see. Layers this
        // technology doesn't know might be wires, so they can be named too.
        let is_wire = |n: &String| tech.layer(n).is_none_or(|l| tech.layers[l.0].wire);
        let order = |n: &String| tech.layer(n).map(|l| l.0);
        let mut here: Vec<String> = session
            .layers_at(request.at)
            .into_iter()
            .map(name)
            .collect();
        here.retain(is_wire);
        here.sort_by_key(|n| std::cmp::Reverse(order(n)));
        let on_wire = !here.is_empty();

        let active = name(session.active_layer());
        let layer = match existing {
            Some(l) => name(l.layer),
            None if here.contains(&active) || (!on_wire && is_wire(&active)) => active,
            None if on_wire => here[0].clone(),
            None => "metal1".to_owned(),
        };
        let mut layers = here;
        if !on_wire {
            let wires = tech.layers.iter().rev().filter(|l| l.wire);
            layers = wires.map(|l| l.name.clone()).collect();
        }
        if !layers.contains(&layer) {
            layers.push(layer.clone());
        }
        let taken = |n: &str| cell.is_some_and(|c| c.labels().any(|(_, l)| l.text == n));
        Window {
            at: request.at,
            existing: request.existing,
            text: existing.map_or(String::new(), |l| l.text.clone()),
            layer,
            pin: existing.is_none_or(|l| l.pin),
            layers,
            on_wire,
            common: COMMON.into_iter().filter(|n| !taken(n)).collect(),
            key: (design, session.revision()),
            fresh: true,
        }
    }

    /// Whether the design is still the one the window was opened on.
    pub fn is_current(&self, session: &EditSession, design: u64) -> bool {
        self.key == (design, session.revision())
    }

    /// Writes the label into the design.
    pub fn apply(&self, session: &mut EditSession) -> Result<(), iclp_db::EditError> {
        session.put_label(
            self.existing,
            &self.layer,
            self.text.trim(),
            self.at,
            self.pin,
        )
    }

    /// The label being changed, if it isn't a new one.
    pub fn existing(&self) -> Option<LabelId> {
        self.existing
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<Choice> {
        let mut choice = None;
        let mut open = true;
        let title = match self.existing {
            None => "Name this wire",
            Some(_) => "Change this label",
        };
        egui::Window::new(title)
            .id(egui::Id::unique("label window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(300.0)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 90.0])
            .show(ctx, |ui| {
                let text = ui.add(
                    egui::TextEdit::singleline(&mut self.text)
                        .hint_text("for example VDD, A or carry")
                        .desired_width(f32::INFINITY),
                );
                let valid = Label::is_valid(self.text.trim());
                if std::mem::take(&mut self.fresh) {
                    text.request_focus();
                } else if text.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if valid {
                        choice = Some(Choice::Apply);
                    } else {
                        text.request_focus();
                    }
                }
                if self.existing.is_none() && !self.common.is_empty() {
                    ui.horizontal(|ui| {
                        for name in &self.common {
                            if ui.button(*name).clicked() {
                                self.text = (*name).to_owned();
                                choice = Some(Choice::Apply);
                            }
                        }
                    });
                }
                if !valid && !self.text.trim().is_empty() {
                    ui.small(
                        "Names can't have spaces, commas, quotes, semicolons or round brackets.",
                    );
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("On");
                    for l in &self.layers {
                        if ui.selectable_value(&mut self.layer, l.clone(), l).clicked() {
                            text.request_focus();
                        }
                    }
                });
                if !self.on_wire {
                    ui.small("Nothing is drawn here yet. A label only names a wire it sits on.");
                }
                let pin = ui.checkbox(&mut self.pin, "This is a pin").on_hover_text(
                    "Pins are where the outside world connects to the cell: its inputs, \
                     its outputs and its power. Untick this to name a wire inside the cell.",
                );
                // So that Enter still finishes.
                if pin.clicked() {
                    text.request_focus();
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let ok = if self.existing.is_none() {
                        "Add"
                    } else {
                        "Change"
                    };
                    if ui.add_enabled(valid, egui::Button::new(ok)).clicked() {
                        choice = Some(Choice::Apply);
                    }
                    if self.existing.is_some() && ui.button("Remove").clicked() {
                        choice = Some(Choice::Remove);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(Choice::Cancel);
                    }
                });
            });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(Choice::Cancel);
        }
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_db::Library;
    use iclp_geom::Rect;

    fn session() -> (EditSession, Technology) {
        let mut s = EditSession::open(Library::new("t", 1000), "metal1");
        let r = |x0, y0, x1, y1| Rect::new(x0, y0, x1, y1);
        s.replace_all(
            "draw",
            &[
                ("poly".into(), r(0, 0, 400, 400)),
                ("contact".into(), r(100, 100, 300, 300)),
                ("metal1".into(), r(0, 0, 400, 400)),
                ("metal2".into(), r(0, 0, 400, 400)),
                ("nwell".into(), r(0, 0, 9000, 9000)),
            ],
        );
        (s, iclp_tech::bundled("iclp-edu").unwrap())
    }

    fn window(s: &EditSession, t: &Technology, x: i64) -> Window {
        let at = Point::new(x, 200);
        Window::new(LabelRequest { at, existing: None }, s, t, 0)
    }

    #[test]
    fn offers_the_wires_under_the_pointer() {
        let (mut s, t) = session();
        let w = window(&s, &t, 200);
        assert!(w.on_wire);
        assert_eq!(w.layers, ["metal2", "metal1", "poly"]);
        assert_eq!(w.layer, "metal1", "the layer in use");
        s.set_active_layer("ndiff");
        assert_eq!(window(&s, &t, 200).layer, "metal2", "the top one");
        // Only the well is here, and a well is no wire.
        let w = window(&s, &t, 5000);
        assert!(!w.on_wire);
        assert_eq!(w.layer, "ndiff");
        s.set_active_layer("contact");
        assert_eq!(window(&s, &t, 5000).layer, "metal1");
    }

    #[test]
    fn labels_can_be_added_and_changed() {
        let (mut s, t) = session();
        let mut w = window(&s, &t, 200);
        w.text = " VDD ".into();
        w.apply(&mut s).unwrap();
        assert!(!w.is_current(&s, 0));
        let cell = s.library().cell(s.cell()).unwrap();
        let (id, l) = cell.labels().next().unwrap();
        assert!(l.text == "VDD" && l.pin);

        let request = LabelRequest {
            at: l.at,
            existing: Some(id),
        };
        let mut w = Window::new(request, &s, &t, 0);
        assert_eq!((w.text.as_str(), w.layer.as_str()), ("VDD", "metal1"));
        assert!(!w.common.contains(&"VDD") && w.common.contains(&"GND"));
        w.pin = false;
        w.apply(&mut s).unwrap();
        let cell = s.library().cell(s.cell()).unwrap();
        assert_eq!(cell.labels().count(), 1);
        assert!(!cell.label(id).unwrap().pin);

        w.text = "two words".into();
        assert!(w.apply(&mut s).is_err());
    }
}
