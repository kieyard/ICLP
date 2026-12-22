// SPDX-License-Identifier: GPL-2.0-or-later
//! The application window: menus, toolbar, layer palette, canvas and
//! status bar, plus file handling and keyboard shortcuts.

use crate::canvas::{self, Canvas};
use crate::checker::{Checker, Key as CheckKey, LIVE_LIMIT};
use crate::{Args, files, palette, problems};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers as Mods};
use iclp_db::Library;
use iclp_edit::{EditSession, Tool};
use iclp_render::Palette;
use iclp_tech::Technology;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// How the run ended, read by `main` after the window closes so a failed
/// screenshot gives a non-zero exit code.
#[derive(Debug, Clone, Default)]
pub struct Outcome(Arc<Mutex<Option<String>>>);

impl Outcome {
    fn fail(&self, message: String) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
    }

    /// The error, if the run failed.
    pub fn error(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

const SAVE: KeyboardShortcut = KeyboardShortcut::new(Mods::COMMAND, Key::S);
const SAVE_AS: KeyboardShortcut = KeyboardShortcut::new(Mods::COMMAND.plus(Mods::SHIFT), Key::S);
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Mods::COMMAND, Key::O);
const NEW: KeyboardShortcut = KeyboardShortcut::new(Mods::COMMAND, Key::N);
const QUIT: KeyboardShortcut = KeyboardShortcut::new(Mods::COMMAND, Key::Q);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Mods::COMMAND, Key::Z);
const REDO: KeyboardShortcut = KeyboardShortcut::new(Mods::COMMAND, Key::Y);
const REDO_SHIFT: KeyboardShortcut = KeyboardShortcut::new(Mods::COMMAND.plus(Mods::SHIFT), Key::Z);
const SELECT_ALL: KeyboardShortcut = KeyboardShortcut::new(Mods::COMMAND, Key::A);

/// Grid spacings offered in the toolbar, in micrometres.
const PITCHES_UM: &[f64] = &[0.01, 0.05, 0.1, 0.2, 0.5, 1.0, 5.0];

/// Everything the user can ask for from a menu, button or key.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Command {
    New,
    Open,
    Save,
    SaveAs,
    ExportGds,
    Quit,
    Undo,
    Redo,
    Delete,
    SelectAll,
    Cancel,
    Fit,
    ZoomIn,
    ZoomOut,
    Tool(Tool),
    CheckNow,
    ToggleLiveCheck,
    About,
}

/// Something that would throw away unsaved changes, waiting for the user
/// to say whether to save first.
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    New,
    Open(Option<PathBuf>),
    Quit,
}

struct ScreenshotJob {
    path: PathBuf,
    frames: u32,
    /// Extra frames spent waiting for the design check.
    waited: u32,
    requested: bool,
}

/// A message window: errors, and warnings from reading a file.
struct Notice {
    title: String,
    lines: Vec<String>,
}

pub struct IclpApp {
    tech: Arc<Technology>,
    palette: Palette,
    session: EditSession,
    canvas: Canvas,
    /// Where Save writes; `None` for a new design or an import.
    path: Option<PathBuf>,
    /// Shown in the title bar.
    name: String,
    saved_revision: u64,
    hidden: BTreeSet<String>,
    confirm: Option<Pending>,
    allow_close: bool,
    notice: Option<Notice>,
    about: bool,
    title: String,
    screenshot: Option<ScreenshotJob>,
    outcome: Outcome,
    checker: Checker,
    /// Counts the designs opened, so results are never mixed up.
    design: u64,
    /// Shapes in the open cell, and the state they were counted in.
    counted: Option<(CheckKey, usize)>,
}

type CreateError = Box<dyn std::error::Error + Send + Sync>;

