// SPDX-License-Identifier: GPL-2.0-or-later
//! The window that turns a truth table into a schematic of gates.

use eframe::egui::{self, RichText, TextEdit};
use iclp_db::{EditError, Symbol};
use iclp_edit::EditSession;
use iclp_schematic::{
    Logic, MOST_INPUTS, MOST_OUTPUTS, Table, TableRow, gate_cells, level_text, simple_gates,
};
use iclp_tech::Technology;

/// The table, and what is known about it.
pub struct Form {
    pub open: bool,
    pub table: Table,
    /// The names of the inputs and outputs, as they are typed.
    names: [String; 2],
    /// The step of a lesson that the table is from.
    from: Option<(String, usize)>,
    /// The circuit for a table, or why there is none.
    logic: Option<(Table, Result<Logic, String>)>,
    /// Why the gates couldn't be drawn.
    error: Option<String>,
}

impl Default for Form {
    fn default() -> Form {
        let start = "A B | Y\n: 00 | 0\n: 01 | 0\n: 10 | 0\n: 11 | 1\nothers: 0";
        let mut out = Form {
            open: false,
            table: Table::default(),
            names: Default::default(),
            from: None,
            logic: None,
            error: None,
        };
        out.load(Table::parse(start).unwrap_or_default());
        out
    }
}

/// A click goes from 0 to 1, then to a dash, and back to 0.
fn next(level: Option<bool>) -> Option<bool> {
    match level {
        Some(false) => Some(true),
        Some(true) => None,
        None => Some(false),
    }
}

fn cell(ui: &mut egui::Ui, level: &mut Option<bool>, name: &str, what: &str) {
    let mut text = RichText::new(level_text(*level)).monospace().size(15.0);
    if *level == Some(true) {
        text = text.strong().color(ui.visuals().hyperlink_color);
    }
    let button = egui::Button::new(text).min_size(egui::vec2(26.0, 22.0));
    let shown = ui.add(button);
    let label = format!("{name}, {what}");
    shown.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if shown.on_hover_text(label).clicked() {
        *level = next(*level);
    }
}

/// The table with these names. Columns keep what is in them.
fn renamed(table: &Table, names: &[String; 2]) -> Table {
    let split = |s: &String| s.split_whitespace().map(str::to_owned).collect();
    let [inputs, outputs]: [Vec<String>; 2] = [split(&names[0]), split(&names[1])];
    let fit = |old: &[String], new: &[String], levels: &[Option<bool>], empty| {
        let same = old.len() == new.len();
        let each = new.iter().enumerate().map(|(i, n)| {
            // With as many as before, one of them has only got another name.
            let from = if same {
                Some(i)
            } else {
                old.iter().position(|o| o == n)
            };
            from.map_or(empty, |i| levels[i])
        });
        each.collect()
    };
    let rows = table.rows.iter().map(|r| TableRow {
        name: r.name.clone(),
        inputs: fit(&table.inputs, &inputs, &r.inputs, None),
        outputs: fit(&table.outputs, &outputs, &r.outputs, Some(false)),
    });
    Table {
        rows: rows.collect(),
        others: table.others,
        inputs,
        outputs,
    }
}

/// How many gates there are, in words.
fn counted(logic: &Logic) -> String {
    let all = logic.count();
    let names = [("inverter", "inverters"), ("AND", "ANDs"), ("OR", "ORs")];
    let used = all.iter().zip(names).filter(|(n, _)| **n > 0);
    let words: Vec<String> = used
        .map(|(n, (one, many))| format!("{n} {}", if *n == 1 { one } else { many }))
        .collect();
    match words.split_last() {
        None => "No gates are needed.".into(),
        Some((last, [])) => format!("This needs {last}."),
        Some((last, rest)) => format!("This needs {} and {last}.", rest.join(", ")),
    }
}

/// Whether the open cell has a schematic with more in it than pins.
fn is_drawn(session: &EditSession) -> bool {
    let cell = session.library().cell(session.cell());
    let drawn = cell.and_then(|c| c.schematic());
    drawn.is_some_and(|s| {
        !s.wires.is_empty() || s.parts.iter().any(|p| !matches!(p.symbol, Symbol::Pin(_)))
    })
}

