// SPDX-License-Identifier: GPL-2.0-or-later
//! Runs the design rule checker on a background thread, so drawing never
//! waits for it, and keeps the latest result.

use iclp_db::{CellId, Library};
use iclp_drc::{Memory, Report, Violation};
use iclp_geom::Rect;
use iclp_tech::Technology;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

/// Designs with more shapes than this are only checked when asked, because
/// a check would lag behind the drawing.
pub const LIVE_LIMIT: usize = 250_000;

/// Wires are followed while drawing up to this many shapes. That happens
/// between two frames, so it has to be quicker.
pub const FOLLOW_LIMIT: usize = 40_000;

/// The same while a tool that needs the wires is on, such as Simulate. A short
/// wait after a change is better than no answer. A 32-bit ALU has 143,000,
/// and 32 registers have 228,000.
pub const WATCH_LIMIT: usize = 250_000;

/// Which state of which design a result belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// Changes when another design is opened.
    pub design: u64,
    pub revision: u64,
    pub cell: CellId,
}

struct Job {
    key: Key,
    lib: Library,
    tech: Arc<Technology>,
}

type Answer = (Key, Result<Report, String>);

/// The checker's state, as shown in the panel.
pub struct Checker {
    /// Check after every change.
    pub live: bool,
    jobs: Option<Sender<Job>>,
    answers: Option<Receiver<Answer>>,
    /// The newest state sent for checking.
    asked: Option<Key>,
    latest: Option<Answer>,
    /// The violation being explained: an index into the report.
    selected: Option<usize>,
}

impl Checker {
    pub fn new() -> Self {
        Checker {
            live: true,
            jobs: None,
            answers: None,
            asked: None,
            latest: None,
            selected: None,
        }
    }

    /// Forgets everything about the last design.
    pub fn reset(&mut self) {
        self.asked = None;
        self.latest = None;
        self.selected = None;
    }

    /// Checks `lib` as it is now, unless that is already done or under way.
    /// `wake` is called from the background thread when the result is ready.
    pub fn request(
        &mut self,
        key: Key,
        lib: &Library,
        tech: &Arc<Technology>,
        wake: impl Fn() + Send + 'static,
    ) {
        if self.asked == Some(key) {
            return;
        }
        let job = Job {
            key,
            lib: lib.clone(),
            tech: tech.clone(),
        };
        let jobs = self.jobs.get_or_insert_with(|| {
            let (jobs, inbox) = channel();
            let (outbox, answers) = channel();
            self.answers = Some(answers);
            std::thread::spawn(move || work(&inbox, &outbox, &wake));
            jobs
        });
        if jobs.send(job).is_ok() {
            self.asked = Some(key);
        } else {
            self.stopped();
        }
    }

