// SPDX-License-Identifier: GPL-2.0-or-later
//! Lights up everything joined to a wire, lists what is odd about the wires'
//! names, and points out the transistors.

use crate::checker::Key;
use eframe::egui::{self, RichText};
use iclp_db::Library;
use iclp_extract::{Circuit, Nets, Problem, Transistor};
use iclp_geom::{Point, Rect, Region};
use iclp_tech::Technology;
use std::collections::BTreeMap;

/// The most problems with names listed at once.
const MOST_SHOWN: usize = 50;

/// What to light up on the canvas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Highlight {
    /// What it is, for a caption.
    pub title: String,
    /// The area it covers on each layer, by name, from the bottom one up.
    pub layers: Vec<(String, Region)>,
    /// The way from one label to another, or a single place to point at.
    pub route: Vec<Point>,
}

/// What the user asked to see. It is looked up again after every change, so
/// the light follows the drawing.
#[derive(Debug, Clone, PartialEq)]
enum Shown {
    /// The net at a place on a layer.
    Wire(iclp_tech::LayerIndex, Point),
    /// A problem with names, by its names.
    Problem(ProblemKey),
}

/// Recognises a problem after a change, when nets have new numbers.
#[derive(Debug, Clone, PartialEq)]
enum ProblemKey {
    Joined(String, String),
    Apart(String),
    Stray(String, Point),
}

fn key_of(problem: &Problem, nets: &Nets) -> ProblemKey {
    let label = |id| {
        nets.label(id)
            .map_or((String::new(), Point::new(0, 0)), |l| {
                (l.text.clone(), l.at)
            })
    };
    match problem {
        Problem::Joined { a, b, .. } => ProblemKey::Joined(label(*a).0, label(*b).0),
        Problem::Apart { name, .. } => ProblemKey::Apart(name.clone()),
        Problem::Stray(id) => {
            let (name, at) = label(*id);
            ProblemKey::Stray(name, at)
        }
    }
}

/// The nets of the open cell and what is lit up.
#[derive(Default)]
pub struct NetView {
    /// Point out the transistors.
    pub transistors: bool,
    /// The circuit, and the state of the design it belongs to.
    found: Option<(Key, Circuit, Vec<Problem>)>,
    /// The transistor picked from the list.
    picked: Option<usize>,
    shown: Option<Shown>,
    highlight: Option<Highlight>,
}

impl NetView {
    /// Turns the light off.
    pub fn clear(&mut self) {
        self.shown = None;
        self.highlight = None;
    }

    /// True if something is lit up.
    pub fn is_on(&self) -> bool {
        self.shown.is_some()
    }

    pub fn highlight(&self) -> Option<&Highlight> {
        self.highlight.as_ref()
    }

    /// Forgets the nets if the design isn't in the state they were found in.
    pub fn forget_old(&mut self, now: Key) {
        if self.found.as_ref().is_some_and(|f| f.0 != now) {
            self.found = None;
            self.picked = None;
            self.clear();
        }
    }

    /// Finds the nets as they are now, unless that is already done, and moves
    /// the light with them.
    pub fn refresh(&mut self, now: Key, lib: &Library, tech: &Technology) {
        let old = self.found.as_ref().map(|f| f.0);
        if old == Some(now) {
            return;
        }
        let circuit = iclp_extract::circuit(lib, now.cell, tech);
        let problems = circuit.nets.problems();
        self.found = Some((now, circuit, problems));
        self.picked = None;
        if old.is_none_or(|k| (k.design, k.cell) != (now.design, now.cell)) {
            self.clear();
        }
        self.light(tech);
    }

    /// Lights up the net at `p`. Where several cross, each click in the same
    /// place takes the next one down. Clicking nothing turns the light off.
    pub fn click(
        &mut self,
        p: Point,
        tolerance: i64,
        tech: &Technology,
        hidden: &dyn Fn(&str) -> bool,
    ) {
        let Some((_, Circuit { nets, .. }, _)) = &self.found else {
            return;
        };
        let mut here = Vec::new();
        for l in (0..tech.layers.len()).rev().map(iclp_tech::LayerIndex) {
            if !hidden(tech.layer_name(l))
                && let Some(net) = nets.at_on(l, p)
                && !here.iter().any(|(_, n)| *n == net)
            {
                here.push((l, net));
            }
        }
        let near = |q: Point| (p.x - q.x).abs().max((p.y - q.y).abs()) <= tolerance;
        let last = match &self.shown {
            Some(Shown::Wire(l, q)) if near(*q) => nets.at_on(*l, *q),
            _ => None,
        };
        let next = match here.iter().position(|(_, n)| Some(*n) == last) {
            Some(i) => here.get((i + 1) % here.len()),
            None => here.first(),
        };
        self.shown = next.map(|(l, _)| Shown::Wire(*l, p));
        self.light(tech);
    }

