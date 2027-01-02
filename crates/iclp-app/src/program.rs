// SPDX-License-Identifier: GPL-2.0-or-later
//! The screen for RISC-V programs: the text on one side, and the processor that
//! runs it on the other, with its registers and its memory.
//!
//! There is nothing to build or to save. The program is ready to run whenever
//! it is right, and what was written last is still there the next time.

mod debug;

pub use debug::{Action, Place};

use crate::files;
use eframe::egui::{self, Color32, FontId, Key, Modifiers, RichText, Stroke};
use iclp_cpu::{Circuit, Cpu, Debugger, Outcome};
use iclp_riscv::{
    DATA, Effect, Format, Instruction, MEMORY, Machine, Op, Part, Problem, Program, REGISTERS,
    Stop, assemble,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Programs to start from.
const EXAMPLES: [(&str, &str); 6] = [
    (
        "Add up 1 to 10",
        include_str!("../../../examples/programs/sum.s"),
    ),
    (
        "Print a text",
        include_str!("../../../examples/programs/hello.s"),
    ),
    (
        "Multiply",
        include_str!("../../../examples/programs/multiply.s"),
    ),
    (
        "Fibonacci numbers",
        include_str!("../../../examples/programs/fibonacci.s"),
    ),
    (
        "Sort a list",
        include_str!("../../../examples/programs/sort.s"),
    ),
    (
        "Greatest common divisor",
        include_str!("../../../examples/programs/gcd.s"),
    ),
];

/// The text of an example, without the line about its licence.
fn example(i: usize) -> String {
    let text = EXAMPLES[i].1.replace("\r\n", "\n");
    let rest = text.split_once('\n').filter(|t| t.0.contains("SPDX"));
    rest.map_or(text.clone(), |t| t.1.to_owned())
}

const RUN: Key = Key::F5;
const STEP: Key = Key::F10;

/// How quickly a program runs by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Speed {
    Slow,
    Medium,
    Full,
}

impl Speed {
    const ALL: [(Speed, &'static str); 3] = [
        (Speed::Slow, "Slow"),
        (Speed::Medium, "Medium"),
        (Speed::Full, "Full speed"),
    ];

    /// Instructions in a second. None if it's as many as possible.
    fn rate(self) -> Option<f32> {
        match self {
            Speed::Slow => Some(2.0),
            Speed::Medium => Some(15.0),
            Speed::Full => None,
        }
    }
}

/// At full speed, how many instructions run between two frames.
const MOST_AT_ONCE: u32 = 200_000;

/// How numbers are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    Decimal,
    Hex,
    Binary,
}

impl Base {
    const ALL: [(Base, &'static str); 3] = [
        (Base::Decimal, "Decimal"),
        (Base::Hex, "Hex"),
        (Base::Binary, "Binary"),
    ];

    pub fn write(self, n: u32) -> String {
        match self {
            Base::Decimal => (n as i32).to_string().replace('-', "\u{2212}"),
            Base::Hex => format!("{n:08X}"),
            Base::Binary => {
                let bits = format!("{n:032b}");
                let bytes: Vec<&str> = (0..4).map(|i| &bits[8 * i..8 * i + 8]).collect();
                bytes.join(" ")
            }
        }
    }
}

/// How much of a frame goes into a circuit that runs a program.
const FRAME: Duration = Duration::from_millis(12);

/// A processor of the learner's that runs the program.
struct Trial {
    /// The name of its cell.
    name: String,
    cpu: Debugger,
    /// It hasn't been stopped.
    running: bool,
}

/// What to do with the learner's own processor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// Run the whole program on it.
    Test,
    /// Go through the program from the start.
    Debug,
    /// Look at where it is now.
    Look,
}

/// What to do once the learner has said that their program may go.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Replace {
    Example(usize),
    Open,
    File(PathBuf),
    Empty,
}

/// The state of the screen.
pub struct Programs {
    /// It is showing.
    pub on: bool,
    /// It belongs to a lesson, so the program comes from there.
    lesson: bool,
    /// It has just come to its end.
    ended: bool,
    text: String,
    /// The text that is safe in a file, or that is an example.
    saved: String,
    /// The text that `made` was made from.
    read: Option<String>,
    made: Result<Program, Vec<Problem>>,
    cpu: Machine,
    /// What the learner has asked of their own processor.
    wanted: Option<Want>,
    /// Their processor, or why it can't run anything.
    trial: Option<Result<Trial, String>>,
    /// It is going on by itself.
    running: bool,
    /// The clock is running in the debugger.
    cycling: bool,
    /// Part of an instruction that is due, when it runs slowly.
    due: f32,
    speed: Speed,
    base: Base,
    /// Lines to stop at, counted from 1.
    stops: BTreeSet<usize>,
    /// Where Save writes.
    path: Option<PathBuf>,
    /// The line in use has to be on screen.
    follow: bool,
    /// The address that the memory should show first.
    look_at: Option<u32>,
    replace: Option<Replace>,
    /// Something that went wrong with a file.
    error: Option<String>,
    /// Where the text is kept between runs of ICLP. None in tests.
    kept: Option<PathBuf>,
    /// What is in that file.
    keeps: String,
}

impl Programs {
    /// Starts with what is in the file, if there is one.
    pub fn new(kept: Option<PathBuf>) -> Programs {
        let old = kept.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
        let first = example(0);
        let text = old.filter(|t| !t.trim().is_empty()).unwrap_or(first);
        // It is saved if it is still the same in the file that it came from.
        let path = kept.as_ref().map(|p| p.with_extension("path"));
        let path = path.and_then(|p| std::fs::read_to_string(p).ok());
        let path = path
            .map(|p| PathBuf::from(p.trim()))
            .filter(|p| p.is_file());
        let there = path.as_ref().and_then(|p| read(p).ok());
        let is_example = (0..EXAMPLES.len()).any(|i| example(i) == text);
        let saved = there.or(is_example.then(|| text.clone()));
        let empty = Program::default();
        let mut out = Programs {
            on: false,
            lesson: false,
            ended: false,
            saved: saved.unwrap_or_default(),
            keeps: text.clone(),
            text,
            read: None,
            cpu: Machine::new(&empty),
            made: Ok(empty),
            wanted: None,
            trial: None,
            running: false,
            cycling: false,
            due: 0.0,
            speed: Speed::Medium,
            base: Base::Decimal,
            stops: BTreeSet::new(),
            path,
            follow: false,
            look_at: None,
            replace: None,
            error: None,
            kept,
        };
        out.follow_text();
        out
    }

