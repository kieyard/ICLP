// SPDX-License-Identifier: GPL-2.0-or-later
//! The rule editor: a technology of your own, with rules that you write and try
//! out on small examples.

use crate::techs::{self, Techs};
use eframe::egui::{self, Color32, RichText};
use iclp_academy::{Player, RuleTask, Trial, Written};
use iclp_edit::{EditSession, Item};
use iclp_geom::{Rect, Region};
use iclp_tech::own::{ExampleText, LayerText, OwnTech, RULE_KINDS, RuleText, pretty, rule_texts};
use iclp_tech::{Example, Technology};
use std::path::{Path, PathBuf};

/// An example with more rectangles than this isn't a small one.
const MOST_SHAPES: usize = 200;

/// How tall a menu can be: room for every layer of a small process.
const MENU: f32 = 400.0;

/// The colour of a new layer.
const NEW_COLOR: [u8; 3] = [0, 160, 160];

/// Where the rule in the form came from.
#[derive(Debug, Clone, PartialEq)]
enum From {
    New,
    /// It is a rule of this technology, called this.
    Own(String),
    /// It is a rule of the technology that this one builds on.
    Base(Box<RuleText>),
}

#[derive(Debug, Clone, PartialEq)]
enum Form {
    Rule(RuleText, From),
    /// A layer, and what it is called in the file.
    Layer(LayerText, Option<String>),
}

/// A technology of one's own that is open.
struct Open {
    file: PathBuf,
    own: OwnTech,
    /// Its rules, those of the technology it builds on included.
    rules: Vec<RuleText>,
    /// The rules of the one that it builds on.
    base: Vec<RuleText>,
    /// Rules with an example that doesn't turn out as it should.
    wrong: Vec<String>,
}

/// What came of trying a form out.
type Tried = Result<Vec<bool>, String>;

#[derive(Default)]
pub struct RuleEditor {
    /// Whether the panel shows.
    pub on: bool,
    open: Option<Open>,
    /// Why the file can't be changed here.
    unreadable: Option<String>,
    /// What to call a new technology.
    name: String,
    form: Option<Form>,
    /// What the form was when it was opened.
    start: Option<Form>,
    /// The last form that was tried out.
    tried: Option<(Form, Tried)>,
    /// Asking whether to remove what is in the form.
    removing: bool,
    problem: Option<String>,
}

/// What the app has to do.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// Use this technology for the open design.
    Use(String),
    /// The technology has changed.
    Changed(Box<Technology>),
}

/// The text of a file, and everything the panel shows of it.
fn open(file: &Path) -> Result<Open, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    parse(file, OwnTech::read(&text).map_err(|e| e.to_string())?)
}

fn parse(file: &Path, own: OwnTech) -> Result<Open, String> {
    let beside = file.parent().unwrap_or(Path::new(""));
    let source = |name: &str| iclp_tech::own::find_source(name, &[beside]);
    let read = |text: &str| rule_texts(text, &source).map_err(|e| e.to_string());
    let base = own.base().and_then(source);
    let mut base = base.map_or(Ok(Vec::new()), |text| read(&text))?;
    base.sort_by(|a, b| a.id.cmp(&b.id));
    let wrong = techs::read(&own.text(), file).map_or(Vec::new(), |tech| {
        let found = iclp_drc::wrong_examples(&tech).unwrap_or_default();
        found.iter().map(|w| tech.rules[w.0].id.clone()).collect()
    });
    Ok(Open {
        wrong,
        file: file.to_path_buf(),
        rules: read(&own.text())?,
        base,
        own,
    })
}

/// The file with what is in the form.
fn with(own: &OwnTech, form: &Form) -> OwnTech {
    let mut own = own.clone();
    match form {
        Form::Rule(rule, From::New) => own.set_rule(rule, None),
        Form::Rule(rule, From::Own(was)) => own.set_rule(rule, Some(was)),
        Form::Rule(rule, From::Base(old)) => own.change_rule(rule, old),
        Form::Layer(layer, was) => own.set_layer(layer, was.as_deref()),
    }
    own
}

/// Whether each example of the rule in the form turns out as it should.
fn try_out(open: &Open, form: &Form) -> Tried {
    let (id, taken) = match form {
        Form::Rule(r, from) => {
            let mut others = open.rules.iter().chain(&open.base);
            let free = match from {
                From::New => others.all(|o| o.id != r.id),
                From::Own(was) => r.id == *was || others.all(|o| o.id != r.id),
                From::Base(_) => true,
            };
            (&r.id, !free)
        }
        // The technology itself finds two layers with one name.
        Form::Layer(l, _) => (&l.name, false),
    };
    if id.trim().is_empty() {
        return Err("Give it a name.".into());
    }
    if taken {
        return Err(format!("There is already a rule called {id}."));
    }
    let tech = techs::read(&with(&open.own, form).text(), &open.file)?;
    let Form::Rule(rule, _) = form else {
        return Ok(Vec::new());
    };
    let Some(i) = tech.rules.iter().position(|r| r.id == rule.id.trim()) else {
        return Err("This rule can't be found in the file.".into());
    };
    let try_one = |e: &Example| {
        let found = iclp_drc::try_rule(&tech, i, e).map_err(|e| e.to_string())?;
        Ok(found.is_empty() == e.keeps)
    };
    tech.rules[i].examples.iter().map(try_one).collect()
}

