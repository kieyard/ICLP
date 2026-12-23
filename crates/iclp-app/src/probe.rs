// SPDX-License-Identifier: GPL-2.0-or-later
//! Probe mode: simulates the open cell and shows every wire's level on the
//! canvas. Clicking an input switches it between 0 and 1.

use crate::checker::Key;
use eframe::egui::{self, Color32, RichText};
use iclp_db::LabelId;
use iclp_extract::Circuit;
use iclp_geom::{Point, Rect};
use iclp_sim::{Level, Path, Simulator, Switch, explain};
use iclp_tech::{Channel, LayerIndex, Technology};
use std::collections::{BTreeMap, HashMap};

/// The colour of a level. It is never the only sign: the level is written on
/// the wire too, X has stripes and Z isn't filled.
pub fn color(level: Level) -> Color32 {
    match level {
        Level::One => Color32::from_rgb(235, 120, 0),
        Level::Zero => Color32::from_rgb(25, 95, 215),
        Level::Fight | Level::Unknown => Color32::from_rgb(200, 0, 60),
        Level::Floating => Color32::from_rgb(110, 110, 110),
    }
}

/// Edges, as pairs of end points.
type Outline = Vec<(Point, Point)>;

/// A way that current takes, from a supply to a wire.
pub struct Route {
    /// The level at the start.
    pub level: bool,
    /// The straight parts, in order.
    pub parts: Vec<Part>,
}

/// One straight part of a route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub from: Point,
    pub to: Point,
    /// It passes over a transistor on metal, and not through it.
    pub over: bool,
}

/// The parts of the drawing that don't depend on the levels.
#[derive(Default)]
struct Shapes {
    /// Every wire cut into rectangles, from the bottom layer up.
    rects: Vec<(usize, LayerIndex, Rect)>,
    outlines: Vec<(usize, LayerIndex, Outline)>,
    /// Where to write the level of a wire without a label.
    tags: Vec<(usize, Rect)>,
    labels: HashMap<LabelId, usize>,
}

/// Probe mode.
#[derive(Default)]
pub struct Probe {
    on: bool,
    /// The levels that named wires are held at.
    named: BTreeMap<String, bool>,
    /// The same for wires without a name, by a place on each.
    places: Vec<(LayerIndex, Point, bool)>,
    /// The simulation, and the state of the design it belongs to.
    sim: Option<(Key, Simulator)>,
    shapes: Shapes,
    /// The wire being explained, by a place on it.
    asked: Option<(LayerIndex, Point)>,
    /// The ways that current takes to it.
    routes: Vec<Route>,
}

impl Probe {
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Starts afresh.
    pub fn start(&mut self) {
        *self = Probe {
            on: true,
            ..Probe::default()
        };
    }

    pub fn stop(&mut self) {
        *self = Probe::default();
    }

    /// Stops explaining a wire. Returns false if none was being explained.
    pub fn forget_wire(&mut self) -> bool {
        self.routes.clear();
        self.asked.take().is_some()
    }

    /// Simulates the circuit as it is now, unless that is already done.
    pub fn refresh(&mut self, now: Key, circuit: &Circuit, tech: &Technology) {
        let old = self.sim.as_ref().map(|s| s.0);
        if !self.on || old == Some(now) {
            return;
        }
        if old.is_some_and(|k| (k.design, k.cell) != (now.design, now.cell)) {
            self.start();
        }
        let mut sim = Simulator::new(circuit, tech);
        for (i, net) in circuit.nets.iter().enumerate() {
            let held = net.names.iter().find_map(|n| self.named.get(n)).copied();
            // Inputs start at 0, so that there is something to see at once.
            let start = (sim.is_input(i) && !net.names.is_empty()).then_some(false);
            sim.set(i, held.or(start));
        }
        self.places.retain(|(layer, p, level)| {
            let net = circuit.nets.at_on(*layer, *p);
            if let Some(net) = net {
                sim.set(net, Some(*level));
            }
            net.is_some()
        });
        sim.settle();
        self.sim = Some((now, sim));
        self.shapes = Shapes::new(circuit);
        self.trace(circuit, tech);
    }

