// SPDX-License-Identifier: GPL-2.0-or-later
//! The schematic view: the symbols to choose from, and the drawing.

use crate::checker::Key;
use crate::cross::{Lit, Picked};
use crate::generate;
use crate::probe;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Shape, Stroke, Vec2};
use iclp_db::{MOST_WIRES, Schematic, Symbol, clean_wire_name};
use iclp_edit::{Copied, EditSession, Pointer, Turn};
use iclp_gen::Part;
use iclp_schematic::{Edit, Editor, Item, Piece, Stroke as Line, Tool, Wiring};
use iclp_sim::{Bus, Level};
use iclp_tech::Technology;
use std::collections::BTreeMap;

/// The fewest and most pixels that a step of the grid can take.
const ZOOM: (f64, f64) = (3.0, 90.0);
/// Below this, sizes and names would only be in the way.
const READABLE: f64 = 8.0;

/// How much thicker a line for several wires is.
const BUS: f32 = 2.2;

/// What is on a line in a simulation.
struct Value {
    /// The level, if all of its wires have the same.
    level: Option<Level>,
    /// The level, or the number that the wires are together.
    text: String,
}

impl Value {
    fn of(nets: &[usize], levels: &BTreeMap<usize, Level>) -> Option<Value> {
        let all = nets.iter().map(|n| levels.get(n).copied());
        let all: Vec<Level> = all.collect::<Option<_>>()?;
        let first = *all.first()?;
        if all.len() == 1 {
            let text = first.symbol().to_string();
            let level = Some(first);
            return Some(Value { level, text });
        }
        let bus = Bus {
            name: String::new(),
            pins: (0..all.len()).collect(),
        };
        let number = match all.len() {
            0..=64 => bus.number(|i| all[i].bit()),
            _ => None,
        };
        Some(Value {
            level: all.iter().all(|l| *l == first).then_some(first),
            text: number.map_or_else(|| "?".into(), |n| short(&bus.text(n))),
        })
    }
}

/// Without the zeros in front, as there is little room.
fn short(number: &str) -> String {
    match number.strip_prefix("0x") {
        Some(digits) => match digits.trim_start_matches('0') {
            "" => "0".into(),
            rest => format!("0x{rest}"),
        },
        None => number.to_owned(),
    }
}

fn copies_of(symbol: &Symbol) -> u32 {
    match symbol {
        Symbol::Cell { copies, .. } => *copies,
        _ => 1,
    }
}

/// What is being typed about the selected symbol.
struct Form {
    /// The state of the drawing it belongs to, and which symbol.
    of: (Key, usize),
    symbol: Symbol,
}

pub struct View {
    /// Whether it is shown in place of the layout.
    pub on: bool,
    editor: Editor,
    /// The point in the middle, in steps of the grid.
    center: [f64; 2],
    /// Pixels in a step.
    zoom: f64,
    /// Show everything in the next frame.
    fit: bool,
    /// The button went down on the drawing and is still held.
    held: bool,
    /// The state that the selection belongs to.
    seen: Option<Key>,
    form: Option<Form>,
    /// The transistors to choose from, with the last sizes typed, and which
    /// technology they are for.
    transistors: (String, Vec<(String, Symbol)>),
    /// The memories of a processor, and the technology they are for.
    memories: (String, Vec<(String, Copied)>),
    pin: String,
    name: String,
    /// The cell that is being placed, and its name.
    cell: Option<(String, Copied)>,
    wiring: Wiring,
    /// The cells in the drawing, with every copy.
    placed: usize,
    /// The wire under the pointer.
    pointed: Option<Vec<usize>>,
    /// A symbol that was clicked twice, to look inside.
    opened: Option<usize>,
}

impl Default for View {
    fn default() -> Self {
        View {
            on: false,
            editor: Editor::default(),
            center: [0.0, 0.0],
            zoom: 24.0,
            fit: true,
            held: false,
            seen: None,
            form: None,
            transistors: Default::default(),
            memories: Default::default(),
            pin: "A".into(),
            name: "n1".into(),
            cell: None,
            wiring: Wiring::default(),
            placed: 0,
            pointed: None,
            opened: None,
        }
    }
}

/// Every kind of transistor, twice as wide as it has to be.
fn transistors(tech: &Technology) -> Vec<(String, Symbol)> {
    let all = tech.devices.iter().map(|d| {
        let unit = 2 * tech.unit();
        let (w, l) = iclp_gen::smallest(tech, &d.name).unwrap_or((unit, unit));
        let part = Part::Transistor {
            device: d.name.clone(),
            width: 2 * w,
            length: l,
            fingers: 1,
        };
        let symbol = Symbol::Transistor {
            device: d.name.clone(),
            width: 2 * w,
            length: l,
        };
        (generate::title(&part, tech), symbol)
    });
    all.collect()
}

/// The supplies of a technology, by their usual names.
fn supplies(tech: &Technology) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for d in &tech.devices {
        if !out.contains(&d.body.as_str()) {
            out.push(&d.body);
        }
    }
    // The high one is at the top of a schematic, so also of the list.
    out.sort_by_key(|n| !iclp_schematic::is_high(n, tech));
    out
}