    /// The one that lessons use. The learner's own program isn't touched.
    pub fn for_lessons() -> Programs {
        Programs {
            lesson: true,
            ..Programs::new(None)
        }
    }

    /// Shows a program of a lesson.
    pub fn begin(&mut self, text: &str) {
        self.set_text(text.trim_start_matches('\n').to_owned(), None);
        self.look_at = Some(DATA);
        self.ended = false;
    }

    /// Shows a program, and what it does when it runs.
    pub fn demonstrate(&mut self, text: &str) {
        self.begin(text);
        self.cpu.run(1_000_000);
        self.ended = true;
        self.show_change();
    }

    /// The program and the processor, once each time it comes to its end.
    pub fn just_ended(&mut self) -> Option<(&Program, &Machine)> {
        let ended = std::mem::take(&mut self.ended);
        self.made
            .as_ref()
            .ok()
            .filter(|_| ended)
            .map(|p| (p, &self.cpu))
    }

    /// The name of something on this screen.
    fn id(&self, what: &str) -> egui::Id {
        egui::Id::unique(what).with(self.lesson)
    }

    /// Goes on with what is in the file, unless a program was opened already.
    pub fn remember(&mut self, kept: Option<PathBuf>) {
        let opened = self.path.take().filter(|_| self.on);
        *self = Programs::new(kept);
        if let Some(path) = opened {
            self.on = true;
            self.open_file(path);
        }
    }

    /// Writes the program down, for the next time.
    pub fn keep(&mut self) {
        let Some(file) = &self.kept else { return };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let path = file.with_extension("path");
        let _ = match &self.path {
            Some(p) => std::fs::write(path, p.to_string_lossy().as_bytes()),
            None => std::fs::remove_file(path),
        };
        if self.text != self.keeps && std::fs::write(file, &self.text).is_ok() {
            self.keeps = self.text.clone();
        }
    }

    /// Hides it.
    pub fn close(&mut self) {
        self.on = false;
        self.running = false;
        self.keep();
    }

    /// Whether replacing the text would lose something.
    fn is_dirty(&self) -> bool {
        !self.text.trim().is_empty() && self.text != self.saved
    }

    fn set_text(&mut self, text: String, path: Option<PathBuf>) {
        self.saved = text.clone();
        self.text = text;
        self.path = path;
        self.stops.clear();
        self.error = None;
        self.follow_text();
        self.follow = true;
        self.keep();
    }

    /// Reads the text again if it has changed, and starts from the beginning.
    fn follow_text(&mut self) {
        if self.read.as_deref() == Some(&self.text) {
            return;
        }
        self.read = Some(self.text.clone());
        self.made = assemble(&self.text);
        self.restart();
        self.follow = false;
    }

    fn restart(&mut self) {
        self.running = false;
        self.cycling = false;
        self.trial = None;
        self.due = 0.0;
        self.follow = true;
        match &self.made {
            Ok(program) => self.cpu = Machine::new(program),
            Err(_) => self.cpu = Machine::new(&Program::default()),
        }
    }

    fn program(&self) -> Option<&Program> {
        self.made.as_ref().ok().filter(|p| !p.code.is_empty())
    }

    /// The line of the next instruction, counted from 1.
    fn line(&self) -> Option<usize> {
        self.program()?.at(self.cpu.pc()).map(|p| p.line)
    }

    /// Whether it has come to an end that it can't go on from.
    fn is_over(&self) -> bool {
        !matches!(self.cpu.stop(), None | Some(Stop::Break))
    }

    fn run_or_pause(&mut self) {
        if self.running {
            self.running = false;
        } else if self.program().is_some() {
            if self.is_over() {
                self.restart();
            }
            self.running = true;
            self.trial = None;
            self.due = 1.0;
        }
    }

    fn step(&mut self) {
        self.running = false;
        self.trial = None;
        if self.program().is_some() && !self.is_over() {
            self.cpu.step();
            self.ended = self.is_over();
        }
        self.show_change();
    }

    fn step_back(&mut self) {
        self.running = false;
        self.cpu.step_back();
        self.show_change();
    }

    /// Keeps what just happened in view.
    fn show_change(&mut self) {
        self.follow = true;
        let touched = self.cpu.last().and_then(|e| e.stored.or(e.loaded));
        if let Some((at, ..)) = touched {
            self.look_at = Some(at);
        }
    }

    /// What the learner has just asked of their own processor.
    pub fn wants_circuit(&mut self) -> Option<Want> {
        self.wanted.take()
    }

    /// Starts the program on a circuit, whose cell has this name.
    pub fn try_on(&mut self, name: &str, circuit: Result<Circuit, String>) {
        self.restart();
        let Some(program) = self.program() else {
            return;
        };
        let cpu = circuit.and_then(|c| Cpu::new(c, program));
        self.trial = Some(cpu.map(|cpu| Trial {
            name: name.to_owned(),
            cpu: Debugger::new(cpu),
            running: true,
        }));
    }

    /// Whether the learner's own processor is at work.
    fn is_trying(&self) -> bool {
        matches!(&self.trial, Some(Ok(t)) if t.running)
    }

