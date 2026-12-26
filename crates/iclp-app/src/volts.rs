// SPDX-License-Identifier: GPL-2.0-or-later
//! Real voltages: runs ngspice in the background on the circuit that is being
//! simulated, and shows what comes out.

use crate::academy::data_folder;
use crate::checker::Key;
use crate::probe::Probe;
use crate::scope::{self, Lane, Line, MOST_CURVES, View};
use eframe::egui::{self, RichText};
use iclp_academy::{Setup, Voltages};
use iclp_extract::Circuit;
use iclp_sim::spice::{
    Bench, Change, Curves, Drive, Kind, LOAD_FF, Ngspice, Reading, RunError, STEP_NS, Threshold,
    changes, every_combination, readings, supplied, thresholds, unsettled,
};
use iclp_sim::{MOST_INPUTS, Ram};
use iclp_tech::Technology;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Circuits with more transistors than this are only simulated when asked, as
/// that can take a while.
const LIVE_TRANSISTORS: usize = 500;
/// The longest that a simulation may take.
const LIMIT: Duration = Duration::from_secs(300);
/// The most inputs of which every combination is tried.
const MOST_TRIED: usize = if MOST_INPUTS < 6 { MOST_INPUTS } else { 6 };
/// Up to this many inputs, every combination is what is shown at first.
const TRIED_AT_FIRST: usize = 4;

/// What to put on the inputs.
#[derive(Debug, Clone, PartialEq)]
enum Mode {
    /// What the user clicked.
    MySteps,
    /// Every combination.
    All,
    /// This one goes up slowly.
    Raise(String),
    /// Every combination, each held forever.
    Rest,
    /// Writes to a memory cell, and reads it.
    Memory,
}

/// Everything that the result depends on.
#[derive(Debug, Clone, PartialEq)]
struct Ask {
    key: Key,
    edits: u64,
    mode: Mode,
    /// How long each step is, in nanoseconds.
    step: f64,
    /// What each output has to fill, in femtofarads.
    load: f64,
}

#[derive(Default)]
enum Program {
    #[default]
    Unknown,
    Looking(Receiver<Option<Ngspice>>),
    Missing,
    Found(Ngspice),
}

type Answer = Result<Curves, RunError>;

struct Job {
    answer: Receiver<Answer>,
    stop: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What came out.
struct Shown {
    bench: Bench,
    curves: Curves,
    /// Worked out before, rather than now.
    saved: bool,
    changes: Vec<Change>,
    thresholds: Vec<Threshold>,
    readings: Vec<Reading>,
    restless: bool,
}

/// The voltages panel.
pub struct Volts {
    program: Program,
    /// Where the user said that ngspice is.
    chosen: Option<PathBuf>,
    /// Why what the user chose is no good.
    refused: Option<String>,
    mode: Option<Mode>,
    step: f64,
    load: f64,
    /// What is simulated now, or was last.
    asked: Option<Ask>,
    /// The file for ngspice, or why there is none.
    deck: Result<(Bench, String), String>,
    /// Go ahead, although it is a big circuit.
    wanted: bool,
    job: Option<Job>,
    failed: Option<String>,
    shown: Option<Shown>,
    /// The curves on show, by name. A place in the list has a colour.
    slots: [Option<String>; MOST_CURVES],
    /// Whether to draw all curves on the same axes.
    together: Option<bool>,
    view: View,
    picked: Option<usize>,
    /// The wire that was clicked last on the layout.
    watched: Option<String>,
    /// The wires that hold the bit, if this is a memory cell.
    inside: Option<[usize; 2]>,
}

impl Default for Volts {
    fn default() -> Self {
        Volts {
            program: Program::Unknown,
            chosen: None,
            refused: None,
            mode: None,
            step: STEP_NS,
            load: LOAD_FF,
            asked: None,
            deck: Err(String::new()),
            wanted: false,
            job: None,
            failed: None,
            shown: None,
            slots: Default::default(),
            together: None,
            view: View::all(1.0),
            picked: None,
            watched: None,
            inside: None,
        }
    }
}

/// The file that remembers where ngspice is, if the user had to say.
fn place_file() -> Option<PathBuf> {
    data_folder().map(|f| f.join("ngspice.txt"))
}

impl Volts {
    /// Behaves as if ngspice weren't installed.
    #[cfg(test)]
    pub fn without_ngspice() -> Self {
        Volts {
            program: Program::Missing,
            ..Volts::default()
        }
    }

    /// Goes back to how it begins, for another design or step.
    pub fn reset(&mut self) {
        let old = std::mem::take(self);
        self.program = old.program;
        self.chosen = old.chosen;
    }

