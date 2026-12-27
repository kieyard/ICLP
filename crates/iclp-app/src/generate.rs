// SPDX-License-Identifier: GPL-2.0-or-later
//! The panel that draws transistors, contacts and taps from a few numbers, and
//! changes ones that are already placed.

use eframe::egui::{self, DragValue, RichText};
use iclp_db::InstanceId;
use iclp_edit::{EditSession, Stamp, Tool};
use iclp_gen::{MOST, Part, lower_layers};
use iclp_geom::Coord;
use iclp_tech::{Channel, Technology};

/// The forms, and what is typed in them.
#[derive(Default)]
pub struct Generate {
    /// Every kind of part in the technology, with the last numbers typed.
    parts: Vec<(String, Part)>,
    /// Which of them is being placed.
    chosen: usize,
    /// The technology they are for.
    tech: String,
    /// Changes to a placed part that haven't been made yet.
    change: Option<Change>,
}

struct Change {
    /// The design and its revision, the part, and what it is now.
    of: ((u64, u64), InstanceId, Part),
    part: Part,
}

/// Everything that can be drawn in a technology, starting with a handy size.
fn parts(tech: &Technology) -> Vec<(String, Part)> {
    let mut out = Vec::new();
    for d in &tech.devices {
        let (w, l) = iclp_gen::smallest(tech, &d.name).unwrap_or((0, 0));
        let part = Part::Transistor {
            device: d.name.clone(),
            width: 2 * w,
            length: l,
            fingers: 1,
        };
        out.push((title(&part, tech), part));
    }
    for c in &tech.connections {
        let via = tech.layer_name(c.via);
        // Poly is what a block of contacts is wanted on most, as transistors
        // come with their own.
        if let Some(on) = lower_layers(tech, via).last() {
            let part = Part::Holes {
                via: via.to_owned(),
                on: (*on).to_owned(),
                columns: 1,
                rows: 1,
            };
            out.push((title(&part, tech), part));
        }
    }
    for d in tech.devices.iter().filter(|d| d.tap.is_some()) {
        let part = Part::Tap {
            device: d.name.clone(),
            columns: 1,
            rows: 1,
        };
        // Kinds of transistor in the same silicon have the same taps.
        let title = title(&part, tech);
        if out.iter().all(|(t, _)| *t != title) {
            out.push((title, part));
        }
    }
    out
}

pub fn title(part: &Part, tech: &Technology) -> String {
    let find = |name: &str| tech.devices.iter().find(|d| d.name == name);
    match part {
        Part::Transistor { device, .. } => {
            let channel = |d: &str| find(d).map(|d| d.channel);
            let name = match channel(device) {
                Some(Channel::N) => "NMOS transistor",
                Some(Channel::P) => "PMOS transistor",
                None => return format!("{device} transistor"),
            };
            let same = |d: &&iclp_tech::Device| Some(d.channel) == channel(device);
            match tech.devices.iter().filter(same).count() {
                1 => name.into(),
                _ => format!("{name} ({device})"),
            }
        }
        Part::Holes { via, .. } if via.starts_with("via") => format!("Vias ({via})"),
        Part::Holes { via, .. } if via == "contact" => "Contacts".into(),
        Part::Holes { via, .. } if via.contains("con") => format!("Contacts ({via})"),
        Part::Holes { via, .. } => via.clone(),
        Part::Tap { device, .. } => {
            let what = match find(device).and_then(|d| d.well) {
                Some(_) => "Well tap",
                None => "Wafer tap",
            };
            let supply = find(device).map_or("?", |d| &d.body);
            // Transistors for a higher voltage have taps of their own.
            match thick(part, tech) {
                true => format!("{what} (for {supply}, thick glass)"),
                false => format!("{what} (for {supply})"),
            }
        }
    }
}

/// Whether a tap is for transistors with thicker glass than others have.
fn thick(tap: &Part, tech: &Technology) -> bool {
    let Part::Tap { device, .. } = tap else {
        return false;
    };
    let glass = |d: &iclp_tech::Device| d.model.get("tox").copied();
    let of = |name: &str| tech.devices.iter().find(|d| d.name == name).and_then(glass);
    let thinnest = tech
        .devices
        .iter()
        .filter_map(glass)
        .fold(f64::MAX, f64::min);
    of(device).is_some_and(|t| t > 1.3 * thinnest)
}

fn hint(part: &Part, tech: &Technology) -> String {
    match part {
        Part::Transistor { .. } => {
            "W is how wide the diffusion is, and L how long the channel is. Several fingers \
             share the work, wired together as one wide transistor."
                .into()
        }
        Part::Holes { on, .. } => {
            format!("Joins {on} to the layer of wires above. More holes carry more current.")
        }
        Part::Tap { device, .. } => {
            let d = tech.devices.iter().find(|d| d.name == *device);
            let supply = d.map_or("the supply", |d| &d.body);
            let what = match d.and_then(|d| d.well) {
                Some(_) => "n-well",
                None => "wafer",
            };
            format!("Joins the {what} to {supply}. Wire its metal to {supply}.")
        }
    }
}

