// SPDX-License-Identifier: GPL-2.0-or-later
//! Puts a module together: every module in it is opened, until only gates,
//! transistors and cells that aren't in the file are left.

use crate::parse::{Delay, Expr, Item, Joins, Module, Range, What, width};
use crate::{Direction, Gate, Source};
use iclp_extract::{CpuPart, CpuPartKind};
use iclp_tech::Channel;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The most parts and modules in one circuit.
const MOST: usize = 1_000_000;
/// The most wires.
const MOST_NETS: usize = 8_000_000;
/// How deep modules can be inside each other.
const DEEPEST: usize = 60;
/// The most wires side by side.
const WIDEST: usize = 65_536;

/// Always 0, and always 1.
const LOW: usize = 0;
const HIGH: usize = 1;

/// What a [`Part`] is.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// A gate. The output comes first, and then the inputs.
    Gate(Gate),
    /// A transistor: its two ends, and then its gate.
    Switch {
        /// Whether it is an NMOS or a PMOS.
        channel: Channel,
        /// What else is known about it, such as `W` and `L` in micrometres.
        about: Vec<(String, String)>,
    },
    /// A cell that isn't in the file.
    Cell {
        /// Its name.
        name: String,
        /// The names of its pins, one for each wire. Pin 3 of `A` is `A3`.
        pins: Vec<String>,
    },
}

/// Something in a [`Flat`] circuit.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Its name, with those of the modules that it is in: `X1.G2`.
    pub name: String,
    /// The line it is on.
    pub line: usize,
    /// What it is.
    pub kind: Kind,
    /// The wires that it is joined to, in the order that [`Kind`] says.
    pub joins: Vec<usize>,
    /// How long it takes to go to 1, to 0 and to nothing, in seconds, if the
    /// file says so.
    pub delay: Option<[f64; 3]>,
}

/// A circuit without any modules in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Flat {
    /// The module that it was made from.
    pub name: String,
    /// The names of its wires. Wire 3 of `[7:0] A` is `A3`.
    pub nets: Vec<String>,
    /// The wire that is always 0, if there is one.
    pub low: Option<usize>,
    /// The wire that is always 1, if there is one.
    pub high: Option<usize>,
    /// The pins, in order, with the lowest bit first.
    pub pins: Vec<(String, usize, Direction)>,
    /// What is in it.
    pub parts: Vec<Part>,
    /// The memories and registers of a processor. Memories are also in `parts`,
    /// unless the file has a module for them.
    pub blocks: Vec<CpuPart>,
    /// What is odd about it, in sentences.
    pub notes: Vec<String>,
}

/// The wires of a module, by name. The lowest bit comes first.
type Wires<'a> = HashMap<&'a str, Vec<usize>>;

struct Builder<'a> {
    source: &'a Source,
    /// Wires that are joined: each points to another one until the last.
    group: Vec<usize>,
    names: Vec<String>,
    /// How far inside each wire is. The names further out win.
    depth: Vec<usize>,
    /// What wires that are always 0 or 1 are called.
    supplies: [Option<String>; 2],
    parts: Vec<Part>,
    blocks: Vec<CpuPart>,
    opened: usize,
    notes: Vec<String>,
    /// The names of all bits of a module's wires.
    known: HashMap<&'a str, Rc<HashMap<&'a str, Vec<String>>>>,
}

fn fail<T>(line: usize, why: impl std::fmt::Display) -> Result<T, String> {
    Err(format!("line {line}: {why}"))
}

/// The numbers of the bits, from the lowest place up.
fn numbers((from, to): Range) -> impl Iterator<Item = u32> {
    (0..=from.abs_diff(to)).map(move |i| if from >= to { to + i } else { to - i })
}