    /// Looks for ngspice, unless that is done already.
    fn look(&mut self, ctx: &egui::Context) {
        if let Program::Unknown = self.program {
            let chosen = self.chosen.clone().or_else(|| {
                let text = std::fs::read_to_string(place_file()?).ok()?;
                Some(PathBuf::from(text.trim()))
            });
            let (send, found) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = send.send(Ngspice::find(chosen.as_deref()));
                ctx.request_repaint();
            });
            self.program = Program::Looking(found);
        }
        if let Program::Looking(found) = &self.program {
            match found.try_recv() {
                Ok(Some(n)) => self.program = Program::Found(n),
                Ok(None) | Err(TryRecvError::Disconnected) => self.program = Program::Missing,
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    /// Lets the user say where ngspice is.
    fn choose(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Where is ngspice?")
            .pick_file();
        let Some(path) = picked else { return };
        match Ngspice::at(&path) {
            Ok(n) => {
                // If it can't be remembered, it is only asked for again.
                if let Some(file) = place_file()
                    && let Some(folder) = file.parent()
                {
                    let _ = std::fs::create_dir_all(folder);
                    let _ = std::fs::write(file, n.path.to_string_lossy().as_bytes());
                }
                self.chosen = Some(n.path.clone());
                self.refused = None;
                self.program = Program::Found(n);
            }
            Err(why) => self.refused = Some(why),
        }
    }

    /// Simulates this, as if the user had chosen it.
    pub fn set_up(&mut self, setup: &Setup) {
        self.mode = Some(match &setup.what {
            Voltages::All => Mode::All,
            Voltages::Raise(input) => Mode::Raise(input.clone()),
            Voltages::Rest => Mode::Rest,
            Voltages::Memory => Mode::Memory,
        });
        self.load = setup.load.unwrap_or(LOAD_FF);
    }

    /// The mode in use: what was chosen, if that is possible.
    fn mode(&self, probe: &Probe, circuit: &Circuit) -> Mode {
        let inputs = probe.signals(circuit).0.inputs;
        let known = |n: &String| inputs.iter().any(|p| p.name == *n);
        let is_cell = matches!(probe.memory(circuit), Some(Ram::Cell { .. }));
        match &self.mode {
            Some(Mode::Memory) if is_cell => Mode::Memory,
            Some(Mode::Raise(n)) if known(n) => Mode::Raise(n.clone()),
            Some(m @ (Mode::All | Mode::Rest)) if (1..=MOST_TRIED).contains(&inputs.len()) => {
                m.clone()
            }
            Some(Mode::MySteps) => Mode::MySteps,
            _ if probe.steps().0 > 1 => Mode::MySteps,
            _ if is_cell => Mode::Memory,
            _ if (1..=TRIED_AT_FIRST).contains(&inputs.len()) => Mode::All,
            _ => Mode::MySteps,
        }
    }

    /// Keeps up with the design and the probe. Call every frame while the
    /// panel is shown.
    pub fn refresh(
        &mut self,
        ctx: &egui::Context,
        key: Key,
        probe: &Probe,
        circuit: &Circuit,
        tech: &Technology,
    ) {
        self.look(ctx);
        let ask = Ask {
            key,
            edits: probe.edits(),
            mode: self.mode(probe, circuit),
            step: self.step,
            load: self.load,
        };
        if self.asked.as_ref() != Some(&ask) {
            self.ask(ask, probe, circuit, tech);
        }
        let small = circuit.transistors.len() <= LIVE_TRANSISTORS;
        if (small || self.wanted) && self.job.is_none() && !self.is_done() {
            self.run(ctx, tech);
        }
        let answer = match &self.job {
            Some(job) => match job.answer.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err(RunError::Failed(
                    "The simulation stopped unexpectedly.".into(),
                )),
            },
            None => return,
        };
        self.job = None;
        match answer {
            Ok(curves) => self.show(curves, false, tech),
            Err(e) => self.fail(e.to_string()),
        }
    }

    fn fail(&mut self, why: String) {
        self.failed = Some(why);
        self.shown = None;
    }

    /// Whether what is shown is what was asked for.
    fn is_done(&self) -> bool {
        self.failed.is_some()
            || match (&self.deck, &self.shown) {
                (Ok((bench, _)), Some(shown)) => shown.bench == *bench,
                (Err(_), _) => true,
                _ => false,
            }
    }

    fn ask(&mut self, ask: Ask, probe: &Probe, circuit: &Circuit, tech: &Technology) {
        let same_design = self
            .asked
            .as_ref()
            .is_some_and(|a| (a.key.design, a.key.cell) == (ask.key.design, ask.key.cell));
        let same_circuit = self.asked.as_ref().is_some_and(|a| a.key == ask.key);
        let (pins, _) = probe.signals(circuit);
        let mut drives = probe.drives(circuit);
        let held = |d: &Drive| !pins.inputs.iter().any(|p| p.name == d.name);
        self.inside = match probe.memory(circuit) {
            Some(Ram::Cell { inside, .. }) => Some(inside),
            _ => None,
        };
        let kind = match &ask.mode {
            Mode::MySteps | Mode::Memory => Kind::Steps(ask.step * 1e-9),
            Mode::All | Mode::Rest => {
                let rest = ask.mode == Mode::Rest;
                let mut all = match rest {
                    true => Bench::at_rest(&pins).drives,
                    false => every_combination(&pins),
                };
                let steps = all.first().map_or(1, |d| d.levels.len());
                // Wires that are held stay as they are now.
                for mut d in drives.into_iter().filter(held) {
                    d.levels = vec![d.levels[probe.steps().1]; steps];
                    all.push(d);
                }
                drives = all;
                match rest {
                    true => Kind::Rest,
                    false => Kind::Steps(ask.step * 1e-9),
                }
            }
            Mode::Raise(name) => {
                for d in &mut drives {
                    d.levels = vec![d.levels[probe.steps().1]];
                }
                let at = drives.iter().position(|d| d.name == *name);
                Kind::Sweep(at.unwrap_or(0))
            }
        };
        let cell = probe.memory(circuit);
        let bench = cell.filter(|_| ask.mode == Mode::Memory);
        let bench = bench.and_then(|ram| Bench::write_and_read(&pins, &ram));
        let load = ask.load * 1e-15;
        let bench = match bench {
            Some(b) => Bench { load, kind, ..b },
            None => Bench {
                drives,
                outputs: pins.outputs.iter().flat_map(|p| p.nets.clone()).collect(),
                load,
                kind,
            },
        };
        let deck = bench.deck(circuit, tech).map(|deck| (bench, deck));
        // Which wire is explained makes no difference to the circuit.
        if deck != self.deck || !same_circuit {
            self.job = None;
            self.failed = None;
            self.wanted = false;
            self.deck = deck;
            if !same_circuit || circuit.transistors.len() > LIVE_TRANSISTORS {
                // Its wires may have other numbers now, or it would be out of
                // date until the user asks for the next one.
                self.shown = None;
            }
        }
        if !same_design {
            self.slots = Default::default();
            let pins = pins.outputs.iter().chain(&pins.inputs).take(MOST_CURVES);
            let mut names: Vec<String> = pins.map(|p| p.name.clone()).collect();
            names.sort();
            if let Some(Ram::Cell { inside, .. }) = probe.memory(circuit) {
                let inside = inside.map(|n| circuit.nets.name(n));
                names.retain(|n| !inside.contains(n));
                names.extend(inside);
            }
            for (slot, name) in self.slots.iter_mut().zip(names) {
                *slot = Some(name);
            }
        }
        self.asked = Some(ask);
    }

    /// Starts the simulation, or takes one that is saved.
    fn run(&mut self, ctx: &egui::Context, tech: &Technology) {
        let Ok((_, deck)) = &self.deck else { return };
        match &self.program {
            Program::Unknown | Program::Looking(_) => {}
            Program::Missing => {
                match iclp_academy::saved_curves(deck) {
                    Some(curves) => self.show(curves, true, tech),
                    // The last one was for something else.
                    None => self.shown = None,
                }
            }
            Program::Found(ngspice) => {
                let (send, answer) = channel();
                let stop = Arc::new(AtomicBool::new(false));
                let job = Job {
                    answer,
                    stop: stop.clone(),
                };
                let (ngspice, deck, ctx) = (ngspice.clone(), deck.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let result = ngspice.run(&deck, LIMIT, &|| stop.load(Ordering::Relaxed));
                    let _ = send.send(result);
                    ctx.request_repaint();
                });
                self.job = Some(job);
            }
        }
    }

