// SPDX-License-Identifier: GPL-2.0-or-later
//! The Academy panel: the list of lessons, the lesson being followed, and
//! the learner's progress.

use crate::app::TEACHING;
use crate::checker::Key;
use crate::rules::TaskForm;
use eframe::egui::{self, Color32, RichText, TextFormat, text::LayoutJob};
use iclp_academy::markdown::{self, Block, Span, Style};
use iclp_academy::{Fault, Layout, Lesson, Marks, Player, Progress, StepKind};
use iclp_edit::EditSession;
use iclp_tech::Technology;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

/// The Academy's state.
pub struct Academy {
    pub lessons: Vec<Lesson>,
    /// How many rules the teaching process has.
    rules: usize,
    /// The panel is showing.
    pub open: bool,
    /// Greet someone who has just installed ICLP.
    pub welcome: bool,
    /// The lesson being followed.
    pub player: Option<Player>,
    /// The state of the design that was last marked.
    pub marked: Option<Key>,
    /// A large design that is being marked, and where the result will arrive.
    pub marking: Option<(Key, Receiver<Marks>)>,
    /// Where the current lesson is in the list.
    current: usize,
    hint: bool,
    /// What is typed in a number step, and whether it can be read.
    typed: String,
    unreadable: bool,
    /// Why what was typed isn't an instruction.
    complaint: String,
    /// The form in a step with a rule to write.
    form: Option<TaskForm>,
    /// Whether the learner's cell is in My Library, in a step that is about
    /// keeping it.
    pub kept: Option<bool>,
    progress: Progress,
    /// Where progress is kept. `None` means it isn't.
    file: Option<PathBuf>,
}

/// What the learner did in the panel.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Start a lesson (its place in the list) at a step.
    Start(usize, usize),
    /// Leave the lesson for the list.
    ShowList,
    /// Hide the panel.
    Close,
    Next,
    Back,
    Answer(usize),
    /// Put the model answer on the canvas.
    ShowMe,
    /// Keep the cell in My Library, under this name.
    Keep(String),
}

/// The folder for everything ICLP remembers about a person, in the usual place
/// for each operating system.
pub fn data_folder() -> Option<PathBuf> {
    let env = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
    };
    base.map(|b| b.join("iclp"))
}

/// The file that keeps the learner's progress.
pub fn progress_file() -> Option<PathBuf> {
    data_folder().map(|f| f.join("academy.toml"))
}

impl Academy {
    pub fn new() -> Self {
        Academy {
            lessons: iclp_academy::bundled(),
            rules: iclp_tech::bundled(TEACHING).map_or(0, |t| t.rules.len()),
            open: false,
            welcome: false,
            player: None,
            marked: None,
            marking: None,
            current: 0,
            hint: false,
            typed: String::new(),
            unreadable: false,
            complaint: String::new(),
            form: None,
            kept: None,
            progress: Progress::default(),
            file: None,
        }
    }