/// Draws the circuit in the open cell, with cells of the design if it has the
/// gates already.
fn make(session: &mut EditSession, tech: &Technology, logic: &Logic) -> Result<(), String> {
    let have = simple_gates(session.library(), tech);
    let open = session.cell();
    let done = session.edit("Make gates", |ed| {
        let (lib, new) = gate_cells(ed.library(), tech)?;
        let mut cells = new;
        for (i, cell) in cells.iter_mut().enumerate() {
            *cell = match have[i].filter(|c| *c != open) {
                Some(there) => there,
                // Only those that are needed.
                None if logic.count()[i] == 0 => open,
                None => ed.import(&lib, new[i])?,
            };
        }
        let drawn = logic.draw(ed.library(), cells, tech);
        ed.set_schematic(open, Some(drawn.map_err(EditError::InvalidSchematic)?))
    });
    done.map_err(|e| e.to_string())
}

impl Form {
    fn load(&mut self, table: Table) {
        self.names = [table.inputs.join(" "), table.outputs.join(" ")];
        self.table = table;
        self.error = None;
    }

    /// Takes the table of a lesson's step, the first time it is seen.
    pub fn follow(&mut self, step: Option<((&str, usize), &Table)>) {
        let Some(((lesson, step), table)) = step else {
            self.from = None;
            return;
        };
        let from = (lesson.to_owned(), step);
        if self.from.as_ref() != Some(&from) {
            self.load(table.clone());
            self.from = Some(from);
        }
    }

    /// Returns whether it has drawn the gates. `given` is the table that the
    /// lesson began with.
    pub fn window(
        &mut self,
        ctx: &egui::Context,
        session: &mut EditSession,
        tech: &Technology,
        given: Option<&Table>,
    ) -> bool {
        if !self.open {
            return false;
        }
        let (mut open, mut made) = (true, false);
        egui::Window::new("Gates from a Truth Table")
            .open(&mut open)
            .collapsible(false)
            .default_width(800.0)
            .default_pos([230.0, 90.0])
            .show(ctx, |ui| {
                ui.label(
                    "Click a level to change it. A dash means that it doesn't matter. ICLP \
                     draws a small circuit that does the same.",
                );
                ui.add_space(4.0);
                self.names(ui);
                ui.separator();
                let room = (ctx.content_rect().height() - 380.0).max(120.0);
                egui::ScrollArea::both()
                    .max_height(room)
                    .show(ui, |ui| self.grid(ui));
                ui.separator();
                made = self.buttons(ui, session, tech, given);
            });
        self.open &= open;
        made
    }

    fn names(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("truth table names")
            .num_columns(2)
            .show(ui, |ui| {
                for (i, label) in ["Inputs", "Outputs"].into_iter().enumerate() {
                    let label = ui.label(label);
                    let field = TextEdit::singleline(&mut self.names[i]).desired_width(480.0);
                    let tip = "The names of the wires, with spaces between them";
                    let field = ui.add(field).labelled_by(label.id).on_hover_text(tip);
                    if field.lost_focus() {
                        self.table = renamed(&self.table, &self.names);
                    }
                    ui.end_row();
                }
            });
    }

