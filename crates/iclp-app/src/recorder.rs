// SPDX-License-Identifier: GPL-2.0-or-later
//! Records what is done to a design as a Python script.

use crate::record;
use eframe::egui;
use iclp_db::CellId;
use iclp_edit::EditSession;
use iclp_tech::Technology;
use std::path::PathBuf;

struct Recording {
    design: u64,
    /// The cell that was open.
    cell: CellId,
    /// How many steps there were before. Fewer, if some of those were undone.
    steps: usize,
}

#[derive(Default)]
pub struct Recorder {
    on: Option<Recording>,
    /// What came of the last recording.
    script: Option<String>,
}

impl Recorder {
    pub fn is_on(&self) -> bool {
        self.on.is_some()
    }

    pub fn start(&mut self, design: u64, session: &EditSession) {
        self.script = None;
        self.on = Some(Recording {
            design,
            cell: session.cell(),
            steps: session.document().steps().len(),
        });
    }

    /// Keeps up with the design. Returns true if the recording had to end, as
    /// another design was opened.
    pub fn follow(&mut self, design: u64, session: &EditSession) -> bool {
        let Some(on) = &mut self.on else {
            return false;
        };
        if on.design != design {
            self.on = None;
            return true;
        }
        on.steps = on.steps.min(session.document().steps().len());
        false
    }

    /// Ends the recording, and shows the script. Returns false if there is
    /// nothing in it.
    pub fn stop(&mut self, session: &EditSession, tech: &Technology) -> bool {
        if let Some(on) = self.on.take() {
            let steps = session.document().steps().skip(on.steps);
            let steps: Vec<_> = steps.collect();
            if steps.is_empty() {
                return false;
            }
            let steps = steps.iter().copied();
            self.script = Some(record::python(session.library(), tech, on.cell, steps));
        }
        true
    }

    /// The script, for tests.
    #[cfg(test)]
    pub fn script(&self) -> Option<&str> {
        self.script.as_deref()
    }

    /// Shows the script. If it was saved, returns where, or why that failed.
    pub fn window(&mut self, ctx: &egui::Context) -> Option<Result<PathBuf, String>> {
        let script = self.script.as_ref()?;
        let (mut open, mut close, mut saved) = (true, false, None);
        egui::Window::new("Your script")
            .open(&mut open)
            .default_size([560.0, 420.0])
            .show(ctx, |ui| {
                ui.label(
                    "This does the same again. Change it as you like, for example with a loop.",
                );
                ui.add_space(4.0);
                egui::Panel::bottom("script buttons")
                    .frame(egui::Frame::NONE)
                    .show_separator_line(false)
                    .show(ui, |ui| {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("Save…").clicked() {
                                saved = save(script);
                            }
                            if ui.button("Copy").clicked() {
                                ui.ctx().copy_text(script.clone());
                            }
                            close = ui.button("Close").clicked();
                        });
                    });
                egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                    let mut text = script.as_str();
                    let edit = egui::TextEdit::multiline(&mut text).code_editor();
                    ui.add(edit.desired_width(f32::INFINITY));
                });
            });
        if !open || close {
            self.script = None;
        }
        saved
    }
}

fn save(script: &str) -> Option<Result<PathBuf, String>> {
    let path = rfd::FileDialog::new()
        .set_title("Save the script")
        .add_filter("Python script", &["py"])
        .set_file_name("recorded.py")
        .save_file()?;
    let done = std::fs::write(&path, script);
    Some(match done {
        Ok(()) => Ok(path),
        Err(e) => Err(format!("{}: {e}", path.display())),
    })
}