    /// Lets the learner's processor go on for a while.
    fn go_on_trying(&mut self, time: Duration) {
        let Some(Ok(t)) = self
            .trial
            .as_mut()
            .filter(|t| t.as_ref().is_ok_and(|t| t.running))
        else {
            return;
        };
        let start = Instant::now();
        while t.running && start.elapsed() < time {
            t.running = t.cpu.step() && t.cpu.outcome().is_none();
        }
        if !t.running {
            self.follow = true;
        }
    }

    /// The line where the learner's processor went wrong.
    fn wrong_line(&self) -> Option<usize> {
        let Some(Ok(t)) = &self.trial else {
            return None;
        };
        match t.cpu.outcome() {
            Some(Outcome::Wrong(m)) => self.program()?.at(m.pc).map(|p| p.line),
            _ => None,
        }
    }

    /// What the learner's processor has done.
    fn trial(&self, ui: &mut egui::Ui, trial: &Result<Trial, String>) -> Option<Want> {
        let red = ui.visuals().error_fg_color;
        let t = match trial {
            Ok(t) => t,
            Err(why) => {
                ui.strong("Your CPU can't run a program yet");
                ui.colored_label(red, why);
                return None;
            }
        };
        ui.strong(format!("On your CPU, {}", t.name));
        let done = t.cpu.cpu().reference();
        if !done.output().is_empty() {
            ui.add(egui::Label::new(RichText::new(done.output()).monospace()).extend());
        }
        let count = |n: u64, what: &str| match n {
            1 => format!("1 {what}"),
            n => format!("{n} {what}s"),
        };
        let cycles = count(t.cpu.cpu().cycles(), "clock cycle");
        match t.cpu.outcome() {
            None if t.running => ui.label(format!("{cycles} so far, and all is right")),
            None => ui.label(format!("Stopped after {cycles}. All was right so far.")),
            Some(Outcome::Done(_)) => {
                let steps = count(done.steps(), "instruction");
                let good = Color32::from_rgb(60, 160, 80);
                ui.colored_label(good, format!("Every step was right: {steps} in {cycles}."))
            }
            Some(Outcome::Fault(why)) => {
                ui.label("Your CPU did everything right, but the program itself doesn't work.");
                ui.colored_label(red, why)
            }
            Some(Outcome::Wrong(m)) => {
                let line = self.wrong_line();
                let line = line.map_or(String::new(), |l| format!(", line {l}"));
                let here = format!("Something is different in clock cycle {}{line}", m.cycle);
                ui.colored_label(red, here);
                if !m.instruction.is_empty() {
                    ui.monospace(&m.instruction);
                }
                ui.add(egui::Label::new(&m.what).wrap());
                let tip = "See the wires of your CPU as they were when it went wrong";
                let look = ui.button("Show Me on My CPU").on_hover_text(tip);
                return look.clicked().then_some(Want::Look);
            }
        };
        None
    }

    /// Goes on, if it is running. `time` is what has passed since the last time.
    fn go_on(&mut self, time: f32) {
        if !self.running {
            return;
        }
        let count = match self.speed.rate() {
            Some(rate) => {
                self.due = (self.due + time * rate).min(rate.max(1.0));
                let whole = self.due.floor();
                self.due -= whole;
                whole as u32
            }
            None => MOST_AT_ONCE,
        };
        for _ in 0..count {
            let goes_on = self.cpu.step();
            let line = self.program().and_then(|p| p.at(self.cpu.pc()));
            let stops =
                !self.stops.is_empty() && line.is_some_and(|p| self.stops.contains(&p.line));
            if !goes_on || stops {
                self.running = false;
                self.ended = self.is_over();
                break;
            }
        }
        if count > 0 && (self.speed != Speed::Full || !self.running) {
            self.show_change();
        }
    }

    // ------------------------------------------------------------- files

    /// Asks for a program to open, or first whether this one may go.
    pub fn open(&mut self) {
        self.ask(Replace::Open);
    }

    fn ask(&mut self, what: Replace) {
        match self.is_dirty() {
            true => self.replace = Some(what),
            false => self.replace_by(&what),
        }
    }

    fn replace_by(&mut self, what: &Replace) {
        self.replace = None;
        match what {
            Replace::Example(i) => self.set_text(example(*i), None),
            Replace::Empty => self.set_text(String::new(), None),
            Replace::File(path) => self.open_path(path.clone()),
            Replace::Open => {
                let picked = rfd::FileDialog::new()
                    .set_title("Open a program")
                    .add_filter("RISC-V program", &["s", "S", "asm"])
                    .pick_file();
                if let Some(path) = picked {
                    self.open_path(path);
                }
            }
        }
    }

    /// Opens a program from elsewhere.
    pub fn open_file(&mut self, path: PathBuf) {
        self.ask(Replace::File(path));
    }

    fn open_path(&mut self, path: PathBuf) {
        match read(&path) {
            Ok(text) => self.set_text(text, Some(path)),
            Err(e) => self.error = Some(format!("Could not open {}: {e}", path.display())),
        }
    }

    /// Saves the program where it came from, or asks where. Returns whether it
    /// is saved.
    pub fn save(&mut self, elsewhere: bool) -> bool {
        let known = self.path.clone().filter(|_| !elsewhere);
        let path = known.or_else(|| {
            let picked = rfd::FileDialog::new()
                .set_title("Save this program")
                .add_filter("RISC-V program", &["s"])
                .set_file_name("program.s")
                .save_file();
            picked.map(|p| files::with_extension(p, "s"))
        });
        let Some(path) = path else { return false };
        match std::fs::write(&path, &self.text) {
            Ok(()) => {
                self.saved = self.text.clone();
                self.path = Some(path);
                self.error = None;
                self.keep();
                true
            }
            Err(e) => {
                self.error = Some(format!("Could not save {}: {e}", path.display()));
                false
            }
        }
    }

    // ------------------------------------------------------------ screen

