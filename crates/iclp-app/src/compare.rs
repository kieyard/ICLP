// SPDX-License-Identifier: GPL-2.0-or-later
//! Compares the open cell with the circuit it should be, which chip designers
//! call LVS: layout versus schematic.

use crate::checker::Key;
use crate::nets::Highlight;
use eframe::egui::{self, Color32, RichText};
use iclp_db::{CellId, Library};
use iclp_extract::{Circuit, Comparison, Difference, KNOWN, Known, Netlist, Wanted as About};
use iclp_geom::{Rect, Region};
use iclp_tech::Technology;
use std::collections::BTreeMap;

/// The most differences listed at once.
const MOST_SHOWN: usize = 50;

/// What the list calls the schematic of the open cell.
const OWN: &str = "The schematic of this cell";

/// What the cell should be.
struct Wanted {
    /// The name of a ready-made circuit, if it is one.
    known: Option<&'static str>,
    /// Whether it is the schematic of the open cell, which has no text.
    own: bool,
    title: String,
    /// The subcircuit to take. If there is none, the one with the name of the
    /// open cell, or else the outermost one.
    subcircuit: Option<String>,
    text: String,
}

/// What the user asked for in the panel.
#[derive(Debug, Default, PartialEq)]
pub struct Actions {
    /// Open a netlist from a file.
    pub open: bool,
    /// Bring this area into view.
    pub reveal: Option<Rect>,
}

/// The comparison and what is picked from it.
#[derive(Default)]
pub struct Compare {
    pub on: bool,
    wanted: Option<Wanted>,
    /// The result, and the state of the design it belongs to.
    result: Option<(Key, Result<Comparison, String>)>,
    /// The name of the subcircuit it was compared with.
    with: String,
    chosen: Option<usize>,
    highlight: Option<Highlight>,
}

impl Compare {
    /// Chooses what the cell should be.
    pub fn set(&mut self, title: &str, subcircuit: Option<&str>, text: &str) {
        self.wanted = Some(Wanted {
            known: None,
            own: false,
            title: title.into(),
            subcircuit: subcircuit.map(Into::into),
            text: text.into(),
        });
        self.result = None;
        self.unpick();
    }

    /// Chooses the schematic of the open cell.
    pub fn set_own(&mut self) {
        self.set(OWN, None, "");
        self.wanted.iter_mut().for_each(|w| w.own = true);
    }

    /// Whether anything was chosen yet.
    pub fn is_set(&self) -> bool {
        self.wanted.is_some()
    }

    /// Chooses a ready-made circuit.
    pub fn set_known(&mut self, circuit: &'static Known) {
        if self.wanted.as_ref().and_then(|w| w.known) != Some(circuit.name) {
            self.set(circuit.title, Some(circuit.name), circuit.text);
            self.wanted
                .iter_mut()
                .for_each(|w| w.known = Some(circuit.name));
        }
    }

    /// The ready-made circuit that the design is compared with, and how many
    /// differences there are.
    pub fn found(&self, now: Key) -> Option<(&'static str, usize)> {
        let known = self.wanted.as_ref()?.known?;
        let (key, result) = self.result.as_ref()?;
        let result = result.as_ref().ok().filter(|_| self.on && *key == now)?;
        Some((known, result.differences.len()))
    }

    /// How many differences there are, if it could be compared.
    #[cfg(test)]
    pub fn count(&self) -> Option<usize> {
        let (_, result) = self.result.as_ref()?;
        result.as_ref().ok().map(|r| r.differences.len())
    }

    /// Turns the light on the chosen difference off.
    pub fn unpick(&mut self) {
        self.chosen = None;
        self.highlight = None;
    }

    /// What the chosen difference is about in the schematic of the cell.
    pub fn in_schematic(&self) -> Option<&About> {
        let own = self.on && self.wanted.as_ref()?.own;
        own.then(|| Some(&self.picked()?.wanted))?
    }

    pub fn highlight(&self) -> Option<&Highlight> {
        self.highlight.as_ref().filter(|_| self.on)
    }