    fn asked_net(&self, circuit: &Circuit) -> Option<usize> {
        let (layer, p) = self.asked?;
        circuit.nets.at_on(layer, p)
    }

    /// Works out the lines that show where the asked wire's level comes from.
    fn trace(&mut self, circuit: &Circuit, tech: &Technology) {
        self.routes.clear();
        let (Some(net), Some(to)) = (self.asked_net(circuit), self.asked) else {
            self.asked = None;
            return;
        };
        let Some((_, sim)) = &self.sim else { return };
        for path in sim.paths(net) {
            self.routes.push(Route {
                level: path.level,
                parts: line(&path, circuit, tech, to),
            });
        }
    }

    /// Holds a wire at a level, or lets it go.
    fn hold(&mut self, net: usize, level: Option<bool>, circuit: &Circuit, tech: &Technology) {
        let Some((_, sim)) = &mut self.sim else {
            return;
        };
        let names = circuit.nets.net(net).map_or(&[][..], |n| &n.names);
        if let Some(name) = names.first() {
            match level {
                Some(l) => self.named.insert(name.clone(), l),
                None => self.named.remove(name),
            };
            // The same name elsewhere in the cell is meant to be the same wire.
            for (i, n) in circuit.nets.iter().enumerate() {
                if n.names.contains(name) {
                    sim.set(i, level);
                }
            }
        } else {
            self.places
                .retain(|(l, p, _)| circuit.nets.at_on(*l, *p) != Some(net));
            let place = circuit.nets.pieces().find(|p| p.2 == net);
            if let (Some((layer, r, _)), Some(l)) = (place, level) {
                self.places.push((layer, Point::new(r.x0, r.y0), l));
            }
            sim.set(net, level);
        }
        sim.settle();
        self.trace(circuit, tech);
    }

    /// A click on the canvas: switches an input, and explains any other wire.
    pub fn click(
        &mut self,
        p: Point,
        circuit: &Circuit,
        tech: &Technology,
        hidden: &dyn Fn(&str) -> bool,
    ) {
        let mut layers = (0..tech.layers.len()).rev().map(LayerIndex);
        let hit = layers.find_map(|l| {
            let net = circuit.nets.at_on(l, p)?;
            (!hidden(tech.layer_name(l))).then_some((l, net))
        });
        let (Some((layer, net)), Some((_, sim))) = (hit, &self.sim) else {
            self.forget_wire();
            return;
        };
        if sim.is_input(net) {
            let level = !sim.held(net).unwrap_or(false);
            self.hold(net, Some(level), circuit, tech);
        } else if self.asked_net(circuit) == Some(net) {
            self.forget_wire();
        } else {
            self.asked = Some((layer, p));
            self.trace(circuit, tech);
        }
    }