    /// Lights up the net at a place on one layer.
    pub fn light_up(&mut self, layer: iclp_tech::LayerIndex, p: Point, tech: &Technology) {
        self.shown = Some(Shown::Wire(layer, p));
        self.light(tech);
    }

    /// Lights up what a problem is about, and returns where it is.
    fn select(&mut self, index: usize, tech: &Technology) -> Option<Rect> {
        let (_, Circuit { nets, .. }, problems) = self.found.as_ref()?;
        self.shown = Some(Shown::Problem(key_of(problems.get(index)?, nets)));
        self.light(tech);
        let light = self.highlight.as_ref()?;
        let around = |p: &Point| Rect::new(p.x, p.y, p.x, p.y);
        let areas = light.layers.iter().filter_map(|(_, r)| r.bbox());
        match light.route.is_empty() {
            true => areas.reduce(|a, b| a.union_bbox(&b)),
            false => {
                let points = light.route.iter().map(around);
                points.reduce(|a, b| a.union_bbox(&b))
            }
        }
    }

    /// Works out what to draw. If what was shown has gone, the light goes off.
    fn light(&mut self, tech: &Technology) {
        self.highlight = self.shown.as_ref().and_then(|shown| {
            let (_, Circuit { nets, .. }, problems) = self.found.as_ref()?;
            let (title, lit, route) = match shown {
                Shown::Wire(l, p) => {
                    let net = nets.at_on(*l, *p)?;
                    let names = &nets.net(net)?.names;
                    let title = match names.len() {
                        0 => "A wire with no name".to_owned(),
                        1 => format!("Wire {}", names[0]),
                        _ => format!("One wire with several names: {}", names.join(", ")),
                    };
                    (title, vec![net], Vec::new())
                }
                Shown::Problem(key) => {
                    let p = problems.iter().find(|p| key_of(p, nets) == *key)?;
                    let (lit, route) = match p {
                        Problem::Joined { net, a, b } => (vec![*net], nets.route(*a, *b)),
                        Problem::Apart { nets, .. } => (nets.clone(), Vec::new()),
                        Problem::Stray(id) => (Vec::new(), vec![nets.label(*id)?.at]),
                    };
                    (p.title(nets), lit, route)
                }
            };
            let mut layers: BTreeMap<_, Vec<Rect>> = BTreeMap::new();
            for net in lit {
                for (l, region) in nets.regions(net) {
                    layers.entry(l).or_default().extend(region.rects());
                }
            }
            let layers = layers
                .into_iter()
                .map(|(l, rects)| (tech.layer_name(l).to_owned(), Region::from_rects(rects)));
            Some(Highlight {
                title,
                layers: layers.collect(),
                route,
            })
        });
        if self.highlight.is_none() {
            self.shown = None;
        }
    }

    /// Lists the problems with names, if there are any. Returns the area to
    /// bring into view when one is clicked.
    pub fn panel(&mut self, ui: &mut egui::Ui, tech: &Technology) -> Option<Rect> {
        let (_, Circuit { nets, .. }, problems) = self.found.as_ref()?;
        if problems.is_empty() {
            return None;
        }
        ui.strong("Wire names");
        let chosen = match &self.shown {
            Some(Shown::Problem(k)) => problems.iter().position(|p| key_of(p, nets) == *k),
            _ => None,
        };
        let mut clicked = None;
        for (i, p) in problems.iter().take(MOST_SHOWN).enumerate() {
            let mut text = RichText::new(p.title(nets));
            if matches!(p, Problem::Joined { .. }) && chosen != Some(i) {
                text = text.color(ui.visuals().error_fg_color);
            }
            let button = egui::Button::selectable(chosen == Some(i), text)
                .wrap()
                .min_size(egui::vec2(ui.available_width(), 0.0));
            if ui.add(button).clicked() {
                clicked = Some(i);
            }
            if chosen == Some(i) {
                ui.label(p.explain());
            }
        }
        if problems.len() > MOST_SHOWN {
            ui.label(format!("…and {} more.", problems.len() - MOST_SHOWN));
        }
        if !nets.unchecked.is_empty() {
            let names: Vec<&str> = nets.unchecked.iter().map(|l| tech.layer_name(*l)).collect();
            let note = format!(
                "Layers with diagonal edges can't be followed yet, so wires on them may \
                 look separate: {}",
                names.join(", ")
            );
            ui.label(RichText::new(note).small().weak());
        }
        ui.separator();
        let clicked = clicked?;
        if chosen == Some(clicked) {
            self.clear();
            return None;
        }
        self.select(clicked, tech)
    }
}

