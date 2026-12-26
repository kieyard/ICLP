// SPDX-License-Identifier: GPL-2.0-or-later
use crate::circuit::is_supply;
use crate::symbol::pins;
use iclp_db::{Schematic, SchematicPart, Symbol, short_name, wire_key, wire_names};
use iclp_geom::Point;
use iclp_tech::Technology;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A wire with everything joined to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Net {
    /// What it is called. A wire that nobody named gets a number, as in `n1`.
    pub name: String,
    /// Whether it can be connected from outside the cell.
    pub pin: bool,
}

/// Something about the drawing that is probably a mistake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// What it is, in a sentence.
    pub text: String,
    /// Where it is: at least one place.
    pub at: Vec<Point>,
}

/// What is joined to what in a schematic.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wiring {
    /// The wires.
    pub nets: Vec<Net>,
    /// The nets at each pin of each part, in the order of [`pins`]. A line
    /// can stand for several wires, and then the lowest bit is first.
    pub parts: Vec<Vec<Vec<usize>>>,
    /// The nets of each piece of wire.
    pub wires: Vec<Vec<usize>>,
    /// Which pieces of wire hang together: they have the same number.
    pub runs: Vec<usize>,
    /// Points where wires that go on are joined, which get a dot.
    pub dots: Vec<Point>,
    /// What each transistor and cell is called, as in `M1` and `X1`. Empty for
    /// other parts.
    pub names: Vec<String>,
    /// What is probably a mistake.
    pub problems: Vec<Problem>,
}

/// Things that are joined, each pointing to another one until the last.
struct Groups(Vec<usize>);

impl Groups {
    fn add(&mut self) -> usize {
        self.0.push(self.0.len());
        self.0.len() - 1
    }