    /// Draws the buttons above it. Returns true if it should close.
    pub fn toolbar(&mut self, ui: &mut egui::Ui) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            let tip = "Go back to the layout. Your program stays here.";
            if !self.lesson {
                close = ui.button("Back to the Design").on_hover_text(tip).clicked();
                ui.separator();
            }
            let ready = self.program().is_some();
            let label = if self.running { "Pause" } else { "Run" };
            let run = ui.add_enabled(ready, egui::Button::new(label));
            if run
                .on_hover_text("F5: run the program. It pauses at lines that have a red dot")
                .clicked()
            {
                self.run_or_pause();
            }
            let can_step = ready && !self.is_over();
            let step = ui.add_enabled(can_step, egui::Button::new("Step"));
            if step.on_hover_text("F10: run one instruction").clicked() {
                self.step();
            }
            let back = self.cpu.last().is_some();
            let back = ui.add_enabled(back, egui::Button::new("Step Back"));
            let tip = "Shift+F10: take the last instruction back";
            if back.on_hover_text(tip).clicked() {
                self.step_back();
            }
            let again = ui.add_enabled(ready, egui::Button::new("Start Again"));
            if again.on_hover_text("Go back to the beginning").clicked() {
                self.restart();
            }
            ui.separator();
            self.speeds(ui, "program speed");
            if self.lesson {
                return;
            }
            ui.separator();
            if self.is_trying() {
                if ui.button("Stop My CPU").clicked()
                    && let Some(Ok(t)) = &mut self.trial
                {
                    t.running = false;
                }
            } else {
                let mine = ui.add_enabled(ready, egui::Button::new("Test My CPU"));
                let tip = "Run the program on the CPU in the open schematic, and compare every \
                           step with what should happen";
                if mine.on_hover_text(tip).clicked() {
                    self.wanted = Some(Want::Test);
                }
            }
            let slowly = ui.add_enabled(ready, egui::Button::new("Debug My CPU"));
            let tip = "Go through the program one clock cycle at a time, and see the wires of \
                       your CPU light up";
            if slowly.on_hover_text(tip).clicked() {
                self.wanted = Some(Want::Debug);
            }
            ui.separator();
            ui.menu_button("Examples", |ui| {
                for (i, (name, _)) in EXAMPLES.iter().enumerate() {
                    if ui.button(*name).clicked() {
                        self.ask(Replace::Example(i));
                    }
                }
                ui.separator();
                if ui.button("Empty").clicked() {
                    self.ask(Replace::Empty);
                }
            });
            if ui.button("Open\u{2026}").clicked() {
                self.open();
            }
            if ui.button("Save\u{2026}").clicked() {
                self.save(true);
            }
        });
        close
    }

    /// What goes at the bottom of the window.
    pub fn status(&self) -> String {
        match (&self.made, self.cpu.stop()) {
            (Err(p), _) if p.len() == 1 => "1 line to fix".into(),
            (Err(p), _) => format!("{} lines to fix", p.len()),
            (Ok(p), _) if p.code.is_empty() => "There are no instructions yet".into(),
            _ if self.running => format!("Running  ·  {} instructions so far", self.cpu.steps()),
            (_, Some(stop)) if !matches!(stop, Stop::Fault(_)) => {
                format!("{stop}  {} instructions", self.cpu.steps())
            }
            (_, Some(_)) => "It stopped because something went wrong".into(),
            _ if self.cpu.steps() == 0 => "Ready to run".into(),
            _ => format!("Paused after {} instructions", self.cpu.steps()),
        }
    }

    /// Draws everything.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let pressed = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
        if self.replace.is_none() {
            // With Shift first, as it would match without as well.
            if pressed(Modifiers::SHIFT, STEP) {
                self.step_back();
            }
            if pressed(Modifiers::NONE, STEP) {
                self.step();
            }
            if pressed(Modifiers::NONE, RUN) {
                self.run_or_pause();
            }
        }
        self.go_on(ctx.input(|i| i.stable_dt).min(0.5));
        self.go_on_trying(FRAME);
        if self.running || self.is_trying() {
            ctx.request_repaint();
        }
        egui::Panel::right("program state")
            .resizable(true)
            .default_size(430.0)
            .min_size(330.0)
            .show(ui, |ui| self.state(ui));
        egui::Panel::bottom("program output")
            .resizable(true)
            .default_size(130.0)
            .min_size(60.0)
            .show(ui, |ui| self.output(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(ui.visuals().extreme_bg_color))
            .show(ui, |ui| self.editor(ui));
        self.question(&ctx);
    }

    fn question(&mut self, ctx: &egui::Context) {
        let Some(what) = self.replace.clone() else {
            return;
        };
        egui::Window::new("Keep your program?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("What you wrote isn't saved in a file yet.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() && self.save(false) {
                        self.replace_by(&what);
                    }
                    if ui.button("Don't Save").clicked() {
                        self.replace_by(&what);
                    }
                    if ui.button("Cancel").clicked() {
                        self.replace = None;
                    }
                });
            });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let follow = std::mem::take(&mut self.follow);
        let current = self.wrong_line().or(self.line());
        let bad: BTreeSet<usize> = match &self.made {
            Err(problems) => problems.iter().map(|p| p.line).collect(),
            Ok(_) => self.wrong_line().into_iter().collect(),
        };
        egui::ScrollArea::both()
            .id_salt("program text")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let size = egui::vec2(44.0, 0.0);
                    let gutter = ui.allocate_exact_size(size, egui::Sense::hover()).0;
                    let behind = ui.painter().add(egui::Shape::Noop);
                    let mut color = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _: f32| {
                        let job = colored(ui, text.as_str());
                        ui.fonts_mut(|f| f.layout_job(job))
                    };
                    let id = self.id("program text");
                    let shown = egui::TextEdit::multiline(&mut self.text)
                        .id(id)
                        .code_editor()
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::symmetric(4, 6))
                        .desired_width(f32::INFINITY)
                        .desired_rows(20)
                        .layouter(&mut color)
                        .show(ui);
                    let width = ui.clip_rect().x_range();
                    let mut number = 1;
                    let mut starts = true;
                    let mut shapes = Vec::new();
                    for row in &shown.galley.rows {
                        let rect = row.rect().translate(shown.galley_pos.to_vec2());
                        if starts {
                            let area = egui::Rect::from_x_y_ranges(width, rect.y_range());
                            let here = current == Some(number);
                            let fill = if bad.contains(&number) {
                                Some(ui.visuals().error_fg_color.gamma_multiply(0.2))
                            } else {
                                let fill = ui.visuals().selection.bg_fill.gamma_multiply(0.45);
                                here.then_some(fill)
                            };
                            shapes.extend(fill.map(|f| egui::Shape::rect_filled(area, 0.0, f)));
                            if here && follow {
                                // Some lines around it as well.
                                let near = rect.expand2(egui::vec2(0.0, 60.0));
                                let at = ui.clip_rect().left();
                                let near = egui::Rect::from_x_y_ranges(at..=at, near.y_range());
                                ui.scroll_to_rect(near, None);
                            }
                            self.line_number(ui, gutter.left(), rect, number);
                        }
                        starts = row.ends_with_newline;
                        number += usize::from(starts);
                    }
                    ui.painter().set(behind, egui::Shape::Vec(shapes));
                    if shown.response.changed() {
                        self.follow_text();
                    }
                    if shown.response.lost_focus() {
                        self.keep();
                    }
                });
            });
    }

    /// The number in front of a line. Clicking it makes the program stop there.
    fn line_number(&mut self, ui: &egui::Ui, left: f32, row: egui::Rect, line: usize) {
        let area = egui::Rect::from_x_y_ranges(left..=left + 44.0, row.y_range());
        if !ui.is_rect_visible(area) {
            return;
        }
        let id = self.id("program line").with(line);
        let spot = ui.interact(area, id, egui::Sense::click());
        let red = ui.visuals().error_fg_color;
        let dot = area.left_center() + egui::vec2(8.0, 0.0);
        if spot.clicked() && !self.stops.remove(&line) {
            self.stops.insert(line);
        }
        if self.stops.contains(&line) {
            ui.painter().circle_filled(dot, 4.0, red);
        } else if spot.hovered() {
            ui.painter().circle_stroke(dot, 4.0, Stroke::new(1.0, red));
        }
        let color = ui.visuals().weak_text_color();
        let font = FontId::monospace(11.0);
        let at = area.right_center() - egui::vec2(4.0, 0.0);
        let right = egui::Align2::RIGHT_CENTER;
        ui.painter().text(at, right, line.to_string(), font, color);
        spot.on_hover_text("Click to pause here");
    }

    /// What is wrong, or what the program printed.
    fn output(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        let red = ui.visuals().error_fg_color;
        egui::ScrollArea::vertical()
            .id_salt("program output")
            .auto_shrink(false)
            .stick_to_bottom(self.made.is_ok())
            .show(ui, |ui| {
                if let Some(error) = &self.error {
                    ui.colored_label(red, error);
                }
                if let Err(problems) = &self.made {
                    ui.strong(match problems.len() {
                        1 => "One line needs a change".to_owned(),
                        n => format!("{n} lines need a change"),
                    });
                    for p in problems.iter().take(50) {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(red, format!("Line {}", p.line));
                            ui.label(&p.text);
                        });
                    }
                    return;
                }
                if let Some(trial) = &self.trial {
                    let wanted = self.trial(ui, trial);
                    self.wanted = wanted.or(self.wanted);
                    return;
                }
                ui.strong("Output");
                match self.cpu.output() {
                    "" => ui.weak("What the program prints comes here."),
                    text => ui.add(egui::Label::new(RichText::new(text).monospace()).extend()),
                };
                if let Some(stop) = self.cpu.stop().filter(|_| self.program().is_some()) {
                    match stop {
                        Stop::Fault(why) => ui.colored_label(red, why),
                        stop => ui.weak(stop.to_string()),
                    };
                }
            });
    }

    /// The processor: its next instruction, its registers and its memory.
    fn state(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        self.next(ui);
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Registers");
            for (base, name) in Base::ALL {
                ui.selectable_value(&mut self.base, base, name);
            }
        });
        self.registers(ui);
        ui.separator();
        self.memory(ui);
    }

    fn next(&self, ui: &mut egui::Ui) {
        let pc = self.cpu.pc();
        ui.horizontal(|ui| {
            ui.strong("Next instruction");
            ui.monospace(format!("PC = 0x{pc:X}"))
                .on_hover_text("The program counter: the address of the next instruction");
        });
        let next = self.cpu.next().filter(|_| !self.is_over());
        // The room stays the same, so that nothing jumps while it runs.
        let height = 112.0;
        ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
            ui.set_min_height(height);
            let Some(i) = next else {
                ui.weak(match (self.program(), self.cpu.stop()) {
                    (None, _) => "There is none yet.",
                    (_, Some(Stop::Fault(_))) => "None. Something went wrong.",
                    _ => "None. The program is over.",
                });
                return;
            };
            ui.label(RichText::new(i.to_string()).monospace().size(15.0));
            ui.add(egui::Label::new(i.meaning(pc)).wrap());
            bits(ui, &i);
            if let Some((name, code, alt)) = i.op.alu() {
                let alt = if alt { ", ALT = 1" } else { "" };
                let text = format!("In your ALU: {name} ({code:03b}{alt})");
                let tip = "The operation of the ALU from module E11 that this needs";
                ui.label(RichText::new(text).weak()).on_hover_text(tip);
            }
        });
    }

    fn registers(&self, ui: &mut egui::Ui) {
        let last = self.cpu.last();
        let next = self.cpu.next().filter(|_| !self.is_over());
        let columns = if self.base == Base::Binary { 1 } else { 2 };
        let rows = 32 / columns;
        let height = ui.text_style_height(&egui::TextStyle::Monospace) + 3.0;
        let most = (16.0 * height + 4.0).min(ui.available_height() - 130.0);
        egui::ScrollArea::vertical()
            .id_salt("registers")
            .max_height(most.max(60.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 3.0);
                let width = (ui.available_width() / columns as f32).max(180.0);
                for row in 0..rows {
                    let size = egui::vec2(width * columns as f32, height - 3.0);
                    let area = ui.allocate_exact_size(size, egui::Sense::hover()).0;
                    for column in 0..columns {
                        let left = area.left() + column as f32 * width;
                        let x = left..=left + width;
                        let area = egui::Rect::from_x_y_ranges(x, area.y_range());
                        let r = (column * rows + row) as u8;
                        self.register(ui, area, r, last, next.as_ref());
                    }
                }
            });
    }

    /// One register. It is bright if the last instruction wrote it, and has a line
    /// under its name if the next one reads it.
    fn register(
        &self,
        ui: &mut egui::Ui,
        area: egui::Rect,
        r: u8,
        last: Option<&Effect>,
        next: Option<&Instruction>,
    ) {
        let n = self.cpu.register(r);
        let was_written = last.and_then(|e| e.register).filter(|(w, _)| *w == r);
        let is_read = next.is_some_and(|i| reads(i).contains(&r));
        let name = RichText::new(REGISTERS[usize::from(r)]).monospace();
        let name = if is_read {
            name.strong().underline()
        } else {
            name
        };
        // Each has its own place, so that nothing moves when a number gets longer.
        let mut put = |from: f32, to: f32, text: RichText| {
            let x = area.left() + from..=(area.left() + to).min(area.right());
            let place = egui::Rect::from_x_y_ranges(x, area.y_range());
            let left = egui::Layout::left_to_right(egui::Align::Center);
            let place = egui::UiBuilder::new().max_rect(place).layout(left);
            ui.scope_builder(place, |ui| ui.add(egui::Label::new(text).extend()))
                .inner
        };
        put(0.0, 32.0, RichText::new(format!("x{r}")).monospace().weak());
        put(32.0, 74.0, name).on_hover_text(role(r));
        let value = RichText::new(self.base.write(n)).monospace();
        let value = match (was_written.is_some(), n) {
            (true, _) => value.color(WRITTEN).strong(),
            (false, 0) => value.weak(),
            _ => value,
        };
        let signed = Base::Decimal.write(n);
        let mut tip = format!("{signed}\n{n} without a sign\n0x{n:08X}");
        if let Some((_, before)) = was_written {
            tip += &format!("\nIt was {} before", self.base.write(before));
        }
        put(74.0, f32::INFINITY, value).on_hover_text(tip);
    }

    fn memory(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong("Memory");
            for (name, at, tip) in [
                ("Program", 0, "The instructions"),
                ("Data", DATA, "What comes after .data"),
                (
                    "Stack",
                    self.cpu.register(2).min(MEMORY - 1),
                    "Where sp points to",
                ),
            ] {
                if ui.button(name).on_hover_text(tip).clicked() {
                    self.look_at = Some(at);
                }
            }
        });
        let touched = self.cpu.last().and_then(|e| e.stored.or(e.loaded));
        let was_stored = self.cpu.last().is_some_and(|e| e.stored.is_some());
        let height = ui.text_style_height(&egui::TextStyle::Monospace);
        let gap = ui.spacing().item_spacing.y;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("memory")
            .auto_shrink(false);
        // It opens at the data, which is what programs work with.
        let first = self.id("memory was shown");
        let new = ui.data_mut(|d| !std::mem::replace(d.get_temp_mut_or(first, false), true));
        let look_at = self.look_at.take().or(new.then_some(DATA));
        if let Some(at) = look_at {
            let row = (at / 16).saturating_sub(1) as f32;
            area = area.vertical_scroll_offset(row * (height + gap));
        }
        ui.spacing_mut().interact_size.y = height;
        area.show_rows(ui, height, (MEMORY / 16) as usize, |ui, rows| {
            for row in rows {
                let start = row as u32 * 16;
                ui.horizontal(|ui| {
                    ui.set_height(height);
                    ui.monospace(RichText::new(format!("{start:04X}")).weak());
                    let mut letters = String::new();
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for at in start..start + 16 {
                        let n = self.cpu.read(at, 1).unwrap_or(0) as u8;
                        letters.push(match n {
                            b' '..=b'~' => n as char,
                            _ => '·',
                        });
                        let here = touched.is_some_and(|(t, n, _)| (t..t + n).contains(&at));
                        let text = RichText::new(format!("{n:02X}")).monospace();
                        let text = match (here, n) {
                            (true, _) if was_stored => text.color(WRITTEN).strong(),
                            (true, _) => text.strong().underline(),
                            (false, 0) => text.weak(),
                            _ => text,
                        };
                        if at % 4 == 0 && at > start {
                            ui.add_space(2.0);
                        }
                        ui.label(text);
                    }
                    ui.monospace(RichText::new(letters).weak());
                });
            }
        });
    }
}