impl IclpApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        args: Args,
        outcome: Outcome,
    ) -> Result<Self, CreateError> {
        let render_state = cc
            .wgpu_render_state
            .as_ref()
            .ok_or("ICLP draws with wgpu, but no wgpu device could be created")?;
        canvas::install(render_state);
        Self::build(args, outcome)
    }

    /// Everything but the GPU set-up, so tests can make an app.
    fn build(args: Args, outcome: Outcome) -> Result<Self, CreateError> {
        let tech = iclp_tech::bundled("iclp-edu").expect("iclp-edu is bundled");
        let palette = Palette::from_technology(&tech);
        let session = EditSession::open(new_library(&tech), default_layer(&tech));
        let mut app = IclpApp {
            tech: Arc::new(tech),
            palette,
            session,
            canvas: Canvas::new(),
            path: None,
            name: "untitled".into(),
            saved_revision: 0,
            hidden: BTreeSet::new(),
            confirm: None,
            allow_close: false,
            notice: None,
            about: false,
            title: String::new(),
            screenshot: args.screenshot.map(|path| ScreenshotJob {
                path,
                frames: 0,
                waited: 0,
                requested: false,
            }),
            outcome,
            checker: Checker::new(),
            design: 0,
            counted: None,
        };
        app.new_design();
        if let Some(path) = args.file {
            let opened = app.open_path(path);
            if !opened && app.screenshot.is_some() {
                let message = app
                    .notice
                    .take()
                    .map(|n| n.lines.join("; "))
                    .unwrap_or_default();
                return Err(message.into());
            }
        }
        Ok(app)
    }

    fn dirty(&self) -> bool {
        self.session.revision() != self.saved_revision
    }

    // ------------------------------------------------------------- files

    fn start(&mut self, lib: Library, path: Option<PathBuf>, name: String, warnings: Vec<String>) {
        let (tech, tech_warning) = files::technology_for(&lib);
        let keep = self
            .session
            .library()
            .layer_name(self.session.active_layer())
            .filter(|n| tech.layer(n).is_some())
            .map(str::to_string);
        let active = keep.unwrap_or_else(|| default_layer(&tech).to_string());
        let mut session = EditSession::open(lib, &active);
        if let Some(lambda) = tech.lambda {
            session.grid_mut().set_pitch(lambda);
        }
        self.palette = Palette::from_technology(&tech);
        self.tech = Arc::new(tech);
        self.design += 1;
        self.checker.reset();
        self.saved_revision = session.revision();
        self.session = session;
        self.path = path;
        self.name = name;
        self.hidden.clear();
        self.canvas.reset();
        let warnings: Vec<String> = tech_warning.into_iter().chain(warnings).collect();
        if !warnings.is_empty() {
            self.notice = Some(Notice {
                title: format!("Opened {} with notes", self.name),
                lines: warnings,
            });
        }
    }

    fn new_design(&mut self) {
        let tech = iclp_tech::bundled("iclp-edu").expect("iclp-edu is bundled");
        self.start(new_library(&tech), None, "untitled".into(), Vec::new());
    }

    /// Opens a design. Returns false (and shows why) if it could not be read.
    fn open_path(&mut self, path: PathBuf) -> bool {
        match files::open(&path, &self.tech) {
            Ok(opened) => {
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "design".into());
                let name = if opened.save_path.is_some() {
                    stem
                } else {
                    format!("{stem} (imported)")
                };
                self.start(
                    opened.loaded.library,
                    opened.save_path,
                    name,
                    opened.loaded.warnings,
                );
                true
            }
            Err(e) => {
                self.error(format!("Could not open {}", path.display()), e.to_string());
                false
            }
        }
    }

    fn pick_and_open(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Open a design")
            .add_filter("All designs", &["iclp", "gds", "gdsii", "gds2", "txt"])
            .add_filter("ICLP design", &["iclp"])
            .add_filter("GDSII", &["gds", "gdsii", "gds2"])
            .add_filter("Old ICLP (Python) design", &["txt"])
            .pick_file();
        if let Some(path) = picked {
            self.open_path(path);
        }
    }

    /// Saves, asking for a name if there is none yet. Returns true if the
    /// design was saved.
    fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(path) => self.save_to(path),
            None => self.save_as(),
        }
    }

    fn save_as(&mut self) -> bool {
        let picked = rfd::FileDialog::new()
            .set_title("Save design as")
            .add_filter("ICLP design", &["iclp"])
            .set_file_name(format!(
                "{}.iclp",
                self.name.trim_end_matches(" (imported)")
            ))
            .save_file();
        match picked {
            Some(path) => self.save_to(files::with_extension(path, "iclp")),
            None => false,
        }
    }

    fn save_to(&mut self, path: PathBuf) -> bool {
        match files::save(self.session.library(), &path) {
            Ok(()) => {
                self.saved_revision = self.session.revision();
                self.name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "design".into());
                self.path = Some(path);
                true
            }
            Err(e) => {
                self.error(format!("Could not save {}", path.display()), e.to_string());
                false
            }
        }
    }

    fn export_gds(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Export GDSII")
            .add_filter("GDSII", &["gds"])
            .set_file_name(format!("{}.gds", self.name.trim_end_matches(" (imported)")))
            .save_file();
        if let Some(path) = picked {
            let path = files::with_extension(path, "gds");
            if let Err(e) = files::export_gds(self.session.library(), &self.tech, &path) {
                self.error(
                    format!("Could not export {}", path.display()),
                    e.to_string(),
                );
            }
        }
    }

    fn error(&mut self, title: String, message: String) {
        self.notice = Some(Notice {
            title,
            lines: vec![message],
        });
    }

    /// Runs `pending` now, or asks first if that would lose changes.
    fn request(&mut self, pending: Pending) {
        if self.dirty() {
            self.confirm = Some(pending);
        } else {
            self.proceed(pending, None);
        }
    }

    fn proceed(&mut self, pending: Pending, ctx: Option<&egui::Context>) {
        match pending {
            Pending::New => self.new_design(),
            Pending::Open(Some(path)) => {
                self.open_path(path);
            }
            Pending::Open(None) => self.pick_and_open(),
            Pending::Quit => {
                self.allow_close = true;
                if let Some(ctx) = ctx {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    // ---------------------------------------------------------- commands

    fn run(&mut self, command: Command, ctx: &egui::Context) {
        match command {
            Command::New => self.request(Pending::New),
            Command::Open => self.request(Pending::Open(None)),
            Command::Save => {
                self.save();
            }
            Command::SaveAs => {
                self.save_as();
            }
            Command::ExportGds => self.export_gds(),
            Command::Quit => {
                if self.dirty() {
                    self.confirm = Some(Pending::Quit);
                } else {
                    self.proceed(Pending::Quit, Some(ctx));
                }
            }
            Command::Undo => {
                self.session.undo();
            }
            Command::Redo => {
                self.session.redo();
            }
            Command::Delete => self.session.delete_selection(),
            Command::SelectAll => self.session.select_all(),
            Command::Cancel => self.session.cancel(),
            Command::Fit => self.canvas.fit(&self.session),
            Command::ZoomIn | Command::ZoomOut => {
                let size = self.canvas.viewport.size();
                let factor = if command == Command::ZoomIn { 2.0 } else { 0.5 };
                self.canvas
                    .viewport
                    .zoom_at([size[0] / 2.0, size[1] / 2.0], factor);
            }
            Command::Tool(tool) => self.session.set_tool(tool),
            Command::CheckNow => self.check_now(ctx),
            Command::ToggleLiveCheck => self.checker.live = !self.checker.live,
            Command::About => self.about = true,
        }
    }

    // ------------------------------------------------------- design rules

    fn check_key(&self) -> CheckKey {
        CheckKey {
            design: self.design,
            revision: self.session.revision(),
            cell: self.session.cell(),
        }
    }

    /// How many shapes the open cell has, with everything placed in it.
    fn shape_count(&mut self) -> usize {
        let key = self.check_key();
        match self.counted {
            Some((k, n)) if k == key => n,
            _ => {
                let n = self.session.library().flat_shape_count(key.cell) as usize;
                self.counted = Some((key, n));
                n
            }
        }
    }

    fn check_now(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        self.checker.request(
            self.check_key(),
            self.session.library(),
            &self.tech,
            move || ctx.request_repaint(),
        );
    }

    /// Picks up finished checks and starts a new one if the design changed.
    fn live_check(&mut self, ctx: &egui::Context) {
        self.checker.poll();
        if self.checker.live && self.shape_count() <= LIVE_LIMIT {
            self.check_now(ctx);
        }
    }

    fn problems_panel(&mut self, ui: &mut egui::Ui) {
        let shapes = self.shape_count();
        let now = self.check_key();
        let actions = problems::show(
            ui,
            &mut self.checker,
            &self.tech,
            now,
            shapes > LIVE_LIMIT,
            shapes == 0,
        );
        if actions.check {
            self.check_now(ui.ctx());
        }
        if let Some(area) = actions.select.and_then(|i| self.checker.select(i)) {
            self.canvas.reveal(area, self.tech.lambda.unwrap_or(1));
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) -> Vec<Command> {
        let mut out = Vec::new();
        if self.confirm.is_some() {
            return out;
        }
        ctx.input_mut(|i| {
            // Shift variants first: Ctrl+Shift+Z also matches Ctrl+Z.
            for (shortcut, command) in [
                (REDO_SHIFT, Command::Redo),
                (SAVE_AS, Command::SaveAs),
                (UNDO, Command::Undo),
                (REDO, Command::Redo),
                (SAVE, Command::Save),
                (OPEN, Command::Open),
                (NEW, Command::New),
                (QUIT, Command::Quit),
                (SELECT_ALL, Command::SelectAll),
            ] {
                if i.consume_shortcut(&shortcut) {
                    out.push(command);
                }
            }
        });
        // Single keys only when no text field is being typed in.
        if !ctx.egui_wants_keyboard_input() {
            ctx.input_mut(|i| {
                for (key, command) in [
                    (Key::S, Command::Tool(Tool::Select)),
                    (Key::B, Command::Tool(Tool::Box)),
                    (Key::M, Command::Tool(Tool::Move)),
                    (Key::Delete, Command::Delete),
                    (Key::Backspace, Command::Delete),
                    (Key::Escape, Command::Cancel),
                    (Key::F, Command::Fit),
                    (Key::F5, Command::CheckNow),
                    (Key::Plus, Command::ZoomIn),
                    (Key::Equals, Command::ZoomIn),
                    (Key::Minus, Command::ZoomOut),
                ] {
                    if i.consume_key(Mods::NONE, key) {
                        out.push(command);
                    }
                }
            });
        }
        out
    }

    // ---------------------------------------------------------------- UI

    fn menu_bar(&mut self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        let ctx = ui.ctx().clone();
        let item =
            |ui: &mut egui::Ui, text: &str, shortcut: Option<&KeyboardShortcut>, enabled: bool| {
                let mut button = egui::Button::new(text);
                if let Some(s) = shortcut {
                    button = button.shortcut_text(ctx.format_shortcut(s));
                }
                ui.add_enabled(enabled, button).clicked()
            };
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if item(ui, "New", Some(&NEW), true) {
                    commands.push(Command::New);
                }
                if item(ui, "Open…", Some(&OPEN), true) {
                    commands.push(Command::Open);
                }
                ui.separator();
                if item(ui, "Save", Some(&SAVE), true) {
                    commands.push(Command::Save);
                }
                if item(ui, "Save As…", Some(&SAVE_AS), true) {
                    commands.push(Command::SaveAs);
                }
                if item(ui, "Export GDSII…", None, true) {
                    commands.push(Command::ExportGds);
                }
                ui.separator();
                if item(ui, "Quit", Some(&QUIT), true) {
                    commands.push(Command::Quit);
                }
            });
            ui.menu_button("Edit", |ui| {
                let doc = self.session.document();
                let undo = doc
                    .undo_label()
                    .map_or("Undo".to_string(), |l| format!("Undo {l}"));
                let redo = doc
                    .redo_label()
                    .map_or("Redo".to_string(), |l| format!("Redo {l}"));
                if item(ui, &undo, Some(&UNDO), doc.can_undo()) {
                    commands.push(Command::Undo);
                }
                if item(ui, &redo, Some(&REDO), doc.can_redo()) {
                    commands.push(Command::Redo);
                }
                ui.separator();
                let any = !self.session.selection().is_empty();
                let del = ui
                    .add_enabled(any, egui::Button::new("Delete").shortcut_text("Del"))
                    .clicked();
                if del {
                    commands.push(Command::Delete);
                }
                if item(ui, "Select All", Some(&SELECT_ALL), true) {
                    commands.push(Command::SelectAll);
                }
            });
            ui.menu_button("View", |ui| {
                if ui
                    .add(egui::Button::new("Zoom to Fit").shortcut_text("F"))
                    .clicked()
                {
                    commands.push(Command::Fit);
                }
                if ui
                    .add(egui::Button::new("Zoom In").shortcut_text("+"))
                    .clicked()
                {
                    commands.push(Command::ZoomIn);
                }
                if ui
                    .add(egui::Button::new("Zoom Out").shortcut_text("−"))
                    .clicked()
                {
                    commands.push(Command::ZoomOut);
                }
            });
            ui.menu_button("Check", |ui| {
                let mut live = self.checker.live;
                if ui.checkbox(&mut live, "Check as I draw").clicked() {
                    commands.push(Command::ToggleLiveCheck);
                }
                if ui
                    .add(egui::Button::new("Check Now").shortcut_text("F5"))
                    .clicked()
                {
                    commands.push(Command::CheckNow);
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About ICLP").clicked() {
                    commands.push(Command::About);
                }
            });
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        ui.horizontal(|ui| {
            for (tool, label, tip) in [
                (
                    Tool::Select,
                    "Select",
                    "S: click to select, Shift+click to add, drag a selected shape to move it, \
                     drag elsewhere to select everything in a box",
                ),
                (
                    Tool::Box,
                    "Box",
                    "B: drag to draw a rectangle on the active layer",
                ),
                (
                    Tool::Move,
                    "Move",
                    "M: drag to move the selection (or the shape under the pointer)",
                ),
            ] {
                if ui
                    .selectable_label(self.session.tool() == tool, label)
                    .on_hover_text(tip)
                    .clicked()
                {
                    commands.push(Command::Tool(tool));
                }
            }
            ui.separator();

            let active = self
                .session
                .library()
                .layer_name(self.session.active_layer())
                .unwrap_or("")
                .to_string();
            ui.label("Drawing on");
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::hover());
            palette::swatch(ui.painter(), rect, &self.palette.style(&active).1);
            ui.strong(&active);
            ui.separator();

            let grid = self.session.grid_mut();
            ui.checkbox(&mut grid.snap, "Snap to grid")
                .on_hover_text("Keep every point on the grid. Beginners: leave this on.");
            let dbu = f64::from(self.tech.dbu_per_micron);
            let lambda = self.tech.lambda;
            let describe = |pitch: i64| {
                let um = pitch as f64 / dbu;
                match lambda {
                    Some(l) if pitch == l => format!("{um} µm (1 λ)"),
                    Some(l) if pitch % l == 0 => format!("{um} µm ({} λ)", pitch / l),
                    _ => format!("{um} µm"),
                }
            };
            let current = grid.pitch();
            egui::ComboBox::from_id_salt("grid pitch")
                .selected_text(format!("Grid {}", describe(current)))
                .show_ui(ui, |ui| {
                    for um in PITCHES_UM {
                        let pitch = (um * dbu).round() as i64;
                        if pitch >= 1
                            && ui
                                .selectable_label(pitch == current, describe(pitch))
                                .clicked()
                        {
                            grid.set_pitch(pitch);
                        }
                    }
                });
        });
    }

    fn status_bar(&self, ui: &mut egui::Ui, status: &canvas::Status) {
        ui.horizontal(|ui| {
            let dbu = f64::from(self.session.library().dbu_per_micron());
            let pos = match status.cursor {
                Some(p) => format!(
                    "x {:.3} µm   y {:.3} µm",
                    p.x as f64 / dbu,
                    p.y as f64 / dbu
                ),
                None => String::from("—"),
            };
            ui.monospace(pos);
            ui.separator();
            ui.label(self.session.message().unwrap_or("Ready"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("1 µm = {:.1} px", status.pixels_per_micron));
                let n = self.session.selection().len();
                if n > 0 {
                    ui.separator();
                    ui.label(format!("{n} selected"));
                }
                if status.approximated > 0 {
                    ui.separator();
                    ui.label(format!(
                        "{} angled shapes drawn as boxes",
                        status.approximated
                    ))
                    .on_hover_text(
                        "Shapes with diagonal edges are shown by their outline box for now.",
                    );
                }
            });
        });
    }

    fn palette_panel(&mut self, ui: &mut egui::Ui) {
        let lib = self.session.library();
        let extra: Vec<String> = lib
            .layer_names()
            .map(|(_, n)| n)
            .filter(|n| self.tech.layer(n).is_none())
            .map(str::to_string)
            .collect();
        let active = lib
            .layer_name(self.session.active_layer())
            .unwrap_or("")
            .to_string();
        let changes = egui::ScrollArea::vertical()
            .show(ui, |ui| {
                palette::show(ui, &self.tech, &extra, &active, &self.hidden)
            })
            .inner;
        if let Some(name) = changes.activate {
            self.hidden.remove(&name);
            self.session.set_active_layer(&name);
        }
        if let Some(name) = changes.toggle_visible
            && !self.hidden.remove(&name)
        {
            self.hidden.insert(name);
        }
        // Tell the session, so hidden shapes cannot be picked.
        let states: Vec<_> = self
            .session
            .library()
            .layer_names()
            .map(|(id, n)| (id, self.hidden.contains(n)))
            .collect();
        for (id, hide) in states {
            if self.session.is_hidden(id) != hide {
                self.session.set_hidden(id, hide);
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(pending) = self.confirm.clone() {
            #[derive(PartialEq)]
            enum Choice {
                Save,
                Discard,
                Cancel,
            }
            let mut choice = None;
            let verb = match pending {
                Pending::New => "starting a new design",
                Pending::Open(_) => "opening another design",
                Pending::Quit => "quitting",
            };
            let modal = egui::Modal::new(egui::Id::unique("unsaved changes")).show(ctx, |ui| {
                ui.set_max_width(360.0);
                ui.heading("Save your changes?");
                ui.label(format!(
                    "“{}” has changes that are not saved. Save them before {verb}?",
                    self.name
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        choice = Some(Choice::Save);
                    }
                    if ui.button("Don't save").clicked() {
                        choice = Some(Choice::Discard);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(Choice::Cancel);
                    }
                });
            });
            if modal.should_close() && choice.is_none() {
                choice = Some(Choice::Cancel);
            }
            match choice {
                Some(Choice::Save) => {
                    if self.save() {
                        self.confirm = None;
                        self.proceed(pending, Some(ctx));
                    }
                }
                Some(Choice::Discard) => {
                    self.confirm = None;
                    self.proceed(pending, Some(ctx));
                }
                Some(Choice::Cancel) => self.confirm = None,
                None => {}
            }
        }

        if let Some(notice) = &self.notice {
            let mut close = false;
            egui::Window::new(notice.title.clone())
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(420.0);
                    for line in &notice.lines {
                        ui.label(line);
                    }
                    ui.add_space(6.0);
                    close = ui.button("OK").clicked();
                });
            if close {
                self.notice = None;
            }
        }

        let mut about = self.about;
        egui::Window::new("About ICLP")
            .open(&mut about)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading(format!("ICLP {}", env!("CARGO_PKG_VERSION")));
                ui.label(
                    "The integrated circuit layout program: learn chip design by drawing one.",
                );
                ui.label("Free software under the GNU General Public License, version 2 or later.");
                ui.hyperlink("https://github.com/kieyard/ICLP");
            });
        self.about = about;
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Pending::Quit);
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = format!(
            "{}{} — ICLP",
            self.name,
            if self.dirty() { " •" } else { "" }
        );
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let checking = self.checker.busy();
        let Some(job) = &mut self.screenshot else {
            return;
        };
        ctx.request_repaint();
        job.frames += 1;
        // Wait for the design check, so the picture always shows its result.
        if job.frames == 4 && checking && job.waited < 3000 {
            job.frames -= 1;
            job.waited += 1;
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // A few frames let the window settle at its final size and the
        // canvas fit the design before the picture is taken.
        if job.frames == 5 && !job.requested {
            job.requested = true;
            let path = job.path.clone();
            let outcome = self.outcome.clone();
            let ctx2 = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    let rgba: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_array()).collect();
                    match files::write_png(&path, image.resolution(), &rgba) {
                        Ok(()) => println!("Saved screenshot to {}", path.display()),
                        Err(e) => outcome.fail(format!("could not save the screenshot: {e}")),
                    }
                    ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
                }),
            ));
        } else if job.frames > 600 {
            self.outcome
                .fail("the screenshot was never delivered by the window system".into());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if job.frames == 4 {
            self.canvas.fit_next_frame();
        }
    }
}

