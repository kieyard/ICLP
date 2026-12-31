// SPDX-License-Identifier: GPL-2.0-or-later
//! Turns a truth table into gates.

use crate::circuit::{netlist, symbol_of};
use crate::page::Page;
use iclp_db::{
    CellId, Document, EditError, Library, Schematic, SchematicPart, Symbol, is_wire_name, wire_key,
    wire_names,
};
use iclp_extract::Known;
use iclp_geom::{Orientation, Point, Transform};
use iclp_tech::{Channel, Technology};
use std::collections::{BTreeMap, BTreeSet};

/// The most inputs that a table can have.
pub const MOST_INPUTS: usize = 12;
/// The most outputs that a table can have.
pub const MOST_OUTPUTS: usize = 32;

/// One line of a [`Table`]. In both lists, `None` means that it doesn't matter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableRow {
    /// What it is about, or empty.
    pub name: String,
    /// The level of each input.
    pub inputs: Vec<Option<bool>>,
    /// What each output should be then.
    pub outputs: Vec<Option<bool>>,
}

/// What a circuit without a memory should do.
///
/// As text, it looks like this. The names of the rows can be left out, and `-`
/// means that it doesn't matter.
///
/// ```text
/// I6 I5 I4 | WE LOAD
/// lw: 000 | 11
/// add: 01- | 10
/// others: 0
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Table {
    /// The names of the inputs.
    pub inputs: Vec<String>,
    /// The names of the outputs.
    pub outputs: Vec<String>,
    /// The rows.
    pub rows: Vec<TableRow>,
    /// What every output is for the inputs that aren't in any row.
    pub others: Option<bool>,
}

fn level(c: char) -> Option<Option<bool>> {
    match c {
        '0' => Some(Some(false)),
        '1' => Some(Some(true)),
        '-' => Some(None),
        _ => None,
    }
}

fn levels(text: &str) -> Result<Vec<Option<bool>>, String> {
    let all = text.chars().filter(|c| !c.is_whitespace());
    all.map(|c| level(c).ok_or_else(|| format!("{c:?} should be 0, 1 or -")))
        .collect()
}

/// How a level is written: 0, 1, or - if it doesn't matter.
pub fn level_text(level: Option<bool>) -> &'static str {
    match level {
        Some(true) => "1",
        Some(false) => "0",
        None => "-",
    }
}

impl std::fmt::Display for Table {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "{} | {}", self.inputs.join(" "), self.outputs.join(" "))?;
        for r in &self.rows {
            if !r.name.is_empty() {
                write!(f, "{}: ", r.name)?;
            }
            let text = |l: &[Option<bool>]| l.iter().map(|l| level_text(*l)).collect::<String>();
            writeln!(f, "{} | {}", text(&r.inputs), text(&r.outputs))?;
        }
        writeln!(f, "others: {}", level_text(self.others))
    }
}

impl Table {
    /// Reads a table that is written as text.
    pub fn parse(text: &str) -> Result<Table, String> {
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        let names = |s: &str| s.split_whitespace().map(str::to_owned).collect();
        let first = lines.next().unwrap_or("");
        let (inputs, outputs) = first
            .split_once('|')
            .ok_or("the first line should have the inputs, then | and the outputs")?;
        let mut out = Table {
            inputs: names(inputs),
            outputs: names(outputs),
            ..Table::default()
        };
        for line in lines {
            let (name, rest) = line.rsplit_once(':').unwrap_or(("", line));
            let (name, rest) = (name.trim(), rest.trim());
            let bad = |e: String| format!("in {line:?}, {e}");
            let Some((inputs, outputs)) = rest.split_once('|') else {
                match (name, levels(rest).map_err(bad)?.as_slice()) {
                    ("others", [one]) => out.others = *one,
                    _ => return Err(bad("there is no |".into())),
                }
                continue;
            };
            let row = TableRow {
                name: name.to_owned(),
                inputs: levels(inputs).map_err(bad)?,
                outputs: levels(outputs).map_err(bad)?,
            };
            if [row.inputs.len(), row.outputs.len()] != [out.inputs.len(), out.outputs.len()] {
                return Err(bad("there should be one level for each name".into()));
            }
            out.rows.push(row);
        }
        Ok(out)
    }