/// Reads the text of a program.
fn read(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

/// What the last instruction wrote.
const WRITTEN: Color32 = Color32::from_rgb(240, 160, 50);

/// The instruction that some bits are, whatever its registers.
pub fn reads_as(word: u32) -> Option<Op> {
    Instruction::decode(word).map(|i| i.op)
}

/// The registers that an instruction reads.
fn reads(i: &Instruction) -> Vec<u8> {
    if i.op.is_bare() {
        return Vec::new();
    }
    match i.op.format() {
        Format::R | Format::S | Format::B => vec![i.rs1, i.rs2],
        Format::I => vec![i.rs1],
        Format::U | Format::J => Vec::new(),
    }
}

/// What a register is used for.
fn role(r: u8) -> &'static str {
    match r {
        0 => "Always 0",
        1 => "The return address: where to go on after a function",
        2 => "The stack pointer",
        3 | 4 => "For the system. Leave it alone",
        5..=7 | 28..=31 => "Temporary: a function may change it",
        10..=17 => "What a function gets. a0 is also what it gives back",
        _ => "Saved: a function has to leave it as it was",
    }
}

/// The colour of a part of an instruction.
pub fn part_color(part: Part) -> Color32 {
    match part {
        Part::Opcode => Color32::from_rgb(110, 110, 125),
        Part::Rd => Color32::from_rgb(176, 104, 24),
        Part::Funct3 | Part::Funct7 => Color32::from_rgb(130, 80, 165),
        Part::Rs1 => Color32::from_rgb(30, 110, 180),
        Part::Rs2 => Color32::from_rgb(20, 125, 125),
        Part::Imm => Color32::from_rgb(45, 125, 60),
    }
}