    /// Reads progress and keeps it in `file` from now on. Returns false if
    /// there was none yet. A file that can't be read is left as it is.
    pub fn load_progress(&mut self, file: Option<PathBuf>) -> Result<bool, String> {
        let Some(path) = file else { return Ok(true) };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.file = Some(path);
                return Ok(false);
            }
            Err(e) => return Err(unreadable(&path, &e.to_string())),
        };
        self.progress = Progress::from_text(&text).map_err(|e| unreadable(&path, &e))?;
        self.file = Some(path);
        Ok(true)
    }

    pub fn save_progress(&mut self) -> Result<(), String> {
        let Some(path) = self.file.clone() else {
            return Ok(());
        };
        // Write a new file and swap it in, so a crash can't leave half of one.
        let draft = path.with_extension("toml.new");
        let result = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&draft, self.progress.to_text()))
            .and_then(|()| std::fs::rename(&draft, &path));
        result.map_err(|e| {
            let message = format!(
                "{}: {e}. You can carry on, but this session won't be remembered.",
                path.display()
            );
            // Say it once, not after every step.
            self.file = None;
            message
        })
    }

    /// The place of a lesson in the list, by id.
    pub fn find(&self, id: &str) -> Option<usize> {
        self.lessons
            .iter()
            .position(|l| l.id.eq_ignore_ascii_case(id))
    }

    pub fn enter_lesson(&mut self, index: usize, player: Player) {
        self.progress.reach(player.lesson(), player.step());
        self.current = index;
        self.player = Some(player);
        self.fresh_step();
        self.open = true;
    }

    /// Whether transistors can be made with the generator while the Academy is
    /// open. Until the lesson about it, learners draw their own.
    pub fn can_generate(&self) -> bool {
        let taught = |l: &&Lesson| l.has_generator(l.steps.len());
        let mut lessons = self.lessons.iter().filter(taught);
        lessons.any(|l| self.progress.has_finished(l))
            || self.player.as_ref().is_some_and(|p| {
                p.lesson().has_generator(p.step()) || p.lesson().has_cells(p.step())
            })
    }

    pub fn leave_lesson(&mut self) {
        self.player = None;
        self.marked = None;
        self.marking = None;
    }

    fn fresh_step(&mut self) {
        self.marked = None;
        self.marking = None;
        self.hint = false;
        self.typed.clear();
        self.unreadable = false;
        self.complaint.clear();
        self.form = None;
    }

    /// Fills in a rule that the step asks for, and tests it. Returns false if
    /// the step has none.
    pub fn solve_rule(&mut self, tech: &Technology) -> bool {
        let Some(player) = &mut self.player else {
            return false;
        };
        let Some(task) = player.task().cloned() else {
            return false;
        };
        let form = self.form.get_or_insert_with(|| TaskForm::new(&task, tech));
        player.test_rule(form.solve(&task), tech);
        true
    }

    /// Goes on. Returns the layout the step starts with, if it has one.
    pub fn next_step(&mut self) -> Option<Layout> {
        let player = self.player.as_mut()?;
        let layout = player.next_step();
        self.progress.reach(player.lesson(), player.step());
        self.fresh_step();
        layout
    }

    pub fn previous_step(&mut self) -> Option<Layout> {
        self.fresh_step();
        self.player.as_mut()?.previous_step()
    }

    /// Writes a rule in the mistake journal once it is broken and fixed.
    pub fn note_rule_met(&mut self, tech: &Technology) {
        if let Some(p) = &self.player
            && p.done()
            && let StepKind::Mistake { fault, .. } = &p.lesson().steps[p.step()].kind
            && let Fault::Rule(rule) = fault
        {
            let id = &tech.rules[*rule].id;
            // Rules of another process can have the same names.
            self.progress.rules_met.insert(match tech.name == TEACHING {
                true => id.clone(),
                false => format!("{}: {id}", tech.name),
            });
        }
    }

    #[cfg(test)]
    pub fn finish(&mut self, id: &str) {
        let lesson = self.find(id).unwrap();
        self.progress.finish(&self.lessons[lesson]);
    }

    #[cfg(test)]
    pub fn progress(&self) -> &Progress {
        &self.progress
    }
}

fn unreadable(path: &std::path::Path, why: &str) -> String {
    format!(
        "{} could not be read ({why}). ICLP won't change that file, and won't remember what you \
         do in this session.",
        path.display()
    )
}

/// Shows the panel: the lesson if one is under way, otherwise the list.
pub fn show(
    ui: &mut egui::Ui,
    academy: &mut Academy,
    tech: &Technology,
    session: &EditSession,
) -> Option<Action> {
    if academy.player.is_some() {
        lesson(ui, academy, tech, session)
    } else {
        list(ui, academy)
    }
}

fn good(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(110, 200, 120)
    } else {
        Color32::from_rgb(20, 120, 50)
    }
}

/// For what is new, such as a lesson that was updated.
fn news(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(240, 180, 80)
    } else {
        Color32::from_rgb(150, 85, 0)
    }
}

