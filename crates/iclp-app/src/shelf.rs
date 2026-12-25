// SPDX-License-Identifier: GPL-2.0-or-later
//! My Library: the cells a person keeps to use in any design. Each is an
//! ordinary `.iclp` file in one folder, named after the cell.

use crate::academy;
use crate::checker::{FOLLOW_LIMIT, Key as CheckKey};
use crate::techs::Techs;
use eframe::egui::{self, RichText};
use iclp_db::{CellId, Library};
use iclp_edit::{Copied, EditSession};
use iclp_io::native;
use iclp_tech::Technology;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

/// The longest name a cell can be kept under.
const LONGEST: usize = 60;

/// A cell that was kept.
struct Kept {
    name: String,
    path: PathBuf,
    library: Arc<Library>,
    cell: CellId,
    fits: Fits,
    /// Size and number of transistors, in words.
    about: String,
}

/// What a cell needs from a design to be used in it: the technology that its own
/// one builds on in the end, the size of a lambda, and the database units.
type Fits = (String, Option<i64>, u32);

/// Which cell to place.
#[derive(Debug, Clone, PartialEq)]
enum Chosen {
    Own(CellId),
    Kept(String),
}

#[derive(Default)]
pub struct Shelf {
    /// Where the cells are. `None` means nothing can be kept.
    folder: Option<PathBuf>,
    /// Where to look for the technologies of the cells.
    techs: Techs,
    /// What cells have to be like for the open design.
    design: Fits,
    kept: Vec<Kept>,
    /// Files that couldn't be read, and why.
    unreadable: Vec<String>,
    chosen: Option<Chosen>,
    /// Asking whether to remove the chosen cell.
    removing: bool,
    /// Goes up when the folder has been read again.
    reads: u64,
    /// Cells of the design that differ from the kept ones of the same name, and
    /// the state of both when they were compared.
    outdated: Option<((CheckKey, u64), Vec<CellId>)>,
    /// Whether the open cell is kept under a name, and when that was looked up.
    holds: Option<((CheckKey, u64), String, bool)>,
}

/// What the user asked for.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// Keep the open cell.
    Keep,
    /// Open the file of a kept cell.
    Open(PathBuf),
}

/// The folder for kept cells, next to the learner's progress.
pub fn folder() -> Option<PathBuf> {
    academy::data_folder().map(|f| f.join("my-library"))
}

/// Why a cell can't be kept under this name, if it can't. The name becomes the
/// name of a file, so it must be one on every kind of computer.
fn problem_with(name: &str) -> Option<&'static str> {
    let device = |n: &str| {
        let n = n.to_ascii_lowercase();
        let port = n.strip_prefix("com").or_else(|| n.strip_prefix("lpt"));
        matches!(n.as_str(), "con" | "prn" | "aux" | "nul")
            || port.is_some_and(|p| p.len() == 1 && p.chars().all(|c| c.is_ascii_digit()))
    };
    if name.is_empty() {
        Some("Give it a name.")
    } else if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        Some("Use only letters without accents, digits and underscores.")
    } else if name.len() > LONGEST {
        Some("That's too long.")
    } else if device(name) {
        Some("Windows keeps that name for itself. Choose another.")
    } else {
        None
    }
}

