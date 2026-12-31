// SPDX-License-Identifier: GPL-2.0-or-later
use crate::check::{Check, known, rule_index};
use crate::code::{ProgramTask, Screen, Try, parse_instruction};
use crate::layout::{Layout, Name, Placed, Sign};
use crate::sim::{Sim, SimKind};
use crate::task::{RuleTask, Trial, Written};
use iclp_db::{Array, Label, MOST_WIRES, SchematicPart, Segment, Symbol, is_wire_name};
use iclp_extract::Known;
use iclp_geom::{Orientation, Point, Rect, Transform};
use iclp_riscv::Instruction;
use iclp_schematic::Table;
use iclp_tech::Technology;
use iclp_tech::own::{ExampleText, LayerText, RuleText};
use serde::Deserialize;
use std::collections::BTreeMap;

/// A lesson, loaded and checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Lesson {
    /// Short id, e.g. `"A00.3"`.
    pub id: String,
    /// What a learner's progress is kept under. It stays the same if the lesson moves
    /// and gets another id, so that nobody loses what they have finished.
    pub key: String,
    /// Goes up when the lesson has changed so much that it's worth doing again.
    /// Whoever finished an earlier edition sees that it was updated.
    pub edition: u32,
    /// Title.
    pub title: String,
    /// The module it belongs to, e.g. `"Welcome to chip design"`.
    pub module: String,
    /// Roughly how long it takes.
    pub minutes: u32,
    /// The name of the process that it uses.
    pub technology: String,
    /// "Where this goes in the CPU", shown at the end.
    pub cpu: String,
    /// What is on the canvas at the beginning.
    pub start: Layout,
    /// The steps, at least one.
    pub steps: Vec<Step>,
}

/// One step of a lesson.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Heading.
    pub title: String,
    /// The text to read, in the subset of Markdown that
    /// [`markdown`](crate::markdown) understands.
    pub text: String,
    /// Replaces what is on the canvas when the step begins.
    pub start: Option<Layout>,
    /// A program or an instruction to show in place of the canvas. Without one, what
    /// is on show stays.
    pub screen: Option<Screen>,
    /// What is on show.
    pub view: View,
    /// Show the netlist of what is on the canvas.
    pub netlist: bool,
    /// Once the step is done, offer to keep the cell in My Library under this
    /// name.
    pub keep: Option<String>,
    /// A truth table to turn into gates, which may have mistakes in it.
    pub table: Option<Table>,
    /// What the learner does.
    pub kind: StepKind,
}

/// Which drawing of the design a step is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    /// The shapes on the chip.
    #[default]
    Layout,
    /// The circuit as symbols and wires.
    Schematic,
    /// The two side by side.
    Both,
}

/// What is on the inputs in a simulation of the real voltages.
#[derive(Debug, Clone, PartialEq)]
pub enum Voltages {
    /// Every combination, one after the other.
    All,
    /// This one goes up slowly.
    Raise(String),
    /// Every combination, each held forever.
    Rest,
    /// Writes to a memory cell, and reads it.
    Memory,
}

/// How to simulate the real voltages.
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    /// What is on the inputs.
    pub what: Voltages,
    /// What each output has to fill, in femtofarads, if that matters.
    pub load: Option<f64>,
}

impl Setup {
    /// Whether a simulation shows what this one asks for.
    pub fn is_met_by(&self, other: &Setup) -> bool {
        let same = |a: f64| other.load.is_some_and(|b| (a - b).abs() < 1e-6);
        self.what == other.what && self.load.is_none_or(same)
    }
}

/// The name of a pin, and the level it is held at. A bit line of a memory can
/// also be let go, and then there is none.
pub type Setting = (String, Option<bool>);