/// A part ready to be placed, or why it can't be made.
pub fn stamp(part: &Part, tech: &Technology) -> Result<Stamp, String> {
    Ok(Stamp {
        name: part.cell_name(),
        generated: part.record(),
        shapes: part.draw(tech)?,
    })
}

pub fn length(ui: &mut egui::Ui, tech: &Technology, label: &str, tip: &str, value: &mut Coord) {
    let unit = f64::from(tech.dbu_per_micron);
    let lambda = tech.lambda.filter(|l| *l > 0);
    // Half a lambda is as fine as anyone needs.
    let step = lambda.map_or(tech.grid.unwrap_or(1), |l| (l / 2).max(1));
    ui.label(label).on_hover_text(tip);
    ui.horizontal(|ui| {
        let mut microns = *value as f64 / unit;
        let speed = lambda.map_or(0.01, |l| l as f64 / unit / 10.0);
        let drag = DragValue::new(&mut microns)
            .speed(speed)
            .range(0.0..=100.0)
            .max_decimals(3)
            .suffix(" µm");
        if ui.add(drag).on_hover_text(tip).changed() {
            *value = (microns * unit / step as f64).round() as Coord * step;
        }
        if let Some(l) = lambda {
            let text = format!("{}λ", *value as f64 / l as f64);
            ui.label(RichText::new(text).weak());
        }
    });
    ui.end_row();
}

fn number(ui: &mut egui::Ui, label: &str, value: &mut u32) {
    ui.label(label);
    ui.add(DragValue::new(value).speed(0.05).range(1..=MOST));
    ui.end_row();
}

fn fields(ui: &mut egui::Ui, tech: &Technology, part: &mut Part) {
    egui::Grid::new("generate fields")
        .num_columns(2)
        .show(ui, |ui| match part {
            Part::Transistor {
                width,
                length: l,
                fingers,
                ..
            } => {
                // The same however many there are, so the form stays put.
                let label = "W per finger";
                length(
                    ui,
                    tech,
                    label,
                    "Width: a wider transistor is stronger",
                    width,
                );
                length(ui, tech, "L", "Length: a shorter channel is faster", l);
                number(ui, "Fingers", fingers);
                ui.label("W in total");
                let total = *width * Coord::from(*fingers);
                ui.label(format!("{} µm", tech.to_microns(total)));
                ui.end_row();
            }
            Part::Holes {
                via,
                on,
                columns,
                rows,
            } => {
                let layers = lower_layers(tech, via);
                if layers.len() > 1 {
                    ui.label("On");
                    ui.horizontal(|ui| {
                        for l in layers {
                            ui.selectable_value(on, l.to_owned(), l);
                        }
                    });
                    ui.end_row();
                }
                number(ui, "Columns", columns);
                number(ui, "Rows", rows);
            }
            Part::Tap { columns, rows, .. } => {
                number(ui, "Columns", columns);
                number(ui, "Rows", rows);
            }
        });
}

fn problem(ui: &mut egui::Ui, why: &str) {
    ui.colored_label(ui.visuals().error_fg_color, why);
}

impl Generate {
    /// Shows the form for placing a part or, if one is selected, for changing
    /// it. `design` is the number of the open design.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        tech: &Technology,
        design: u64,
    ) {
        if session.tool() == Tool::Place {
            self.change = None;
            self.place_panel(ui, session, tech);
            ui.separator();
        } else if session.selected_part().is_some() {
            self.change_panel(ui, session, tech, design);
            ui.separator();
        } else {
            self.change = None;
        }
    }

    fn place_panel(&mut self, ui: &mut egui::Ui, session: &mut EditSession, tech: &Technology) {
        if self.tech != tech.name {
            self.parts = parts(tech);
            self.tech.clone_from(&tech.name);
            self.chosen = 0;
        }
        let Some((title, _)) = self.parts.get(self.chosen) else {
            ui.label("This technology doesn't say how its transistors are made.");
            return;
        };
        egui::ComboBox::from_id_salt("part to generate")
            .selected_text(title)
            .width(ui.available_width() - 10.0)
            .show_ui(ui, |ui| {
                for (i, (title, _)) in self.parts.iter().enumerate() {
                    ui.selectable_value(&mut self.chosen, i, title);
                }
            });
        let part = &mut self.parts[self.chosen].1;
        ui.label(RichText::new(hint(part, tech)).small().weak());
        fields(ui, tech, part);
        match stamp(part, tech) {
            Ok(s) => {
                session.set_stamp(Some(s));
                ui.label("Click on the canvas to place it.");
            }
            Err(why) => {
                session.set_stamp(None);
                problem(ui, &why);
            }
        }
    }

    fn change_panel(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        tech: &Technology,
        design: u64,
    ) {
        let Some((id, record)) = session.selected_part() else {
            return;
        };
        let known = Part::from_record(record);
        let mut result = Ok(());
        match known {
            None => {
                ui.strong("Generated part");
                ui.label(
                    "This was made by a generator that this version of ICLP doesn't have, so \
                     its numbers can't be changed.",
                );
            }
            Some(now) => {
                let of = ((design, session.revision()), id, now.clone());
                if self.change.as_ref().is_none_or(|c| c.of != of) {
                    let part = now.clone();
                    self.change = Some(Change { of, part });
                }
                let Some(Change { part, .. }) = &mut self.change else {
                    return;
                };
                ui.strong(title(part, tech));
                fields(ui, tech, part);
                let made = stamp(part, tech);
                if let Err(why) = &made {
                    problem(ui, why);
                }
                let ready = made.ok().filter(|_| *part != now);
                let button = ui.add_enabled(ready.is_some(), egui::Button::new("Change it"));
                if button.clicked()
                    && let Some(s) = ready
                {
                    result = session.change_part(id, &s);
                }
            }
        }
        let tip = "Swap it for ordinary shapes that you can edit one by one. Its numbers can't \
                   be changed after that";
        if ui.button("Turn into shapes").on_hover_text(tip).clicked() {
            result = session.take_apart(id);
        }
        if let Err(e) = result {
            problem(ui, &e.to_string());
        }
    }
}