/// The nearest usable name.
fn clean(name: &str) -> String {
    let ok = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let name: String = name.trim().chars().take(LONGEST).map(ok).collect();
    if problem_with(&name).is_some() {
        "my_cell".into()
    } else {
        name
    }
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// The size of a cell and how many transistors it has, in words.
fn about(lib: &Library, cell: CellId, tech: &Technology) -> String {
    let Some(b) = lib.bbox(cell) else {
        let drawn = lib.cell(cell).is_some_and(|c| c.schematic().is_some());
        return if drawn { "schematic only" } else { "empty" }.into();
    };
    let um = |v| v as f64 / f64::from(lib.dbu_per_micron());
    let size = format!("{} × {} µm", um(b.width()), um(b.height()));
    if lib.flat_shape_count(cell) > FOLLOW_LIMIT as u64 {
        return size;
    }
    let n = iclp_extract::circuit(lib, cell, tech).transistors.len();
    format!("{}, {size}", plural(n, "transistor"))
}

impl Shelf {
    /// The open design is for this technology.
    pub fn set_technology(&mut self, tech: &Technology) {
        self.design = needs(tech);
        self.reads += 1;
    }

    /// Keeps cells in `folder` from now on.
    pub fn set_folder(&mut self, folder: Option<PathBuf>, techs: Techs) {
        self.folder = folder;
        self.techs = techs;
        self.read();
    }

    /// Whether there is anywhere to keep cells.
    pub fn is_ready(&self) -> bool {
        self.folder.is_some()
    }

    /// Reads the folder. Cells can be added to it, changed and taken away
    /// outside ICLP too.
    pub fn read(&mut self) {
        self.kept.clear();
        self.unreadable.clear();
        self.reads += 1;
        self.removing = false;
        let Some(folder) = &self.folder else { return };
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            // It is made when the first cell is kept.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => {
                self.unreadable.push(format!("{}: {e}", folder.display()));
                return;
            }
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| Some(e.ok()?.path())).collect();
        paths.retain(|p| p.extension().is_some_and(|e| e == "iclp"));
        paths.sort();
        for path in paths {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let name = name.into_owned();
            let library = match native::load(&path) {
                Ok(loaded) => loaded.library,
                Err(e) => {
                    self.unreadable.push(format!("{name}: {e}"));
                    continue;
                }
            };
            let cell = library
                .find_cell(&name)
                .or_else(|| library.top_cells().first().copied());
            let Some(cell) = cell else {
                self.unreadable.push(format!("{name}: it has no cells"));
                continue;
            };
            let tech = self.techs.for_design(&library, None).tech;
            self.kept.push(Kept {
                about: about(&library, cell, &tech),
                fits: needs(&tech),
                name,
                path,
                library: Arc::new(library),
                cell,
            });
        }
    }

    /// The cells that can go into the open one: first those of the design, then
    /// those in My Library that it doesn't have yet.
    pub fn choices(&self, session: &EditSession) -> Vec<(String, Copied)> {
        let own = own_cells(session).into_iter().filter(|c| c.2);
        let mut out: Vec<(String, Copied)> = own
            .map(|(cell, name, _)| (name, Copied { from: None, cell }))
            .collect();
        let lib = session.library();
        for k in self.kept.iter().filter(|k| k.fits == self.design) {
            if lib.find_cell(&k.name).is_none() {
                let from = Some(k.library.clone());
                out.push((k.name.clone(), Copied { from, cell: k.cell }));
            }
        }
        out
    }

    fn find(&self, name: &str) -> Option<&Kept> {
        self.kept.iter().find(|k| k.name == name)
    }

    /// Keeps a cell, in place of one that has its name.
    fn keep(&mut self, lib: &Library, cell: CellId, name: &str) -> Result<(), String> {
        let folder = self.folder.clone().ok_or("There is nowhere to keep it.")?;
        let copy = lib.extract(cell, name).map_err(|e| match e {
            iclp_db::EditError::DuplicateCellName(_) => {
                format!("There is already a cell called {name} inside this one. Choose another.")
            }
            e => e.to_string(),
        })?;
        let path = folder.join(format!("{name}.iclp"));
        std::fs::create_dir_all(&folder)
            .map_err(iclp_io::Error::from)
            .and_then(|()| native::save(&copy, &path))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.read();
        Ok(())
    }

    /// Whether this very cell is kept under `name`.
    pub fn holds(&mut self, name: &str, session: &EditSession, key: CheckKey) -> bool {
        let state = (key, self.reads);
        match &self.holds {
            Some((s, n, held)) if *s == state && n == name => *held,
            _ => {
                let held = self
                    .find(name)
                    .is_some_and(|k| session.library().same_cell(key.cell, &k.library, k.cell));
                self.holds = Some((state, name.to_owned(), held));
                held
            }
        }
    }

    /// Keeps the open cell under `name` if that needs no questions. Otherwise,
    /// gives the window that asks them.
    pub fn keep_or_ask(&mut self, name: &str, session: &EditSession) -> Option<Window> {
        let (lib, cell) = (session.library(), session.cell());
        if self.find(name).is_none() && self.keep(lib, cell, name).is_ok() {
            return None;
        }
        Some(Window::new(name))
    }

    fn outdated(&mut self, session: &EditSession, key: CheckKey) -> &[CellId] {
        let state = (key, self.reads);
        if self.outdated.as_ref().is_none_or(|(s, _)| *s != state) {
            let lib = session.library();
            let differs = |k: &Kept| {
                let own = lib.find_cell(&k.name)?;
                let fits = k.fits == self.design && !lib.same_cell(own, &k.library, k.cell);
                fits.then_some(own)
            };
            let cells = self.kept.iter().filter_map(differs).collect();
            self.outdated = Some((state, cells));
        }
        self.outdated.as_ref().map_or(&[], |(_, cells)| cells)
    }

    /// The list of cells to place, from the design and from My Library.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        key: CheckKey,
    ) -> Option<Action> {
        let mut action = None;
        let outdated = self.outdated(session, key).to_vec();
        let own = own_cells(session);
        match &self.chosen {
            Some(Chosen::Own(id)) if !own.iter().any(|c| c.0 == *id && c.2) => self.chosen = None,
            Some(Chosen::Kept(name)) => {
                let usable = self.find(name).is_some_and(|k| k.fits == self.design);
                if !usable {
                    self.chosen = None;
                }
            }
            _ => {}
        }
        let before = self.chosen.clone();
        let mut update = None;

        ui.horizontal(|ui| {
            ui.strong("My Library");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button =
                    ui.add_enabled(self.folder.is_some(), egui::Button::new("Keep this cell…"));
                let tip = "Put a copy of the cell you're working on in My Library, to use in any \
                           design";
                if button.on_hover_text(tip).clicked() {
                    action = Some(Action::Keep);
                }
            });
        });
        if self.kept.is_empty() {
            ui.label(
                RichText::new("Cells you keep can be placed in any design. There are none yet.")
                    .weak(),
            );
        }
        let list = egui::ScrollArea::vertical()
            .id_salt("cells to place")
            .max_height(220.0)
            .auto_shrink([false, true]);
        list.show(ui, |ui| {
            for k in &self.kept {
                let usable = k.fits == self.design;
                ui.horizontal(|ui| {
                    let row = Chosen::Kept(k.name.clone());
                    let on = self.chosen.as_ref() == Some(&row);
                    let button = egui::Button::selectable(on, &k.name);
                    let button = ui
                        .add_enabled(usable, button)
                        .on_disabled_hover_text(format!(
                            "It was drawn for {}, and this design wasn't",
                            k.library.technology().unwrap_or("another technology")
                        ));
                    if button.clicked() {
                        self.chosen = Some(row);
                    }
                    ui.label(RichText::new(&k.about).small().weak());
                });
            }
            for problem in &self.unreadable {
                ui.label(RichText::new(format!("Could not read {problem}")).small());
            }
            if !own.is_empty() {
                ui.add_space(6.0);
                ui.strong("In this design");
            }
            for (id, name, usable) in &own {
                ui.horizontal(|ui| {
                    let row = Chosen::Own(*id);
                    let on = self.chosen.as_ref() == Some(&row);
                    let button = egui::Button::selectable(on, name);
                    let button = ui.add_enabled(*usable, button);
                    if button
                        .on_disabled_hover_text("A cell can't be placed inside itself")
                        .clicked()
                    {
                        self.chosen = Some(row);
                    }
                    if outdated.contains(id) {
                        let tip = "The one in My Library is different. This changes every copy in \
                               this design to be like it";
                        if ui.small_button("Update").on_hover_text(tip).clicked() {
                            update = Some((*id, name.clone()));
                        }
                    }
                });
            }
        });
        if self.chosen != before {
            self.removing = false;
        }

        ui.add_space(6.0);
        match self.chosen.clone() {
            None => {
                session.set_stamp(None);
                if !self.kept.is_empty() || own.iter().any(|c| c.2) {
                    ui.label("Choose a cell to place.");
                }
            }
            Some(Chosen::Own(cell)) => {
                session.set_cell_stamp(Copied { from: None, cell });
                ui.label("Click on the canvas to place it.");
            }
            Some(Chosen::Kept(name)) => {
                if let Some(k) = self.find(&name) {
                    session.set_cell_stamp(Copied {
                        from: Some(k.library.clone()),
                        cell: k.cell,
                    });
                    ui.label("Click on the canvas to place it.");
                    let path = k.path.clone();
                    if let Some(a) = self.kept_buttons(ui, &name, path) {
                        action = Some(a);
                    }
                }
            }
        }
        if let Some((id, name)) = update
            && let Some(k) = self.find(&name)
            && let Err(e) = session.update_cell(id, &k.library, k.cell)
        {
            session.say(&format!("Could not update {name}: {e}"));
        }
        action
    }

    fn kept_buttons(&mut self, ui: &mut egui::Ui, name: &str, path: PathBuf) -> Option<Action> {
        let mut action = None;
        if self.removing {
            ui.label(format!(
                "Remove {name} from My Library? Designs that use it keep their copies."
            ));
            ui.horizontal(|ui| {
                if ui.button("Remove it").clicked() {
                    let result = std::fs::remove_file(&path);
                    self.read();
                    if let Err(e) = result {
                        self.unreadable.push(format!("{name}: {e}"));
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.removing = false;
                }
            });
        } else {
            ui.horizontal(|ui| {
                let tip = "Open the kept cell to change it. Save puts it back in My Library";
                if ui.button("Open it").on_hover_text(tip).clicked() {
                    action = Some(Action::Open(path));
                }
                if ui.button("Remove…").clicked() {
                    self.removing = true;
                }
            });
        }
        action
    }
}