fn list(ui: &mut egui::Ui, academy: &Academy) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.heading("Academy");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Close").clicked() {
                action = Some(Action::Close);
            }
        });
    });
    ui.label(RichText::new("Learn chip design by doing it.").weak());
    let progress = &academy.progress;
    let finished = academy
        .lessons
        .iter()
        .filter(|l| progress.has_finished(l))
        .count();
    ui.add_space(6.0);
    ui.label(format!(
        "{finished} of {} lessons finished",
        academy.lessons.len()
    ));
    let met = progress.rules_met.iter().map(String::as_str);
    let (real, met): (Vec<&str>, Vec<&str>) = met.partition(|id| id.contains(": "));
    if !met.is_empty() {
        ui.label(format!(
            "You've broken and fixed {} of the {} design rules",
            met.len(),
            academy.rules
        ))
        .on_hover_text(met.join("\n"));
    }
    if !real.is_empty() {
        ui.label(match real.len() {
            1 => "And one rule of a real process".to_owned(),
            n => format!("And {n} rules of a real process"),
        })
        .on_hover_text(real.join("\n"));
    }
    // The first lesson not finished yet is the one to do next.
    let next = academy
        .lessons
        .iter()
        .position(|l| !progress.has_finished(l));
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            let mut module = "";
            for (i, l) in academy.lessons.iter().enumerate() {
                if module != l.module {
                    module = &l.module;
                    ui.add_space(10.0);
                    ui.strong(module);
                }
                let done = progress.has_finished(l);
                let step = progress.resume(l);
                let updated = progress.updated(l);
                let note = match step {
                    Some(s) => format!("carry on at step {} of {}", s + 1, l.steps.len()),
                    None if done && updated => "finished, updated".into(),
                    None if done => "finished".into(),
                    None if updated => format!("updated, {} min", l.minutes),
                    None => format!("{} min", l.minutes),
                };
                let mut text = LayoutJob::default();
                let font = egui::TextStyle::Body.resolve(ui.style());
                let v = ui.visuals();
                for (part, color) in [
                    (format!("{}  ", l.id), v.weak_text_color()),
                    (l.title.clone(), v.strong_text_color()),
                    (
                        format!("  {note}"),
                        match (updated && step.is_none(), done) {
                            (true, _) => news(ui),
                            (false, true) => good(ui),
                            (false, false) => v.weak_text_color(),
                        },
                    ),
                ] {
                    text.append(&part, 0.0, TextFormat::simple(font.clone(), color));
                }
                let button = egui::Button::selectable(next == Some(i), text)
                    .wrap()
                    .min_size(egui::vec2(ui.available_width(), 0.0));
                let mut button = ui.add(button);
                if updated {
                    button = button.on_hover_text(match done {
                        true => {
                            "This lesson has changed since you finished it. It still counts as \
                             finished, but it's worth another look."
                        }
                        false => {
                            "This lesson has changed since you were in the middle of it, so it \
                             begins at the first step."
                        }
                    });
                }
                if button.clicked() {
                    action = Some(Action::Start(i, step.unwrap_or(0)));
                }
            }
        });
    action
}

