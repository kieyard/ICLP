// SPDX-License-Identifier: GPL-2.0-or-later
//! The user's own generators: functions in Python files that draw a cell from a
//! few numbers.
//!
//! They run in a Python of their own, so they don't have to wait for the console.
//! Only files in the user's own folder are run, never ones that come with a
//! design.

use crate::academy::data_folder;
use crate::finder::Finder;
use crate::python::{Generator, Message, Parameter, Program, Values};
use eframe::egui::{self, DragValue, RichText};
use iclp_db::{CellId, Generated, InstanceId, Library};
use iclp_edit::{Copied, EditSession, Tool};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What the names of these generators start with in a design.
pub const PREFIX: &str = "python:";
/// How long a generator may take.
const LIMIT: Duration = Duration::from_secs(20);

/// Generators to start with.
const EXAMPLES: &[(&str, &str)] = &[
    (
        "guard_ring.py",
        include_str!("../../../examples/python/generators/guard_ring.py"),
    ),
    (
        "ring_oscillator.py",
        include_str!("../../../examples/python/generators/ring_oscillator.py"),
    ),
];

/// The folder for the user's generators, next to My Library.
pub fn folder() -> Option<PathBuf> {
    data_folder().map(|f| f.join("my-generators"))
}

/// What a cell depends on.
#[derive(Debug, Clone, PartialEq)]
struct Ask {
    generator: String,
    values: Values,
    /// The number of the design. It is another one if its technology changes.
    design: u64,
}

type Answer = Result<(Arc<Library>, CellId), String>;

/// Changes to a placed cell that haven't been made yet.
struct Change {
    of: ((u64, u64), InstanceId),
    values: Values,
    /// The button was pressed, so the cell takes its place when it is ready.
    wanted: bool,
}

#[derive(Default)]
pub struct Own {
    folder: Option<PathBuf>,
    program: Option<Program>,
    /// Nothing, until Python has read the files.
    list: Option<Vec<Generator>>,
    /// Files that are no good, and why.
    broken: Vec<(String, String)>,
    /// Which one is being placed.
    chosen: Option<String>,
    /// What was typed for each generator.
    typed: std::collections::HashMap<String, Values>,
    /// What Python is drawing now.
    asked: Option<(u64, Ask, Instant)>,
    asks: u64,
    made: Option<(Ask, Answer)>,
    change: Option<Change>,
    /// Python can't be used, or a file could not be written.
    failed: Option<String>,
    /// Something else that went wrong, after which the rest still works.
    note: Option<String>,
}

/// A name in a script, for people to read.
fn words(name: &str) -> String {
    let mut out = name.replace('_', " ");
    if let Some(first) = out.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    out
}

/// The values in the record of a cell, for the parameters that there are now.
fn recorded(record: &Generated, parameters: &[Parameter]) -> Values {
    let value = |p: &Parameter| {
        let old = record.params.get(&p.name);
        let old = old.and_then(|v| serde_json::from_str(v).ok());
        // The script can have changed what kind of thing it wants.
        let same = |v: &Value| std::mem::discriminant(v) == std::mem::discriminant(&p.default);
        old.filter(same).unwrap_or_else(|| p.default.clone())
    };
    let all = parameters.iter().map(|p| (p.name.clone(), value(p)));
    all.collect()
}

fn defaults(g: &Generator) -> Values {
    let all = g.parameters.iter();
    all.map(|p| (p.name.clone(), p.default.clone())).collect()
}

impl Own {
    pub fn set_folder(&mut self, folder: Option<PathBuf>) {
        self.folder = folder;
        self.read_again();
    }

    /// Forgets what is in the files, so that they are read again.
    fn read_again(&mut self) {
        self.program = None;
        self.list = None;
        self.broken.clear();
        self.asked = None;
        self.made = None;
        self.failed = None;
        self.note = None;
        if let Some(c) = &mut self.change {
            c.wanted = false;
        }
    }