    fn show(&mut self, curves: Curves, saved: bool, tech: &Technology) {
        let Ok((bench, _)) = &self.deck else { return };
        let supply = tech.supply.unwrap_or(1.0);
        let end = curves.at.last().copied().unwrap_or(1.0);
        let changes = changes(&curves, bench, &bench.outputs, supply);
        let thresholds = match bench.kind {
            Kind::Sweep(_) => thresholds(&curves, &bench.outputs, supply),
            Kind::Steps(_) | Kind::Rest => Vec::new(),
        };
        let like_before = self.shown.as_ref().is_some_and(|s| {
            std::mem::discriminant(&s.bench.kind) == std::mem::discriminant(&bench.kind)
                && s.curves.at.last() == curves.at.last()
        });
        if !like_before {
            self.view = View::all(end);
            self.picked = None;
        }
        let is_memory = self.asked.as_ref().filter(|a| a.mode == Mode::Memory);
        let inside = is_memory.and(self.inside);
        self.shown = Some(Shown {
            readings: inside.map_or(Vec::new(), |i| readings(&curves, bench, i, supply)),
            restless: unsettled(&curves, bench, &bench.outputs, supply),
            bench: bench.clone(),
            curves,
            saved,
            changes,
            thresholds,
        });
    }

    /// For marking a lesson: what the result on show is of, if there is one.
    pub fn result(&self) -> Option<Setup> {
        let shown = self.shown.as_ref().filter(|_| self.is_done())?;
        let what = match shown.bench.kind {
            Kind::Steps(_) if self.asked.as_ref()?.mode == Mode::Memory => Voltages::Memory,
            Kind::Steps(_) => Voltages::All,
            Kind::Sweep(i) => Voltages::Raise(shown.bench.drives.get(i)?.name.clone()),
            Kind::Rest => Voltages::Rest,
        };
        let load = Some(shown.bench.load * 1e15);
        Some(Setup { what, load })
    }

