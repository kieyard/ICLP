// SPDX-License-Identifier: GPL-2.0-or-later
//! Probe mode: simulates the open cell and shows every wire's level on the
//! canvas. Clicking an input switches it between 0 and 1. Every change of an
//! input is a step, which the waveform viewer can go back to.

use crate::checker::Key;
use crate::speed::Quick;
use crate::waves::{self, Values, Wave};
use eframe::egui::{self, Color32, RichText};
use iclp_db::LabelId;
use iclp_extract::Circuit;
use iclp_geom::{Point, Rect};
use iclp_sim::spice::Drive;
use iclp_sim::{
    Adder, Alu, Bus, Calculated, Formula, Level, Pin, Pins, Ram, Route, Simulator, Stop, Stored,
    Sum, Switch, Tested, Timed, TruthTable, diagram, explain, routes,
};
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

/// The edge of the wires that the slowest signal goes through.
pub const SLOWEST: Color32 = Color32::from_rgb(140, 30, 190);

/// Edges, as pairs of end points.
type Outline = Vec<(Point, Point)>;

/// The parts of the drawing that don't depend on the levels.
#[derive(Default)]
pub struct Shapes {
    /// Every wire cut into rectangles, from the bottom layer up.
    rects: Vec<(usize, LayerIndex, Rect)>,
    outlines: Vec<(usize, LayerIndex, Outline)>,
    /// Where to write the level of a wire without a label.
    tags: Vec<(usize, Rect)>,
    labels: HashMap<LabelId, usize>,
}

/// The most steps to remember.
const MOST_STEPS: usize = 200;

/// What is held, and what that led to.
#[derive(Debug, Clone, Default, PartialEq)]
struct Step {
    /// The levels that named wires are held at.
    named: BTreeMap<String, bool>,
    /// The same for wires without a name, by a place on each.
    places: Vec<(LayerIndex, Point, bool)>,
    /// How long the circuit had, in seconds. Without it, it had time to settle.
    after: Option<f64>,
    levels: Vec<Level>,
}

impl Step {
    /// Sets the wires, without working out what follows from it.
    fn apply(&self, sim: &mut Simulator, circuit: &Circuit) {
        for (i, net) in circuit.nets.iter().enumerate() {
            let held = net.names.iter().find_map(|n| self.named.get(n)).copied();
            // Inputs start at 0, so that there is something to see at once.
            let start = (sim.is_input(i) && !net.names.is_empty()).then_some(false);
            sim.set(i, held.or(start));
        }
        for (layer, p, level) in &self.places {
            if let Some(net) = circuit.nets.at_on(*layer, *p) {
                sim.set(net, Some(*level));
            }
        }
    }
}

impl Step {
    /// Goes on from the step before this one. `timed` is for steps in a row that
    /// don't wait for each other.
    fn run(
        &mut self,
        sim: &mut Simulator,
        timed: &mut Option<Timed>,
        circuit: &Circuit,
        tech: &Technology,
    ) {
        let before = sim.clone();
        self.apply(sim, circuit);
        *timed = self.after.and_then(|after| {
            let old = timed.take();
            let mut timed = old.or_else(|| Timed::new(&before, circuit, tech).ok())?;
            for net in 0..circuit.nets.len() {
                if let Some(level) = sim.held(net).filter(|l| before.held(net) != Some(*l)) {
                    timed.set(net, level);
                }
            }
            timed.pass(after);
            Some(timed)
        });
        match timed {
            Some(timed) => sim.restore(timed.now().levels()),
            None => sim.settle(),
        }
        self.levels = sim.levels().to_vec();
    }

    /// The level of a signal, from its wires.
    fn level(&self, nets: &[usize]) -> Level {
        iclp_sim::join_levels(nets.iter().filter_map(|n| self.levels.get(*n).copied()))
    }
}

/// What there is to show for a circuit's truth table.
enum Table {
    All(TruthTable),
    /// Too big for a table, but it is an adder, so many sums were tried.
    Sums(Pins, Adder, Tested),
    /// The same for a shifter or an ALU.
    Calculations(Pins, Alu, Calculated),
    /// It is a memory, so much was written and read.
    Memory(Ram, Stored),
    /// Why there is none.
    No(String),
}

impl Table {
    fn new(circuit: &Circuit, tech: &Technology) -> Table {
        let start = Simulator::new(circuit, tech);
        let pins = Pins::new(circuit, &start);
        let transistors = circuit.transistors.len();
        if let Some(ram) = Ram::new(&pins, &start) {
            let stored = ram.test(&start, &pins, transistors);
            return Table::Memory(ram, stored);
        }
        let why = match TruthTable::new(circuit, tech) {
            Ok(table) => return Table::All(table),
            Err(why) => why,
        };
        if let Some(alu) = Alu::new(&pins) {
            let tested = alu.test(&start, &pins, transistors);
            return Table::Calculations(pins, alu, tested);
        }
        match Adder::new(&pins) {
            Some(adder) => {
                let tested = adder.test(&start, &pins, transistors);
                Table::Sums(pins, adder, tested)
            }
            None => Table::No(why),
        }
    }
}

/// Probe mode.
#[derive(Default)]
pub struct Probe {
    on: bool,
    /// What was held, step by step.
    steps: Vec<Step>,
    /// The step that is shown.
    at: usize,
    /// The simulation, and the state of the design it belongs to.
    sim: Option<(Key, Simulator)>,
    shapes: Shapes,
    /// Goes up whenever the shapes change.
    version: u64,
    /// Wires that step back, as nothing happens on them.
    quiet: Vec<bool>,
    /// The wire being explained, by a place on it.
    asked: Option<(LayerIndex, Point)>,
    /// The ways that current takes to it.
    routes: Vec<Route>,
    show_waves: bool,
    /// Show voltages, worked out with SPICE.
    show_volts: bool,
    /// Goes up whenever a step or the step that is shown changes.
    edits: u64,
    show_table: bool,
    /// How quick the circuit is.
    quick: Quick,
    /// The table, and the state of the design it belongs to.
    table: Option<(Key, Table)>,
    /// What each output should be, as typed.
    wanted: BTreeMap<String, String>,
    /// A diagram that the user wants to save.
    picture: Option<String>,
}

