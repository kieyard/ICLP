// SPDX-License-Identifier: GPL-2.0-or-later
//! Lights up everything joined to a wire, and lists what is odd about the
//! wires' names.

use crate::checker::Key;
use eframe::egui::{self, RichText};
use iclp_db::Library;
use iclp_extract::{Nets, Problem};
use iclp_geom::{Point, Rect, Region};
use iclp_tech::Technology;
use std::collections::BTreeMap;

/// The most problems with names listed at once.
const MOST_SHOWN: usize = 50;

/// What to light up on the canvas.
#[derive(Debug, Default, PartialEq)]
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
    /// The nets, and the state of the design they belong to.
    found: Option<(Key, Nets, Vec<Problem>)>,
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
        let nets = iclp_extract::nets(lib, now.cell, tech);
        let problems = nets.problems();
        self.found = Some((now, nets, problems));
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
        let Some((_, nets, _)) = &self.found else {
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

    /// Lights up what a problem is about, and returns where it is.
    fn select(&mut self, index: usize, tech: &Technology) -> Option<Rect> {
        let (_, nets, problems) = self.found.as_ref()?;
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
            let (_, nets, problems) = self.found.as_ref()?;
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
        let (_, nets, problems) = self.found.as_ref()?;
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
}