/// The name after this one that isn't used: B after A, and A1 after A0.
fn next_name(name: &str, s: &Schematic) -> String {
    let used = |n: &str| {
        let mut names = s.parts.iter().filter_map(|p| p.symbol.name());
        names.any(|m| m.eq_ignore_ascii_case(n))
    };
    // B[7:0] comes after A[7:0].
    if let Some((stem, wires)) = name.split_once('[').filter(|n| !n.0.is_empty()) {
        let on = |p: &iclp_db::SchematicPart| {
            let symbol = match p.symbol.name()?.strip_suffix(&format!("[{wires}")) {
                Some(n) => Symbol::Pin(n.to_owned()),
                None => return None,
            };
            Some(iclp_db::SchematicPart {
                symbol,
                place: p.place,
            })
        };
        let alike = Schematic {
            parts: s.parts.iter().filter_map(on).collect(),
            wires: Vec::new(),
        };
        return format!("{}[{wires}", next_name(stem, &alike));
    }
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if let Ok(n) = name[stem.len()..].parse::<u32>() {
        let mut later = (n..=n.saturating_add(10_000)).map(|n| format!("{stem}{n}"));
        return later.find(|n| !used(n)).unwrap_or_else(|| name.to_owned());
    }
    match name.as_bytes() {
        [c @ (b'A'..=b'Z' | b'a'..=b'z')] => {
            let last = if c.is_ascii_uppercase() { b'Z' } else { b'z' };
            let mut later = (*c..=last).map(|c| char::from(c).to_string());
            later.find(|n| !used(n)).unwrap_or_else(|| name.to_owned())
        }
        _ => name.to_owned(),
    }
}

/// What is typed about a symbol. Returns true while the user is still at it.
fn fields(ui: &mut egui::Ui, tech: &Technology, symbol: &mut Symbol) {
    egui::Grid::new("symbol fields")
        .num_columns(2)
        .show(ui, |ui| match symbol {
            Symbol::Cell { copies, .. } => {
                ui.label("Copies");
                let most = MOST_WIRES as u32;
                let drag = egui::DragValue::new(copies).range(1..=most).speed(0.1);
                let tip = "How many cells this one symbol stands for. A pin takes a wire for \
                           each of them, or one that they all share";
                ui.add(drag).on_hover_text(tip);
                ui.end_row();
            }
            Symbol::Transistor {
                width, length: l, ..
            } => {
                let tip = "Width: a wider transistor is stronger";
                generate::length(ui, tech, "W", tip, width);
                let tip = "Length: a shorter channel is faster";
                generate::length(ui, tech, "L", tip, l);
            }
            Symbol::Supply(n) | Symbol::Pin(n) | Symbol::Name(n) => {
                ui.label("Name");
                let tip = "A[7:0] stands for eight wires, from A7 to A0. Several names can be \
                           put together with commas, and GND*3 is GND three times";
                let edit = egui::TextEdit::singleline(n).desired_width(110.0);
                ui.add(edit).on_hover_text(tip);
                ui.end_row();
            }
        });
}

/// The symbol with nothing in it that can't be used, if possible.
fn usable(symbol: &Symbol) -> Option<Symbol> {
    match symbol {
        Symbol::Transistor { width, length, .. } => {
            (*width > 0 && *length > 0).then(|| symbol.clone())
        }
        Symbol::Cell { .. } => Some(symbol.clone()),
        Symbol::Supply(n) => iclp_db::Label::clean(n).map(Symbol::Supply),
        Symbol::Pin(n) => clean_wire_name(n).map(Symbol::Pin),
        Symbol::Name(n) => clean_wire_name(n).map(Symbol::Name),
    }
}

fn drawing(session: &EditSession) -> Schematic {
    let cell = session.library().cell(session.cell());
    let drawn = cell.and_then(|c| c.schematic());
    drawn.cloned().unwrap_or_default()
}

struct Colors {
    symbol: Color32,
    wire: Color32,
    chosen: Color32,
    pointed: Color32,
    /// Lines for several wires, of which some have just changed.
    active: Color32,
    bad: Color32,
    faint: Color32,
}

impl Colors {
    fn new(ui: &egui::Ui) -> Colors {
        let v = ui.visuals();
        let pick = |dark, light| if v.dark_mode { dark } else { light };
        Colors {
            symbol: v.strong_text_color(),
            wire: pick(
                Color32::from_rgb(110, 190, 235),
                Color32::from_rgb(0, 90, 150),
            ),
            chosen: pick(
                Color32::from_rgb(255, 190, 60),
                Color32::from_rgb(200, 100, 0),
            ),
            pointed: pick(
                Color32::from_rgb(190, 230, 255),
                Color32::from_rgb(0, 140, 220),
            ),
            active: pick(
                Color32::from_rgb(90, 200, 120),
                Color32::from_rgb(20, 135, 60),
            ),
            bad: v.error_fg_color,
            faint: v.weak_text_color(),
        }
    }
}

impl View {
    /// Starts over with another design. One that only has a schematic is shown
    /// as that.
    pub fn open(&mut self, session: &EditSession) {
        *self = View::default();
        let cell = session.library().cell(session.cell());
        self.on = cell.is_some_and(|c| c.schematic().is_some()) && session.extent().is_none();
    }

    pub fn tool(&self) -> &Tool {
        self.editor.tool()
    }

    pub fn set_tool(&mut self, tool: Tool) {
        self.editor.set_tool(tool);
    }

    /// Whether there is anything to delete or turn.
    pub fn has_selection(&self) -> bool {
        !self.editor.selection().is_empty()
    }

    /// The symbol that is selected, if it is the only thing.
    pub fn chosen_symbol(&self) -> Option<usize> {
        self.editor.selected_part()
    }

    /// The symbol that was just clicked twice, to look inside.
    pub fn take_opened(&mut self) -> Option<usize> {
        self.opened.take()
    }

    pub fn is_wiring(&self) -> bool {
        self.editor.is_wiring()
    }

    pub fn fit(&mut self) {
        self.fit = true;
    }

    pub fn zoom_by(&mut self, factor: f64) {
        self.zoom = (self.zoom * factor).clamp(ZOOM.0, ZOOM.1);
    }

    pub fn cancel(&mut self) {
        self.editor.cancel();
    }