/// The 32 bits of an instruction, with what they mean.
fn bits(ui: &mut egui::Ui, i: &Instruction) {
    let word = i.encode();
    let size = egui::vec2(ui.available_width(), 34.0);
    let (area, spot) = ui.allocate_exact_size(size, egui::Sense::hover());
    let one = area.width() / 32.0;
    let painter = ui.painter_at(area);
    let mut tip = format!("0x{word:08X}, format {}", i.op.format().letter());
    for f in i.fields() {
        let left = area.left() + (32 - f.low - f.bits) as f32 * one;
        let right = left + f.bits as f32 * one;
        let cell = egui::Rect::from_x_y_ranges(left + 0.5..=right - 0.5, area.y_range());
        painter.rect_filled(cell, 2.0, part_color(f.part));
        let value = f.of(word);
        let digits = format!("{value:0w$b}", w = f.bits as usize);
        for (n, bit) in digits.chars().enumerate() {
            let at = egui::pos2(left + (n as f32 + 0.5) * one, area.bottom() - 9.0);
            let font = FontId::monospace(11.0);
            painter.text(at, egui::Align2::CENTER_CENTER, bit, font, Color32::WHITE);
        }
        // A narrow field has no room for its name.
        let font = FontId::proportional(10.0);
        let name = painter.layout_no_wrap(f.name.clone(), font, Color32::WHITE);
        if name.size().x < cell.width() {
            let at = egui::pos2(cell.center().x - name.size().x / 2.0, area.top() + 2.0);
            painter.galley(at, name, Color32::WHITE);
        }
        let register = match f.part {
            Part::Rd | Part::Rs1 | Part::Rs2 => {
                format!(" = x{value}, {}", REGISTERS[value as usize])
            }
            _ => format!(" = {digits}"),
        };
        tip += &format!("\n{}{register}", f.name);
    }
    spot.on_hover_text(tip);
}