    /// The panel under the canvas.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        probe: &Probe,
        circuit: &Circuit,
        tech: &Technology,
    ) {
        // Keeps its height while there is little to show.
        ui.set_min_height(ui.available_height());
        ui.add_space(2.0);
        self.settings(ui, probe, circuit);
        ui.separator();
        if let Err(why) = &self.deck {
            ui.label(why);
            return;
        }
        if let Some(why) = &self.failed {
            ui.label(why);
            return;
        }
        if self.shown.is_none() {
            match &self.program {
                Program::Missing => self.how_to_install(ui),
                _ if circuit.transistors.len() > LIVE_TRANSISTORS && !self.wanted => {
                    let n = circuit.transistors.len();
                    ui.label(format!(
                        "This circuit has {n} transistors, so it can take a while."
                    ));
                    self.wanted = ui.button("Run").clicked();
                }
                _ => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Simulating\u{2026}");
                    });
                }
            }
            return;
        }
        if let Some(shown) = &self.shown
            && shown.bench.kind == Kind::Rest
        {
            at_rest(ui, shown, circuit, tech);
            return;
        }
        egui::Panel::left("voltage names")
            .resizable(true)
            .default_size(200.0)
            .show(ui, |ui| self.names(ui, probe, circuit));
        egui::Panel::right("voltage measurements")
            .resizable(true)
            .default_size(270.0)
            .show(ui, |ui| self.measurements(ui, circuit, tech));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.plot(ui, circuit, tech));
    }

    /// The line at the top: what to simulate.
    fn settings(&mut self, ui: &mut egui::Ui, probe: &Probe, circuit: &Circuit) {
        let now = self.mode(probe, circuit);
        let inputs = probe.signals(circuit).0.inputs;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Voltages");
            let label = ui.label("Inputs");
            let text = |m: &Mode| match m {
                Mode::MySteps => "My steps".to_owned(),
                Mode::All => "Every combination".to_owned(),
                Mode::Raise(n) => format!("Raise {n} slowly"),
                Mode::Rest => "At rest".to_owned(),
                Mode::Memory => "Write and read".to_owned(),
            };
            let mut mode = now.clone();
            egui::ComboBox::from_id_salt("what to simulate")
                .selected_text(text(&now))
                .show_ui(ui, |ui| {
                    let mut all = vec![Mode::MySteps];
                    if matches!(probe.memory(circuit), Some(Ram::Cell { .. })) {
                        all.push(Mode::Memory);
                    }
                    if (1..=MOST_TRIED).contains(&inputs.len()) {
                        all.extend([Mode::All, Mode::Rest]);
                    }
                    all.extend(inputs.iter().map(|p| Mode::Raise(p.name.clone())));
                    for m in all {
                        let text = text(&m);
                        ui.selectable_value(&mut mode, m, text);
                    }
                })
                .response
                .labelled_by(label.id);
            if mode != now {
                self.mode = Some(mode);
            }
            if !matches!(now, Mode::Raise(_) | Mode::Rest) {
                let label = ui.label("Each step lasts");
                let step = egui::DragValue::new(&mut self.step)
                    .range(0.1..=1000.0)
                    .speed(0.05)
                    .max_decimals(2)
                    .update_while_editing(false)
                    .suffix(" ns");
                ui.add(step).labelled_by(label.id);
            }
            // What is full already doesn't matter.
            if now != Mode::Rest {
                let label = ui.label("Load on each output");
                let load = egui::DragValue::new(&mut self.load)
                    .range(0.0..=10_000.0)
                    .speed(0.2)
                    .max_decimals(1)
                    .update_while_editing(false)
                    .suffix(" fF");
                ui.add(load)
                    .on_hover_text(
                        "What each output has to fill, besides its own wire. The gates of one \
                         small inverter are about 3 fF.",
                    )
                    .labelled_by(label.id);
            }
            if self.job.is_some() {
                ui.spinner();
            }
            if let Program::Found(n) = &self.program {
                ui.label(
                    RichText::new(format!("ngspice {}", n.version))
                        .small()
                        .weak(),
                )
                .on_hover_text(n.path.display().to_string());
            }
        });
        if now == Mode::MySteps && probe.steps().0 < 2 && !inputs.is_empty() {
            let hint = "Click an input on the layout to switch it. Every click is a step.";
            ui.label(RichText::new(hint).small().weak());
        }
        if self.shown.as_ref().is_some_and(|s| s.saved) {
            let note = "Worked out earlier with ngspice, for this lesson. To simulate your own \
                        circuits, install ngspice.";
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(note).small().weak());
                ui.menu_button("How?", |ui| {
                    ui.set_max_width(420.0);
                    self.how_to_install(ui);
                });
            });
        }
    }

    fn how_to_install(&mut self, ui: &mut egui::Ui) {
        ui.label(
            "Real voltages are worked out by ngspice, a free program that isn't part of ICLP. It \
             isn't installed yet, or ICLP can't find it.",
        );
        ui.add_space(4.0);
        if cfg!(windows) {
            ui.label("Download the file for Windows (64 bit), and unpack it to C:\\, so that you get C:\\Spice64.");
        } else if cfg!(target_os = "macos") {
            ui.label("With Homebrew (brew.sh), type this in the Terminal:");
            ui.code("brew install ngspice");
        } else {
            ui.label("Install the package ngspice. On Debian, Ubuntu and Mint, type this:");
            ui.code("sudo apt install ngspice");
        }
        ui.hyperlink_to(
            "ngspice's download page",
            "https://ngspice.sourceforge.io/download.html",
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Look again").clicked() {
                self.program = Program::Unknown;
            }
            if ui.button("Show ICLP where it is\u{2026}").clicked() {
                self.choose();
            }
        });
        if let Some(why) = &self.refused {
            ui.label(why);
        }
    }

    /// The wires that can be shown: the pins, and the one that was clicked.
    fn signals(probe: &Probe, circuit: &Circuit, curves: &Curves) -> Vec<(String, usize)> {
        let (pins, watched) = probe.signals(circuit);
        let pins = pins.inputs.iter().chain(&pins.outputs);
        let mut out: Vec<(String, usize)> = pins.map(|p| (p.name.clone(), p.nets[0])).collect();
        if let Some(Ram::Cell { inside, .. }) = probe.memory(circuit) {
            // They may have names of their own.
            for n in inside
                .into_iter()
                .filter(|n| out.iter().all(|s| s.1 != *n))
                .collect::<Vec<_>>()
            {
                out.push((circuit.nets.name(n), n));
            }
        }
        // A supply has no curve.
        if let Some(net) = watched.filter(|n| curves.net(*n).is_some()) {
            let name = circuit.nets.name(net);
            if !out.iter().any(|s| s.0 == name) {
                out.push((name, net));
            }
        }
        out
    }

    /// The list of wires, to choose the curves from.
    fn names(&mut self, ui: &mut egui::Ui, probe: &Probe, circuit: &Circuit) {
        let Some(shown) = &self.shown else { return };
        let all = Volts::signals(probe, circuit, &shown.curves);
        // A wire that was clicked before may be on show still.
        let is_there = |n: &String| find(circuit, n).is_some_and(|i| shown.curves.net(i).is_some());
        let (mut slots, mut together) = (self.slots.clone(), self.together);
        for slot in &mut slots {
            slot.take_if(|n| !is_there(n));
        }
        // A wire that was just clicked is shown if there is room.
        let watched = probe.signals(circuit).1.map(|n| circuit.nets.name(n));
        if watched != self.watched
            && let Some(name) = &watched
            && is_there(name)
            && !slots.contains(&watched)
            && let Some(free) = slots.iter_mut().find(|s| s.is_none())
        {
            *free = Some(name.clone());
        }
        let mut names: Vec<String> = all.iter().map(|s| s.0.clone()).collect();
        let extra = slots.iter().flatten().filter(|s| !names.contains(s));
        let extra: Vec<String> = extra.cloned().collect();
        names.extend(extra);
        let raises = matches!(shown.bench.kind, Kind::Sweep(_));
        egui::ScrollArea::vertical()
            .id_salt("voltage list")
            .auto_shrink(false)
            .show(ui, |ui| {
                egui::Grid::new("voltages").num_columns(4).show(ui, |ui| {
                    ui.label("");
                    ui.label("");
                    ui.label(RichText::new("at 1").small().weak());
                    ui.label(RichText::new("at 2").small().weak());
                    ui.end_row();
                    for name in &names {
                        let slot = slots.iter().position(|s| s.as_ref() == Some(name));
                        let mut on = slot.is_some();
                        let free = slots.iter().position(Option::is_none);
                        let net = find(circuit, name);
                        let curve = net.and_then(|n| shown.curves.net(n));
                        let can = curve.is_some() && (on || free.is_some());
                        let tick = ui.add_enabled(can, egui::Checkbox::new(&mut on, name));
                        let why = match curve {
                            Some(_) => "Take another one away first.",
                            None => "It isn't joined to a transistor.",
                        };
                        if tick.on_disabled_hover_text(why).changed() {
                            match (slot, free) {
                                (Some(i), _) => slots[i] = None,
                                (None, Some(i)) => slots[i] = Some(name.clone()),
                                _ => {}
                            }
                        }
                        match slot {
                            Some(i) => scope::key(ui, scope::color(ui, i)),
                            None => drop(ui.label("")),
                        }
                        for at in self.view.cursors {
                            let value = curve.map(|c| volts(shown.curves.value(c, at)));
                            ui.label(value.unwrap_or_default());
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(4.0);
                let several = slots.iter().flatten().count() > 1;
                let mut on = self.together(raises);
                let tick = egui::Checkbox::new(&mut on, "On the same axes");
                if ui.add_enabled(several, tick).changed() {
                    together = Some(on);
                }
                let hint = "Click a wire on the layout to see its voltage too.";
                ui.label(RichText::new(hint).small().weak());
            });
        (self.slots, self.together) = (slots, together);
        self.watched = watched;
    }

    /// Whether to draw all curves on the same axes: if there are only a few.
    fn together(&self, raises: bool) -> bool {
        let few = self.slots.iter().flatten().count() <= 3;
        self.together.unwrap_or(few || raises)
    }

    fn plot(&mut self, ui: &mut egui::Ui, circuit: &Circuit, tech: &Technology) {
        let Some(shown) = &self.shown else { return };
        let supply = tech.supply.unwrap_or(1.0);
        let raises = matches!(shown.bench.kind, Kind::Sweep(_));
        let together = self.together(raises);
        let mut lanes: Vec<Lane> = Vec::new();
        for (slot, name) in self.slots.iter().enumerate() {
            let Some(name) = name else { continue };
            let Some(values) = find(circuit, name).and_then(|n| shown.curves.net(n)) else {
                continue;
            };
            let line = Line { name, slot, values };
            match lanes.last_mut().filter(|_| together) {
                Some(lane) => lane.lines.push(line),
                None => lanes.push(Lane {
                    lines: vec![line],
                    low: -0.1 * supply,
                    high: 1.1 * supply,
                    top: supply,
                    unit: volts,
                    share: 1.0,
                }),
            }
        }
        let voltages = lanes.len().max(1) as f32;
        let most = shown.curves.supply.iter().copied().fold(1e-6, f64::max);
        let least = shown.curves.supply.iter().copied().fold(0.0, f64::min);
        lanes.push(Lane {
            lines: vec![Line {
                name: "Supply current",
                slot: MOST_CURVES,
                values: &shown.curves.supply,
            }],
            low: least * 1.1,
            high: most * 1.1,
            top: most,
            unit: amps,
            share: (voltages * 0.4).max(1.0f32.min(voltages) * 0.4),
        });
        let axis: &dyn Fn(f64) -> String = if raises { &volts } else { &seconds };
        let before = self.view.cursors;
        scope::show(
            ui,
            &shown.curves,
            &lanes,
            &mut self.view,
            axis,
            supply / 2.0,
        );
        if self.view.cursors != before {
            self.picked = None;
        }
    }

    fn measurements(&mut self, ui: &mut egui::Ui, circuit: &Circuit, tech: &Technology) {
        let Some(shown) = &self.shown else { return };
        let supply = tech.supply.unwrap_or(1.0);
        let [a, b] = self.view.cursors;
        let raises = matches!(shown.bench.kind, Kind::Sweep(_));
        let axis = if raises { volts } else { seconds };
        ui.label(format!("Line 1 is at {}, line 2 at {}.", axis(a), axis(b)));
        ui.horizontal(|ui| {
            ui.label("Between them:");
            ui.strong(axis((b - a).abs()));
        });
        if !raises {
            let (energy, most) = supplied(&shown.curves, a.min(b), a.max(b), supply);
            ui.label(format!(
                "In that time the supply gave {}, and at most {}.",
                joules(energy),
                amps(most)
            ))
            .on_hover_text(
                "Most of it fills the outputs with charge. The dark line at the bottom of the \
                 plot shows the current out of VDD.",
            );
        }
        ui.separator();
        let end = shown.curves.at.last().copied().unwrap_or(1.0);
        let way = |rises: bool| if rises { "rises" } else { "falls" };
        let mut rows: Vec<(String, f64, f64)> = Vec::new();
        for r in &shown.readings {
            let (inside, top, most) = r.lifted;
            let name = circuit.nets.name(inside);
            let text = format!("Reading lifts the 0 on {name} to {}.", volts(most));
            rows.push((text, r.from, top));
            let line = circuit.nets.name(r.line.0);
            if let Some(at) = r.line.1 {
                let after = seconds(at - r.from);
                let text = format!("{line} is down to half {after} after the word line opens.");
                rows.push((text, r.from, at));
            }
        }
        let changes = shown.changes.iter();
        for c in changes.filter(|_| shown.readings.is_empty()) {
            let cause = |i: &usize| {
                let d = &shown.bench.drives[*i];
                format!("{} {}", d.name, way(d.levels[c.step]))
            };
            let causes: Vec<String> = c.causes.iter().map(cause).collect();
            let slope = c
                .slope
                .map_or(String::new(), |s| format!(" It takes {}.", seconds(s)));
            let text = format!(
                "{} {} {} after {}.{slope}",
                circuit.nets.name(c.net),
                way(c.rises),
                seconds(c.delay()),
                causes.join(" and "),
            );
            rows.push((text, c.from, c.to));
        }
        if let Kind::Sweep(i) = shown.bench.kind {
            for t in &shown.thresholds {
                let text = format!(
                    "{} {} when {} passes {}.",
                    circuit.nets.name(t.net),
                    way(t.rises),
                    shown.bench.drives[i].name,
                    volts(t.at)
                );
                rows.push((text, supply / 2.0, t.at));
            }
        }
        if shown.restless {
            ui.label("An output was still changing when a step ended. Make the steps longer.");
        }
        if rows.is_empty() {
            ui.label("No output changes here.");
            return;
        }
        let hint = match raises {
            true => "Click one to see it. A wire changes when it passes half of the supply.",
            false => {
                "Click one to see it. Delays are from halfway to halfway, and how long a change \
                 takes is from a tenth to nine tenths."
            }
        };
        ui.label(RichText::new(hint).small().weak());
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt("voltage changes")
            .auto_shrink(false)
            .show(ui, |ui| {
                for (i, (text, from, to)) in rows.iter().enumerate() {
                    let button = egui::Button::selectable(self.picked == Some(i), text)
                        .wrap()
                        .min_size(egui::vec2(ui.available_width(), 0.0));
                    if ui.add(button).clicked() {
                        chosen = Some((i, *from, *to));
                    }
                }
            });
        if let Some((i, from, to)) = chosen {
            match raises {
                true => self.view.cursors = [from, to],
                false => self.view.measure(from, to, end),
            }
            self.picked = Some(i);
        }
    }
}

/// What flows for every combination of the inputs, when nothing changes.
fn at_rest(ui: &mut egui::Ui, shown: &Shown, circuit: &Circuit, tech: &Technology) {
    let supply = tech.supply.unwrap_or(1.0);
    ui.label(
        "When nothing changes, only what leaks through transistors that are off comes out of VDD.",
    );
    ui.add_space(4.0);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            let columns = shown.bench.drives.len() + shown.bench.outputs.len() + 2;
            egui::Grid::new("at rest")
                .num_columns(columns)
                .striped(true)
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    for d in &shown.bench.drives {
                        ui.strong(&d.name);
                    }
                    for net in &shown.bench.outputs {
                        ui.strong(circuit.nets.name(*net));
                    }
                    ui.strong("Current");
                    ui.strong("Power");
                    ui.end_row();
                    for (step, current) in shown.curves.supply.iter().enumerate() {
                        for d in &shown.bench.drives {
                            let high = d.levels.get(step) == Some(&true);
                            ui.label(if high { "1" } else { "0" });
                        }
                        for net in &shown.bench.outputs {
                            let v = shown.curves.net(*net).and_then(|c| c.get(step));
                            ui.label(v.map_or(String::new(), |v| volts(*v)));
                        }
                        ui.label(with_prefix(*current, "A"));
                        ui.label(with_prefix(current * supply, "W"));
                        ui.end_row();
                    }
                });
        });
}