    /// Compares the circuit as it is now, unless that is already done. `cell`
    /// is the open cell.
    pub fn refresh(
        &mut self,
        now: Key,
        (lib, cell): (&Library, CellId),
        circuit: &Circuit,
        tech: &Technology,
    ) {
        let Some(wanted) = &self.wanted else { return };
        if !self.on || self.result.as_ref().is_some_and(|r| r.0 == now) {
            return;
        }
        let title = self.picked().map(|d| d.title.clone());
        let subcircuit = wanted
            .subcircuit
            .as_deref()
            .unwrap_or_else(|| lib.cell(cell).map_or("", |c| c.name()));
        let read = match wanted.own {
            false => Netlist::from_spice(&wanted.text, Some(subcircuit), tech),
            true => iclp_schematic::circuit(lib, cell, tech).map(|d| d.netlist),
        };
        let result = read.map(|n| {
            self.with.clone_from(&n.name);
            iclp_extract::compare(circuit, &n, tech)
        });
        // The same difference stays chosen while the user works on it.
        let again = result.as_ref().ok().and_then(|r| {
            let mut all = r.differences.iter();
            all.position(|d| Some(&d.title) == title.as_ref())
        });
        self.result = Some((now, result));
        self.pick(again, circuit, tech);
    }

    fn picked(&self) -> Option<&Difference> {
        let (_, result) = self.result.as_ref()?;
        result.as_ref().ok()?.differences.get(self.chosen?)
    }

    fn pick(&mut self, index: Option<usize>, circuit: &Circuit, tech: &Technology) {
        self.chosen = index;
        self.highlight = self.picked().map(|d| light(d, circuit, tech));
    }

    /// The panel beside the canvas.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        circuit: Option<&Circuit>,
        tech: &Technology,
        too_big: bool,
    ) -> Actions {
        let mut actions = Actions::default();
        if !self.on {
            return actions;
        }
        ui.strong("Compare");
        let hint = "Is this the circuit you meant to draw? Choose what it should be.";
        ui.label(RichText::new(hint).small().weak());
        let title = self.wanted.as_ref().map_or("Choose\u{2026}", |w| &w.title);
        let mut set = None;
        let mut own = false;
        egui::ComboBox::from_id_salt("wanted circuit")
            .selected_text(title)
            .width(ui.available_width() - 10.0)
            // Room for the whole list.
            .height(400.0)
            .show_ui(ui, |ui| {
                for k in KNOWN {
                    if ui.selectable_label(title == k.title, k.title).clicked() {
                        set = Some(k);
                    }
                }
                ui.separator();
                own = ui.selectable_label(title == OWN, OWN).clicked();
                let open = ui.selectable_label(false, "From a SPICE netlist\u{2026}");
                actions.open = open.clicked();
            });
        if let Some(known) = set {
            self.set_known(known);
        }
        if own {
            self.set_own();
        }
        let own = self.wanted.as_ref().is_some_and(|w| w.own);
        if too_big {
            ui.label("This design has too many shapes to compare.");
        } else if let (Some(circuit), Some((_, result))) = (circuit, &self.result) {
            match result {
                Err(why) => {
                    let what = if own {
                        "The schematic can't be compared"
                    } else {
                        "This netlist can't be read"
                    };
                    ui.colored_label(bad(ui), format!("{what}: {why}."));
                }
                Ok(result) => {
                    if self
                        .wanted
                        .as_ref()
                        .is_some_and(|w| !w.own && w.subcircuit.is_none())
                    {
                        let note = format!("Compared with {} in this file", self.with);
                        ui.label(RichText::new(note).small().weak());
                    }
                    if let Some(index) = show(ui, result, self.chosen, own) {
                        let index = Some(index).filter(|i| self.chosen != Some(*i));
                        self.pick(index, circuit, tech);
                        actions.reveal = self.highlight.as_ref().and_then(area);
                    }
                }
            }
        }
        ui.separator();
        actions
    }
}

fn bad(ui: &egui::Ui) -> Color32 {
    match ui.visuals().dark_mode {
        true => Color32::from_rgb(255, 120, 120),
        false => Color32::from_rgb(180, 0, 30),
    }
}

fn good(ui: &egui::Ui) -> Color32 {
    match ui.visuals().dark_mode {
        true => Color32::from_rgb(110, 210, 130),
        false => Color32::from_rgb(0, 110, 40),
    }
}

/// Lists the differences. Returns one that was clicked.
fn show(ui: &mut egui::Ui, result: &Comparison, chosen: Option<usize>, own: bool) -> Option<usize> {
    match result.differences.len() {
        0 => ui.colored_label(good(ui), "It is the same circuit."),
        1 => ui.colored_label(bad(ui), "1 difference"),
        n => ui.colored_label(bad(ui), format!("{n} differences")),
    };
    egui::Grid::new("transistor counts")
        .num_columns(3)
        .spacing([16.0, 2.0])
        .show(ui, |ui| {
            for text in ["", "Layout", if own { "Schematic" } else { "Netlist" }] {
                ui.label(RichText::new(text).weak());
            }
            ui.end_row();
            for (kind, mine, theirs) in &result.counts {
                ui.label(kind);
                ui.label(mine.to_string());
                ui.label(theirs.to_string());
                ui.end_row();
            }
        });
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("differences")
        .max_height(ui.available_height() * 0.6)
        .show(ui, |ui| {
            for (i, d) in result.differences.iter().take(MOST_SHOWN).enumerate() {
                let button = egui::Button::selectable(chosen == Some(i), &d.title)
                    .wrap()
                    .min_size(egui::vec2(ui.available_width(), 0.0));
                if ui.add(button).clicked() {
                    clicked = Some(i);
                }
                if chosen == Some(i) {
                    ui.label(&d.advice);
                }
            }
            if result.differences.len() > MOST_SHOWN {
                let more = result.differences.len() - MOST_SHOWN;
                ui.label(format!("\u{2026}and {more} more."));
            }
            for note in &result.notes {
                ui.label(RichText::new(note).small().weak());
            }
        });
    clicked
}