fn lesson(
    ui: &mut egui::Ui,
    academy: &mut Academy,
    tech: &Technology,
    session: &EditSession,
) -> Option<Action> {
    let mut action = None;
    let mut form = academy.form.take();
    let mut test = false;
    let player = academy.player.as_ref()?;
    if form.is_none() {
        form = player.task().map(|task| TaskForm::new(task, tech));
    }
    let lesson = player.lesson();
    let step = &lesson.steps[player.step()];

    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} {}", lesson.id, lesson.title)).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("All lessons").clicked() {
                action = Some(Action::ShowList);
            }
        });
    });
    ui.add(
        egui::ProgressBar::new(
            (player.step() + usize::from(player.done())) as f32 / lesson.steps.len() as f32,
        )
        .desired_height(4.0),
    );

    // The buttons stay in place while the text scrolls.
    let mut finish = false;
    egui::Panel::bottom("lesson buttons").show(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if player.step() > 0 && ui.button("Back").clicked() {
                action = Some(Action::Back);
            }
            ui.label(
                RichText::new(format!(
                    "Step {} of {}",
                    player.step() + 1,
                    lesson.steps.len()
                ))
                .weak(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if player.is_last() {
                    "Finish lesson"
                } else {
                    "Continue"
                };
                let mut button = egui::Button::new(label);
                if player.done() {
                    button = button.fill(ui.visuals().selection.bg_fill);
                }
                if ui
                    .add_enabled(player.done(), button)
                    .on_disabled_hover_text("Finish this step first.")
                    .clicked()
                {
                    if player.is_last() {
                        finish = true;
                    } else {
                        action = Some(Action::Next);
                    }
                }
            });
        });
    });

    let mut hint = academy.hint;
    let mut typed = std::mem::take(&mut academy.typed);
    let mut entered = false;
    let unreadable = academy.unreadable;
    egui::ScrollArea::vertical()
        .id_salt((&lesson.id, player.step(), player.mistake_made()))
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.add_space(6.0);
            ui.heading(&step.title);
            match &step.kind {
                StepKind::Mistake { after, .. } if player.mistake_made() => text(ui, after),
                _ => text(ui, &step.text),
            }
            if let StepKind::Quiz { choices } = &step.kind {
                ui.add_space(4.0);
                for (i, c) in choices.iter().enumerate() {
                    let chosen = player.answer() == Some(i);
                    let button = egui::Button::selectable(chosen, &c.text)
                        .wrap()
                        .frame_when_inactive(true)
                        .min_size(egui::vec2(ui.available_width(), 28.0));
                    if ui.add(button).clicked() {
                        action = Some(Action::Answer(i));
                    }
                    if chosen {
                        ui.indent("reply", |ui| {
                            if !c.right {
                                ui.strong("Not quite. Have another go.");
                            }
                            text(ui, &c.reply);
                        });
                    }
                }
            }
            if let StepKind::Number { unit, reply, .. } = &step.kind {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut typed)
                            .desired_width(110.0)
                            .hint_text("Your answer"),
                    );
                    ui.label(unit);
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    entered = ui.button("Check").clicked() || enter;
                });
                ui.add_space(4.0);
                if player.done() {
                    text(ui, reply);
                } else if unreadable {
                    ui.label("Type a number, without its unit.");
                } else if player.wrong() {
                    ui.strong("Not quite. Have another go.");
                }
            }
            if let StepKind::Decode { reply, .. } = &step.kind {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut typed)
                            .code_editor()
                            .desired_width(190.0)
                            .hint_text("The instruction"),
                    );
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    entered = ui.button("Check").clicked() || enter;
                });
                ui.add_space(4.0);
                if player.done() {
                    text(ui, reply);
                } else if !academy.complaint.is_empty() {
                    ui.add(egui::Label::new(&academy.complaint).wrap());
                } else if player.wrong() {
                    ui.strong("Not quite. Have another go.");
                }
            }
            if let StepKind::Encode { reply, .. } = &step.kind
                && player.done()
            {
                text(ui, reply);
            }
            if let Some(form) = &mut form {
                test = form.show(ui, player, tech, session);
            }
            if !player.goals().is_empty() {
                ui.add_space(8.0);
                for g in player.goals() {
                    ui.horizontal(|ui| {
                        // A tick box that only shows, so nobody has to rely on colour.
                        ui.add_enabled_ui(false, |ui| ui.checkbox(&mut g.met.clone(), ""));
                        let label = RichText::new(&g.text);
                        ui.add(
                            egui::Label::new(if g.met { label.color(good(ui)) } else { label })
                                .wrap(),
                        );
                    });
                    if let Some(trouble) = &g.trouble {
                        ui.indent("trouble", |ui| {
                            ui.add(egui::Label::new(RichText::new(trouble).weak()).wrap())
                        });
                    }
                }
            }
            if academy.marking.is_some() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking your work\u{2026}");
                });
            } else if player.done() && !player.goals().is_empty() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Well done! Press Continue when you're ready.").color(good(ui)),
                );
            } else if let Some(h) = player.hint().filter(|_| !player.done()) {
                ui.add_space(8.0);
                if hint {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        text(ui, h);
                        // Working out a number is the whole point, so the
                        // hint has to do.
                        if !matches!(step.kind, StepKind::Number { .. } | StepKind::Decode { .. })
                            && ui.button("Do it for me").clicked()
                        {
                            action = Some(Action::ShowMe);
                        }
                    });
                } else if ui.button("I'm stuck").clicked() {
                    hint = true;
                }
            }
            if let (Some(name), Some(kept)) = (&step.keep, academy.kept)
                && player.done()
            {
                ui.add_space(8.0);
                if kept {
                    ui.label(RichText::new(format!("{name} is in My Library.")).color(good(ui)));
                } else {
                    let button = ui.button(format!("Keep it in My Library as {name}"));
                    let tip = "Then you can place it in any design, with the Place tool";
                    if button.on_hover_text(tip).clicked() {
                        action = Some(Action::Keep(name.clone()));
                    }
                }
            }
            if player.is_last() && player.done() && !lesson.cpu.is_empty() {
                ui.add_space(10.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new("Where this goes in the CPU").weak());
                    text(ui, &lesson.cpu);
                });
            }
        });
    academy.hint = hint;
    academy.typed = typed;
    if test && let (Some(p), Some(form)) = (&mut academy.player, &form) {
        p.test_rule(&form.written, tech);
    }
    academy.form = form;
    if entered && let Some(p) = &mut academy.player {
        if matches!(p.lesson().steps[p.step()].kind, StepKind::Decode { .. }) {
            let result = p.enter_instruction(&academy.typed);
            academy.complaint = result.err().unwrap_or_default();
        } else {
            academy.unreadable = p.enter_number(&academy.typed).is_none();
        }
    }
    if finish {
        academy.progress.finish(&academy.lessons[academy.current]);
        // Straight on to the next lesson, or back to the list after the last.
        let next = academy.current + 1;
        action = Some(if next < academy.lessons.len() {
            Action::Start(next, 0)
        } else {
            Action::ShowList
        });
    }
    action
}