/// What a cell for this technology needs from a design.
fn needs(tech: &Technology) -> Fits {
    (tech.root.clone(), tech.lambda, tech.dbu_per_micron)
}

/// The cells people drew in the design, by name, and whether each can be placed
/// in the open one.
fn own_cells(session: &EditSession) -> Vec<(CellId, String, bool)> {
    let lib = session.library();
    let mut above = BTreeSet::from([session.cell()]);
    let mut look = vec![session.cell()];
    while let Some(c) = look.pop() {
        look.extend(lib.parents_of(c).into_iter().filter(|p| above.insert(*p)));
    }
    let drawn = lib.cells().filter(|(_, c)| c.generated().is_none());
    // The open design itself is no news.
    let mut own: Vec<_> = drawn
        .filter(|(id, _)| *id != session.open_cells()[0])
        .map(|(id, c)| (id, c.name().to_owned(), !above.contains(&id)))
        .collect();
    own.sort_by(|a, b| a.1.cmp(&b.1));
    own
}

/// The window that asks what to call a cell that is to be kept.
pub struct Window {
    name: String,
    fresh: bool,
    problem: Option<String>,
}

impl Window {
    /// `name` is a suggestion.
    pub fn new(name: &str) -> Self {
        Window {
            name: clean(name),
            fresh: true,
            problem: None,
        }
    }