/// Says which cells can't be changed by their numbers any more.
pub fn warnings(lib: &iclp_db::Library) -> Vec<String> {
    let unknown = |c: &iclp_db::Cell| {
        // Those of scripts are looked for when one is selected.
        c.generated().is_some_and(|g| {
            Part::from_record(g).is_none() && !g.generator.starts_with(crate::own::PREFIX)
        })
    };
    let names: Vec<&str> = lib
        .cells()
        .filter(|(_, c)| unknown(c))
        .map(|(_, c)| c.name())
        .collect();
    if names.is_empty() {
        return Vec::new();
    }
    vec![format!(
        "Made by a generator that this version of ICLP doesn't have: {}. You can use them, but \
         not change their numbers.",
        names.join(", ")
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_db::Library;

    #[test]
    fn everything_on_offer_can_be_drawn_straight_away() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let all = parts(&tech);
        let titles: Vec<&str> = all.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(
            titles,
            [
                "NMOS transistor",
                "PMOS transistor",
                "Contacts",
                "Vias (via1)",
                "Wafer tap (for GND)",
                "Well tap (for VDD)",
            ]
        );
        for (title, part) in &all {
            assert!(stamp(part, &tech).is_ok(), "{title}");
        }
    }

    #[test]
    fn sky130_says_which_transistor_is_which() {
        let tech = iclp_tech::bundled("sky130").unwrap();
        let all = parts(&tech);
        let titles: Vec<&str> = all.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(
            titles,
            [
                "NMOS transistor",
                "PMOS transistor (pfet_01v8)",
                "PMOS transistor (pfet_01v8_hvt)",
                "Contacts (licon1)",
                "Contacts (mcon)",
                "Vias (via)",
                "Vias (via2)",
                "Vias (via3)",
                "Vias (via4)",
                "Wafer tap (for GND)",
                "Well tap (for VDD)",
            ]
        );
        for (title, part) in &all {
            assert!(stamp(part, &tech).is_ok(), "{title}");
        }
    }

    #[test]
    fn gf180mcu_has_taps_for_both_voltages() {
        let tech = iclp_tech::bundled("gf180mcu").unwrap();
        let all = parts(&tech);
        let titles: Vec<&str> = all.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(
            titles,
            [
                "NMOS transistor (nfet_03v3)",
                "PMOS transistor (pfet_03v3)",
                "NMOS transistor (nfet_06v0)",
                "PMOS transistor (pfet_06v0)",
                "Contacts",
                "Vias (via1)",
                "Vias (via2)",
                "Vias (via3)",
                "Vias (via4)",
                "Wafer tap (for GND)",
                "Well tap (for VDD)",
                "Wafer tap (for GND, thick glass)",
                "Well tap (for VDD, thick glass)",
            ]
        );
        for (title, part) in &all {
            assert!(stamp(part, &tech).is_ok(), "{title}");
        }
    }

    #[test]
    fn a_design_from_a_newer_iclp_opens_with_a_warning() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let s = stamp(&parts(&tech)[0].1, &tech).unwrap();
        let mut session = EditSession::open(Library::new("t", 1000), "metal1");
        session.set_tool(Tool::Place);
        session.set_stamp(Some(s.clone()));
        let click = |session: &mut EditSession, x: f64| {
            let none = iclp_edit::Modifiers::NONE;
            session.pointer(iclp_edit::Pointer::Up, [x, 0.0], none);
        };
        click(&mut session, 0.0);
        assert!(warnings(session.library()).is_empty());
        let mut newer = s;
        newer.name = "ring".into();
        newer.generated.generator = "ring".into();
        session.set_stamp(Some(newer));
        click(&mut session, 5000.0);
        let [warning] = &warnings(session.library())[..] else {
            panic!("there should be a warning");
        };
        assert!(warning.contains("have: ring."), "{warning}");
    }
}
