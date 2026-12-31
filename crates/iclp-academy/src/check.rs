// SPDX-License-Identifier: GPL-2.0-or-later
//! The check language: small questions about a design, such as
//! `exists(layer='metal1', min_w='3 lambda', min_h='20 lambda')`.

use iclp_cpu::parts;
use iclp_db::{CellId, Library};
use iclp_drc::{Report, describe_length};
use iclp_extract::{Circuit, KNOWN, Known, Netlist, Transistor};
use iclp_geom::{Coord, Orientation, Rect, Region};
use iclp_riscv::Format;
use iclp_sim::{Adder, Alu, Formula, Memory, Next, Pins, Ram, Simulator, TruthTable, When};
use iclp_tech::Technology;
use iclp_tech::units::{Units, parse_length};
use std::cell::OnceCell;

/// A design and the result of checking it, for marking a learner's work.
#[derive(Debug)]
pub struct Design<'a> {
    /// The design.
    pub lib: &'a Library,
    /// The cell the learner is drawing in.
    pub cell: CellId,
    /// The lesson's technology.
    pub tech: &'a Technology,
    /// The design rule check of that cell as it is now.
    pub report: &'a Report,
    /// Worked out when a check first asks for it.
    circuit: OnceCell<Circuit>,
    truth: OnceCell<Option<TruthTable>>,
    schematic: OnceCell<Option<Netlist>>,
    cpu: OnceCell<Option<iclp_cpu::Circuit>>,
    simulator: OnceCell<(Simulator, Pins)>,
}

impl<'a> Design<'a> {
    /// A cell with the result of checking it.
    pub fn new(lib: &'a Library, cell: CellId, tech: &'a Technology, report: &'a Report) -> Self {
        Design {
            lib,
            cell,
            tech,
            report,
            circuit: OnceCell::new(),
            truth: OnceCell::new(),
            schematic: OnceCell::new(),
            cpu: OnceCell::new(),
            simulator: OnceCell::new(),
        }
    }

    fn circuit(&self) -> &Circuit {
        self.circuit
            .get_or_init(|| iclp_extract::circuit(self.lib, self.cell, self.tech))
    }

    /// The circuit of the schematic, if there is one.
    fn schematic(&self) -> Option<&Netlist> {
        let read = || iclp_schematic::circuit(self.lib, self.cell, self.tech).ok();
        let read = self.schematic.get_or_init(|| read().map(|d| d.netlist));
        read.as_ref()
    }

    /// The schematic, ready to be simulated.
    fn cpu(&self) -> Result<&iclp_cpu::Circuit, String> {
        let read = || iclp_cpu::Circuit::from_netlist(self.schematic()?, self.tech).into();
        let read = self.cpu.get_or_init(read);
        read.as_ref().ok_or("There is no circuit yet.".into())
    }

    /// The circuit with nothing on its inputs, and its pins.
    fn simulator(&self) -> &(Simulator, Pins) {
        self.simulator.get_or_init(|| {
            let start = Simulator::new(self.circuit(), self.tech);
            let pins = Pins::new(self.circuit(), &start);
            (start, pins)
        })
    }

    /// The schematic, if there is no layout yet, and how many transistors it has.
    /// Then what the circuit does is asked of the schematic.
    fn only_schematic(&self) -> Option<(&iclp_cpu::Circuit, usize)> {
        if self.lib.flat_shape_count(self.cell) > 0 {
            return None;
        }
        Some((self.cpu().ok()?, self.schematic()?.parts.len()))
    }

    fn truth(&self) -> Option<&TruthTable> {
        let read = || match self.only_schematic() {
            Some((c, count)) => TruthTable::of(&c.sim, c.pins.clone(), count),
            None => TruthTable::new(self.circuit(), self.tech),
        };
        self.truth.get_or_init(|| read().ok()).as_ref()
    }

    /// Whether this is an adder that gets every sum right.
    fn adds(&self, bits: usize, subtracts: bool) -> bool {
        let find = |pins: &Pins| {
            Adder::new(pins).filter(|a| a.bits() == bits && a.subtracts() == subtracts)
        };
        if let Some((c, count)) = self.only_schematic() {
            let adder = find(&c.pins).filter(|_| count > 0);
            return adder.is_some_and(|a| a.test(&c.sim, &c.pins, count).wrong == 0);
        }
        let (start, pins) = self.simulator();
        let count = self.circuit().transistors.len();
        let adder = find(pins).filter(|_| count > 0);
        adder.is_some_and(|a| a.test(start, pins, count).wrong == 0)
    }