    /// What an output should be for these inputs. The first input is the highest
    /// bit of `inputs`.
    pub fn wanted(&self, output: usize, inputs: usize) -> Option<bool> {
        let rows = self.rows.iter().filter(|r| self.covers(r, inputs));
        let mut found = false;
        for r in rows {
            found = true;
            if let Some(level) = r.outputs[output] {
                return Some(level);
            }
        }
        if found { None } else { self.others }
    }

    fn covers(&self, row: &TableRow, inputs: usize) -> bool {
        let last = self.inputs.len() - 1;
        let mut each = row.inputs.iter().enumerate();
        each.all(|(i, l)| l.is_none_or(|l| (inputs >> (last - i) & 1 == 1) == l))
    }

    fn row_name(&self, i: usize) -> String {
        match self.rows[i].name.as_str() {
            "" => format!("row {}", i + 1),
            name => name.to_owned(),
        }
    }

    /// What is wrong with it, if anything is.
    pub fn problem(&self) -> Option<String> {
        if self.inputs.is_empty() || self.outputs.is_empty() {
            return Some("A table needs at least one input and one output.".into());
        }
        if self.inputs.len() > MOST_INPUTS || self.outputs.len() > MOST_OUTPUTS {
            return Some(format!(
                "A table can have up to {MOST_INPUTS} inputs and {MOST_OUTPUTS} outputs."
            ));
        }
        let mut seen = BTreeSet::new();
        for name in self.inputs.iter().chain(&self.outputs) {
            if !is_wire_name(name) || wire_names(name).len() != 1 {
                return Some(format!("{name:?} can't be the name of a wire."));
            }
            if ["VDD", "GND"].contains(&name.to_ascii_uppercase().as_str()) {
                return Some(format!("{name} is a supply, so it can't be in the table."));
            }
            if !seen.insert(wire_key(name)) {
                return Some(format!("There are two wires called {name}."));
            }
        }
        // Rows can share inputs, as long as they agree about them.
        for (j, b) in self.rows.iter().enumerate() {
            for (i, a) in self.rows[..j].iter().enumerate() {
                let differ = |a: &[Option<bool>], b: &[Option<bool>]| {
                    let mut both = a.iter().zip(b);
                    both.position(|(a, b)| matches!((a, b), (Some(a), Some(b)) if a != b))
                };
                if differ(&a.inputs, &b.inputs).is_some() {
                    continue;
                }
                if let Some(o) = differ(&a.outputs, &b.outputs) {
                    return Some(format!(
                        "{} and {} can have the same inputs, but they don't agree about {}.",
                        self.row_name(i),
                        self.row_name(j),
                        self.outputs[o]
                    ));
                }
            }
        }
        None
    }
}

/// A gate of a [`Logic`]. Its inputs are places in the list of signals: first the
/// inputs of the table, and then every gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// 1 if the signal is 0.
    Not(usize),
    /// 1 if both are 1.
    And(usize, usize),
    /// 1 if one of them is 1.
    Or(usize, usize),
}

/// Gates that do what a table says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logic {
    /// The names of the inputs.
    pub inputs: Vec<String>,
    /// The names of the outputs, each with the gate that makes it.
    pub outputs: Vec<(String, usize)>,
    /// The gates. Each uses only signals that come before it.
    pub gates: Vec<Gate>,
}

/// A cube is a set of inputs, some of which don't matter: a number in base 3,
/// with 2 for those.
struct Cubes {
    inputs: usize,
    /// 3 to the power of each input's place.
    weight: Vec<usize>,
}

impl Cubes {
    fn new(inputs: usize) -> Cubes {
        let weight = (0..inputs).map(|i| 3_usize.pow((inputs - 1 - i) as u32));
        Cubes {
            inputs,
            weight: weight.collect(),
        }
    }

