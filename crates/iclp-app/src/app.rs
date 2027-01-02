// SPDX-License-Identifier: GPL-2.0-or-later
//! The application window: menus, toolbar, layer palette, canvas and
//! status bar, plus file handling and keyboard shortcuts.

use crate::academy::{self, Academy, Action};
use crate::bits;
use crate::canvas::{self, Canvas};
use crate::checker::{Checker, FOLLOW_LIMIT, Key as CheckKey, LIVE_LIMIT, WATCH_LIMIT};
use crate::compare::Compare;
use crate::console::{self, Console};
use crate::cross::{Cross, Lit};
use crate::debug::Debug;
use crate::generate::{self, Generate};
use crate::inside::{self, Inside};
use crate::labels::{self, Choice};
use crate::nets::{Highlight, NetView};
use crate::own::{self, Own};
use crate::probe::Probe;
use crate::program::{self, Programs};
use crate::python::Code;
use crate::recorder::Recorder;
use crate::rules::{self, RuleEditor};
use crate::shelf::{self, Shelf};
use crate::slice::{Clicked, Look, Slice};
use crate::techs::{self, Techs};
use crate::volts::Volts;
use crate::{Args, bar, boxes, files, palette, problems, schematic, sims, truth, what_happens};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers as Mods};
use iclp_academy::{Design, Layout, Player, Screen, StepKind, Update, View};
use iclp_cpu::Circuit;
use iclp_db::Library;
use iclp_edit::{EditSession, Item, Tool, Turn};
use iclp_io::picture::Picture;
use iclp_render::Palette;
use iclp_tech::Technology;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{TryRecvError, channel};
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
/// The technology that lessons and new designs use.
pub const TEACHING: &str = "iclp-edu";

const PITCHES_UM: &[f64] = &[0.005, 0.01, 0.05, 0.1, 0.2, 0.5, 1.0, 5.0];

/// Everything the user can ask for from a menu, button or key.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Command {
    /// A new design in the technology of this one.
    New,
    /// A new design in the technology of that name.
    NewIn(&'static str),
    Open,
    Save,
    SaveAs,
    ExportGds,
    ExportOasis,
    ExportCif,
    ExportPicture,
    ExportNetlist,
    ExportVerilog,
    KeepCell,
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
    Turn(Turn),
    /// Finish the polygon or wire being drawn.
    Finish,
    EnterCell,
    LeaveCell,
    CheckNow,
    ToggleLiveCheck,
    ToggleAcademy,
    ToggleTransistors,
    ToggleBoxes,
    ToggleProbe,
    ToggleCompare,
    /// Go from the layout to the schematic, or back.
    ToggleSchematic,
    /// Make gates from a truth table.
    TruthTable,
    /// Show the two side by side, or only the one in use.
    ToggleBoth,
    ToggleRules,
    ToggleConsole,
    /// Go to the screen for RISC-V programs, or back.
    ToggleProgram,
    RunScript,
    /// Run the last script again.
    RunAgain,
    /// Start or stop writing down what is done as a script.
    Record,
    About,
}

/// What the Place tool puts down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placing {
    /// Transistors, contacts and taps.
    Parts,
    /// Cells of this design and from My Library.
    Cells,
    /// What the user's own generators draw.
    Own,
}

