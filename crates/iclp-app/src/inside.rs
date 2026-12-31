// SPDX-License-Identifier: GPL-2.0-or-later
//! Going into the symbols of a schematic, and back out again.
//!
//! The cell itself is opened, so a change there is one in every place where it is
//! used. This remembers how the learner got there.

use iclp_db::{CellId, Symbol};
use iclp_edit::EditSession;

/// One level down.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    parent: CellId,
    /// The symbol that was opened, by its place in the list, and which of its
    /// copies. `None` if it was a placed cell in the layout.
    symbol: Option<(usize, usize)>,
}

/// The way to the open cell.
#[derive(Debug, Default)]
pub struct Inside {
    steps: Vec<Step>,
    /// The design, and the cell that this leads to.
    at: Option<(u64, CellId)>,
}

/// What a click on the way asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Go back out by this many levels.
    Leave(usize),
    /// Look at another copy of the same cell.
    Copy(usize),
}

impl Inside {
    /// The steps, if they still lead to the open cell.
    fn steps(&self, design: u64, session: &EditSession) -> &[Step] {
        let outermost = session.open_cells()[0];
        let lib = session.library();
        let leads = self.at == Some((design, outermost));
        let there = self.steps.iter().all(|s| lib.cell(s.parent).is_some());
        if leads && there { &self.steps } else { &[] }
    }

    /// Whether the open cell was opened from another one.
    pub fn is_deep(&self, design: u64, session: &EditSession) -> bool {
        !self.steps(design, session).is_empty()
    }

    /// The symbols that lead from a cell to the open one, from the outermost on.
    /// `None` if the open cell isn't inside that one, as far as is known.
    pub fn path_from(
        &self,
        design: u64,
        session: &EditSession,
        cell: CellId,
    ) -> Option<Vec<(usize, usize)>> {
        if session.open_cells().len() > 1 {
            return None;
        }
        if session.cell() == cell {
            return Some(Vec::new());
        }
        let steps = self.steps(design, session);
        let first = steps.iter().position(|s| s.parent == cell)?;
        steps[first..].iter().map(|s| s.symbol).collect()
    }

    /// Opens the cell of a symbol of the open schematic.
    pub fn enter(
        &mut self,
        design: u64,
        session: &mut EditSession,
        part: usize,
    ) -> Result<(), String> {
        let lib = session.library();
        let parts = lib.cell(session.cell()).and_then(|c| c.schematic());
        let symbol = parts.and_then(|s| s.parts.get(part)).map(|p| &p.symbol);
        let Some(Symbol::Cell { cell, .. }) = symbol else {
            return Err("Select the symbol of a cell to look inside it".into());
        };
        let cell = *cell;
        let Some(c) = lib.cell(cell) else {
            return Err("That cell is gone".into());
        };
        if c.schematic().is_none() && lib.bbox(cell).is_none() {
            return Err(format!("There is nothing to see inside {}", c.name()));
        }
        let name = c.name().to_owned();
        let mut steps = self.steps(design, session).to_vec();
        let mut open = session.open_cells();
        open.pop();
        steps.extend(open.into_iter().map(|parent| Step {
            parent,
            symbol: None,
        }));
        steps.push(Step {
            parent: session.cell(),
            symbol: Some((part, 0)),
        });
        session.set_cell(cell);
        session.say(&format!("Inside {name}. Shift+E goes back out"));
        self.steps = steps;
        self.at = Some((design, cell));
        Ok(())
    }

    /// Goes back out by some levels. Returns false if there are none.
    pub fn leave(&mut self, design: u64, session: &mut EditSession, levels: usize) -> bool {
        let steps = self.steps(design, session);
        let Some(to) = steps.len().checked_sub(levels.max(1)) else {
            return false;
        };
        let parent = steps[to].parent;
        self.steps.truncate(to);
        self.at = Some((design, parent));
        session.set_cell(parent);
        true
    }

    /// Looks at another copy of the open cell.
    pub fn choose_copy(&mut self, n: usize) {
        if let Some((_, copy)) = self.steps.last_mut().and_then(|s| s.symbol.as_mut()) {
            *copy = n;
        }
    }

    /// Shows the way to the open cell above a drawing.
    pub fn show(
        &self,
        ctx: &eframe::egui::Context,
        area: eframe::egui::Rect,
        design: u64,
        session: &EditSession,
    ) -> Option<Action> {
        use eframe::egui;
        let steps = self.steps(design, session);
        let last = steps.last()?;
        let lib = session.library();
        let name = |id| lib.cell(id).map_or("?", |c| c.name());
        let copies = last.symbol.and_then(|(part, copy)| {
            let parts = &lib.cell(last.parent)?.schematic()?.parts;
            match parts.get(part)?.symbol {
                Symbol::Cell { copies, .. } if copies > 1 => Some((copy, copies as usize)),
                _ => None,
            }
        });
        let mut action = None;
        egui::Area::new(egui::Id::unique("way inside"))
            .fixed_pos(area.left_top() + egui::vec2(8.0, 8.0))
            .constrain_to(area)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (i, s) in steps.iter().enumerate() {
                            if ui.link(name(s.parent)).clicked() {
                                action = Some(Action::Leave(steps.len() - i));
                            }
                            ui.label("\u{203a}");
                        }
                        ui.strong(name(session.open_cells()[0]));
                        if let Some((copy, copies)) = copies {
                            let mut n = copy;
                            let last = copies - 1;
                            ui.label("copy");
                            let number = egui::DragValue::new(&mut n).range(0..=last);
                            let tip = format!(
                                "The symbol stands for {copies} cells, 0 to {last}. Drag or type \
                                 to see the wires of another one"
                            );
                            ui.add(number).on_hover_text(tip);
                            if n != copy {
                                action = Some(Action::Copy(n));
                            }
                        }
                        if ui.button("Back").on_hover_text("Shift+E").clicked() {
                            action = Some(Action::Leave(1));
                        }
                    });
                });
            });
        action
    }
}