/// What a person can read of an error about a whole file.
fn plain(problem: &str) -> String {
    let lines = problem.lines().filter_map(|l| l.strip_prefix("  - "));
    let lines: Vec<&str> = lines.collect();
    match lines.is_empty() {
        true => problem.to_owned(),
        false => lines.join("\n"),
    }
}

/// What is drawn, as an example for a rule: the selected shapes or, if there are
/// none, everything. Its lower left corner becomes the origin.
fn drawn(session: &EditSession, tech: &Technology) -> Result<Vec<(String, Rect)>, String> {
    let lib = session.library();
    let cell = session.cell();
    let diagonal = "Rules can't be tried on diagonal edges yet.";
    let picked = session.selection().iter().filter_map(|item| match item {
        Item::Shape(id) => lib.cell(cell)?.shape(id),
        _ => None,
    });
    let mut picked = picked.peekable();
    let mut out = Vec::new();
    if picked.peek().is_some() {
        for (layer, shape) in picked {
            let region = shape.to_region().ok_or(diagonal)?;
            add(&mut out, lib.layer_name(layer), &region);
        }
    } else {
        for (layer, name) in lib.layer_names() {
            let region = lib.region(cell, layer).map_err(|_| diagonal)?;
            add(&mut out, Some(name), &region);
        }
    }
    out.retain(|(name, _)| tech.layer(name).is_some());
    let all = out.iter().map(|o| o.1).reduce(|a, b| a.union_bbox(&b));
    let all = all.ok_or("There is nothing on the canvas. Draw a small example first.")?;
    if out.len() > MOST_SHAPES {
        return Err(
            "That's a lot for an example. Select a few shapes, or draw something small.".into(),
        );
    }
    for (_, r) in &mut out {
        *r = Rect::new(r.x0 - all.x0, r.y0 - all.y0, r.x1 - all.x0, r.y1 - all.y0);
    }
    Ok(out)
}

fn add(out: &mut Vec<(String, Rect)>, layer: Option<&str>, region: &Region) {
    if let Some(layer) = layer {
        out.extend(region.rects().map(|r| (layer.to_owned(), r)));
    }
}

impl RuleEditor {
    /// Another design is open, whose technology is in `file` if it's someone's
    /// own.
    pub fn follow(&mut self, file: Option<&Path>) {
        self.form = None;
        self.name.clear();
        self.removing = false;
        self.problem = None;
        self.unreadable = None;
        self.open = None;
        match file.map(open) {
            Some(Ok(open)) => self.open = Some(open),
            Some(Err(e)) => self.unreadable = Some(e),
            None => {}
        }
    }

    /// Whether something in the form hasn't been saved.
    pub fn unsaved(&self) -> bool {
        self.form.is_some() && self.form != self.start
    }

    /// Changes the file, unless it wouldn't work afterwards.
    fn change(&mut self, edit: impl FnOnce(&mut OwnTech)) -> Option<Action> {
        let file = self.open.as_ref()?.file.clone();
        let write = || -> Result<Technology, String> {
            // It may have been changed in a text editor since.
            let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
            let mut own = OwnTech::read(&text).map_err(|e| e.to_string())?;
            edit(&mut own);
            let tech = techs::read(&own.text(), &file)?;
            let next = parse(&file, own)?;
            iclp_io::replace_file(&file, next.own.text().as_bytes()).map_err(|e| e.to_string())?;
            self.open = Some(next);
            Ok(tech)
        };
        match write() {
            Ok(tech) => {
                self.form = None;
                self.removing = false;
                self.problem = None;
                self.tried = None;
                Some(Action::Changed(Box::new(tech)))
            }
            Err(e) => {
                self.problem = Some(format!("Nothing was saved. {}", plain(&e)));
                None
            }
        }
    }

