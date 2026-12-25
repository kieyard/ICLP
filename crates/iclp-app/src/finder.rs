// SPDX-License-Identifier: GPL-2.0-or-later
//! Finds Python for everything in the app that needs it, or helps the user to.

use crate::academy::data_folder;
use crate::python::Python;
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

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

#[derive(Default)]
pub struct Finder {
    search: Search,
    /// Where the user said that it is.
    chosen: Option<PathBuf>,
    /// Why what the user chose is no good.
    refused: Option<String>,
}

/// The file that remembers where Python is, if the user had to say.
fn place_file() -> Option<PathBuf> {
    data_folder().map(|f| f.join("python.txt"))
}

impl Finder {
    /// Uses this Python, and doesn't look for another.
    #[cfg(test)]
    pub fn with(python: Python) -> Self {
        Finder {
            search: Search::Found(python),
            ..Finder::default()
        }
    }

    /// Looks for Python, unless that is done already.
    pub fn look(&mut self, ctx: &egui::Context) {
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

    pub fn found(&self) -> Option<&Python> {
        match &self.search {
            Search::Found(p) => Some(p),
            _ => None,
        }
    }

    pub fn is_missing(&self) -> bool {
        matches!(self.search, Search::Missing)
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

    /// Says what to do if it is missing.
    pub fn explain(&mut self, ui: &mut egui::Ui) {
        ui.label(
            "Scripts need Python 3.10 or newer, which isn't on this computer, or not where ICLP \
             looks. It is free.",
        );
        ui.horizontal_wrapped(|ui| {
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
}