/// What a step asks the learner to do.
#[derive(Debug, Clone, PartialEq)]
pub enum StepKind {
    /// Read the text.
    Read,
    /// Draw something.
    Draw {
        /// Outlines to trace.
        ghost: Box<Layout>,
        /// All must pass.
        checks: Vec<Check>,
        /// A design that passes.
        solution: Box<Layout>,
        /// Shown when the learner asks for help.
        hint: String,
        /// From here on, transistors can also be made with the generator.
        generator: bool,
    },
    /// Do something wrong on purpose, then fix it.
    Mistake {
        /// Outlines to trace to make the mistake.
        ghost: Box<Layout>,
        /// What goes wrong.
        fault: Fault,
        /// A design in which it does.
        broken: Box<Layout>,
        /// The text shown once it has.
        after: String,
        /// What else must be true once it is fixed.
        checks: Vec<Check>,
        /// A design that fixes it.
        fixed: Box<Layout>,
        /// Shown when the learner asks for help fixing it.
        hint: String,
    },
    /// Answer a question.
    Quiz {
        /// The possible answers. Exactly one is right.
        choices: Vec<Choice>,
    },
    /// Try something out in a simulation.
    Experiment {
        /// The simulation as it begins.
        sim: Sim,
        /// The controls to show, by their place in the simulation's list.
        controls: Vec<usize>,
        /// All must be reached at once.
        aims: Vec<Aim>,
        /// The simulation set so that it reaches them.
        solution: Sim,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Switch the inputs of the circuit on the canvas with the probe.
    Probe {
        /// Levels for the inputs. All must be tried.
        rows: Vec<Vec<Setting>>,
        /// The wire to look at, if there is one.
        wire: Option<String>,
        /// Its level in each row, as the text says it is: 0, 1, X or Z, or ? for any.
        gives: Vec<String>,
        /// Whether the rows must be tried one after the other, for a circuit that
        /// remembers. Then the wire must have the level in `gives`, too.
        in_order: bool,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Cut the layout and look at it from the side.
    Slice {
        /// The layers that the cut must go through.
        through: Vec<String>,
        /// A cut that does.
        line: (Point, Point),
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Look at the real voltages in the circuit on the canvas.
    Spice {
        /// What to simulate.
        setup: Setup,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Compare what is on the canvas with a ready-made circuit.
    Compare {
        /// The circuit.
        circuit: &'static Known,
        /// Whether they are the same, as the text says.
        same: bool,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Write a design rule.
    WriteRule {
        /// What it has to do.
        task: Box<RuleTask>,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Write a program, or run one.
    Program {
        /// What it has to do.
        task: Box<ProgramTask>,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Take the processor in the schematic through a program, one clock cycle at a
    /// time.
    Debug {
        /// The program.
        program: String,
        /// How far to go.
        until: Until,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Set the bits of an instruction.
    Encode {
        /// The instruction to make.
        target: Instruction,
        /// What to say when it is right.
        reply: String,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Write what the instruction on show does.
    Decode {
        /// The instruction.
        answer: Instruction,
        /// What to say when it is right.
        reply: String,
        /// Shown when the learner asks for help.
        hint: String,
    },
    /// Work out a number.
    Number {
        /// The answer.
        answer: f64,
        /// How far off still counts.
        tolerance: f64,
        /// 2, 10 or 16: how the answer is written.
        base: u32,
        /// Unit, or empty.
        unit: String,
        /// What to say when it is right.
        reply: String,
        /// Shown when the learner asks for help.
        hint: String,
    },
}

/// How far to go in a [`StepKind::Debug`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    /// To this clock cycle, counted from 1.
    Cycle(u64),
    /// To the end of the program, with every step right.
    End,
    /// To where the processor does something wrong.
    Wrong,
}

/// What goes wrong in a [`StepKind::Mistake`].
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// A design rule is broken: an index into the technology's rules.
    Rule(usize),
    /// The factory could make it, but it isn't what anyone would want.
    Check(Check),
}

/// A value to reach in a simulation.
#[derive(Debug, Clone, PartialEq)]
pub struct Aim {
    /// What to do, in words.
    pub text: String,
    /// The reading or control it is about.
    pub reading: String,
    /// Smallest value that will do.
    pub min: f64,
    /// Largest value that will do.
    pub max: f64,
}

impl Aim {
    /// Whether the simulation has reached it.
    pub fn met(&self, sim: &Sim) -> bool {
        // A little slack, as sums like 0.1 × 3 aren't exact.
        sim.value(&self.reading)
            .is_some_and(|v| v >= self.min - 1e-9 && v <= self.max + 1e-9)
    }
}

/// One answer to a quiz question.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// The answer.
    pub text: String,
    /// What to say to someone who picks it.
    pub reply: String,
    /// Whether it is the right one.
    pub right: bool,
}

/// Why a lesson file could not be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LessonError {
    /// Not valid TOML, or an unknown or missing field.
    #[error("the lesson file could not be read: {0}")]
    Syntax(String),
    /// The file was read but contains mistakes. All of them are listed.
    #[error("the lesson has {} problem(s):\n  - {}", .0.len(), .0.join("\n  - "))]
    Invalid(Vec<String>),
}

/// One thing on the canvas, in lambda, or in micrometres in a process without it.
#[derive(Deserialize, Clone)]
#[serde(
    untagged,
    expecting = "each thing on the canvas should be [layer, left, bottom, right, top], \
                 { label = name, on = layer, at = [x, y] }, { cell = name, at = [x, y] }, \
                 { spare = cell }, { symbol = cell, at = [x, y] }, \
                 { transistor = kind, at = [x, y], size = [w, l] }, { pin = name, at = [x, y] } \
                 or { wire = [[x, y], [x, y]] }"
)]
enum RawItem {
    Shape(String, f64, f64, f64, f64),
    Label(RawLabel),
    Cell(RawPlaced),
    Spare(RawSpare),
    Symbol(RawSymbol),
    Transistor(RawTransistor),
    Pin(RawPin),
    Name(RawName),
    Wire(RawWire),
}

/// Whether this names a wire that isn't a supply, for a symbol.
fn is_pin(item: &RawItem) -> bool {
    match item {
        RawItem::Label(l) => !["VDD", "GND"].contains(&l.label.as_str()),
        RawItem::Pin(_) => true,
        _ => false,
    }
}

/// A cell that is there to be placed.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawSpare {
    spare: String,
}

fn one_copy() -> u32 {
    1
}

/// A name for a wire of the schematic.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawName {
    name: String,
    at: (i64, i64),
}

/// The symbol of a cell in the schematic, which has a grid of its own.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawSymbol {
    symbol: String,
    at: (i64, i64),
    /// How many cells it stands for.
    #[serde(default = "one_copy")]
    copies: u32,
}

/// Which way the gate of a transistor points in the schematic.
#[derive(Deserialize, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum GateSide {
    #[default]
    Left,
    Right,
    Up,
    Down,
}

/// A transistor in the schematic.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawTransistor {
    transistor: String,
    at: (i64, i64),
    /// Its width and length.
    size: (f64, f64),
    #[serde(default)]
    gate: GateSide,
}

/// A pin of the schematic, with its tip on the right, or on the left if it is
/// flipped.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawPin {
    pin: String,
    at: (i64, i64),
    #[serde(default)]
    flip: bool,
}

/// Wires of the schematic, from corner to corner.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawWire {
    wire: Vec<(i64, i64)>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawLabel {
    label: String,
    on: String,
    at: (f64, f64),
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawPlaced {
    cell: String,
    at: (f64, f64),
    /// What the cell is called on the canvas, if not the same.
    called: Option<String>,
    #[serde(default)]
    turn: Turn,
    /// How many next to each other, `pitch` apart.
    #[serde(default = "one")]
    columns: u32,
    /// How many above each other instead, `pitch` apart.
    #[serde(default = "one")]
    rows: u32,
    #[serde(default)]
    pitch: f64,
    /// Put what is in it on the canvas, not the cell. Only at the origin.
    #[serde(default)]
    open: bool,
}

/// Which way round a cell is placed.
#[derive(Deserialize, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum Turn {
    #[default]
    None,
    /// Top and bottom swapped.
    UpsideDown,
    /// Left and right swapped.
    LeftToRight,
    /// Both: turned by half a circle.
    Around,
}

