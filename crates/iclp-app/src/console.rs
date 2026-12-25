// SPDX-License-Identifier: GPL-2.0-or-later
//! The console: type Python, or run a script, on the design that is open.

use crate::academy::data_folder;
use crate::python::{Code, Message, Place, Program, Python};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{self, Color32, Key, Modifiers, RichText};
use iclp_edit::EditSession;
use iclp_geom::Rect;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

/// The most lines that stay on show.
const MOST_LINES: usize = 2000;
/// The longest line that is shown in full, in bytes.
const LONGEST: usize = 4000;
/// How many messages are taken in one frame, so that the app stays quick while a
/// script prints a lot.
const AT_ONCE: usize = 200;
/// The undo step for everything that one piece of code did.
pub const STEP: &str = "Run script";

/// Where the user gets Python.
const GET_PYTHON: &str = "https://www.python.org/downloads/";

#[derive(Default)]
enum Search {
    #[default]
    Unknown,
    Looking(Receiver<Option<Python>>),
    Missing,
    Found(Python),
}

/// Who said a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Voice {
    /// The user typed it.
    You,
    /// The code printed it.
    Out,
    /// It is about a mistake.
    Err,
    /// ICLP says it.
    Note,
}

/// The design that is open, and what is needed to run code on it.
pub struct Open<'a> {
    pub session: &'a mut EditSession,
    /// Changes when another design or technology is opened.
    pub design: u64,
    /// The name or the file of the technology.
    pub technology: String,
    /// The folder that the design is in.
    pub folder: PathBuf,
}

/// Which version of the design Python has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Version {
    design: u64,
    revision: u64,
}

struct Running {
    since: Instant,
    /// What it was given.
    version: Version,
}

#[derive(Default)]
pub struct Console {
    pub on: bool,
    search: Search,
    chosen: Option<PathBuf>,
    refused: Option<String>,
    program: Option<Program>,
    /// What Python has now. Nothing, if that isn't known.
    has: Option<Version>,
    running: Option<Running>,
    /// Waits until Python is found.
    waiting: Option<Code>,
    lines: VecDeque<(Voice, String)>,
    /// The last line isn't finished.
    unfinished: bool,
    input: String,
    /// What was typed before, and the place in it while looking back.
    typed: Vec<String>,
    back: Option<usize>,
    /// The script that was run last.
    pub script: Option<PathBuf>,
    /// What was typed after a key that has to be dealt with first.
    later: Vec<egui::Event>,
    /// The input should get the keyboard.
    focus: bool,
    /// Places that a script marked, and the design that they are in.
    shown: Option<(u64, Vec<Rect>)>,
    /// They are new, so they should come into view.
    pub look: bool,
}

/// The file that remembers where Python is, if the user had to say.
fn place_file() -> Option<PathBuf> {
    data_folder().map(|f| f.join("python.txt"))
}

impl Console {
    /// Uses this Python, and doesn't look for another.
    #[cfg(test)]
    pub fn with(python: Python) -> Self {
        Console {
            search: Search::Found(python),
            ..Console::default()
        }
    }

    pub fn open(&mut self) {
        self.on = true;
        self.focus = true;
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some() || self.waiting.is_some()
    }

    /// What a script marked in this design.
    pub fn shown(&self, design: u64) -> &[Rect] {
        match &self.shown {
            Some((d, places)) if *d == design => places,
            _ => &[],
        }
    }

    /// Everything on show, for tests.
    #[cfg(test)]
    pub fn text(&self) -> String {
        let lines: Vec<&str> = self.lines.iter().map(|(_, l)| &**l).collect();
        lines.join("\n")
    }

    /// Adds text to what is on show. It doesn't have to be whole lines.
    fn say(&mut self, voice: Voice, text: &str) {
        for part in text.split_inclusive('\n') {
            let (line, ends) = match part.strip_suffix('\n') {
                Some(line) => (line, true),
                None => (part, false),
            };
            let line = line.strip_suffix('\r').unwrap_or(line);
            match self.lines.back_mut() {
                Some((v, last)) if self.unfinished && *v == voice => {
                    if last.len() < LONGEST {
                        last.push_str(line);
                    }
                }
                _ => self.lines.push_back((voice, line.to_owned())),
            }
            if let Some((_, last)) = self.lines.back_mut()
                && last.len() > LONGEST
            {
                last.truncate(last.floor_char_boundary(LONGEST));
                last.push('…');
            }
            self.unfinished = !ends;
        }
        while self.lines.len() > MOST_LINES {
            self.lines.pop_front();
        }
    }