/// A length without the noise of binary fractions, in micrometres.
fn microns(dbu: f64, tech: &Technology) -> f64 {
    (dbu / f64::from(tech.dbu_per_micron) * 1e4).round() / 1e4
}

/// Everything about a transistor, in a few lines.
pub fn describe(t: &Transistor, nets: &Nets, tech: &Technology) -> String {
    let d = &tech.devices[t.device];
    let on = match d.channel {
        iclp_tech::Channel::N => 1,
        iclp_tech::Channel::P => 0,
    };
    let lambda = |dbu: f64| match tech.lambda {
        Some(l) => format!(" ({}λ)", (dbu / l as f64 * 100.0).round() / 100.0),
        None => String::new(),
    };
    format!(
        "{}: on when its gate is {on}\nWidth {} µm{}, length {} µm{}\nGate: {}\nJoins: {} and {}",
        d.name.to_uppercase(),
        microns(t.width, tech),
        lambda(t.width),
        microns(t.length, tech),
        lambda(t.length),
        nets.name(t.gate),
        nets.name(t.source),
        nets.name(t.drain),
    )
}

impl NetView {
    /// Whether anything is odd about the names of the wires.
    pub fn has_problems(&self) -> bool {
        self.found.as_ref().is_some_and(|f| !f.2.is_empty())
    }

    /// The circuit, if it has been worked out.
    pub fn circuit(&self) -> Option<&Circuit> {
        self.found.as_ref().map(|f| &f.1)
    }

    /// The number of the wire that is lit up, if it is one that was clicked.
    pub fn lit_wire(&self) -> Option<usize> {
        match (&self.shown, &self.found) {
            (Some(Shown::Wire(l, p)), Some((_, c, _))) => c.nets.at_on(*l, *p),
            _ => None,
        }
    }

    /// The transistor picked from the list.
    pub fn picked(&self) -> Option<usize> {
        self.picked
    }