    /// Shows the panel.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        session: &EditSession,
        tech: &Technology,
        techs: &Techs,
        tech_file: Option<&Path>,
        beside: Option<&Path>,
    ) -> Option<Action> {
        ui.horizontal(|ui| {
            ui.heading("My rules");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    self.on = false;
                }
            });
        });
        let area = egui::ScrollArea::vertical().auto_shrink(false);
        let shown = area.show(ui, |ui| {
            let action = match (&self.unreadable, &self.open, &self.form) {
                (Some(e), ..) => {
                    ui.label(format!("{} can't be changed here: {e}", tech.name));
                    None
                }
                (None, None, _) => self.start(ui, tech, techs, tech_file, beside),
                (None, Some(_), None) => self.lists(ui, tech, session),
                (None, Some(_), Some(_)) => self.form(ui, tech, session),
            };
            if let Some(e) = &self.problem {
                ui.add_space(6.0);
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            action
        });
        shown.inner
    }

    /// Offers to make a technology, or to use one.
    fn start(
        &mut self,
        ui: &mut egui::Ui,
        tech: &Technology,
        techs: &Techs,
        tech_file: Option<&Path>,
        beside: Option<&Path>,
    ) -> Option<Action> {
        ui.label(format!(
            "The rules of {0} stay as they are, because the lessons and other people's designs \
             need them. You can make a technology of your own that builds on {0}. It starts with \
             all of its rules, and you can add to them and change them.",
            tech.name
        ));
        ui.add_space(8.0);
        if techs.folder.is_none() {
            ui.label("ICLP can't find a folder to keep it in.");
            return None;
        }
        if self.name.is_empty() {
            self.name = free("my-tech", |n| techs.is_taken(n, beside));
        }
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(150.0));
        });
        let mut action = None;
        if ui.button("Make it and use it here").clicked() {
            match techs.create(self.name.trim(), &tech.name, tech_file, beside) {
                Ok(_) => action = Some(Action::Use(std::mem::take(&mut self.name))),
                Err(e) => self.problem = Some(e),
            }
        }
        let fits = |name: &String| {
            let (other, _) = techs.find(name, None)?.ok()?;
            let same = other.root == tech.root && other.dbu_per_micron == tech.dbu_per_micron;
            same.then(|| name.clone())
        };
        let own: Vec<String> = techs.own().iter().filter_map(fits).collect();
        if !own.is_empty() {
            ui.add_space(10.0);
            ui.label("Or use one that you have for this design:");
            for name in own {
                if ui.button(&name).clicked() {
                    action = Some(Action::Use(name));
                }
            }
        }
        action
    }

    /// Lists the rules and layers.
    fn lists(
        &mut self,
        ui: &mut egui::Ui,
        tech: &Technology,
        session: &EditSession,
    ) -> Option<Action> {
        let open = self.open.as_ref()?;
        let base = open.own.base().unwrap_or("another technology").to_owned();
        ui.label(
            RichText::new(format!("{} builds on {base}.", tech.name))
                .small()
                .weak(),
        );
        ui.add_space(6.0);
        let mut next = None;
        let mut back = None;
        let ids = open.own.rule_ids();
        let from = |r: &RuleText| match open.base.iter().find(|b| b.id == r.id) {
            Some(old) => From::Base(Box::new(old.clone())),
            None => From::Own(r.id.clone()),
        };
        let mut own = open.rules.iter().filter(|r| ids.contains(&r.id)).peekable();
        if own.peek().is_none() {
            ui.label("You haven't written any rules yet.");
        }
        for r in own {
            let from = from(r);
            let what = match from {
                From::Base(_) => " (changed)",
                _ => "",
            };
            if row(ui, &format!("{}{what}", r.id), &r.summary) {
                next = Some(Form::Rule(r.clone(), from));
            }
            if open.wrong.contains(&r.id) {
                let red = ui.visuals().error_fg_color;
                ui.colored_label(red, "An example doesn't turn out as it should");
            }
        }
        if ui.button("New rule").clicked() {
            let lib = session.library();
            let layer = lib.layer_name(session.active_layer()).unwrap_or("");
            let mut rule = RuleText {
                id: free("my.rule", |id| open.rules.iter().any(|r| r.id == id)),
                kind: "width".into(),
                layer: layer.to_owned(),
                amount: match tech.lambda {
                    Some(_) => "4 lambda".into(),
                    None => "0.5 um".into(),
                },
                ..RuleText::default()
            };
            rule.summary = rule.plain_summary();
            next = Some(Form::Rule(rule, From::New));
        }

        ui.add_space(10.0);
        ui.strong("Layers worked out from others");
        for l in open.own.layers() {
            if row(ui, &l.name, &l.formula) {
                next = Some(Form::Layer(l.clone(), Some(l.name)));
            }
        }
        if ui.button("New layer").clicked() {
            let [r, g, b] = NEW_COLOR;
            let layer = LayerText {
                name: free("my_layer", |n| tech.any_layer(n).is_some()),
                color: format!("#{r:02X}{g:02X}{b:02X}"),
                ..LayerText::default()
            };
            next = Some(Form::Layer(layer, None));
        }

        ui.add_space(10.0);
        let out = open.own.left_out();
        egui::CollapsingHeader::new(format!("Rules of {base}"))
            .default_open(false)
            .show(ui, |ui| {
                ui.label(RichText::new("Click one to change it.").small().weak());
                for r in &open.base {
                    if out.contains(&r.id) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&r.id).strikethrough().weak());
                            if ui.small_button("Take back").clicked() {
                                back = Some(r.id.clone());
                            }
                        });
                    } else if row(ui, &r.id, &r.summary) {
                        let now = open.rules.iter().find(|o| o.id == r.id).unwrap_or(r);
                        next = Some(Form::Rule(now.clone(), From::Base(Box::new(r.clone()))));
                    }
                }
            });
        if next.is_some() {
            self.start.clone_from(&next);
            self.form = next;
            self.problem = None;
        }
        back.and_then(|id| self.change(|own| own.leave_out(&id, false)))
    }

    /// Shows what is being written.
    fn form(
        &mut self,
        ui: &mut egui::Ui,
        tech: &Technology,
        session: &EditSession,
    ) -> Option<Action> {
        let (Some(open), Some(form)) = (&self.open, &mut self.form) else {
            return None;
        };
        if self.tried.as_ref().is_none_or(|t| t.0 != *form) {
            self.tried = Some((form.clone(), try_out(open, form)));
        }
        let tried = self.tried.as_ref().map(|t| &t.1);
        let new = matches!(form, Form::Rule(_, From::New) | Form::Layer(_, None));
        let base = match form {
            Form::Rule(r, From::Base(old)) => Some((r.id.clone(), *r != **old)),
            _ => None,
        };
        match form {
            Form::Rule(rule, from) => {
                let old = rule.clone();
                rule_fields(ui, tech, rule, from);
                follow_summary(&old, rule);
                if let Err(e) = examples(ui, tech, session, rule, tried) {
                    self.problem = Some(e);
                }
            }
            Form::Layer(layer, _) => layer_fields(ui, tech, layer),
        }
        ui.add_space(6.0);
        let ready = match tried {
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, plain(e));
                false
            }
            _ => true,
        };
        let unsaved = self.unsaved();
        let mut action = None;
        let form = self.form.clone()?;
        ui.horizontal(|ui| {
            let save = ui.add_enabled(ready && (unsaved || new), egui::Button::new("Save"));
            if save.clicked() {
                action = self.change(|own| *own = with(own, &form));
            }
            let word = if unsaved { "Cancel" } else { "Back" };
            if ui.button(word).clicked() {
                self.form = None;
                self.removing = false;
                self.problem = None;
            }
        });
        if new || action.is_some() || self.form.is_none() {
            return action;
        }
        if let Some((id, changed)) = base {
            ui.horizontal(|ui| {
                if changed && ui.button("Put back the old rule").clicked() {
                    action = self.change(|own| own.remove_rule(&id));
                }
                let tip = "Your technology does without this rule. You can take it back later.";
                if ui
                    .button("Leave this rule out")
                    .on_hover_text(tip)
                    .clicked()
                {
                    action = self.change(|own| own.leave_out(&id, true));
                }
            });
        } else if self.removing {
            ui.horizontal(|ui| {
                ui.label("Remove it for good?");
                if ui.button("Remove").clicked() {
                    action = self.change(|own| match &form {
                        Form::Rule(_, From::Own(was)) => own.remove_rule(was),
                        Form::Layer(_, Some(was)) => own.remove_layer(was),
                        _ => {}
                    });
                }
                if ui.button("Keep").clicked() {
                    self.removing = false;
                }
            });
        } else if ui.button("Remove…").clicked() {
            self.removing = true;
        }
        action
    }
}