impl eframe::App for IclpApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_close_request(&ctx);
        let mut commands = self.shortcuts(&ctx);

        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui, &mut commands));
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui, &mut commands));
        let mut status = canvas::Status::default();
        let status_panel = egui::Panel::bottom("status").show(ui, |ui| {
            // Filled in after the canvas; reserve the height now.
            ui.allocate_space(egui::vec2(
                0.0,
                ui.text_style_height(&egui::TextStyle::Body),
            ));
        });
        egui::Panel::left("layers")
            .resizable(true)
            .default_size(190.0)
            .show(ui, |ui| self.palette_panel(ui));
        self.live_check(&ctx);
        egui::Panel::right("problems")
            .resizable(true)
            .default_size(280.0)
            .show(ui, |ui| self.problems_panel(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let key = self.check_key();
                let marks = canvas::Marks {
                    violations: self.checker.report().map_or(&[], |r| &r.violations),
                    selected: self.checker.selected(),
                    outdated: !self.checker.busy() && !self.checker.is_current(key),
                    tech: &self.tech,
                };
                status =
                    self.canvas
                        .show(ui, &mut self.session, &self.palette, &self.hidden, &marks);
            });
        let status_rect = status_panel.response.rect;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(status_rect.shrink2(egui::vec2(8.0, 2.0))),
            |ui| self.status_bar(ui, &status),
        );

        for command in commands {
            self.run(command, &ctx);
        }
        self.dialogs(&ctx);
        self.update_title(&ctx);
        self.screenshot_step(&ctx);
    }
}