    /// The transistors in the drawing, for the status bar, and the name of the
    /// wire that is pointed at.
    pub fn status(&self) -> String {
        let count = |n: usize, one: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {one}s"),
        };
        let names = self.wiring.names.iter();
        let transistors = names.filter(|n| n.starts_with('M')).count();
        let mut text = count(transistors, "transistor");
        if self.placed > 0 {
            text = format!("{text}, {}", count(self.placed, "cell"));
        }
        if let Some(nets) = &self.pointed {
            let many = if nets.len() > 1 { "Wires" } else { "Wire" };
            text = format!("{many} {}   {text}", self.wiring.title(nets));
        }
        text
    }

    fn apply(&mut self, session: &mut EditSession, edit: Option<Edit>) {
        let Some(edit) = edit else { return };
        if let Err(e) = session.set_schematic(&edit.label, edit.to) {
            session.say(&format!("That didn't work: {e}"));
            self.editor.forget();
        }
        // The change was made here, so the selection still fits.
        if let Some(seen) = &mut self.seen {
            seen.revision = session.revision();
        }
    }

    pub fn delete(&mut self, session: &mut EditSession) {
        let edit = self.editor.delete(&drawing(session));
        self.apply(session, edit);
    }

    pub fn finish(&mut self, session: &mut EditSession) {
        let edit = self.editor.finish(&drawing(session));
        self.apply(session, edit);
    }

    pub fn turn(&mut self, session: &mut EditSession, tech: &Technology, turn: Turn) {
        let edit = self.editor.turn(&drawing(session), tech, turn);
        self.apply(session, edit);
    }

    pub fn select_all(&mut self, session: &EditSession) {
        self.editor.select_all(&drawing(session));
    }

    /// Lets go of what is selected if the drawing was changed elsewhere, as by
    /// Undo.
    fn follow(&mut self, now: Key) {
        if self.seen != Some(now) {
            if self.seen.is_some_and(|s| s.cell != now.cell) {
                self.fit = true;
            }
            self.editor.forget();
            self.seen = Some(now);
        }
    }

    /// The one thing that is selected, and what it is called.
    pub fn picked(&self, session: &EditSession) -> Option<(Picked, String)> {
        let chosen = self.editor.selection();
        let item = chosen.first().filter(|_| chosen.len() == 1)?;
        let net: &Vec<usize> = match item {
            Item::Wire(i) => self.wiring.wires.get(*i)?,
            Item::Part(i) => {
                let title = self.wiring.names.get(*i)?;
                if !title.is_empty() {
                    let cell = session.library().cell(session.cell())?;
                    let part = cell.schematic()?.parts.get(*i)?;
                    let title = match &part.symbol {
                        Symbol::Cell { .. } => format!("Transistors of {title}"),
                        _ => format!("{title} of the schematic"),
                    };
                    return Some((Picked::Part(*i), title));
                }
                self.wiring.parts.get(*i)?.first()?
            }
        };
        let name = self.wiring.title(net);
        let many = if net.len() > 1 { "Wires" } else { "Wire" };
        Some((Picked::Nets(net.clone()), format!("{many} {name}")))
    }

    /// Works out what is joined, and looks for symbols that need an update.
    fn look(&mut self, s: &Schematic, session: &EditSession, tech: &Technology) {
        self.wiring = Wiring::new(s, tech);
        let copies = s.parts.iter().map(|p| match p.symbol {
            Symbol::Cell { copies, .. } => copies as usize,
            _ => 0,
        });
        self.placed = copies.sum();
        let lib = session.library();
        for (i, p) in s.parts.iter().enumerate() {
            if let Symbol::Cell { cell, .. } = &p.symbol
                && iclp_schematic::outdated(lib, &p.symbol, tech)
            {
                let name = lib.cell(*cell).map_or("?", |c| c.name());
                let title = &self.wiring.names[i];
                self.wiring.problems.push(iclp_schematic::Problem {
                    text: format!("{name} has other pins now than its symbol {title}."),
                    at: vec![p.place.offset],
                });
            }
        }
    }

    /// The panel beside the drawing: the symbols, and the selected one. `cells`
    /// are the ones to choose from. Returns true if a layout was started.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        tech: &Technology,
        now: Key,
        cells: &[(String, Copied)],
    ) -> bool {
        self.follow(now);
        if self.transistors.0 != tech.name {
            self.transistors = (tech.name.clone(), transistors(tech));
        }
        let s = drawing(session);
        self.look(&s, session, tech);
        let mut started = false;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add_space(4.0);
                ui.strong("Symbols");
                let hint = "Choose one, then click on the drawing.";
                ui.label(RichText::new(hint).small().weak());
                self.symbols(ui, tech, &s);
                if !cells.is_empty() {
                    ui.add_space(4.0);
                    ui.strong("Cells");
                    self.cells(ui, session, tech, cells);
                }
                self.memories(ui, session, tech);
                ui.separator();
                self.selected(ui, session, tech, &s);
                self.problems(ui, &s);
                started = self.start_button(ui, session, tech, &s);
            });
        started
    }

    fn cells(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        tech: &Technology,
        cells: &[(String, Copied)],
    ) {
        let placing = matches!(self.tool(), Tool::Place(Symbol::Cell { .. }));
        for (name, copied) in cells {
            let same = placing && self.cell.as_ref().is_some_and(|c| c.0 == *name);
            let button = egui::Button::selectable(same, name)
                .min_size(egui::vec2(ui.available_width(), 0.0));
            let tip = match &copied.from {
                Some(from) if from.name() == "memories" => "ICLP plays it when a program runs",
                Some(_) => "From My Library",
                None => "From this design",
            };
            if !ui.add(button).on_hover_text(tip).clicked() {
                continue;
            }
            if same {
                self.set_tool(Tool::Select);
                continue;
            }
            let from = copied.from.as_deref().unwrap_or(session.library());
            match iclp_schematic::symbol_of(from, copied.cell, tech) {
                Ok(symbol) => {
                    self.cell = Some((name.clone(), copied.clone()));
                    self.set_tool(Tool::Place(symbol));
                }
                Err(e) => session.say(&format!("{name} can't be placed: {e}")),
            }
        }
    }

    /// The two memories, unless the design has them already.
    fn memories(&mut self, ui: &mut egui::Ui, session: &mut EditSession, tech: &Technology) {
        if self.memories.0 != tech.name {
            let made = iclp_schematic::memories(session.library()).ok();
            let named = made.map(|(lib, cells)| {
                let lib = std::sync::Arc::new(lib);
                let each = cells.map(|cell| {
                    let name = lib.cell(cell).map_or("?", |c| c.name()).to_owned();
                    let from = Some(lib.clone());
                    (name, Copied { from, cell })
                });
                each.to_vec()
            });
            self.memories = (tech.name.clone(), named.unwrap_or_default());
        }
        let mut left = self.memories.1.clone();
        left.retain(|(name, _)| session.library().find_cell(name).is_none());
        if left.is_empty() {
            return;
        }
        ui.add_space(4.0);
        ui.collapsing("Memories for a CPU", |ui| {
            let hint = "One holds the program and one its data. There is nothing to draw inside \
                        them.";
            ui.label(RichText::new(hint).small().weak());
            self.cells(ui, session, tech, &left);
        });
    }

    /// Offers to place every part in an empty layout.
    fn start_button(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        tech: &Technology,
        s: &Schematic,
    ) -> bool {
        let cell = session.library().cell(session.cell());
        let blank = cell.is_some_and(|c| c.shape_count() == 0 && c.instances().next().is_none());
        if !blank || self.wiring.names.iter().all(String::is_empty) {
            return false;
        }
        ui.separator();
        let tip = "Places every transistor and cell of the schematic in the layout. Joining them \
                   up is left to you";
        if !ui.button("Start the layout").on_hover_text(tip).clicked() {
            return false;
        }
        let made = iclp_schematic::starting_layout(s, session.library(), tech);
        let placed = made.and_then(|pieces| {
            let (mut parts, mut cells) = (Vec::new(), Vec::new());
            for (piece, at) in pieces {
                match piece {
                    Piece::Transistor(p) => parts.push((generate::stamp(&p, tech)?, at)),
                    Piece::Cell(c) => cells.push((c, at)),
                }
            }
            let label = "Start the layout";
            let done = session.place_all(label, &parts, &cells);
            done.map_err(|e| e.to_string())
        });
        if let Err(e) = &placed {
            session.say(&format!("Could not start the layout: {e}"));
        }
        placed.is_ok()
    }

    fn symbols(&mut self, ui: &mut egui::Ui, tech: &Technology, s: &Schematic) {
        let now = match self.tool() {
            Tool::Place(symbol) => Some(symbol.clone()),
            _ => None,
        };
        let mut choices: Vec<(String, Symbol, &str)> = Vec::new();
        for (title, symbol) in &self.transistors.1 {
            let tip = "The gate is on the left";
            choices.push((title.clone(), symbol.clone(), tip));
        }
        for name in supplies(tech) {
            let tip = "A supply. All symbols with this name are joined";
            choices.push((format!("Supply {name}"), Symbol::Supply(name.into()), tip));
        }
        let tip = "An input or output: where other cells connect to this one";
        let pin = next_name(&self.pin, s);
        choices.push(("Pin".into(), Symbol::Pin(pin), tip));
        let tip = "Names a wire inside the cell. Wires with the same name are joined, so you \
                   don't have to draw every one";
        choices.push(("Wire name".into(), Symbol::Name(self.name.clone()), tip));
        for (title, symbol, tip) in choices {
            let same = match (&now, &symbol) {
                (
                    Some(Symbol::Transistor { device: a, .. }),
                    Symbol::Transistor { device: b, .. },
                ) => a == b,
                (Some(Symbol::Supply(a)), Symbol::Supply(b)) => a == b,
                (Some(Symbol::Pin(_)), Symbol::Pin(_)) => true,
                (Some(Symbol::Name(_)), Symbol::Name(_)) => true,
                _ => false,
            };
            let button = egui::Button::selectable(same, title)
                .min_size(egui::vec2(ui.available_width(), 0.0));
            if ui.add(button).on_hover_text(tip).clicked() {
                self.set_tool(match same {
                    true => Tool::Select,
                    false => Tool::Place(symbol),
                });
            }
        }
        // What is about to be placed.
        let Tool::Place(symbol) = self.tool() else {
            return;
        };
        let mut symbol = symbol.clone();
        if matches!(symbol, Symbol::Supply(_)) {
            return;
        }
        ui.add_space(4.0);
        let before = symbol.clone();
        fields(ui, tech, &mut symbol);
        if matches!(symbol, Symbol::Pin(_) | Symbol::Name(_)) {
            let hint = "A[7:0] stands for eight wires, A7 to A0.";
            ui.label(RichText::new(hint).small().weak());
        }
        let hint = "R turns it, H and V mirror it. Esc when you're done.";
        ui.label(RichText::new(hint).small().weak());
        if symbol == before {
            return;
        }
        match &symbol {
            Symbol::Transistor { device, .. } => {
                let same = |t: &&mut (String, Symbol)| matches!(&t.1, Symbol::Transistor { device: d, .. } if d == device);
                if let Some(t) = self.transistors.1.iter_mut().find(same) {
                    t.1 = symbol.clone();
                }
            }
            Symbol::Pin(n) => self.pin.clone_from(n),
            Symbol::Name(n) => self.name.clone_from(n),
            Symbol::Supply(_) | Symbol::Cell { .. } => {}
        }
        self.set_tool(Tool::Place(symbol));
    }

    /// The form for the selected symbol. A change is made when the user is done
    /// with it, so that it is one step to undo.
    fn selected(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        tech: &Technology,
        s: &Schematic,
    ) {
        let Some(key) = self.seen else { return };
        let chosen = self.editor.selected_part();
        let chosen = chosen.and_then(|i| Some((i, s.parts.get(i)?)));
        if let Some((i, part)) = chosen
            && self.form.as_ref().is_none_or(|f| f.of.0 != key)
        {
            self.form = Some(Form {
                of: (key, i),
                symbol: part.symbol.clone(),
            });
        }
        let Some(mut form) = self.form.take_if(|f| f.of.0 == key) else {
            self.form = None;
            return;
        };
        let still = chosen.is_some_and(|c| c.0 == form.of.1);
        let mut busy = false;
        if still {
            let title = match &form.symbol {
                Symbol::Transistor { device, .. } => {
                    format!("{}, {device}", self.wiring.names[form.of.1])
                }
                Symbol::Cell { cell, .. } => {
                    let name = session.library().cell(*cell).map_or("?", |c| c.name());
                    format!("{}, {name}", self.wiring.names[form.of.1])
                }
                Symbol::Supply(_) => "Supply".into(),
                Symbol::Pin(_) => "Pin".into(),
                Symbol::Name(_) => "Wire name".into(),
            };
            ui.strong(title);
            fields(ui, tech, &mut form.symbol);
            if let Symbol::Cell { cell, .. } = form.symbol
                && iclp_schematic::outdated(session.library(), &form.symbol, tech)
            {
                let tip = "Gives the symbol the pins that the cell has now";
                if ui.button("Update the symbol").on_hover_text(tip).clicked() {
                    match iclp_schematic::symbol_of(session.library(), cell, tech) {
                        Ok(now) => {
                            let before = copies_of(&form.symbol);
                            form.symbol = now;
                            if let Symbol::Cell { copies, .. } = &mut form.symbol {
                                *copies = before;
                            }
                        }
                        Err(e) => session.say(&format!("Could not update it: {e}")),
                    }
                }
            }
            ui.separator();
            busy = ui.ctx().egui_wants_keyboard_input() || ui.input(|i| i.pointer.any_down());
        }
        if !busy {
            let Some(part) = s.parts.get(form.of.1) else {
                return;
            };
            let to = usable(&form.symbol).filter(|to| *to != part.symbol);
            if let Some(to) = to {
                let label = match &to {
                    Symbol::Transistor { .. } | Symbol::Cell { .. } => {
                        format!("Change {}", self.wiring.names[form.of.1])
                    }
                    other => format!("Rename to {}", other.name().unwrap_or_default()),
                };
                let mut changed = s.clone();
                changed.parts[form.of.1].symbol = to;
                self.apply(session, Some(Edit { label, to: changed }));
                return;
            }
            if !still {
                // Another one is selected by now.
                return;
            }
            if usable(&form.symbol).is_none() {
                form.symbol = part.symbol.clone();
            }
        }
        self.form = Some(form);
    }

    fn problems(&mut self, ui: &mut egui::Ui, s: &Schematic) {
        if s.is_empty() {
            return;
        }
        if self.wiring.problems.is_empty() {
            ui.label(RichText::new("Everything is joined to something.").weak());
            return;
        }
        ui.strong("To look at");
        for p in &self.wiring.problems {
            let button = egui::Button::selectable(false, &p.text)
                .wrap()
                .min_size(egui::vec2(ui.available_width(), 0.0));
            if ui.add(button).clicked() {
                self.center = [p.at[0].x as f64, p.at[0].y as f64];
            }
        }
    }

    fn to_screen(&self, rect: Rect, [x, y]: [f64; 2]) -> Pos2 {
        let c = rect.center();
        egui::pos2(
            c.x + ((x - self.center[0]) * self.zoom) as f32,
            c.y - ((y - self.center[1]) * self.zoom) as f32,
        )
    }

    fn to_world(&self, rect: Rect, p: Pos2) -> [f64; 2] {
        let d = p - rect.center();
        [
            self.center[0] + f64::from(d.x) / self.zoom,
            self.center[1] - f64::from(d.y) / self.zoom,
        ]
    }

    fn fit_now(&mut self, s: &Schematic, tech: &Technology, rect: Rect) {
        self.fit = false;
        // Room for the names around the edge.
        let boxes = s.parts.iter().map(|p| {
            let [l, b, r, t] = iclp_schematic::area(p, tech).map(f64::from);
            // A pin also shows its level in a simulation: "COUT = 0".
            let name = p.symbol.name().map_or(0, |n| {
                let value = if n.contains([':', ',']) { 13 } else { 4 };
                n.chars().count() + value
            });
            let side = (0.6 * name as f64).max(2.5);
            [l - side, b - 2.0, r + side, t + 2.0]
        });
        let wires = s.wires.iter().map(|w| {
            let [a, b] = w.ends();
            [a.x, a.y, b.x, b.y].map(|v| v as f64)
        });
        let all = boxes.chain(wires).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
        let Some([l, b, r, t]) = all else {
            self.center = [0.0, 0.0];
            return;
        };
        self.center = [(l + r) / 2.0, (b + t) / 2.0];
        let across = f64::from(rect.width()) / (r - l).max(1.0);
        let up = f64::from(rect.height()) / (t - b).max(1.0);
        self.zoom = across.min(up).clamp(ZOOM.0, 40.0);
    }

    /// The drawing itself, with some of it lit up.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        tech: &Technology,
        now: Key,
        lit: &Lit,
    ) {
        self.follow(now);
        let rect = ui.max_rect();
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        if self.fit {
            self.fit_now(&drawing(session), tech, rect);
        }
        self.input(ui, &response, session, tech);

        let s = drawing(session);
        let moving = self.editor.preview(&s, tech);
        let shown = moving.as_ref().unwrap_or(&s);
        self.look(shown, session, tech);
        // The list of wires is another one while things are moving.
        let selected = |i: Item| match i {
            Item::Wire(_) if moving.is_some() => false,
            i => self.editor.selection().contains(&i),
        };
        let pointer = response.hover_pos().filter(|_| moving.is_none());
        let pointed = pointer.and_then(|p| {
            let at = self.to_world(rect, p);
            match Editor::pick(shown, tech, at, 5.0 / self.zoom)? {
                Item::Wire(i) => self.wiring.wires.get(i).cloned(),
                Item::Part(i) => shown.parts[i]
                    .symbol
                    .name()
                    .map(|_| self.wiring.parts[i][0].clone()),
            }
        });
        self.pointed.clone_from(&pointed);
        let pointed = pointed.unwrap_or_default();

        let colors = Colors::new(ui);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
        self.dots(&painter, rect, colors.faint.gamma_multiply(0.5));
        let thick = (self.zoom as f32 * 0.07).clamp(1.2, 3.0);
        let seg = |w: &iclp_db::Segment, color, width: f32| {
            let ends = w.ends();
            let ends = ends.map(|p| self.to_screen(rect, [p.x as f64, p.y as f64]));
            painter.line_segment(ends, Stroke::new(width, color));
        };
        // They are of the wires as they are now, not as they may become.
        let value = |nets: &[usize]| match moving {
            None => Value::of(nets, &lit.levels),
            Some(_) => None,
        };
        let is_lit = |nets: &[usize]| {
            let mut nets = nets.iter();
            nets.any(|n| pointed.contains(n) || lit.nets.contains(n))
        };
        for (i, w) in shown.wires.iter().enumerate() {
            let nets = &self.wiring.wires[i];
            // A line for several wires is a thick one.
            let thick = if nets.len() > 1 { thick * BUS } else { thick };
            let level = value(nets).and_then(|v| v.level);
            let is_active = nets.iter().any(|n| lit.active.contains(n));
            match (selected(Item::Wire(i)), level, is_lit(nets)) {
                (true, _, _) => seg(w, colors.chosen, thick * 1.6),
                (_, l, false) if is_active => {
                    // Several wires at once have no colour of their own.
                    let color = l.map_or(colors.active, probe::color);
                    let more = if nets.len() > 1 { 1.3 } else { 2.2 };
                    seg(w, color, thick * more);
                }
                (_, l, false) if lit.fade => {
                    let color = l.map_or(colors.wire, probe::color);
                    seg(w, color.gamma_multiply(0.35), thick);
                }
                (_, Some(l), true) => seg(w, probe::color(l), thick * 3.0),
                (_, Some(l), _) => seg(w, probe::color(l), thick * 1.6),
                (_, _, true) => seg(w, colors.pointed, thick * 1.8),
                _ => seg(w, colors.wire, thick),
            }
        }
        for p in &self.wiring.dots {
            let at = self.to_screen(rect, [p.x as f64, p.y as f64]);
            painter.circle_filled(at, thick * 2.2, colors.wire);
        }
        self.counts(&painter, rect, shown, colors.wire);
        for (i, part) in shown.parts.iter().enumerate() {
            let nets = &self.wiring.parts[i];
            let named = part.symbol.name().is_some();
            let is_active = named && nets[0].iter().any(|n| lit.active.contains(n));
            let is_quiet = named && lit.fade && !is_active;
            let lit = lit.parts.contains(&i) || (named && is_lit(&nets[0]));
            let color = match (selected(Item::Part(i)), lit) {
                (true, _) => colors.chosen,
                (_, true) => colors.pointed,
                _ if is_active => {
                    let level = value(&nets[0]).and_then(|v| v.level);
                    level.map_or(colors.active, probe::color)
                }
                _ if is_quiet => colors.symbol.gamma_multiply(0.5),
                _ => colors.symbol,
            };
            self.symbol(&painter, rect, tech, part, (color, thick));
            for (line, nets) in iclp_schematic::stubs(part).iter().zip(nets) {
                if nets.len() > 1 {
                    let ends = line.map(|p| self.to_screen(rect, p.map(f64::from)));
                    painter.line_segment(ends, Stroke::new(thick * BUS, color));
                }
            }
            let mut title = self.title(session, i, part);
            if part.symbol.name().is_some()
                && let Some(v) = value(&nets[0])
            {
                title = format!(" = {}", v.text);
            }
            self.text(&painter, rect, tech, part, (color, &title));
        }
        for p in self.wiring.problems.iter().flat_map(|p| &p.at) {
            let at = self.to_screen(rect, [p.x as f64, p.y as f64]);
            let size = (self.zoom as f32 * 0.22).max(3.0);
            painter.circle_stroke(at, size, Stroke::new(1.5, colors.bad));
        }
        for w in self.editor.wire(&s) {
            seg(&w, colors.chosen, thick);
        }
        if let (Some(at), Some(v)) = (pointer, value(&pointed))
            && !pointed.is_empty()
        {
            // What is on the wire that is pointed at.
            let text = format!("{} = {}", self.wiring.title(&pointed), v.text);
            let font = FontId::proportional(14.0);
            let words = painter.layout_no_wrap(text, font, ui.visuals().strong_text_color());
            let area = Rect::from_min_size(at + egui::vec2(14.0, 14.0), words.size());
            let behind = ui.visuals().window_fill;
            painter.rect_filled(area.expand2(egui::vec2(5.0, 3.0)), 3.0, behind);
            painter.galley(area.min, words, colors.symbol);
        }
        if response.hovered() || self.held {
            // Not over the one that was just put there.
            let taken = |p: &iclp_db::SchematicPart| s.parts.iter().any(|q| q.place == p.place);
            if let Some(part) = self.editor.stamp().filter(|p| !taken(p)) {
                let color = colors.chosen;
                self.symbol(&painter, rect, tech, &part, (color, thick));
                let title = match (&part.symbol, &self.cell) {
                    (Symbol::Cell { .. }, Some((name, _))) => name.as_str(),
                    _ => "",
                };
                self.text(&painter, rect, tech, &part, (color, title));
            } else if *self.tool() == Tool::Wire
                && let Some(p) = self.editor.at()
            {
                let at = self.to_screen(rect, [p.x as f64, p.y as f64]);
                painter.circle_stroke(at, 4.0, Stroke::new(1.5, colors.chosen));
            }
        }
        if let Some(corners) = self.editor.area() {
            let [a, b] = corners.map(|p| self.to_screen(rect, p));
            let area = Rect::from_two_pos(a, b);
            painter.rect_filled(area, 0.0, colors.chosen.gamma_multiply(0.1));
            let edge = Stroke::new(1.0, colors.chosen);
            painter.rect_stroke(area, 0.0, edge, egui::StrokeKind::Middle);
        }
        if s.is_empty() && !matches!(self.tool(), Tool::Place(_)) {
            for (line, below) in [
                ("This cell has no schematic yet.", -10.0),
                ("Choose a symbol on the left to start one.", 10.0),
            ] {
                let at = rect.center() + egui::vec2(0.0, below);
                let font = FontId::proportional(16.0);
                painter.text(at, Align2::CENTER_CENTER, line, font, colors.faint);
            }
        }
    }

    fn input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        session: &mut EditSession,
        tech: &Technology,
    ) {
        let rect = response.rect;
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            let d = response.drag_delta();
            self.center[0] -= f64::from(d.x) / self.zoom;
            self.center[1] += f64::from(d.y) / self.zoom;
        }
        if response.double_clicked()
            && *self.tool() == Tool::Select
            && let Some(p) = response.interact_pointer_pos()
        {
            let (s, at) = (drawing(session), self.to_world(rect, p));
            if let Some(Item::Part(i)) = Editor::pick(&s, tech, at, 5.0 / self.zoom)
                && matches!(s.parts[i].symbol, Symbol::Cell { .. })
            {
                self.opened = Some(i);
            }
        }
        let events = ui.input(|i| i.events.clone());
        for event in events {
            let (kind, pos, shift) = match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                } => {
                    let kind = match pressed {
                        true if response.hovered() && rect.contains(pos) => Pointer::Down,
                        false if self.held => Pointer::Up,
                        _ => continue,
                    };
                    self.held = pressed;
                    (kind, pos, modifiers.shift)
                }
                egui::Event::PointerMoved(pos) if self.held || rect.contains(pos) => {
                    (Pointer::Move, pos, false)
                }
                _ => continue,
            };
            let at = self.to_world(rect, pos);
            let s = drawing(session);
            let how = (shift, 5.0 / self.zoom);
            let edit = self.editor.pointer(&s, tech, kind, at, how);
            let made = edit.is_some();
            match (self.tool(), &self.cell, edit) {
                (Tool::Place(Symbol::Cell { .. }), Some((name, copied)), Some(edit)) => {
                    let label = format!("Place {name}");
                    if let Err(e) = session.place_symbol(&label, edit.to, copied) {
                        session.say(&format!("{name} can't be placed: {e}"));
                    }
                    if let Some(seen) = &mut self.seen {
                        seen.revision = session.revision();
                    }
                }
                (_, _, edit) => self.apply(session, edit),
            }
            // The next pin needs another name.
            if made && let Tool::Place(Symbol::Pin(n)) = self.tool() {
                self.pin = next_name(n, &drawing(session));
                self.set_tool(Tool::Place(Symbol::Pin(self.pin.clone())));
            }
        }
        if !self.held && !response.hovered() {
            self.editor.leave();
        }
        if let Some(pos) = response.hover_pos() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            let factor = f64::from(pinch) * (f64::from(scroll.y) * 0.002).exp();
            if (factor - 1.0).abs() > 1e-6 {
                let before = self.to_world(rect, pos);
                self.zoom_by(factor);
                let after = self.to_world(rect, pos);
                self.center[0] += before[0] - after[0];
                self.center[1] += before[1] - after[1];
            }
        }
    }

    fn dots(&self, painter: &egui::Painter, rect: Rect, color: Color32) {
        if self.zoom < READABLE {
            return;
        }
        let [x0, y1] = self.to_world(rect, rect.min).map(f64::floor);
        let [x1, y0] = self.to_world(rect, rect.max).map(f64::ceil);
        for y in y0 as i64 - 1..=y1 as i64 + 1 {
            for x in x0 as i64..=x1 as i64 {
                let p = self.to_screen(rect, [x as f64, y as f64]);
                painter.rect_filled(Rect::from_center_size(p, Vec2::splat(1.5)), 0.0, color);
            }
        }
    }

    fn symbol(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        tech: &Technology,
        part: &iclp_db::SchematicPart,
        (color, thick): (Color32, f32),
    ) {
        let there = |[x, y]: [f32; 2]| self.to_screen(rect, [f64::from(x), f64::from(y)]);
        for s in iclp_schematic::strokes(part, tech) {
            painter.add(match s {
                Line::Line(points) => {
                    let points = points.into_iter().map(there).collect();
                    Shape::line(points, Stroke::new(thick, color))
                }
                Line::Circle(at, r) => {
                    let r = r * self.zoom as f32;
                    Shape::circle_stroke(there(at), r, Stroke::new(thick, color))
                }
            });
        }
    }

    /// Writes on each bus how many wires it is, on its longest piece.
    fn counts(&self, painter: &egui::Painter, rect: Rect, s: &Schematic, color: Color32) {
        if self.zoom < READABLE {
            return;
        }
        let mut longest: BTreeMap<usize, (i64, usize)> = BTreeMap::new();
        for (i, w) in s.wires.iter().enumerate() {
            if self.wiring.wires[i].len() > 1 {
                let [a, b] = w.ends();
                let size = (b.x - a.x) + (b.y - a.y);
                let best = longest.entry(self.wiring.runs[i]).or_insert((size, i));
                *best = (*best).max((size, i));
            }
        }
        for (_, i) in longest.into_values() {
            let [a, b] = s.wires[i].ends();
            let middle = [(a.x + b.x) as f64 / 2.0, (a.y + b.y) as f64 / 2.0];
            let at = self.to_screen(rect, middle);
            let z = self.zoom as f32;
            let slash = egui::vec2(z * 0.22, -z * 0.32);
            painter.line_segment([at - slash, at + slash], Stroke::new(1.5, color));
            let (beside, way) = match s.wires[i].is_level() {
                // Names are written above their line.
                true => (egui::vec2(0.0, z * 0.35), Align2::CENTER_TOP),
                false => (egui::vec2(z * 0.4, 0.0), Align2::LEFT_CENTER),
            };
            if z < 12.0 {
                // There is only room for the names.
                continue;
            }
            let font = FontId::proportional((z * 0.5).clamp(9.0, 15.0));
            let count = self.wiring.wires[i].len();
            painter.text(at + beside, way, count, font, color);
        }
    }

    /// What a transistor or cell is called.
    fn title(&self, session: &EditSession, i: usize, part: &iclp_db::SchematicPart) -> String {
        let title = &self.wiring.names[i];
        match part.symbol {
            Symbol::Cell { cell, copies, .. } => {
                let name = session.library().cell(cell).map_or("?", |c| c.name());
                match copies {
                    1 => format!("{title} {name}"),
                    n => format!("{title} {name} \u{d7}{n}"),
                }
            }
            _ => title.clone(),
        }
    }

    fn text(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        tech: &Technology,
        part: &iclp_db::SchematicPart,
        (color, title): (Color32, &str),
    ) {
        if self.zoom < READABLE {
            // From far away, only what each cell is.
            let large = self.zoom > 3.0 && matches!(part.symbol, Symbol::Cell { .. });
            if let (Some((_, name)), true) = (title.split_once(' '), large) {
                let name = name.replace('_', "\n").replace(" \u{d7}", "\n\u{d7}");
                let words = painter.layout_no_wrap(name, FontId::proportional(10.0), color);
                let [_, b, _, t] = iclp_schematic::area(part, tech).map(|v| v as f32);
                let (room, height) = ((t - b) * self.zoom as f32, words.size().y);
                // A box that is too low for it has it on top.
                let up = if height > room {
                    (height + room) / 2.0
                } else {
                    0.0
                };
                let at = part.place.offset;
                let at = self.to_screen(rect, [at.x as f64, at.y as f64]);
                painter.galley(at - words.size() / 2.0 - egui::vec2(0.0, up), words, color);
            }
            return;
        }
        let text = match &part.symbol {
            Symbol::Transistor { width, length, .. } => {
                let size = format!("{}/{}", tech.to_microns(*width), tech.to_microns(*length));
                match title {
                    "" => size,
                    title => format!("{title}\n{size}"),
                }
            }
            Symbol::Cell { .. } => title.to_owned(),
            other => match title.strip_prefix(" = ") {
                Some(level) => format!("{} = {level}", other.name().unwrap_or_default()),
                None => other.name().unwrap_or_default().to_owned(),
            },
        };
        let size = (self.zoom as f32 * 0.6).clamp(9.0, 18.0);
        let (at, way) = iclp_schematic::name_at(part, tech);
        let pins = iclp_schematic::pin_names(part).into_iter();
        for (text, [x, y], way) in std::iter::once((text, at, way)).chain(pins) {
            let align = |way: i8, before, after| match way {
                0 => egui::Align::Center,
                1 => before,
                _ => after,
            };
            let anchor = Align2([
                align(way[0], egui::Align::Min, egui::Align::Max),
                align(way[1], egui::Align::Max, egui::Align::Min),
            ]);
            let at = self.to_screen(rect, [f64::from(x), f64::from(y)]);
            painter.text(at, anchor, text, FontId::proportional(size), color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_geom::Transform;

    #[test]
    fn the_next_pin_gets_the_next_name() {
        let with = |names: &[&str]| Schematic {
            parts: names
                .iter()
                .map(|n| iclp_db::SchematicPart {
                    symbol: Symbol::Pin((*n).into()),
                    place: Transform::default(),
                })
                .collect(),
            wires: Vec::new(),
        };
        for (name, used, next) in [
            ("A", &[][..], "A"),
            ("A", &["a", "B"], "C"),
            ("A0", &["A0"], "A1"),
            ("sum", &["sum"], "sum"),
            ("Z", &["Z"], "Z"),
            ("A[7:0]", &["A[7:0]", "B[3:0]"], "B[7:0]"),
            ("OP[7:0]", &["OP[7:0]"], "OP[7:0]"),
            ("", &[], ""),
        ] {
            assert_eq!(next_name(name, &with(used)), next);
        }
    }

    #[test]
    fn a_bus_shows_its_wires_as_a_number() {
        let levels = |all: &[Level]| all.iter().copied().enumerate().collect();
        let (zero, one) = (Level::Zero, Level::One);
        let value = |all: &[Level]| {
            let nets: Vec<usize> = (0..all.len()).collect();
            let v = Value::of(&nets, &levels(all)).unwrap();
            (v.text, v.level)
        };
        assert_eq!(value(&[one]), ("1".into(), Some(one)));
        assert_eq!(value(&[zero, one, one, zero]), ("6".into(), None));
        assert_eq!(value(&[one; 12]), ("0xFFF".into(), Some(one)));
        assert_eq!(value(&[zero, Level::Unknown]), ("?".into(), None));
        assert!(Value::of(&[0, 1], &levels(&[one])).is_none());
    }

    #[test]
    fn both_technologies_have_symbols_that_can_be_placed() {
        for name in iclp_tech::BUNDLED {
            let tech = iclp_tech::bundled(name).unwrap();
            assert!(transistors(&tech).iter().all(|t| usable(&t.1).is_some()));
            assert_eq!(supplies(&tech).len(), 2);
        }
    }
}