/// A name that isn't taken: `name`, `name2` and so on.
fn free(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let more = (2..).map(|n| format!("{name}{n}"));
    let mut all = std::iter::once(name.to_owned()).chain(more);
    all.find(|n| !taken(n)).unwrap_or_default()
}

fn row(ui: &mut egui::Ui, name: &str, about: &str) -> bool {
    let mut text = egui::text::LayoutJob::default();
    let style = ui.style();
    let font = |s| egui::TextStyle::resolve(&s, style);
    let color = ui.visuals().text_color();
    let format = egui::TextFormat::simple(font(egui::TextStyle::Monospace), color);
    text.append(name, 0.0, format);
    if !about.is_empty() {
        let weak = ui.visuals().weak_text_color();
        let format = egui::TextFormat::simple(font(egui::TextStyle::Small), weak);
        text.append(&format!("\n{about}"), 0.0, format);
    }
    let button = egui::Button::selectable(false, text)
        .wrap()
        .min_size(egui::vec2(ui.available_width(), 0.0));
    ui.add(button).clicked()
}

/// Keeps the sentence about a rule in step with its numbers, unless the author
/// has other words for it.
fn follow_summary(old: &RuleText, rule: &mut RuleText) {
    if rule.summary != old.summary {
        return;
    }
    if rule.summary.is_empty() || rule.summary == old.plain_summary() {
        rule.summary = rule.plain_summary();
    } else if rule.amount != old.amount {
        // Someone else's words, with the old number in them.
        let (from, to) = (pretty(&old.amount), pretty(&rule.amount));
        let digit = |c: char| c.is_ascii_digit() || c == '.';
        if let Some((before, after)) = rule.summary.split_once(&from)
            && !from.is_empty()
            && !before.ends_with(digit)
        {
            rule.summary = format!("{before}{to}{after}");
        }
    }
}

fn layer_names(tech: &Technology) -> Vec<&str> {
    let drawn = tech.layers.iter().map(|l| l.name.as_str());
    drawn
        .chain(tech.derived.iter().map(|d| d.name.as_str()))
        .collect()
}

fn choose_layer(ui: &mut egui::Ui, tech: &Technology, id: &str, value: &mut String, none: bool) {
    let shown = match value.as_str() {
        "" if none => "other shapes on it",
        "" => "choose a layer",
        name => name,
    };
    egui::ComboBox::from_id_salt(id)
        .height(MENU)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            if none {
                ui.selectable_value(value, String::new(), "other shapes on it");
            }
            for name in layer_names(tech) {
                ui.selectable_value(value, name.to_owned(), name);
            }
        });
}