    /// What the canvas needs, if there is something to show.
    pub fn view(&self) -> Option<View<'_>> {
        let (_, sim) = self.sim.as_ref().filter(|_| self.on)?;
        Some(View { probe: self, sim })
    }

    /// The panel beside the canvas: the pins with their levels, and why the
    /// asked wire has its level.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        circuit: Option<&Circuit>,
        tech: &Technology,
        too_big: bool,
    ) {
        if !self.on {
            return;
        }
        ui.strong("Simulation");
        if too_big {
            ui.label("This design has too many shapes to simulate.");
            ui.separator();
            return;
        }
        let (Some(circuit), Some((_, sim))) = (circuit, &self.sim) else {
            return;
        };
        let missing = missing_supplies(circuit, tech);
        if !missing.is_empty() {
            ui.label(format!(
                "No wire is called {}. Name your supplies with the Label tool, as that is where the \
                 1s and 0s come from. Or click a wire and hold it at a level.",
                missing.join(" or ")
            ));
        }
        let mut change = None;
        let mut pins: Vec<(usize, &str)> = Vec::new();
        for (i, net) in circuit.nets.iter().enumerate() {
            let is_pin = |l: &LabelId| circuit.nets.label(*l).is_some_and(|l| l.pin);
            if let Some(name) = net.names.first()
                && !sim.is_supply(i)
                && (net.labels.iter().any(is_pin) || sim.is_input(i))
            {
                pins.push((i, name));
            }
        }
        pins.sort_by_key(|(i, name)| (!sim.is_input(*i), *name));
        let hint = match pins.iter().any(|p| sim.is_input(p.0)) {
            true => "Click an input to switch it, or any other wire to see why it has its level.",
            false => "Click a wire to see why it has its level.",
        };
        ui.label(RichText::new(hint).small().weak());
        egui::ScrollArea::vertical()
            .id_salt("simulation")
            .max_height(ui.available_height() * 0.6)
            .show(ui, |ui| {
                egui::Grid::new("pins").num_columns(2).show(ui, |ui| {
                    for (i, name) in &pins {
                        ui.label(*name);
                        if sim.is_input(*i) {
                            ui.horizontal(|ui| level_buttons(ui, sim, *i, &mut change));
                        } else {
                            let held = if sim.held(*i).is_some() {
                                " (held)"
                            } else {
                                ""
                            };
                            let level = sim.level(*i);
                            ui.label(format!("{}{held}", level.symbol()));
                        }
                        ui.end_row();
                    }
                });
                let Some(net) = self.asked_net(circuit) else {
                    return;
                };
                ui.add_space(6.0);
                let level = sim.level(net).symbol();
                ui.strong(format!("Why is {} {level}?", circuit.nets.name(net)));
                for (i, line) in explain(sim, net, circuit, tech).iter().enumerate() {
                    ui.label(format!("{}. {line}", i + 1));
                }
                if self.routes.iter().any(|r| r.parts.iter().any(|p| p.over)) {
                    let note = "Dashed arrows pass over a transistor on metal, and don't go \
                                through it.";
                    ui.label(RichText::new(note).small().weak());
                }
                if !sim.is_supply(net) {
                    ui.horizontal(|ui| {
                        ui.label("Hold it at");
                        level_buttons(ui, sim, net, &mut change);
                        if sim.held(net).is_some() && ui.button("Let go").clicked() {
                            change = Some((net, None));
                        }
                    });
                }
            });
        ui.separator();
        if let Some((net, level)) = change {
            self.hold(net, level, circuit, tech);
        }
    }
}

fn level_buttons(
    ui: &mut egui::Ui,
    sim: &Simulator,
    net: usize,
    change: &mut Option<(usize, Option<bool>)>,
) {
    for level in [false, true] {
        let chosen = sim.held(net) == Some(level);
        let text = if level { " 1 " } else { " 0 " };
        if ui.selectable_label(chosen, text).clicked() {
            *change = Some((net, Some(level)));
        }
    }
}

/// The names of the supplies that transistors need but no wire has.
fn missing_supplies(circuit: &Circuit, tech: &Technology) -> Vec<String> {
    let mut out = Vec::new();
    for channel in [Channel::P, Channel::N] {
        let mut kinds = tech.devices.iter().filter(|d| d.channel == channel);
        let named = |name: &str| {
            let mut names = circuit.nets.iter().flat_map(|n| &n.names);
            names.any(|n| n.eq_ignore_ascii_case(name))
        };
        if let Some(first) = kinds.next()
            && !named(&first.body)
            && !kinds.any(|d| named(&d.body))
        {
            out.push(first.body.clone());
        }
    }
    out
}