    /// Takes in finished results. Call every frame.
    pub fn poll(&mut self) {
        let Some(answers) = &self.answers else { return };
        let mut newest = None;
        let gone = loop {
            match answers.try_recv() {
                Ok(a) => newest = Some(a),
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        // Skip answers about a design that has since been closed.
        if let Some(answer) = newest
            && self.asked.is_some_and(|k| k.design == answer.0.design)
        {
            self.accept(answer);
        }
        if gone {
            self.stopped();
        }
    }

    fn accept(&mut self, answer: Answer) {
        let old = self.selected_violation().cloned();
        self.latest = Some(answer);
        // Keep explaining the same problem while it is being fixed.
        self.selected = old.and_then(|old| {
            let near = |v: &Violation| v.rule == old.rule && v.bbox().touches(&old.bbox());
            let all = &self.report()?.violations;
            all.iter()
                .position(|v| *v == old)
                .or_else(|| all.iter().position(near))
        });
    }

    /// The background thread ended early, which only a bug can cause. Say so
    /// and start a new one next time.
    fn stopped(&mut self) {
        self.jobs = None;
        self.answers = None;
        if let Some(key) = self.asked
            && self.busy()
        {
            let message = "The checker stopped unexpectedly. This is a bug in ICLP.";
            self.latest = Some((key, Err(message.into())));
            self.selected = None;
        }
    }

    /// True while a check is under way.
    pub fn busy(&self) -> bool {
        self.asked.is_some() && self.asked != self.latest.as_ref().map(|l| l.0)
    }

    /// True if the latest result describes the design as it is now.
    pub fn is_current(&self, key: Key) -> bool {
        self.latest.as_ref().is_some_and(|l| l.0 == key)
    }

    /// The latest result, if there is one.
    pub fn result(&self) -> Option<Result<&Report, &str>> {
        let (_, result) = self.latest.as_ref()?;
        Some(result.as_ref().map_err(String::as_str))
    }

    /// The latest report, if the check worked.
    pub fn report(&self) -> Option<&Report> {
        self.result()?.ok()
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn selected_violation(&self) -> Option<&Violation> {
        self.report()?.violations.get(self.selected?)
    }

    /// Chooses the violation to explain, and returns where it is.
    pub fn select(&mut self, index: usize) -> Option<Rect> {
        self.selected = Some(index);
        self.selected_violation().map(Violation::bbox)
    }
}

/// The background thread: checks the newest job until the app goes away.
fn work(inbox: &Receiver<Job>, outbox: &Sender<Answer>, wake: &impl Fn()) {
    // The last check, so that only what changed is checked again.
    let mut memory = Memory::default();
    let mut last: Option<Arc<Technology>> = None;
    while let Ok(mut job) = inbox.recv() {
        // Only the newest state matters.
        while let Ok(newer) = inbox.try_recv() {
            job = newer;
        }
        if !last.as_ref().is_some_and(|t| Arc::ptr_eq(t, &job.tech)) {
            memory = Memory::default();
            last = Some(job.tech.clone());
        }
        let result = iclp_drc::check_again(&mut memory, &job.lib, job.key.cell, &job.tech);
        let result = result.map_err(|e| e.to_string());
        if outbox.send((job.key, result)).is_err() {
            return;
        }
        wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_db::{Document, Shape};
    use std::time::{Duration, Instant};

    fn poly_wire(width: i64) -> (Library, CellId) {
        let mut doc = Document::new(Library::new("t", 1000));
        let poly = doc.layer("poly");
        let mut ed = doc.edit("draw");
        let cell = ed.create_cell("top").unwrap();
        ed.add_shape(cell, poly, Shape::Rect(Rect::new(0, 0, width, 1000)))
            .unwrap();
        ed.commit();
        (doc.library().clone(), cell)
    }

    fn wait(c: &mut Checker) {
        let start = Instant::now();
        while c.busy() {
            assert!(start.elapsed() < Duration::from_secs(20), "no answer");
            std::thread::sleep(Duration::from_millis(1));
            c.poll();
        }
    }

    #[test]
    fn checks_in_the_background_and_follows_the_selected_problem() {
        let tech = Arc::new(iclp_tech::bundled("iclp-edu").unwrap());
        let mut c = Checker::new();
        let run = |c: &mut Checker, revision, width| {
            let (lib, cell) = poly_wire(width);
            let key = Key {
                design: 1,
                revision,
                cell,
            };
            c.request(key, &lib, &tech, || {});
            assert!(c.busy());
            wait(c);
            assert!(c.is_current(key));
            c.report().unwrap().violations.len()
        };
        assert_eq!(run(&mut c, 0, 100), 1);
        assert_eq!(c.select(0), Some(Rect::new(0, 0, 100, 1000)));
        // Still too thin: the same problem stays selected.
        assert_eq!(run(&mut c, 1, 150), 1);
        assert_eq!(c.selected(), Some(0));
        // Fixed: nothing left to explain.
        assert_eq!(run(&mut c, 2, 200), 0);
        assert_eq!(c.selected(), None);
    }

    #[test]
    fn answers_about_a_closed_design_are_ignored() {
        let tech = Arc::new(iclp_tech::bundled("iclp-edu").unwrap());
        let (lib, cell) = poly_wire(100);
        let mut c = Checker::new();
        let key = |design| Key {
            design,
            revision: 0,
            cell,
        };
        c.request(key(1), &lib, &tech, || {});
        c.reset();
        let (lib, _) = poly_wire(200);
        c.request(key(2), &lib, &tech, || {});
        wait(&mut c);
        assert!(c.is_current(key(2)));
        assert!(c.report().unwrap().violations.is_empty());
    }

    #[test]
    fn a_check_that_cannot_run_says_why() {
        let tech = Arc::new(iclp_tech::bundled("iclp-edu").unwrap());
        let mut doc = Document::new(Library::new("coarse", 100));
        let mut ed = doc.edit("cell");
        let cell = ed.create_cell("c").unwrap();
        ed.commit();
        let mut c = Checker::new();
        let key = Key {
            design: 1,
            revision: 0,
            cell,
        };
        c.request(key, doc.library(), &tech, || {});
        wait(&mut c);
        assert!(c.result().unwrap().unwrap_err().contains("database units"));
    }
}