/// Something that would throw away unsaved changes, waiting for the user
/// to say whether to save first.
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    /// Start a new design in the technology of that name.
    New(String),
    Open(Option<PathBuf>),
    /// Start a lesson: its place in the list, and the step.
    Lesson(usize, usize),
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
    /// The file of the technology, if it doesn't come with ICLP.
    tech_file: Option<PathBuf>,
    /// Where to find technologies.
    techs: Techs,
    rules: RuleEditor,
    program: Programs,
    /// The learner's processor, one clock cycle at a time.
    debug: Debug,
    /// How the open cell was reached from the symbols around it.
    inside: Inside,
    /// The program of the lesson.
    practice: Programs,
    palette: Palette,
    session: EditSession,
    canvas: Canvas,
    /// Where Save writes; `None` for a new design or an import.
    path: Option<PathBuf>,
    /// Shown in the title bar.
    name: String,
    saved_revision: u64,
    hidden: BTreeSet<String>,
    /// Derived layers that are showing.
    derived: BTreeSet<String>,
    confirm: Option<Pending>,
    allow_close: bool,
    notice: Option<Notice>,
    about: bool,
    title: String,
    screenshot: Option<ScreenshotJob>,
    outcome: Outcome,
    checker: Checker,
    /// The "Show me what happens" window.
    what_happens: Option<what_happens::Window>,
    /// The window that asks for a label's name.
    label: Option<labels::Window>,
    /// The wire that is lit up, and problems with wires' names.
    nets: NetView,
    /// Shows the level of every wire.
    probe: Probe,
    volts: Volts,
    /// The voltages were on show in the last frame.
    volts_open: bool,
    compare: Compare,
    /// The schematic. It is `on` if it is what keys and tools are for.
    schematic: schematic::View,
    /// The layout and the schematic are both on show.
    both: bool,
    /// With both on show, the schematic is above the layout, not beside it.
    stacked: bool,
    /// The view is close to something small that a lesson step wants drawn.
    close_up: bool,
    cross: Cross,
    generate: Generate,
    /// The window that makes gates from a truth table.
    truth: truth::Form,
    /// My Library.
    shelf: Shelf,
    /// What the Place tool puts down.
    placing: Placing,
    /// The user's own generators.
    own: Own,
    /// The window that asks what to call a cell that is to be kept.
    keeping: Option<shelf::Window>,
    slice: Slice,
    /// Placed cells shown without what is inside them.
    boxes: boxes::Choice,
    widths: bar::Widths,
    console: Console,
    recorder: Recorder,
    /// Counts the designs opened, so results are never mixed up.
    design: u64,
    /// Shapes in the open cell, and the state they were counted in.
    counted: Option<(CheckKey, usize)>,
    academy: Academy,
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
        // Pictures must look the same on every computer, so they neither use
        // nor change the learner's progress.
        let remember = args.screenshot.is_none();
        let greet = args.file.is_none() && args.lesson.is_none();
        let mut app = Self::build(args, outcome)?;
        if remember {
            app.program
                .remember(academy::data_folder().map(|d| d.join("program.s")));
            let first_time = match app.academy.load_progress(academy::progress_file()) {
                Ok(found) => !found,
                Err(e) => {
                    app.error("Could not read your Academy progress".into(), e);
                    false
                }
            };
            app.academy.welcome = first_time && greet;
            app.techs.folder = techs::folder();
            app.own.set_folder(own::folder());
            app.console.modules = own::folder();
            app.shelf.set_folder(shelf::folder(), app.techs.clone());
        }
        Ok(app)
    }

    /// Everything but the GPU set-up, so tests can make an app.
    fn build(args: Args, outcome: Outcome) -> Result<Self, CreateError> {
        let tech = iclp_tech::bundled(TEACHING).expect("iclp-edu is bundled");
        let palette = Palette::from_technology(&tech);
        let session = EditSession::open(new_library(&tech), default_layer(&tech));
        let mut app = IclpApp {
            tech: Arc::new(tech),
            tech_file: None,
            techs: Techs::default(),
            rules: RuleEditor::default(),
            program: Programs::new(None),
            debug: Debug::default(),
            inside: Inside::default(),
            practice: Programs::for_lessons(),
            palette,
            session,
            canvas: Canvas::new(),
            path: None,
            name: "untitled".into(),
            saved_revision: 0,
            hidden: BTreeSet::new(),
            derived: BTreeSet::new(),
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
            what_happens: None,
            label: None,
            nets: NetView::default(),
            probe: Probe::default(),
            volts: Volts::default(),
            volts_open: false,
            compare: Compare::default(),
            schematic: schematic::View::default(),
            both: false,
            stacked: false,
            close_up: false,
            cross: Cross::default(),
            generate: Generate::default(),
            truth: truth::Form::default(),
            shelf: Shelf::default(),
            placing: Placing::Parts,
            own: Own::default(),
            keeping: None,
            slice: Slice::default(),
            boxes: boxes::Choice::default(),
            widths: bar::Widths::default(),
            console: Console::default(),
            recorder: Recorder::default(),
            design: 0,
            counted: None,
            academy: Academy::new(),
        };
        app.new_design(TEACHING);
        if let Some(id) = args.lesson {
            // "A01.2:4" opens the lesson at its fourth step.
            let (id, step) = match id.split_once(':') {
                Some((id, n)) => {
                    let n: usize = n.parse().map_err(|_| format!("bad step number {n:?}"))?;
                    (id.to_owned(), n.saturating_sub(1))
                }
                None => (id, 0),
            };
            let lesson = app.academy.find(&id).ok_or_else(|| {
                let ids: Vec<&str> = app.academy.lessons.iter().map(|l| l.id.as_str()).collect();
                format!("there is no lesson {id:?}; choose from {}", ids.join(", "))
            })?;
            app.start_lesson(lesson, step);
        }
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
        // Drawings made for a lesson are practice: only the step is kept,
        // unless the learner chose to save the file.
        if self.academy.player.is_some() && self.path.is_none() {
            return false;
        }
        self.session.revision() != self.saved_revision
    }

    // ------------------------------------------------------------- files

    fn start(&mut self, lib: Library, path: Option<PathBuf>, name: String, warnings: Vec<String>) {
        let beside = path.as_deref().and_then(std::path::Path::parent);
        let techs::Found {
            tech,
            file,
            warning: tech_warning,
        } = self.techs.for_design(&lib, beside);
        let mut warnings = warnings;
        warnings.extend(generate::warnings(&lib));
        let keep = self
            .session
            .library()
            .layer_name(self.session.active_layer())
            .filter(|n| tech.layer(n).is_some())
            .map(str::to_string);
        let active = keep.unwrap_or_else(|| default_layer(&tech).to_string());
        let mut session = EditSession::open(lib, &active);
        if let Some(pitch) = tech.lambda.or(tech.grid) {
            session.grid_mut().set_pitch(pitch);
        }
        self.rules.follow(file.as_deref());
        self.tech_file = file;
        self.set_technology(tech);
        self.academy.leave_lesson();
        self.keeping = None;
        self.boxes = boxes::Choice::default();
        self.saved_revision = session.revision();
        self.session = session;
        self.schematic.open(&self.session);
        self.both = false;
        self.path = path;
        self.name = name;
        self.hidden.clear();
        self.derived.clear();
        self.canvas.reset();
        let warnings: Vec<String> = tech_warning.into_iter().chain(warnings).collect();
        if !warnings.is_empty() {
            self.notice = Some(Notice {
                title: format!("Opened {} with notes", self.name),
                lines: warnings,
            });
        }
    }

    /// Checks and draws the open design with this technology from now on.
    fn set_technology(&mut self, tech: Technology) {
        self.palette = Palette::from_technology(&tech);
        self.shelf.set_technology(&tech);
        self.derived
            .retain(|name| tech.derived.iter().any(|d| d.name == *name));
        self.tech = Arc::new(tech);
        // Whatever is known about the design has to be worked out again.
        self.design += 1;
        self.checker.reset();
    }

    /// Makes the open design one for another technology with the same layers.
    fn use_technology(&mut self, name: &str) {
        let beside = self.path.as_deref().and_then(std::path::Path::parent);
        match self.techs.find(name, beside) {
            Some(Ok((tech, file))) => {
                self.rules.follow(file.as_deref());
                self.tech_file = file;
                self.set_technology(tech);
                self.session.set_technology(name);
            }
            Some(Err(e)) => self.error(format!("Could not use {name}"), e),
            None => self.error(format!("Could not use {name}"), "It is gone.".into()),
        }
    }

    /// Starts an empty design in the technology of that name.
    fn new_design(&mut self, tech: &str) {
        let known = match self.techs.find(tech, None) {
            Some(Ok((tech, _))) => Some(tech),
            Some(Err(e)) => {
                self.error(format!("Could not use {tech}"), e);
                return;
            }
            None => iclp_tech::bundled(TEACHING),
        };
        let tech = known.expect("iclp-edu is bundled");
        self.start(new_library(&tech), None, "untitled".into(), Vec::new());
    }

    /// Opens a design. Returns false (and shows why) if it could not be read.
    fn open_path(&mut self, path: PathBuf) -> bool {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("s"))
        {
            self.program.on = true;
            self.program.open_file(path);
            return true;
        }
        self.program.close();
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
            .add_filter(
                "All designs",
                &["iclp", "gds", "gdsii", "gds2", "oas", "oasis", "cif", "txt"],
            )
            .add_filter("ICLP design", &["iclp"])
            .add_filter("GDSII", &["gds", "gdsii", "gds2"])
            .add_filter("OASIS", &["oas", "oasis"])
            .add_filter("CIF", &["cif"])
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

    /// Exports the whole design for other programs.
    fn export(&mut self, format: &str, extension: &str) {
        let picked = rfd::FileDialog::new()
            .set_title(format!("Export {format}"))
            .add_filter(format, &[extension])
            .set_file_name(self.export_name(extension))
            .save_file();
        if let Some(path) = picked {
            let path = files::with_extension(path, extension);
            let result = files::export(self.session.library(), &self.tech, &path);
            self.exported(&path, result);
        }
    }

    /// Saves a picture of the open cell, without the layers that are hidden.
    fn export_picture(&mut self) {
        let Some(picture) = self.picture() else {
            self.error(
                "Nothing to draw".into(),
                "This cell is empty, or all of its layers are hidden.".into(),
            );
            return;
        };
        let picked = rfd::FileDialog::new()
            .set_title("Export picture")
            .add_filter("PNG picture", &["png"])
            .add_filter("SVG drawing", &["svg"])
            .set_file_name(self.export_name("png"))
            .save_file();
        if let Some(path) = picked {
            let path = files::with_extension(path, "png");
            let result = picture.save(&path);
            self.exported(&path, result);
        }
    }

    /// Saves a state-flow diagram.
    fn save_diagram(&mut self, svg: &str) {
        let picked = rfd::FileDialog::new()
            .set_title("Save this picture")
            .add_filter("SVG drawing", &["svg"])
            .set_file_name(self.export_name("svg"))
            .save_file();
        if let Some(path) = picked {
            let path = files::with_extension(path, "svg");
            self.exported(
                &path,
                std::fs::write(&path, svg).map_err(iclp_io::Error::from),
            );
        }
    }

    /// Saves the circuit of the open cell for simulators.
    fn export_netlist(&mut self) {
        if self.in_schematic() {
            let lib = self.session.library();
            match iclp_schematic::circuit(lib, self.session.cell(), &self.tech) {
                Ok(drawn) => self.save_netlist(&drawn.netlist.to_spice(&self.tech)),
                Err(e) => self.error("Could not export the schematic".into(), format!("{e}.")),
            }
            return;
        }
        let (lib, cell) = (self.session.library(), self.session.cell());
        let circuit = iclp_schematic::laid_out(lib, cell, &self.tech);
        if circuit.transistors.is_empty() {
            self.error(
                "Nothing to export".into(),
                "There are no transistors in this cell yet. There is one wherever poly \
                 crosses diffusion."
                    .into(),
            );
            return;
        }
        let text = iclp_extract::spice(&circuit, lib, cell, &self.tech);
        self.save_netlist(&text);
    }

    fn save_netlist(&mut self, text: &str) {
        let picked = rfd::FileDialog::new()
            .set_title("Export SPICE netlist")
            .add_filter("SPICE netlist", &["sp", "spice", "cir"])
            .set_file_name(self.export_name("sp"))
            .save_file();
        let Some(path) = picked else { return };
        let path = files::with_extension(path, "sp");
        if let Err(e) = std::fs::write(&path, text) {
            self.error(
                format!("Could not export {}", path.display()),
                e.to_string(),
            );
            return;
        }
        let lines: Vec<String> = text
            .lines()
            .filter_map(|l| l.strip_prefix("* WARNING: "))
            .map(str::to_owned)
            .collect();
        if !lines.is_empty() {
            self.notice = Some(Notice {
                title: "Exported with notes".into(),
                lines,
            });
        }
    }

    /// Saves the open cell as Verilog: its schematic, or else its layout.
    fn export_verilog(&mut self) {
        let lib = self.session.library();
        let text = match iclp_verilog::write(lib, self.session.cell(), &self.tech) {
            Ok(text) => text,
            Err(e) => {
                self.error("Could not export this cell".into(), format!("{e}."));
                return;
            }
        };
        let picked = rfd::FileDialog::new()
            .set_title("Export Verilog")
            .add_filter("Verilog", &["v"])
            .set_file_name(self.export_name("v"))
            .save_file();
        let Some(path) = picked else { return };
        let path = files::with_extension(path, "v");
        if let Err(e) = std::fs::write(&path, text) {
            self.error(
                format!("Could not export {}", path.display()),
                e.to_string(),
            );
        }
    }

    /// Opens a netlist to compare the cell with.
    fn open_netlist(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Compare with a netlist")
            .add_filter(
                "Netlists",
                &["sp", "spice", "cir", "ckt", "net", "cdl", "v", "sv"],
            )
            .pick_file();
        let Some(path) = picked else { return };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let text = String::from_utf8_lossy(&bytes);
                self.compare.set(&name, None, &text);
            }
            Err(e) => self.error(format!("Could not open {}", path.display()), e.to_string()),
        }
    }

    fn picture(&self) -> Option<Picture> {
        let lib = self.session.library();
        let visible = |name: &str| !self.hidden.contains(name);
        let derived = |name: &str| self.derived.contains(name);
        Picture::new(lib, self.session.cell(), &self.tech, &visible, &derived)
    }

    fn export_name(&self, extension: &str) -> String {
        let name = self.name.trim_end_matches(" (imported)");
        format!("{name}.{extension}")
    }

    fn exported(&mut self, path: &std::path::Path, result: Result<(), iclp_io::Error>) {
        if let Err(e) = result {
            self.error(
                format!("Could not export {}", path.display()),
                e.to_string(),
            );
        }
    }

    fn error(&mut self, title: String, message: String) {
        self.notice = Some(Notice {
            title,
            lines: vec![message],
        });
    }

    /// Whether there is a rule that isn't saved. If so, it's shown.
    fn rule_unfinished(&mut self) -> bool {
        let unfinished = self.rules.unsaved();
        if unfinished {
            self.rules.on = true;
            self.academy.open = false;
            self.schematic.on = false;
            self.notice = Some(Notice {
                title: "Finish your rule first".into(),
                lines: vec![
                    "What you wrote in My Rules isn't saved yet. Save or cancel it.".into(),
                ],
            });
        }
        unfinished
    }

    /// Runs `pending` now, or asks first if that would lose changes.
    fn request(&mut self, pending: Pending) {
        if self.rule_unfinished() {
            return;
        }
        if self.dirty() {
            self.confirm = Some(pending);
        } else {
            self.proceed(pending, None);
        }
    }

    fn proceed(&mut self, pending: Pending, ctx: Option<&egui::Context>) {
        match pending {
            Pending::New(tech) => self.new_design(&tech),
            Pending::Open(Some(path)) => {
                self.open_path(path);
            }
            Pending::Open(None) => self.pick_and_open(),
            Pending::Lesson(lesson, step) => self.start_lesson(lesson, step),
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
        let edits = matches!(
            command,
            Command::Undo
                | Command::Redo
                | Command::Delete
                | Command::SelectAll
                | Command::Turn(_)
                | Command::Finish
                | Command::EnterCell
                | Command::LeaveCell
        );
        if command == Command::CheckNow && self.debugging() {
            self.program.cycle_or_pause();
            return;
        }
        if edits && self.simulating() {
            // Nobody wants a drawing they can't see to change.
            return;
        }
        match command {
            _ if self.program.on && self.run_in_program(command) => {}
            _ if self.in_schematic() && self.run_in_schematic(command) => {}
            Command::New => self.request(Pending::New(self.tech.name.clone())),
            Command::NewIn(tech) => self.request(Pending::New(tech.into())),
            Command::Open => self.request(Pending::Open(None)),
            Command::Save => {
                self.save();
            }
            Command::SaveAs => {
                self.save_as();
            }
            Command::ExportGds => self.export("GDSII", "gds"),
            Command::ExportOasis => self.export("OASIS", "oas"),
            Command::ExportCif => self.export("CIF", "cif"),
            Command::ExportPicture => self.export_picture(),
            Command::ExportNetlist => self.export_netlist(),
            Command::ExportVerilog => self.export_verilog(),
            Command::KeepCell => self.ask_to_keep(),
            Command::Quit if self.rule_unfinished() => {}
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
            Command::Delete if self.session.is_tracing() => self.session.step_back(),
            Command::Delete => self.session.delete_selection(),
            Command::SelectAll => self.session.select_all(),
            Command::Turn(turn) => self.session.turn(turn),
            Command::Finish => self.session.finish(),
            Command::EnterCell => match self.session.selected_cell() {
                Some(id) => {
                    self.session.enter(id);
                }
                None => self.session.say("Select a placed cell to edit it"),
            },
            Command::LeaveCell => {
                if !self.session.leave() {
                    self.leave_symbol(1);
                }
            }
            // One thing at a time: what is being drawn, then the light, then the
            // selection.
            Command::Cancel if self.session.is_tracing() => self.session.cancel(),
            Command::Cancel if self.compare.highlight().is_some() => self.compare.unpick(),
            Command::Cancel if self.nets.is_on() => self.nets.clear(),
            Command::Cancel if self.slice.highlight().is_some() => self.slice.unpick(),
            Command::Cancel if self.session.tool() == Tool::Slice => {
                self.slice.close();
                self.session.set_tool(Tool::Select);
            }
            Command::Cancel if self.session.tool() == Tool::Probe => {
                if !self.probe.forget_wire() {
                    self.toggle_probe();
                }
            }
            Command::Cancel if self.session.tool() == Tool::Place => {
                self.session.set_tool(Tool::Select);
            }
            Command::Cancel => self.session.cancel(),
            Command::Fit => self.fit_view(),
            Command::ZoomIn | Command::ZoomOut => {
                let size = self.canvas.viewport.size();
                let factor = if command == Command::ZoomIn { 2.0 } else { 0.5 };
                self.canvas
                    .viewport
                    .zoom_at([size[0] / 2.0, size[1] / 2.0], factor);
            }
            // At first, you draw everything yourself.
            Command::Tool(Tool::Place) if !self.can_generate() => {}
            Command::Tool(tool) => self.session.set_tool(tool),
            Command::CheckNow => self.check_now(ctx),
            Command::ToggleAcademy => self.academy.open = !self.academy.open,
            Command::ToggleLiveCheck => self.checker.live = !self.checker.live,
            Command::ToggleTransistors => self.nets.transistors = !self.nets.transistors,
            Command::ToggleBoxes => self.boxes.switch_all(),
            Command::ToggleProbe => self.toggle_probe(),
            Command::ToggleCompare => {
                self.compare.on = !self.compare.on;
                self.compare.unpick();
                let cell = self.session.library().cell(self.session.cell());
                let drawn = cell.is_some_and(|c| c.schematic().is_some());
                if self.compare.on && drawn && !self.compare.is_set() {
                    self.compare.set_own();
                }
            }
            Command::TruthTable => self.truth.open = !self.truth.open,
            Command::ToggleSchematic => {
                self.session.cancel();
                self.schematic.on = !self.schematic.on;
            }
            Command::ToggleBoth => {
                self.both = !self.both;
                self.arrange();
                self.canvas.fit_next_frame();
                self.schematic.fit();
            }
            Command::ToggleRules if self.academy.player.is_some() => {}
            Command::ToggleRules => {
                self.rules.on = !self.rules.on;
                if self.rules.on {
                    self.academy.open = false;
                    self.schematic.on = false;
                }
            }
            // In a lesson, you do everything yourself.
            Command::ToggleConsole | Command::RunScript | Command::RunAgain | Command::Record
                if self.academy.player.is_some() => {}
            Command::ToggleProgram => {
                self.program.on = true;
                self.program.take_over();
                self.debug.on = false;
            }
            Command::ToggleConsole => match self.console.on {
                true => self.console.on = false,
                false => self.console.open(),
            },
            Command::RunScript => self.pick_and_run(),
            Command::RunAgain => {
                if let Some(path) = self.console.script.clone() {
                    self.console.run(Code::Script(path));
                }
            }
            Command::Record if self.recorder.is_on() => {
                if !self.recorder.stop(&self.session, &self.tech) {
                    self.session
                        .say("Nothing was changed, so there is no script");
                }
            }
            Command::Record => {
                self.recorder.start(self.design, &self.session);
                self.session
                    .say("Recording. Draw, and then stop from the Script menu");
            }
            Command::About => self.about = true,
        }
    }

    fn pick_and_run(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Run a script on this design")
            .add_filter("Python script", &["py"]);
        let last = self.console.script.as_deref();
        if let Some(folder) = last.or(self.path.as_deref()).and_then(|p| p.parent()) {
            dialog = dialog.set_directory(folder);
        }
        if let Some(path) = dialog.pick_file() {
            self.console.run(Code::Script(path));
        }
    }

    /// The technology as scripts can find it: a name or a file.
    fn technology_spec(&self) -> String {
        match &self.tech_file {
            Some(file) => file.to_string_lossy().into_owned(),
            None => self.tech.name.clone(),
        }
    }

    /// Goes on with the console and the recording.
    fn follow_scripts(&mut self, ctx: &egui::Context) {
        let home = || std::env::home_dir().unwrap_or_default();
        let folder = self.path.as_deref().and_then(std::path::Path::parent);
        let technology = self.technology_spec();
        let open = console::Open {
            design: self.design,
            technology,
            folder: folder.map_or_else(home, std::path::Path::to_path_buf),
            session: &mut self.session,
        };
        self.console.follow(ctx, open);
        if std::mem::take(&mut self.console.look) {
            let places = self.console.shown(self.design);
            let all = places.iter().copied().reduce(|a, b| a.union_bbox(&b));
            if let Some(all) = all
                && !self.canvas.shows(&all)
            {
                self.canvas.fit_area_next_frame(all);
            }
        }
        if self.recorder.follow(self.design, &self.session) {
            self.session
                .say("Recording has stopped, as the design was closed");
        }
    }

    /// Whether tools and keys are for the schematic, rather than for the layout.
    fn in_schematic(&self) -> bool {
        self.schematic.on && !self.simulating() && !self.program.on
    }

    /// What a command does on the screen for programs. Returns false if it is
    /// about something else.
    fn run_in_program(&mut self, command: Command) -> bool {
        match command {
            Command::Open => self.program.open(),
            Command::Save | Command::SaveAs => {
                self.program.save(command == Command::SaveAs);
            }
            Command::ToggleProgram => self.program.close(),
            Command::ToggleAcademy | Command::About | Command::Quit => return false,
            // The text has its own.
            Command::Undo
            | Command::Redo
            | Command::Delete
            | Command::SelectAll
            | Command::Turn(_)
            | Command::Cancel
            | Command::Finish => {}
            // What else is chosen from a menu is about the design, so that has to
            // be on show.
            _ => {
                self.program.close();
                return false;
            }
        }
        true
    }

    /// What a command does to the schematic. Returns false if it is one that
    /// has nothing to do with what is on show.
    fn run_in_schematic(&mut self, command: Command) -> bool {
        use iclp_schematic::Tool as Symbols;
        match command {
            Command::EnterCell => {
                match self.schematic.chosen_symbol() {
                    Some(part) => self.enter_symbol(part),
                    None => self
                        .session
                        .say("Select the symbol of a cell to look inside it"),
                }
                return true;
            }
            Command::LeaveCell => {
                self.leave_symbol(1);
                return true;
            }
            _ => {}
        }
        let (view, session) = (&mut self.schematic, &mut self.session);
        match command {
            Command::Undo if view.is_wiring() => view.delete(session),
            Command::Delete => view.delete(session),
            Command::SelectAll => view.select_all(session),
            Command::Turn(turn) => view.turn(session, &self.tech, turn),
            Command::Finish => view.finish(session),
            Command::Cancel => view.cancel(),
            Command::Fit => view.fit(),
            Command::ZoomIn => view.zoom_by(1.5),
            Command::ZoomOut => view.zoom_by(1.0 / 1.5),
            Command::Tool(Tool::Select) => view.set_tool(Symbols::Select),
            Command::Tool(Tool::Wire) => view.set_tool(Symbols::Wire),
            // These are about the layout.
            Command::Tool(_)
            | Command::CheckNow
            | Command::ToggleTransistors
            | Command::ToggleBoxes
            | Command::ToggleProbe => {}
            _ => return false,
        }
        true
    }

    /// What to light up in the two drawings, and the levels of a simulation.
    fn cross_light(&self) -> (Option<Highlight>, Lit) {
        let (light, mut lit) = self.cross_picked();
        if self.debugging()
            && let Some(d) = self.program.debugger()
        {
            self.debug.light(&mut lit, d);
            return (light, lit);
        }
        if let (true, Some(sim)) = (self.both, self.probe.view()) {
            lit.levels = self.cross.levels(|net| sim.level(net));
        }
        (light, lit)
    }

    /// What is picked in the drawing in use, to light up in the other one.
    fn cross_picked(&self) -> (Option<Highlight>, Lit) {
        let nothing = (None, Lit::default());
        let (true, Some(circuit)) = (self.both, self.nets.circuit()) else {
            return nothing;
        };
        if let Some(wanted) = self.compare.in_schematic() {
            return (None, self.cross.wanted(wanted));
        }
        if self.schematic.on {
            let picked = self.schematic.picked(&self.session);
            let light = picked.and_then(|(what, title)| {
                let (cross, tech) = (&self.cross, &self.tech);
                cross.in_layout(what, title, circuit, tech)
            });
            return (light, Lit::default());
        }
        // The selected shape will do as well as a wire that is lit up.
        let selected = || {
            let chosen = self.session.selection();
            let Some(Item::Shape(id)) = chosen.iter().next().filter(|_| chosen.len() == 1) else {
                return None;
            };
            let lib = self.session.library();
            let (layer, shape) = lib.cell(self.session.cell())?.shape(id)?;
            let layer = self.tech.layer(lib.layer_name(layer)?)?;
            let r = shape.to_region()?.rects().next()?;
            let inside = iclp_geom::Point::new((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
            circuit.nets.at_on(layer, inside)
        };
        let net = self.nets.lit_wire().or_else(selected);
        let mut transistors: Vec<usize> = self.nets.picked().into_iter().collect();
        if let Some((_, placed)) = self.session.selected_instance()
            && net.is_none()
            && let Some(area) = self.session.library().bbox(placed.cell)
        {
            // Those in a placed cell stand for its symbol.
            let area = placed.transform.apply_rect(&area);
            let inside = |t: &iclp_extract::Transistor| {
                t.channel.bbox().is_some_and(|b| area.contains_rect(&b))
            };
            let all = circuit.transistors.iter().enumerate();
            transistors.extend(all.filter(|(_, t)| inside(t)).map(|(i, _)| i));
        }
        let lit = self.cross.in_schematic(net, &transistors);
        (None, lit)
    }

    /// Shows the schematic: all of it, or with the layout beside or below it.
    fn show_schematic(&mut self, ui: &mut egui::Ui, lit: &Lit) {
        let key = self.check_key();
        if !self.both {
            let session = &mut self.session;
            self.schematic.show(ui, session, &self.tech, key, lit);
            return;
        }
        let panel = match self.stacked {
            true => {
                let half = ui.available_height() / 2.0;
                egui::Panel::top("schematic above the layout").default_size(half)
            }
            false => {
                let half = ui.available_width() / 2.0;
                egui::Panel::left("schematic beside the layout").default_size(half)
            }
        };
        panel
            .frame(egui::Frame::NONE)
            .resizable(true)
            .show(ui, |ui| {
                self.take_focus(ui, true);
                let session = &mut self.session;
                self.schematic.show(ui, session, &self.tech, key, lit);
                if self.schematic.on {
                    mark_focus(ui);
                }
            });
    }

    /// Clicking one of the two drawings makes it the one that tools are for.
    fn take_focus(&mut self, ui: &egui::Ui, schematic: bool) {
        let pressed = ui.input(|i| i.pointer.any_pressed());
        if pressed && ui.rect_contains_pointer(ui.max_rect()) && self.schematic.on != schematic {
            self.session.cancel();
            self.schematic.on = schematic;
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
        // Lessons are marked by the checker, so they always need it.
        let wanted = self.checker.live || self.academy.player.is_some();
        if wanted && self.shape_count() <= LIVE_LIMIT {
            self.check_now(ctx);
        }
    }

    /// Starts simulating, or stops. If another tool is in use, the first press
    /// only takes the probe up again.
    fn toggle_probe(&mut self) {
        self.debug.on = false;
        if !self.probe.is_on() {
            self.nets.clear();
            self.probe.start();
        } else if self.session.tool() == Tool::Probe {
            self.probe.stop();
            self.session.set_tool(Tool::Select);
            return;
        }
        self.session.set_tool(Tool::Probe);
    }

    /// Keeps up with the wires, and lights up one that was clicked. A very big
    /// design is only looked at when asked, like the design check.
    fn follow_nets(&mut self) {
        let key = self.check_key();
        let clicked = self.session.take_net_request();
        let labelled = self
            .session
            .library()
            .cell(key.cell)
            .is_some_and(|c| c.labels().next().is_some());
        let watching = self.nets.is_on()
            || self.nets.transistors
            || self.probe.is_on()
            || self.shows_debugged_layout()
            || self.compare.on
            || self.both
            || self.slice.is_on();
        let shapes = self.shape_count();
        let keep_up = (labelled && shapes <= FOLLOW_LIMIT) || (watching && shapes <= WATCH_LIMIT);
        if clicked.is_some() || keep_up {
            self.nets.refresh(key, self.session.library(), &self.tech);
        } else {
            self.nets.forget_old(key);
        }
        if self.probe.is_on()
            && let Some(c) = self.nets.circuit()
        {
            self.probe.refresh(key, c, &self.tech);
        }
        if let Some(c) = self.nets.circuit() {
            let lib = self.session.library();
            self.compare.refresh(key, (lib, key.cell), c, &self.tech);
            if self.both || self.shows_debugged_layout() {
                self.cross.refresh(key, lib, c, &self.tech);
            }
        }
        self.follow_debugger();
        if let Some(p) = clicked {
            let hidden = |name: &str| self.hidden.contains(name);
            if self.session.tool() == Tool::Probe {
                if let Some(c) = self.nets.circuit() {
                    self.probe.click(p, c, &self.tech, &hidden);
                }
            } else {
                let tolerance = self.session.pick_tolerance();
                self.compare.unpick();
                self.slice.unpick();
                self.nets.click(p, tolerance, &self.tech, &hidden);
            }
        }
    }

    /// Whether the learner's processor is being taken through a program.
    fn debugging(&self) -> bool {
        self.debug.on && !self.simulating() && !self.program.on
    }

    fn shows_debugged_layout(&self) -> bool {
        self.debugging() && (self.both || !self.schematic.on)
    }

    /// Finds the wires of the debugger's processor in what is on show.
    fn follow_debugger(&mut self) {
        if !self.debugging() {
            return;
        }
        if self.program.debugger().is_none() {
            self.debug.on = false;
            return;
        }
        let key = self.check_key();
        let of = self.debug.of.map(|k| k.cell);
        let path = of.and_then(|c| self.inside.path_from(self.design, &self.session, c));
        let lib = self.session.library();
        self.debug.follow(lib, key, path, &self.tech);
        let has_layout = self.shows_debugged_layout();
        if let (true, Some(c), Some(d)) = (has_layout, self.nets.circuit(), self.program.debugger())
        {
            self.debug
                .light_layout(c, self.cross.wires(), d, &self.tech);
        }
    }

    /// Does what the learner asked of their own processor.
    fn use_cpu(&mut self, want: program::Want) {
        let stale = self.debug.is_stale(self.check_key());
        if want != program::Want::Look || stale {
            self.try_cpu();
        }
        if want == program::Want::Test || self.program.debugger().is_none() {
            return;
        }
        self.program.take_over();
        self.program.close();
        self.debug.open();
        self.probe.stop();
        self.academy.open = false;
        self.rules.on = false;
        self.schematic.on = true;
        self.show_cpu();
        self.another_cell();
    }

    /// Opens the cell of the processor that is being debugged.
    fn show_cpu(&mut self) {
        let cell = self.debug.of.map(|k| k.cell);
        if let Some(cell) = cell.filter(|c| *c != self.session.cell()) {
            self.session.set_cell(cell);
            self.schematic.on = true;
            self.canvas.fit_next_frame();
        }
    }

    /// The panel of the debugger.
    fn debugger_panel(&mut self, ui: &mut egui::Ui) {
        let place = program::Place {
            stale: self.debug.is_stale(self.check_key()),
            inside: self.debug.knows_cell(),
        };
        let fade = self.debug.fade;
        let action = self.program.debugger_panel(ui, place, &mut self.debug.fade);
        if fade != self.debug.fade {
            self.debug.again();
        }
        match action {
            None => {}
            Some(program::Action::Close) => self.debug.on = false,
            Some(program::Action::ShowProgram) => {
                self.program.take_over();
                self.program.on = true;
                self.debug.on = false;
            }
            Some(program::Action::ShowCpu) => self.show_cpu(),
            Some(program::Action::Refresh) => {
                self.show_cpu();
                self.use_cpu(program::Want::Debug);
                if self.program.debugger().is_none() {
                    // Why it can't run is said there.
                    self.debug.on = false;
                    self.program.on = true;
                }
            }
        }
    }

    /// Looks inside a symbol of the schematic.
    fn enter_symbol(&mut self, part: usize) {
        if self.academy.player.is_some() {
            self.session
                .say("In a lesson, only its own drawing is open");
            return;
        }
        match self.inside.enter(self.design, &mut self.session, part) {
            Ok(()) => self.another_cell(),
            Err(why) => self.session.say(&why),
        }
    }

    /// Goes back out of symbols.
    fn leave_symbol(&mut self, levels: usize) {
        if self.inside.leave(self.design, &mut self.session, levels) {
            self.another_cell();
        }
    }

    fn another_cell(&mut self) {
        self.arrange();
        self.canvas.fit_next_frame();
        self.schematic.fit();
    }

    /// Keeps the layout in view when the voltages are about to open under it.
    fn make_room_for_volts(&mut self) {
        let open = self.probe.shows_volts();
        if open && !self.volts_open {
            // The panel takes a good part of the canvas. If everything was in
            // view, keep it so.
            let (seen, all) = (self.canvas.visible(), self.session.extent());
            if all.is_some_and(|a| seen.contains_rect(&a)) {
                self.fit_view();
            }
        }
        self.volts_open = open;
    }

    /// Works out the voltages, if they are on show.
    fn follow_volts(&mut self, ctx: &egui::Context) {
        let key = self.check_key();
        if self.probe.shows_volts()
            && let Some(circuit) = self.nets.circuit()
        {
            self.volts
                .refresh(ctx, key, &self.probe, circuit, &self.tech);
        }
    }

    /// Cuts the layout where the slice tool was used, and keeps up with changes.
    fn follow_slice(&mut self) {
        if let Some(cut) = self.session.take_cut_request() {
            // A click cuts across the part of the layout that is on screen,
            // with some room at each end.
            let room = 5 * self.tech.unit();
            let seen = self.canvas.visible();
            let all = self.session.extent().and_then(|r| r.expanded(room));
            let part = all.and_then(|r| r.intersection(&seen));
            let part = part.filter(|r| !r.is_empty()).unwrap_or(seen);
            self.slice.set((cut.from, cut.to), cut.shift, part);
            self.canvas.uncover_next_frame(cut.to);
        }
        let key = self.check_key();
        self.slice.refresh(key, self.session.library(), &self.tech);
    }

    fn slice_panel(&mut self, ui: &mut egui::Ui) {
        // Copied, as the panel may change it.
        let own = self.slice.highlight().cloned();
        let debugging = self.debugging();
        let look = Look {
            tech: &self.tech,
            lib: self.session.library(),
            circuit: self.nets.circuit(),
            light: self
                .compare
                .highlight()
                .or(self.nets.highlight())
                .or(own.as_ref()),
            probe: match debugging {
                true => self.debug.view(),
                false => self.probe.view(),
            },
            hidden: &self.hidden,
        };
        match self.slice.panel(ui, &look) {
            Clicked::Nothing => {}
            Clicked::Wire(layer, p) => {
                self.compare.unpick();
                self.nets.light_up(layer, p, &self.tech);
            }
            Clicked::Dark => {
                self.compare.unpick();
                self.nets.clear();
            }
            Clicked::Close => {
                self.slice.close();
                if self.session.tool() == Tool::Slice {
                    self.session.set_tool(Tool::Select);
                }
            }
        }
    }

    // ----------------------------------------------------------- academy

    fn start_lesson(&mut self, index: usize, step: usize) {
        let Some(lesson) = self.academy.lessons.get(index).cloned() else {
            return;
        };
        self.program.close();
        self.new_design(&lesson.technology);
        self.name = format!("{} {}", lesson.id, lesson.title);
        self.put_on_canvas(&lesson.layout_at(step));
        self.academy.enter_lesson(index, Player::new(lesson, step));
        self.begin_program(false);
        self.compare.on = false;
        self.tidy_tools();
        self.fit_step();
    }

    /// Chooses how to share the window between the two drawings. A long row of
    /// cells needs all of its width.
    fn arrange(&mut self) {
        let player = self.academy.player.as_ref();
        let lesson = player.and_then(|p| p.lesson().extent(p.step()));
        let drawn = self.session.extent().or(lesson);
        self.stacked = drawn.is_some_and(|r| r.width() > 4 * r.height());
    }

    /// Zooms to show the whole design and, in a lesson, everything there is
    /// to draw.
    fn fit_view(&mut self) {
        self.fit(false);
    }

    /// Zooms to where the work of a lesson step is.
    fn fit_step(&mut self) {
        self.fit(true);
    }

    /// In a big design, a small thing to draw would be hard to find. This is the
    /// area around it, if it's small next to `all`.
    fn small_ghost(&self, all: &iclp_geom::Rect) -> Option<iclp_geom::Rect> {
        let shapes = self.academy.player.as_ref()?.ghost().iter().map(|g| g.1);
        let g = shapes.reduce(|a, b| a.union_bbox(&b))?;
        let room = g.width().max(g.height());
        let small = 10 * room < all.width().max(all.height());
        small.then(|| iclp_geom::Rect::new(g.x0 - room, g.y0 - room, g.x1 + room, g.y1 + room))
    }

    fn fit(&mut self, closer: bool) {
        self.close_up = false;
        let lesson = self
            .academy
            .player
            .as_ref()
            .and_then(|p| p.lesson().extent(p.step()));
        let Some(area) = lesson else {
            self.canvas.fit_next_frame();
            return;
        };
        let drawn = self.session.extent().filter(|r| !r.is_empty());
        let mut a = drawn.map_or(area, |d| area.union_bbox(&d));
        if closer && let Some(ghost) = self.small_ghost(&a) {
            a = ghost;
            self.close_up = true;
        }
        // Some room around the edge, to draw in and to miss in.
        let room = 3 * self.tech.unit();
        self.canvas.fit_area_next_frame(iclp_geom::Rect::new(
            a.x0 - room,
            a.y0 - room,
            a.x1 + room,
            a.y1 + room,
        ));
    }

    /// Starts a lesson step with a fresh canvas and undo history, so undoing
    /// never leads back into another step.
    fn put_on_canvas(&mut self, layout: &Layout) {
        let layer = self
            .session
            .library()
            .layer_name(self.session.active_layer())
            .unwrap_or("metal1")
            .to_string();
        let (tool, grid) = (self.session.tool(), *self.session.grid());
        let mut draft = EditSession::open(new_library(&self.tech), &layer);
        let (library, cell) = layout.to_library(&self.tech);
        draft.replace_with("Lesson", &library, cell);
        let mut session = EditSession::open(draft.library().clone(), &layer);
        session.set_tool(tool);
        *session.grid_mut() = grid;
        self.saved_revision = session.revision();
        self.session = session;
        self.path = None;
        self.design += 1;
        self.checker.reset();
        self.canvas.redraw();
        let on = self.schematic.on;
        self.schematic.open(&self.session);
        self.schematic.on = on;
    }

    /// Marks the learner's work once the latest change has been checked.
    fn mark_lesson(&mut self, ctx: &egui::Context) {
        let shapes = self.shape_count();
        // What is inside a placed cell isn't the learner's whole drawing.
        if self.session.open_cells().len() > 1 {
            return;
        }
        self.mark_tools();
        let key = self.check_key();
        let (Some(player), Some(report)) = (&mut self.academy.player, self.checker.report()) else {
            return;
        };
        if !self.checker.is_current(key) || self.academy.marked == Some(key) {
            return;
        }
        let lib = self.session.library();
        let update = if shapes <= FOLLOW_LIMIT || !player.is_marked() {
            player.update(&Design::new(lib, key.cell, &self.tech, report))
        } else if let Some((of, marks)) = &self.academy.marking {
            // Something changed in the meantime if it is for another state.
            let (current, marks) = (*of == key, marks.try_recv());
            if matches!(marks, Err(TryRecvError::Empty)) {
                return;
            }
            self.academy.marking = None;
            match marks {
                Ok(marks) if current => player.take(marks),
                // Only a bug can stop it without an answer. Don't try forever.
                Err(_) if current => Update::None,
                _ => {
                    ctx.request_repaint();
                    return;
                }
            }
        } else {
            let (done, marks) = channel();
            let (copy, lib, tech, report) = (
                player.clone(),
                lib.clone(),
                self.tech.clone(),
                report.clone(),
            );
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let marks = copy.mark(&Design::new(&lib, key.cell, &tech, &report));
                // Nobody waits for it any more if the lesson was left.
                if done.send(marks).is_ok() {
                    ctx.request_repaint();
                }
            });
            self.academy.marking = Some((key, marks));
            return;
        };
        self.academy.marked = Some(key);
        self.academy.note_rule_met(&self.tech);
        if let Update::MistakeMade(Some(i)) = update {
            // Point at it straight away: this is what the step is about.
            self.checker.select(i);
        }
    }

    /// Marks what the learner does with the probe and the slice tool.
    fn mark_tools(&mut self) {
        let key = self.check_key();
        let Some(player) = &mut self.academy.player else {
            return;
        };
        if player.done() {
            return;
        }
        if self.probe.is_on()
            && let Some(circuit) = self.nets.circuit()
        {
            let inputs = self.probe.inputs(circuit);
            player.probed(&inputs, self.probe.explained(circuit));
        }
        if self.probe.shows_volts()
            && let Some(shown) = self.volts.result()
        {
            player.simulated(&shown);
        }
        if self.slice.is_on() {
            player.sliced(&self.slice.layers(&self.tech));
        }
        if let Some((name, differences)) = self.compare.found(key) {
            player.compared(name, differences);
        }
    }

    /// Puts tools away that would be in the way of the step that begins.
    fn tidy_tools(&mut self) {
        let Some(player) = &self.academy.player else {
            return;
        };
        let step = &player.lesson().steps[player.step()];
        // When both are on show, the tools are for the layout at first.
        let view = (step.view == View::Schematic, step.view == View::Both);
        let before = (self.schematic.on, self.both, self.stacked);
        (self.schematic.on, self.both) = view;
        self.arrange();
        if (self.schematic.on, self.both, self.stacked) != before {
            self.fit_step();
            self.schematic.fit();
        }
        let Some(player) = &self.academy.player else {
            return;
        };
        let step = &player.lesson().steps[player.step()];
        let kind = &step.kind;
        if let Some(circuit) = step.compared_with() {
            self.compare.on = true;
            self.compare.set_known(circuit);
        } else if matches!(
            kind,
            StepKind::Draw { .. }
                | StepKind::Mistake { .. }
                | StepKind::Probe { .. }
                | StepKind::Spice { .. }
        ) {
            self.compare.on = false;
        }
        self.compare.unpick();
        if matches!(kind, StepKind::Draw { generator, .. } if *generator) {
            self.placing = Placing::Parts;
        } else if player.lesson().has_cells(player.step()) {
            self.placing = Placing::Cells;
        } else if self.placing == Placing::Own {
            self.placing = Placing::Parts;
        }
        if matches!(kind, StepKind::Draw { .. } | StepKind::Mistake { .. }) {
            self.probe.stop();
            self.slice.close();
            if matches!(self.session.tool(), Tool::Probe | Tool::Slice) {
                self.session.set_tool(Tool::Select);
            }
        }
    }

    /// Whether the generator can be used now.
    fn can_generate(&self) -> bool {
        !self.academy.open || self.academy.can_generate()
    }

    /// Does the step for the learner, or as much of it as one click should.
    fn show_me(&mut self) {
        if self.academy.solve_rule(&self.tech) {
            return;
        }
        let Some(player) = &mut self.academy.player else {
            return;
        };
        if player.solve_sim() {
            return;
        }
        if let Some(target) = player.target() {
            let word = target.encode();
            player.set_bits(word);
            return;
        }
        if let Some(text) = player.model_program() {
            self.practice.demonstrate(text);
            self.mark_program();
            return;
        }
        while self.session.leave() {}
        if let StepKind::Compare { circuit, .. } = &player.lesson().steps[player.step()].kind {
            self.compare.on = true;
            self.compare.set_known(circuit);
        } else if let StepKind::Spice { setup, .. } = &player.lesson().steps[player.step()].kind {
            // As it was, in case the learner has changed something.
            let layout = player.lesson().layout_at(player.step());
            self.volts.reset();
            self.volts.set_up(setup);
            self.put_on_canvas(&layout);
            self.probe.start();
            self.probe.show_volts();
            self.session.set_tool(Tool::Probe);
        } else if let Some(layout) = player.solution() {
            let (library, cell) = layout.to_library(&self.tech);
            self.session.replace_with("Show me", &library, cell);
        } else if let Some(line) = player.line() {
            let extent = self
                .session
                .extent()
                .unwrap_or(iclp_geom::Rect::new(0, 0, 1, 1));
            self.slice.set(line, false, extent);
            self.session.set_tool(Tool::Slice);
            self.canvas.uncover_next_frame(line.0);
        } else if player.next_row().is_some() && !self.show_row() {
            // Something the step needs is gone, so start from what it should be.
            let Some(player) = &self.academy.player else {
                return;
            };
            let layout = player.lesson().layout_at(player.step());
            let (library, cell) = layout.to_library(&self.tech);
            self.session.replace_with("Show me", &library, cell);
            self.show_row();
        }
    }

    /// Sets the probe to the next levels that a step asks for.
    fn show_row(&mut self) -> bool {
        if !self.probe.is_on() {
            self.nets.clear();
            self.probe.start();
        }
        self.session.set_tool(Tool::Probe);
        let key = self.check_key();
        self.nets.refresh(key, self.session.library(), &self.tech);
        let player = self.academy.player.as_ref();
        let (Some(circuit), Some((levels, wire))) =
            (self.nets.circuit(), player.and_then(|p| p.next_row()))
        else {
            return false;
        };
        self.probe.refresh(key, circuit, &self.tech);
        self.probe.try_levels(levels, wire, circuit, &self.tech)
    }

    /// Whether a simulation is on show in place of the canvas.
    fn simulating(&self) -> bool {
        self.academy.open
            && self
                .academy
                .player
                .as_ref()
                .is_some_and(|p| p.sim().is_some() || p.screen().is_some())
    }

    /// The screen for programs, if one is in use: the learner's own or a lesson's.
    fn programs(&mut self) -> Option<&mut Programs> {
        let player = self.academy.player.as_ref().filter(|_| self.academy.open);
        let screen = player.and_then(|p| p.screen());
        match screen {
            _ if self.program.on => Some(&mut self.program),
            Some(Screen::Program(_)) => Some(&mut self.practice),
            _ => None,
        }
    }

    /// Shows the program that a step begins with. If it has none of its own and the
    /// learner has just gone on, theirs stays.
    fn begin_program(&mut self, went_on: bool) {
        let Some(player) = &self.academy.player else {
            return;
        };
        let own = player.lesson().steps[player.step()].screen.is_some();
        if let Some(Screen::Program(text)) = player.screen().filter(|_| own || !went_on) {
            self.practice.begin(text);
        }
    }

    /// Runs the program on the processor that is open.
    fn try_cpu(&mut self) {
        let lib = self.session.library();
        let cell = self.session.cell();
        let name = lib.cell(cell).map_or("?", |c| c.name()).to_owned();
        let circuit = match lib.cell(cell).is_some_and(|c| c.schematic().is_some()) {
            true => iclp_schematic::circuit(lib, cell, &self.tech)
                .map(|d| Circuit::from_netlist(&d.netlist, &self.tech)),
            false => Err(format!(
                "The open cell, {name}, has no schematic. Open the cell of your CPU: the one \
                 whose schematic has the two memories in it."
            )),
        };
        self.debug.of = Some(self.check_key());
        self.program.try_on(&name, circuit);
    }

    /// Marks a program that has just come to its end.
    fn mark_program(&mut self) {
        if let Some((program, cpu)) = self.practice.just_ended()
            && let Some(player) = &mut self.academy.player
        {
            player.ran(program, cpu);
        }
    }

    fn academy_panel(&mut self, ui: &mut egui::Ui) {
        let broken = self
            .checker
            .report()
            .is_some_and(|r| !r.violations.is_empty());
        let simulating = self.simulating() || self.program.on;
        let generating = self.session.tool() == Tool::Place
            || (self.can_generate() && self.session.selected_part().is_some());
        let netlist = self
            .academy
            .player
            .as_ref()
            .is_some_and(|p| p.lesson().steps[p.step()].netlist);
        let tools = !simulating
            && (self.probe.is_on()
                || self.nets.transistors
                || self.compare.on
                || netlist
                || generating);
        if tools || (!simulating && self.nets.has_problems()) {
            // What is said about a circuit takes more room.
            let only_netlist = netlist
                && !(self.probe.is_on() || self.nets.transistors || self.compare.on || generating);
            let (id, size): (_, f32) = match tools {
                true if only_netlist => ("lesson netlist", 125.0),
                true if self.probe.shows_speed() => ("lesson speed", 550.0),
                true => ("lesson tools", 300.0),
                false => ("lesson wires", 130.0),
            };
            // Whatever there is to say, the lesson has to stay in view.
            let most = (ui.available_height() * 0.6).max(size.min(300.0));
            egui::Panel::bottom(id)
                .resizable(true)
                .default_size(size)
                .max_size(most)
                .show(ui, |ui| {
                    ui.add_space(6.0);
                    let too_big = self.shape_count() > WATCH_LIMIT;
                    if generating {
                        self.generate_panel(ui);
                    }
                    let alone = !(netlist || self.compare.on || self.nets.has_problems());
                    self.probe_panel(ui, too_big, alone);
                    if netlist {
                        self.netlist_panel(ui);
                    }
                    self.compare_panel(ui, too_big);
                    egui::ScrollArea::vertical()
                        .id_salt("lesson wire names")
                        .auto_shrink(false)
                        .show(ui, |ui| self.wires_panel(ui, too_big));
                });
        }
        if self.academy.player.is_some() && broken {
            let actions = egui::Panel::bottom("lesson problems")
                .resizable(true)
                .default_size(190.0)
                .show(ui, |ui| {
                    ui.add_space(6.0);
                    problems::show_in_lesson(ui, &self.checker, &self.tech)
                })
                .inner;
            self.problem_actions(ui.ctx(), &actions);
        }
        self.academy.kept = self.is_kept();
        if let Some(action) = academy::show(ui, &mut self.academy, &self.tech, &self.session) {
            self.academy_action(action);
        }
    }

    /// Whether the lesson's cell is in My Library, if the step is done and is
    /// about keeping it.
    fn is_kept(&mut self) -> Option<bool> {
        let player = self.academy.player.as_ref().filter(|p| p.done())?;
        let name = player.lesson().steps[player.step()].keep.clone()?;
        if !self.shelf.is_ready() || self.session.open_cells().len() > 1 {
            return None;
        }
        let key = self.check_key();
        Some(self.shelf.holds(&name, &self.session, key))
    }

    fn academy_action(&mut self, action: Action) {
        match action {
            Action::Start(lesson, step) => self.request(Pending::Lesson(lesson, step)),
            Action::ShowList => {
                // Practice drawings go; a design the learner saved stays open.
                if self.path.is_none() {
                    self.new_design(TEACHING);
                }
                self.academy.leave_lesson();
            }
            Action::Close => self.academy.open = false,
            Action::Next => {
                let layout = self.academy.next_step();
                self.begin_program(true);
                let changed = layout.is_some();
                if let Some(layout) = layout {
                    self.put_on_canvas(&layout);
                }
                if changed || self.close_up {
                    self.fit_step();
                }
                self.tidy_tools();
            }
            Action::Back => {
                let layout = self.academy.previous_step();
                self.begin_program(false);
                let changed = layout.is_some();
                if let Some(layout) = layout {
                    self.put_on_canvas(&layout);
                }
                if changed || self.close_up {
                    self.fit_step();
                }
                self.tidy_tools();
            }
            Action::Answer(i) => {
                if let Some(p) = &mut self.academy.player {
                    p.choose(i);
                }
            }
            Action::ShowMe => self.show_me(),
            Action::Keep(name) => self.keeping = self.shelf.keep_or_ask(&name, &self.session),
        }
        if let Err(e) = self.academy.save_progress() {
            self.error("Could not save your Academy progress".into(), e);
        }
    }

    fn problems_panel(&mut self, ui: &mut egui::Ui) {
        let shapes = self.shape_count();
        let now = self.check_key();
        let too_big = shapes > WATCH_LIMIT;
        self.generate_panel(ui);
        self.probe_panel(ui, too_big, false);
        self.compare_panel(ui, too_big);
        self.wires_panel(ui, too_big);
        let actions = problems::show(
            ui,
            &mut self.checker,
            &self.tech,
            now,
            shapes > LIVE_LIMIT,
            shapes == 0,
        );
        self.problem_actions(ui.ctx(), &actions);
    }

    /// The rule editor, with how many problems the design has at the bottom.
    fn rules_panel(&mut self, ui: &mut egui::Ui) -> Option<rules::Action> {
        let empty = self.shape_count() == 0;
        if !empty && self.checker.report().is_some() {
            let actions = egui::Panel::bottom("problems below the rules")
                .resizable(true)
                .default_size(170.0)
                .show(ui, |ui| {
                    problems::show_in_lesson(ui, &self.checker, &self.tech)
                });
            self.problem_actions(ui.ctx(), &actions.inner);
        }
        let file = self.tech_file.as_deref();
        let beside = self.path.as_deref().and_then(std::path::Path::parent);
        self.rules
            .panel(ui, &self.session, &self.tech, &self.techs, file, beside)
    }

    fn compare_panel(&mut self, ui: &mut egui::Ui, too_big: bool) {
        let circuit = self.nets.circuit();
        let compared = self.compare.panel(ui, circuit, &self.tech, too_big);
        if compared.open {
            self.open_netlist();
        }
        if let Some(area) = compared.reveal {
            self.nets.clear();
            // What differs is shown in both.
            if self.schematic.on && !self.both {
                self.run(Command::ToggleBoth, ui.ctx());
            }
            self.canvas.reveal(area, self.tech.unit());
        }
    }

    /// The circuit on the canvas as a SPICE netlist, without the comments.
    fn netlist_panel(&mut self, ui: &mut egui::Ui) {
        let Some(circuit) = self.nets.circuit() else {
            return;
        };
        let (lib, cell) = (self.session.library(), self.session.cell());
        let text = iclp_extract::spice(circuit, lib, cell, &self.tech);
        let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('*')).collect();
        ui.strong("Netlist");
        egui::ScrollArea::horizontal()
            .id_salt("lesson netlist")
            .show(ui, |ui| {
                let text = egui::RichText::new(lines.join("\n")).monospace().size(12.0);
                ui.add(egui::Label::new(text).extend());
            });
        ui.separator();
    }

    /// The window with the truth table, which a step of a lesson can bring along.
    fn truth_window(&mut self, ctx: &egui::Context) {
        let player = self.academy.player.as_ref().filter(|_| self.academy.open);
        let given = player.and_then(|p| {
            let step = p.lesson().steps.get(p.step())?;
            Some(((p.lesson().id.as_str(), p.step()), step.table.as_ref()?))
        });
        self.truth.follow(given);
        let table = given.map(|g| g.1);
        let (truth, session) = (&mut self.truth, &mut self.session);
        let made = truth.window(ctx, session, &self.tech, table);
        if made {
            self.schematic.on = true;
            self.schematic.fit();
        }
    }

    fn generate_panel(&mut self, ui: &mut egui::Ui) {
        if self.session.tool() == Tool::Place {
            let before = self.placing;
            let learning = self.academy.player.is_some();
            ui.horizontal(|ui| {
                let placing = &mut self.placing;
                ui.selectable_value(placing, Placing::Parts, "Generated parts");
                ui.selectable_value(placing, Placing::Cells, "Cells")
                    .on_hover_text("Cells from My Library and from this design");
                if !learning {
                    ui.selectable_value(placing, Placing::Own, "My Generators")
                        .on_hover_text("Cells that a script of yours draws from a few numbers");
                }
            });
            ui.add_space(4.0);
            if self.placing == Placing::Own {
                let technology = self.technology_spec();
                let finder = &mut self.console.finder;
                self.own
                    .place_panel(ui, &mut self.session, self.design, &technology, finder);
                ui.separator();
                return;
            }
            if self.placing == Placing::Cells {
                if before != Placing::Cells {
                    self.shelf.read();
                }
                let key = self.check_key();
                match self.shelf.panel(ui, &mut self.session, key) {
                    Some(shelf::Action::Keep) => self.ask_to_keep(),
                    Some(shelf::Action::Open(path)) => self.request(Pending::Open(Some(path))),
                    None => {}
                }
                ui.separator();
                return;
            }
        }
        if Own::is_selected(&self.session) {
            let technology = self.technology_spec();
            let finder = &mut self.console.finder;
            self.own
                .change_panel(ui, &mut self.session, self.design, &technology, finder);
            ui.separator();
            return;
        }
        self.generate
            .panel(ui, &mut self.session, &self.tech, self.design);
    }

    /// Asks what to call the open cell in My Library.
    fn ask_to_keep(&mut self) {
        let cell = self.session.library().cell(self.session.cell());
        let name = cell.map_or("", |c| c.name());
        // Every new design starts with a cell called `top`.
        let name = if name == "top" {
            self.name.as_str()
        } else {
            name
        };
        let name = match name {
            "untitled" => "my_cell",
            name => name,
        };
        self.keeping = Some(shelf::Window::new(name));
    }

    fn keep_window(&mut self, ctx: &egui::Context) {
        let Some(window) = &mut self.keeping else {
            return;
        };
        let key = CheckKey {
            design: self.design,
            revision: self.session.revision(),
            cell: self.session.cell(),
        };
        let report = self.checker.report();
        let broken = report.filter(|_| self.checker.is_current(key));
        let broken = broken.map(|r| r.violations.len());
        if !window.show(ctx, &mut self.shelf, &mut self.session, broken) {
            self.keeping = None;
        }
    }

    /// What the simulator says. `alone` is whether there is nothing below it.
    fn probe_panel(&mut self, ui: &mut egui::Ui, too_big: bool, alone: bool) {
        self.probe
            .panel(ui, self.nets.circuit(), &self.tech, too_big, alone);
        if let Some(svg) = self.probe.take_picture() {
            self.save_diagram(&svg);
        }
    }

    /// The transistors, if they are wanted, and what is odd about the names.
    fn wires_panel(&mut self, ui: &mut egui::Ui, too_big: bool) {
        let transistor = self.nets.transistor_panel(ui, &self.tech, too_big);
        if let Some(area) = self.nets.panel(ui, &self.tech).or(transistor) {
            self.canvas.reveal(area, self.tech.unit());
        }
    }

    fn problem_actions(&mut self, ctx: &egui::Context, actions: &problems::Actions) {
        if actions.check {
            self.check_now(ctx);
        }
        if let Some(area) = actions.select.and_then(|i| self.checker.select(i)) {
            self.canvas.reveal(area, self.tech.unit());
        }
        if actions.show_what_happens
            && let Some(v) = self.checker.selected_violation()
        {
            let key = self.check_key();
            let lib = self.session.library();
            let now = ctx.input(|i| i.time);
            self.what_happens = iclp_drc::what_happens(v, lib, key.cell, &self.tech)
                .map(|w| what_happens::Window::new(w, key, now));
        }
    }

    /// Shows the "what happens" window until it is closed or the design
    /// changes, after which the picture would be out of date.
    fn what_happens_window(&mut self, ctx: &egui::Context) {
        let key = self.check_key();
        if let Some(window) = &mut self.what_happens
            && !(window.key == key && window.show(ctx, &self.tech))
        {
            self.what_happens = None;
        }
    }

    /// Asks for the name of a wire clicked with the label tool.
    fn label_window(&mut self, ctx: &egui::Context) {
        if let Some(request) = self.session.take_label_request() {
            let window = labels::Window::new(request, &self.session, &self.tech, self.design);
            self.label = Some(window);
        }
        let Some(window) = &mut self.label else {
            return;
        };
        if self.session.tool() != Tool::Label || !window.is_current(&self.session, self.design) {
            self.label = None;
            return;
        }
        let Some(choice) = window.show(ctx) else {
            return;
        };
        let problem = match (choice, window.existing()) {
            (Choice::Apply, _) => window.apply(&mut self.session).err(),
            (Choice::Remove, Some(id)) => {
                self.session.remove_label(id);
                None
            }
            _ => None,
        };
        self.label = None;
        if let Some(e) = problem {
            self.error("Could not add the label".into(), e.to_string());
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) -> Vec<Command> {
        let mut out = Vec::new();
        if self.confirm.is_some() {
            return out;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let tracing = self.session.is_tracing() || self.schematic.is_wiring();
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
                // A text field has its own undo and select all.
                let for_text =
                    matches!(command, Command::Undo | Command::Redo | Command::SelectAll);
                if typing && for_text {
                    continue;
                }
                if i.consume_shortcut(&shortcut) {
                    out.push(command);
                }
            }
        });
        if self.programs().is_some() {
            // The other keys are for the design, which isn't there to be seen.
            if !typing && ctx.input_mut(|i| i.consume_key(Mods::SHIFT, Key::P)) {
                out.push(Command::ToggleProgram);
            }
            return out;
        }
        // Single keys only when no text field is being typed in.
        if !typing {
            ctx.input_mut(|i| {
                // Left alone at other times, as it presses the button in focus.
                if tracing && i.consume_key(Mods::NONE, Key::Enter) {
                    out.push(Command::Finish);
                }
                // Before the keys without Shift, which it would match as well.
                if i.consume_key(Mods::SHIFT, Key::D) {
                    out.push(Command::ToggleBoth);
                }
                if i.consume_key(Mods::SHIFT, Key::P) {
                    out.push(Command::ToggleProgram);
                }
                if i.consume_key(Mods::SHIFT, Key::E) {
                    out.push(Command::LeaveCell);
                }
                for (key, command) in [
                    (Key::S, Command::Tool(Tool::Select)),
                    (Key::B, Command::Tool(Tool::Box)),
                    (Key::M, Command::Tool(Tool::Move)),
                    (Key::L, Command::Tool(Tool::Label)),
                    (Key::N, Command::Tool(Tool::Net)),
                    (Key::G, Command::Tool(Tool::Place)),
                    (Key::X, Command::Tool(Tool::Slice)),
                    (Key::Y, Command::Tool(Tool::Polygon)),
                    (Key::W, Command::Tool(Tool::Wire)),
                    (Key::R, Command::Turn(Turn::Left)),
                    (Key::H, Command::Turn(Turn::MirrorX)),
                    (Key::V, Command::Turn(Turn::MirrorY)),
                    (Key::E, Command::EnterCell),
                    (Key::Delete, Command::Delete),
                    (Key::Backspace, Command::Delete),
                    (Key::Escape, Command::Cancel),
                    (Key::T, Command::ToggleTransistors),
                    (Key::K, Command::ToggleBoxes),
                    (Key::P, Command::ToggleProbe),
                    (Key::C, Command::ToggleCompare),
                    (Key::D, Command::ToggleSchematic),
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
                ui.menu_button("New for", |ui| {
                    for &name in iclp_tech::BUNDLED {
                        let what = match name {
                            TEACHING => "iclp-edu, for learning",
                            "sky130" => "sky130, for real chips",
                            "gf180mcu" => "gf180mcu, for real chips up to 6 V",
                            other => other,
                        };
                        if ui.button(what).clicked() {
                            commands.push(Command::NewIn(name));
                            ui.close();
                        }
                    }
                    let own = self.techs.own();
                    if !own.is_empty() {
                        ui.separator();
                    }
                    for name in own {
                        if ui.button(&name).clicked() {
                            self.request(Pending::New(name));
                            ui.close();
                        }
                    }
                });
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
                if item(ui, "Keep in My Library…", None, self.shelf.is_ready()) {
                    commands.push(Command::KeepCell);
                }
                if item(ui, "Export GDSII…", None, true) {
                    commands.push(Command::ExportGds);
                }
                if item(ui, "Export OASIS…", None, true) {
                    commands.push(Command::ExportOasis);
                }
                if item(ui, "Export CIF…", None, true) {
                    commands.push(Command::ExportCif);
                }
                if item(ui, "Export Picture…", None, !self.in_schematic()) {
                    commands.push(Command::ExportPicture);
                }
                if item(ui, "Export SPICE Netlist…", None, true) {
                    commands.push(Command::ExportNetlist);
                }
                if item(ui, "Export Verilog…", None, true) {
                    commands.push(Command::ExportVerilog);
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
                let any = match self.in_schematic() {
                    true => self.schematic.has_selection(),
                    false => !self.session.selection().is_empty(),
                };
                let del = ui
                    .add_enabled(any, egui::Button::new("Delete").shortcut_text("Del"))
                    .clicked();
                if del {
                    commands.push(Command::Delete);
                }
                if item(ui, "Select All", Some(&SELECT_ALL), true) {
                    commands.push(Command::SelectAll);
                }
                ui.separator();
                let placing = match self.in_schematic() {
                    true => matches!(self.schematic.tool(), iclp_schematic::Tool::Place(_)),
                    false => self.session.tool() == Tool::Place,
                };
                for (text, key, turn) in [
                    ("Rotate", "R", Turn::Left),
                    ("Mirror Left to Right", "H", Turn::MirrorX),
                    ("Mirror Top to Bottom", "V", Turn::MirrorY),
                ] {
                    let button = egui::Button::new(text).shortcut_text(key);
                    if ui.add_enabled(any || placing, button).clicked() {
                        commands.push(Command::Turn(turn));
                    }
                }
                ui.separator();
                let layout = !self.in_schematic();
                let cell = match layout {
                    true => self.session.selected_cell().is_some(),
                    false => self.schematic.chosen_symbol().is_some(),
                };
                let enter = egui::Button::new("Edit Placed Cell").shortcut_text("E");
                if ui.add_enabled(cell, enter).clicked() {
                    commands.push(Command::EnterCell);
                }
                let inside = self.session.open_cells().len() > 1
                    || self.inside.is_deep(self.design, &self.session);
                let leave = egui::Button::new("Leave Placed Cell").shortcut_text("Shift+E");
                if ui.add_enabled(inside, leave).clicked() {
                    commands.push(Command::LeaveCell);
                }
                ui.separator();
                let text = "Gates from a Truth Table…";
                let button = ui.button(text);
                let tip = "Draws a schematic that does what a table says";
                if button.on_hover_text(tip).clicked() {
                    commands.push(Command::TruthTable);
                }
            });
            ui.menu_button("View", |ui| {
                let mut on = self.schematic.on;
                if ui
                    .checkbox(&mut on, "Schematic (D)")
                    .on_hover_text("The circuit as symbols and wires, in place of the layout")
                    .clicked()
                {
                    commands.push(Command::ToggleSchematic);
                }
                let mut on = self.both;
                if ui
                    .checkbox(&mut on, "Layout and Schematic (Shift+D)")
                    .on_hover_text("Side by side. What you pick in one lights up in the other")
                    .clicked()
                {
                    commands.push(Command::ToggleBoth);
                }
                let mut on = self.program.on;
                if ui
                    .checkbox(&mut on, "RISC-V Program (Shift+P)")
                    .on_hover_text("Write a program for a processor, and watch it run")
                    .clicked()
                {
                    commands.push(Command::ToggleProgram);
                }
                ui.separator();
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
                if self.in_schematic() {
                    return;
                }
                ui.separator();
                let mut on = self.boxes.all;
                if ui
                    .checkbox(&mut on, "Placed Cells as Black Boxes (K)")
                    .on_hover_text("Shows only the names and pins of placed cells")
                    .clicked()
                {
                    commands.push(Command::ToggleBoxes);
                }
                let mut on = self.nets.transistors;
                if ui.checkbox(&mut on, "Show Transistors").clicked() {
                    commands.push(Command::ToggleTransistors);
                }
                let mut on = self.probe.is_on();
                if ui.checkbox(&mut on, "Simulate").clicked() {
                    commands.push(Command::ToggleProbe);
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
                let mut on = self.compare.on;
                if ui.checkbox(&mut on, "Compare With a Netlist (C)").clicked() {
                    commands.push(Command::ToggleCompare);
                }
                ui.separator();
                let mut on = self.rules.on;
                let learning = self.academy.player.is_some();
                let button = ui
                    .add_enabled(!learning, egui::Checkbox::new(&mut on, "My Rules"))
                    .on_hover_text("Write design rules of your own")
                    .on_disabled_hover_text("Leave the lesson first");
                if button.clicked() {
                    commands.push(Command::ToggleRules);
                }
            });
            self.script_menu(ui, commands);
            ui.menu_button("Learn", |ui| {
                let mut open = self.academy.open;
                if ui.checkbox(&mut open, "Academy").clicked() {
                    commands.push(Command::ToggleAcademy);
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About ICLP").clicked() {
                    commands.push(Command::About);
                }
            });
            if self.recorder.is_on() {
                ui.separator();
                if ui.selectable_label(true, "Stop Recording").clicked() {
                    commands.push(Command::Record);
                }
            }
        });
    }

    fn script_menu(&self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        ui.menu_button("Script", |ui| {
            if self.academy.player.is_some() {
                ui.disable();
            }
            let mut on = self.console.on;
            if ui
                .checkbox(&mut on, "Console")
                .on_hover_text("Work on the design by typing Python")
                .clicked()
            {
                commands.push(Command::ToggleConsole);
            }
            ui.separator();
            let idle = !self.console.is_running();
            let button = egui::Button::new("Run Script…");
            if ui
                .add_enabled(idle, button)
                .on_hover_text("Run a Python file on this design. Undo takes it all back")
                .clicked()
            {
                commands.push(Command::RunScript);
            }
            let last = self.console.script.as_deref().and_then(|p| p.file_name());
            let again = last.map_or("Run Again".into(), |n| {
                format!("Run {} Again", n.to_string_lossy())
            });
            if ui
                .add_enabled(idle && last.is_some(), egui::Button::new(again))
                .clicked()
            {
                commands.push(Command::RunAgain);
            }
            ui.separator();
            let label = match self.recorder.is_on() {
                true => "Stop Recording",
                false => "Record a Script",
            };
            if ui
                .button(label)
                .on_hover_text("Writes what you draw as Python, so that you can do it again")
                .clicked()
            {
                commands.push(Command::Record);
            }
        });
    }

    /// Chooses between the two drawings of a cell.
    fn view_buttons(&self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        for (schematic, label, tip) in [
            (false, "Layout", "D: the shapes that the chip is made of"),
            (true, "Schematic", "D: the circuit as symbols and wires"),
        ] {
            let same = self.schematic.on == schematic;
            let on = same && !self.both;
            let button = ui.selectable_label(on, label).on_hover_text(tip);
            if button.clicked() {
                if !same {
                    commands.push(Command::ToggleSchematic);
                }
                if self.both {
                    commands.push(Command::ToggleBoth);
                }
            }
        }
        let tip = "Shift+D: the two side by side. What you pick in one lights up in the other";
        let button = ui.selectable_label(self.both, "Both").on_hover_text(tip);
        if button.clicked() {
            commands.push(Command::ToggleBoth);
        }
        let tip = "Shift+P: write a program for a RISC-V processor, and watch it run";
        if ui.button("Program").on_hover_text(tip).clicked() {
            commands.push(Command::ToggleProgram);
        }
        ui.separator();
    }

    fn academy_button(&self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        let mut draw = |ui: &mut egui::Ui| {
            if ui
                .selectable_label(self.academy.open, "Academy")
                .on_hover_text("Learn chip design from the beginning, by doing it.")
                .clicked()
            {
                commands.push(Command::ToggleAcademy);
            }
        };
        let text_width = ui
            .fonts_mut(|f| {
                f.layout_no_wrap(
                    "Academy".to_owned(),
                    egui::TextStyle::Button.resolve(ui.style()),
                    egui::Color32::WHITE,
                )
            })
            .size()
            .x;
        let needed = text_width + ui.spacing().button_padding.x * 2.0;
        if ui.available_rect_before_wrap().width() >= needed {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), draw);
        } else {
            draw(ui);
        }
    }

    fn compare_button(&self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        if ui
            .selectable_label(self.compare.on, "Compare")
            .on_hover_text("C: check that this is the circuit you meant to draw")
            .clicked()
        {
            commands.push(Command::ToggleCompare);
        }
    }

    fn schematic_toolbar(&mut self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        use iclp_schematic::Tool as Symbols;
        ui.horizontal_wrapped(|ui| {
            self.view_buttons(ui, commands);
            for (tool, label, on, tip) in [
                (
                    Tool::Select,
                    "Select",
                    *self.schematic.tool() == Symbols::Select,
                    "S: click to select, Shift+click to add, and drag to move. Wires stay \
                     joined to what you move",
                ),
                (
                    Tool::Wire,
                    "Wire",
                    *self.schematic.tool() == Symbols::Wire,
                    "W: click where a wire starts and where it turns. It ends on a pin or \
                     another wire, or where you click twice",
                ),
            ] {
                if ui.selectable_label(on, label).on_hover_text(tip).clicked() {
                    commands.push(Command::Tool(tool));
                }
            }
            ui.separator();
            self.compare_button(ui, commands);
            self.academy_button(ui, commands);
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        if self.programs().is_some() {
            ui.horizontal_wrapped(|ui| {
                if self.programs().is_some_and(|p| p.toolbar(ui)) {
                    commands.push(Command::ToggleProgram);
                }
                if let Some(want) = self.program.wants_circuit() {
                    self.use_cpu(want);
                }
                self.academy_button(ui, commands);
            });
            return;
        }
        if self.in_schematic() {
            self.schematic_toolbar(ui, commands);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            self.view_buttons(ui, commands);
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
                    Tool::Polygon,
                    "Polygon",
                    "Y: click each corner of a shape on the active layer, then the first one \
                     again",
                ),
                (
                    Tool::Wire,
                    "Wire",
                    "W: click where a wire starts and each place it turns, and click twice \
                     where it ends",
                ),
                (
                    Tool::Move,
                    "Move",
                    "M: drag a shape to move it. If several are selected, they move together",
                ),
                (
                    Tool::Label,
                    "Label",
                    "L: click a wire to give it a name, such as VDD or A. Click a label to \
                     change it",
                ),
                (
                    Tool::Net,
                    "Net",
                    "N: click a wire to light up everything joined to it, on every layer. Where \
                     wires cross, click again for the next one down",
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
            let placing = self.session.tool() == Tool::Place;
            let button = egui::Button::selectable(placing, "Place");
            if ui
                .add_enabled(self.can_generate(), button)
                .on_hover_text(
                    "G: place a transistor, contacts or a tap by typing its size, or a cell from \
                     My Library",
                )
                .on_disabled_hover_text(
                    "You get this in lesson C05.5, once you've drawn transistors yourself. Close \
                     the Academy to use it now",
                )
                .clicked()
            {
                commands.push(Command::Tool(Tool::Place));
            }
            let slicing = self.session.tool() == Tool::Slice;
            if ui
                .selectable_label(slicing, "Slice")
                .on_hover_text(
                    "X: see the chip from the side. Drag a line to cut along, or click to cut \
                     right across. Shift+click cuts from top to bottom",
                )
                .clicked()
            {
                commands.push(Command::Tool(Tool::Slice));
            }
            ui.separator();
            if ui
                .selectable_label(self.nets.transistors, "Transistors")
                .on_hover_text(
                    "T: point out every transistor, with its width and length. Hold the \
                     pointer over one to see which wires it joins",
                )
                .clicked()
            {
                commands.push(Command::ToggleTransistors);
            }
            if ui
                .selectable_label(self.probe.is_on(), "Simulate")
                .on_hover_text(
                    "P: see the level of every wire. Click an input to switch it between 0 \
                     and 1",
                )
                .clicked()
            {
                commands.push(Command::ToggleProbe);
            }
            self.compare_button(ui, commands);
            ui.separator();

            let grid = self.session.grid_mut();
            ui.checkbox(&mut grid.snap, "Snap")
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
                    let mut pitches: Vec<(f64, i64)> = PITCHES_UM
                        .iter()
                        .map(|um| (*um, (um * dbu).round() as i64))
                        .collect();
                    pitches.extend(self.tech.pin_grid.map(|p| (p as f64 / dbu, p)));
                    pitches.sort_by_key(|p| p.1);
                    for (um, pitch) in pitches {
                        let fits = match self.tech.grid {
                            Some(g) => pitch % g == 0,
                            None => um >= 0.01,
                        };
                        if fits
                            && ui
                                .selectable_label(pitch == current, describe(pitch))
                                .clicked()
                        {
                            grid.set_pitch(pitch);
                        }
                    }
                });
            self.academy_button(ui, commands);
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
                let layer = self.session.active_layer();
                let active = self.session.library().layer_name(layer).unwrap_or("");
                ui.strong(active);
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(12.0), egui::Sense::hover());
                palette::swatch(ui.painter(), rect, &self.palette.style(active).1);
                ui.label("Drawing on");
                ui.separator();
                ui.label(format!("1 µm = {:.1} px", status.pixels_per_micron));
                ui.separator();
                ui.label(&self.tech.name)
                    .on_hover_text(self.tech.description.trim());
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
                palette::show(ui, &self.tech, &extra, &active, &self.hidden, &self.derived)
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
        if let Some(name) = changes.toggle_derived
            && !self.derived.remove(&name)
        {
            self.derived.insert(name);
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
                Pending::New(_) => "starting a new design",
                Pending::Open(_) => "opening another design",
                Pending::Lesson(..) => "starting the lesson",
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

        if self.academy.welcome {
            let mut start = None;
            egui::Modal::new(egui::Id::unique("welcome")).show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.heading("Welcome to ICLP");
                ui.add_space(4.0);
                ui.label(
                    "ICLP is a tool for designing computer chips. Never done that before? \
                     The Academy teaches you from the very beginning, by doing it.",
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Start the Academy").clicked() {
                        start = Some(true);
                    }
                    if ui.button("Go straight to the editor").clicked() {
                        start = Some(false);
                    }
                });
            });
            if let Some(start) = start {
                self.academy.welcome = false;
                // Saves progress too, so this is only asked once.
                self.academy_action(if start {
                    Action::Start(0, 0)
                } else {
                    Action::Close
                });
            }
        }

        self.truth_window(ctx);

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
                ui.label("The Academy's lessons are licensed under CC BY-SA 4.0.");
                ui.hyperlink("https://github.com/kieyard/ICLP");
            });
        self.about = about;
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) || self.allow_close {
            return;
        }
        let unfinished = self.rule_unfinished();
        if unfinished || self.dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if !unfinished && self.dirty() {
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
            self.fit_view();
        }
    }
}