impl Probe {
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Starts afresh.
    pub fn start(&mut self) {
        *self = Probe {
            on: true,
            edits: self.edits + 1,
            ..Probe::default()
        };
    }

    pub fn stop(&mut self) {
        *self = Probe {
            edits: self.edits + 1,
            ..Probe::default()
        };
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
            // Panels that were open stay open.
            let (waves, volts) = (self.show_waves, self.show_volts);
            let quick = self.quick.open;
            self.start();
            (self.show_waves, self.show_volts) = (waves, volts);
            self.quick.open = quick;
        }
        // The same steps again, in the circuit as it is now.
        let mut sim = Simulator::new(circuit, tech);
        if self.steps.is_empty() {
            self.steps.push(Step::default());
        }
        let mut timed = None;
        for step in &mut self.steps {
            let mut on_wire =
                |p: &(LayerIndex, Point, bool)| circuit.nets.at_on(p.0, p.1).is_some();
            step.places.retain(&mut on_wire);
            step.run(&mut sim, &mut timed, circuit, tech);
        }
        self.steps[self.at].apply(&mut sim, circuit);
        sim.restore(&self.steps[self.at].levels);
        self.sim = Some((now, sim));
        self.shapes = Shapes::new(circuit);
        self.version += 1;
        self.trace(circuit, tech);
    }

    /// Shows levels that come from elsewhere, instead of simulating. Wires in `quiet`
    /// step back. What has no level is worked out from the others.
    pub fn show_levels(
        &mut self,
        now: Key,
        circuit: &Circuit,
        tech: &Technology,
        levels: &[Option<Level>],
        quiet: Vec<bool>,
    ) {
        self.on = true;
        if self.sim.as_ref().is_none_or(|s| s.0 != now) {
            self.sim = Some((now, Simulator::new(circuit, tech)));
            self.shapes = Shapes::new(circuit);
            self.version += 1;
        }
        self.quiet = quiet;
        let Some((_, sim)) = &mut self.sim else {
            return;
        };
        for (net, level) in levels.iter().enumerate() {
            sim.set(net, level.and_then(Level::bit));
        }
        sim.settle();
        let mut all = sim.levels().to_vec();
        for (level, given) in all.iter_mut().zip(levels) {
            *level = given.unwrap_or(*level);
        }
        sim.restore(&all);
    }

    fn asked_net(&self, circuit: &Circuit) -> Option<usize> {
        let (layer, p) = self.asked?;
        circuit.nets.at_on(layer, p)
    }

    /// Works out the lines that show where the asked wire's level comes from.
    fn trace(&mut self, circuit: &Circuit, tech: &Technology) {
        self.routes.clear();
        let (Some(_), Some(to)) = (self.asked_net(circuit), self.asked) else {
            self.asked = None;
            return;
        };
        let Some((_, sim)) = &self.sim else { return };
        self.routes = routes(sim, circuit, tech, to);
    }

    /// Holds a wire at a level, or lets it go.
    fn hold(&mut self, net: usize, level: Option<bool>, circuit: &Circuit, tech: &Technology) {
        let mut next = self.steps[self.at].clone();
        let names = circuit.nets.net(net).map_or(&[][..], |n| &n.names);
        if let Some(name) = names.first() {
            // The same name elsewhere in the cell is meant to be the same wire.
            match level {
                Some(l) => next.named.insert(name.clone(), l),
                None => next.named.remove(name),
            };
        } else {
            let other = |p: &(LayerIndex, Point, bool)| circuit.nets.at_on(p.0, p.1) != Some(net);
            next.places.retain(other);
            let place = circuit.nets.pieces().find(|p| p.2 == net);
            if let (Some((layer, r, _)), Some(l)) = (place, level) {
                next.places.push((layer, Point::new(r.x0, r.y0), l));
            }
        }
        self.step(next, circuit, tech);
    }

    /// Goes on from the step that is shown. Later steps are dropped, as they
    /// would have gone differently.
    fn step(&mut self, mut next: Step, circuit: &Circuit, tech: &Technology) {
        let Some((_, sim)) = &mut self.sim else {
            return;
        };
        let before: Vec<Option<bool>> = (0..circuit.nets.len()).map(|i| sim.held(i)).collect();
        next.apply(sim, circuit);
        if (0..circuit.nets.len()).all(|i| sim.held(i) == before[i]) {
            return;
        }
        sim.settle();
        next.after = None;
        next.levels = sim.levels().to_vec();
        self.add(next);
        self.trace(circuit, tech);
    }

    /// Adds a step after the one that is shown, and shows it.
    fn add(&mut self, next: Step) {
        self.edits += 1;
        self.steps.truncate(self.at + 1);
        self.steps.push(next);
        if self.steps.len() > MOST_STEPS {
            self.steps.remove(0);
        }
        self.at = self.steps.len() - 1;
    }

    /// Runs the clock for ten ticks, this many seconds apart, whether or not the
    /// circuit is ready for the next one. Says whether it went as with a slow
    /// clock.
    fn run_clock(
        &mut self,
        period: f64,
        circuit: &Circuit,
        tech: &Technology,
    ) -> Option<(bool, String)> {
        const TICKS: usize = 10;
        let pins = Pins::new(circuit, &self.sim.as_ref()?.1);
        let clock = &pins.inputs[pins.clock()?];
        self.hold(clock.nets[0], Some(false), circuit, tech);
        let (_, sim) = self.sim.as_mut()?;
        let mut slow = sim.clone();
        let mut timed = None;
        let mut next = self.steps[self.at].clone();
        let mut steps = Vec::new();
        for i in 0..2 * TICKS {
            let level = i % 2 == 0;
            clock.nets.iter().for_each(|n| slow.set(*n, Some(level)));
            slow.settle();
            next.named.insert(clock.name.clone(), level);
            // After the last tick, there is time to look.
            let last = i + 1 == 2 * TICKS;
            next.after = Some(if last { f64::INFINITY } else { period / 2.0 });
            next.run(sim, &mut timed, circuit, tech);
            steps.push(next.clone());
        }
        let wrong = pins.outputs.iter();
        let wrong = wrong.filter(|p| sim.pin_level(p) != slow.pin_level(p));
        let wrong: Vec<&str> = wrong.map(|p| p.name.as_str()).collect();
        // Something inside can be wrong without showing yet.
        let mut inside = sim.levels().iter().zip(slow.levels());
        let same = inside.all(|(a, b)| b.bit().is_none() || a == b);
        steps.into_iter().for_each(|s| self.add(s));
        self.trace(circuit, tech);
        Some(match &wrong[..] {
            [] if same => (true, "It went the same as with a slow clock.".into()),
            [] => (
                false,
                "Too quick: the outputs are right, but something inside isn't.".into(),
            ),
            [one] => (
                false,
                format!("Too quick: with a slow clock, {one} would be different."),
            ),
            [first, .., last] => (
                false,
                format!(
                    "Too quick: with a slow clock, {} of the outputs would be different, from \
                     {first} to {last}.",
                    wrong.len()
                ),
            ),
        })
    }

    /// Shows a step from before.
    fn go_to(&mut self, at: usize, circuit: &Circuit, tech: &Technology) {
        let (Some((_, sim)), Some(step)) = (&mut self.sim, self.steps.get(at)) else {
            return;
        };
        step.apply(sim, circuit);
        sim.restore(&step.levels);
        self.edits += 1;
        self.at = at;
        self.trace(circuit, tech);
    }

    /// Forgets all steps but the one that is shown.
    fn clear_steps(&mut self) {
        self.edits += 1;
        self.steps = vec![self.steps.swap_remove(self.at)];
        self.at = 0;
    }

    /// Takes the clock to 1 and back to 0. If it is 1 already, it only goes back.
    fn tick(&mut self, times: usize, circuit: &Circuit, tech: &Technology) {
        let Some((_, sim)) = &self.sim else { return };
        let pins = Pins::new(circuit, sim);
        let Some(clock) = pins.clock().map(|c| pins.inputs[c].nets[0]) else {
            return;
        };
        for level in [true, false].repeat(times) {
            self.hold(clock, Some(level), circuit, tech);
        }
    }

    /// Goes to a row of the truth table.
    fn try_row(&mut self, pins: &Pins, row: &[bool], circuit: &Circuit, tech: &Technology) {
        let mut next = self.steps[self.at].clone();
        for (pin, level) in pins.inputs.iter().zip(row) {
            next.named.insert(pin.name.clone(), *level);
        }
        self.step(next, circuit, tech);
    }

    /// Whether the waveforms should be shown.
    pub fn shows_waves(&self) -> bool {
        self.on && self.show_waves && self.sim.is_some()
    }

    /// Whether it is shown how quick the circuit is.
    pub fn shows_speed(&self) -> bool {
        self.on && self.quick.open
    }

    /// Whether the voltages should be shown.
    pub fn shows_volts(&self) -> bool {
        self.on && self.show_volts && self.sim.is_some()
    }

    /// Shows the voltages, as if the user had asked for them.
    pub fn show_volts(&mut self) {
        self.show_volts = true;
        self.show_waves = false;
    }

    /// Which state the steps are in. The number changes with them.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// How many steps there are, and which one is shown.
    pub fn steps(&self) -> (usize, usize) {
        (self.steps.len(), self.at)
    }

    /// The pins of the circuit, and the wire that is being explained.
    pub fn signals(&self, circuit: &Circuit) -> (Pins, Option<usize>) {
        let pins = self.sim.as_ref().map(|(_, s)| Pins::new(circuit, s));
        (pins.unwrap_or_default(), self.asked_net(circuit))
    }

    /// The pins of a memory, if the circuit is one.
    pub fn memory(&self, circuit: &Circuit) -> Option<Ram> {
        let (_, sim) = self.sim.as_ref()?;
        Ram::new(&Pins::new(circuit, sim), sim)
    }

    /// Everything that is held, with its level in every step.
    pub fn drives(&self, circuit: &Circuit) -> Vec<Drive> {
        let Some((_, sim)) = &self.sim else {
            return Vec::new();
        };
        let mut sim = sim.clone();
        let mut out: Vec<Drive> = Vec::new();
        for (i, step) in self.steps.iter().enumerate() {
            step.apply(&mut sim, circuit);
            for net in (0..circuit.nets.len()).filter(|n| !sim.is_supply(*n)) {
                let Some(level) = sim.held(net) else { continue };
                let name = circuit.nets.name(net);
                let at = out.iter().position(|d| d.name == name).unwrap_or_else(|| {
                    out.push(Drive {
                        name,
                        nets: Vec::new(),
                        levels: Vec::new(),
                        lets_go: Vec::new(),
                    });
                    out.len() - 1
                });
                let drive = &mut out[at];
                if !drive.nets.contains(&net) {
                    drive.nets.push(net);
                }
                if drive.levels.len() > i {
                    continue;
                }
                // One that was let go for a while has the level that comes next.
                drive.levels.resize(i, level);
                drive.lets_go.resize(i, true);
                drive.levels.push(level);
                drive.lets_go.push(false);
            }
        }
        for d in &mut out {
            let last = d.levels.last().copied().unwrap_or(false);
            d.levels.resize(self.steps.len(), last);
            d.lets_go.resize(self.steps.len(), true);
        }
        out
    }

    /// The panel under the canvas, with the waveforms.
    pub fn waves_panel(&mut self, ui: &mut egui::Ui, circuit: &Circuit, tech: &Technology) {
        let Some((_, sim)) = &self.sim else { return };
        let pins = Pins::new(circuit, sim);
        let one = |name: String, nets: &[usize]| Wave {
            name,
            values: Values::Levels(self.steps.iter().map(|s| s.level(nets)).collect()),
        };
        let mut waves = Vec::new();
        let asked = self.asked_net(circuit);
        let mut wants = asked;
        for list in [&pins.inputs, &pins.outputs] {
            // Wires that are a number together share a row.
            let buses = Bus::all(list);
            for (i, pin) in list.iter().enumerate() {
                match buses.iter().find(|b| b.pins.contains(&i)) {
                    None => {
                        waves.push(one(pin.name.clone(), &pin.nets));
                        wants = wants.filter(|n| !pin.nets.contains(n));
                    }
                    Some(bus) if bus.pins[0] == i => {
                        let number = |s: &Step| bus.number(|p| s.level(&list[p].nets).bit());
                        let text = |s: &Step| number(s).map(|n| bus.text(n));
                        waves.push(Wave {
                            name: bus.name.clone(),
                            values: Values::Numbers(self.steps.iter().map(text).collect()),
                        });
                    }
                    Some(_) => {}
                }
            }
        }
        if let Some(net) = wants {
            waves.push(one(circuit.nets.name(net), &[net]));
        }
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.strong("Waveforms");
            let hint = match self.at + 1 < self.steps.len() {
                true => "Changing an input now goes on from here, and drops the later steps.",
                false => "Every change of an input is a step. Click a step to go back to it.",
            };
            ui.label(RichText::new(hint).small().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                clear = ui.button("Clear").clicked();
            });
        });
        let clicked = waves::show(ui, &waves, self.at);
        if clear {
            self.clear_steps();
        } else if let Some(at) = clicked {
            self.go_to(at, circuit, tech);
        }
    }

    /// The truth table, with a place to type what each output should be.
    fn table_panel(&mut self, ui: &mut egui::Ui, circuit: &Circuit, tech: &Technology) {
        let Some((key, sim)) = &self.sim else { return };
        if self.table.as_ref().is_none_or(|t| t.0 != *key) {
            self.table = Some((*key, Table::new(circuit, tech)));
        }
        let table = match &self.table {
            Some((_, Table::All(table))) => table,
            Some((_, Table::Sums(pins, adder, tested))) => {
                if let Some(s) = sums(ui, adder, tested) {
                    let (pins, row) = (pins.clone(), adder.inputs(&s));
                    self.try_row(&pins, &row, circuit, tech);
                }
                return;
            }
            Some((_, Table::Calculations(pins, alu, tested))) => {
                if let Some(row) = calculations(ui, alu, tested) {
                    self.try_row(&pins.clone(), &row, circuit, tech);
                }
                return;
            }
            Some((_, Table::Memory(ram, stored))) => {
                memory(ui, ram, stored);
                return;
            }
            Some((_, Table::No(why))) => {
                ui.label(why);
                return;
            }
            None => return,
        };
        let mut wanted = Vec::new();
        for (i, pin) in table.pins.outputs.iter().enumerate() {
            if let Some(gate) = table.gate(i) {
                ui.label(format!("{} is the {gate} of the inputs.", pin.name));
            }
            let text = self.wanted.entry(pin.name.clone()).or_default();
            ui.horizontal(|ui| {
                let label = ui.label(format!("{} should be", pin.name));
                let hint = egui::TextEdit::singleline(text).hint_text("not (A and B)");
                ui.add(hint).labelled_by(label.id);
            });
            if text.trim().is_empty() {
                continue;
            }
            match Formula::parse(text).and_then(|f| table.expected(&f)) {
                Ok(want) => wanted.push((i, want)),
                Err(e) => {
                    ui.label(RichText::new(format!("Not yet: {e}.")).small().weak());
                }
            }
        }
        let mut levels = table.rows.iter().flat_map(|r| &r.outputs);
        if table.pins.clock().is_some() || levels.any(|l| *l == Level::Unknown) {
            let note = "X means that it can't be told from these inputs alone. A circuit that \
                        remembers also depends on what came before: switch its inputs one by one.";
            ui.label(RichText::new(note).small().weak());
        }
        let is_wrong = |row: usize, i: usize, want: &[bool]| {
            table.rows[row].outputs[i].bit() != Some(want[row])
        };
        let rows = 0..table.rows.len();
        let wrong = rows
            .filter(|r| wanted.iter().any(|(i, w)| is_wrong(*r, *i, w)))
            .count();
        let (good, bad) = good_and_bad(ui);
        match (wanted.is_empty(), wrong) {
            (true, _) => {}
            (_, 0) => {
                ui.colored_label(good, "Every row is right.");
            }
            (_, 1) => {
                ui.colored_label(bad, "1 row is wrong. Click it to see why.");
            }
            (_, n) => {
                ui.colored_label(bad, format!("{n} rows are wrong. Click one to see why."));
            }
        }
        let held = |pin: &iclp_sim::Pin| sim.held(pin.nets[0]);
        let now: Vec<Option<bool>> = table.pins.inputs.iter().map(held).collect();
        let mut chosen = None;
        egui::ScrollArea::horizontal()
            .id_salt("truth table")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // In line with the rows, which are buttons.
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(ui.spacing().button_padding.x);
                    ui.monospace(RichText::new(table.header()).strong());
                });
                let height = ui.text_style_height(&egui::TextStyle::Monospace)
                    + 2.0 * ui.spacing().button_padding.y;
                egui::ScrollArea::vertical()
                    .id_salt("truth rows")
                    .max_height(220.0)
                    .show_rows(ui, height, table.rows.len(), |ui, rows| {
                        for r in rows {
                            let row = &table.rows[r];
                            let mut text = table.line(r);
                            let mut wrong = false;
                            for (i, want) in &wanted {
                                if is_wrong(r, *i, want) {
                                    wrong = true;
                                    let name = &table.pins.outputs[*i].name;
                                    text += &format!("  {name} should be {}", u8::from(want[r]));
                                }
                            }
                            let here = row.inputs.iter().zip(&now).all(|(a, b)| Some(*a) == *b);
                            let mut text = RichText::new(text).monospace();
                            // Red is hard to read on the colour of a chosen row.
                            if wrong && !here {
                                text = text.color(bad);
                            }
                            if ui.selectable_label(here, text).clicked() {
                                chosen = Some(row.inputs.clone());
                            }
                        }
                    });
            });
        if let Some(row) = chosen {
            let pins = table.pins.clone();
            // Explain the first wrong output, or the first one.
            let mut outputs = wanted.iter();
            let bad_one = outputs.find(|(i, w)| {
                let at = table.rows.iter().position(|r| r.inputs == row);
                at.is_some_and(|r| is_wrong(r, *i, w))
            });
            let show = &pins.outputs[bad_one.map_or(0, |w| w.0)];
            let labels = circuit
                .nets
                .net(show.nets[0])
                .map_or(&[][..], |n| &n.labels);
            self.asked = labels.iter().find_map(|l| circuit.nets.label_place(*l));
            self.try_row(&pins, &row, circuit, tech);
            self.trace(circuit, tech);
        }
    }

    /// The level that every input is held at, for marking a lesson.
    pub fn inputs(&self, circuit: &Circuit) -> Vec<iclp_academy::Setting> {
        let Some((_, sim)) = &self.sim else {
            return Vec::new();
        };
        let pins = Pins::new(circuit, sim);
        let held = |p: &&Pin| Some((p.name.clone(), sim.held(*p.nets.first()?)));
        let all = pins.from_outside(sim);
        let known = all.iter().filter_map(held);
        known
            .filter(|(name, held)| held.is_some() || pins.outputs.iter().any(|p| p.name == *name))
            .collect()
    }

    /// The names and the level of the wire being explained.
    pub fn explained<'a>(&self, circuit: &'a Circuit) -> Option<(&'a [String], &'static str)> {
        let (_, sim) = self.sim.as_ref()?;
        let net = self.asked_net(circuit)?;
        Some((&circuit.nets.net(net)?.names, sim.level(net).symbol()))
    }

    /// Sets the inputs and explains a wire, as if the user had clicked them.
    /// Returns false if the circuit doesn't have them.
    pub fn try_levels(
        &mut self,
        levels: &[iclp_academy::Setting],
        wire: Option<&str>,
        circuit: &Circuit,
        tech: &Technology,
    ) -> bool {
        let inputs = self.inputs(circuit);
        let known = |name: &str| inputs.iter().any(|i| i.0 == name);
        let mut nets = circuit.nets.iter();
        let place = wire.and_then(|w| {
            let net = nets.find(|n| n.names.iter().any(|n| n == w))?;
            net.labels.iter().find_map(|l| circuit.nets.label_place(*l))
        });
        if !levels.iter().all(|l| known(&l.0)) || (wire.is_some() && place.is_none()) {
            return false;
        }
        let mut next = self.steps[self.at].clone();
        for (name, level) in levels {
            match level {
                Some(level) => next.named.insert(name.clone(), *level),
                None => next.named.remove(name),
            };
        }
        self.asked = place.or(self.asked);
        self.step(next, circuit, tech);
        self.trace(circuit, tech);
        true
    }

    /// Takes the diagram that the user asked to save.
    pub fn take_picture(&mut self) -> Option<String> {
        self.picture.take()
    }

    /// A diagram of what is shown now.
    fn diagram(&self, circuit: &Circuit, tech: &Technology) -> Option<String> {
        let (_, sim) = self.sim.as_ref()?;
        let given: Vec<String> = Pins::new(circuit, sim)
            .inputs
            .iter()
            .map(|p| format!("{} = {}", p.name, sim.pin_level(p).symbol()))
            .collect();
        let to = self.asked?;
        Some(diagram(&given.join(", "), sim, circuit, tech, to))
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
        let (key, sim) = self.sim.as_ref().filter(|_| self.on)?;
        Some(View {
            probe: self,
            shapes: &self.shapes,
            sim,
            slowest: self.quick.path(*key),
        })
    }

    /// The panel beside the canvas: the pins with their levels, and why the
    /// asked wire has its level.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        circuit: Option<&Circuit>,
        tech: &Technology,
        too_big: bool,
        alone: bool,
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
        let (Some(circuit), Some((key, sim))) = (circuit, &self.sim) else {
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
        let mut several = Vec::new();
        let mut asked = None;
        let mut wants_picture = false;
        let mut ticks = 0;
        let mut period = None;
        self.quick.follow(ui.ctx(), *key, circuit, tech);
        let pins = Pins::new(circuit, sim);
        let asked_now = self.asked_net(circuit);
        let hint = match pins.inputs.is_empty() {
            false => "Click an input to switch it, or any other wire to see why it has its level.",
            true => "Click a wire to see why it has its level.",
        };
        ui.label(RichText::new(hint).small().weak());
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(&mut self.show_table, "Truth table")
                .on_hover_text("What comes out for every combination of the inputs");
            let waves = ui
                .toggle_value(&mut self.show_waves, "Waveforms")
                .on_hover_text("How the levels changed with every step");
            let volts = ui
                .toggle_value(&mut self.show_volts, "Voltages")
                .on_hover_text("Real voltages, delays and currents, worked out with SPICE");
            ui.toggle_value(&mut self.quick.open, "Speed")
                .on_hover_text("How long the slowest signal takes, and how fast a clock can be");
            // There is room for one of them.
            self.show_volts &= !waves.clicked();
            self.show_waves &= !volts.clicked();
        });
        // The names of the wires need some room below it.
        let room = ui.available_height();
        let height = match (self.show_table, self.quick.open) {
            (true, _) => room * 0.45,
            _ if alone => room - 20.0,
            (_, true) => (room - 75.0).max(room * 0.6),
            _ => room * 0.6,
        };
        egui::ScrollArea::vertical()
            .id_salt("simulation")
            .max_height(height)
            .show(ui, |ui| {
                let clock = pins.clock();
                if clock.is_some() {
                    ui.horizontal(|ui| {
                        let what = "The clock goes to 1 and back to 0";
                        if ui.button("Tick").on_hover_text(what).clicked() {
                            ticks = 1;
                        }
                        if ui.button("10 ticks").clicked() {
                            ticks = 10;
                        }
                    });
                }
                let grid = |ui: &mut egui::Ui, skip: &dyn Fn(bool, usize) -> bool| {
                    let rows = |pins: &[Pin], input| -> Vec<usize> {
                        (0..pins.len()).filter(|i| !skip(input, *i)).collect()
                    };
                    for pin in rows(&pins.inputs, true).iter().map(|i| &pins.inputs[*i]) {
                        ui.label(&pin.name);
                        ui.horizontal(|ui| level_buttons(ui, sim, pin.nets[0], &mut change));
                        ui.end_row();
                    }
                    for pin in rows(&pins.outputs, false).iter().map(|i| &pins.outputs[*i]) {
                        let held = pin.nets.iter().any(|n| sim.held(*n).is_some());
                        let held = if held { " (held)" } else { "" };
                        ask(ui, pin, &mut asked);
                        let level = format!("{}{held}", sim.pin_level(pin).symbol());
                        let net = pin.nets[0];
                        if sim.is_bit_line(net) {
                            // It works both ways.
                            ui.horizontal(|ui| {
                                level_buttons(ui, sim, net, &mut change);
                                let go = ui.selectable_label(sim.held(net).is_none(), "let go");
                                if go.on_hover_text("The cell decides").clicked() {
                                    change = Some((net, None));
                                }
                                ui.label(level);
                            });
                        } else {
                            ui.label(level);
                        }
                        ui.end_row();
                    }
                };
                // Numbers are easier than many bits.
                let buses = [Bus::all(&pins.inputs), Bus::all(&pins.outputs)];
                let mut grid = grid;
                if buses.iter().any(|b| !b.is_empty()) {
                    let signed = Adder::new(&pins).is_some_and(|a| a.subtracts());
                    egui::Grid::new("numbers").num_columns(2).show(ui, |ui| {
                        numbers(ui, sim, &pins, &buses, signed, &mut several);
                        let in_bus = |input: bool, i: usize| {
                            let mut all = buses[usize::from(!input)].iter();
                            all.any(|b| b.pins.contains(&i))
                        };
                        grid(ui, &in_bus);
                    });
                    ui.collapsing("Each bit", |ui| {
                        let bits = egui::Grid::new("pins").num_columns(2);
                        bits.show(ui, |ui| grid(ui, &|_, _| false))
                    });
                } else {
                    let bits = egui::Grid::new("pins").num_columns(2);
                    bits.show(ui, |ui| grid(ui, &|_, _| false));
                }
                if self.quick.open {
                    ui.add_space(6.0);
                    ui.strong("Speed");
                    let (good, bad) = good_and_bad(ui);
                    period = self.quick.panel(ui, *key, [good, bad]);
                }
                let Some(net) = asked_now else {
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
                let save = ui.button("Save this picture\u{2026}");
                let what = "Saves the layout as it is shown, with this explanation under it.";
                wants_picture = save.on_hover_text(what).clicked();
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
        if wants_picture {
            self.picture = self.diagram(circuit, tech);
        }
        if let Some((net, level)) = change {
            self.hold(net, level, circuit, tech);
        }
        if let Some(net) = asked {
            let labels = circuit.nets.net(net).map_or(&[][..], |n| &n.labels);
            self.asked = labels.iter().find_map(|l| circuit.nets.label_place(*l));
            self.trace(circuit, tech);
        }
        self.tick(ticks, circuit, tech);
        if let Some(outcome) = period.and_then(|p| self.run_clock(p, circuit, tech)) {
            self.quick.ran(outcome);
        }
        if !several.is_empty() {
            let mut next = self.steps[self.at].clone();
            next.named.extend(several);
            self.step(next, circuit, tech);
        }
        if self.show_table {
            ui.separator();
            self.table_panel(ui, circuit, tech);
        }
        ui.separator();
    }
}

/// The colours for what is right and what is wrong.
fn good_and_bad(ui: &egui::Ui) -> (Color32, Color32) {
    if ui.visuals().dark_mode {
        let bad = Color32::from_rgb(255, 120, 120);
        (Color32::from_rgb(110, 210, 130), bad)
    } else {
        let bad = Color32::from_rgb(180, 0, 30);
        (Color32::from_rgb(0, 110, 40), bad)
    }
}

/// How testing an adder went. Returns a wrong sum if it is clicked.
fn sums(ui: &mut egui::Ui, adder: &Adder, tested: &Tested) -> Option<Sum> {
    ui.label(format!(
        "This adder has too many inputs to try them all, so ICLP tried {} sums: the ones where \
         adders often go wrong, and random numbers.",
        tested.tried
    ));
    let examples = tested.examples.iter().map(|s| adder.describe(s));
    let i = mistakes(ui, "sum", tested.wrong, examples)?;
    Some(tested.examples[i])
}

/// How testing a shifter or an ALU went. Returns the inputs of a wrong answer if
/// it is clicked.
fn calculations(ui: &mut egui::Ui, alu: &Alu, tested: &Calculated) -> Option<Vec<bool>> {
    let (what, how) = match alu.is_shifter() {
        true => ("shifter", "every distance, both ways"),
        false => ("ALU", "all ten things it can work out"),
    };
    ui.label(format!(
        "This {what} has too many inputs to try them all, so ICLP tried {} calculations: {how}, \
         with numbers where they often go wrong and random ones.",
        tested.tried
    ));
    let examples = tested.examples.iter().map(|m| m.text.clone());
    let i = mistakes(ui, "answer", tested.wrong, examples)?;
    Some(tested.examples[i].inputs.clone())
}

/// How testing a memory went.
fn memory(ui: &mut egui::Ui, ram: &Ram, stored: &Stored) {
    let what = match ram {
        Ram::Cell { .. } => "This is a memory cell".to_owned(),
        Ram::Words { .. } => format!(
            "This is a memory with {} words of {} bits",
            ram.words(),
            ram.bits()
        ),
        Ram::Registers { .. } => format!(
            "These are {} registers with {} bits, and x0 should always be 0",
            ram.words(),
            ram.bits()
        ),
    };
    ui.label(format!(
        "{what}. A table can't show what it remembers, so ICLP wrote to it {} times and read it {} \
         times.",
        stored.written, stored.read
    ));
    let (good, bad) = good_and_bad(ui);
    match stored.wrong {
        0 => ui.colored_label(good, "Everything came back as it was written."),
        n => ui.colored_label(bad, format!("Wrong {n} times. These came first:")),
    };
    for text in &stored.examples {
        ui.label(text);
    }
}

/// How many were wrong, and a list of the first few. Returns the one that is
/// clicked.
fn mistakes(
    ui: &mut egui::Ui,
    what: &str,
    wrong: usize,
    examples: impl Iterator<Item = String>,
) -> Option<usize> {
    let (good, bad) = good_and_bad(ui);
    match wrong {
        0 => ui.colored_label(good, format!("Every {what} is right.")),
        1 => ui.colored_label(bad, format!("1 {what} is wrong. Click it to see why.")),
        n => ui.colored_label(bad, format!("{n} {what}s are wrong. Click one to see why.")),
    };
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("sums")
        .max_height(220.0)
        .show(ui, |ui| {
            for (i, text) in examples.enumerate() {
                if ui.selectable_label(false, text).clicked() {
                    clicked = Some(i);
                }
            }
        });
    clicked
}

/// The name of an output, which can be clicked instead of its wire.
fn ask(ui: &mut egui::Ui, pin: &Pin, asked: &mut Option<usize>) {
    let name = ui.link(&pin.name);
    if name.on_hover_text("See why it has this level").clicked() {
        *asked = Some(pin.nets[0]);
    }
}

/// The numbers that go in and come out, one row each. What is changed goes into
/// `change`, bit by bit. `signed` is for an adder that subtracts.
fn numbers(
    ui: &mut egui::Ui,
    sim: &Simulator,
    pins: &Pins,
    [inputs, outputs]: &[Vec<Bus>; 2],
    signed: bool,
    change: &mut Vec<(String, bool)>,
) {
    for bus in inputs {
        let now = bus.number(|p| sim.held(pins.inputs[p].nets[0]));
        let most = (1_u64 << bus.pins.len()) - 1;
        let label = ui.label(&bus.name);
        let mut next = now;
        match &mut next {
            Some(n) => {
                let field = egui::DragValue::new(n).range(0..=most);
                let field = ui.add(field.update_while_editing(false));
                field.labelled_by(label.id);
            }
            None => {
                if ui.button("Set to 0").clicked() {
                    next = Some(0);
                }
            }
        }
        if let Some(n) = next.filter(|_| next != now) {
            let levels = bus.pins.iter().enumerate();
            change.extend(levels.map(|(i, p)| (pins.inputs[*p].name.clone(), n >> i & 1 == 1)));
        }
        ui.end_row();
    }
    for bus in outputs {
        ui.label(&bus.name);
        let bits = bus.pins.len();
        ui.label(
            match bus.number(|p| sim.pin_level(&pins.outputs[p]).bit()) {
                Some(n) if signed && n >> (bits - 1) == 1 => {
                    format!("{n}, or \u{2212}{} with a sign", (1_u64 << bits) - n)
                }
                Some(n) if bits > 8 => format!("{n}, or {}", bus.text(n)),
                Some(n) => n.to_string(),
                None => "?".into(),
            },
        );
        ui.end_row();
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
        let named = |d: &iclp_tech::Device| {
            let mut names = circuit.nets.iter().flat_map(|n| &n.names);
            names.any(|n| d.is_body(n))
        };
        if let Some(first) = kinds.next()
            && !named(first)
            && !kinds.any(named)
        {
            out.push(first.body.clone());
        }
    }
    out
}

impl Shapes {
    /// The same, with only the part of each wire that `seen` returns.
    pub fn only(
        circuit: &Circuit,
        seen: &dyn Fn(LayerIndex, &iclp_geom::Region) -> iclp_geom::Region,
    ) -> Shapes {
        let nets = &circuit.nets;
        let mut out = Shapes::default();
        for (i, net) in nets.iter().enumerate() {
            let mut largest: Option<Rect> = None;
            for (layer, region) in nets.regions(i) {
                let region = seen(layer, &region);
                for r in region.rects() {
                    out.rects.push((i, layer, r));
                    let room = |r: &Rect| r.width().min(r.height());
                    if largest.is_none_or(|l| room(&r) >= room(&l)) {
                        largest = Some(r);
                    }
                }
                if !region.is_empty() {
                    out.outlines.push((i, layer, region.outline()));
                }
            }
            match net.labels.is_empty() {
                true => out.tags.extend(largest.map(|r| (i, r))),
                false => out.labels.extend(net.labels.iter().map(|l| (*l, i))),
            }
        }
        out.rects.sort_by_key(|(_, layer, _)| *layer);
        out
    }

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
    shapes: &'a Shapes,
    sim: &'a Simulator,
    slowest: &'a [Stop],
}

impl<'a> View<'a> {
    /// Draws these shapes instead.
    pub fn with(self, shapes: &'a Shapes) -> View<'a> {
        View { shapes, ..self }
    }

    /// Which shapes these are. The number changes with them.
    pub fn version(self) -> u64 {
        self.probe.version
    }

    /// How strongly a wire is drawn.
    fn strength(self, net: usize) -> f32 {
        match self.probe.quiet.get(net) {
            Some(true) => 0.3,
            _ => 1.0,
        }
    }

    /// Every wire's rectangles, from the bottom layer up, and how strong they are.
    pub fn rects(self) -> impl Iterator<Item = (Level, LayerIndex, &'a Rect, f32)> {
        let rects = self.shapes.rects.iter();
        rects.map(move |(net, l, r)| (self.sim.level(*net), *l, r, self.strength(*net)))
    }

    /// The edges of every wire, and how strong they are.
    pub fn outlines(self) -> impl Iterator<Item = (Level, LayerIndex, &'a [(Point, Point)], f32)> {
        let outlines = self.shapes.outlines.iter();
        outlines.map(move |(net, l, o)| (self.sim.level(*net), *l, &o[..], self.strength(*net)))
    }

    /// The edges of the wires that the slowest signal goes through.
    pub fn slowest(self) -> impl Iterator<Item = (LayerIndex, &'a [(Point, Point)])> {
        let on_the_way = move |net: usize| self.slowest.iter().any(|s| s.net == net);
        let all = self.shapes.outlines.iter();
        let all = all.filter(move |o| on_the_way(o.0));
        all.map(|(_, l, o)| (*l, &o[..]))
    }

    /// Where to write the levels of the wires without a label.
    pub fn tags(self) -> impl Iterator<Item = (Level, &'a Rect)> {
        let tags = self.shapes.tags.iter();
        tags.map(move |(net, r)| (self.sim.level(*net), r))
    }

    /// The level of the wire a label is on.
    pub fn label(self, id: LabelId) -> Option<Level> {
        let net = self.shapes.labels.get(&id)?;
        Some(self.sim.level(*net))
    }

    /// The level of a wire.
    pub fn level(self, net: usize) -> Level {
        self.sim.level(net)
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
        let through = |p: &&iclp_sim::Part| {
            let line = Rect::from_points(p.from, p.to);
            let mut boxes = c.transistors.iter().filter_map(|t| t.channel.bbox());
            !p.over && boxes.any(|b| iclp_sim::crosses(&line, &b))
        };
        assert_eq!(parts.iter().filter(through).count(), 2);
    }

    #[test]
    fn steps_can_be_gone_back_to_and_are_repeated_after_an_edit() {
        let (_, c, tech, key) = example("nand2");
        let net = |name: &str| c.nets.iter().position(|n| n.names == [name]).unwrap();
        let y = |p: &Probe| -> Vec<Level> {
            let steps = p.steps.iter();
            steps.map(|s| s.level(&[net("Y")])).collect()
        };
        let mut p = Probe::default();
        p.start();
        p.refresh(key, &c, &tech);
        p.hold(net("A"), Some(true), &c, &tech);
        p.hold(net("A"), Some(true), &c, &tech);
        assert_eq!(p.steps.len(), 2, "nothing changed the second time");
        p.hold(net("B"), Some(true), &c, &tech);
        assert_eq!(y(&p), [Level::One, Level::One, Level::Zero]);

        // Without its supplies' names, Y floats at every step.
        let mut cut = c.clone();
        cut.transistors.clear();
        p.refresh(Key { revision: 1, ..key }, &cut, &tech);
        assert_eq!(y(&p), [Level::Floating; 3]);
        p.refresh(Key { revision: 2, ..key }, &c, &tech);
        assert_eq!(y(&p), [Level::One, Level::One, Level::Zero]);

        // Going on from an earlier step drops the later ones.
        p.go_to(0, &c, &tech);
        let level = |p: &Probe, name| p.view().unwrap().sim.level(net(name));
        assert_eq!((level(&p, "A"), level(&p, "Y")), (Level::Zero, Level::One));
        p.hold(net("B"), Some(true), &c, &tech);
        assert_eq!(p.steps.len(), 2);
        assert_eq!((level(&p, "A"), level(&p, "B")), (Level::Zero, Level::One));

        for i in 0..2 * MOST_STEPS {
            p.hold(net("A"), Some(i % 2 == 0), &c, &tech);
        }
        assert_eq!((p.steps.len(), p.at), (MOST_STEPS, MOST_STEPS - 1));
        p.clear_steps();
        assert_eq!((p.steps.len(), p.at), (1, 0));
        assert_eq!(level(&p, "B"), Level::One);
    }

    #[test]
    fn a_clock_ticks() {
        let (_, c, tech, key) = example("counter4");
        let mut p = Probe::default();
        p.start();
        p.refresh(key, &c, &tech);
        let net = |name: &str| c.nets.iter().position(|n| n.names == [name]).unwrap();
        let count = |p: &Probe| {
            let sim = p.view().unwrap().sim;
            let pins = Pins::new(&c, sim);
            Bus::all(&pins.outputs)[0].number(|i| sim.pin_level(&pins.outputs[i]).bit())
        };
        p.tick(1, &c, &tech);
        assert_eq!(count(&p), None, "it hasn't been reset");
        p.hold(net("RST"), Some(true), &c, &tech);
        p.tick(1, &c, &tech);
        p.hold(net("RST"), Some(false), &c, &tech);
        assert_eq!(count(&p), Some(0));
        p.tick(10, &c, &tech);
        assert_eq!(count(&p), Some(10));
        // Up only, and then back.
        let before = p.steps.len();
        p.hold(net("CLK"), Some(true), &c, &tech);
        p.tick(1, &c, &tech);
        assert_eq!((count(&p), p.steps.len()), (Some(11), before + 2));
    }

    #[test]
    fn a_clock_can_be_too_quick() {
        let (_, c, tech, key) = example("counter4");
        let mut p = Probe::default();
        p.start();
        p.refresh(key, &c, &tech);
        let net = |name: &str| c.nets.iter().position(|n| n.names == [name]).unwrap();
        p.hold(net("RST"), Some(true), &c, &tech);
        p.tick(1, &c, &tech);
        p.hold(net("RST"), Some(false), &c, &tech);
        let least = iclp_sim::Speed::new(&c, &tech)
            .unwrap()
            .clocked
            .unwrap()
            .period;
        let mut run = |period| {
            let before = p.steps.len();
            let (good, _) = p.run_clock(period, &c, &tech).unwrap();
            assert_eq!(p.steps.len(), before + 20);
            // An edit runs the same again.
            let levels = |p: &Probe| p.steps.iter().map(|s| s.levels.clone()).collect::<Vec<_>>();
            let first = levels(&p);
            let revision = p.sim.as_ref().unwrap().0.revision + 1;
            p.refresh(Key { revision, ..key }, &c, &tech);
            assert!(first == levels(&p));
            good
        };
        assert!(run(1.1 * least));
        assert!(!run(0.3 * least));
    }

    #[test]
    fn a_row_of_the_truth_table_sets_the_inputs() {
        let (_, c, tech, key) = example("xor2");
        let mut p = Probe::default();
        p.start();
        p.refresh(key, &c, &tech);
        let table = TruthTable::new(&c, &tech).unwrap();
        for row in &table.rows {
            p.try_row(&table.pins, &row.inputs, &c, &tech);
            let sim = p.view().unwrap().sim;
            assert_eq!(sim.pin_level(&table.pins.outputs[0]), row.outputs[0]);
        }
        assert!(p.diagram(&c, &tech).is_none(), "nothing is being explained");
        let y = c.nets.net(table.pins.outputs[0].nets[0]).unwrap().labels[0];
        p.asked = c.nets.label_place(y);
        let svg = p.diagram(&c, &tech).unwrap();
        assert!(svg.contains("A = 1, B = 1") && svg.contains("So Y is 0."));
    }

    #[test]
    fn supplies_without_names_are_asked_for() {
        let (_, c, tech, _) = example("nmos");
        assert_eq!(missing_supplies(&c, &tech), ["VDD", "GND"]);
        let (_, c, tech, _) = example("inverter");
        assert_eq!(missing_supplies(&c, &tech), [""; 0]);
    }
}