/// The wire with this name, as [`iclp_extract::Nets::name`] writes it.
fn find(circuit: &Circuit, name: &str) -> Option<usize> {
    (0..circuit.nets.len()).find(|i| circuit.nets.name(*i) == name)
}

/// A value with the prefix that keeps the number short.
fn with_prefix(value: f64, unit: &str) -> String {
    const PREFIXES: [(f64, &str); 7] = [
        (1.0, ""),
        (1e-3, "m"),
        (1e-6, "\u{b5}"),
        (1e-9, "n"),
        (1e-12, "p"),
        (1e-15, "f"),
        (1e-18, "a"),
    ];
    let size = value.abs();
    let fits = PREFIXES.iter().find(|p| size >= p.0 * 0.9995);
    let Some((scale, prefix)) = fits else {
        return format!("0\u{a0}{unit}");
    };
    let v = value / scale;
    let digits = match v.abs() {
        v if v < 9.995 => 2,
        v if v < 99.95 => 1,
        _ => 0,
    };
    let mut text = format!("{v:.digits$}");
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    // This space keeps the number and its unit on the same line.
    format!("{text}\u{a0}{prefix}{unit}")
}

fn seconds(v: f64) -> String {
    with_prefix(v, "s")
}

fn amps(v: f64) -> String {
    match v.abs() < 1e-12 {
        true => "0\u{a0}A".into(),
        false => with_prefix(v, "A"),
    }
}