/// Shows lesson text.
pub fn text(ui: &mut egui::Ui, source: &str) {
    for block in markdown::parse(source) {
        ui.add_space(4.0);
        match block {
            Block::Paragraph(s) => {
                ui.label(job(ui, &s, 1.0));
            }
            Block::Heading(s) => {
                ui.add_space(4.0);
                ui.label(job(ui, &s, 1.2));
            }
            Block::Item(marker, s) => {
                ui.horizontal_top(|ui| {
                    ui.add_space(6.0);
                    ui.label(marker);
                    ui.add(egui::Label::new(job(ui, &s, 1.0)).wrap());
                });
            }
            Block::Note(s) => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(job(ui, &s, 1.0));
                });
            }
            Block::Code(s) => {
                egui::Frame::group(ui.style())
                    .fill(ui.visuals().extreme_bg_color)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let color = ui.visuals().strong_text_color();
                        let text = egui::RichText::new(s).monospace().color(color);
                        ui.add(egui::Label::new(text).wrap());
                    });
            }
        }
    }
}

fn job(ui: &egui::Ui, spans: &[Span], size: f32) -> LayoutJob {
    let v = ui.visuals();
    let body = egui::TextStyle::Body.resolve(ui.style());
    // Lessons are read rather than glanced at, so the text is larger and
    // clearer than labels, with bold still standing out.
    let plain = if size > 1.0 {
        v.strong_text_color()
    } else {
        v.text_color().lerp_to_gamma(v.strong_text_color(), 0.5)
    };
    let mut out = LayoutJob::default();
    for span in spans {
        let mut font = body.clone();
        font.size *= size * 1.12;
        let mut format = TextFormat::simple(font, plain);
        match span.style {
            Style::Plain => {}
            Style::Bold => format.color = v.strong_text_color(),
            Style::Italic => format.italics = true,
            Style::Code => {
                format.font_id.family = egui::FontFamily::Monospace;
                format.background = v.faint_bg_color;
            }
        }
        out.append(&span.text, 0.0, format);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_kept_between_runs_and_damaged_files_are_left_alone() {
        let dir = std::env::temp_dir().join(format!("iclp-academy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("new folder").join("academy.toml");

        let mut a = Academy::new();
        assert_eq!(a.load_progress(Some(file.clone())), Ok(false));
        let lesson = a.lessons[2].clone();
        a.enter_lesson(2, Player::new(lesson, 3));
        a.save_progress().unwrap();

        let mut b = Academy::new();
        assert_eq!(b.load_progress(Some(file.clone())), Ok(true));
        assert_eq!(b.progress().reached.get("A00.3"), Some(&3));

        std::fs::write(&file, "finished = oops").unwrap();
        let mut c = Academy::new();
        assert!(c.load_progress(Some(file.clone())).is_err());
        c.finish("A00.1");
        c.save_progress().unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "finished = oops");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The adder lessons were put in another order, and two came between them.
    #[test]
    fn a_lesson_that_moved_is_still_finished() {
        let mut a = Academy::new();
        a.progress = Progress::from_text(
            "finished = [\"D09.5\", \"D09.6\"]\nrules_met = []\n[reached]\n\"D09.7\" = 4\n",
        )
        .unwrap();
        let ticked: Vec<&str> = a
            .lessons
            .iter()
            .filter(|l| a.progress.has_finished(l))
            .map(|l| l.title.as_str())
            .collect();
        assert_eq!(ticked, ["An 8-bit adder", "32 bits and the carry"]);
        let moved = a.find("D09.9").unwrap();
        assert_eq!(a.progress.reached.get(&a.lessons[moved].key), Some(&4));
        // It has changed too, so the old step isn't the one to carry on at.
        assert_eq!(a.progress.resume(&a.lessons[moved]), None);
        assert!(a.progress.updated(&a.lessons[moved]));
        // Doing it again still counts for the same lesson.
        let lesson = a.lessons[moved].clone();
        a.enter_lesson(moved, Player::new(lesson, 2));
        assert_eq!(a.progress.reached.get("D09.7"), Some(&2));
    }

    #[test]
    fn the_panel_shows_the_list_and_every_step() {
        let ctx = egui::Context::default();
        let mut a = Academy::new();
        let session = EditSession::open(iclp_db::Library::new("t", 1000), "metal1");
        let draw = |a: &mut Academy| {
            let mut action = None;
            let name = a.player.as_ref().map(|p| p.lesson().technology.clone());
            let tech = iclp_tech::bundled(name.as_deref().unwrap_or(TEACHING)).unwrap();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                action = show(ui, a, &tech, &session);
            });
            output.textures_delta.clear();
            action
        };
        assert_eq!(draw(&mut a), None);
        for i in 0..a.lessons.len() {
            for step in 0..a.lessons[i].steps.len() {
                let lesson = a.lessons[i].clone();
                a.enter_lesson(i, Player::new(lesson, step));
                assert_eq!(draw(&mut a), None);
            }
        }
    }
}