    /// Whether this is the same circuit as a ready-made one, which is what LVS
    /// asks. An empty design isn't compared.
    fn is_same(&self, as_what: &Known) -> Option<bool> {
        if self.lib.flat_shape_count(self.cell) == 0 {
            return None;
        }
        let want = as_what.netlist(self.tech).ok()?;
        let result = iclp_extract::compare(self.circuit(), &want, self.tech);
        Some(result.differences.is_empty())
    }

    /// The transistors of a kind: a place in the technology's list.
    fn transistors(&self, device: usize) -> impl Iterator<Item = &Transistor> {
        let all = self.circuit().transistors.iter();
        all.filter(move |t| t.device == device)
    }

    /// The wires with this name.
    fn named(&self, name: &str) -> Vec<usize> {
        let nets = self.circuit().nets.iter().enumerate();
        nets.filter(|(_, n)| n.names.iter().any(|n| n == name))
            .map(|(i, _)| i)
            .collect()
    }

    /// The merged shapes on a layer, drawn or derived. Shapes with diagonal edges, which
    /// lessons don't use, count as nothing.
    fn region(&self, layer: &str) -> Region {
        let drawn = |name: &str| match self.lib.find_layer(name) {
            Some(l) => self.lib.region(self.cell, l).ok(),
            None => Some(Region::new()),
        };
        self.tech
            .any_layer(layer)
            .and_then(|l| self.tech.region(l, &drawn))
            .unwrap_or_default()
    }
}

/// What a step wants traced.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tracing<'a> {
    /// The outlines.
    pub ghost: &'a [(String, Rect)],
    /// What was there when the step began, which may stay.
    pub before: &'a [(String, Rect)],
}

/// One question about a design. Lesson files write them as text.
#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    /// `exists(layer='poly', min_w='2 lambda', min_h='10 lambda')`: one piece
    /// of the layer is at least this big, measured across its outline.
    Exists {
        /// Layer name.
        layer: String,
        /// Smallest width, or 0.
        min_w: Coord,
        /// Smallest height, or 0.
        min_h: Coord,
    },
    /// `pieces(layer='metal1', count=2)`: the layer has this many separate
    /// pieces.
    Pieces {
        /// Layer name.
        layer: String,
        /// How many.
        count: usize,
    },
    /// `crosses(a='poly', b='ndiff')`: the two layers overlap somewhere.
    Crosses {
        /// First layer name.
        a: String,
        /// Second layer name.
        b: String,
    },
    /// `transistors(device='nmos', count=2, w='8 lambda', l='2 lambda')`:
    /// this many transistors of the kind, or of the kind and size.
    Transistors {
        /// The kind: a place in the technology's list.
        device: usize,
        /// How many.
        count: usize,
        /// Their width, if it matters.
        w: Option<Coord>,
        /// Their length, if it matters.
        l: Option<Coord>,
    },
    /// `wired(device='nmos')`: there is one, and metal1 reaches the gate, the
    /// source and the drain of every one, on three separate wires.
    Wired {
        /// The kind: a place in the technology's list.
        device: usize,
    },
    /// `side_by_side(device='nmos', count=2)`: this many, all with the same
    /// gate, source and drain, so that they work as one.
    SideBySide {
        /// The kind: a place in the technology's list.
        device: usize,
        /// How many.
        count: usize,
    },
    /// `label(name='A', count=2)`: this many labels with the name, each on a
    /// wire. One, if there is no count.
    Label {
        /// The name.
        name: String,
        /// How many.
        count: usize,
    },
    /// `joined(a='A', b='B')`: one wire has both names.
    Joined {
        /// The first name.
        a: String,
        /// The second name.
        b: String,
    },
    /// `apart(a='A', b='B')`: there are wires with both names, and none has
    /// both.
    Apart {
        /// The first name.
        a: String,
        /// The second name.
        b: String,
    },
    /// `whole(name='A')`: everything with this name is one wire.
    Whole {
        /// The name.
        name: String,
    },
    /// `split(name='A')`: the name is on wires that don't touch.
    Split {
        /// The name.
        name: String,
    },
    /// `truth(wire='Y', is='not A')`: what the wire does for every combination
    /// of the inputs.
    Truth {
        /// The name of the wire.
        wire: String,
        /// The formula, as written.
        is: String,
        /// The formula.
        formula: Formula,
    },
    /// `adds(bits=8)`: it is an adder for numbers of this many bits, going by the
    /// names of its pins, and every sum that is tried is right.
    Adds {
        /// How many bits.
        bits: usize,
        /// `subtracts(bits=8)`: it can also subtract.
        subtracts: bool,
    },
    /// `shifts(bits=32)`: it moves a number to the left or right, going by the names
    /// of its pins, and everything that is tried is right.
    Calculates {
        /// How many bits.
        bits: usize,
        /// `calculates(bits=32)`: it is a whole ALU, and not only a shifter.
        all: bool,
    },
    /// `stores(words=8, bits=8)`: it is a memory, going by the names of its pins,
    /// and everything that is written can be read. A single cell has one word of
    /// one bit.
    Stores {
        /// How many words.
        words: usize,
        /// How many bits each of them has.
        bits: usize,
        /// `registers` in place of `stores`: the first one is always 0.
        registers: bool,
    },
    /// `clocked(wire='Q', next='D')`, `follows(wire='Q', is='D', when='EN')` or
    /// `counts(wire='PC', bits=32, by=4, reset='RST')`: what the wire remembers,
    /// over many changes of the inputs. The clock is CLK, unless `clock` says so.
    Remembers {
        /// What it should do.
        memory: Memory,
        /// The formulas, as written: what it takes on, and when.
        text: (String, String),
    },
    /// `runs_at(ns=2.5)`: its clock can tick this often, in every change that is
    /// tried.
    RunsAt {
        /// The time from one tick to the next, in nanoseconds.
        ns: f64,
    },
    /// `fetches()`, `immediate(formats='I S')`, `controls(signals='WE STORE')` or
    /// `runs(program='memory')`: the schematic is a part of a processor, or
    /// a whole one, that does this right.
    Cpu(CpuCheck),
    /// `placed(cell='nand2', count=2)`: this many of a cell.
    Placed {
        /// The cell's name.
        cell: String,
        /// How many.
        count: usize,
        /// `turned='around'`: only those that are turned by half a circle.
        around: bool,
    },
    /// `fits(w='60 lambda', h='49 lambda')`: the whole design is no bigger
    /// than this.
    Fits {
        /// Greatest width.
        w: Coord,
        /// Greatest height.
        h: Coord,
    },
    /// `matches(circuit='nand2')`: it is the same circuit as a ready-made one.
    Matches {
        /// The circuit.
        circuit: &'static Known,
    },
    /// `differs(circuit='nand2')`: something is drawn, and it is a different
    /// circuit.
    Differs {
        /// The circuit.
        circuit: &'static Known,
    },
    /// `drawn(circuit='and2')`: the schematic is the same circuit as a
    /// ready-made one.
    Drawn {
        /// The circuit.
        circuit: &'static Known,
    },
    /// `agrees()`: the layout and the schematic are the same circuit.
    Agrees,
    /// `matches_ghost()`: the shapes are where the step's outlines are, give
    /// or take 1λ, or half of the narrowest line in a process without it.
    MatchesGhost,
    /// `no_violations()` or `no_violations(rule='poly.width')`.
    NoViolations {
        /// Only this rule: an index into the technology's rules.
        rule: Option<usize>,
    },
}