/// The way that current takes along a path, from a label on the wire where it
/// starts to the place that was clicked.
fn line(path: &Path, circuit: &Circuit, tech: &Technology, to: (LayerIndex, Point)) -> Vec<Part> {
    let nets = &circuit.nets;
    let mut out = Vec::new();
    let labels = nets.net(path.start).map_or(&[][..], |n| &n.labels);
    let mut at = labels.iter().find_map(|l| nets.label_place(*l));
    let along = |from: Option<(LayerIndex, Point)>, to, out: &mut Vec<Part>| {
        let Some(from) = from else { return };
        for w in nets.way(from, to).windows(2) {
            let area = Rect::from_points(w[0], w[1]);
            // Wires never go through a channel, so this is above it.
            let channels = circuit.transistors.iter().map(|t| &t.channel);
            let mut boxes = channels.filter_map(|c| c.bbox());
            out.push(Part {
                from: w[0],
                to: w[1],
                over: boxes.any(|c| crosses(&area, &c)),
            });
        }
    };
    for s in &path.steps {
        let t = &circuit.transistors[s.transistor];
        let layer = tech.devices[t.device].diffusion;
        let (enter, leave) = match t.source == s.from {
            true => (t.source_at, t.drain_at),
            false => (t.drain_at, t.source_at),
        };
        along(at, (layer, enter), &mut out);
        out.push(Part {
            from: enter,
            to: leave,
            over: false,
        });
        at = Some((layer, leave));
    }
    along(at, to, &mut out);
    out
}

/// Whether a level or upright line goes through the inside of `r`.
fn crosses(line: &Rect, r: &Rect) -> bool {
    line.x0 < r.x1 && line.x1 > r.x0 && line.y0 < r.y1 && line.y1 > r.y0
}

impl Shapes {
    fn new(circuit: &Circuit) -> Shapes {
        let nets = &circuit.nets;
        let mut out = Shapes::default();
        let mut largest: HashMap<usize, Rect> = HashMap::new();
        for (layer, rect, net) in nets.pieces() {
            out.rects.push((net, layer, rect));
            // Higher layers come later, and are easier to see.
            let room = |r: &Rect| r.width().min(r.height());
            let best = largest.entry(net).or_insert(rect);
            if room(&rect) >= room(best) {
                *best = rect;
            }
        }
        for (i, net) in nets.iter().enumerate() {
            for (layer, region) in nets.regions(i) {
                out.outlines.push((i, layer, region.outline()));
            }
            match net.labels.is_empty() {
                true => out.tags.extend(largest.get(&i).map(|r| (i, *r))),
                false => out.labels.extend(net.labels.iter().map(|l| (*l, i))),
            }
        }
        out
    }
}

/// What the canvas draws in probe mode.
#[derive(Clone, Copy)]
pub struct View<'a> {
    probe: &'a Probe,
    sim: &'a Simulator,
}

impl<'a> View<'a> {
    /// Every wire's rectangles, from the bottom layer up.
    pub fn rects(self) -> impl Iterator<Item = (Level, LayerIndex, &'a Rect)> {
        let rects = self.probe.shapes.rects.iter();
        rects.map(move |(net, l, r)| (self.sim.level(*net), *l, r))
    }

    /// The edges of every wire.
    pub fn outlines(self) -> impl Iterator<Item = (Level, LayerIndex, &'a [(Point, Point)])> {
        let outlines = self.probe.shapes.outlines.iter();
        outlines.map(move |(net, l, o)| (self.sim.level(*net), *l, &o[..]))
    }

    /// Where to write the levels of the wires without a label.
    pub fn tags(self) -> impl Iterator<Item = (Level, &'a Rect)> {
        let tags = self.probe.shapes.tags.iter();
        tags.map(move |(net, r)| (self.sim.level(*net), r))
    }

    /// The level of the wire a label is on.
    pub fn label(self, id: LabelId) -> Option<Level> {
        let net = self.probe.shapes.labels.get(&id)?;
        Some(self.sim.level(*net))
    }

    /// The state of a transistor.
    pub fn switch(self, transistor: usize) -> Switch {
        self.sim.switch(transistor)
    }