    /// Starts Python if that has to be done, and takes what it says.
    fn listen(&mut self, ctx: &egui::Context, finder: &mut Finder) {
        finder.look(ctx);
        if self.program.is_none()
            && self.failed.is_none()
            && let (Some(python), Some(folder)) = (finder.found(), &self.folder)
        {
            let ctx = ctx.clone();
            let started = Program::start(python, Some(folder), move || ctx.request_repaint());
            let asked = started.and_then(|mut p| p.list(folder).map(|()| p));
            match asked {
                Ok(p) => self.program = Some(p),
                Err(e) => self.failed = Some(e),
            }
        }
        while let Some(message) = self.program.as_ref().and_then(Program::read) {
            match message {
                Message::Generators(list, broken) => {
                    self.list = Some(list);
                    self.broken = broken;
                }
                Message::Made(number, result) => {
                    let Some((_, ask, _)) = self.asked.take_if(|a| a.0 == number) else {
                        continue;
                    };
                    let answer = result.and_then(|(file, cell)| {
                        let loaded = iclp_io::native::load(&file).map_err(|e| e.to_string());
                        let _ = std::fs::remove_file(&file);
                        let lib = loaded?.library;
                        let cell = lib.find_cell(&cell).ok_or("it is empty")?;
                        Ok((Arc::new(lib), cell))
                    });
                    self.made = Some((ask, answer));
                }
                Message::Gone => {
                    self.program = None;
                    let what =
                        "Python has stopped. Look at your generators, and then read them again.";
                    self.failed = Some(what.into());
                    self.asked = None;
                }
                // What generators print has nowhere to go.
                _ => {}
            }
        }
        if let Some((_, ask, since)) = &self.asked {
            if since.elapsed() > LIMIT {
                let why = format!("It took more than {} seconds.", LIMIT.as_secs());
                self.made = Some((ask.clone(), Err(why)));
                self.asked = None;
                // It is started again for the next cell, and reads the files again.
                self.program = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
    }

    /// The cell for these values, if it is there. If not, Python is asked for it.
    fn get(&mut self, ask: &Ask, technology: &str) -> Option<Answer> {
        if let Some((_, answer)) = self.made.as_ref().filter(|m| m.0 == *ask) {
            return Some(answer.clone());
        }
        // One at a time. The latest wish is what comes next.
        if self.asked.is_none()
            && let Some(p) = &mut self.program
        {
            self.asks += 1;
            match p.make(self.asks, &ask.generator, &ask.values, technology) {
                Ok(()) => self.asked = Some((self.asks, ask.clone(), Instant::now())),
                Err(e) => self.failed = Some(e),
            }
        }
        None
    }

    /// The form for placing one.
    pub fn place_panel(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        design: u64,
        technology: &str,
        finder: &mut Finder,
    ) {
        self.change = None;
        self.listen(ui.ctx(), finder);
        if finder.is_missing() {
            session.set_stamp(None);
            finder.explain(ui);
            return;
        }
        if let Some(list) = &self.list {
            if !list.iter().any(|g| Some(&g.id) == self.chosen.as_ref()) {
                self.chosen = list.first().map(|g| g.id.clone());
            }
            if list.is_empty() && self.broken.is_empty() {
                ui.label(
                    "A generator is a few lines of Python that draw a cell from numbers that \
                     you choose, such as a ring oscillator with any number of stages.",
                );
                if ui.button("Start with two examples").clicked() {
                    self.add_examples();
                }
            }
        } else if self.failed.is_none() {
            ui.weak("Reading your generators…");
        }
        let mut all = self.list.iter().flatten();
        let chosen = all.find(|g| Some(&g.id) == self.chosen.as_ref());
        match chosen.cloned() {
            Some(g) => self.place_form(ui, session, &g, design, technology),
            None => session.set_stamp(None),
        }
        for why in self.failed.iter().chain(&self.note) {
            problem(ui, why);
        }
        for (file, why) in &self.broken {
            ui.add_space(4.0);
            ui.strong(file);
            problem(ui, why);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .button("Add a file…")
                .on_hover_text("Copies a Python file to the folder of your generators")
                .clicked()
            {
                self.add_file();
            }
            if ui
                .button("Read again")
                .on_hover_text("After you have changed a file")
                .clicked()
            {
                self.read_again();
            }
        });
        if let Some(folder) = &self.folder {
            let text = RichText::new(format!("They are in {}", folder.display()));
            ui.add(egui::Label::new(text.small().weak()).wrap());
        }
    }

    fn place_form(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        g: &Generator,
        design: u64,
        technology: &str,
    ) {
        egui::ComboBox::from_id_salt("own generator")
            .selected_text(words(&g.name))
            .width(ui.available_width() - 10.0)
            .show_ui(ui, |ui| {
                for other in self.list.iter().flatten() {
                    let id = Some(other.id.clone());
                    ui.selectable_value(&mut self.chosen, id, words(&other.name));
                }
            });
        if !g.about.is_empty() {
            ui.label(RichText::new(&g.about).small().weak());
        }
        let values = self.typed.entry(g.id.clone());
        let values = values.or_insert_with(|| defaults(g));
        fields(ui, g, values);
        let ask = Ask {
            generator: g.id.clone(),
            values: values.clone(),
            design,
        };
        match self.get(&ask, technology) {
            Some(Ok((lib, cell))) => {
                let from = Some(lib);
                session.set_cell_stamp(Copied { from, cell });
                ui.label("Click on the canvas to place it.");
            }
            Some(Err(why)) => {
                session.set_stamp(None);
                problem(ui, &why);
            }
            None => {
                session.set_stamp(None);
                ui.weak("Drawing it…");
            }
        }
    }

    /// Whether the selected part came from one of these.
    pub fn is_selected(session: &EditSession) -> bool {
        let part = session.selected_part();
        session.tool() != Tool::Place && part.is_some_and(|(_, g)| g.generator.starts_with(PREFIX))
    }

    /// The form for changing the selected one.
    pub fn change_panel(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        design: u64,
        technology: &str,
        finder: &mut Finder,
    ) {
        self.listen(ui.ctx(), finder);
        let Some((id, record)) = session.selected_part() else {
            return;
        };
        let record = record.clone();
        let name = record.generator.trim_start_matches(PREFIX);
        ui.strong(words(name.rsplit('.').next().unwrap_or(name)));
        let mut all = self.list.iter().flatten();
        let known = all.find(|g| g.id == record.generator).cloned();
        match known {
            Some(g) => self.change_form(ui, session, &g, (id, &record), design, technology),
            None if finder.is_missing() => finder.explain(ui),
            None if self.list.is_none() && self.failed.is_none() => {
                ui.weak("Reading your generators…");
            }
            None => {
                let file = name.split('.').next().unwrap_or(name);
                ui.label(format!(
                    "This was drawn by a generator in {file}.py, which isn't in your folder or \
                     has a mistake in it. So its numbers can't be changed."
                ));
                if ui.button("Read again").clicked() {
                    self.read_again();
                }
            }
        }
        for why in self.failed.iter().chain(&self.note) {
            problem(ui, why);
        }
        let tip = "Swap it for ordinary shapes that you can edit one by one. Its numbers can't \
                   be changed after that";
        if ui.button("Turn into shapes").on_hover_text(tip).clicked()
            && let Err(e) = session.take_apart(id)
        {
            problem(ui, &e.to_string());
        }
    }

    fn change_form(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        g: &Generator,
        (id, record): (InstanceId, &Generated),
        design: u64,
        technology: &str,
    ) {
        let now = recorded(record, &g.parameters);
        let of = ((design, session.revision()), id);
        if self.change.as_ref().is_none_or(|c| c.of != of) {
            self.change = Some(Change {
                of,
                values: now.clone(),
                wanted: false,
            });
        }
        let Some(change) = &mut self.change else {
            return;
        };
        if !g.about.is_empty() {
            ui.label(RichText::new(&g.about).small().weak());
        }
        let before = change.values.clone();
        fields(ui, g, &mut change.values);
        if change.values != before {
            change.wanted = false;
        }
        let (label, tip) = match change.values == now {
            true => ("Draw it again", "After you have changed the generator"),
            false => (
                "Change it",
                "Other places that show the same cell stay as they are",
            ),
        };
        if ui.button(label).on_hover_text(tip).clicked() {
            change.wanted = true;
            self.made = None;
        }
        // Already said, or not asked for yet.
        let ask = Ask {
            generator: g.id.clone(),
            values: change.values.clone(),
            design,
        };
        if !change.wanted {
            return;
        }
        match self.get(&ask, technology) {
            Some(Ok((lib, cell))) => {
                if let Some(c) = &mut self.change {
                    c.wanted = false;
                }
                if let Err(e) = session.change_to(id, &lib, cell) {
                    self.note = Some(e.to_string());
                }
            }
            Some(Err(why)) => problem(ui, &why),
            None => {
                ui.weak("Drawing it…");
            }
        }
    }

    fn add_examples(&mut self) {
        let files = EXAMPLES.iter().map(|(n, t)| (*n, t.as_bytes().to_vec()));
        self.add(files.collect());
    }

    fn add_file(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Add a generator")
            .add_filter("Python script", &["py"])
            .pick_file();
        let Some(path) = picked else { return };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match std::fs::read(&path) {
            Ok(text) => self.add(vec![(&*name, text)]),
            Err(e) => self.note = Some(format!("{}: {e}", path.display())),
        }
    }

    /// Writes files to the folder, but never over one that is there.
    fn add(&mut self, files: Vec<(&str, Vec<u8>)>) {
        self.read_again();
        let Some(folder) = &self.folder else { return };
        let write = |name: &str, text: &[u8]| -> std::io::Result<()> {
            use std::io::Write;
            std::fs::create_dir_all(folder)?;
            let file = folder.join(name);
            std::fs::File::create_new(file)?.write_all(text)
        };
        for (name, text) in files {
            if let Err(e) = write(name, &text) {
                self.note = Some(match e.kind() {
                    std::io::ErrorKind::AlreadyExists => {
                        format!("There is a {name} in your folder already.")
                    }
                    _ => format!("Could not add {name}: {e}."),
                });
            }
        }
    }
}

fn problem(ui: &mut egui::Ui, why: &str) {
    ui.colored_label(ui.visuals().error_fg_color, why);
}

/// A value for people to read.
fn shown(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_owned)
}