fn one() -> u32 {
    1
}

/// The cells that lessons can place, by technology and then by name.
const CELLS: [(&str, &str); 2] = [
    ("iclp-edu", include_str!("../../../lessons/cells.toml")),
    ("sky130", include_str!("../../../lessons/cells-sky130.toml")),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    lesson: RawLesson,
    step: Vec<RawStep>,
}

/// The edition of a lesson that doesn't say.
fn first() -> u32 {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLesson {
    id: String,
    key: Option<String>,
    #[serde(default = "first")]
    edition: u32,
    title: String,
    module: String,
    minutes: u32,
    technology: String,
    #[serde(default)]
    cpu: String,
    #[serde(default)]
    start: Vec<RawItem>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum RawStep {
    Read {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        #[serde(default)]
        view: View,
        #[serde(default)]
        netlist: bool,
        program: Option<String>,
        shows: Option<String>,
    },
    Draw {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        #[serde(default)]
        view: View,
        #[serde(default)]
        netlist: bool,
        #[serde(default)]
        ghost: Vec<RawItem>,
        check: Vec<String>,
        solution: Vec<RawItem>,
        hint: String,
        #[serde(default)]
        generator: bool,
        keep: Option<String>,
        table: Option<String>,
    },
    Mistake {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        #[serde(default)]
        ghost: Vec<RawItem>,
        breaks: Option<String>,
        makes: Option<String>,
        broken: Vec<RawItem>,
        after: String,
        #[serde(default)]
        check: Vec<String>,
        fixed: Vec<RawItem>,
        hint: String,
    },
    Quiz {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        #[serde(default)]
        view: View,
        #[serde(default)]
        netlist: bool,
        program: Option<String>,
        shows: Option<String>,
        choice: Vec<RawChoice>,
    },
    Experiment {
        title: String,
        text: String,
        sim: String,
        #[serde(default)]
        set: BTreeMap<String, f64>,
        controls: Option<Vec<String>>,
        aim: Vec<RawAim>,
        solution: BTreeMap<String, f64>,
        hint: String,
    },
    Probe {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        #[serde(default)]
        view: View,
        rows: Vec<String>,
        wire: Option<String>,
        #[serde(default)]
        gives: Vec<String>,
        #[serde(default)]
        in_order: bool,
        hint: String,
        keep: Option<String>,
    },
    Spice {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        raise: Option<String>,
        #[serde(default)]
        rest: bool,
        #[serde(default)]
        memory: bool,
        load: Option<f64>,
        hint: String,
    },
    Compare {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        circuit: String,
        same: bool,
        hint: String,
    },
    Slice {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        through: Vec<String>,
        line: [f64; 4],
        hint: String,
    },
    WriteRule {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        rule: String,
        #[serde(default)]
        given: Box<RawRule>,
        #[serde(default)]
        why: bool,
        #[serde(default)]
        examples: bool,
        layer: Option<RawLayer>,
        solution: Box<RawRule>,
        fine: Vec<RawTrial>,
        wrong: Vec<RawTrial>,
        hint: String,
    },
    Program {
        title: String,
        text: String,
        program: Option<String>,
        #[serde(default)]
        gives: BTreeMap<String, i32>,
        #[serde(default)]
        leaves: BTreeMap<String, Vec<i32>>,
        prints: Option<String>,
        #[serde(default)]
        uses: Vec<String>,
        #[serde(default, rename = "try")]
        tries: Vec<RawTry>,
        /// Not needed if the program only has to be run.
        solution: Option<String>,
        hint: String,
    },
    Debug {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        program: String,
        until: RawUntil,
        hint: String,
    },
    Encode {
        title: String,
        text: String,
        /// What the bits are at first: an instruction or a number.
        shows: String,
        target: String,
        reply: String,
        hint: String,
    },
    Decode {
        title: String,
        text: String,
        shows: String,
        reply: String,
        hint: String,
    },
    Number {
        title: String,
        text: String,
        start: Option<Vec<RawItem>>,
        #[serde(default)]
        netlist: bool,
        program: Option<String>,
        shows: Option<String>,
        answer: f64,
        #[serde(default)]
        tolerance: f64,
        #[serde(default = "ten")]
        base: u32,
        #[serde(default)]
        unit: String,
        reply: String,
        hint: String,
    },
}

/// A clock cycle, or `"end"` or `"wrong"`.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "until should be the number of a clock cycle, \"end\" or \"wrong\""
)]
enum RawUntil {
    Cycle(u64),
    Word(RawEnd),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawEnd {
    End,
    Wrong,
}

/// A function to call, and what it should do.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTry {
    call: String,
    #[serde(default)]
    with: Vec<i32>,
    #[serde(default)]
    list: Vec<i32>,
    gives: Option<i32>,
    #[serde(default)]
    leaves: Vec<i32>,
}

impl From<RawTry> for Try {
    fn from(t: RawTry) -> Try {
        Try {
            call: t.call,
            with: t.with,
            list: t.list,
            gives: t.gives,
            leaves: t.leaves,
        }
    }
}

/// A rule as a learner would write it.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RawRule {
    kind: String,
    layer: String,
    other: String,
    on: Vec<String>,
    amount: String,
    where_overlapping: bool,
    why: String,
    fine: Vec<Vec<RawShape>>,
    wrong: Vec<Vec<RawShape>>,
}

/// A layer that the learner has to work out.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLayer {
    name: String,
    description: String,
    color: String,
    formula: String,
}