/// What to light up for a difference.
fn light(d: &Difference, circuit: &Circuit, tech: &Technology) -> Highlight {
    let mut layers: BTreeMap<_, Vec<Rect>> = BTreeMap::new();
    for net in &d.nets {
        for (l, region) in circuit.nets.regions(*net) {
            layers.entry(l).or_default().extend(region.rects());
        }
    }
    for t in d.transistors.iter().map(|t| &circuit.transistors[*t]) {
        let gate = tech.devices[t.device].gate;
        layers.entry(gate).or_default().extend(t.channel.rects());
    }
    let layers = layers
        .into_iter()
        .map(|(l, rects)| (tech.layer_name(l).to_owned(), Region::from_rects(rects)));
    Highlight {
        title: d.title.clone(),
        layers: layers.collect(),
        route: d
            .labels
            .map_or(Vec::new(), |(a, b)| circuit.nets.route(a, b)),
    }
}

/// The area that is lit up.
fn area(light: &Highlight) -> Option<Rect> {
    let areas = light.layers.iter().filter_map(|(_, r)| r.bbox());
    areas.reduce(|a, b| a.union_bbox(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_difference_stays_chosen_and_lights_up() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/nand2.iclp");
        let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
        let cell = lib.top_cells()[0];
        let c = iclp_extract::circuit(&lib, cell, &tech);
        let key = |revision| Key {
            design: 1,
            revision,
            cell,
        };
        let count = |p: &Compare| match &p.result {
            Some((_, Ok(r))) => r.differences.len(),
            _ => panic!("no result"),
        };
        let mut p = Compare {
            on: true,
            ..Compare::default()
        };
        p.refresh(key(0), (&lib, cell), &c, &tech);
        assert!(p.result.is_none(), "nothing to compare with yet");
        for k in KNOWN {
            p.set_known(k);
            assert_eq!(p.found(key(0)), None);
            p.refresh(key(0), (&lib, cell), &c, &tech);
            assert_eq!(count(&p) == 0, k.name == "nand2", "{}", k.name);
            assert_eq!(p.found(key(0)), Some((k.name, count(&p))));
        }

        let nand = Known::find("nand2").unwrap();
        p.set(
            nand.title,
            None,
            &nand.text.replace("MP2 Y   B VDD VDD pmos\n", ""),
        );
        p.refresh(key(0), (&lib, cell), &c, &tech);
        assert_eq!((count(&p), p.highlight()), (1, None));
        p.pick(Some(0), &c, &tech);
        assert_eq!(p.highlight().unwrap().layers[0].0, "poly");
        assert!(area(p.highlight().unwrap()).is_some());
        p.refresh(key(1), (&lib, cell), &c, &tech);
        assert!(p.highlight().is_some());

        p.set("mine", None, "nonsense");
        p.refresh(key(1), (&lib, cell), &c, &tech);
        assert!(matches!(p.result, Some((_, Err(_)))) && p.highlight().is_none());

        p.set_own();
        p.refresh(key(1), (&lib, cell), &c, &tech);
        assert_eq!(count(&p), 0);
        // Two transistors that have nothing to do with it.
        let lone = |device: &str, x| iclp_db::SchematicPart {
            symbol: iclp_db::Symbol::Transistor {
                device: device.into(),
                width: 800,
                length: 200,
            },
            place: iclp_geom::Transform::translate(x, 0),
        };
        let s = iclp_db::Schematic {
            parts: vec![lone("nmos", 0), lone("pmos", 9)],
            wires: Vec::new(),
        };
        let mut doc = iclp_db::Document::new(lib.clone());
        let mut ed = doc.edit("draw");
        ed.set_schematic(cell, Some(s)).unwrap();
        ed.commit();
        p.refresh(key(2), (doc.library(), cell), &c, &tech);
        assert!(count(&p) > 0);
    }
}