fn new_library(tech: &Technology) -> Library {
    Library::new("untitled", tech.dbu_per_micron).with_technology(tech.name.clone())
}

/// The layer selected when a design opens: metal 1 if the technology has
/// it (the easiest layer to start drawing with), else its first layer.
fn default_layer(tech: &Technology) -> &str {
    tech.layer("metal1")
        .map(|_| "metal1")
        .or_else(|| tech.layers.first().map(|l| l.name.as_str()))
        .unwrap_or("metal1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_geom::Rect;

    fn app() -> IclpApp {
        IclpApp::build(Args::default(), Outcome::default()).unwrap()
    }

    fn draw_something(app: &mut IclpApp) {
        app.session.set_tool(Tool::Box);
        app.session.pointer(
            iclp_edit::Pointer::Down,
            [0.0, 0.0],
            iclp_edit::Modifiers::NONE,
        );
        app.session.pointer(
            iclp_edit::Pointer::Move,
            [500.0, 500.0],
            iclp_edit::Modifiers::NONE,
        );
        app.session.pointer(
            iclp_edit::Pointer::Up,
            [500.0, 500.0],
            iclp_edit::Modifiers::NONE,
        );
    }

    #[test]
    fn a_new_app_is_clean_and_uses_the_lambda_grid() {
        let app = app();
        assert!(!app.dirty());
        assert_eq!(app.session.grid().pitch(), 100);
        assert_eq!(app.name, "untitled");
    }

    #[test]
    fn unsaved_work_is_not_thrown_away_without_asking() {
        let mut app = app();
        draw_something(&mut app);
        assert!(app.dirty());
        app.request(Pending::New);
        assert_eq!(app.confirm, Some(Pending::New));
        assert!(
            app.dirty(),
            "the drawing must survive until the user answers"
        );

        // "Don't save" goes ahead.
        app.confirm = None;
        app.proceed(Pending::New, None);
        assert!(!app.dirty());
        let lib = app.session.library();
        assert_eq!(lib.flat_shape_count(app.session.cell()), 0);

        // Nothing to lose: no question.
        app.request(Pending::New);
        assert_eq!(app.confirm, None);
    }

    #[test]
    fn saving_marks_the_design_clean_and_names_it() {
        let dir = std::env::temp_dir().join(format!("iclp-app-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("inverter.iclp");
        let mut app = app();
        draw_something(&mut app);
        assert!(app.save_to(path.clone()));
        assert!(!app.dirty());
        assert_eq!(app.name, "inverter");
        assert_eq!(app.path.as_deref(), Some(path.as_path()));

        let mut other = self::app();
        assert!(other.open_path(path));
        assert!(!other.dirty());
        let cell = other.session.cell();
        let lib = other.session.library();
        let shapes: Vec<Rect> = lib
            .cell(cell)
            .unwrap()
            .shapes()
            .map(|(_, _, s)| s.bbox())
            .collect();
        assert_eq!(shapes, vec![Rect::new(0, 0, 500, 500)]);
    }

    #[test]
    fn imports_are_never_saved_over_and_open_errors_are_shown() {
        let mut app = app();
        let legacy = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../iclp-io/tests/fixtures/legacy/NOT_GATE.txt");
        assert!(app.open_path(legacy));
        assert_eq!(app.name, "NOT_GATE (imported)");
        assert!(app.path.is_none(), "Save must ask for a new .iclp name");
        assert!(!app.open_path("missing.iclp".into()));
        assert!(app.notice.as_ref().unwrap().title.contains("missing.iclp"));
    }

    #[test]
    fn mistakes_are_found_while_drawing_and_clear_when_undone() {
        let ctx = egui::Context::default();
        let mut app = app();
        let check = |app: &mut IclpApp| {
            app.live_check(&ctx);
            let start = std::time::Instant::now();
            while app.checker.busy() {
                assert!(start.elapsed().as_secs() < 20, "no answer");
                std::thread::sleep(std::time::Duration::from_millis(1));
                app.live_check(&ctx);
            }
            app.checker.report().unwrap().violations.len()
        };
        assert_eq!(check(&mut app), 0);
        // 5λ of metal1 is wide enough, but 1λ of poly isn't.
        draw_something(&mut app);
        assert_eq!(check(&mut app), 0);
        app.session.set_active_layer("poly");
        let (to, none) = ([1100.0, 500.0], iclp_edit::Modifiers::NONE);
        app.session
            .pointer(iclp_edit::Pointer::Down, [1000.0, 0.0], none);
        app.session.pointer(iclp_edit::Pointer::Move, to, none);
        app.session.pointer(iclp_edit::Pointer::Up, to, none);
        assert_eq!(check(&mut app), 1);
        app.run(Command::Undo, &ctx);
        assert_eq!(check(&mut app), 0);

        // Switched off, nothing is checked until asked.
        app.run(Command::ToggleLiveCheck, &ctx);
        app.run(Command::Redo, &ctx);
        app.live_check(&ctx);
        assert!(!app.checker.busy());
        assert!(!app.checker.is_current(app.check_key()));
        app.run(Command::CheckNow, &ctx);
        assert_eq!(check(&mut app), 1);
        // Another design starts afresh.
        app.new_design();
        assert!(app.checker.result().is_none());
    }
}