/// The text of a program in colours.
fn colored(ui: &egui::Ui, text: &str) -> egui::text::LayoutJob {
    let visuals = ui.visuals();
    let plain = visuals.text_color();
    let (weak, dark) = (visuals.weak_text_color(), visuals.dark_mode);
    let pick = |on_dark: [u8; 3], on_light: [u8; 3]| {
        let [r, g, b] = if dark { on_dark } else { on_light };
        Color32::from_rgb(r, g, b)
    };
    let word = pick([120, 180, 250], [20, 80, 170]);
    let label = pick([240, 190, 100], [150, 85, 0]);
    let quoted = pick([150, 210, 140], [30, 115, 40]);
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    let mut add = |text: &str, color| {
        let format = egui::TextFormat::simple(font.clone(), color);
        job.append(text, 0.0, format);
    };
    for line in text.split_inclusive('\n') {
        let mut rest = line;
        let mut fresh = true;
        while let Some(c) = rest.chars().next() {
            let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '$');
            let end = match c {
                '#' => rest.len(),
                '/' if rest.starts_with("//") => rest.len(),
                '"' | '\'' => {
                    let mut escaped = false;
                    let close = rest.char_indices().skip(1).find(|(_, d)| {
                        let found = *d == c && !escaped;
                        escaped = *d == '\\' && !escaped;
                        found
                    });
                    close.map_or(rest.len(), |(i, _)| i + 1)
                }
                _ if is_word(c) => rest.find(|c| !is_word(c)).unwrap_or(rest.len()),
                _ => c.len_utf8(),
            };
            let (piece, after) = rest.split_at(end);
            let color = match c {
                '#' => weak,
                '/' if end > 1 => weak,
                '"' | '\'' => quoted,
                _ if fresh && is_word(c) && after.starts_with(':') => label,
                _ if fresh && is_word(c) => {
                    fresh = false;
                    word
                }
                ';' => {
                    fresh = true;
                    plain
                }
                _ => plain,
            };
            add(piece, color);
            rest = after;
        }
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(text: &str) -> Programs {
        let mut p = Programs::new(None);
        p.set_text(text.into(), None);
        p
    }

    #[test]
    fn a_program_runs_steps_and_goes_back() {
        let mut p = screen("li a0, 1\naddi a0, a0, 2\naddi a0, a0, 3\n");
        assert_eq!((p.line(), p.status().as_str()), (Some(1), "Ready to run"));
        p.step();
        p.step();
        assert_eq!((p.line(), p.cpu.register(10)), (Some(3), 3));
        p.step_back();
        assert_eq!((p.line(), p.cpu.register(10)), (Some(2), 1));
        p.speed = Speed::Full;
        p.run_or_pause();
        p.go_on(0.02);
        assert_eq!((p.running, p.cpu.register(10)), (false, 6));
        assert!(p.status().contains("Finished"));
        // Run begins again after the end, but Step doesn't.
        p.step();
        assert_eq!(p.cpu.register(10), 6);
        p.run_or_pause();
        assert!(p.running && p.cpu.steps() == 0);
        // Editing starts it afresh.
        p.text += "nop\n";
        p.follow_text();
        assert!(!p.running && p.cpu.steps() == 0);
    }

    #[test]
    fn it_runs_as_fast_as_asked() {
        let mut p = screen("a: addi a0, a0, 1\nj a\n");
        p.speed = Speed::Slow;
        p.run_or_pause();
        p.go_on(0.01);
        assert_eq!(p.cpu.steps(), 1, "the first one comes at once");
        for _ in 0..200 {
            p.go_on(0.01);
        }
        assert_eq!(p.cpu.steps(), 5);
        p.speed = Speed::Full;
        p.go_on(0.01);
        assert!(p.running && p.cpu.steps() > 100_000);
        p.run_or_pause();
        assert!(!p.running);
    }

    #[test]
    fn it_pauses_where_it_should() {
        let mut p = screen("li t0, 3\nloop:\naddi t0, t0, -1\nbnez t0, loop\nli a0, 1\n");
        p.speed = Speed::Full;
        p.stops.insert(4);
        let mut seen = Vec::new();
        for _ in 0..3 {
            p.run_or_pause();
            p.go_on(0.01);
            seen.push((p.line(), p.cpu.register(5)));
        }
        assert_eq!(seen, [(Some(4), 2), (Some(4), 1), (Some(4), 0)]);
        p.run_or_pause();
        p.go_on(0.01);
        assert!(p.is_over());
    }

    #[test]
    fn a_program_with_mistakes_does_not_run() {
        let mut p = screen("li a0, 1\noops\n");
        assert_eq!(p.status(), "1 line to fix");
        p.run_or_pause();
        p.step();
        assert_eq!((p.running, p.cpu.steps()), (false, 0));
    }

    #[test]
    fn what_was_written_is_there_the_next_time() {
        let folder = std::env::temp_dir().join(format!("iclp-program-{}", std::process::id()));
        let file = folder.join("program.s");
        let mut p = Programs::new(Some(file.clone()));
        assert!(!p.is_dirty(), "it starts with an example");
        p.text = "nop # mine\n".into();
        p.follow_text();
        p.close();
        let mut p = Programs::new(Some(file.clone()));
        assert_eq!(p.text, "nop # mine\n");
        // It isn't replaced without asking.
        assert!(p.is_dirty());
        p.ask(Replace::Example(1));
        assert_eq!(p.text, "nop # mine\n");
        let what = p.replace.clone().unwrap();
        p.replace_by(&what);
        assert_eq!((p.text.clone(), p.is_dirty()), (example(1), false));
        // One from a file is known to be safe the next time, unless it was changed.
        let mine = folder.join("mine.s");
        std::fs::write(&mine, "li a0, 1\r\n").unwrap();
        let next = |file: &PathBuf| Programs::new(Some(file.clone()));
        p.open_file(mine.clone());
        let mut p = next(&file);
        assert_eq!((p.path.as_ref(), p.is_dirty()), (Some(&mine), false));
        p.text += "nop\n";
        p.keep();
        let mut p = next(&file);
        assert!(p.is_dirty() && p.save(false) && !p.is_dirty());
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), "li a0, 1\nnop\n");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn everything_can_be_drawn() {
        let ctx = egui::Context::default();
        let texts = (0..EXAMPLES.len()).map(example);
        let odd = [
            "",
            "oops",
            "lw a0, 1(x0)",
            ".word 0",
            "li a0, '\\''\n\"",
            "é: # ü\n\n",
        ];
        for text in texts.chain(odd.map(str::to_owned)) {
            let mut p = screen(&text);
            for base in Base::ALL {
                p.base = base.0;
                for _ in 0..3 {
                    p.step();
                    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                        p.toolbar(ui);
                        p.show(ui);
                    });
                    output.textures_delta.clear();
                }
            }
        }
    }

    /// The circuit of the example, with a cell changed by hand.
    fn processor(change: impl Fn(&mut iclp_db::Schematic)) -> Circuit {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/riscv32.iclp");
        let lib = iclp_io::native::load(file.as_ref()).unwrap().library;
        let cell = lib.find_cell("riscv32").unwrap();
        let mut doc = iclp_db::Document::new(lib);
        let mut s = doc
            .library()
            .cell(cell)
            .unwrap()
            .schematic()
            .unwrap()
            .clone();
        change(&mut s);
        let mut edit = doc.edit("Change");
        edit.set_schematic(cell, Some(s)).unwrap();
        edit.commit();
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let drawn = iclp_schematic::circuit(doc.library(), cell, &tech).unwrap();
        Circuit::from_netlist(&drawn.netlist, &tech)
    }

    #[test]
    fn a_program_runs_on_the_learners_cpu() {
        let mut p = screen("li a0, 1\nli a1, 2\nadd a0, a0, a1\n");
        let finish = |p: &mut Programs| {
            while p.is_trying() {
                p.go_on_trying(FRAME);
            }
            let Some(Ok(t)) = &p.trial else {
                panic!("it doesn't run")
            };
            t.cpu.outcome().cloned()
        };
        p.try_on("riscv32", Ok(processor(|_| {})));
        assert!(p.is_trying());
        assert!(matches!(finish(&mut p), Some(Outcome::Done(_))));
        assert_eq!(p.wrong_line(), None);
        // Without the second register, 1 + 2 is something else.
        let broken = processor(|s| {
            for part in &mut s.parts {
                if part.symbol.name() == Some("USE_RS2*32") {
                    part.symbol = iclp_db::Symbol::Name("GND*32".into());
                }
            }
        });
        p.try_on("riscv32", Ok(broken));
        assert!(matches!(finish(&mut p), Some(Outcome::Wrong(_))));
        assert_eq!(p.wrong_line(), Some(3));
        // It is forgotten as soon as something else happens.
        p.step();
        assert!(p.trial.is_none());
        p.try_on("empty", Err("There is nothing in it".into()));
        assert!(!p.is_trying() && matches!(p.trial, Some(Err(_))));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            p.toolbar(ui);
            p.show(ui);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn colours_leave_the_text_as_it_is() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for text in [
                "a: li a0, 'x' # é\n",
                "\"a\\\"b\" // c",
                "/ ' ü",
                "",
                "\n\n",
            ] {
                assert_eq!(colored(ui, text).text, text);
            }
        });
        output.textures_delta.clear();
    }
}