fn fields(ui: &mut egui::Ui, g: &Generator, values: &mut Values) {
    let grid = egui::Grid::new(("own fields", &g.id)).num_columns(2);
    grid.show(ui, |ui| {
        for p in &g.parameters {
            ui.label(words(&p.name));
            let value = values.entry(p.name.clone());
            field(ui, p, value.or_insert_with(|| p.default.clone()));
            ui.end_row();
        }
    });
}

fn field(ui: &mut egui::Ui, p: &Parameter, value: &mut Value) {
    if let Some(choices) = &p.choices {
        egui::ComboBox::from_id_salt(&p.name)
            .selected_text(shown(value))
            .show_ui(ui, |ui| {
                for c in choices {
                    ui.selectable_value(value, c.clone(), shown(c));
                }
            });
        return;
    }
    match value {
        Value::Bool(on) => {
            ui.checkbox(on, "");
        }
        Value::String(text) => {
            ui.add(egui::TextEdit::singleline(text).desired_width(110.0));
        }
        Value::Number(_) if p.whole => {
            let mut n = value.as_i64().unwrap_or(0);
            let step = p.range.map_or(1, |r| r.2.abs().max(1));
            let mut drag = DragValue::new(&mut n).speed(0.1 * step as f64);
            if let Some((a, b, _)) = p.range {
                drag = drag.range(a.min(b)..=a.max(b));
            }
            if ui.add(drag).changed() {
                *value = nearest(n, p.range).into();
            }
        }
        _ => {
            let mut n = value.as_f64().unwrap_or(0.0);
            if ui.add(DragValue::new(&mut n).speed(0.1)).changed() {
                // In thousandths, so that dragging gives numbers like 2.5.
                *value = ((n * 1000.0).round() / 1000.0).into();
            }
        }
    }
}