    fn note(&mut self, text: &str) {
        self.unfinished = false;
        self.say(Voice::Note, &format!("{text}\n"));
    }

    /// Looks for Python, unless that is done already.
    fn look_for_python(&mut self, ctx: &egui::Context) {
        if let Search::Unknown = self.search {
            let chosen = self.chosen.clone().or_else(|| {
                let text = std::fs::read_to_string(place_file()?).ok()?;
                Some(PathBuf::from(text.trim()))
            });
            let (send, found) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = send.send(Python::find(chosen.as_deref()));
                ctx.request_repaint();
            });
            self.search = Search::Looking(found);
        }
        if let Search::Looking(found) = &self.search {
            match found.try_recv() {
                Ok(Some(p)) => self.search = Search::Found(p),
                Ok(None) | Err(TryRecvError::Disconnected) => self.search = Search::Missing,
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    /// Lets the user say where Python is.
    fn choose(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Where is Python?")
            .pick_file();
        let Some(path) = picked else { return };
        match Python::at(&path) {
            Ok(python) => {
                // If it can't be remembered, it is only asked for again.
                if let Some(file) = place_file()
                    && let Some(folder) = file.parent()
                {
                    let _ = std::fs::create_dir_all(folder);
                    let _ = std::fs::write(file, python.path.to_string_lossy().as_bytes());
                }
                self.refused = None;
                self.chosen = Some(python.path.clone());
                self.search = Search::Found(python);
            }
            Err(e) => self.refused = Some(e),
        }
    }

    /// Runs code as soon as that is possible.
    pub fn run(&mut self, code: Code) {
        if self.is_running() {
            return;
        }
        self.on = true;
        self.unfinished = false;
        match &code {
            Code::Lines(text) => {
                for (i, line) in text.lines().enumerate() {
                    let mark = if i == 0 { ">>>" } else { "..." };
                    self.say(Voice::You, &format!("{mark} {line}\n"));
                }
            }
            Code::Script(path) => {
                self.say(Voice::You, &format!("Running {}\n", path.display()));
                self.script = Some(path.clone());
            }
        }
        self.waiting = Some(code);
    }

    /// Stops what is running. Python is started again for the next code.
    fn stop(&mut self) {
        self.waiting = None;
        if self.running.take().is_some() {
            self.program = None;
            self.has = None;
            self.note("Stopped. The design is as it was, and Python forgot its variables.");
        }
    }

    /// Goes on with whatever is going on. To be called in every frame.
    pub fn follow(&mut self, ctx: &egui::Context, open: Open<'_>) {
        if self.on || self.waiting.is_some() {
            self.look_for_python(ctx);
        }
        self.listen(ctx, &open.design, open.session);
        if self.running.is_none()
            && let Search::Found(python) = &self.search
            && let Some(code) = self.waiting.take()
        {
            let python = python.clone();
            if let Err(e) = self.begin(ctx, &python, &code, open) {
                self.program = None;
                self.has = None;
                self.unfinished = false;
                self.say(Voice::Err, &format!("{e}\n"));
            }
        }
    }

    fn begin(
        &mut self,
        ctx: &egui::Context,
        python: &Python,
        code: &Code,
        open: Open<'_>,
    ) -> Result<(), String> {
        let program = match &mut self.program {
            Some(p) => p,
            none => {
                let ctx = ctx.clone();
                self.has = None;
                none.insert(Program::start(python, move || ctx.request_repaint())?)
            }
        };
        let version = Version {
            design: open.design,
            revision: open.session.revision(),
        };
        let lib = open.session.library();
        let cell = lib.cell(open.session.cell()).map_or("", |c| c.name());
        let place = Place {
            design: (self.has != Some(version)).then_some(lib),
            new: self.has.is_none_or(|h| h.design != version.design),
            technology: open.technology,
            cell,
            folder: open.folder,
        };
        program.run(code, &place)?;
        self.has = Some(version);
        self.running = Some(Running {
            since: Instant::now(),
            version,
        });
        Ok(())
    }

    fn listen(&mut self, ctx: &egui::Context, design: &u64, session: &mut EditSession) {
        for _ in 0..AT_ONCE {
            let Some(message) = self.program.as_ref().and_then(Program::read) else {
                return;
            };
            match message {
                Message::Ready(version) => {
                    if self.lines.len() <= 1 {
                        let hello = format!("Python {version}. Try cell.check()");
                        self.lines.push_front((Voice::Note, hello));
                    }
                }
                Message::Out(text) => self.say(Voice::Out, &text),
                Message::Err(text) => self.say(Voice::Err, &text),
                Message::Show(places) => {
                    // Not if another design was opened meanwhile.
                    let of = self.running.as_ref().map(|r| r.version.design);
                    if let Some(of) = of {
                        self.look = !places.is_empty();
                        self.shown = Some((of, places));
                    }
                }
                Message::Done { changed, .. } => {
                    let Some(running) = self.running.take() else {
                        continue;
                    };
                    let now = Version {
                        design: *design,
                        revision: session.revision(),
                    };
                    self.unfinished = false;
                    if let Some(file) = changed {
                        self.take(&file, session, running.version == now);
                        self.has = (running.version == now).then(|| Version {
                            design: *design,
                            revision: session.revision(),
                        });
                    }
                }
                Message::Gone => {
                    self.program = None;
                    self.has = None;
                    self.unfinished = false;
                    if self.running.take().is_some() {
                        self.say(Voice::Err, "Python has stopped. The design is as it was.\n");
                    }
                    return;
                }
            }
        }
        // There is more.
        ctx.request_repaint();
    }

    /// Puts what the code made of the design in its place.
    fn take(&mut self, file: &std::path::Path, session: &mut EditSession, same: bool) {
        if !same {
            self.note(
                "The design was changed while the code was running, so what the code did to it \
                 is left out. Run it again.",
            );
            return;
        }
        let adopted = match iclp_io::native::load(file) {
            Ok(loaded) => session
                .adopt(STEP, &loaded.library)
                .map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        match adopted {
            Ok(()) => session.say("The script changed the design. Undo takes it all back"),
            Err(e) => self.note(&format!("Could not take over what the code did: {e}.")),
        }
    }

    // ------------------------------------------------------------ the panel

    /// Returns true if the user wants to run a script.
    pub fn panel(&mut self, ui: &mut egui::Ui) -> bool {
        let mut script = false;
        ui.horizontal(|ui| {
            ui.strong("Console");
            ui.separator();
            let busy = self.is_running();
            script = ui
                .add_enabled(!busy, egui::Button::new("Run Script…"))
                .clicked();
            if ui.add_enabled(busy, egui::Button::new("Stop")).clicked() {
                self.stop();
            }
            if ui.button("Clear").clicked() {
                self.lines.clear();
                self.unfinished = false;
            }
            if self.shown.as_ref().is_some_and(|(_, s)| !s.is_empty())
                && ui.button("Hide Marks").clicked()
            {
                self.shown = None;
            }
            if let Some(r) = &self.running {
                let seconds = r.since.elapsed().as_secs();
                if seconds > 0 {
                    ui.weak(format!("Running for {seconds} s"));
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(500));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Close").clicked() {
                    self.on = false;
                }
            });
        });
        ui.separator();
        if let Search::Missing = self.search {
            self.explain_missing(ui);
            return script;
        }
        egui::Panel::bottom("console input")
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .show(ui, |ui| self.input(ui));
        egui::ScrollArea::both()
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| self.output(ui));
        script
    }

    fn explain_missing(&mut self, ui: &mut egui::Ui) {
        ui.label(
            "Scripts need Python 3.10 or newer, which isn't on this computer, or not where ICLP \
             looks. It is free.",
        );
        ui.horizontal(|ui| {
            ui.hyperlink_to("Get Python", GET_PYTHON);
            if ui.button("Look again").clicked() {
                self.refused = None;
                self.search = Search::Unknown;
            }
            if ui.button("Show where it is…").clicked() {
                self.choose();
            }
        });
        if let Some(why) = &self.refused {
            ui.label(why);
        }
    }

    fn output(&self, ui: &mut egui::Ui) {
        if self.lines.is_empty() {
            ui.weak(
                "Type Python and press Enter. `cell` is the open cell and `design` is all of it.",
            );
            for example in [
                "cell.check()",
                "cell.draw_box(\"metal1\", 0, 0, 10, 10)",
                "show(cell.region(\"poly\"))",
            ] {
                ui.label(RichText::new(example).monospace().weak());
            }
            return;
        }
        let visuals = ui.visuals();
        let (text, weak) = (visuals.text_color(), visuals.weak_text_color());
        let red = match visuals.dark_mode {
            true => Color32::from_rgb(255, 140, 130),
            false => Color32::from_rgb(170, 20, 20),
        };
        // Neighbours of one kind go together, so text can be selected across them.
        let mut lines = self.lines.iter().peekable();
        while let Some((voice, line)) = lines.next() {
            let mut all = line.clone();
            while let Some((_, line)) = lines.next_if(|(v, _)| v == voice) {
                all.push('\n');
                all.push_str(line);
            }
            let all = match voice {
                Voice::You => RichText::new(all).monospace().color(text).strong(),
                Voice::Out => RichText::new(all).monospace().color(text),
                Voice::Err => RichText::new(all).monospace().color(red),
                Voice::Note => RichText::new(all).color(weak),
            };
            ui.add(egui::Label::new(all).extend().selectable(true));
        }
    }

    fn input(&mut self, ui: &mut egui::Ui) {
        let id = ui.scope_id().with("line");
        let focused = ui.memory(|m| m.has_focus(id));
        if focused {
            self.keys(ui, id);
        } else {
            self.later.clear();
        }
        ui.horizontal_top(|ui| {
            ui.monospace(">>>");
            let rows = self.input.split('\n').count().clamp(1, 8);
            let edit = egui::TextEdit::multiline(&mut self.input)
                .id(id)
                .code_editor()
                .desired_rows(rows)
                .desired_width(f32::INFINITY)
                .hint_text("Python");
            // It keeps the keyboard while code runs. Otherwise, what is typed then
            // would be shortcuts, such as Delete.
            let shown = ui.add(edit);
            if std::mem::take(&mut self.focus) {
                shown.request_focus();
            }
            if shown.changed() {
                self.back = None;
            }
        });
    }

    /// The keys that do something else than in an ordinary text field.
    fn keys(&mut self, ui: &egui::Ui, id: egui::Id) {
        let ctx = ui.ctx();
        // On a slow computer, several keys come in one frame. What was typed before
        // one of these keys goes into the text first.
        let special = |e: &egui::Event| {
            use Key::{ArrowDown, ArrowUp, Enter, Tab};
            matches!(
                e,
                egui::Event::Key {
                    key: Enter | Tab | ArrowUp | ArrowDown,
                    pressed: true,
                    ..
                }
            )
        };
        ctx.input_mut(|i| {
            i.events.splice(0..0, self.later.drain(..));
            // The text field reads the key itself, if it isn't dealt with here.
            let first = i.events.iter().position(special);
            if let Some(n) = first.map(|n| n.max(1)).filter(|n| *n < i.events.len()) {
                self.later = i.events.split_off(n);
            }
        });
        if !self.later.is_empty() {
            ctx.request_repaint();
        }
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        let range = state.cursor.char_range();
        let all = self.input.chars().count();
        let range = range.unwrap_or(CCursorRange::one(CCursor::new(all)));
        let ends = range.as_sorted_char_range();
        let pressed = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        // Before the ones without Shift, which they would match as well.
        let new_line = pressed(Modifiers::SHIFT, Key::Enter);
        let enter = pressed(Modifiers::NONE, Key::Enter);
        let mut cursor = None;
        if new_line || (enter && wants_more(&self.input)) {
            let before: String = self.input.chars().take(ends.start.0).collect();
            let more = format!("\n{}", indent_after(&before));
            cursor = Some(put(&mut self.input, ends.start.0..ends.end.0, &more));
        } else if enter && self.is_running() {
            // It stays there until Enter is pressed again.
        } else if enter {
            let code = std::mem::take(&mut self.input);
            let code = code.trim_end();
            self.back = None;
            if !code.trim().is_empty() {
                if self.typed.last().is_none_or(|t| t != code) {
                    self.typed.push(code.to_owned());
                }
                self.run(Code::Lines(code.to_owned()));
            }
            cursor = Some(0);
        } else if pressed(Modifiers::NONE, Key::Tab) {
            cursor = Some(put(&mut self.input, ends.start.0..ends.end.0, "    "));
        } else if !self.input.contains('\n') || self.back.is_some() {
            let up = pressed(Modifiers::NONE, Key::ArrowUp);
            if (up || pressed(Modifiers::NONE, Key::ArrowDown)) && self.look_back(up) {
                cursor = Some(self.input.chars().count());
            }
        }
        if let Some(at) = cursor {
            let there = CCursorRange::one(CCursor::new(at));
            state.cursor.set_char_range(Some(there));
            state.store(ctx, id);
        }
    }

    /// Goes to what was typed before, or after that.
    fn look_back(&mut self, up: bool) -> bool {
        let last = self.typed.len();
        let to = match (self.back, up) {
            (None, true) => last.checked_sub(1),
            (None, false) => return false,
            (Some(i), true) => Some(i.saturating_sub(1)),
            (Some(i), false) => Some(i + 1).filter(|i| *i < last),
        };
        self.back = to;
        self.input = to.map_or_else(String::new, |i| self.typed[i].clone());
        true
    }
}