/// What a processor or a part of one should do. See [`iclp_cpu::parts`].
#[derive(Debug, Clone, PartialEq)]
pub enum CpuCheck {
    /// It reads one instruction after the other.
    Fetches,
    /// It puts the numbers of instructions in these formats together.
    Immediate(Vec<Format>),
    /// It makes these signals.
    Controls(Vec<&'static str>),
    /// It runs one of ICLP's programs.
    Runs(&'static str),
}

impl CpuCheck {
    fn test(&self, d: &Design) -> Result<(), String> {
        let circuit = d.cpu()?;
        match self {
            CpuCheck::Fetches => parts::fetches(circuit),
            CpuCheck::Immediate(formats) => parts::immediate(circuit, formats),
            CpuCheck::Controls(signals) => parts::controls(circuit, signals),
            CpuCheck::Runs(program) => parts::runs(circuit, program),
        }
    }

    fn goal(&self) -> String {
        match self {
            CpuCheck::Fetches => "Fetches one instruction after the other, from address 0".into(),
            CpuCheck::Immediate(formats) => {
                let letters: Vec<&str> = formats.iter().map(|f| f.letter()).collect();
                format!(
                    "Finds the number in instructions of format {}",
                    letters.join(", ")
                )
            }
            CpuCheck::Controls(signals) => {
                format!("{} right for every instruction", signals.join(", "))
            }
            CpuCheck::Runs(program) => match *program {
                "numbers" => "Runs addi, andi, slli and the others with a number",
                "registers" => "Runs add, sub, sll and the others with two registers",
                "memory" => "Runs lw, sw, and the other loads and stores",
                "branches" => "Runs beq, blt, and the other branches",
                "jumps" => "Runs jal and jalr",
                _ => "Runs lui and auipc",
            }
            .into(),
        }
    }
}

/// The words in a setting, each found in a list.
fn words<T>(text: &str, find: impl Fn(&str) -> Option<T>) -> Result<Vec<T>, String> {
    let words = text.split_whitespace();
    let found = words.map(|w| find(w).ok_or_else(|| format!("unknown name {w:?}")));
    let found: Vec<T> = found.collect::<Result<_, _>>()?;
    match found.is_empty() {
        true => Err("needs at least one name".into()),
        false => Ok(found),
    }
}

impl Check {
    /// Reads a check. Names of layers and rules must exist in `tech`.
    pub fn parse(text: &str, tech: &Technology) -> Result<Check, String> {
        let (name, args) = split_call(text)?;
        let mut args = Args { args, tech };
        let check = match name {
            "exists" => Check::Exists {
                layer: args.layer("layer")?,
                min_w: args.length("min_w")?.unwrap_or(0),
                min_h: args.length("min_h")?.unwrap_or(0),
            },
            "pieces" => Check::Pieces {
                layer: args.layer("layer")?,
                count: args.count()?.ok_or("needs `count`")?,
            },
            "transistors" => Check::Transistors {
                device: args.device()?,
                count: args.count()?.ok_or("needs `count`")?,
                w: args.length("w")?,
                l: args.length("l")?,
            },
            "wired" if tech.layer("metal1").is_none() => {
                return Err("wired needs a layer called metal1".into());
            }
            "wired" => Check::Wired {
                device: args.device()?,
            },
            "side_by_side" => Check::SideBySide {
                device: args.device()?,
                count: args.count()?.ok_or("needs `count`")?,
            },
            "label" => Check::Label {
                name: args.need("name")?,
                count: args.count()?.unwrap_or(1),
            },
            "joined" => Check::Joined {
                a: args.need("a")?,
                b: args.need("b")?,
            },
            "apart" => Check::Apart {
                a: args.need("a")?,
                b: args.need("b")?,
            },
            "whole" => Check::Whole {
                name: args.need("name")?,
            },
            "split" => Check::Split {
                name: args.need("name")?,
            },
            "truth" => {
                let is = args.need("is")?;
                Check::Truth {
                    wire: args.need("wire")?,
                    formula: Formula::parse(&is)?,
                    is,
                }
            }
            "adds" | "subtracts" => Check::Adds {
                bits: args.number("bits")?.ok_or("needs `bits`")?,
                subtracts: name == "subtracts",
            },
            "shifts" | "calculates" => Check::Calculates {
                bits: args.number("bits")?.ok_or("needs `bits`")?,
                all: name == "calculates",
            },
            "stores" | "registers" => Check::Stores {
                registers: name == "registers",
                words: args.number("words")?.ok_or("needs `words`")?,
                bits: args.number("bits")?.ok_or("needs `bits`")?,
            },
            "clocked" | "follows" | "counts" => {
                let mut text = (String::new(), String::new());
                let when = match name {
                    "follows" => {
                        text.1 = args.need("when")?;
                        When::While(Formula::parse(&text.1)?)
                    }
                    _ => {
                        text.1 = args.take("clock").unwrap_or("CLK".into());
                        When::Rises(text.1.clone())
                    }
                };
                let next = if name == "counts" {
                    Next::Count {
                        by: args.number("by")?.ok_or("needs `by`")? as u64,
                        reset: args.need("reset")?,
                    }
                } else {
                    text.0 = args.need(if name == "clocked" { "next" } else { "is" })?;
                    Next::Formula(Formula::parse(&text.0)?)
                };
                let bits = args.number("bits")?;
                if bits.is_some_and(|b| !(1..=64).contains(&b)) {
                    return Err("bits can be 1 to 64".into());
                }
                let wire = args.need("wire")?;
                let memory = Memory {
                    wire,
                    bits,
                    when,
                    next,
                };
                Check::Remembers { memory, text }
            }
            "runs_at" => {
                let ns = args.need("ns")?;
                let ns: f64 = ns.parse().map_err(|_| format!("ns can't be {ns:?}"))?;
                if !(ns.is_finite() && ns > 0.0) {
                    return Err("ns has to be more than 0".into());
                }
                Check::RunsAt { ns }
            }
            "fetches" => Check::Cpu(CpuCheck::Fetches),
            "immediate" => {
                let formats = [Format::I, Format::S, Format::B, Format::U, Format::J];
                let find = |w: &str| formats.into_iter().find(|f| f.letter() == w);
                Check::Cpu(CpuCheck::Immediate(words(&args.need("formats")?, find)?))
            }
            "controls" => {
                let find = |w: &str| parts::SIGNALS.into_iter().find(|s| *s == w);
                Check::Cpu(CpuCheck::Controls(words(&args.need("signals")?, find)?))
            }
            "runs" => {
                let name = args.need("program")?;
                let mut all = parts::PROGRAMS.iter();
                let found = all.find(|p| p.0 == name);
                let found = found.ok_or_else(|| format!("unknown program {name:?}"))?;
                Check::Cpu(CpuCheck::Runs(found.0))
            }
            "placed" => Check::Placed {
                cell: args.need("cell")?,
                count: args.count()?.ok_or("needs `count`")?,
                around: match args.take("turned").as_deref() {
                    None => false,
                    Some("around") => true,
                    Some(t) => return Err(format!("turned can only be 'around', not {t:?}")),
                },
            },
            "fits" => Check::Fits {
                w: args.length("w")?.ok_or("needs `w`")?,
                h: args.length("h")?.ok_or("needs `h`")?,
            },
            "crosses" => Check::Crosses {
                a: args.layer("a")?,
                b: args.layer("b")?,
            },
            "matches" => Check::Matches {
                circuit: known(&args.need("circuit")?)?,
            },
            "differs" => Check::Differs {
                circuit: known(&args.need("circuit")?)?,
            },
            "drawn" => Check::Drawn {
                circuit: known(&args.need("circuit")?)?,
            },
            "agrees" => Check::Agrees,
            "matches_ghost" => Check::MatchesGhost,
            "no_violations" => Check::NoViolations {
                rule: match args.take("rule") {
                    Some(id) => Some(rule_index(&id, tech)?),
                    None => None,
                },
            },
            _ => {
                return Err(format!(
                    "unknown check {name:?}; use exists, pieces, crosses, transistors, wired, \
                     side_by_side, label, joined, apart, whole, split, truth, adds, subtracts, \
                     clocked, follows, counts, runs_at, fetches, immediate, controls, runs, placed, fits, \
                     matches, differs, drawn, agrees, matches_ghost or no_violations"
                ));
            }
        };
        match args.args.first() {
            Some((key, _)) => Err(format!("{name} has no setting called {key:?}")),
            None => Ok(check),
        }
    }

    /// Whether the design passes.
    pub fn passes(&self, d: &Design, tracing: Tracing<'_>) -> bool {
        match self {
            Check::Exists {
                layer,
                min_w,
                min_h,
            } => d.region(layer).components().iter().any(|c| {
                c.bbox()
                    .is_some_and(|b| b.width() >= *min_w && b.height() >= *min_h)
            }),
            Check::Pieces { layer, count } => d.region(layer).components().len() == *count,
            Check::Crosses { a, b } => !d.region(a).intersection(&d.region(b)).is_empty(),
            Check::Transistors {
                device,
                count,
                w,
                l,
            } => {
                let is = |want: &Option<Coord>, size: f64| {
                    want.is_none_or(|want| (want as f64 - size).abs() < 1.0)
                };
                let all = d.transistors(*device);
                let right = all.filter(|t| is(w, t.width) && is(l, t.length)).count();
                right == *count && d.circuit().bad_gates.is_empty()
            }
            Check::Wired { device } => {
                let Some(metal) = d.tech.layer("metal1") else {
                    return false;
                };
                let nets = &d.circuit().nets;
                let on_metal = |net: usize| nets.pieces().any(|p| p.0 == metal && p.2 == net);
                let mut all = d.transistors(*device).peekable();
                all.peek().is_some()
                    && all.all(|t| {
                        let (g, a, b) = (t.gate, t.source, t.drain);
                        g != a && g != b && a != b && [g, a, b].into_iter().all(on_metal)
                    })
            }
            Check::SideBySide { device, count } => {
                let all: Vec<_> = d
                    .transistors(*device)
                    .map(|t| (t.gate, t.source.min(t.drain), t.source.max(t.drain)))
                    .collect();
                all.len() == *count
                    && all.iter().all(|t| *t == all[0] && t.1 != t.2)
                    && d.circuit().bad_gates.is_empty()
            }
            Check::Label { name, count } => {
                let nets = &d.circuit().nets;
                let is = |id| nets.label(id).is_some_and(|l| l.text == *name);
                let labels = nets.iter().flat_map(|n| n.labels.iter().copied());
                labels.filter(|id| is(*id)).count() == *count
            }
            Check::Joined { a, b } => {
                let b = d.named(b);
                d.named(a).iter().any(|net| b.contains(net))
            }
            Check::Apart { a, b } => {
                let (a, b) = (d.named(a), d.named(b));
                !a.is_empty() && !b.is_empty() && !a.iter().any(|net| b.contains(net))
            }
            Check::Whole { name } => d.named(name).len() == 1,
            Check::Split { name } => d.named(name).len() > 1,
            Check::Truth { wire, formula, .. } => d.truth().is_some_and(|t| {
                let output = t.pins.outputs.iter().position(|p| p.name == *wire);
                let (Some(output), Ok(want)) = (output, t.expected(formula)) else {
                    return false;
                };
                let mut rows = t.rows.iter().zip(want);
                rows.all(|(row, want)| row.outputs[output].bit() == Some(want))
            }),
            Check::Adds { bits, subtracts } => d.adds(*bits, *subtracts),
            Check::Stores {
                words,
                bits,
                registers,
            } => {
                let (start, pins) = d.simulator();
                let ram = Ram::new(pins, start);
                let ram = ram.filter(|r| r.words() == *words && r.bits() == *bits);
                let ram = ram.filter(|r| r.is_registers() == *registers);
                ram.is_some_and(|r| r.is_right(start, pins, d.circuit().transistors.len()))
            }
            Check::Calculates { bits, all } => {
                let (start, pins) = d.simulator();
                let alu = Alu::new(pins);
                let alu = alu.filter(|a| a.bits() == *bits && a.is_shifter() != *all);
                alu.is_some_and(|a| {
                    let count = d.circuit().transistors.len();
                    count > 0 && a.is_right(start, pins, count)
                })
            }
            Check::Remembers { memory, .. } => remembers(d, memory).is_ok(),
            Check::RunsAt { ns } => runs_at(d, *ns).is_ok(),
            Check::Cpu(c) => c.test(d).is_ok(),
            Check::Placed {
                cell,
                count,
                around,
            } => d.lib.cell(d.cell).is_some_and(|c| {
                let is = |id| d.lib.cell(id).is_some_and(|c| c.name() == cell);
                let turned = |t: Orientation| !around || t == Orientation::R180;
                let all = c.instances().map(|(_, i)| i);
                let placed = all.filter(|i| is(i.cell) && turned(i.transform.orient));
                placed.map(|i| i.count()).sum::<usize>() == *count
            }),
            Check::Fits { w, h } => d
                .lib
                .bbox(d.cell)
                .is_some_and(|b| b.width() <= *w && b.height() <= *h),
            Check::Matches { circuit } => d.is_same(circuit) == Some(true),
            Check::Differs { circuit } => d.is_same(circuit) == Some(false),
            Check::Drawn { circuit } => d.schematic().is_some_and(|s| {
                let want = circuit.netlist(d.tech);
                want.is_ok_and(|want| s.is_same(&want, d.tech))
            }),
            Check::Agrees => d.schematic().is_some_and(|s| {
                let result = iclp_extract::compare(d.circuit(), s, d.tech);
                result.differences.is_empty()
            }),
            Check::MatchesGhost => untraced(d, tracing).is_empty(),
            Check::NoViolations { rule } => {
                d.report.unchecked.is_empty()
                    && !d
                        .report
                        .violations
                        .iter()
                        .any(|v| rule.is_none_or(|r| r == v.rule))
            }
        }
    }

    /// What is wrong, for checks that can say more than that they don't pass.
    pub fn trouble(&self, d: &Design) -> Option<String> {
        match self {
            Check::Remembers { memory, .. } => remembers(d, memory).err(),
            Check::RunsAt { ns } => runs_at(d, *ns).err(),
            Check::Cpu(c) => c.test(d).err(),
            _ => None,
        }
    }

    /// The circuit that the design is compared with, if that is what this asks.
    pub fn compared_with(&self) -> Option<&'static Known> {
        match self {
            Check::Matches { circuit } | Check::Differs { circuit } => Some(circuit),
            _ => None,
        }
    }

    /// What the learner has to do to pass, e.g. "2 separate pieces of metal1".
    pub fn goal(&self, tech: &Technology) -> String {
        match self {
            Check::Exists {
                layer,
                min_w,
                min_h,
            } => match (*min_w, *min_h) {
                (0, 0) => format!("Something drawn on {layer}"),
                (w, 0) => format!(
                    "A piece of {layer} at least {} wide",
                    describe_length(w, tech)
                ),
                (0, h) => format!(
                    "A piece of {layer} at least {} tall",
                    describe_length(h, tech)
                ),
                (w, h) => format!(
                    "A piece of {layer} at least {} wide and {} tall",
                    describe_length(w, tech),
                    describe_length(h, tech)
                ),
            },
            Check::Pieces { layer, count: 0 } => format!("Nothing on {layer}"),
            Check::Pieces { layer, count: 1 } => format!("One piece of {layer}"),
            Check::Pieces { layer, count } => format!("{count} separate pieces of {layer}"),
            Check::Crosses { a, b } => format!("{a} crossing {b}"),
            Check::Transistors {
                device,
                count,
                w,
                l,
            } => {
                let name = tech.devices[*device].name.to_uppercase();
                let count = match count {
                    1 => "One".to_owned(),
                    n => n.to_string(),
                };
                let sizes: Vec<String> = [("W", w), ("L", l)]
                    .into_iter()
                    .filter_map(|(n, v)| Some(format!("{n} = {}", describe_length((*v)?, tech))))
                    .collect();
                match sizes.is_empty() {
                    true => format!("{count} {name}"),
                    false => format!("{count} {name} with {}", sizes.join(" and ")),
                }
            }
            Check::Wired { device } => format!(
                "Metal on the source, gate and drain of the {}",
                tech.devices[*device].name.to_uppercase()
            ),
            Check::SideBySide { device, count } => format!(
                "{count} {} working side by side as one",
                tech.devices[*device].name.to_uppercase()
            ),
            Check::Label { name, count: 1 } => format!("The label {name} on a wire"),
            Check::Label { name, count } => format!("{count} labels {name}, each on a wire"),
            Check::Joined { a, b } => format!("{a} and {b} joined together"),
            Check::Apart { a, b } => format!("{a} and {b} on separate wires"),
            Check::Whole { name } => format!("{name} all one wire"),
            Check::Split { name } => format!("{name} on wires that don't touch"),
            Check::Truth { wire, is, .. } => format!("{wire} is {is}, whatever the inputs"),
            Check::Adds { bits, subtracts } => {
                let what = if *subtracts {
                    "Adds and subtracts"
                } else {
                    "Adds"
                };
                format!("{what} numbers of {bits} bits correctly")
            }
            Check::Stores {
                words: 1, bits: 1, ..
            } => "Holds a bit, which can be read".into(),
            Check::Stores {
                words,
                bits,
                registers: true,
            } => format!("Keeps {words} numbers of {bits} bits, and x0 is always 0"),
            Check::Stores { words, bits, .. } => {
                format!("Stores {words} words of {bits} bits, and reads them back")
            }
            Check::Calculates { bits, all: false } => {
                format!("Moves numbers of {bits} bits by any distance, both ways")
            }
            Check::Calculates { bits, all: true } => {
                format!("Gets all ten calculations right, with numbers of {bits} bits")
            }
            Check::Cpu(c) => c.goal(),
            Check::RunsAt { ns } => format!("Its clock can tick every {ns} ns"),
            Check::Remembers { memory, text } => {
                let (next, when) = text;
                let wire = match memory.bits {
                    Some(bits) => format!("The {bits} bits of {}", memory.wire),
                    None => memory.wire.clone(),
                };
                let one = memory.bits.is_none();
                let (becomes, keeps) = match one {
                    true => ("becomes", "keeps"),
                    false => ("become", "keep"),
                };
                match (&memory.when, &memory.next) {
                    (When::Rises(clock), Next::Formula(_)) => format!(
                        "{wire} {becomes} {next} when {clock} rises, and {keeps} it until then"
                    ),
                    (When::While(_), Next::Formula(_)) => {
                        let is_1 = match when.contains(' ') {
                            true => "",
                            false => " is 1",
                        };
                        format!(
                            "{wire} {} {next} while {when}{is_1}, and then {keeps} it",
                            if one { "is" } else { "are" }
                        )
                    }
                    (_, Next::Count { by, reset }) => format!(
                        "{} goes up by {by} when {when} rises, and starts at 0 after {reset}",
                        memory.wire
                    ),
                }
            }
            Check::Placed {
                cell,
                count,
                around,
            } => {
                let turned = if *around { ", turned right round" } else { "" };
                match count {
                    1 => format!("One {cell} cell{turned}"),
                    n => format!("{n} {cell} cells{turned}"),
                }
            }
            Check::Fits { w, h } => format!(
                "Everything within {} by {}",
                describe_length(*w, tech),
                describe_length(*h, tech)
            ),
            Check::Matches { circuit } => format!("The same circuit as {}", circuit.title),
            Check::Differs { circuit } => format!("Not the same circuit as {}", circuit.title),
            Check::Drawn { circuit } => {
                format!("A schematic with the same circuit as {}", circuit.title)
            }
            Check::Agrees => "A layout with the same circuit as the schematic".into(),
            Check::MatchesGhost => "Shapes that match the dashed outlines".into(),
            Check::NoViolations { rule: None } => "No broken design rules".into(),
            Check::NoViolations { rule: Some(r) } => {
                format!("Nothing breaks {}", tech.rules[*r].id)
            }
        }
    }
}

/// Tries many changes of the inputs. The error says what went wrong.
fn remembers(d: &Design, memory: &Memory) -> Result<(), String> {
    let (start, pins) = d.simulator();
    memory.test(start, pins, d.circuit().transistors.len())
}

/// Whether the clock can tick this often, or what is in the way.
fn runs_at(d: &Design, ns: f64) -> Result<(), String> {
    let speed = iclp_sim::Speed::new(d.circuit(), d.tech)?;
    let clocked = speed.clocked.ok_or("There is no input called CLK.")?;
    let least = clocked.period * 1e9;
    match least <= ns {
        true => Ok(()),
        false => Err(format!(
            "The clock can't tick more often than every {least:.2} ns yet."
        )),
    }
}

/// The outlines that aren't traced yet, give or take that much. If too much is drawn on
/// a layer, that is all of the layer's outlines, to show what should be there.
pub(crate) fn untraced(d: &Design, tracing: Tracing<'_>) -> Vec<(String, Rect)> {
    let Tracing { ghost, before } = tracing;
    let slack = d.tech.unit();
    let mut layers: Vec<&str> = ghost.iter().map(|(l, _)| l.as_str()).collect();
    layers.sort_unstable();
    layers.dedup();
    let mut out = Vec::new();
    for layer in layers {
        let drawn = d.region(layer);
        let rects = || ghost.iter().filter(|(l, _)| l == layer).map(|(_, r)| *r);
        let old = before.iter().filter(|(l, _)| l == layer).map(|(_, r)| *r);
        let most = Region::from_rects(rects().chain(old).map(|r| grow(r, slack)));
        let too_much = !drawn.difference(&most).is_empty();
        let left = rects().filter(|r| {
            // A thin outline still needs its middle filled.
            let core = grow(*r, -slack.min((r.width().min(r.height()) - 1) / 2));
            too_much || !Region::from_rect(core).difference(&drawn).is_empty()
        });
        out.extend(left.map(|r| (layer.to_owned(), r)));
    }
    out
}

fn grow(r: Rect, by: Coord) -> Rect {
    Rect::new(r.x0 - by, r.y0 - by, r.x1 + by, r.y1 + by)
}

/// A ready-made circuit, by name.
pub(crate) fn known(name: &str) -> Result<&'static Known, String> {
    Known::find(name).ok_or_else(|| {
        let names: Vec<&str> = KNOWN.iter().map(|k| k.name).collect();
        format!("unknown circuit {name:?}; use one of {}", names.join(", "))
    })
}