fn joules(v: f64) -> String {
    match v.abs() < 1e-18 {
        true => "0\u{a0}J".into(),
        false => with_prefix(v, "J"),
    }
}

/// Voltages all in volts, so that they are easy to compare.
fn volts(v: f64) -> String {
    let v = if v.abs() < 0.0005 { 0.0 } else { v };
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text}\u{a0}V")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_results_are_only_shown_for_what_they_are_of() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let lesson = iclp_academy::bundled();
        let lesson = lesson.iter().find(|l| l.id == "C07.5").unwrap();
        let (lib, cell) = lesson.layout_at(2).to_library(&tech);
        let circuit = iclp_extract::circuit(&lib, cell, &tech);
        let key = Key {
            design: 1,
            revision: 1,
            cell,
        };
        let mut probe = Probe::default();
        probe.start();
        probe.show_volts();
        probe.refresh(key, &circuit, &tech);
        let ctx = egui::Context::default();
        let mut v = Volts::without_ngspice();
        v.refresh(&ctx, key, &probe, &circuit, &tech);
        let all = Setup {
            what: Voltages::All,
            load: Some(LOAD_FF),
        };
        assert!(all.is_met_by(&v.result().unwrap()));
        assert_eq!(v.shown.as_ref().unwrap().changes.len(), 2);
        let raise = Setup {
            what: Voltages::Raise("A".into()),
            load: None,
        };
        v.set_up(&raise);
        v.refresh(&ctx, key, &probe, &circuit, &tech);
        let shown = v.result().unwrap();
        assert!(raise.is_met_by(&shown) && !all.is_met_by(&shown));
        v.load = 7.0;
        v.refresh(&ctx, key, &probe, &circuit, &tech);
        assert!(v.result().is_none() && v.shown.is_none());
    }

    #[test]
    fn values_are_short_and_have_units() {
        let plain = |text: String| text.replace('\u{a0}', " ");
        assert_eq!(plain(seconds(24.94e-12)), "24.9 ps");
        assert_eq!(plain(seconds(1.05e-9)), "1.05 ns");
        assert_eq!(plain(seconds(-3e-12)), "-3 ps");
        assert_eq!(plain(seconds(0.0)), "0 s");
        assert_eq!(plain(seconds(100e-12)), "100 ps");
        assert_eq!(plain(amps(2.5e-13)), "0 A");
        assert_eq!(plain(volts(0.8321)), "0.832 V");
        assert_eq!(plain(volts(-0.0001)), "0 V");
        assert_eq!(plain(joules(12.34e-15)), "12.3 fJ");
    }
}