/// The nearest number that a range has.
fn nearest(n: i64, range: Option<(i64, i64, i64)>) -> i64 {
    let Some((first, last, step)) = range else {
        return n;
    };
    let (low, high, step) = (first.min(last), first.max(last), step.abs().max(1));
    low + (n.clamp(low, high) - low + step / 2) / step * step
}

#[cfg(test)]
impl Own {
    /// Draws a cell, as the panel does over many frames.
    pub fn draw(&mut self, finder: &mut Finder, name: &str, values: Value) -> Answer {
        let ask = Ask {
            generator: format!("{PREFIX}{name}"),
            values: values.as_object().unwrap().clone(),
            design: 0,
        };
        let begin = Instant::now();
        loop {
            self.listen(&egui::Context::default(), finder);
            if let Some(why) = &self.failed {
                return Err(why.clone());
            }
            if let Some(answer) = self.get(&ask, "iclp-edu") {
                return answer;
            }
            assert!(begin.elapsed() < 2 * LIMIT, "no answer");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_stay_in_their_range() {
        let odd = Some((3, 63, 2));
        for (n, want) in [(5, 5), (6, 7), (-10, 3), (100, 63), (62, 63)] {
            assert_eq!(nearest(n, odd), want);
        }
        assert_eq!(nearest(7, Some((10, 1, -3))), 7);
        assert_eq!(nearest(-4, None), -4);
    }

    #[test]
    fn names_are_made_of_words() {
        assert_eq!(words("ring_oscillator"), "Ring oscillator");
        assert_eq!(words(""), "");
        assert_eq!(words("é"), "é");
    }
}