    fn digit(&self, cube: usize, i: usize) -> usize {
        cube / self.weight[i] % 3
    }

    /// The combinations of the inputs that are in it.
    fn members(&self, cube: usize) -> Vec<usize> {
        let mut out = vec![0];
        for i in 0..self.inputs {
            let bits: &[usize] = match self.digit(cube, i) {
                0 => &[0],
                1 => &[1],
                _ => &[0, 1],
            };
            let longer = out
                .iter()
                .flat_map(|m| bits.iter().map(move |b| m << 1 | b));
            out = longer.collect();
        }
        out
    }

    /// The fewest cubes, and then the largest ones, that have every combination that
    /// has to be 1 and none that has to be 0. Usually, as finding the very best ones
    /// can take forever.
    fn cover(&self, wanted: &[Option<bool>]) -> Vec<usize> {
        let count = 3_usize.pow(self.inputs as u32);
        // For every cube, whether it can be used, and whether it is any use.
        let mut may = vec![false; count];
        let mut useful = vec![false; count];
        for cube in 0..count {
            let free = (0..self.inputs).find(|i| self.digit(cube, *i) == 2);
            (may[cube], useful[cube]) = match free {
                Some(i) => {
                    // Both halves come before it.
                    let halves = [cube - 2 * self.weight[i], cube - self.weight[i]];
                    (
                        halves.iter().all(|h| may[*h]),
                        halves.iter().any(|h| useful[*h]),
                    )
                }
                None => {
                    let member = self.members(cube)[0];
                    (wanted[member] != Some(false), wanted[member] == Some(true))
                }
            };
        }
        let largest = |cube: &usize| {
            (0..self.inputs).all(|i| {
                let digit = self.digit(*cube, i);
                digit == 2 || !may[cube + (2 - digit) * self.weight[i]]
            })
        };
        let good = (0..count).filter(|c| may[*c] && useful[*c]).filter(largest);
        let mut good: Vec<(usize, Vec<usize>)> = good
            .map(|c| {
                let mut m = self.members(c);
                m.retain(|m| wanted[*m] == Some(true));
                (c, m)
            })
            .collect();
        let size = |c: usize| (0..self.inputs).filter(|i| self.digit(c, *i) != 2).count();
        let mut left: BTreeSet<usize> = (0..wanted.len())
            .filter(|m| wanted[*m] == Some(true))
            .collect();
        let mut out = Vec::new();
        // Those that are the only way come first.
        let mut ways: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, (_, members)) in good.iter().enumerate() {
            for m in members {
                ways.entry(*m).or_default().push(i);
            }
        }
        let only: BTreeSet<usize> = ways
            .values()
            .filter(|w| w.len() == 1)
            .map(|w| w[0])
            .collect();
        for i in only {
            out.push(good[i].0);
            good[i].1.iter().for_each(|m| {
                left.remove(m);
            });
        }
        while !left.is_empty() {
            good.iter_mut()
                .for_each(|g| g.1.retain(|m| left.contains(m)));
            let best = good
                .iter()
                .max_by_key(|(c, m)| (m.len(), std::cmp::Reverse(size(*c)), std::cmp::Reverse(*c)));
            let (cube, members) = best.expect("every combination is in a cube");
            out.push(*cube);
            members.iter().for_each(|m| {
                left.remove(m);
            });
        }
        out
    }
}

/// Builds gates, and uses each one again where it can.
struct Builder {
    inputs: usize,
    gates: Vec<Gate>,
}

impl Builder {
    fn gate(&mut self, g: Gate) -> usize {
        let at = self.gates.iter().position(|o| *o == g);
        self.inputs
            + at.unwrap_or_else(|| {
                self.gates.push(g);
                self.gates.len() - 1
            })
    }

