// SPDX-License-Identifier: GPL-2.0-or-later
//! Measures how quick a circuit is on a background thread, and shows the answer.

use crate::checker::Key;
use eframe::egui::{self, RichText};
use iclp_extract::Circuit;
use iclp_sim::{Speed, Stop};
use iclp_tech::Technology;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

type Answer = Result<(Speed, Vec<String>), String>;

/// The panel's state.
#[derive(Default)]
pub struct Quick {
    pub open: bool,
    /// What is being measured now.
    asked: Option<(Key, Receiver<Answer>)>,
    latest: Option<(Key, Answer)>,
    /// The time between two ticks that the user chose, in nanoseconds.
    period: Option<f64>,
    /// What came of the last run with that.
    outcome: Option<(bool, String)>,
}

impl Quick {
    /// Measures the circuit as it is now, unless that is done or under way.
    pub fn follow(&mut self, ctx: &egui::Context, key: Key, circuit: &Circuit, tech: &Technology) {
        if let Some((asked, answer)) = &self.asked {
            match answer.try_recv() {
                Ok(answer) => {
                    self.latest = Some((*asked, answer));
                    self.asked = None;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    let sorry = "Something went wrong while measuring this circuit.";
                    self.latest = Some((*asked, Err(sorry.into())));
                    self.asked = None;
                }
            }
        }
        if !self.open || self.latest.as_ref().is_some_and(|l| l.0 == key) {
            return;
        }
        self.outcome = None;
        let (send, answer) = channel();
        let (circuit, tech, ctx) = (circuit.clone(), tech.clone(), ctx.clone());
        std::thread::spawn(move || {
            let speed = Speed::new(&circuit, &tech);
            let _ = send.send(speed.map(|s| {
                let lines = s.describe(&circuit);
                (s, lines)
            }));
            ctx.request_repaint();
        });
        self.asked = Some((key, answer));
    }

    /// The answer for this state of the design.
    fn answer(&self, key: Key) -> Option<&Answer> {
        let (of, answer) = self.latest.as_ref()?;
        (*of == key).then_some(answer)
    }

    /// The wires that the slowest signal goes through.
    pub fn path(&self, key: Key) -> &[Stop] {
        match self.answer(key).filter(|_| self.open) {
            Some(Ok((speed, _))) => &speed.path,
            _ => &[],
        }
    }

    /// Keeps what came of running the clock.
    pub fn ran(&mut self, outcome: (bool, String)) {
        self.outcome = Some(outcome);
    }

    /// Shows the answer. Returns the time between ticks in seconds, if the user
    /// wants to run the clock.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        key: Key,
        colors: [egui::Color32; 2],
    ) -> Option<f64> {
        let (speed, lines) = match self.answer(key) {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Measuring\u{2026}");
                });
                return None;
            }
            Some(Err(why)) => {
                ui.label(why);
                return None;
            }
            Some(Ok(answer)) => answer,
        };
        for line in lines {
            ui.label(line);
        }
        if speed.path.len() > 1 {
            ui.label("The wires on its way have a purple edge.");
        }
        let note = format!(
            "This is the slowest of {} changes that ICLP tried, and an estimate. SPICE may say a \
             quarter more or less.",
            speed.tried
        );
        ui.label(RichText::new(note).small().weak());
        let least = speed.clocked.as_ref()?.period * 1e9;
        if least <= 0.0 {
            return None;
        }
        // One that works, in tenths.
        let mut period = self.period.unwrap_or((least * 11.0).ceil() / 10.0);
        let mut run = false;
        ui.horizontal(|ui| {
            run = ui.button("Run 10 ticks").clicked();
            let label = ui.label("with one every");
            let field = egui::DragValue::new(&mut period)
                .range(0.01..=1000.0)
                .speed(0.01)
                .max_decimals(2)
                .suffix(" ns");
            if ui.add(field).labelled_by(label.id).changed() {
                self.period = Some(period);
                self.outcome = None;
            }
        });
        if let Some((good, text)) = &self.outcome {
            ui.colored_label(colors[usize::from(!good)], text);
        }
        run.then_some(period * 1e-9)
    }
}