/// A number and its unit.
fn amount(ui: &mut egui::Ui, tech: &Technology, rule: &mut RuleText) {
    let end = rule
        .amount
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rule.amount.len());
    let (number, unit) = rule.amount.split_at(end);
    let (mut number, mut unit) = (number.to_owned(), unit.trim().to_owned());
    let mut units: Vec<(&str, &str)> = match rule.is_area() {
        true => vec![("lambda2", "λ²"), ("um2", "µm²"), ("nm2", "nm²")],
        false => vec![("lambda", "λ"), ("um", "µm"), ("nm", "nm")],
    };
    if tech.lambda.is_none() {
        units.remove(0);
    }
    if !units.iter().any(|u| u.0 == unit) {
        // From a length to an area or back, or written another way.
        let start = |u: &str| u.chars().next();
        let like = units
            .iter()
            .find(|u| start(u.0) == start(&unit) || u.1 == unit);
        unit = like.unwrap_or(&units[0]).0.to_owned();
    }
    ui.horizontal(|ui| {
        let edit = egui::TextEdit::singleline(&mut number).desired_width(50.0);
        ui.add(edit);
        number.retain(|c| c.is_ascii_digit() || c == '.');
        let shown = units.iter().find(|u| u.0 == unit).map_or("", |u| u.1);
        egui::ComboBox::from_id_salt("unit of a rule")
            .selected_text(shown)
            .width(50.0)
            .show_ui(ui, |ui| {
                for (value, name) in &units {
                    ui.selectable_value(&mut unit, (*value).to_owned(), *name);
                }
            });
    });
    rule.amount = format!("{number} {unit}");
}

/// The words for the settings of each kind of rule.
fn words(kind: &str) -> (&'static str, &'static str, &'static str) {
    match kind {
        "width" => ("Layer", "", "At least"),
        "spacing" => ("Layer", "Away from", "At least"),
        "enclosure" => ("Layer inside", "Layer around it", "At least"),
        "extension" => ("Layer", "Goes on past", "At least"),
        "exact_size" => ("Layer", "", "Each side"),
        _ => ("Layer", "", "At least"),
    }
}

/// How much of a rule can be changed.
#[derive(Clone, Copy, PartialEq)]
enum Free {
    /// Everything.
    All,
    /// Everything but its name, which is part of the task.
    ButName,
    /// Only the amount: the rest belongs to the technology underneath.
    Amount,
}

/// What a rule checks, and on which layers.
fn settings(ui: &mut egui::Ui, tech: &Technology, rule: &mut RuleText, open: Free) {
    let fixed = open == Free::Amount;
    let title = |kind: &str| match RULE_KINDS.iter().find(|k| k.0 == kind) {
        Some(k) => k.1.to_owned(),
        None if kind.is_empty() => "Choose…".to_owned(),
        None => kind.to_owned(),
    };
    if open != Free::All {
        ui.strong(&rule.id);
    }
    egui::Grid::new("rule fields")
        .num_columns(2)
        .show(ui, |ui| {
            if open == Free::All {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut rule.id).desired_width(170.0));
                ui.end_row();
            }
            if !fixed {
                ui.label("Checks that");
                egui::ComboBox::from_id_salt("kind of rule")
                    .height(MENU)
                    .selected_text(title(&rule.kind))
                    .width(170.0)
                    .show_ui(ui, |ui| {
                        for (kind, about) in RULE_KINDS {
                            ui.selectable_value(&mut rule.kind, kind.to_owned(), about);
                        }
                    });
                ui.end_row();
                let (layer, other, _) = words(&rule.kind);
                ui.label(layer);
                choose_layer(ui, tech, "layer of a rule", &mut rule.layer, false);
                ui.end_row();
                if rule.has_other() {
                    ui.label(other);
                    let none = rule.kind == "spacing";
                    choose_layer(ui, tech, "other layer of a rule", &mut rule.other, none);
                    ui.end_row();
                } else {
                    rule.other.clear();
                }
            }
            if rule.has_amount() {
                ui.label(words(&rule.kind).2);
                amount(ui, tech, rule);
                ui.end_row();
            } else {
                rule.amount.clear();
            }
        });
    if fixed {
        // The rest of it belongs to the technology underneath.
    } else if rule.kind == "landing" {
        ui.label("May lie on");
        ui.horizontal_wrapped(|ui| {
            for name in layer_names(tech) {
                let mut on = rule.on.iter().any(|n| n == name);
                if name != rule.layer && ui.checkbox(&mut on, name).changed() {
                    match on {
                        true => rule.on.push(name.to_owned()),
                        false => rule.on.retain(|n| n != name),
                    }
                }
            }
        });
    } else {
        rule.on.clear();
    }
    if !fixed && rule.kind == "enclosure" {
        let tip = "For layers that can be on one of several others, as contacts can be on \
                   diffusion or poly";
        ui.checkbox(&mut rule.where_overlapping, "Only where the two overlap")
            .on_hover_text(tip);
    } else if !fixed {
        rule.where_overlapping = false;
    }
}