    /// Lists the transistors. Returns the area to bring into view when one is
    /// clicked. `too_big` says that the design has too many shapes to follow.
    pub fn transistor_panel(
        &mut self,
        ui: &mut egui::Ui,
        tech: &Technology,
        too_big: bool,
    ) -> Option<Rect> {
        if !self.transistors {
            return None;
        }
        ui.strong("Transistors");
        if too_big {
            ui.label("This design has too many shapes to point them out.");
            ui.separator();
            return None;
        }
        let (_, circuit, _) = self.found.as_ref()?;
        let counts = circuit.counts(tech);
        let counts: Vec<String> = counts
            .iter()
            .map(|(name, n)| format!("{n} {}", name.to_uppercase()))
            .collect();
        ui.label(counts.join(", "));
        let mut clicked = None;
        let row = |ui: &mut egui::Ui, chosen: bool, text: RichText| {
            let button = egui::Button::selectable(chosen, text)
                .wrap()
                .min_size(egui::vec2(ui.available_width(), 0.0));
            ui.add(button).clicked()
        };
        // The number of the row, and the place it is about.
        let good = circuit.transistors.len();
        egui::ScrollArea::vertical()
            .id_salt("transistors")
            .max_height(ui.available_height() * 0.5)
            .show(ui, |ui| {
                for (i, b) in circuit.bad_gates.iter().take(MOST_SHOWN).enumerate() {
                    let i = good + i;
                    let color = ui.visuals().error_fg_color;
                    let text = RichText::new("This gate doesn't make a transistor");
                    let chosen = self.picked == Some(i);
                    let text = if chosen { text } else { text.color(color) };
                    if row(ui, chosen, text) {
                        clicked = Some(i);
                    }
                    if chosen {
                        ui.label(b.explain());
                    }
                }
                for (i, t) in circuit.transistors.iter().take(MOST_SHOWN).enumerate() {
                    let chosen = self.picked == Some(i);
                    let text = format!(
                        "M{} {}, W {} L {} µm",
                        i + 1,
                        tech.devices[t.device].name.to_uppercase(),
                        microns(t.width, tech),
                        microns(t.length, tech)
                    );
                    if row(ui, chosen, RichText::new(text)) {
                        clicked = Some(i);
                    }
                    if chosen {
                        ui.label(describe(t, &circuit.nets, tech));
                    }
                }
                if good > MOST_SHOWN {
                    ui.label(format!("…and {} more.", good - MOST_SHOWN));
                }
            });
        ui.separator();
        let clicked = clicked?;
        if self.picked == Some(clicked) {
            self.picked = None;
            return None;
        }
        self.picked = Some(clicked);
        let channel = match clicked.checked_sub(good) {
            Some(bad) => &circuit.bad_gates[bad].channel,
            None => &circuit.transistors[clicked].channel,
        };
        channel.bbox()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_edit::EditSession;

    fn key(s: &EditSession) -> Key {
        Key {
            design: 1,
            revision: s.revision(),
            cell: s.cell(),
        }
    }

    fn names(v: &NetView) -> Option<(&str, Vec<&str>)> {
        let h = v.highlight()?;
        Some((&h.title, h.layers.iter().map(|l| l.0.as_str()).collect()))
    }

    #[test]
    fn the_light_steps_down_through_crossing_wires_and_follows_changes() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let mut s = EditSession::open(Library::new("t", 1000), "metal1");
        // Metal2 over metal1, crossing without a via.
        let wires = [
            ("metal1".to_string(), Rect::new(0, 0, 3000, 300)),
            ("metal2".to_string(), Rect::new(1000, -1000, 1300, 1000)),
        ];
        s.replace_all("draw", &wires);
        let mut v = NetView::default();
        v.refresh(key(&s), s.library(), &tech);
        let (cross, seen) = (Point::new(1100, 100), |_: &str| false);
        v.click(cross, 10, &tech, &seen);
        assert_eq!(names(&v), Some(("A wire with no name", vec!["metal2"])));
        v.click(cross, 10, &tech, &seen);
        assert_eq!(names(&v).unwrap().1, ["metal1"]);
        v.click(cross, 10, &tech, &seen);
        assert_eq!(names(&v).unwrap().1, ["metal2"]);
        // Hidden layers can't be clicked.
        v.click(cross, 10, &tech, &|l| l == "metal2");
        assert_eq!(names(&v).unwrap().1, ["metal1"]);

        // Join them, and the light takes in both.
        let mut joined = wires.to_vec();
        joined.push(("via1".into(), Rect::new(1050, 50, 1250, 250)));
        s.replace_all("draw", &joined);
        v.refresh(key(&s), s.library(), &tech);
        assert_eq!(names(&v).unwrap().1, ["metal1", "via1", "metal2"]);
        // Take away what was clicked, and it goes out.
        s.replace_all("draw", &wires[1..]);
        v.refresh(key(&s), s.library(), &tech);
        assert!(!v.is_on());
        v.click(cross, 10, &tech, &seen);
        assert!(v.is_on());
        v.click(Point::new(9000, 9000), 10, &tech, &seen);
        assert!(!v.is_on());
    }

    #[test]
    fn a_transistor_is_described_in_plain_words() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let mut s = EditSession::open(Library::new("t", 1000), "metal1");
        let shapes = [
            ("pdiff".to_string(), Rect::new(0, 0, 1000, 600)),
            ("poly".to_string(), Rect::new(400, -200, 600, 800)),
        ];
        s.replace_all("draw", &shapes);
        let mut v = NetView::default();
        v.refresh(key(&s), s.library(), &tech);
        let c = v.circuit().unwrap();
        assert_eq!(
            describe(&c.transistors[0], &c.nets, &tech),
            "PMOS: on when its gate is 0\nWidth 0.6 µm (6λ), length 0.2 µm (2λ)\n\
             Gate: a wire with no name\nJoins: a wire with no name and a wire with no name"
        );
    }
}