/// A hidden layout.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTrial {
    about: String,
    shapes: Vec<RawShape>,
}

/// A layer, and the left, bottom, right and top edges.
type RawShape = (String, f64, f64, f64, f64);

fn example(keeps: bool, shapes: Vec<RawShape>) -> ExampleText {
    let shape = |(layer, x0, y0, x1, y1)| (layer, [x0, y0, x1, y1]);
    ExampleText {
        keeps,
        shapes: shapes.into_iter().map(shape).collect(),
    }
}

impl RawRule {
    fn text(self, id: &str) -> RuleText {
        let all = |keeps, list: Vec<Vec<RawShape>>| {
            list.into_iter().map(move |shapes| example(keeps, shapes))
        };
        let mut rule = RuleText {
            id: id.to_owned(),
            kind: self.kind,
            layer: self.layer,
            other: self.other,
            on: self.on,
            amount: self.amount,
            where_overlapping: self.where_overlapping,
            why: self.why,
            examples: all(true, self.fine).chain(all(false, self.wrong)).collect(),
            ..RuleText::default()
        };
        rule.summary = rule.plain_summary();
        rule
    }
}

fn ten() -> u32 {
    10
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAim {
    text: String,
    reading: String,
    min: Option<f64>,
    max: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawChoice {
    text: String,
    reply: String,
    #[serde(default)]
    right: bool,
}

/// Collects problems, each with where it was found.
struct Loader<'a> {
    tech: &'a Technology,
    cells: BTreeMap<String, Vec<RawItem>>,
    at: String,
    problems: Vec<String>,
}

impl Loader<'_> {
    fn problem(&mut self, message: impl std::fmt::Display) {
        self.problems.push(format!("{}: {message}", self.at));
    }

    fn place(&mut self, x: f64, y: f64) -> Point {
        let micron = i64::from(self.tech.dbu_per_micron);
        let unit = self.tech.lambda.unwrap_or(micron) as f64;
        let v = [x, y].map(|v| (v * unit).round());
        if v.iter().any(|v| v.abs() > 1e9) {
            self.problem(format!("[{x}, {y}] is too far away"));
            return Point::ORIGIN;
        }
        Point::new(v[0] as i64, v[1] as i64)
    }

    fn known(&mut self, layer: &str) {
        if self.tech.layer(layer).is_none() {
            self.problem(format!("unknown layer {layer:?}"));
        }
    }

    fn layout(&mut self, items: Vec<RawItem>) -> Layout {
        let mut out = Layout::default();
        for item in items {
            match item {
                RawItem::Shape(layer, x0, y0, x1, y1) => {
                    self.known(&layer);
                    let (a, b) = (self.place(x0, y0), self.place(x1, y1));
                    if a.x >= b.x || a.y >= b.y {
                        self.problem(format!(
                            "[{layer:?}, {x0}, {y0}, {x1}, {y1}] should be a layer, then left, \
                             bottom, right and top"
                        ));
                        continue;
                    }
                    out.shapes.push((layer, Rect::from_points(a, b)));
                }
                RawItem::Label(l) => {
                    self.known(&l.on);
                    if !Label::is_valid(&l.label) {
                        self.problem(format!("{:?} can't be a label", l.label));
                    }
                    out.labels.push(Name {
                        text: l.label,
                        layer: l.on,
                        at: self.place(l.at.0, l.at.1),
                    });
                }
                RawItem::Spare(s) => match self.cells.get(&s.spare).cloned() {
                    Some(inside) => {
                        let inside = self.layout(inside);
                        out.spare.push((s.spare, inside));
                    }
                    None => self.problem(format!("unknown cell {:?}", s.spare)),
                },
                RawItem::Symbol(s) => {
                    let place = Transform::translate(s.at.0, s.at.1);
                    if !(1..=MOST_WIRES as u32).contains(&s.copies) {
                        self.problem(format!("{} can't have {} copies", s.symbol, s.copies));
                    }
                    out.signs.push(Sign::Cell(s.symbol, place, s.copies));
                }
                RawItem::Transistor(t) => {
                    if !self.tech.devices.iter().any(|d| d.name == t.transistor) {
                        self.problem(format!("unknown transistor {:?}", t.transistor));
                    }
                    let size = self.place(t.size.0, t.size.1);
                    let turn = match t.gate {
                        GateSide::Left => Orientation::R0,
                        GateSide::Right => Orientation::MY,
                        GateSide::Up => Orientation::R270,
                        GateSide::Down => Orientation::R90,
                    };
                    out.signs.push(Sign::Plain(SchematicPart {
                        symbol: Symbol::Transistor {
                            device: t.transistor,
                            width: size.x,
                            length: size.y,
                        },
                        place: Transform::new(turn, Point::new(t.at.0, t.at.1)),
                    }));
                }
                RawItem::Pin(p) => {
                    if !is_wire_name(&p.pin) {
                        self.problem(format!("{:?} can't be a pin", p.pin));
                    }
                    let turn = if p.flip {
                        Orientation::MY
                    } else {
                        Orientation::R0
                    };
                    out.signs.push(Sign::Plain(SchematicPart {
                        symbol: Symbol::Pin(p.pin),
                        place: Transform::new(turn, Point::new(p.at.0, p.at.1)),
                    }));
                }
                RawItem::Name(n) => {
                    if !is_wire_name(&n.name) {
                        self.problem(format!("{:?} can't be the name of a wire", n.name));
                    }
                    out.signs.push(Sign::Plain(SchematicPart {
                        symbol: Symbol::Name(n.name),
                        place: Transform::translate(n.at.0, n.at.1),
                    }));
                }
                RawItem::Wire(w) => {
                    for ends in w.wire.windows(2) {
                        let [a, b] = [ends[0], ends[1]].map(|p| Point::new(p.0, p.1));
                        match Segment::new(a, b) {
                            Some(s) => out.wires.push(s),
                            None => self.problem("a wire has to be level or upright"),
                        }
                    }
                }
                RawItem::Cell(c) => {
                    let Some(inside) = self.cells.get(&c.cell).cloned() else {
                        let names: Vec<&str> = self.cells.keys().map(String::as_str).collect();
                        let names = names.join(", ");
                        self.problem(format!("unknown cell {:?}; use one of {names}", c.cell));
                        continue;
                    };
                    if c.open {
                        if c.at != (0.0, 0.0) || c.called.is_some() {
                            self.problem("an open cell has to be at [0, 0], without a name");
                        }
                        let mut inside = self.layout(inside);
                        out.shapes.append(&mut inside.shapes);
                        out.labels.append(&mut inside.labels);
                        out.placed.append(&mut inside.placed);
                        continue;
                    }
                    let pitch = match c.rows {
                        1 => self.place(c.pitch, 0.0),
                        _ => self.place(0.0, c.pitch),
                    };
                    let many = c.columns != 1 || c.rows != 1;
                    let one_way = c.columns == 1 || c.rows == 1;
                    let array = Array::new(c.columns, c.rows, pitch).filter(|_| one_way);
                    if many != array.is_some() || (many && c.pitch <= 0.0) {
                        self.problem("an array has two or more `columns` or `rows`, and a `pitch`");
                    }
                    out.placed.push(Placed {
                        inside: self.layout(inside),
                        cell: c.called.unwrap_or(c.cell),
                        at: self.place(c.at.0, c.at.1),
                        turn: match c.turn {
                            Turn::None => Orientation::R0,
                            Turn::UpsideDown => Orientation::MX,
                            Turn::LeftToRight => Orientation::MY,
                            Turn::Around => Orientation::R180,
                        },
                        array,
                    });
                }
            }
        }
        for s in &out.signs {
            if let Sign::Cell(name, ..) = s
                && !out.spare.iter().any(|c| c.0 == *name)
                && !out.placed.iter().any(|c| c.cell == *name)
            {
                self.problem(format!(
                    "{name:?} has a symbol, so it should be placed or spare"
                ));
            }
            if let Sign::Cell(name, ..) = s
                && self.cells.get(name).is_some_and(|c| !c.iter().any(is_pin))
            {
                self.problem(format!("{name:?} has no pins for a symbol"));
            }
        }
        out
    }

    /// Outlines to trace, which are shapes and nothing else.
    fn ghost(&mut self, items: Vec<RawItem>) -> Layout {
        let out = self.layout(items);
        if !out.labels.is_empty() || !out.placed.is_empty() {
            self.problem("a `ghost` can only have shapes");
        }
        out
    }

    fn checks(&mut self, texts: &[String], ghost: &Layout) -> Vec<Check> {
        let mut out = Vec::new();
        for c in texts {
            match Check::parse(c, self.tech) {
                Ok(Check::MatchesGhost) if ghost.shapes.is_empty() => {
                    self.problem("matches_ghost() needs a `ghost`");
                }
                Ok(c) => out.push(c),
                Err(e) => self.problem(format!("check {c:?}: {e}")),
            }
        }
        out
    }

    fn fault(&mut self, breaks: Option<String>, makes: Option<String>) -> Fault {
        let result = match (breaks, makes) {
            (Some(rule), None) => rule_index(&rule, self.tech).map(Fault::Rule),
            (None, Some(check)) => Check::parse(&check, self.tech)
                .map(Fault::Check)
                .map_err(|e| format!("makes {check:?}: {e}")),
            _ => Err("needs either `breaks` or `makes`".into()),
        };
        result.unwrap_or_else(|e| {
            self.problem(e);
            Fault::Rule(0)
        })
    }

    /// Reads levels such as `A=1, B=0`.
    fn row(&mut self, text: &str) -> Vec<Setting> {
        let mut out = Vec::new();
        for part in text.split(',') {
            match part.split_once('=').map(|(n, l)| (n.trim(), l.trim())) {
                // A[8]=200 is short for the levels of A0 to A7.
                Some((name, number)) if name.ends_with(']') => {
                    let bus = name.trim_end_matches(']').split_once('[');
                    let bus = bus.and_then(|(n, bits)| Some((n, bits.parse::<u32>().ok()?)));
                    match (bus, number.parse::<u64>()) {
                        (Some((name, bits @ 1..64)), Ok(n)) if n >> bits == 0 => {
                            out.extend(
                                (0..bits).map(|i| (format!("{name}{i}"), Some(n >> i & 1 == 1))),
                            );
                        }
                        _ => self.problem(format!("{:?} should look like A[8]=200", part.trim())),
                    }
                }
                Some((name, "0")) => out.push((name.to_owned(), Some(false))),
                Some((name, "1")) => out.push((name.to_owned(), Some(true))),
                Some((name, "Z")) => out.push((name.to_owned(), None)),
                _ => self.problem(format!("{:?} should look like A=1", part.trim())),
            }
        }
        out
    }

    fn experiment(
        &mut self,
        name: &str,
        set: BTreeMap<String, f64>,
        controls: Option<Vec<String>>,
        aims: Vec<RawAim>,
        solution: BTreeMap<String, f64>,
        hint: String,
    ) -> StepKind {
        let kind = match SimKind::ALL.iter().find(|(n, _)| *n == name) {
            Some((_, kind)) => *kind,
            None => {
                let names: Vec<&str> = SimKind::ALL.iter().map(|(n, _)| *n).collect();
                self.problem(format!(
                    "unknown simulation {name:?}; use one of {}",
                    names.join(", ")
                ));
                // Anything will do: the lesson is refused.
                return StepKind::Read;
            }
        };
        let mut sim = Sim::new(kind);
        for (name, v) in &set {
            if let Err(e) = sim.set_named(name, *v) {
                self.problem(format!("set: {e}"));
            }
        }
        let mut solved = sim.clone();
        for (name, v) in &solution {
            if let Err(e) = solved.set_named(name, *v) {
                self.problem(format!("solution: {e}"));
            }
        }
        let all = kind.controls();
        let mut shown = Vec::new();
        match controls {
            None => shown.extend(0..all.len()),
            Some(names) => {
                for n in names {
                    match all.iter().position(|c| c.name == n) {
                        Some(i) => shown.push(i),
                        None => {
                            self.problem(format!("the simulation has no control called {n:?}"));
                        }
                    }
                }
            }
        }
        for name in solution.keys() {
            if !shown.iter().any(|i| all[*i].name == name) {
                self.problem(format!("the solution uses {name:?}, which isn't shown"));
            }
        }
        if aims.is_empty() {
            self.problem("needs at least one [[step.aim]]");
        }
        let aims = aims
            .into_iter()
            .map(|a| {
                if sim.value(&a.reading).is_none() {
                    self.problem(format!("the simulation has no reading {:?}", a.reading));
                }
                if a.min.is_none() && a.max.is_none() {
                    self.problem(format!("the aim {:?} needs `min` or `max`", a.text));
                }
                Aim {
                    text: a.text,
                    reading: a.reading,
                    min: a.min.unwrap_or(f64::NEG_INFINITY),
                    max: a.max.unwrap_or(f64::INFINITY),
                }
            })
            .collect();
        StepKind::Experiment {
            sim,
            controls: shown,
            aims,
            solution: solved,
            hint,
        }
    }

    /// What to show in place of the canvas.
    fn screen(&mut self, program: Option<String>, shows: Option<String>) -> Option<Screen> {
        match (program, shows) {
            (Some(_), Some(_)) => {
                self.problem("only one of `program` and `shows` can be there");
                None
            }
            (Some(text), None) => Some(Screen::Program(text)),
            (None, Some(text)) => {
                let digits = text.strip_prefix("0x");
                let word = match digits.map(|d| u32::from_str_radix(d, 16)) {
                    Some(Ok(word)) => word,
                    _ => self.instruction(&text).encode(),
                };
                Some(Screen::Bits(word))
            }
            (None, None) => None,
        }
    }

    fn instruction(&mut self, text: &str) -> Instruction {
        parse_instruction(text).unwrap_or_else(|e| {
            self.problem(format!("{text:?}: {e}"));
            Instruction::decode(0x13).expect("nop")
        })
    }

    fn op(&mut self, name: &str) -> Option<iclp_riscv::Op> {
        let op = iclp_riscv::Op::named(name);
        if op.is_none() {
            self.problem(format!("unknown instruction {name:?}"));
        }
        op
    }

    fn step(&mut self, raw: RawStep) -> Step {
        let mut shown = false;
        let mut kept = None;
        let mut table = None;
        let mut seen = View::default();
        let mut screen = None;
        let (title, text, start, kind) = match raw {
            RawStep::Read {
                title,
                text,
                start,
                view,
                netlist,
                program,
                shows,
            } => {
                seen = view;
                shown = netlist;
                screen = self.screen(program, shows);
                (title, text, start, StepKind::Read)
            }
            RawStep::Draw {
                title,
                text,
                start,
                view,
                netlist,
                ghost,
                check,
                solution,
                hint,
                generator,
                keep,
                table: given,
            } => {
                seen = view;
                shown = netlist;
                kept = keep;
                table = given.and_then(|t| match Table::parse(&t) {
                    Ok(t) => Some(t),
                    Err(e) => {
                        self.problem(format!("in the table, {e}"));
                        None
                    }
                });
                let ghost = Box::new(self.ghost(ghost));
                let checks = self.checks(&check, &ghost);
                if check.is_empty() {
                    self.problem("needs at least one check");
                }
                let kind = StepKind::Draw {
                    ghost,
                    checks,
                    solution: Box::new(self.layout(solution)),
                    hint,
                    generator,
                };
                (title, text, start, kind)
            }
            RawStep::Mistake {
                title,
                text,
                start,
                ghost,
                breaks,
                makes,
                broken,
                after,
                check,
                fixed,
                hint,
            } => {
                let ghost = Box::new(self.ghost(ghost));
                let kind = StepKind::Mistake {
                    fault: self.fault(breaks, makes),
                    checks: self.checks(&check, &ghost),
                    ghost,
                    broken: Box::new(self.layout(broken)),
                    after,
                    fixed: Box::new(self.layout(fixed)),
                    hint,
                };
                (title, text, start, kind)
            }
            RawStep::Quiz {
                title,
                text,
                start,
                view,
                netlist,
                program,
                shows,
                choice,
            } => {
                seen = view;
                shown = netlist;
                screen = self.screen(program, shows);
                if choice.len() < 2 || choice.iter().filter(|c| c.right).count() != 1 {
                    self.problem("needs at least two choices, exactly one with `right = true`");
                }
                let choices = choice
                    .into_iter()
                    .map(|c| Choice {
                        text: c.text,
                        reply: c.reply,
                        right: c.right,
                    })
                    .collect();
                (title, text, start, StepKind::Quiz { choices })
            }
            RawStep::Experiment {
                title,
                text,
                sim,
                set,
                controls,
                aim,
                solution,
                hint,
            } => {
                let kind = self.experiment(&sim, set, controls, aim, solution, hint);
                (title, text, None, kind)
            }
            RawStep::Probe {
                title,
                text,
                start,
                view,
                rows,
                wire,
                gives,
                in_order,
                hint,
                keep,
            } => {
                seen = view;
                kept = keep;
                if rows.is_empty() {
                    self.problem("needs at least one row");
                }
                if !gives.is_empty() && (wire.is_none() || gives.len() != rows.len()) {
                    self.problem("`gives` needs a `wire`, and one level for each row");
                }
                let rows: Vec<_> = rows.iter().map(|r| self.row(r)).collect();
                if in_order && rows.windows(2).any(|w| w[0] == w[1]) {
                    self.problem("two rows after each other are the same");
                }
                let kind = StepKind::Probe {
                    rows,
                    wire,
                    gives,
                    in_order,
                    hint,
                };
                (title, text, start, kind)
            }
            RawStep::Spice {
                title,
                text,
                start,
                raise,
                rest,
                memory,
                load,
                hint,
            } => {
                let what = match raise {
                    Some(_) if rest || memory => {
                        self.problem("only one of `raise`, `rest` and `memory` can be there");
                        Voltages::Rest
                    }
                    Some(input) => Voltages::Raise(input),
                    None if rest => Voltages::Rest,
                    None if memory => Voltages::Memory,
                    None => Voltages::All,
                };
                let setup = Setup { what, load };
                (title, text, start, StepKind::Spice { setup, hint })
            }
            RawStep::Compare {
                title,
                text,
                start,
                circuit,
                same,
                hint,
            } => {
                let circuit = known(&circuit).unwrap_or_else(|e| {
                    self.problem(e);
                    &iclp_extract::KNOWN[0]
                });
                let kind = StepKind::Compare {
                    circuit,
                    same,
                    hint,
                };
                (title, text, start, kind)
            }
            RawStep::Slice {
                title,
                text,
                start,
                through,
                line: [x0, y0, x1, y1],
                hint,
            } => {
                through.iter().for_each(|l| self.known(l));
                let kind = StepKind::Slice {
                    through,
                    line: (self.place(x0, y0), self.place(x1, y1)),
                    hint,
                };
                (title, text, start, kind)
            }
            RawStep::WriteRule {
                title,
                text,
                start,
                rule,
                given,
                why,
                examples,
                layer,
                solution,
                fine,
                wrong,
                hint,
            } => {
                let layer = layer.map(|l| LayerText {
                    name: l.name,
                    formula: l.formula,
                    description: l.description,
                    color: l.color,
                });
                let blank = |l: &LayerText| LayerText {
                    formula: String::new(),
                    ..l.clone()
                };
                let trials = |keeps, all: Vec<RawTrial>| {
                    all.into_iter().map(move |t| Trial {
                        about: t.about,
                        example: example(keeps, t.shapes),
                    })
                };
                for (what, all) in [("fine", &fine), ("wrong", &wrong)] {
                    if all.is_empty() {
                        self.problem(format!("needs at least one layout that is {what}"));
                    }
                }
                let task = RuleTask {
                    given: Written {
                        rule: given.text(&rule),
                        layer: layer.as_ref().map(blank),
                    },
                    solution: Written {
                        rule: solution.text(&rule),
                        layer,
                    },
                    why,
                    examples,
                    trials: trials(true, fine).chain(trials(false, wrong)).collect(),
                };
                if let Err(e) = task.test(&task.solution, self.tech) {
                    self.problem(format!("the solution can't be used: {e}"));
                }
                let task = Box::new(task);
                (title, text, start, StepKind::WriteRule { task, hint })
            }
            RawStep::Program {
                title,
                text,
                program,
                gives,
                leaves,
                prints,
                uses,
                tries,
                solution,
                hint,
            } => {
                screen = self.screen(program.clone(), None);
                let solution = solution.or(program).unwrap_or_else(|| {
                    self.problem("needs a `solution` or a `program`");
                    String::new()
                });
                let gives = gives.into_iter().filter_map(|(name, value)| {
                    let register = iclp_riscv::register(&name);
                    if register.is_none() {
                        self.problem(format!("unknown register {name:?}"));
                    }
                    Some((register?, value as u32))
                });
                let task = ProgramTask {
                    gives: gives.collect(),
                    leaves: leaves.into_iter().collect(),
                    prints,
                    uses: uses.into_iter().filter_map(|u| self.op(&u)).collect(),
                    tries: tries.into_iter().map(Try::from).collect(),
                    solution,
                };
                let task = Box::new(task);
                (title, text, None, StepKind::Program { task, hint })
            }
            RawStep::Debug {
                title,
                text,
                start,
                program,
                until,
                hint,
            } => {
                seen = View::Schematic;
                if let Err(e) = iclp_riscv::assemble(&program) {
                    let e: Vec<String> = e.iter().map(ToString::to_string).collect();
                    self.problem(format!("the program has mistakes: {}", e.join(" ")));
                }
                let until = match until {
                    RawUntil::Cycle(n) => Until::Cycle(n),
                    RawUntil::Word(RawEnd::End) => Until::End,
                    RawUntil::Word(RawEnd::Wrong) => Until::Wrong,
                };
                let program = program.trim_start_matches('\n').to_owned();
                let kind = StepKind::Debug {
                    program,
                    until,
                    hint,
                };
                (title, text, start, kind)
            }
            RawStep::Encode {
                title,
                text,
                shows,
                target,
                reply,
                hint,
            } => {
                screen = self.screen(None, Some(shows));
                let target = self.instruction(&target);
                let kind = StepKind::Encode {
                    target,
                    reply,
                    hint,
                };
                (title, text, None, kind)
            }
            RawStep::Decode {
                title,
                text,
                shows,
                reply,
                hint,
            } => {
                let answer = self.instruction(&shows);
                screen = self.screen(None, Some(shows));
                let kind = StepKind::Decode {
                    answer,
                    reply,
                    hint,
                };
                (title, text, None, kind)
            }
            RawStep::Number {
                title,
                text,
                start,
                netlist,
                program,
                shows,
                answer,
                tolerance,
                base,
                unit,
                reply,
                hint,
            } => {
                shown = netlist;
                screen = self.screen(program, shows);
                if ![2, 10, 16].contains(&base) {
                    self.problem("base must be 2, 10 or 16");
                }
                if base != 10 && (answer.fract() != 0.0 || answer < 0.0 || tolerance != 0.0) {
                    self.problem("an answer in binary or hexadecimal must be a whole number");
                }
                let kind = StepKind::Number {
                    answer,
                    tolerance,
                    base,
                    unit,
                    reply,
                    hint,
                };
                (title, text, start, kind)
            }
        };
        Step {
            title,
            text,
            start: start.map(|s| self.layout(s)),
            screen,
            view: seen,
            netlist: shown,
            keep: kept,
            table,
            kind,
        }
    }
}