fn rule_fields(ui: &mut egui::Ui, tech: &Technology, rule: &mut RuleText, from: &From) {
    let open = match from {
        From::Base(_) => Free::Amount,
        _ => Free::All,
    };
    settings(ui, tech, rule, open);
    for (label, hint, text) in [
        ("The rule in one line", "", &mut rule.summary),
        (
            "Why it matters",
            "What goes wrong on the chip if someone breaks it?",
            &mut rule.why,
        ),
        ("How to fix it", "What should they change?", &mut rule.fix),
    ] {
        ui.add_space(4.0);
        ui.label(label);
        let edit = egui::TextEdit::multiline(text)
            .desired_rows(2)
            .hint_text(hint)
            .desired_width(f32::INFINITY);
        ui.add(edit);
    }
}

/// The form for a rule that a lesson asks for.
pub struct TaskForm {
    /// What is in the form.
    pub written: Written,
    /// The lesson's technology with the layer of the task, to choose layers
    /// from and draw pictures with.
    tech: Technology,
    /// What was last tried out on the learner's own examples.
    tried: Option<(Written, Tried)>,
    /// What was last tried out on the hidden ones.
    tested: Option<Written>,
    problem: Option<String>,
}

impl TaskForm {
    pub fn new(task: &RuleTask, tech: &Technology) -> Self {
        TaskForm {
            written: task.given.clone(),
            // Lessons are only loaded if this can be done.
            tech: task.solution.technology(tech).unwrap_or(tech.clone()),
            tried: None,
            tested: None,
            problem: None,
        }
    }

    /// Fills in the model answer, to be tested straight away.
    pub fn solve(&mut self, task: &RuleTask) -> &Written {
        self.problem = None;
        self.written = task.solution.clone();
        self.tested = Some(self.written.clone());
        &self.written
    }

    /// Shows the form. Returns true when the learner wants it tested.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        player: &Player,
        tech: &Technology,
        session: &EditSession,
    ) -> bool {
        let Some(task) = player.task() else {
            return false;
        };
        ui.add_space(6.0);
        if let Some(layer) = &mut self.written.layer {
            ui.horizontal(|ui| {
                ui.strong(&layer.name);
                ui.label("is a layer of its own, where:");
            });
            let edit = egui::TextEdit::singleline(&mut layer.formula)
                .hint_text("poly and ndiff")
                .desired_width(f32::INFINITY);
            ui.add(edit);
            ui.add_space(6.0);
        }
        let rule = &mut self.written.rule;
        settings(ui, &self.tech, rule, Free::ButName);
        rule.summary = rule.plain_summary();
        if self.written.missing().is_none() {
            ui.label(RichText::new(&self.written.rule.summary).weak());
        }
        if task.why {
            ui.add_space(4.0);
            ui.label("Why it matters");
            let edit = egui::TextEdit::multiline(&mut self.written.rule.why)
                .desired_rows(3)
                .hint_text("What goes wrong on the chip if someone breaks it?")
                .desired_width(f32::INFINITY);
            ui.add(edit);
        }
        if task.examples {
            if self.tried.as_ref().is_none_or(|t| t.0 != self.written) {
                let own = self.written.rule.examples.iter();
                let tried = self.written.judge(own, tech);
                self.tried = Some((self.written.clone(), tried));
            }
            let tried = self.tried.as_ref().map(|t| &t.1);
            let rule = &mut self.written.rule;
            if let Err(e) = examples(ui, &self.tech, session, rule, tried) {
                self.problem = Some(e);
            }
        }
        ui.add_space(8.0);
        let test = ui.button("Test my rule").clicked();
        if test {
            self.tested = Some(self.written.clone());
            self.problem = None;
        }
        if let Some(problem) = &self.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        // What was wrong with a rule says nothing about the next one.
        if test || self.tested.as_ref() != Some(&self.written) {
            return test;
        }
        match player.tested() {
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, plain(e));
            }
            Some(Ok(tested)) => {
                let all = task.trials.iter().zip(&tested.trials);
                // One thing to think about at a time.
                if let Some((trial, _)) = all.into_iter().find(|t| !t.1) {
                    ui.add_space(4.0);
                    self.surprise(ui, trial);
                }
            }
            None => {}
        }
        false
    }

    /// Shows a hidden layout that the rule is wrong about.
    fn surprise(&self, ui: &mut egui::Ui, trial: &Trial) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong(match trial.example.keeps {
                true => "This is fine, but your rule finds a problem:",
                false => "This is a mistake, but your rule finds nothing:",
            });
            picture(ui, &self.tech, &trial.example);
            crate::academy::text(ui, &trial.about);
        });
    }
}