    /// Shows the window. False once it can go. `broken` is how many design rule
    /// violations the cell has, if that is known.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        shelf: &mut Shelf,
        session: &mut EditSession,
        broken: Option<usize>,
    ) -> bool {
        let mut open = true;
        let mut go = false;
        let mut cancel = false;
        egui::Window::new("Keep in My Library")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 90.0])
            .show(ctx, |ui| {
                ui.label("What should it be called?");
                let text = ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("for example my_inv")
                        .desired_width(f32::INFINITY),
                );
                let name = self.name.trim();
                let taken = shelf
                    .kept
                    .iter()
                    .find(|k| k.name.eq_ignore_ascii_case(name));
                let clash = taken.filter(|k| k.name != name);
                let wrong = problem_with(name).map(str::to_owned).or_else(|| {
                    clash.map(|k| format!("There's already one called {}. Choose another.", k.name))
                });
                if text.changed() {
                    self.problem = None;
                }
                if std::mem::take(&mut self.fresh) {
                    text.request_focus();
                } else if text.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    // Writing over something takes a click.
                    if wrong.is_none() && taken.is_none() {
                        go = true;
                    } else {
                        text.request_focus();
                    }
                }
                if let Some(w) = wrong.as_ref().filter(|_| !name.is_empty()) {
                    ui.small(w);
                } else if let Some(k) = taken {
                    ui.small(format!(
                        "You already have a {name} ({}). This one takes its place.",
                        k.about
                    ));
                }
                match broken {
                    Some(0) => {}
                    Some(n) => {
                        ui.small(format!(
                            "The design check has found {} in it. You can keep it anyway.",
                            plural(n, "problem")
                        ));
                    }
                    None => {
                        ui.small("The design check hasn't looked at it yet.");
                    }
                }
                let cell = session.library().cell(session.cell());
                let in_schematic = |c: &iclp_db::Cell| {
                    let mut parts = c.schematic().into_iter().flat_map(|s| &s.parts);
                    parts.any(|p| matches!(p.symbol, iclp_db::Symbol::Pin(_)))
                };
                let has_pins =
                    |c: &iclp_db::Cell| c.labels().any(|(_, l)| l.pin) || in_schematic(c);
                if !cell.is_some_and(has_pins) {
                    ui.small("It has no named pins, so it's hard to tell where to connect it.");
                }
                if let Some(p) = &self.problem {
                    ui.colored_label(ui.visuals().error_fg_color, p);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let label = if taken.is_some() { "Replace" } else { "Keep" };
                    let button = egui::Button::new(label);
                    if ui.add_enabled(wrong.is_none(), button).clicked() {
                        go = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        if go {
            let name = self.name.trim().to_owned();
            match shelf.keep(session.library(), session.cell(), &name) {
                Ok(()) => {
                    session.say(&format!("{name} is in My Library"));
                    return false;
                }
                Err(e) => self.problem = Some(e),
            }
        }
        open && !cancel && !ctx.input(|i| i.key_pressed(egui::Key::Escape))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_edit::{Modifiers, Pointer, Tool};
    use iclp_geom::Rect;

    fn shelf(name: &str) -> Shelf {
        let folder = std::env::temp_dir().join(format!("iclp-shelf-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut shelf = Shelf::default();
        shelf.set_folder(Some(folder), Techs::default());
        shelf.set_technology(&iclp_tech::bundled("iclp-edu").unwrap());
        shelf
    }

    fn drawing(width: i64) -> EditSession {
        let lib = Library::new("t", 1000).with_technology("iclp-edu");
        let mut s = EditSession::open(lib, "metal1");
        s.replace_all("draw", &[("metal1".into(), Rect::new(0, 0, width, 400))]);
        s
    }

    fn key(s: &EditSession) -> CheckKey {
        CheckKey {
            design: 1,
            revision: s.revision(),
            cell: s.cell(),
        }
    }

    #[test]
    fn kept_cells_come_back_and_can_be_replaced() {
        let mut shelf = shelf("keep");
        let s = drawing(400);
        assert!(!shelf.holds("my_bar", &s, key(&s)));
        assert!(shelf.keep_or_ask("my_bar", &s).is_none(), "no questions");
        assert!(shelf.holds("my_bar", &s, key(&s)));

        let mut again = Shelf::default();
        again.set_folder(shelf.folder.clone(), Techs::default());
        assert_eq!(again.kept.len(), 1);
        assert_eq!(again.kept[0].about, "0 transistors, 0.4 × 0.4 µm");

        // Another one with that name isn't written over without asking.
        let wider = drawing(800);
        assert!(again.keep_or_ask("my_bar", &wider).is_some());
        assert!(!again.holds("my_bar", &wider, key(&wider)));
        again.keep(wider.library(), wider.cell(), "my_bar").unwrap();
        assert!(again.holds("my_bar", &wider, key(&wider)));
        assert_eq!(again.kept.len(), 1);
    }

    #[test]
    fn a_design_is_told_when_the_kept_cell_has_changed() {
        let mut shelf = shelf("update");
        let bar = drawing(400);
        shelf.keep(bar.library(), bar.cell(), "bar").unwrap();
        let mut s = drawing(5000);
        s.set_tool(Tool::Place);
        s.set_cell_stamp(Copied {
            from: Some(shelf.kept[0].library.clone()),
            cell: shelf.kept[0].cell,
        });
        s.pointer(Pointer::Up, [0.0, 1000.0], Modifiers::NONE);
        assert_eq!(own_cells(&s).len(), 1);
        assert!(shelf.outdated(&s, key(&s)).is_empty());

        let wider = drawing(800);
        shelf.keep(wider.library(), wider.cell(), "bar").unwrap();
        let old = shelf.outdated(&s, key(&s)).to_vec();
        assert_eq!(old, [s.library().find_cell("bar").unwrap()]);
        let k = &shelf.kept[0];
        s.update_cell(old[0], &k.library, k.cell).unwrap();
        assert!(shelf.outdated(&s, key(&s)).is_empty());
    }

    #[test]
    fn files_that_cannot_be_read_are_reported_and_left_alone() {
        let mut shelf = shelf("broken");
        let bar = drawing(400);
        shelf.keep(bar.library(), bar.cell(), "bar").unwrap();
        let folder = shelf.folder.clone().unwrap();
        std::fs::write(folder.join("odd.iclp"), "not a design").unwrap();
        std::fs::write(folder.join("notes.txt"), "mine").unwrap();
        shelf.read();
        assert_eq!(shelf.kept.len(), 1);
        assert_eq!(shelf.unreadable.len(), 1);
        assert!(folder.join("odd.iclp").exists());
    }

    #[test]
    fn names_work_as_file_names_everywhere() {
        for good in ["my_inv", "nand2", "comet", "COM", "x"] {
            assert_eq!(problem_with(good), None, "{good}");
        }
        let long = "a".repeat(LONGEST + 1);
        for bad in ["", "a b", "../x", "é", "CON", "com1", "a.b", &long] {
            assert!(problem_with(bad).is_some(), "{bad}");
        }
        assert_eq!(clean("C06.3 Draw an inverter"), "C06_3_Draw_an_inverter");
        assert_eq!(clean("nul"), "my_cell");
    }

    #[test]
    fn a_cell_cannot_take_the_name_of_one_inside_it() {
        let mut shelf = shelf("inside");
        let bar = drawing(400);
        shelf.keep(bar.library(), bar.cell(), "bar").unwrap();
        let mut s = drawing(5000);
        s.set_tool(Tool::Place);
        s.set_cell_stamp(Copied {
            from: Some(shelf.kept[0].library.clone()),
            cell: shelf.kept[0].cell,
        });
        s.pointer(Pointer::Up, [0.0, 1000.0], Modifiers::NONE);
        let e = shelf.keep(s.library(), s.cell(), "bar").unwrap_err();
        assert!(e.contains("inside this one"), "{e}");
        assert!(shelf.holds("bar", &bar, key(&bar)), "still the old one");
    }
}
