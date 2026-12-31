// SPDX-License-Identifier: GPL-2.0-or-later
//! The panel that takes the learner's processor through the program, one clock
//! cycle at a time, while its wires are on show beside it.

use super::{Base, Programs, STEP, Speed, WRITTEN, colored, role};
use eframe::egui::{self, Color32, Modifiers, RichText, Stroke};
use iclp_academy::Until;
use iclp_cpu::{Cycle, Debugger, Outcome};
use iclp_riscv::REGISTERS;

/// What the panel asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Close,
    /// Go back to the text of the program.
    ShowProgram,
    /// Open the cell of the processor.
    ShowCpu,
    /// Make the circuit again, from the design as it is now.
    Refresh,
}

/// What the panel has to know about the design.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    /// It has changed since the circuit was made.
    pub stale: bool,
    /// The open cell is part of the processor.
    pub inside: bool,
}

/// How many lines of the program are shown before and after the one in use.
const AROUND: usize = 3;

impl Programs {
    /// The learner's processor, if it has a program to run.
    pub fn debugger(&self) -> Option<&Debugger> {
        Some(&self.trial.as_ref()?.as_ref().ok()?.cpu)
    }

    fn debugger_mut(&mut self) -> Option<&mut Debugger> {
        Some(&mut self.trial.as_mut()?.as_mut().ok()?.cpu)
    }

    /// Stops whatever is running, to go on by hand.
    pub fn take_over(&mut self) {
        self.running = false;
        self.cycling = false;
        if let Some(Ok(t)) = &mut self.trial {
            t.running = false;
        }
    }

    /// Runs one clock cycle.
    pub fn step_cycle(&mut self) {
        self.cycling = false;
        if let Some(d) = self.debugger_mut() {
            d.step();
        }
    }

    /// Goes on as far as a step of a lesson asks.
    pub fn debug_until(&mut self, until: Until) {
        self.cycling = false;
        let Some(d) = self.debugger_mut() else { return };
        // Further than any program of a lesson.
        for _ in 0..10_000 {
            let there = matches!(until, Until::Cycle(n) if d.cpu().cycles() + 1 >= n);
            if there || !d.step() {
                break;
            }
        }
    }

    /// Takes one clock cycle back.
    pub fn step_cycle_back(&mut self) {
        self.cycling = false;
        if let Some(d) = self.debugger_mut() {
            d.step_back();
        }
    }

    /// Lets the clock run, or holds it.
    pub fn cycle_or_pause(&mut self) {
        let over = self.debugger().is_none_or(|d| d.outcome().is_some());
        self.cycling = !self.cycling && !over;
        self.due = 1.0;
    }

    /// The line of the instruction that is being fetched, counted from 1.
    fn present_line(&self) -> Option<usize> {
        let pc = self.debugger()?.cpu().present()?.pc?;
        self.program()?.at(pc).map(|p| p.line)
    }

    /// Goes on if the clock is running. `time` is what has passed since the last
    /// time, in seconds.
    fn go_on_cycling(&mut self, time: f32) {
        if !self.cycling {
            return;
        }
        let start = std::time::Instant::now();
        let mut count = match self.speed.rate() {
            Some(rate) => {
                self.due = (self.due + time * rate).min(rate.max(1.0));
                let whole = self.due.floor();
                self.due -= whole;
                whole as u32
            }
            None => u32::MAX,
        };
        while count > 0 && self.cycling && start.elapsed() < super::FRAME {
            count -= 1;
            let Some(d) = self.debugger_mut() else { break };
            let more = d.step() && d.outcome().is_none();
            let line = self.present_line();
            self.cycling = more && !line.is_some_and(|l| self.stops.contains(&l));
        }
    }