fn layer_fields(ui: &mut egui::Ui, tech: &Technology, layer: &mut LayerText) {
    egui::Grid::new("layer fields")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut layer.name).desired_width(170.0));
            ui.end_row();
            ui.label("Is where");
            let edit = egui::TextEdit::singleline(&mut layer.formula)
                .hint_text("poly and ndiff")
                .desired_width(170.0);
            ui.add(edit);
            ui.end_row();
            ui.label("Colour");
            let hex = |s: &str| u32::from_str_radix(s.get(1..7)?, 16).ok();
            let [_, r, g, b] = hex(&layer.color).unwrap_or(0).to_be_bytes();
            let mut color = [r, g, b];
            if ui.color_edit_button_srgb(&mut color).changed() {
                let [r, g, b] = color;
                layer.color = format!("#{r:02X}{g:02X}{b:02X}");
            }
            ui.end_row();
        });
    ui.label(
        RichText::new(format!(
            "Join layers with “and”, “or” and “not”, and use brackets to mix them: “poly and \
             (ndiff or pdiff)”. The layers are: {}.",
            layer_names(tech).join(", ")
        ))
        .small()
        .weak(),
    );
    ui.add_space(4.0);
    ui.label("What it is");
    let edit = egui::TextEdit::multiline(&mut layer.description)
        .desired_rows(2)
        .desired_width(f32::INFINITY);
    ui.add(edit);
}