    /// Joins each list of signals into one, with gates of two inputs. Pairs that are
    /// in several lists are only joined once.
    fn join(&mut self, lists: &mut [BTreeSet<usize>], gate: fn(usize, usize) -> Gate) {
        loop {
            let mut pairs: BTreeMap<(usize, usize), usize> = BTreeMap::new();
            for list in &*lists {
                for a in list {
                    for b in list.range(a + 1..) {
                        *pairs.entry((*a, *b)).or_default() += 1;
                    }
                }
            }
            // The pair that is used most, and of those the one whose signals are
            // ready first, so that no path gets long.
            let best = pairs.into_iter().max_by_key(|((a, b), n)| {
                let late = self.depth(*a).max(self.depth(*b));
                (*n, std::cmp::Reverse((late, *a, *b)))
            });
            let Some(((a, b), _)) = best else { return };
            let joined = self.gate(gate(a, b));
            for list in &mut *lists {
                if list.contains(&a) && list.contains(&b) {
                    list.remove(&a);
                    list.remove(&b);
                    list.insert(joined);
                }
            }
        }
    }

    /// How many gates there are on the longest way to a signal.
    fn depth(&self, signal: usize) -> usize {
        let Some(i) = signal.checked_sub(self.inputs) else {
            return 0;
        };
        1 + match self.gates[i] {
            Gate::Not(a) => self.depth(a),
            Gate::And(a, b) | Gate::Or(a, b) => self.depth(a).max(self.depth(b)),
        }
    }
}

impl Logic {
    /// Finds gates for a table.
    pub fn new(table: &Table) -> Result<Logic, String> {
        if let Some(problem) = table.problem() {
            return Err(problem);
        }
        let n = table.inputs.len();
        let cubes = Cubes::new(n);
        let mut b = Builder {
            inputs: n,
            gates: Vec::new(),
        };
        // Which cubes each output needs. The same one can be in several.
        let mut products: Vec<usize> = Vec::new();
        let mut sums: Vec<BTreeSet<usize>> = Vec::new();
        for o in 0..table.outputs.len() {
            let wanted: Vec<Option<bool>> = (0..1 << n).map(|m| table.wanted(o, m)).collect();
            let mut sum = BTreeSet::new();
            for cube in cubes.cover(&wanted) {
                let at = products.iter().position(|p| *p == cube);
                sum.insert(at.unwrap_or_else(|| {
                    products.push(cube);
                    products.len() - 1
                }));
            }
            sums.push(sum);
        }
        let mut lists: Vec<BTreeSet<usize>> = Vec::new();
        for cube in &products {
            let mut list = BTreeSet::new();
            for i in 0..n {
                match cubes.digit(*cube, i) {
                    0 => list.insert(b.gate(Gate::Not(i))),
                    1 => list.insert(i),
                    _ => false,
                };
            }
            lists.push(list);
        }
        b.join(&mut lists, Gate::And);
        // A product of nothing at all is always 1.
        let always = lists.iter().map(BTreeSet::is_empty).collect::<Vec<_>>();
        let is_one: Vec<bool> = sums.iter().map(|s| s.iter().any(|p| always[*p])).collect();
        let signal = |p: &usize| lists[*p].first().copied();
        let mut sums: Vec<BTreeSet<usize>> = sums
            .iter()
            .map(|s| s.iter().filter_map(signal).collect())
            .collect();
        for (sum, one) in sums.iter_mut().zip(&is_one) {
            if *one {
                sum.clear();
            }
        }
        b.join(&mut sums, Gate::Or);
        let mut outputs: Vec<(String, usize)> = Vec::new();
        for ((name, sum), one) in table.outputs.iter().zip(&sums).zip(&is_one) {
            let made = match sum.first() {
                // An output needs a gate of its own.
                Some(s) if *s < n || outputs.iter().any(|o| o.1 == *s) => {
                    b.gates.push(Gate::Or(*s, *s));
                    n + b.gates.len() - 1
                }
                Some(s) => *s,
                // Always the same: an input or its opposite is 1, but never both.
                None => {
                    let not = b.gate(Gate::Not(0));
                    b.gates.push(match one {
                        true => Gate::Or(0, not),
                        false => Gate::And(0, not),
                    });
                    n + b.gates.len() - 1
                }
            };
            outputs.push((name.clone(), made));
        }
        Ok(Logic {
            inputs: table.inputs.clone(),
            outputs,
            gates: b.gates,
        })
    }