    fn grid(&mut self, ui: &mut egui::Ui) {
        let Table {
            inputs,
            outputs,
            rows,
            others,
        } = &mut self.table;
        let mut gone = None;
        let table = egui::Grid::new("truth table")
            .striped(true)
            .min_col_width(28.0)
            .spacing([5.0, 4.0]);
        table.show(ui, |ui| {
            ui.label("");
            for name in inputs.iter() {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Label::new(RichText::new(name).strong()).extend())
                });
            }
            ui.label("");
            for name in outputs.iter() {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Label::new(RichText::new(name).strong()).extend())
                });
            }
            ui.end_row();
            for (i, row) in rows.iter_mut().enumerate() {
                let name = TextEdit::singleline(&mut row.name);
                let hint = name.hint_text(format!("row {}", i + 1));
                ui.add_sized([84.0, 20.0], hint);
                let what = match row.name.as_str() {
                    "" => format!("row {}", i + 1),
                    name => name.to_owned(),
                };
                for (name, level) in inputs.iter().zip(&mut row.inputs) {
                    ui.vertical_centered(|ui| cell(ui, level, name, &what));
                }
                ui.weak("|");
                for (name, level) in outputs.iter().zip(&mut row.outputs) {
                    ui.vertical_centered(|ui| cell(ui, level, name, &what));
                }
                let tip = format!("Remove {what}");
                if ui.small_button("×").on_hover_text(tip).clicked() {
                    gone = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = gone {
            rows.remove(i);
        }
        ui.horizontal(|ui| {
            if ui.button("Add a Row").clicked() {
                rows.push(TableRow {
                    name: String::new(),
                    inputs: vec![None; inputs.len()],
                    outputs: vec![Some(false); outputs.len()],
                });
            }
            ui.add_space(12.0);
            ui.label("Outputs for all other inputs:");
            cell(ui, others, "Every output", "all other inputs");
        });
    }

    fn buttons(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        tech: &Technology,
        given: Option<&Table>,
    ) -> bool {
        if self.logic.as_ref().is_none_or(|l| l.0 != self.table) {
            self.logic = Some((self.table.clone(), Logic::new(&self.table)));
            self.error = None;
        }
        let logic = self.logic.as_ref().map(|l| &l.1);
        match logic {
            Some(Ok(l)) => ui.label(counted(l)),
            Some(Err(e)) => ui.colored_label(ui.visuals().warn_fg_color, e),
            None => return false,
        };
        let mut made = false;
        let mut back = false;
        ui.horizontal(|ui| {
            let (text, tip) = match is_drawn(session) {
                true => ("Replace This Schematic", "Edit > Undo brings it back"),
                false => ("Make the Gates", "Draws them in the open cell"),
            };
            let ready = logic.and_then(|l| l.as_ref().ok());
            let button = ui.add_enabled(ready.is_some(), egui::Button::new(text));
            if button.on_hover_text(tip).clicked()
                && let Some(logic) = ready
            {
                match make(session, tech, logic) {
                    Ok(()) => made = true,
                    Err(e) => self.error = Some(e),
                }
            }
            if let Some(given) = given {
                let changed = *given != self.table;
                let button = egui::Button::new("Start the Table Again");
                back = ui.add_enabled(changed, button).clicked();
            }
        });
        if let (true, Some(given)) = (back, given) {
            self.load(given.clone());
        }
        if let Some(e) = &self.error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("That didn't work: {e}"),
            );
        }
        if self.table.inputs.len() + 2 > MOST_INPUTS || self.table.outputs.len() + 2 > MOST_OUTPUTS
        {
            ui.weak(format!(
                "A table can have up to {MOST_INPUTS} inputs and {MOST_OUTPUTS} outputs."
            ));
        }
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(tech: &Technology) -> EditSession {
        let lib = iclp_db::Library::new("t", tech.dbu_per_micron).with_technology(&tech.name);
        let mut doc = iclp_db::Document::new(lib);
        let mut edit = doc.edit("New");
        edit.create_cell("mine").unwrap();
        edit.commit();
        EditSession::open(doc.into_library(), "met1")
    }

    #[test]
    fn columns_keep_their_levels_when_names_change() {
        let t = Table::parse("A B | X Y\none: 01 | 10\nothers: 0").unwrap();
        let to = |a: &str, b: &str| renamed(&t, &[a.into(), b.into()]).to_string();
        assert_eq!(to("A C", "X Y"), "A C | X Y\none: 01 | 10\nothers: 0\n");
        assert_eq!(to("B", "Z X Y"), "B | Z X Y\none: 1 | 010\nothers: 0\n");
        assert_eq!(to("A B C", "Y"), "A B C | Y\none: 01- | 0\nothers: 0\n");
    }

    #[test]
    fn gates_are_made_once_and_used_again() {
        for tech in ["iclp-edu", "sky130", "gf180mcu"] {
            let tech = iclp_tech::bundled(tech).unwrap();
            let mut s = session(&tech);
            assert!(!is_drawn(&s));
            let xor = Table::parse("A B | Y\n: 01 | 1\n: 10 | 1\nothers: 0").unwrap();
            make(&mut s, &tech, &Logic::new(&xor).unwrap()).unwrap();
            assert!(is_drawn(&s));
            assert_eq!(s.library().cells().count(), 4);
            let and = Table::parse("A B | Y\n: 11 | 1\nothers: 0").unwrap();
            let logic = Logic::new(&and).unwrap();
            assert_eq!(counted(&logic), "This needs 1 AND.");
            make(&mut s, &tech, &logic).unwrap();
            assert_eq!(s.library().cells().count(), 4);
            s.undo();
            s.undo();
            assert!(!is_drawn(&s) && s.library().cells().count() == 1);
            // An empty design only gets what it needs.
            make(&mut s, &tech, &logic).unwrap();
            assert_eq!(s.library().cells().count(), 2);
        }
    }
}