impl Step {
    /// Whether the learner does something on the canvas.
    pub fn needs_canvas(&self) -> bool {
        match &self.kind {
            StepKind::Draw { .. }
            | StepKind::Mistake { .. }
            | StepKind::Probe { .. }
            | StepKind::Spice { .. }
            | StepKind::Compare { .. }
            | StepKind::Debug { .. }
            | StepKind::Slice { .. } => true,
            StepKind::WriteRule { task, .. } => task.examples,
            _ => false,
        }
    }

    /// The circuit that a drawing step compares the learner's work with.
    pub fn compared_with(&self) -> Option<&'static Known> {
        let (checks, fault) = match &self.kind {
            StepKind::Draw { checks, .. } => (checks, None),
            StepKind::Mistake { checks, fault, .. } => (checks, Some(fault)),
            _ => return None,
        };
        let fault = match fault {
            Some(Fault::Check(c)) => Some(c),
            _ => None,
        };
        fault
            .into_iter()
            .chain(checks)
            .find_map(Check::compared_with)
    }
}

impl Lesson {
    /// Reads a lesson from TOML text, for the technology that it names.
    pub fn read(src: &str) -> Result<(Lesson, Technology), LessonError> {
        let raw: RawFile = toml::from_str(src).map_err(|e| LessonError::Syntax(e.to_string()))?;
        let name = &raw.lesson.technology;
        let tech = iclp_tech::bundled(name).ok_or_else(|| {
            LessonError::Invalid(vec![format!("lesson: unknown technology {name:?}")])
        })?;
        Ok((Lesson::from_toml(src, &tech)?, tech))
    }