impl eframe::App for IclpApp {
    fn on_exit(&mut self) {
        self.program.keep();
    }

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
        // A simulation takes the place of the canvas. Closing the Academy
        // brings the canvas back.
        let simulating = self.simulating() || self.program.on;
        if !simulating {
            egui::Panel::left("layers")
                .resizable(true)
                .default_size(190.0)
                .min_size(170.0)
                .show(ui, |ui| match self.in_schematic() {
                    true => {
                        let key = self.check_key();
                        let cells = self.shelf.choices(&self.session);
                        let session = &mut self.session;
                        let started = self.schematic.panel(ui, session, &self.tech, key, &cells);
                        if started {
                            self.both = false;
                            commands.push(Command::ToggleBoth);
                        }
                    }
                    false => self.palette_panel(ui),
                });
        }
        if let Some(change) = self.session.take_view_change() {
            self.canvas.follow(&change);
        }
        let layer = self.session.library();
        let layer = layer.layer_name(self.session.active_layer()).unwrap_or("");
        let width = self.widths.get(layer, &self.tech);
        self.session.set_wire_width(width);
        self.follow_scripts(&ctx);
        self.live_check(&ctx);
        self.follow_slice();
        self.follow_nets();
        self.follow_volts(ui.ctx());
        self.mark_lesson(&ctx);
        if !self.can_generate() && self.session.tool() == Tool::Place {
            self.session.set_tool(Tool::Select);
        }
        if self.academy.open {
            egui::Panel::right("academy")
                .resizable(true)
                .default_size(350.0)
                .show(ui, |ui| self.academy_panel(ui));
        } else if self.program.on {
            // It has its own panel there.
        } else if self.debugging() {
            egui::Panel::right("debugger")
                .resizable(true)
                .default_size(330.0)
                .min_size(300.0)
                .show(ui, |ui| self.debugger_panel(ui));
        } else if self.rules.on && !self.in_schematic() {
            let shown = egui::Panel::right("rules")
                .resizable(true)
                .default_size(330.0)
                .show(ui, |ui| self.rules_panel(ui));
            match shown.inner {
                Some(rules::Action::Use(name)) => self.use_technology(name.trim()),
                Some(rules::Action::Changed(tech)) => {
                    self.set_technology(*tech);
                    self.session.say("Saved. The design is checked again");
                }
                None => {}
            }
        } else if self.in_schematic() && !self.both {
            if self.compare.on {
                egui::Panel::right("problems")
                    .resizable(true)
                    .default_size(280.0)
                    .show(ui, |ui| {
                        let too_big = self.shape_count() > WATCH_LIMIT;
                        self.compare_panel(ui, too_big);
                    });
            }
        } else {
            egui::Panel::right("problems")
                .resizable(true)
                .default_size(280.0)
                .show(ui, |ui| self.problems_panel(ui));
        }
        // With both on show, nothing should come and go with the one in use.
        let layout = !simulating && (self.both || !self.in_schematic());
        if layout
            && self.probe.shows_waves()
            && let Some(circuit) = self.nets.circuit()
        {
            egui::Panel::bottom("waves")
                .resizable(true)
                .default_size(160.0)
                .show(ui, |ui| self.probe.waves_panel(ui, circuit, &self.tech));
        }
        self.make_room_for_volts();
        if layout
            && self.probe.shows_volts()
            && let Some(circuit) = self.nets.circuit()
        {
            egui::Panel::bottom("volts")
                .resizable(true)
                .default_size(330.0)
                .show(ui, |ui| {
                    self.volts.panel(ui, &self.probe, circuit, &self.tech)
                });
        }
        if self.console.on && self.academy.player.is_none() && !self.program.on {
            let shown = egui::Panel::bottom("console")
                .resizable(true)
                .default_size(200.0)
                .min_size(90.0)
                .show(ui, |ui| self.console.panel(ui));
            if shown.inner {
                commands.push(Command::RunScript);
            }
        }
        if layout && self.slice.is_on() {
            egui::Panel::bottom("slice")
                .resizable(true)
                .default_size(230.0)
                .show(ui, |ui| self.slice_panel(ui));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                if let Some(programs) = self.programs() {
                    programs.show(ui);
                    self.mark_program();
                    return;
                }
                if let Some(player) = &mut self.academy.player
                    && self.academy.open
                    && player.screen().is_some()
                {
                    bits::show(ui, player);
                    return;
                }
                if simulating && let Some(player) = &mut self.academy.player {
                    sims::show(ui, player);
                    return;
                }
                let (light, lit) = self.cross_light();
                let area = ui.available_rect_before_wrap();
                let way = self.inside.show(ui.ctx(), area, self.design, &self.session);
                if self.both || self.schematic.on {
                    self.show_schematic(ui, &lit);
                }
                if let Some(part) = self.schematic.take_opened() {
                    self.enter_symbol(part);
                }
                match way {
                    Some(inside::Action::Leave(levels)) => self.leave_symbol(levels),
                    Some(inside::Action::Copy(n)) => self.inside.choose_copy(n),
                    None => {}
                }
                if self.schematic.on && !self.both {
                    return;
                }
                let mut beside;
                let ui = match self.both {
                    true => {
                        let area = ui.available_rect_before_wrap();
                        beside = ui.new_child(egui::UiBuilder::new().max_rect(area));
                        beside.set_clip_rect(area);
                        self.take_focus(&beside, false);
                        &mut beside
                    }
                    false => ui,
                };
                let key = self.check_key();
                // What differs is told by the transistors' numbers.
                let comparing = self.compare.highlight().is_some();
                let debugging = self.debugging();
                let marks = canvas::Marks {
                    debugging,
                    violations: self.checker.report().map_or(&[], |r| &r.violations),
                    selected: self.checker.selected(),
                    outdated: !self.checker.busy() && !self.checker.is_current(key),
                    tech: &self.tech,
                    ghost: self.academy.player.as_ref().map_or(&[], |p| p.ghost()),
                    derived: &self.derived,
                    net: self
                        .compare
                        .highlight()
                        .or(light.as_ref())
                        .or(self.nets.highlight())
                        .or(self.slice.highlight()),
                    circuit: self.nets.circuit().filter(|_| {
                        self.nets.transistors || self.probe.is_on() || self.debugging() || comparing
                    }),
                    numbers: comparing && !self.nets.transistors,
                    cut: self.slice.mark(),
                    probe: match debugging {
                        true => self.debug.view(),
                        false => self.probe.view(),
                    },
                    boxes: &self.boxes,
                    picked: self.nets.picked(),
                    shown: self.console.shown(self.design),
                };
                status =
                    self.canvas
                        .show(ui, &mut self.session, &self.palette, &self.hidden, &marks);
                self.slice.pointer = status.cursor;
                if self.both && !self.schematic.on {
                    mark_focus(ui);
                }
                let area = ui.max_rect();
                let widths = &mut self.widths;
                let action = bar::show(
                    ui.ctx(),
                    area,
                    &mut self.session,
                    &self.tech,
                    widths,
                    &self.boxes,
                );
                match action {
                    Some(bar::Action::Enter(id)) => {
                        self.session.enter(id);
                    }
                    Some(bar::Action::Switch(cell)) => self.boxes.switch(cell),
                    Some(bar::Action::Failed(e)) => self.session.say(&e),
                    Some(bar::Action::Leave(levels)) => {
                        for _ in 0..levels {
                            self.session.leave();
                        }
                    }
                    None => {}
                }
            });
        let status_rect = status_panel.response.rect;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(status_rect.shrink2(egui::vec2(8.0, 2.0))),
            |ui| {
                if let Some(programs) = self.programs() {
                    ui.label(programs.status());
                } else if self.in_schematic() {
                    ui.horizontal(|ui| {
                        ui.label(self.session.message().unwrap_or("Ready"));
                        let right = egui::Layout::right_to_left(egui::Align::Center);
                        ui.with_layout(right, |ui| ui.label(self.schematic.status()));
                    });
                } else if !simulating {
                    self.status_bar(ui, &status);
                }
            },
        );

        for command in commands {
            self.run(command, &ctx);
        }
        self.what_happens_window(&ctx);
        self.label_window(&ctx);
        self.keep_window(&ctx);
        if let Some(saved) = self.recorder.window(&ctx) {
            match saved {
                Ok(path) => self.console.script = Some(path),
                Err(e) => self.error("Could not save the script".into(), e),
            }
        }
        self.dialogs(&ctx);
        self.update_title(&ctx);
        self.screenshot_step(&ctx);
    }
}