    /// How many gates there are of each kind: inverters, ANDs and ORs.
    pub fn count(&self) -> [usize; 3] {
        let of = |f: fn(&Gate) -> bool| self.gates.iter().filter(|g| f(g)).count();
        [
            of(|g| matches!(g, Gate::Not(_))),
            of(|g| matches!(g, Gate::And(..))),
            of(|g| matches!(g, Gate::Or(..))),
        ]
    }

    /// The outputs for these inputs, of which the first is the highest bit.
    pub fn outputs(&self, inputs: usize) -> Vec<bool> {
        let n = self.inputs.len();
        let mut all: Vec<bool> = (0..n).map(|i| inputs >> (n - 1 - i) & 1 == 1).collect();
        for g in &self.gates {
            all.push(match *g {
                Gate::Not(a) => !all[a],
                Gate::And(a, b) => all[a] && all[b],
                Gate::Or(a, b) => all[a] || all[b],
            });
        }
        self.outputs.iter().map(|o| all[o.1]).collect()
    }

    /// The names of all signals.
    fn names(&self) -> Vec<String> {
        let mut out = self.inputs.clone();
        let mut used: BTreeSet<String> = out.iter().map(|n| wire_key(n)).collect();
        used.extend(self.outputs.iter().map(|o| wire_key(&o.0)));
        let mut number = 0;
        for (i, g) in self.gates.iter().enumerate() {
            let signal = self.inputs.len() + i;
            if let Some(o) = self.outputs.iter().find(|o| o.1 == signal) {
                out.push(o.0.clone());
                continue;
            }
            let mut name = match g {
                Gate::Not(a) if *a < self.inputs.len() => format!("{}_N", self.inputs[*a]),
                _ => String::new(),
            };
            while name.is_empty() || !used.insert(wire_key(&name)) {
                number += 1;
                name = format!("W{number}");
            }
            out.push(name);
        }
        out
    }

    /// Draws the gates. `cells` are an inverter, an AND and an OR of the design, as
    /// [`simple_gates`] finds them.
    pub fn draw(
        &self,
        lib: &Library,
        cells: [CellId; 3],
        tech: &Technology,
    ) -> Result<Schematic, String> {
        let names = self.names();
        let mut symbols = Vec::new();
        for (cell, count) in cells.into_iter().zip(self.count()) {
            // A cell that isn't needed can be anything.
            let needed = count > 0;
            symbols.push(needed.then(|| symbol_of(lib, cell, tech)).transpose()?);
        }
        let n = self.inputs.len();
        let mut depth = vec![0; n];
        for g in &self.gates {
            depth.push(match *g {
                Gate::Not(a) => depth[a] + 1,
                Gate::And(a, b) | Gate::Or(a, b) => depth[a].max(depth[b]) + 1,
            });
        }
        let mut page = Page::new(0);
        for (i, name) in self.inputs.iter().enumerate() {
            page.put(Symbol::Pin(name.clone()), Point::new(0, -3 * i as i64));
        }
        page.skip(6);
        for column in 1..=depth.iter().copied().max().unwrap_or(0) {
            let all = self.gates.iter().enumerate();
            let here = all.filter(|(i, _)| depth[n + i] == column).map(|(i, g)| {
                let (symbol, ins) = match *g {
                    Gate::Not(a) => (&symbols[0], vec![a]),
                    Gate::And(a, b) => (&symbols[1], vec![a, b]),
                    Gate::Or(a, b) => (&symbols[2], vec![a, b]),
                };
                let wires = ins.into_iter().chain([n + i]).map(|s| names[s].clone());
                Some((symbol.clone()?, wires.collect()))
            });
            page.add_columns(here.flatten().collect(), 12);
        }
        let x = page.skip(8);
        let mut out = page.finish();
        for (i, (name, _)) in self.outputs.iter().enumerate() {
            out.parts.push(SchematicPart {
                symbol: Symbol::Pin(name.clone()),
                place: Transform::new(Orientation::MY, Point::new(x, -3 * i as i64)),
            });
        }
        Ok(out)
    }
}