    /// Reads a lesson from TOML text. Every mistake found is reported.
    pub fn from_toml(src: &str, tech: &Technology) -> Result<Lesson, LessonError> {
        let raw: RawFile = toml::from_str(src).map_err(|e| LessonError::Syntax(e.to_string()))?;
        let cells = CELLS.iter().find(|c| c.0 == tech.name).map_or("", |c| c.1);
        let mut load = Loader {
            tech,
            cells: toml::from_str(cells).map_err(|e| LessonError::Syntax(e.to_string()))?,
            at: "lesson".into(),
            problems: Vec::new(),
        };
        if raw.lesson.technology != tech.name {
            load.problem(format!(
                "is for the technology {:?}, not {:?}",
                raw.lesson.technology, tech.name
            ));
        }
        if raw.step.is_empty() {
            load.problem("needs at least one step");
        }
        let start = load.layout(raw.lesson.start);
        let mut steps = Vec::new();
        for (i, s) in raw.step.into_iter().enumerate() {
            load.at = format!("step {}", i + 1);
            steps.push(load.step(s));
        }
        if !load.problems.is_empty() {
            return Err(LessonError::Invalid(load.problems));
        }
        Ok(Lesson {
            key: raw.lesson.key.unwrap_or_else(|| raw.lesson.id.clone()),
            id: raw.lesson.id,
            edition: raw.lesson.edition,
            title: raw.lesson.title,
            module: raw.lesson.module,
            minutes: raw.lesson.minutes,
            technology: raw.lesson.technology,
            cpu: raw.lesson.cpu,
            start,
            steps,
        })
    }