    /// Draws the panel.
    pub fn debugger_panel(
        &mut self,
        ui: &mut egui::Ui,
        place: Place,
        fade: &mut bool,
    ) -> Option<Action> {
        let mut action = None;
        let ctx = ui.ctx().clone();
        if !ctx.egui_wants_keyboard_input() {
            let pressed = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
            // With Shift first, as it would match without as well.
            if pressed(Modifiers::SHIFT, STEP) {
                self.step_cycle_back();
            }
            if pressed(Modifiers::NONE, STEP) {
                self.step_cycle();
            }
        }
        self.go_on_cycling(ctx.input(|i| i.stable_dt).min(0.5));
        if self.cycling {
            ctx.request_repaint();
        }
        let t = match &self.trial {
            Some(Ok(t)) => t,
            Some(Err(why)) if self.lesson => {
                ui.strong("This CPU can't run a program yet");
                ui.colored_label(ui.visuals().error_fg_color, why);
                return None;
            }
            _ => return Some(Action::Close),
        };
        let lesson = self.lesson;
        let name = t.name.clone();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if lesson {
                ui.strong("Running on this CPU");
                return;
            }
            ui.strong(format!("Running on {name}"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    action = Some(Action::Close);
                }
                let tip = "Shift+P: go back to the text of the program";
                if ui.button("Program").on_hover_text(tip).clicked() {
                    action = Some(Action::ShowProgram);
                }
            });
        });
        self.debugger_buttons(ui);
        let red = ui.visuals().error_fg_color;
        if place.stale {
            ui.colored_label(red, "The design has changed since this began.");
            let tip = "Start the program again on the design as it is now";
            if ui
                .button("Use the New Circuit")
                .on_hover_text(tip)
                .clicked()
            {
                action = Some(Action::Refresh);
            }
        } else if !place.inside {
            ui.label("The open cell isn't one that you came to from your CPU.");
            if ui.button(format!("Show {name}")).clicked() {
                action = Some(Action::ShowCpu);
            }
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("debugger")
            .auto_shrink(false)
            .show(ui, |ui| {
                self.cycle(ui);
                ui.separator();
                self.lines(ui);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.strong("Registers");
                    for (base, name) in &Base::ALL[..2] {
                        ui.selectable_value(&mut self.base, *base, *name);
                    }
                });
                self.written_registers(ui);
                ui.separator();
                let tip = "Shows what the instruction uses. Everything else keeps the level that \
                           it had in the cycle before";
                ui.checkbox(fade, "Fade wires that didn't change")
                    .on_hover_text(tip);
                let hint = match lesson {
                    true => "Point at a wire to see its number.",
                    false => {
                        "Double-click a symbol to look inside it. Point at a wire to see its \
                         number."
                    }
                };
                ui.add(egui::Label::new(RichText::new(hint).small().weak()).wrap());
            });
        action
    }

    fn debugger_buttons(&mut self, ui: &mut egui::Ui) {
        let Some(d) = self.debugger() else { return };
        let (over, first) = (
            d.outcome().is_some(),
            d.cpu().present().is_some_and(|c| c.number == 1),
        );
        ui.horizontal_wrapped(|ui| {
            let label = if self.cycling { "Pause" } else { "Run" };
            let tip = "F5: let the clock run. It pauses at lines that have a red dot";
            let run = ui.add_enabled(!over, egui::Button::new(label));
            if run.on_hover_text(tip).clicked() {
                self.cycle_or_pause();
            }
            let step = ui.add_enabled(!over, egui::Button::new("Step"));
            if step.on_hover_text("F10: run one clock cycle").clicked() {
                self.step_cycle();
            }
            let back = ui.add_enabled(!first, egui::Button::new("Step Back"));
            let tip = "Shift+F10: take the last clock cycle back";
            if back.on_hover_text(tip).clicked() {
                self.step_cycle_back();
            }
            let again = ui.add_enabled(!first, egui::Button::new("Start Again"));
            if again.on_hover_text("Go back to the reset").clicked() {
                self.cycling = false;
                if let Some(d) = self.debugger_mut() {
                    d.restart();
                }
            }
            self.speeds(ui, "debugger speed");
        });
    }

    /// How quickly it runs.
    pub(super) fn speeds(&mut self, ui: &mut egui::Ui, id: &str) {
        let shown = Speed::ALL.iter().find(|s| s.0 == self.speed);
        egui::ComboBox::from_id_salt(id)
            .selected_text(shown.map_or("", |s| s.1))
            .width(90.0)
            .show_ui(ui, |ui| {
                for (speed, name) in Speed::ALL {
                    ui.selectable_value(&mut self.speed, speed, name);
                }
            });
    }

    /// What the circuit is doing.
    fn cycle(&self, ui: &mut egui::Ui) {
        let Some(d) = self.debugger() else { return };
        let red = ui.visuals().error_fg_color;
        // The room stays the same, so that nothing jumps while it runs.
        ui.allocate_ui(egui::vec2(ui.available_width(), 118.0), |ui| {
            ui.set_min_height(118.0);
            let present = d.cpu().present();
            if let Some(now) = &present {
                ui.horizontal(|ui| {
                    ui.strong(format!("Clock cycle {}", now.number));
                    let pc = now.pc.map_or("?".into(), |pc| format!("0x{pc:X}"));
                    ui.monospace(format!("PC = {pc}"))
                        .on_hover_text("The program counter: where the instruction comes from");
                });
                match &now.instruction {
                    Some(i) => {
                        ui.label(RichText::new(i.to_string()).monospace().size(15.0));
                        let meaning = i.meaning(now.pc.unwrap_or(0));
                        ui.add(egui::Label::new(meaning).wrap());
                    }
                    None => {
                        ui.weak("There is no instruction here.");
                    }
                }
            }
            match d.outcome() {
                None => {
                    let rises = present
                        .as_ref()
                        .map(|c| rises(c, short(self.base), d.cpu().depth() > 0));
                    ui.add(egui::Label::new(rises.unwrap_or_default()).wrap());
                }
                Some(Outcome::Wrong(m)) => {
                    ui.colored_label(red, "This is where something goes wrong.");
                    ui.add(egui::Label::new(&m.what).wrap());
                }
                Some(Outcome::Fault(why)) => {
                    ui.colored_label(red, why);
                }
                Some(Outcome::Done(stop)) => {
                    ui.strong(format!("After {} clock cycles", d.cpu().cycles()));
                    ui.label(stop.to_string());
                    let output = d.cpu().reference().output();
                    if !output.is_empty() {
                        let text = RichText::new(format!("It printed: {}", output.trim_end()));
                        ui.add(egui::Label::new(text).truncate());
                    }
                    let good = Color32::from_rgb(60, 160, 80);
                    ui.colored_label(good, "Every step was right.");
                }
            }
        });
    }

    /// The lines of the program around the instruction.
    fn lines(&mut self, ui: &mut egui::Ui) {
        let present = self.present_line();
        let all: Vec<&str> = self.text.lines().collect();
        let most = 2 * AROUND + 1;
        let first = present.unwrap_or(1).saturating_sub(AROUND + 1);
        let first = first.min(all.len().saturating_sub(most));
        let shown: Vec<(usize, String)> = (first..all.len().min(first + most))
            .map(|i| (i + 1, all[i].to_owned()))
            .collect();
        // Only what they are all indented by is left out.
        let indent = |t: &String| t.len() - t.trim_start_matches(' ').len();
        let used = shown.iter().map(|(_, t)| t);
        let left = used.filter(|t| !t.trim().is_empty()).map(indent).min();
        let left = left.unwrap_or(0);
        ui.strong("Program");
        ui.spacing_mut().item_spacing.y = 1.0;
        let height = ui.text_style_height(&egui::TextStyle::Monospace) + 4.0;
        for (number, text) in shown {
            let size = egui::vec2(ui.available_width(), height);
            let (area, spot) = ui.allocate_exact_size(size, egui::Sense::click());
            if spot.clicked() && !self.stops.remove(&number) {
                self.stops.insert(number);
            }
            let painter = ui.painter_at(area);
            if present == Some(number) {
                let fill = ui.visuals().selection.bg_fill.gamma_multiply(0.45);
                painter.rect_filled(area, 0.0, fill);
            }
            let red = ui.visuals().error_fg_color;
            let dot = area.left_center() + egui::vec2(8.0, 0.0);
            if self.stops.contains(&number) {
                painter.circle_filled(dot, 4.0, red);
            } else if spot.hovered() {
                painter.circle_stroke(dot, 4.0, Stroke::new(1.0, red));
            }
            let font = egui::FontId::monospace(11.0);
            let at = area.left_center() + egui::vec2(38.0, 0.0);
            let weak = ui.visuals().weak_text_color();
            let right = egui::Align2::RIGHT_CENTER;
            painter.text(at, right, number.to_string(), font, weak);
            let job = colored(ui, text.get(left..).unwrap_or(""));
            let words = ui.fonts_mut(|f| f.layout_job(job));
            let at = area.left_center() + egui::vec2(46.0, -words.size().y / 2.0);
            painter.galley(at, words, weak);
            spot.on_hover_text("Click to pause here");
        }
    }

    /// What the circuit has written to its registers.
    fn written_registers(&self, ui: &mut egui::Ui) {
        let Some(d) = self.debugger() else { return };
        let last = d.last().and_then(|c| c.register).map(|(r, _)| r);
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::Grid::new("written registers")
            .num_columns(4)
            .show(ui, |ui| {
                for row in 0..16_u8 {
                    for r in [row, row + 16] {
                        let name = REGISTERS[usize::from(r)];
                        ui.monospace(RichText::new(name).weak())
                            .on_hover_text(format!("x{r}. {}", role(r)));
                        let value = d.cpu().register(r);
                        let text = value.map_or("?".into(), |n| short(self.base).write(n));
                        let text = RichText::new(text).monospace();
                        let text = match value {
                            _ if last == Some(r) => text.color(WRITTEN).strong(),
                            None | Some(0) => text.weak(),
                            _ => text,
                        };
                        let shown = ui.add_sized([95.0, 14.0], egui::Label::new(text));
                        if value.is_none() {
                            shown.on_hover_text("The program hasn't used it yet");
                        }
                    }
                    ui.end_row();
                }
            });
    }
}

/// There is no room for all the bits.
fn short(base: Base) -> Base {
    match base {
        Base::Binary => Base::Hex,
        base => base,
    }
}

/// What happens at the end of a cycle.
fn rises(c: &Cycle, base: Base, several: bool) -> String {
    let mut out = Vec::new();
    if let Some((r, n)) = c.register {
        let name = REGISTERS[usize::from(r)];
        out.push(format!("{name} becomes {}", base.write(n)));
    }
    if let Some((at, bytes, n)) = c.stored {
        let many = if bytes == 1 { "byte" } else { "bytes" };
        let n = base.write(n);
        out.push(format!("{n} is stored in {bytes} {many} at 0x{at:X}"));
    }
    let what = match out.is_empty() {
        true => "no register and no memory is written".to_owned(),
        false => out.join(", and "),
    };
    let from = if several {
        " That is from an instruction before this one."
    } else {
        ""
    };
    let from = if out.is_empty() { "" } else { from };
    format!("When the clock rises, {what}.{from}")
}