/// Puts text in the place of some characters. Returns where it ends.
fn put(text: &mut String, range: std::ops::Range<usize>, new: &str) -> usize {
    let byte = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
    let bytes = byte(range.start)..byte(range.end);
    text.replace_range(bytes, new);
    range.start + new.chars().count()
}

/// A line without its comment, and how many brackets are still open after it.
/// Strings are skipped, but not those of more than one line.
fn without_comment(line: &str) -> (&str, i32) {
    let (mut quote, mut escaped, mut open) = (None, false, 0);
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (Some(_), _) if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(q), c) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => return (line[..i].trim_end(), open),
            (None, '(' | '[' | '{') => open += 1,
            (None, ')' | ']' | '}') => open -= 1,
            _ => {}
        }
    }
    (line.trim_end(), open)
}

/// Whether code looks as if there is more to come, as after `for x in y:`. An
/// empty line ends it.
fn wants_more(code: &str) -> bool {
    let last = code.rsplit('\n').next().unwrap_or_default();
    let open: i32 = code.lines().map(|l| without_comment(l).1).sum();
    if last.trim().is_empty() {
        return false;
    }
    open > 0
        || without_comment(last).0.ends_with([':', '\\'])
        || (code.contains('\n') && last.starts_with([' ', '\t']))
        || (!code.contains('\n') && last.starts_with('@'))
}