    fn of(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// Supplies are named before pins, and pins before other wires.
fn rank(s: &Symbol) -> usize {
    match s {
        Symbol::Supply(_) => 0,
        Symbol::Pin(_) => 1,
        _ => 2,
    }
}

/// The names that a part gives to the wires it is on, from the lowest bit.
fn bits(s: &Symbol) -> Vec<String> {
    let mut names = s.name().map(wire_names).unwrap_or_default();
    names.reverse();
    names
}

/// How many wires each pin of a part takes for itself, and how many of these
/// parts there are.
fn takes(s: &Symbol) -> (Vec<usize>, usize) {
    match s {
        Symbol::Transistor { .. } => (vec![1; 3], 1),
        Symbol::Cell {
            left,
            right,
            copies,
            ..
        } => {
            let pins = left.iter().chain(right);
            let each = pins.map(|p| wire_names(p).len());
            (each.collect(), *copies as usize)
        }
        _ => (Vec::new(), 1),
    }
}

/// The wires that one of `copies` cells takes at a pin with `each` wires: some
/// of its own, or the same as all of them. `None` if the wires don't go round.
pub(crate) fn share(wires: &[usize], each: usize, copies: usize, copy: usize) -> Option<&[usize]> {
    if wires.len() == each * copies {
        wires.get(copy * each..(copy + 1) * each)
    } else {
        (wires.len() == each).then_some(wires)
    }
}

/// How many wires every run of lines stands for: what its name says, or else as
/// many as suit all pins on it.
fn widths(s: &Schematic, runs: &[Vec<usize>], named: &[Vec<String>]) -> HashMap<usize, usize> {
    let mut out: HashMap<usize, usize> = HashMap::new();
    let mut named: Vec<(&Symbol, usize, usize)> = s
        .parts
        .iter()
        .zip(runs)
        .zip(named)
        .filter(|(_, names)| !names.is_empty())
        .map(|((p, run), names)| (&p.symbol, run[0], names.len()))
        .collect();
    named.sort_by_key(|n| rank(n.0));
    for (_, run, count) in named {
        out.entry(run).or_insert(count);
    }
    // What each pin can do with.
    let mut suit: HashMap<usize, Vec<[usize; 2]>> = HashMap::new();
    for (part, runs) in s.parts.iter().zip(runs) {
        let (each, copies) = takes(&part.symbol);
        for (each, run) in each.into_iter().zip(runs) {
            suit.entry(*run).or_default().push([each, each * copies]);
        }
    }
    for (run, pins) in suit {
        let fits = |n: &usize| pins.iter().all(|p| p.contains(n));
        let all = || pins.iter().flatten().copied();
        let best = all().filter(fits).max().or(all().max());
        out.entry(run).or_insert(best.unwrap_or(1).max(1));
    }
    out
}

impl Wiring {
    /// Works out what is joined. Wires join where one ends on another, or on a
    /// pin. Where they only cross, they don't.
    pub fn new(s: &Schematic, tech: &Technology) -> Wiring {
        let mut groups = Groups(Vec::new());
        let mut points: BTreeMap<Point, usize> = BTreeMap::new();
        // How many lines leave each point.
        let mut lines: HashMap<Point, usize> = HashMap::new();
        let part_pins: Vec<Vec<Point>> = s.parts.iter().map(pins).collect();
        let ends = s.wires.iter().flat_map(|w| w.ends());
        for p in part_pins.iter().flatten().copied().chain(ends) {
            points.entry(p).or_insert_with(|| groups.add());
            *lines.entry(p).or_default() += 1;
        }
        let wires: Vec<usize> = s
            .wires
            .iter()
            .map(|w| {
                let [a, b] = w.ends();
                let wire = points[&a];
                // Points are in order from left to right.
                for (p, i) in points.range(a..=b).filter(|(p, _)| w.contains(**p)) {
                    groups.join(wire, *i);
                    if *p != a && *p != b {
                        *lines.entry(*p).or_default() += 2;
                    }
                }
                wire
            })
            .collect();
        // Everything that hangs together, and how many wires it is.
        let run_of = |groups: &mut Groups, p: &Point| groups.of(points[p]);
        let part_runs: Vec<Vec<usize>> = part_pins
            .iter()
            .map(|at| at.iter().map(|p| run_of(&mut groups, p)).collect())
            .collect();
        let runs: Vec<usize> = wires.iter().map(|i| groups.of(*i)).collect();
        let named: Vec<Vec<String>> = s.parts.iter().map(|p| bits(&p.symbol)).collect();
        let widths = widths(s, &part_runs, &named);
        let mut each = Groups(Vec::new());
        let mut lines_of: HashMap<usize, Vec<usize>> = HashMap::new();
        for run in runs.iter().chain(part_runs.iter().flatten()) {
            // Wires that lead nowhere are single ones.
            let count = widths.get(run).copied().unwrap_or(1);
            lines_of
                .entry(*run)
                .or_insert_with(|| (0..count).map(|_| each.add()).collect());
        }
        let mut by_name: HashMap<String, usize> = HashMap::new();
        for (names, run) in named.iter().zip(&part_runs) {
            let Some(here) = run.first().map(|r| &lines_of[r]) else {
                continue;
            };
            if names.len() != here.len() {
                // This is a mistake, and is told below.
                continue;
            }
            for (name, here) in names.iter().zip(here) {
                let there = *by_name.entry(wire_key(name)).or_insert(*here);
                each.join(there, *here);
            }
        }

        // Numbers from 0 on, without gaps.
        let mut numbers: HashMap<usize, usize> = HashMap::new();
        let mut nets = |run: &usize| -> Vec<usize> {
            let mut net = |i: &usize| {
                let next = numbers.len();
                *numbers.entry(each.of(*i)).or_insert(next)
            };
            lines_of[run].iter().map(&mut net).collect()
        };
        let mut out = Wiring {
            wires: runs.iter().map(&mut nets).collect(),
            parts: part_runs
                .iter()
                .map(|at| at.iter().map(&mut nets).collect())
                .collect(),
            runs,
            ..Wiring::default()
        };
        let count = numbers.len();
        let mut dots: Vec<Point> = lines.iter().filter(|l| *l.1 > 2).map(|l| *l.0).collect();
        dots.sort_unstable();
        out.dots = dots;
        let (mut transistors, mut cells) = (0, 0);
        let mut number = |p: &SchematicPart| match p.symbol {
            Symbol::Transistor { .. } => {
                transistors += 1;
                format!("M{transistors}")
            }
            Symbol::Cell { .. } => {
                cells += 1;
                format!("X{cells}")
            }
            _ => String::new(),
        };
        out.names = s.parts.iter().map(&mut number).collect();
        out.name(s, tech, count, &part_pins);
        out.look(s, tech, &part_pins);
        let on_part: HashSet<Point> = part_pins.iter().flatten().copied().collect();
        let mut loose: Vec<Point> = lines.iter().filter(|l| *l.1 == 1).map(|l| *l.0).collect();
        loose.retain(|p| !on_part.contains(p));
        loose.sort_unstable();
        out.problems.extend(loose.into_iter().map(|at| Problem {
            text: "A wire ends without joining anything.".into(),
            at: vec![at],
        }));
        out
    }

    /// Names the nets, and finds those with two different names.
    fn name(&mut self, s: &Schematic, tech: &Technology, count: usize, at: &[Vec<Point>]) {
        let mut names: Vec<Option<(usize, String)>> = vec![None; count];
        let mut is_pin = vec![false; count];
        let mut told = HashSet::new();
        let mut named: Vec<usize> = (0..s.parts.len()).collect();
        named.sort_by_key(|i| rank(&s.parts[*i].symbol));
        for i in named {
            let symbol = &s.parts[i].symbol;
            let Some(whole) = symbol.name() else { continue };
            let (own, nets) = (bits(symbol), &self.parts[i][0]);
            if own.len() != nets.len() {
                let wires = |n: usize| match n {
                    1 => "1 wire".to_owned(),
                    n => format!("{n} wires"),
                };
                self.problems.push(Problem {
                    text: format!(
                        "{whole} is {}, but it is on a line for {}.",
                        wires(own.len()),
                        wires(nets.len())
                    ),
                    at: vec![at[i][0]],
                });
                continue;
            }
            for (name, net) in own.into_iter().zip(nets) {
                is_pin[*net] |= rank(symbol) < 2 || is_supply(&name, tech);
                match &names[*net] {
                    None => names[*net] = Some((i, name)),
                    Some((_, first)) if wire_key(first) == wire_key(&name) => {}
                    Some((other, _)) => {
                        // Once is enough for all of its wires.
                        let first = s.parts[*other].symbol.name().unwrap_or_default();
                        if told.insert((first.to_owned(), whole.to_ascii_lowercase())) {
                            self.problems.push(Problem {
                                text: format!("{first} and {whole} are on the same wire."),
                                at: vec![at[i][0]],
                            });
                        }
                    }
                }
            }
        }
        let taken: HashSet<String> = names
            .iter()
            .flatten()
            .map(|n| n.1.to_ascii_lowercase())
            .collect();
        let mut free = (1..)
            .map(|n| format!("n{n}"))
            .filter(|n| !taken.contains(n));
        // Wires side by side without a name get one together, as in n1[0].
        let mut side: Vec<Option<(usize, usize)>> = vec![None; count];
        let together = self.parts.iter().flatten().chain(&self.wires);
        for (k, nets) in together.enumerate().filter(|(_, nets)| nets.len() > 1) {
            for (bit, net) in nets.iter().enumerate() {
                side[*net].get_or_insert((k, bit));
            }
        }
        let mut shared: HashMap<usize, String> = HashMap::new();
        let mut new = || free.next().expect("there is no last number");
        self.nets = names
            .into_iter()
            .zip(is_pin)
            .zip(side)
            .map(|((name, pin), side)| Net {
                name: match (name, side) {
                    (Some((_, name)), _) => name,
                    (None, Some((k, bit))) => {
                        format!("{}[{bit}]", shared.entry(k).or_insert_with(&mut new))
                    }
                    (None, None) => new(),
                },
                pin,
            })
            .collect();
    }

    /// What to call the wires of a line: `A[7:0]` for A0 to A7. They are given
    /// with the lowest bit first.
    pub fn title(&self, nets: &[usize]) -> String {
        let names = nets.iter().rev().filter_map(|n| self.nets.get(*n));
        let names: Vec<&str> = names.map(|n| n.name.as_str()).collect();
        short_name(&names, 2)
    }

    /// Finds what is joined to nothing, and transistors of unknown kinds.
    fn look(&mut self, s: &Schematic, tech: &Technology, at: &[Vec<Point>]) {
        let mut joined = vec![0; self.nets.len()];
        for nets in self.parts.iter().flatten() {
            // One pin can have the same wire more than once.
            for net in nets.iter().collect::<HashSet<_>>() {
                joined[*net] += 1;
            }
        }
        let loose = |nets: &[usize]| {
            let alone = nets.iter().filter(|n| joined[**n] < 2);
            alone.copied().collect::<Vec<usize>>()
        };
        for (i, part) in s.parts.iter().enumerate() {
            let title = self.names[i].clone();
            match &part.symbol {
                Symbol::Transistor { device, .. } => {
                    if !tech.devices.iter().any(|d| d.name == *device) {
                        self.problems.push(Problem {
                            text: format!("{} has no transistor called {device}.", tech.name),
                            at: vec![part.place.offset],
                        });
                    }
                    if self.parts[i].iter().all(|nets| !loose(nets).is_empty()) {
                        self.problems.push(Problem {
                            text: format!("{title} isn't joined to anything."),
                            at: at[i].clone(),
                        });
                        continue;
                    }
                    for (k, what) in ["gate", "upper end", "lower end"].iter().enumerate() {
                        if !loose(&self.parts[i][k]).is_empty() {
                            let which = match (k, part.place.orient) {
                                (0, _) => what,
                                (_, iclp_geom::Orientation::R0 | iclp_geom::Orientation::MY) => {
                                    what
                                }
                                _ => "end",
                            };
                            let text = match which {
                                "end" => format!("One end of {title} isn't joined to anything."),
                                _ => {
                                    format!("The {which} of {title} isn't joined to anything.")
                                }
                            };
                            self.problems.push(Problem {
                                text,
                                at: vec![at[i][k]],
                            });
                        }
                    }
                }
                // An output can be left alone, but an input has to come from
                // somewhere.
                Symbol::Cell { left, right, .. } => {
                    let (each, copies) = takes(&part.symbol);
                    for (k, pin) in left.iter().chain(right).enumerate() {
                        let nets = &self.parts[i][k];
                        let text = if share(nets, each[k], copies, 0).is_none() {
                            let all = match copies {
                                1 => String::new(),
                                _ => format!(", or {} for all copies", each[k] * copies),
                            };
                            let one = if each[k] == 1 { "wire" } else { "wires" };
                            format!(
                                "Pin {pin} of {title} takes {} {one}{all}, but the line on it \
                                 has {}.",
                                each[k],
                                nets.len()
                            )
                        } else if k < left.len() && !loose(nets).is_empty() {
                            format!("Pin {pin} of {title} isn't joined to anything.")
                        } else {
                            continue;
                        };
                        self.problems.push(Problem {
                            text,
                            at: vec![at[i][k]],
                        });
                    }
                }
                other => {
                    let nets = &self.parts[i][0];
                    let mut alone = loose(nets);
                    alone.dedup();
                    if !alone.is_empty() {
                        let name = match alone.len() == nets.len() {
                            true => other.name().unwrap_or_default().to_owned(),
                            false => self.title(&alone),
                        };
                        self.problems.push(Problem {
                            text: format!("{name} isn't joined to anything."),
                            at: vec![at[i][0]],
                        });
                    }
                }
            }
        }
    }
}