pub(crate) fn rule_index(id: &str, tech: &Technology) -> Result<usize, String> {
    tech.rules
        .iter()
        .position(|r| r.id == id)
        .ok_or_else(|| format!("unknown rule {id:?}"))
}

type Settings = Vec<(String, String)>;

struct Args<'a> {
    args: Settings,
    tech: &'a Technology,
}

impl Args<'_> {
    fn take(&mut self, key: &str) -> Option<String> {
        let i = self.args.iter().position(|(k, _)| k == key)?;
        Some(self.args.remove(i).1)
    }

    fn layer(&mut self, key: &str) -> Result<String, String> {
        let name = self.need(key)?;
        match self.tech.any_layer(&name) {
            Some(_) => Ok(name),
            None => Err(format!("unknown layer {name:?}")),
        }
    }

    fn need(&mut self, key: &str) -> Result<String, String> {
        self.take(key).ok_or_else(|| format!("needs `{key}`"))
    }

    fn count(&mut self) -> Result<Option<usize>, String> {
        self.number("count")
    }

    fn number(&mut self, key: &str) -> Result<Option<usize>, String> {
        let read = |v: String| {
            v.parse()
                .map_err(|_| format!("{key} must be a whole number, not {v:?}"))
        };
        self.take(key).map(read).transpose()
    }

    fn device(&mut self) -> Result<usize, String> {
        let name = self.need("device")?;
        let mut all = self.tech.devices.iter();
        all.position(|d| d.name == name)
            .ok_or_else(|| format!("unknown device {name:?}"))
    }

    fn length(&mut self, key: &str) -> Result<Option<Coord>, String> {
        let units = Units {
            dbu_per_micron: self.tech.dbu_per_micron,
            lambda: self.tech.lambda,
        };
        self.take(key).map(|v| parse_length(&v, units)).transpose()
    }
}

/// Splits `name(key='value', key=3)` into its name and settings.
fn split_call(text: &str) -> Result<(&str, Settings), String> {
    let bad = || format!("{text:?} should look like name(key='value')");
    let (name, rest) = text.trim().split_once('(').ok_or_else(bad)?;
    let inside = rest.strip_suffix(')').ok_or_else(bad)?;
    let mut args = Settings::new();
    if !inside.trim().is_empty() {
        // No value contains a comma: they are names, numbers, lengths and formulas.
        for part in inside.split(',') {
            let (key, value) = part.split_once('=').ok_or_else(bad)?;
            let (key, value) = (key.trim(), value.trim());
            let value = match value.strip_prefix('\'') {
                Some(v) => v.strip_suffix('\'').ok_or_else(bad)?,
                None => value,
            };
            if args.iter().any(|(k, _)| k == key) {
                return Err(format!("{key:?} is given twice"));
            }
            args.push((key.to_owned(), value.to_owned()));
        }
    }
    Ok((name.trim(), args))
}