/// The spaces that the line after this code should start with.
fn indent_after(code: &str) -> String {
    let last = code.rsplit('\n').next().unwrap_or_default();
    let mut indent: String = last.chars().take_while(|c| *c == ' ').collect();
    if without_comment(last).0.ends_with(':') {
        indent += "    ";
    }
    indent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_knows_when_there_is_more_to_come() {
        for more in [
            "for x in y:",
            "if x:  # why",
            "f(1,",
            "for x in y:\n    f(x)",
            "for x in y:\n    f(x)\n    g()",
        ] {
            assert!(wants_more(more), "{more:?}");
        }
        for done in [
            "f(1)",
            "x = '('",
            "d[':']  # so:",
            "for x in y:\n    f(x)\n    ",
            "for x in y:\n    f(x)\n",
            "f(1,\n  2)",
            "",
        ] {
            let last_is_indented = done.ends_with("2)");
            assert_eq!(wants_more(done), last_is_indented, "{done:?}");
        }
        assert_eq!(indent_after("for x in y:"), "    ");
        assert_eq!(indent_after("a\n    if b:"), "        ");
        assert_eq!(indent_after("a\n    b"), "    ");
    }

    #[test]
    fn text_goes_where_the_cursor_is() {
        let mut text = "aλb".to_owned();
        assert_eq!(put(&mut text, 2..2, "\n  "), 5);
        assert_eq!(text, "aλ\n  b");
        assert_eq!(put(&mut text, 0..5, ""), 0);
        assert_eq!(text, "b");
    }

    #[test]
    fn what_is_on_show_has_an_end() {
        let mut c = Console::default();
        c.say(Voice::Out, "a");
        c.say(Voice::Out, "b\nc");
        c.say(Voice::Err, "oh\n");
        assert_eq!(c.text(), "ab\nc\noh");
        for _ in 0..3 * MOST_LINES {
            c.say(Voice::Out, "again\n");
        }
        assert_eq!(c.lines.len(), MOST_LINES);
        for _ in 0..10 * LONGEST {
            c.say(Voice::Out, "é");
        }
        assert!(c.lines.back().unwrap().1.len() <= LONGEST + 8);
    }

    #[test]
    fn earlier_code_comes_back() {
        let mut c = Console {
            typed: ["one", "two"].map(str::to_owned).into(),
            ..Console::default()
        };
        assert!(!c.look_back(false));
        for (up, want) in [
            (true, "two"),
            (true, "one"),
            (true, "one"),
            (false, "two"),
            (false, ""),
        ] {
            assert!(c.look_back(up));
            assert_eq!(c.input, want);
        }
    }
}