/// Lists the examples of a rule, with whether each turns out as it should.
fn examples(
    ui: &mut egui::Ui,
    tech: &Technology,
    session: &EditSession,
    rule: &mut RuleText,
    tried: Option<&Tried>,
) -> Result<(), String> {
    ui.add_space(8.0);
    ui.strong("Try it out");
    let mut remove = None;
    for (i, e) in rule.examples.iter().enumerate() {
        ui.horizontal(|ui| {
            picture(ui, tech, e);
            ui.vertical(|ui| {
                let right = tried.and_then(|t| t.as_ref().ok()?.get(i).copied());
                let (what, bad) = match e.keeps {
                    true => ("Should be fine", "But the rule finds a problem"),
                    false => ("Should be caught", "But the rule finds nothing"),
                };
                ui.label(what);
                match right {
                    Some(true) => {
                        ui.colored_label(green(ui), "It is");
                    }
                    Some(false) => {
                        ui.colored_label(ui.visuals().error_fg_color, bad);
                    }
                    None => {}
                }
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        rule.examples.remove(i);
    }
    let has = |keeps| rule.examples.iter().any(|e| e.keeps == keeps);
    let advice = match (has(true), has(false)) {
        (false, false) => {
            "Draw something small on the canvas that keeps the rule, and add it here. Then do the \
             same with something that breaks it. The selected shapes are added or, if there are \
             none, everything."
        }
        (true, false) => "Now draw something that breaks the rule, and add it too.",
        (false, true) => "Now draw something that keeps the rule, and add it too.",
        (true, true) => "",
    };
    if !advice.is_empty() {
        ui.label(RichText::new(advice).small().weak());
    }
    let mut result = Ok(());
    ui.horizontal(|ui| {
        for (keeps, label) in [(true, "Add as fine"), (false, "Add as a mistake")] {
            if ui.button(label).clicked() {
                let step = tech.example_step() as f64;
                let to_text = |(layer, r): (String, Rect)| {
                    (layer, [r.x0, r.y0, r.x1, r.y1].map(|v| v as f64 / step))
                };
                result = drawn(session, tech).map(|shapes| {
                    let shapes = shapes.into_iter().map(to_text).collect();
                    rule.examples.push(ExampleText { keeps, shapes });
                });
            }
        }
    });
    result
}

fn green(ui: &egui::Ui) -> Color32 {
    match ui.visuals().dark_mode {
        true => Color32::from_rgb(110, 200, 120),
        false => Color32::from_rgb(20, 120, 50),
    }
}

fn picture(ui: &mut egui::Ui, tech: &Technology, e: &ExampleText) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(84.0, 60.0), egui::Sense::hover());
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 3.0, ui.visuals().extreme_bg_color);
    let edge = |i: usize, start: f64, pick: fn(f64, f64) -> f64| {
        let edges = e.shapes.iter().map(|s| s.1[i]);
        edges.fold(start, pick)
    };
    let (x0, y0) = (edge(0, f64::MAX, f64::min), edge(1, f64::MAX, f64::min));
    let (x1, y1) = (edge(2, f64::MIN, f64::max), edge(3, f64::MIN, f64::max));
    let room = area.shrink(5.0);
    let scale = (f64::from(room.width()) / (x1 - x0)).min(f64::from(room.height()) / (y1 - y0));
    let middle = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let at = |x: f64, y: f64| {
        let c = room.center();
        egui::pos2(
            c.x + ((x - middle.0) * scale) as f32,
            c.y - ((y - middle.1) * scale) as f32,
        )
    };
    for (layer, [x0, y0, x1, y1]) in &e.shapes {
        let color = tech.layer(layer).map(|l| tech.layer_style(l).color);
        let color = color.map_or(Color32::GRAY, |c| Color32::from_rgb(c.r, c.g, c.b));
        let r = egui::Rect::from_two_pos(at(*x0, *y0), at(*x1, *y1));
        painter.rect(
            r,
            0.0,
            color.gamma_multiply(0.5),
            egui::Stroke::new(1.0, color),
            egui::StrokeKind::Inside,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_db::Library;

    fn techs(name: &str) -> Techs {
        let dir = std::env::temp_dir().join(format!("iclp-rules-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Techs { folder: Some(dir) }
    }

    fn wide() -> RuleText {
        RuleText {
            id: "my.wide".into(),
            kind: "width".into(),
            layer: "metal2".into(),
            amount: "4 lambda".into(),
            ..RuleText::default()
        }
    }

    fn editor(name: &str) -> (RuleEditor, PathBuf) {
        let file = techs(name).create("mine", "iclp-edu", None, None).unwrap();
        let mut editor = RuleEditor::default();
        editor.follow(Some(&file));
        (editor, file)
    }

    fn example(keeps: bool, width: f64) -> ExampleText {
        ExampleText {
            keeps,
            shapes: vec![("metal2".into(), [0.0, 0.0, width, 20.0])],
        }
    }

    #[test]
    fn a_rule_is_tried_out_before_it_is_saved() {
        let (mut editor, file) = editor("try");
        let mut rule = wide();
        rule.examples = vec![example(true, 4.0), example(false, 3.0), example(false, 5.0)];
        let form = Form::Rule(rule.clone(), From::New);
        let open = editor.open.as_ref().unwrap();
        assert_eq!(try_out(open, &form), Ok(vec![true, true, false]));
        // Mistakes in the form are explained in terms of the form.
        let wrong = |change: fn(&mut RuleText)| {
            let mut r = wide();
            change(&mut r);
            plain(&try_out(open, &Form::Rule(r, From::New)).unwrap_err())
        };
        assert!(wrong(|r| r.id.clear()).contains("name"));
        assert!(wrong(|r| r.id = "metal2.width".into()).contains("already"));
        assert!(wrong(|r| r.amount = " lambda".into()).contains("number"));
        assert!(wrong(|r| r.layer.clear()).starts_with("rule \"my.wide\""));

        let saved = editor.change(|own| *own = with(own, &form));
        let Some(Action::Changed(tech)) = saved else {
            panic!("{:?}", editor.problem);
        };
        assert!(tech.rule("my.wide").is_some() && tech.name == "mine");
        assert_eq!(
            techs::read(&std::fs::read_to_string(&file).unwrap(), &file),
            Ok(*tech)
        );
        // It is its own rule now, so its name isn't taken.
        let open = editor.open.as_ref().unwrap();
        assert_eq!(open.wrong, ["my.wide"]);
        let again = Form::Rule(rule, From::Own("my.wide".into()));
        assert!(try_out(open, &again).is_ok());
    }

    #[test]
    fn a_change_that_would_break_the_file_is_not_saved() {
        let (mut editor, file) = editor("break");
        // Someone changes the file in the meantime. Their change stays.
        let note = "# My note\n";
        let text = std::fs::read_to_string(&file).unwrap() + note;
        std::fs::write(&file, &text).unwrap();
        let layer = LayerText {
            name: "ends".into(),
            formula: "ndiff not poly".into(),
            color: "#00A0A0".into(),
            ..LayerText::default()
        };
        editor.change(|own| own.set_layer(&layer, None)).unwrap();
        let rule = RuleText {
            layer: "ends".into(),
            ..wide()
        };
        editor.form = Some(Form::Rule(rule.clone(), From::New));
        assert!(editor.unsaved());
        editor.change(|own| own.set_rule(&rule, None)).unwrap();
        assert!(!editor.unsaved());
        let before = std::fs::read_to_string(&file).unwrap();
        assert!(before.contains(note.trim()));
        // The rule needs the layer.
        assert_eq!(editor.change(|own| own.remove_layer("ends")), None);
        assert!(editor.problem.as_ref().unwrap().contains("\"ends\""));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    fn the_sentence_follows_the_numbers_until_the_author_writes_one() {
        let mut rule = wide();
        follow_summary(&wide(), &mut rule);
        assert_eq!(rule.summary, "Metal2 must be at least 4λ wide.");
        let old = rule.clone();
        rule.amount = "5 lambda".into();
        follow_summary(&old, &mut rule);
        assert_eq!(rule.summary, "Metal2 must be at least 5λ wide.");
        rule.summary = "Metal2: 5λ or 25λ.".into();
        let old = rule.clone();
        rule.amount = "6 lambda".into();
        follow_summary(&old, &mut rule);
        assert_eq!(rule.summary, "Metal2: 6λ or 25λ.");
        let old = rule.clone();
        rule.layer = "poly".into();
        follow_summary(&old, &mut rule);
        assert_eq!(rule.summary, old.summary);
    }

    #[test]
    fn examples_come_from_the_canvas() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let mut s = EditSession::open(Library::new("t", 1000), "metal1");
        assert!(drawn(&s, &tech).is_err());
        let shapes = [
            ("poly".to_owned(), Rect::new(500, 300, 700, 900)),
            ("metal1".to_owned(), Rect::new(600, 300, 1000, 500)),
        ];
        s.replace_all("draw", &shapes);
        let mut all = drawn(&s, &tech).unwrap();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(all[0], ("metal1".into(), Rect::new(100, 0, 500, 200)));
        assert_eq!(all[1], ("poly".into(), Rect::new(0, 0, 200, 600)));
    }
}