/// The gates that a [`Logic`] is drawn with: their names, and the names of the
/// ready-made circuits that they have to be the same as.
const SIMPLE: [(&str, &str); 3] = [("inv", "inverter"), ("and2", "and2"), ("or2", "or2")];

/// An inverter, an AND and an OR among the cells of a design, whatever they are
/// called. Their pins have to be A, B and Y.
pub fn simple_gates(lib: &Library, tech: &Technology) -> [Option<CellId>; 3] {
    SIMPLE.map(|(_, circuit)| {
        let want = Known::find(circuit)?.netlist(tech).ok()?;
        let mut cells = lib.cells();
        let found = cells.find(|(id, c)| {
            // Large ones don't have to be looked at.
            let small = c
                .schematic()
                .map_or(c.instances().count() + c.shape_count(), |s| s.parts.len());
            (1..=200).contains(&small)
                && netlist(lib, *id, tech)
                    .is_ok_and(|n| n.parts.len() == want.parts.len() && n.is_same(&want, tech))
        });
        found.map(|(id, _)| id)
    })
}

/// A design with an inverter, an AND and an OR in it, as schematics, for one that
/// has none. `like` is the design that they are for.
pub fn gate_cells(like: &Library, tech: &Technology) -> Result<(Library, [CellId; 3]), EditError> {
    let lib = Library::new("gates", like.dbu_per_micron()).with_technology(&tech.name);
    let mut doc = Document::new(lib);
    // The same kinds as in the ready-made circuit.
    let want = Known::find("inverter").and_then(|k| k.netlist(tech).ok());
    let parts = want.map(|n| n.parts).unwrap_or_default();
    let device = |channel| {
        let mut all = parts.iter().map(|p| p.device);
        let found = all.find(|d| tech.devices[*d].channel == channel);
        found.unwrap_or(0)
    };
    let kinds = [device(Channel::N), device(Channel::P)];
    let mut make = |name: &str, pins: &[&str], parts: &[(usize, [&str; 3])]| {
        let mut page = Page::new(60);
        for (i, pin) in pins.iter().enumerate() {
            page.put(Symbol::Pin((*pin).to_owned()), Point::new(8 * i as i64, 6));
        }
        for (kind, wires) in parts {
            let device = &tech.devices[kinds[*kind]].name;
            let (w, l) = iclp_gen::smallest(tech, device).unwrap_or((1000, 1000));
            let symbol = Symbol::Transistor {
                device: device.clone(),
                width: 2 * w,
                length: l,
            };
            page.add(symbol, &wires.map(str::to_owned));
        }
        let mut edit = doc.edit("Gates");
        let cell = edit.create_cell(name)?;
        edit.set_schematic(cell, Some(page.finish()))?;
        edit.commit();
        Ok(cell)
    };
    let not = |a, y| [(0, [a, y, "GND"]), (1, [a, "VDD", y])];
    let one = make(SIMPLE[0].0, &["A", "Y"], &not("A", "Y"))?;
    let nand = [
        (0, ["A", "N", "M"]),
        (0, ["B", "M", "GND"]),
        (1, ["A", "VDD", "N"]),
        (1, ["B", "VDD", "N"]),
    ];
    let nor = [
        (0, ["A", "N", "GND"]),
        (0, ["B", "N", "GND"]),
        (1, ["A", "VDD", "M"]),
        (1, ["B", "M", "N"]),
    ];
    let pins = ["A", "B", "Y"];
    let and = make(SIMPLE[1].0, &pins, &[&nand[..], &not("N", "Y")].concat())?;
    let or = make(SIMPLE[2].0, &pins, &[&nor[..], &not("N", "Y")].concat())?;
    Ok((doc.into_library(), [one, and, or]))
}