/// The names of all bits, from the lowest place up. No two are the same.
fn bit_names(m: &Module) -> HashMap<&str, Vec<String>> {
    let is_plain = |n: &&String| m.wires[*n].range.is_none();
    let mut taken: HashSet<String> = m.order.iter().filter(is_plain).cloned().collect();
    let mut out = HashMap::new();
    for name in &m.order {
        let names = match m.wires[name].range {
            None => vec![name.clone()],
            Some(range) => numbers(range)
                .map(|i| {
                    let mut full = format!("{name}{i}");
                    while !taken.insert(full.clone()) {
                        full = format!("{full}_");
                    }
                    full
                })
                .collect(),
        };
        out.insert(name.as_str(), names);
    }
    out
}

impl Source {
    /// The module to use: the one with this name, or else the one that no other
    /// uses.
    pub(crate) fn top(&self, name: Option<&str>) -> Result<&Module, String> {
        let same = |m: &&Module| name.is_some_and(|n| m.name.eq_ignore_ascii_case(n));
        if let Some(m) = self.modules.iter().find(same) {
            return Ok(m);
        }
        let used: HashSet<&str> = self
            .modules
            .iter()
            .flat_map(|m| &m.items)
            .filter_map(|i| match i {
                Item::Part {
                    what: What::Module(name),
                    ..
                } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        let tops = self.modules.iter().filter(|m| !used.contains(&*m.name));
        match tops.collect::<Vec<_>>()[..] {
            [one] => Ok(one),
            [] => Err("every module is inside another one".into()),
            ref all => {
                let names: Vec<&str> = all.iter().map(|m| m.name.as_str()).collect();
                Err(format!(
                    "it could be any of these modules: {}. Give one of them the name of your cell",
                    names.join(", ")
                ))
            }
        }
    }

    /// Opens every module until only gates, transistors and unknown cells are
    /// left. `module` says which one to take. Without that, or if there is none
    /// of that name, it is the one that no other uses.
    pub fn flatten(&self, module: Option<&str>) -> Result<Flat, String> {
        let top = self.top(module)?;
        let mut b = Builder {
            source: self,
            group: vec![LOW, HIGH],
            names: vec!["1'b0".into(), "1'b1".into()],
            depth: vec![0; 2],
            supplies: [None, None],
            parts: Vec::new(),
            blocks: Vec::new(),
            opened: 0,
            notes: Vec::new(),
            known: HashMap::new(),
        };
        let names = b.bit_names(top);
        let mut given = Wires::new();
        let mut pins = Vec::new();
        for port in &top.ports {
            let wires = b.wires(&names[port.as_str()], "", 1)?;
            let direction = top.wires[port].direction.unwrap_or(Direction::Inout);
            let bits = names[port.as_str()].iter().zip(&wires);
            pins.extend(bits.map(|(n, w)| (n.clone(), *w, direction)));
            given.insert(port, wires);
        }
        b.open(top, "", given, 2)?;
        b.finish(top.name.clone(), pins)
    }
}

impl<'a> Builder<'a> {
    fn bit_names(&mut self, m: &'a Module) -> Rc<HashMap<&'a str, Vec<String>>> {
        let known = self.known.entry(&m.name);
        known.or_insert_with(|| Rc::new(bit_names(m))).clone()
    }

    fn wire(&mut self, name: String, depth: usize) -> usize {
        self.group.push(self.group.len());
        self.names.push(name);
        self.depth.push(depth);
        self.group.len() - 1
    }

    fn wires(
        &mut self,
        names: &[String],
        prefix: &str,
        depth: usize,
    ) -> Result<Vec<usize>, String> {
        if self.group.len() + names.len() > MOST_NETS {
            return Err(format!("there are more than {MOST_NETS} wires"));
        }
        let all = names.iter();
        Ok(all
            .map(|n| self.wire(format!("{prefix}{n}"), depth))
            .collect())
    }

    /// The first of all wires that are joined to this one.
    fn root(&mut self, mut i: usize) -> usize {
        while self.group[i] != i {
            self.group[i] = self.group[self.group[i]];
            i = self.group[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.group[a.max(b)] = a.min(b);
    }

    fn note(&mut self, line: usize, text: String) {
        let text = format!("Line {line}: {text}");
        // The same module can be opened many times.
        if self.notes.len() < 20 && !self.notes.contains(&text) {
            self.notes.push(text);
        }
    }

    fn part(&mut self, part: Part) -> Result<(), String> {
        self.parts.push(part);
        match self.parts.len() > MOST {
            true => Err(format!("there are more than {MOST} parts in it")),
            false => Ok(()),
        }
    }

    /// Adds what is in a module, whose pins are on the `given` wires.
    /// Remembers what has something to do with a program.
    fn block(&mut self, cell: &str, name: &str, pins: Vec<(String, usize)>) {
        let kind = CpuPartKind::of(cell, pins.iter().map(|p| p.0.as_str()));
        self.blocks.extend(kind.map(|kind| CpuPart {
            kind,
            name: name.to_owned(),
            pins,
        }));
    }

    fn open(
        &mut self,
        m: &'a Module,
        prefix: &str,
        given: Wires<'a>,
        depth: usize,
    ) -> Result<(), String> {
        self.opened += 1;
        if depth > DEEPEST {
            return Err(format!("{} is inside itself, or too deep", m.name));
        }
        if self.opened > MOST {
            return Err(format!("there are more than {MOST} modules in it"));
        }
        let names = self.bit_names(m);
        let mut wires = given;
        for name in &m.order {
            let bits = &names[name.as_str()];
            if let Some(level) = m.wires[name].supply {
                let supply = &mut self.supplies[usize::from(level)];
                supply.get_or_insert_with(|| name.clone());
                let level = if level { HIGH } else { LOW };
                match wires.get(name.as_str()).cloned() {
                    Some(all) => all.into_iter().for_each(|w| self.join(w, level)),
                    None => {
                        wires.insert(name, vec![level; bits.len()]);
                    }
                }
            } else if !wires.contains_key(name.as_str()) {
                let new = self.wires(bits, prefix, depth)?;
                wires.insert(name, new);
            }
        }
        for item in &m.items {
            match item {
                Item::Assign {
                    to,
                    from,
                    delay,
                    line,
                } => {
                    let mut scope = Scope {
                        b: self,
                        m,
                        wires: &mut wires,
                        prefix,
                        depth,
                        line: *line,
                    };
                    scope.assign(to, from, *delay)?;
                }
                Item::Part {
                    what,
                    name,
                    copies,
                    joins,
                    line,
                } => {
                    let mut scope = Scope {
                        b: self,
                        m,
                        wires: &mut wires,
                        prefix,
                        depth,
                        line: *line,
                    };
                    scope.parts(what, name, *copies, joins)?;
                }
            }
        }
        Ok(())
    }

    fn finish(
        mut self,
        name: String,
        pins: Vec<(String, usize, Direction)>,
    ) -> Result<Flat, String> {
        if self.root(HIGH) == self.root(LOW) {
            return Err("a wire that is always 1 is joined to one that is always 0".into());
        }
        let roots: Vec<usize> = (0..self.group.len()).map(|i| self.root(i)).collect();
        // The name from furthest out, or else the first one.
        let mut best: HashMap<usize, usize> = HashMap::new();
        for (i, root) in roots.iter().enumerate() {
            let now = best.entry(*root).or_insert(i);
            if self.depth[i] < self.depth[*now] {
                *now = i;
            }
        }
        for (level, supply) in [LOW, HIGH].into_iter().zip(self.supplies) {
            best.insert(level, level);
            if let Some(name) = supply {
                self.names[level] = name;
            }
        }
        let mut used = vec![false; roots.len()];
        for w in self.parts.iter().flat_map(|p| &p.joins) {
            used[roots[*w]] = true;
        }
        for (_, w) in self.blocks.iter().flat_map(|b| &b.pins) {
            used[roots[*w]] = true;
        }
        for (_, w, _) in &pins {
            used[roots[*w]] = true;
        }
        let mut place = vec![usize::MAX; roots.len()];
        let mut nets = Vec::new();
        for (i, _) in used.iter().enumerate().filter(|(_, used)| **used) {
            place[i] = nets.len();
            nets.push(std::mem::take(&mut self.names[best[&i]]));
        }
        let at = |w: usize| place[roots[w]];
        let level = |l: usize| Some(at(l)).filter(|p| *p != usize::MAX);
        let (low, high) = (level(LOW), level(HIGH));
        let pins = pins.into_iter().map(|(n, w, d)| (n, at(w), d)).collect();
        for p in &mut self.parts {
            p.joins.iter_mut().for_each(|w| *w = at(*w));
        }
        for (_, w) in self.blocks.iter_mut().flat_map(|b| &mut b.pins) {
            *w = at(*w);
        }
        Ok(Flat {
            name,
            nets,
            low,
            high,
            pins,
            parts: self.parts,
            blocks: self.blocks,
            notes: self.notes,
        })
    }
}

/// Where a line of a module is being read.
struct Scope<'s, 'a> {
    b: &'s mut Builder<'a>,
    m: &'a Module,
    wires: &'s mut Wires<'a>,
    prefix: &'s str,
    depth: usize,
    line: usize,
}

impl<'a> Scope<'_, 'a> {
    /// The wires with this name. One that isn't declared has a single bit.
    fn named(&mut self, name: &'a str) -> Result<Vec<usize>, String> {
        if let Some(w) = self.wires.get(name) {
            return Ok(w.clone());
        }
        if self.b.source.strict {
            return fail(self.line, format!("there is no wire called {name}"));
        }
        let wire = self.b.wire(format!("{}{name}", self.prefix), self.depth);
        self.wires.insert(name, vec![wire]);
        let text = format!("{name} wasn't declared, so it counts as a new wire. Is it a typo?");
        self.b.note(self.line, text);
        Ok(vec![wire])
    }

    /// Some of the wires with a name.
    fn some(&mut self, name: &'a str, wanted: Range) -> Result<Vec<usize>, String> {
        let all = self.named(name)?;
        let range = self.m.wires.get(name).and_then(|w| w.range);
        let Some(range) = range else {
            return fail(
                self.line,
                format!("{name} is a single wire, so it has no [ ]"),
            );
        };
        let place = |n: u32| {
            let ok = (range.0.min(range.1)..=range.0.max(range.1)).contains(&n);
            ok.then(|| n.abs_diff(range.1) as usize)
        };
        let (Some(from), Some(to)) = (place(wanted.0), place(wanted.1)) else {
            let (a, b) = range;
            return fail(self.line, format!("{name} only goes from {a} to {b}"));
        };
        if from < to {
            return fail(self.line, format!("{name} goes the other way round"));
        }
        Ok(all[to..=from].to_vec())
    }

    /// How many bits a value has by itself.
    fn width(&mut self, e: &'a Expr) -> Result<usize, String> {
        let out = match e {
            Expr::Name(n) => self.named(n)?.len(),
            Expr::Bits(_, r) => width(*r),
            Expr::Number(n) if n.sized => n.bits.len(),
            Expr::Number(n) => n.bits.len().max(32),
            Expr::Join(all) => {
                let mut sum = 0;
                for e in all {
                    sum += self.width(e)?;
                }
                sum
            }
            Expr::Repeat(n, e) => self.width(e)?.saturating_mul(*n),
            Expr::Each(_, all) => {
                let mut most = 1;
                for e in all {
                    most = most.max(self.width(e)?);
                }
                most
            }
            Expr::All(..) | Expr::Same(..) => 1,
            Expr::Choose(all) => self.width(&all[1])?.max(self.width(&all[2])?),
        };
        match out > WIDEST {
            true => fail(self.line, "that is too many wires side by side"),
            false => Ok(out),
        }
    }

    /// A gate, and the wire that it drives.
    fn gate(&mut self, gate: Gate, inputs: Vec<usize>, delay: Delay) -> Result<usize, String> {
        let number = self.b.parts.len();
        let name = format!("{}{}{number}", self.prefix, "gate");
        let out = self.b.wire(name.clone(), usize::MAX);
        let mut joins = vec![out];
        joins.extend(inputs);
        self.b.part(Part {
            name,
            line: self.line,
            kind: Kind::Gate(gate),
            joins,
            delay,
        })?;
        Ok(out)
    }

    /// The wires that carry a value, from the lowest bit up. If there are fewer
    /// than `least`, zeros are added in front.
    fn value(&mut self, e: &'a Expr, least: usize) -> Result<Vec<usize>, String> {
        let width = self.width(e)?.max(least);
        let mut out = match e {
            Expr::Name(n) => self.named(n)?,
            Expr::Bits(n, r) => self.some(n, *r)?,
            Expr::Number(n) => {
                let mut out = Vec::new();
                for bit in &n.bits {
                    out.push(match bit {
                        Some(true) => HIGH,
                        Some(false) => LOW,
                        // Nothing says what it is, so nothing drives it.
                        None => self.b.wire(format!("{}x", self.prefix), usize::MAX),
                    });
                }
                out
            }
            Expr::Join(all) => {
                let mut out = Vec::new();
                for e in all.iter().rev() {
                    out.extend(self.value(e, 0)?);
                }
                out
            }
            Expr::Repeat(n, e) => self.value(e, 0)?.repeat(*n),
            Expr::Each(gate, all) => {
                let mut parts = Vec::new();
                for e in all {
                    parts.push(self.value(e, width)?);
                }
                let mut out = Vec::new();
                for i in 0..width {
                    let inputs = parts.iter().map(|p| p[i]).collect();
                    out.push(self.gate(*gate, inputs, None)?);
                }
                out
            }
            Expr::All(gate, e) => {
                let inputs = self.value(e, 0)?;
                vec![match (&inputs[..], gate) {
                    // Nothing to put together.
                    ([one], Gate::And | Gate::Or | Gate::Xor) => *one,
                    ([one], Gate::Nand | Gate::Nor | Gate::Xnor) => {
                        self.gate(Gate::Not, vec![*one], None)?
                    }
                    _ => self.gate(*gate, inputs, None)?,
                }]
            }
            Expr::Same(same, both) => {
                let width = self.width(&both[0])?.max(self.width(&both[1])?);
                let (a, b) = (self.value(&both[0], width)?, self.value(&both[1], width)?);
                let mut differ = Vec::new();
                for (a, b) in a.into_iter().zip(b) {
                    differ.push(self.gate(Gate::Xor, vec![a, b], None)?);
                }
                let gate = if *same { Gate::Nor } else { Gate::Or };
                vec![self.gate(gate, differ, None)?]
            }
            Expr::Choose(all) => {
                let which = self.value(&all[0], 0)?;
                let which = match which[..] {
                    [one] => one,
                    _ => self.gate(Gate::Or, which, None)?,
                };
                let (yes, no) = (self.value(&all[1], width)?, self.value(&all[2], width)?);
                let mut out = Vec::new();
                for (yes, no) in yes.into_iter().zip(no) {
                    out.push(self.gate(Gate::Mux, vec![which, yes, no], None)?);
                }
                out
            }
        };
        out.resize(width.max(out.len()), LOW);
        Ok(out)
    }

    fn assign(&mut self, to: &'a Expr, from: &'a Expr, delay: Delay) -> Result<(), String> {
        let mut plain = vec![to];
        while let Some(e) = plain.pop() {
            match e {
                Expr::Name(_) | Expr::Bits(..) => {}
                Expr::Join(all) => plain.extend(all),
                _ => return fail(self.line, "only wires can be on the left of the ="),
            }
        }
        let to = self.value(to, 0)?;
        let mut value = self.value(from, to.len())?;
        let own = self.width(from)?;
        if own != to.len() && !matches!(from, Expr::Number(n) if !n.sized) {
            let text = format!("{own} bits are assigned to {} wires", to.len());
            self.b.note(self.line, text);
        }
        value.truncate(to.len());
        for (to, from) in to.into_iter().zip(value) {
            let from = match delay {
                None => from,
                Some(_) => self.gate(Gate::Assign, vec![from], delay)?,
            };
            self.b.join(to, from);
        }
        Ok(())
    }

    /// The wires on a pin of `copies` parts: some for each, or the same for all.
    fn shared(
        &mut self,
        e: &'a Expr,
        each: usize,
        copies: usize,
        pin: &str,
    ) -> Result<Vec<Vec<usize>>, String> {
        let mut all = self.value(e, 0)?;
        if matches!(e, Expr::Number(n) if !n.sized) {
            all.resize(each, LOW);
        }
        if all.len() == each {
            return Ok(vec![all; copies]);
        }
        if all.len() == each * copies {
            return Ok(all.chunks(each).map(<[usize]>::to_vec).collect());
        }
        let wires = |n: usize| match n {
            1 => "1 wire".to_owned(),
            n => format!("{n} wires"),
        };
        let mut needs = wires(each);
        if copies > 1 {
            needs = format!("{needs}, or {} for all copies", each * copies);
        }
        fail(
            self.line,
            format!("{pin} takes {needs}, but {} are there", wires(all.len())),
        )
    }

    fn parts(
        &mut self,
        what: &'a What,
        name: &str,
        copies: Option<Range>,
        joins: &'a Joins,
    ) -> Result<(), String> {
        // The last one takes the lowest bits.
        let titles: Vec<String> = match copies {
            None if name.is_empty() => vec![format!("{}part{}", self.prefix, self.b.parts.len())],
            None => vec![format!("{}{name}", self.prefix)],
            Some(range) => numbers(range)
                .map(|i| format!("{}{name}[{i}]", self.prefix))
                .collect(),
        };
        match what {
            What::Module(module) => match self.b.source.find(module) {
                Some(m) => self.modules(m, &titles, joins),
                None => self.cells(module, titles, joins),
            },
            What::Gate(..) | What::Switch(..) => self.simple(what, titles, joins),
        }
    }

    /// Gates and transistors, whose pins have an order and no names.
    fn simple(
        &mut self,
        what: &'a What,
        titles: Vec<String>,
        joins: &'a Joins,
    ) -> Result<(), String> {
        let title = match what {
            What::Gate(g, _) => g.name(),
            _ => "a transistor",
        };
        let Joins::Order(joins) = joins else {
            return fail(self.line, format!("the pins of {title} have no names"));
        };
        let enough = match what {
            What::Gate(Gate::Not | Gate::Buf, _) => joins.len() >= 2,
            What::Gate(Gate::Bufif0 | Gate::Bufif1 | Gate::Notif0 | Gate::Notif1, _)
            | What::Switch(..) => joins.len() == 3,
            _ => joins.len() >= 2,
        };
        if !enough {
            let text = format!("{title} can't have {} pins", joins.len());
            return fail(self.line, text);
        }
        let mut pins = Vec::new();
        for (i, e) in joins.iter().enumerate() {
            let pin = format!("pin {} of {title}", i + 1);
            let Some(e) = e else {
                return fail(self.line, format!("nothing is on {pin}"));
            };
            pins.push(self.shared(e, 1, titles.len(), &pin)?);
        }
        for (copy, name) in titles.into_iter().enumerate() {
            let joins: Vec<usize> = pins.iter().map(|p| p[copy][0]).collect();
            let part = |kind, joins, delay| Part {
                name: name.clone(),
                line: self.line,
                kind,
                joins,
                delay,
            };
            match what {
                What::Switch(channel, about, delay) => {
                    let kind = Kind::Switch {
                        channel: *channel,
                        about: about.clone(),
                    };
                    self.b.part(part(kind, joins, *delay))?;
                }
                // The last one is the input, and all others are outputs.
                What::Gate(g @ (Gate::Not | Gate::Buf), delay) => {
                    let (input, outputs) = joins.split_last().unwrap_or((&LOW, &[]));
                    for out in outputs {
                        let joins = vec![*out, *input];
                        self.b.part(part(Kind::Gate(*g), joins, *delay))?;
                    }
                }
                What::Gate(g, delay) => self.b.part(part(Kind::Gate(*g), joins, *delay))?,
                What::Module(_) => {}
            }
        }
        Ok(())
    }

    fn modules(
        &mut self,
        m: &'a Module,
        titles: &[String],
        joins: &'a Joins,
    ) -> Result<(), String> {
        let title = &m.name;
        let mut on: HashMap<&'a str, &'a Expr> = HashMap::new();
        match joins {
            Joins::Named(all) => {
                for (pin, e) in all {
                    if !m.ports.contains(pin) {
                        return fail(self.line, format!("{title} has no pin {pin}"));
                    }
                    on.extend(e.as_ref().map(|e| (pin.as_str(), e)));
                }
            }
            Joins::Order(all) => {
                if all.len() > m.ports.len() {
                    let (n, most) = (all.len(), m.ports.len());
                    let text = format!("{title} has {most} pins, but {n} are there");
                    return fail(self.line, text);
                }
                let all = m.ports.iter().zip(all);
                on.extend(all.filter_map(|(p, e)| Some((p.as_str(), e.as_ref()?))));
            }
        }
        let names = self.b.bit_names(m);
        let mut given: Vec<Wires<'a>> = vec![Wires::new(); titles.len()];
        for port in &m.ports {
            let Some(e) = on.get(port.as_str()) else {
                if m.wires[port].direction == Some(Direction::Input) {
                    let text = format!("nothing is on input {port} of {title}");
                    self.b.note(self.line, text);
                }
                continue;
            };
            let each = names[port.as_str()].len();
            let pin = format!("{port} of {title}");
            let wires = self.shared(e, each, titles.len(), &pin)?;
            for (given, wires) in given.iter_mut().zip(wires) {
                given.insert(port, wires);
            }
        }
        for (name, given) in titles.iter().zip(given) {
            let on = given.iter().flat_map(|(port, wires)| {
                let bits = names[port].iter().cloned();
                bits.zip(wires.iter().copied())
            });
            self.b.block(title, name, on.collect());
            self.b.open(m, &format!("{name}."), given, self.depth + 1)?;
        }
        Ok(())
    }

    /// Cells that aren't in the file.
    fn cells(&mut self, cell: &str, titles: Vec<String>, joins: &'a Joins) -> Result<(), String> {
        let Joins::Named(all) = joins else {
            return fail(
                self.line,
                format!(
                    "{cell} isn't in the file, so its pins need their names, as in .A(x). Or is \
                     it a typo?"
                ),
            );
        };
        let copies = titles.len();
        let mut pins = Vec::new();
        let mut on = vec![Vec::new(); copies];
        for (pin, e) in all {
            let Some(e) = e else { continue };
            // How wide the pin is, only its cell knows.
            let count = self.width(e)?;
            let each = match count.is_multiple_of(copies) {
                true => count / copies,
                false => count,
            };
            let wires = self.shared(e, each, copies, &format!("{pin} of {cell}"))?;
            match each {
                1 => pins.push(pin.clone()),
                _ => pins.extend((0..each).map(|i| format!("{pin}{i}"))),
            }
            for (on, wires) in on.iter_mut().zip(wires) {
                on.extend(wires);
            }
        }
        for (name, joins) in titles.into_iter().zip(on) {
            let on = pins.iter().cloned().zip(joins.iter().copied());
            self.b.block(cell, &name, on.collect());
            let kind = Kind::Cell {
                name: cell.to_owned(),
                pins: pins.clone(),
            };
            self.b.part(Part {
                name,
                line: self.line,
                kind,
                joins,
                delay: None,
            })?;
        }
        Ok(())
    }
}