    /// The lines that show where a level comes from.
    pub fn routes(self) -> &'a [Route] {
        &self.probe.routes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(name: &str) -> (iclp_db::Library, Circuit, Technology, Key) {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/");
        let path = format!("{folder}{name}.iclp");
        let lib = iclp_io::native::load(path.as_ref()).unwrap().library;
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let cell = lib.top_cells()[0];
        let circuit = iclp_extract::circuit(&lib, cell, &tech);
        let key = Key {
            design: 1,
            revision: 0,
            cell,
        };
        (lib, circuit, tech, key)
    }

    #[test]
    fn clicking_inputs_switches_them_and_clicking_others_explains() {
        let (_, c, tech, key) = example("nand2");
        let place = |name: &str| {
            let net = c.nets.iter().find(|n| n.names == [name]).unwrap();
            c.nets.label(net.labels[0]).unwrap().at
        };
        let level = |p: &Probe, name: &str| {
            let net = c.nets.iter().find(|n| n.names == [name]).unwrap();
            p.view().unwrap().label(net.labels[0]).unwrap()
        };
        let mut p = Probe::default();
        p.refresh(key, &c, &tech);
        assert!(p.view().is_none(), "only when switched on");
        p.start();
        p.refresh(key, &c, &tech);
        let click = |p: &mut Probe, name| p.click(place(name), &c, &tech, &|_| false);
        assert_eq!(level(&p, "A"), Level::Zero);
        assert_eq!(level(&p, "Y"), Level::One);

        // From VDD through one PMOS.
        click(&mut p, "Y");
        let ends = |p: &Probe| {
            let [route] = p.view().unwrap().routes() else {
                panic!("one path expected");
            };
            let parts = &route.parts;
            assert!(parts.windows(2).all(|w| w[0].to == w[1].from));
            (route.level, parts[0].from, parts.last().unwrap().to)
        };
        assert_eq!(ends(&p), (true, place("VDD"), place("Y")));

        // From GND through both NMOS, and the explanation keeps up.
        click(&mut p, "A");
        click(&mut p, "B");
        assert_eq!(level(&p, "Y"), Level::Zero);
        assert_eq!(ends(&p), (false, place("GND"), place("Y")));
        // Another state of the design keeps the inputs.
        p.refresh(Key { revision: 1, ..key }, &c, &tech);
        assert_eq!(level(&p, "Y"), Level::Zero);
        // Another design doesn't.
        p.refresh(Key { design: 2, ..key }, &c, &tech);
        assert_eq!(level(&p, "Y"), Level::One);
        assert!(p.view().unwrap().routes().is_empty());
    }

    #[test]
    fn a_wire_over_a_transistor_is_not_mistaken_for_one_through_it() {
        // With only A at 1, the XOR's output is fed through the second of two
        // PMOS in parallel, and comes back over the first on metal2.
        let (_, c, tech, key) = example("xor2");
        let net = |name: &str| c.nets.iter().position(|n| n.names == [name]).unwrap();
        let mut p = Probe::default();
        p.start();
        p.refresh(key, &c, &tech);
        p.hold(net("A"), Some(true), &c, &tech);
        let y = c.nets.net(net("Y")).unwrap().labels[0];
        p.click(c.nets.label(y).unwrap().at, &c, &tech, &|_| false);
        let parts = &p.view().unwrap().routes()[0].parts;
        assert!(parts.iter().any(|p| p.over));
        // Only two parts go through a channel: the two switches.
        let through = |p: &&Part| {
            let line = Rect::from_points(p.from, p.to);
            let mut boxes = c.transistors.iter().filter_map(|t| t.channel.bbox());
            !p.over && boxes.any(|b| crosses(&line, &b))
        };
        assert_eq!(parts.iter().filter(through).count(), 2);
    }

    #[test]
    fn supplies_without_names_are_asked_for() {
        let (_, c, tech, _) = example("nmos");
        assert_eq!(missing_supplies(&c, &tech), ["VDD", "GND"]);
        let (_, c, tech, _) = example("inverter");
        assert_eq!(missing_supplies(&c, &tech), [""; 0]);
    }
}