    /// What a learner who followed the model answers would have on the
    /// canvas when `step` begins. Used to pick a lesson up in the middle.
    pub fn layout_at(&self, step: usize) -> Layout {
        let mut now = &self.start;
        for (i, s) in self.steps.iter().enumerate().take(step + 1) {
            if let Some(start) = &s.start {
                now = start;
            }
            if i < step {
                match &s.kind {
                    StepKind::Draw { solution, .. } => now = solution,
                    StepKind::Mistake { fixed, .. } => now = fixed,
                    _ => {}
                }
            }
        }
        now.clone()
    }

    /// The box around everything that is drawn on the same canvas as in `step`,
    /// to choose a view that suits every step until it is cleared.
    pub fn extent(&self, step: usize) -> Option<Rect> {
        let clears = |i: &usize| self.steps[*i].start.is_some();
        let last = self.steps.len();
        let first = (0..=step.min(last - 1)).rev().find(clears);
        let end = (step + 1..last).find(clears).unwrap_or(last);
        let mut all: Vec<&Layout> = Vec::new();
        if first.is_none() {
            all.push(&self.start);
        }
        for s in &self.steps[first.unwrap_or(0)..end] {
            all.extend(&s.start);
            match &s.kind {
                StepKind::Draw {
                    ghost, solution, ..
                } => all.extend([&**ghost, &**solution]),
                StepKind::Mistake {
                    ghost,
                    broken,
                    fixed,
                    ..
                } => all.extend([&**ghost, &**broken, &**fixed]),
                _ => {}
            }
        }
        all.into_iter()
            .filter_map(Layout::bbox)
            .reduce(|a, b| a.union_bbox(&b))
    }

    /// Whether there are cells to place in a step.
    pub fn has_cells(&self, step: usize) -> bool {
        !self.layout_at(step).spare.is_empty()
    }

    /// Whether the generator can be used in a step: from the first step that
    /// asks for it.
    pub fn has_generator(&self, step: usize) -> bool {
        self.steps
            .iter()
            .take(step + 1)
            .any(|s| matches!(s.kind, StepKind::Draw { generator, .. } if generator))
    }
}