/// Marks the drawing that tools and keys are for.
fn mark_focus(ui: &egui::Ui) {
    let line = egui::Stroke::new(3.0, ui.visuals().selection.bg_fill);
    let r = ui.max_rect();
    ui.painter().hline(r.x_range(), r.top() + 1.5, line);
}

fn new_library(tech: &Technology) -> Library {
    Library::new("untitled", tech.dbu_per_micron).with_technology(tech.name.clone())
}

/// The layer selected when a design opens: metal 1 if the technology has
/// it (the easiest layer to start drawing with), else its first layer.
fn default_layer(tech: &Technology) -> &str {
    let metal = ["metal1", "met1"];
    metal
        .into_iter()
        .find(|name| tech.layer(name).is_some())
        .or_else(|| tech.layers.first().map(|l| l.name.as_str()))
        .unwrap_or("metal1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cross::Picked;
    use iclp_academy::Fault;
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
    fn pictures_leave_out_hidden_layers() {
        let mut app = app();
        assert!(app.picture().is_none(), "nothing is drawn yet");
        draw_something(&mut app);
        assert!(app.picture().is_some());
        let layer = app.session.library().layer_names().next().unwrap().1;
        app.hidden.insert(layer.to_owned());
        let used = app.session.library().layer_names().count();
        assert_eq!(app.picture().is_none(), used == 1);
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
        app.request(Pending::New(TEACHING.into()));
        assert_eq!(app.confirm, Some(Pending::New(TEACHING.into())));
        assert!(
            app.dirty(),
            "the drawing must survive until the user answers"
        );

        // "Don't save" goes ahead.
        app.confirm = None;
        app.proceed(Pending::New(TEACHING.into()), None);
        assert!(!app.dirty());
        let lib = app.session.library();
        assert_eq!(lib.flat_shape_count(app.session.cell()), 0);

        // Nothing to lose: no question.
        app.request(Pending::New(TEACHING.into()));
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
        app.new_design(TEACHING);
        assert!(app.checker.result().is_none());
    }

    /// Runs the checker and marks the lesson, as the window does each frame.
    fn settle(app: &mut IclpApp) {
        let ctx = egui::Context::default();
        app.live_check(&ctx);
        let start = std::time::Instant::now();
        while app.checker.busy() {
            assert!(start.elapsed().as_secs() < 60, "no answer");
            std::thread::sleep(std::time::Duration::from_micros(200));
            app.live_check(&ctx);
        }
        app.follow_slice();
        app.follow_nets();
        app.follow_volts(&ctx);
        app.mark_lesson(&ctx);
        while app.academy.marking.is_some() {
            assert!(start.elapsed().as_secs() < 90, "not marked");
            std::thread::sleep(std::time::Duration::from_millis(1));
            app.mark_lesson(&ctx);
        }
    }

    #[test]
    fn every_lesson_can_be_finished_in_the_app() {
        let mut app = app();
        // Lessons are marked even if the learner switched live checking off.
        app.checker.live = false;
        app.volts = Volts::without_ngspice();
        for i in 0..app.academy.lessons.len() {
            app.academy_action(Action::Start(i, 0));
            let id = app.academy.lessons[i].id.clone();
            loop {
                settle(&mut app);
                let player = app.academy.player.as_ref().unwrap();
                let at = format!("{id} step {}", player.step() + 1);
                let kind = player.lesson().steps[player.step()].kind.clone();
                if let StepKind::Number { answer, base, .. } = kind {
                    let text = match base {
                        2 => format!("{:b}", answer as u32),
                        16 => format!("{:x}", answer as u32),
                        _ => answer.to_string(),
                    };
                    let player = app.academy.player.as_mut().unwrap();
                    assert_eq!(player.enter_number(&text), Some(true));
                } else if let StepKind::Decode { answer, .. } = kind {
                    let player = app.academy.player.as_mut().unwrap();
                    assert_eq!(player.enter_instruction(&answer.to_string()), Ok(true));
                } else if let StepKind::Quiz { choices } = kind {
                    let right = choices.iter().position(|c| c.right).unwrap();
                    app.academy_action(Action::Answer(right));
                } else if !player.done() {
                    // Once to make a mistake or draw, and once to fix it.
                    app.academy_action(Action::ShowMe);
                    settle(&mut app);
                    let player = app.academy.player.as_ref().unwrap();
                    if let StepKind::Mistake { fault, .. } = &kind {
                        assert!(player.mistake_made(), "{at}: nothing went wrong");
                        let explained = app.checker.selected().is_some();
                        assert_eq!(explained, matches!(fault, Fault::Rule(_)), "{at}");
                        app.academy_action(Action::ShowMe);
                        settle(&mut app);
                    } else if let StepKind::Probe { rows, .. } = &kind {
                        // One click for each row.
                        for _ in 1..rows.len() {
                            app.academy_action(Action::ShowMe);
                            settle(&mut app);
                        }
                    }
                }
                let player = app.academy.player.as_ref().unwrap();
                assert!(player.done(), "{at}: {:?}", player.goals());
                assert!(!app.dirty(), "practice needn't be saved");
                if player.is_last() {
                    break;
                }
                let step = player.step();
                app.academy_action(Action::Next);
                assert_eq!(app.academy.player.as_ref().unwrap().step(), step + 1);
            }
        }
        assert!(app.academy.progress().rules_met.len() >= 10);
    }

    #[test]
    fn the_generator_waits_for_its_lesson() {
        let mut app = app();
        let ctx = egui::Context::default();
        let place = |app: &mut IclpApp| {
            app.session.set_tool(Tool::Select);
            app.run(Command::Tool(Tool::Place), &ctx);
            app.session.tool() == Tool::Place
        };
        assert!(place(&mut app), "the Academy is closed");
        let lesson = app.academy.find("C05.5").unwrap();
        let last = app.academy.lessons[lesson].steps.len() - 1;
        app.start_lesson(lesson, last - 1);
        assert!(!place(&mut app));
        app.start_lesson(lesson, last);
        assert!(place(&mut app));
        // It has to be finished, not only visited.
        app.start_lesson(0, 0);
        assert!(!place(&mut app));
        app.academy.finish("C05.5");
        assert!(place(&mut app));
    }

    #[test]
    fn work_inside_a_placed_cell_is_not_marked() {
        let mut app = app();
        let lesson = app.academy.find("C06.7").unwrap();
        app.start_lesson(lesson, 2);
        settle(&mut app);
        let goals = |app: &IclpApp| app.academy.player.as_ref().unwrap().goals().to_vec();
        let before = goals(&app);
        assert!(!before.is_empty());
        app.session.select_all();
        let lib = app.session.library().cell(app.session.cell()).unwrap();
        let (first, _) = lib.instances().next().unwrap();
        assert!(app.session.enter(first));
        settle(&mut app);
        assert_eq!(goals(&app), before);
        // "Do it for me" works from in there too.
        app.academy_action(Action::ShowMe);
        settle(&mut app);
        assert_eq!(app.session.open_cells().len(), 1);
        assert!(app.academy.player.as_ref().unwrap().done());
    }

    #[test]
    fn a_design_can_use_a_technology_of_ones_own() {
        let mut app = app();
        let dir = std::env::temp_dir().join(format!("iclp-own-tech-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        app.techs.folder = Some(dir.clone());
        app.shelf
            .set_folder(Some(dir.join("cells")), app.techs.clone());
        app.session
            .replace_all("draw", &[("metal2".into(), Rect::new(0, 0, 300, 2000))]);
        settle(&mut app);
        assert!(app.checker.report().unwrap().violations.is_empty());
        assert!(app.shelf.keep_or_ask("bar", &app.session).is_none());

        let text = "[technology]\nname = \"mine\"\nextends = \"iclp-edu\"\n\
                    [[rule]]\nid = \"metal2.width\"\nmin = \"4 lambda\"\nsummary = \"Wide.\"\n";
        std::fs::write(dir.join("mine.toml"), text).unwrap();
        app.use_technology("mine");
        assert!(app.dirty() && app.tech_file.is_some());
        settle(&mut app);
        assert_eq!(app.checker.report().unwrap().violations.len(), 1);
        // Cells drawn for the technology underneath still fit.
        let names: Vec<String> = app
            .shelf
            .choices(&app.session)
            .into_iter()
            .map(|c| c.0)
            .collect();
        assert_eq!(names, ["bar"]);

        // The design remembers it.
        let path = dir.join("design.iclp");
        assert!(app.save_to(path.clone()));
        app.new_design(TEACHING);
        assert!(app.tech_file.is_none());
        assert!(app.open_path(path) && app.notice.is_none());
        assert_eq!(app.tech.name, "mine");
        // New designs can start in it, and one that is gone says so.
        app.new_design("mine");
        assert_eq!(app.session.library().technology(), Some("mine"));
        app.use_technology("gone");
        assert!(app.notice.is_some() && app.tech.name == "mine");
    }

    #[test]
    fn a_gate_from_a_lesson_can_be_kept_and_opened_again() {
        let mut app = app();
        let folder = std::env::temp_dir().join(format!("iclp-app-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let lesson = app.academy.find("C06.3").unwrap();
        let steps = &app.academy.lessons[lesson].steps;
        let step = steps.iter().position(|s| s.keep.is_some()).unwrap();
        app.start_lesson(lesson, step);
        settle(&mut app);
        for _ in 0..2 {
            assert_eq!(app.is_kept(), None, "not before it works");
            app.academy_action(Action::ShowMe);
            settle(&mut app);
        }
        assert_eq!(app.is_kept(), None, "there is nowhere to keep it");
        app.shelf.set_folder(Some(folder.clone()), Techs::default());
        assert_eq!(app.is_kept(), Some(false));
        app.academy_action(Action::Keep("my_inv".into()));
        assert_eq!(app.is_kept(), Some(true));
        assert!(app.keeping.is_none());

        // Opened, changed and saved, it goes back where it was.
        let path = folder.join("my_inv.iclp");
        app.proceed(Pending::Open(Some(path.clone())), None);
        assert_eq!(app.name, "my_inv");
        assert!(app.save());
        assert_eq!(app.path.as_deref(), Some(path.as_path()));
    }

    #[test]
    fn a_schematic_is_drawn_undone_and_compared_with_the_layout() {
        let ctx = egui::Context::default();
        let mut app = app();
        app.run(Command::ToggleSchematic, &ctx);
        assert!(app.in_schematic());
        // Keys for the layout do nothing here.
        app.run(Command::ToggleProbe, &ctx);
        app.run(Command::Tool(Tool::Box), &ctx);
        assert!(!app.probe.is_on() && app.session.tool() == Tool::Select);
        app.run(Command::Tool(Tool::Wire), &ctx);
        assert_eq!(*app.schematic.tool(), iclp_schematic::Tool::Wire);
        app.run(Command::ToggleSchematic, &ctx);
        assert_eq!(app.session.tool(), Tool::Select);

        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/nand2.iclp");
        app.proceed(Pending::Open(Some(file.into())), None);
        assert!(!app.in_schematic(), "it has a layout to show");
        app.run(Command::ToggleCompare, &ctx);
        let differences = |app: &mut IclpApp| {
            app.follow_nets();
            app.compare.count()
        };
        assert_eq!(differences(&mut app), Some(0));
        app.run(Command::ToggleSchematic, &ctx);
        app.run(Command::SelectAll, &ctx);
        app.run(Command::Delete, &ctx);
        assert_eq!(
            differences(&mut app),
            None,
            "there is nothing to compare with"
        );
        app.run(Command::Undo, &ctx);
        assert_eq!(differences(&mut app), Some(0));
        assert!(app.in_schematic());

        // Without a layout, the schematic is what there is to see.
        app.run(Command::ToggleSchematic, &ctx);
        app.run(Command::SelectAll, &ctx);
        app.run(Command::Delete, &ctx);
        let session = &app.session;
        app.schematic.open(session);
        assert!(app.in_schematic());
    }

    #[test]
    fn what_is_picked_in_one_drawing_lights_up_in_the_other() {
        let ctx = egui::Context::default();
        let mut app = app();
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/and2.iclp");
        app.proceed(Pending::Open(Some(file.into())), None);
        app.run(Command::ToggleBoth, &ctx);
        app.follow_nets();
        assert_eq!(app.cross_light(), (None, Lit::default()));

        // A placed cell is a symbol: first the NAND, then the inverter.
        let click = |app: &mut IclpApp, p: [f64; 2]| {
            let none = iclp_edit::Modifiers::NONE;
            app.session.pointer(iclp_edit::Pointer::Down, p, none);
            app.session.pointer(iclp_edit::Pointer::Up, p, none);
            app.follow_nets();
            app.cross_light().1
        };
        assert!(click(&mut app, [600.0, 4500.0]).parts.contains(&0));
        let lit = click(&mut app, [5000.0, 4500.0]);
        assert!(lit.parts.contains(&1) && !lit.parts.contains(&0), "{lit:?}");

        // Everything in the schematic is something in the layout.
        let key = app.check_key();
        let circuit = app.nets.circuit().unwrap();
        app.cross
            .refresh(key, app.session.library(), circuit, &app.tech);
        let there = |p| app.cross.in_layout(p, String::new(), circuit, &app.tech);
        for i in 0..2 {
            let light = there(Picked::Part(i)).unwrap();
            assert_eq!(light.layers.len(), 1, "their gates");
        }
        for i in 0..4 {
            assert!(there(Picked::Nets(vec![i])).is_some(), "wire {i}");
        }

        // Without a schematic there is nothing to light up.
        app.compare.set_own();
        app.compare.on = true;
        app.session
            .set_schematic("none", iclp_db::Schematic::default())
            .unwrap();
        app.follow_nets();
        assert_eq!(app.cross_light(), (None, Lit::default()));
    }

    #[test]
    fn a_lesson_asks_before_replacing_unsaved_work() {
        let mut app = app();
        draw_something(&mut app);
        app.academy_action(Action::Start(2, 0));
        assert_eq!(app.confirm, Some(Pending::Lesson(2, 0)));
        assert!(app.academy.player.is_none() && app.dirty());
        // "Don't save".
        app.confirm = None;
        app.proceed(Pending::Lesson(2, 0), None);
        assert!(app.academy.player.is_some());
        assert_eq!(app.name, "A00.3 Driving ICLP");
        // Leaving the lesson clears the practice drawing away.
        app.academy_action(Action::ShowList);
        assert!(app.academy.player.is_none());
        assert_eq!(app.name, "untitled");
    }

    #[test]
    fn a_lesson_has_a_program_of_its_own() {
        let mut app = app();
        let ctx = egui::Context::default();
        let lesson = app.academy.find("E13.2").unwrap();
        app.run(Command::ToggleProgram, &ctx);
        app.start_lesson(lesson, 7);
        // What the learner has written elsewhere isn't touched.
        assert!(!app.program.on && app.simulating());
        assert!(app.programs().unwrap().status().contains("Ready"));
        app.academy_action(Action::ShowMe);
        assert!(app.academy.player.as_ref().unwrap().done());
        assert!(app.practice.status().contains("3 instructions"));
        assert!(!app.program.status().contains("3 instructions"));
        // It goes when the lesson does.
        app.academy_action(Action::ShowList);
        assert!(app.programs().is_none());
    }

    #[test]
    fn the_program_screen_leaves_the_design_alone() {
        let mut app = app();
        let ctx = egui::Context::default();
        draw_something(&mut app);
        app.session.select_all();
        let shapes = |app: &IclpApp| app.session.extent();
        let before = shapes(&app);
        app.run(Command::ToggleProgram, &ctx);
        assert!(app.program.on);
        for command in [Command::Delete, Command::Undo, Command::Cancel] {
            app.run(command, &ctx);
        }
        assert!(app.program.on && shapes(&app) == before);
        // Its keys belong to it, though they do something else in the layout.
        for (key, modifiers, on) in [(Key::F5, Mods::NONE, true), (Key::P, Mods::SHIFT, false)] {
            let press = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            let mut input = egui::RawInput::default();
            input.events.push(press);
            let mut commands = Vec::new();
            let mut output = ctx.run_ui(input, |ui| commands = app.shortcuts(ui.ctx()));
            output.textures_delta.clear();
            for command in commands {
                app.run(command, &ctx);
            }
            assert_eq!(app.program.on, on);
        }
        // What is about the design shows it.
        app.run(Command::ToggleProgram, &ctx);
        app.run(Command::ToggleSchematic, &ctx);
        assert!(!app.program.on && app.schematic.on);
        // So does a lesson.
        app.run(Command::ToggleProgram, &ctx);
        app.start_lesson(0, 0);
        assert!(!app.program.on);
    }

    #[test]
    fn a_simulation_hides_the_canvas_only_while_the_academy_is_open() {
        let mut app = app();
        let ctx = egui::Context::default();
        let lesson = app.academy.find("A01.1").unwrap();
        app.start_lesson(lesson, 2);
        assert!(app.simulating());
        draw_something(&mut app);
        let count = |app: &IclpApp| app.session.library().flat_shape_count(app.session.cell());
        let before = count(&app);
        app.run(Command::Undo, &ctx);
        assert_eq!(count(&app), before, "the hidden drawing is left alone");
        app.academy_action(Action::Close);
        assert!(!app.simulating());
        app.run(Command::Undo, &ctx);
        assert!(count(&app) < before);
        app.academy_action(Action::ShowList);
        app.run(Command::ToggleAcademy, &ctx);
        assert!(!app.simulating());
    }

    #[test]
    fn undo_stays_inside_the_step() {
        let mut app = app();
        // The third step of "Extension" replaces what is on the canvas.
        let lesson = app.academy.find("b04.6").unwrap();
        app.start_lesson(lesson, 1);
        let count = |app: &IclpApp| app.session.library().flat_shape_count(app.session.cell());
        assert_eq!(count(&app), 1);
        assert!(app.session.undo().is_none());
        app.academy_action(Action::ShowMe);
        assert_eq!(count(&app), 2);
        app.session.undo();
        assert_eq!(count(&app), 1);
    }

    #[test]
    fn a_step_opens_the_drawing_that_it_is_about() {
        let mut app = app();
        let lesson = app.academy.find("D09.2").unwrap();
        app.start_lesson(lesson, 1);
        assert_eq!((app.schematic.on, app.both), (true, false));
        // Placing is open here even to those who haven't been given it yet.
        app.start_lesson(lesson, 2);
        assert_eq!((app.schematic.on, app.both), (false, false));
        assert!(app.can_generate() && app.placing == Placing::Cells);
        app.start_lesson(lesson, 4);
        assert_eq!((app.schematic.on, app.both), (false, true));
        // The two half adders of a full adder make a long row.
        assert!(!app.stacked);
        let wide = app.academy.find("D09.3").unwrap();
        app.start_lesson(wide, 3);
        assert!(app.stacked);
        // Leaving for a lesson about shapes puts the schematic away.
        let shapes = app.academy.find("B04.6").unwrap();
        app.start_lesson(shapes, 1);
        assert_eq!((app.schematic.on, app.both), (false, false));
    }

    #[test]
    fn the_schematic_shows_the_levels_of_a_simulation() {
        let mut app = app();
        let lesson = app.academy.find("D09.2").unwrap();
        app.start_lesson(lesson, 4);
        app.follow_nets();
        assert!(app.cross_light().1.levels.is_empty());
        for _ in 0..4 {
            app.show_me();
            app.follow_nets();
            app.mark_tools();
        }
        // A and B are 1 by now, so S is 0 and C is 1.
        let levels: Vec<_> = app.cross_light().1.levels.into_values().collect();
        let ones = levels.iter().filter(|l| **l == iclp_sim::Level::One);
        assert_eq!((levels.len(), ones.count()), (4, 3));
    }

    /// The example processor, whose NAND gate also has a layout.
    fn with_processor() -> IclpApp {
        let load = |name: &str| {
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/");
            let file = format!("{folder}{name}.iclp");
            iclp_io::native::load(file.as_ref()).unwrap().library
        };
        let gate = load("nand2");
        let mut doc = iclp_db::Document::new(load("riscv32"));
        let from = gate.cell(gate.find_cell("nand2").unwrap()).unwrap();
        let to = doc.library().find_cell("nand2").unwrap();
        let mut edit = doc.edit("Draw a gate");
        for (_, layer, shape) in from.shapes() {
            let layer = edit.layer(gate.layer_name(layer).unwrap());
            edit.add_shape(to, layer, shape.clone()).unwrap();
        }
        for (_, label) in from.labels() {
            let layer = edit.layer(gate.layer_name(label.layer).unwrap());
            let label = iclp_db::Label {
                layer,
                ..label.clone()
            };
            edit.add_label(to, label).unwrap();
        }
        edit.commit();
        let mut app = app();
        app.session = EditSession::open(doc.library().clone(), "metal1");
        app.design += 1;
        let top = app.session.library().find_cell("riscv32").unwrap();
        app.session.set_cell(top);
        app.schematic.open(&app.session);
        app
    }

    /// The first symbol of a cell in the open schematic.
    fn symbol(app: &IclpApp, name: &str) -> usize {
        let lib = app.session.library();
        let s = lib.cell(app.session.cell()).unwrap().schematic().unwrap();
        let is = |p: &iclp_db::SchematicPart| match p.symbol {
            iclp_db::Symbol::Cell { cell, .. } => lib.cell(cell).unwrap().name() == name,
            _ => false,
        };
        s.parts.iter().position(is).unwrap()
    }

    #[test]
    fn a_cpu_is_debugged_with_its_wires_lit() {
        let mut app = with_processor();
        app.program
            .begin("li a0, 5\nadd a1, a0, a0\nadd a2, a1, a0\n");
        app.program.on = true;
        app.use_cpu(program::Want::Debug);
        assert!(app.debugging() && app.schematic.on && !app.program.on);
        app.follow_nets();
        let lit = app.cross_light().1;
        assert!(lit.levels.len() > 100 && lit.active.is_empty() && !lit.fade);
        app.program.step_cycle();
        let lit = app.cross_light().1;
        assert!(lit.fade && !lit.active.is_empty() && lit.active.len() < lit.levels.len());

        // Into the ALU, and on until there is a gate with a layout.
        let top = app.session.cell();
        app.enter_symbol(symbol(&app, "alu32"));
        app.follow_nets();
        assert!(app.debug.knows_cell());
        assert_eq!(
            app.session
                .library()
                .cell(app.session.cell())
                .unwrap()
                .name(),
            "alu32"
        );
        let lib = app.session.library().clone();
        let alu = lib.cell(app.session.cell()).unwrap().schematic().unwrap();
        let wiring = iclp_schematic::Wiring::new(alu, &app.tech);
        let bus = |app: &IclpApp, name: &str| {
            let levels = app.cross_light().1.levels;
            let at = |i| {
                let name = format!("{name}{i}");
                wiring
                    .nets
                    .iter()
                    .position(|n| n.name.replace(['[', ']'], "") == name)
            };
            (0..32).fold(0_u32, |n, i| {
                n | u32::from(levels[&at(i).unwrap()] == iclp_sim::Level::One) << i
            })
        };
        // add a1, a0, a0 is there now, and then add a2, a1, a0.
        assert_eq!([bus(&app, "A"), bus(&app, "B"), bus(&app, "Y")], [5, 5, 10]);
        app.program.step_cycle();
        assert_eq!(
            [bus(&app, "A"), bus(&app, "B"), bus(&app, "Y")],
            [10, 5, 15]
        );
        app.program.step_cycle_back();
        assert_eq!([bus(&app, "A"), bus(&app, "B"), bus(&app, "Y")], [5, 5, 10]);
        app.leave_symbol(1);
        assert_eq!(app.session.cell(), top);

        // What is changed isn't the circuit that runs.
        app.session
            .set_schematic("Clear", Default::default())
            .unwrap();
        app.follow_nets();
        assert!(app.debug.is_stale(app.check_key()) && app.cross_light().1.levels.is_empty());
        app.session.undo();
        app.follow_nets();
        app.run(Command::ToggleProgram, &egui::Context::default());
        assert!(!app.debugging() && app.program.on);
    }

    #[test]
    fn the_layout_of_a_gate_shows_what_the_cpu_does() {
        let mut app = with_processor();
        app.program.begin("li a0, 5\nadd a1, a0, a0\n");
        app.use_cpu(program::Want::Debug);
        // Down through an AND gate in the branch unit or the control unit.
        let mut way = vec!["nand2".to_owned()];
        let lib = app.session.library().clone();
        while way.last().unwrap() != "riscv32" {
            let cell = lib.find_cell(way.last().unwrap()).unwrap();
            let above = lib.cells().find(|(_, c)| {
                let parts = c.schematic().into_iter().flat_map(|s| &s.parts);
                let mut cells = parts.map(|p| &p.symbol);
                cells.any(|s| matches!(s, iclp_db::Symbol::Cell { cell: c, .. } if *c == cell))
            });
            way.push(above.unwrap().1.name().to_owned());
        }
        for name in way.iter().rev().skip(1) {
            app.enter_symbol(symbol(&app, name));
        }
        app.both = true;
        app.follow_nets();
        assert!(app.debug.knows_cell(), "{way:?}");
        let cell = lib.cell(lib.find_cell("nand2").unwrap()).unwrap();
        let mut seen = BTreeSet::new();
        for _ in 0..3 {
            let view = app.debug.view().unwrap();
            let level = |name: &str| {
                let mut labels = cell.labels();
                let id = labels.find(|(_, l)| l.text == name).unwrap().0;
                view.label(id).unwrap().bit().unwrap()
            };
            let [a, b, y] = ["A", "B", "Y"].map(level);
            assert_eq!(y, !(a && b));
            assert!(level("VDD") && !level("GND"));
            // The schematic beside it says the same.
            let s = cell.schematic().unwrap();
            let wiring = iclp_schematic::Wiring::new(s, &app.tech);
            let at = wiring.nets.iter().position(|n| n.name == "Y").unwrap();
            assert_eq!(app.cross_light().1.levels[&at].bit(), Some(y));
            seen.insert((a, b));
            app.program.step_cycle();
            app.follow_nets();
        }
        assert!(!seen.is_empty());
        // The transistors are switched as well.
        let circuit = app.nets.circuit().unwrap();
        assert_eq!(circuit.transistors.len(), 4);
    }

    // ------------------------------------------------- Python (ADR-019)

    /// Tests with Python need it, and `cargo build -p iclp-python` first. Without
    /// them they do nothing, unless `ICLP_NEEDS_PYTHON` says that they must run.
    fn with_python() -> Option<IclpApp> {
        let built = crate::python::native().is_ok();
        let python = crate::python::Python::find(None).filter(|_| built);
        let must = std::env::var_os("ICLP_NEEDS_PYTHON").is_some();
        assert!(python.is_some() || !must, "no Python, or no iclp-python");
        let mut app = app();
        app.console = Console::with(python?);
        Some(app)
    }

    /// Runs code until it ends, and returns what is new in the console.
    fn python(app: &mut IclpApp, code: Code) -> String {
        let before = app.console.text().len();
        app.console.run(code);
        wait_for_python(app);
        app.console.text().get(before..).unwrap_or("").to_owned()
    }

    fn wait_for_python(app: &mut IclpApp) {
        let start = std::time::Instant::now();
        while app.console.is_running() {
            assert!(start.elapsed().as_secs() < 60, "{}", app.console.text());
            app.follow_scripts(&egui::Context::default());
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
    }

    fn lines(code: &str) -> Code {
        Code::Lines(code.to_owned())
    }

    /// Everything in the design, whatever order it is in.
    fn contents(app: &IclpApp) -> Vec<String> {
        let text = iclp_io::native::to_string(app.session.library());
        // Without the list of layers, which can have ones that aren't used.
        let cells = text.lines().filter(|l| l.starts_with("            "));
        let mut all: Vec<String> = cells.map(str::to_owned).collect();
        all.sort();
        all
    }

    #[test]
    fn the_console_works_on_the_open_design() {
        let Some(mut app) = with_python() else { return };
        draw_something(&mut app);
        let before = contents(&app);
        let code = "for i in range(3):\n    cell.draw_box('poly', 0, 20 * i, 10, 20 * i + 5)";
        python(&mut app, lines(code));
        let said = python(&mut app, lines("len(cell.shapes())"));
        assert!(said.ends_with("\n4"), "{said}");
        assert_eq!(app.shape_count(), 4);
        assert_eq!(app.session.document().undo_label(), Some(console::STEP));
        // It is all one step, and Python finds out that it was taken back.
        app.session.undo();
        assert_eq!(contents(&app), before);
        let said = python(&mut app, lines("len(cell.shapes())"));
        assert!(said.ends_with("\n1"), "{said}");
        // Code that changes nothing leaves nothing to undo.
        let steps = app.session.document().steps().len();
        python(&mut app, lines("cell.check()"));
        assert_eq!(app.session.document().steps().len(), steps);
        let said = python(&mut app, lines("1 / 0"));
        assert!(said.contains("ZeroDivisionError"), "{said}");
    }

    #[test]
    fn what_a_script_shows_is_marked() {
        let Some(mut app) = with_python() else { return };
        python(&mut app, lines("show(cell.draw_box('poly', 0, 0, 10, 20))"));
        let lambda = app.tech.lambda.unwrap();
        let want = [Rect::new(0, 0, 10 * lambda, 20 * lambda)];
        assert_eq!(app.console.shown(app.design), want);
        app.new_design(TEACHING);
        assert!(app.console.shown(app.design).is_empty());
        python(&mut app, lines("show((0, 0, 1, 1))"));
        python(&mut app, lines("show()"));
        assert!(app.console.shown(app.design).is_empty());
    }

    #[test]
    fn a_change_while_code_runs_is_not_lost() {
        let Some(mut app) = with_python() else { return };
        let code = "import time\ncell.draw_box('poly', 0, 0, 5, 5)\ntime.sleep(0.5)";
        app.console.run(lines(code));
        app.follow_scripts(&egui::Context::default());
        draw_something(&mut app);
        let drawn = contents(&app);
        wait_for_python(&mut app);
        assert_eq!(contents(&app), drawn);
        assert!(app.console.text().contains("Run it again"));
        let said = python(&mut app, lines("[s.layer for s in cell.shapes()]"));
        assert!(!said.contains("poly"), "{said}");
    }

    #[test]
    fn a_crash_of_python_does_no_harm() {
        let Some(mut app) = with_python() else { return };
        draw_something(&mut app);
        let before = contents(&app);
        let said = python(&mut app, lines("import os; os._exit(3)"));
        assert!(said.contains("Python has stopped"), "{said}");
        assert_eq!(contents(&app), before);
        let said = python(&mut app, lines("len(cell.shapes())"));
        assert!(said.ends_with("\n1"), "{said}");
    }

    /// Records `work`, and checks that the script does the same again.
    fn recorded(app: &mut IclpApp, work: impl FnOnce(&mut IclpApp)) -> String {
        let before = app.session.library().clone();
        let main = app.session.cell();
        app.recorder.start(app.design, &app.session);
        work(app);
        assert!(!app.recorder.follow(app.design, &app.session));
        assert!(app.recorder.stop(&app.session, &app.tech));
        let script = app.recorder.script().unwrap().to_owned();
        let want = contents(app);
        app.start(before, None, "again".into(), Vec::new());
        assert_eq!(app.session.cell(), main);
        let path = std::env::temp_dir().join(format!(
            "iclp-recorded-{}-{}.py",
            std::process::id(),
            script.len()
        ));
        std::fs::write(&path, &script).unwrap();
        let said = python(app, Code::Script(path.clone()));
        std::fs::remove_file(path).unwrap();
        assert!(!said.contains("Error"), "{said}\n{script}");
        assert_eq!(contents(app), want, "{script}");
        script
    }

    /// Changes the open cell as one step.
    fn step(app: &mut IclpApp, label: &str, f: impl FnOnce(&mut iclp_db::Editor<'_>)) {
        let done = app.session.edit(label, |ed| {
            f(ed);
            Ok(())
        });
        done.unwrap();
    }

    #[test]
    fn drawing_is_recorded() {
        use iclp_db::{Label, Shape};
        use iclp_geom::{Path, PathEnd, Point, Polygon, Transform};
        let Some(mut app) = with_python() else { return };
        draw_something(&mut app);
        let cell = app.session.cell();
        let script = recorded(&mut app, |app| {
            draw_something(app);
            step(app, "Draw \"things\"", |ed| {
                let poly = ed.layer("poly");
                let points = [
                    (0, 0),
                    (900, 0),
                    (900, 300),
                    (300, 300),
                    (300, 900),
                    (0, 900),
                ];
                let points = points.map(|(x, y)| Point::new(x, y));
                let p = Polygon::new(points.to_vec()).unwrap();
                ed.add_shape(cell, poly, Shape::Polygon(p)).unwrap();
                for (end, y) in [(PathEnd::Square, 2000), (PathEnd::Flush, 3000)] {
                    let points = vec![Point::new(0, y), Point::new(1500, y)];
                    let path = Path::new(points, 200, end).unwrap();
                    ed.add_shape(cell, poly, Shape::Path(path)).unwrap();
                }
                for (text, pin) in [("A", true), ("nλ", false)] {
                    let at = Point::new(105, 100);
                    let label = Label {
                        layer: poly,
                        text: text.into(),
                        at,
                        pin,
                    };
                    ed.add_label(cell, label).unwrap();
                }
            });
            app.session.select_all();
            app.session.turn(Turn::Left);
            // Side by side, so that each one goes to where the next one was.
            step(app, "Row", |ed| {
                let poly = ed.layer("metal2");
                for x in 0..4 {
                    let r = Rect::new(1000 * x, 0, 1000 * x + 500, 500);
                    ed.add_shape(cell, poly, Shape::Rect(r)).unwrap();
                }
            });
            step(app, "Shift", |ed| {
                let all: Vec<_> = ed
                    .library()
                    .cell(cell)
                    .unwrap()
                    .shapes()
                    .map(|s| s.0)
                    .collect();
                for id in all {
                    ed.transform_shape(cell, id, &Transform::translate(1000, 0))
                        .unwrap();
                }
            });
            app.session.undo();
        });
        assert!(script.contains("\n# Row\n"), "{script}");
        assert!(!script.contains("Shift"), "{script}");
    }

    #[test]
    fn what_was_there_before_is_found_again() {
        use iclp_db::Shape;
        use iclp_geom::Transform;
        let Some(mut app) = with_python() else { return };
        let cell = app.session.cell();
        step(&mut app, "Row", |ed| {
            let layer = ed.layer("contact");
            for x in [0, 1000, 2000, 3000, 3000] {
                let r = Rect::new(x, 0, x + 500, 500);
                ed.add_shape(cell, layer, Shape::Rect(r)).unwrap();
            }
        });
        let script = recorded(&mut app, |app| {
            step(app, "Shift", |ed| {
                let all: Vec<_> = ed
                    .library()
                    .cell(cell)
                    .unwrap()
                    .shapes()
                    .map(|s| s.0)
                    .collect();
                let (last, rest) = all.split_last().unwrap();
                for id in rest {
                    ed.transform_shape(cell, *id, &Transform::translate(1000, 0))
                        .unwrap();
                }
                ed.remove_shape(cell, *last).unwrap();
            });
        });
        assert!(script.contains("thing.move(10, 0)"), "{script}");
    }

    #[test]
    fn cells_and_parts_are_recorded() {
        use iclp_db::{Array, Instance};
        use iclp_geom::{Orientation, Point, Transform};
        let Some(mut app) = with_python() else { return };
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/full_adder.iclp"
        );
        assert!(app.open_path(file.into()));
        let main = app.session.cell();
        let script = recorded(&mut app, |app| {
            let tech = app.tech.clone();
            let part = |w| iclp_gen::Part::Transistor {
                device: tech.devices[0].name.clone(),
                width: w * tech.lambda.unwrap(),
                length: 2 * tech.lambda.unwrap(),
                fingers: 2,
            };
            let placed = |app: &IclpApp| {
                let cell = app.session.library().cell(main).unwrap();
                cell.instances()
                    .last()
                    .map(|(id, i)| (id, i.clone()))
                    .unwrap()
            };
            for (w, x) in [(10, 0), (10, 9000), (14, 18000)] {
                let stamp = generate::stamp(&part(w), &tech).unwrap();
                let label = "Place transistor";
                app.session
                    .edit(label, |ed| {
                        let cell = stamp.cell(ed)?;
                        let t = Transform::new(Orientation::MYR90, Point::new(x, 9000));
                        ed.add_instance(main, Instance::new(cell, t)).map(|_| ())
                    })
                    .unwrap();
            }
            let (id, _) = placed(app);
            let rows = Array {
                columns: 3,
                rows: 2,
                pitch: Point::new(4000, 5000),
            };
            app.session.set_array(id, Some(rows), false).unwrap();
            let (id, _) = placed(app);
            app.session
                .edit("Delete", |ed| ed.remove_instance(main, id).map(|_| ()))
                .unwrap();
            app.session.undo();
            step(app, "New cells", |ed| {
                let new = ed.create_cell("mine").unwrap();
                let poly = ed.layer("poly");
                let shape = iclp_db::Shape::Rect(Rect::new(0, 0, 500, 500));
                ed.add_shape(new, poly, shape).unwrap();
                ed.rename_cell(new, "my_own").unwrap();
                let mut i = Instance::new(new, Transform::translate(0, 20000));
                i.name = Some("first".into());
                ed.add_instance(main, i).unwrap();
            });
        });
        assert!(script.contains("place_transistor("), "{script}");
        assert!(script.contains("columns=3, rows=2"), "{script}");
    }

    fn generators() -> PathBuf {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/python/generators"
        )
        .into()
    }

    #[test]
    fn own_generators_are_placed_changed_and_recorded() {
        let Some(mut app) = with_python() else { return };
        app.own.set_folder(Some(generators()));
        app.console.modules = Some(generators());
        let main = app.session.cell();
        let script = recorded(&mut app, |app| {
            let draw = |app: &mut IclpApp, values| {
                let finder = &mut app.console.finder;
                app.own
                    .draw(finder, "ring_oscillator.ring_oscillator", values)
            };
            let (lib, cell) = draw(app, serde_json::json!({ "stages": 5 })).unwrap();
            let from = Some(lib);
            app.session.set_tool(Tool::Place);
            app.session.set_cell_stamp(iclp_edit::Copied { from, cell });
            let none = iclp_edit::Modifiers::NONE;
            app.session
                .pointer(iclp_edit::Pointer::Up, [0.0, 0.0], none);
            app.session.set_tool(Tool::Select);
            assert!(Own::is_selected(&app.session));
            let count = |app: &IclpApp| {
                let circuit = iclp_schematic::laid_out(app.session.library(), main, &app.tech);
                circuit.transistors.len()
            };
            assert_eq!(count(app), 10);
            let (id, _) = app.session.selected_part().unwrap();
            let (lib, cell) = draw(app, serde_json::json!({ "stages": 7 })).unwrap();
            app.session.change_to(id, &lib, cell).unwrap();
            assert_eq!(count(app), 14);
            // The old one is gone, and the parts that both use are there once.
            let names: Vec<&str> = app
                .session
                .library()
                .cells()
                .map(|(_, c)| c.name())
                .collect();
            assert!(!names.contains(&"ring_oscillator_5"), "{names:?}");
            assert_eq!(
                names.iter().filter(|n| n.starts_with("not_gate")).count(),
                1
            );
            let why = draw(app, serde_json::json!({ "stages": 4 })).unwrap_err();
            assert!(why.contains("can't be 4"), "{why}");
        });
        assert!(script.contains("\nimport ring_oscillator\n"), "{script}");
        assert!(script.contains(", stages=7)"), "{script}");
    }

    #[test]
    fn a_generator_that_crashes_is_reported() {
        let Some(mut app) = with_python() else { return };
        let folder = std::env::temp_dir().join(format!("iclp-own-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let code = "import os, iclp\n@iclp.generator\ndef bad(cell, n=1):\n    os._exit(1)\n";
        std::fs::write(folder.join("bad_one.py"), code).unwrap();
        app.own.set_folder(Some(folder.clone()));
        let finder = &mut app.console.finder;
        let why = app.own.draw(finder, "bad_one.bad", serde_json::json!({}));
        std::fs::remove_dir_all(folder).unwrap();
        assert!(why.unwrap_err().contains("Python has stopped"));
    }

    fn collect_widget_rects(
        shape: &egui::epaint::Shape,
        panel: egui::Rect,
        rects: &mut Vec<egui::Rect>,
        texts: &mut Vec<(String, egui::Rect)>,
    ) {
        match shape {
            egui::epaint::Shape::Text(text) => {
                texts.push((text.galley.text().to_owned(), text.visual_bounding_rect()));
            }
            egui::epaint::Shape::Rect(rect) => {
                // Skip the toolbar panel background itself.
                if (rect.rect.width() - panel.width()).abs() > 2.0 {
                    rects.push(rect.rect);
                }
            }
            egui::epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    collect_widget_rects(s, panel, rects, texts);
                }
            }
            _ => {}
        }
    }

    fn toolbar_layout(
        app: &mut IclpApp,
        width: f32,
    ) -> (egui::Rect, Vec<egui::Rect>, Vec<(String, egui::Rect)>) {
        let ctx = egui::Context::default();
        let mut panel_rect = egui::Rect::NOTHING;
        let mut rects = Vec::new();
        let mut texts = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 800.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let mut commands = Vec::new();
                panel_rect = egui::Panel::top("toolbar")
                    .show(ui, |ui| app.toolbar(ui, &mut commands))
                    .response
                    .rect;
            });
            output.textures_delta.clear();
            rects.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect_widget_rects(&clipped.shape, panel_rect, &mut rects, &mut texts);
            }
        }
        (panel_rect, rects, texts)
    }

    #[test]
    fn toolbar_items_do_not_overlap_and_stay_within_narrow_windows() {
        let mut app = app();
        // Open Academy so its button paints a background rect we can check for overlap too.
        app.academy.open = true;
        let (wide_panel, _, wide_texts) = toolbar_layout(&mut app, 1600.0);
        let wide_academy = wide_texts
            .iter()
            .find(|(label, _)| label == "Academy")
            .unwrap()
            .1;
        assert!(
            wide_panel.height() < 35.0,
            "wide toolbar should stay one row: {wide_panel:?}"
        );
        assert!(
            wide_academy.max.x > 1500.0,
            "in a wide window Academy should stay at the right edge: {wide_academy:?}"
        );

        inside_every_window(&mut app, &["Academy"]);

        // The Program screen has a toolbar of its own, in front of the Academy button.
        let ctx = egui::Context::default();
        app.run(Command::ToggleProgram, &ctx);
        let (wide_panel, _, wide_texts) = toolbar_layout(&mut app, 1600.0);
        assert!(
            wide_panel.height() < 35.0,
            "a wide window should keep the program toolbar in one row: {wide_panel:?}"
        );
        let reached = ["Back to the Design", "Test My CPU", "Examples", "Academy"];
        for label in reached {
            assert!(
                wide_texts.iter().any(|(text, _)| text == label),
                "the program toolbar should have {label}: {wide_texts:?}"
            );
        }
        inside_every_window(&mut app, &reached);
    }

    /// Every button is inside the window, and on top of nothing, from a window
    /// that is just wide enough to a wide one, and the buttons named in `reached`
    /// can be reached at every width.
    fn inside_every_window(app: &mut IclpApp, reached: &[&str]) {
        let mut widths: Vec<f32> = (1024..=1340).step_by(4).map(|w| w as f32).collect();
        widths.extend([1400.0, 1600.0]);
        for width in widths {
            let (panel, rects, texts) = toolbar_layout(app, width);
            assert!(
                panel.max.x <= width + 0.5,
                "at width {width}, toolbar panel ({panel:?}) overflowed window"
            );
            for label in reached {
                assert!(
                    texts
                        .iter()
                        .any(|(text, rect)| text == label && rect.max.x <= width),
                    "at width {width}, {label:?} can't be reached: {texts:?}"
                );
            }
            for (label, rect) in &texts {
                assert!(
                    rect.min.x >= 0.0 && rect.max.x <= width,
                    "at width {width}, {label:?} ({rect:?}) extends outside [0..{width}]"
                );
            }
            for rect in &rects {
                assert!(
                    rect.min.x >= 0.0 && rect.max.x <= width,
                    "at width {width}, widget rect ({rect:?}) extends outside [0..{width}]"
                );
            }
            for i in 0..texts.len() {
                for j in (i + 1)..texts.len() {
                    let (a, ra) = &texts[i];
                    let (b, rb) = &texts[j];
                    assert!(
                        !ra.intersects(*rb),
                        "at width {width}, {a:?} ({ra:?}) overlaps {b:?} ({rb:?})"
                    );
                }
            }
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    let ra = rects[i];
                    let rb = rects[j];
                    // Ignore nested rects (e.g. a border or inner indicator inside the same widget).
                    if ra.contains_rect(rb) || rb.contains_rect(ra) {
                        continue;
                    }
                    assert!(
                        !ra.intersects(rb),
                        "at width {width}, widget rect {ra:?} overlaps {rb:?}"
                    );
                }
            }
        }
    }
}
