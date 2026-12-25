// SPDX-License-Identifier: GPL-2.0-or-later
use crate::symbol::pins;
use iclp_db::{Schematic, Symbol};
use iclp_extract::{Netlist, Part};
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
    /// The net at each pin of each part, in the order of [`pins`].
    pub parts: Vec<Vec<usize>>,
    /// The net of each piece of wire.
    pub wires: Vec<usize>,
    /// Points where wires that go on are joined, which get a dot.
    pub dots: Vec<Point>,
    /// The number of each transistor, as in `M1`; 0 for other parts.
    pub numbers: Vec<usize>,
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
        let mut by_name: HashMap<String, usize> = HashMap::new();
        for (part, at) in s.parts.iter().zip(&part_pins) {
            if let Some(name) = part.symbol.name() {
                let here = points[&at[0]];
                match by_name.get(&name.to_ascii_lowercase()) {
                    Some(there) => groups.join(*there, here),
                    None => drop(by_name.insert(name.to_ascii_lowercase(), here)),
                }
            }
        }

        // Numbers from 0 on, without gaps.
        let mut numbers: HashMap<usize, usize> = HashMap::new();
        let mut net = |groups: &mut Groups, i: usize| {
            let next = numbers.len();
            *numbers.entry(groups.of(i)).or_insert(next)
        };
        let mut out = Wiring {
            wires: wires.iter().map(|i| net(&mut groups, *i)).collect(),
            parts: part_pins
                .iter()
                .map(|at| at.iter().map(|p| net(&mut groups, points[p])).collect())
                .collect(),
            ..Wiring::default()
        };
        let count = numbers.len();
        let mut dots: Vec<Point> = lines.iter().filter(|l| *l.1 > 2).map(|l| *l.0).collect();
        dots.sort_unstable();
        out.dots = dots;
        let mut transistors = 0;
        out.numbers = s
            .parts
            .iter()
            .map(|p| match p.symbol {
                Symbol::Transistor { .. } => {
                    transistors += 1;
                    transistors
                }
                _ => 0,
            })
            .collect();
        out.name(s, count, &part_pins);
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
    fn name(&mut self, s: &Schematic, count: usize, at: &[Vec<Point>]) {
        let mut names: Vec<Option<(usize, String)>> = vec![None; count];
        let mut is_pin = vec![false; count];
        let mut told = HashSet::new();
        let mut named: Vec<usize> = (0..s.parts.len()).collect();
        named.sort_by_key(|i| rank(&s.parts[*i].symbol));
        for i in named {
            let symbol = &s.parts[i].symbol;
            let Some(name) = symbol.name() else { continue };
            let net = self.parts[i][0];
            is_pin[net] |= rank(symbol) < 2;
            match &names[net] {
                None => names[net] = Some((i, name.to_owned())),
                Some((_, first)) if first.eq_ignore_ascii_case(name) => {}
                Some((_, first)) => {
                    if told.insert((net, name.to_ascii_lowercase())) {
                        self.problems.push(Problem {
                            text: format!("{first} and {name} are on the same wire."),
                            at: vec![at[i][0]],
                        });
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
        self.nets = names
            .into_iter()
            .zip(is_pin)
            .map(|(name, pin)| Net {
                name: name.map_or_else(|| free.next().expect("there is no last number"), |n| n.1),
                pin,
            })
            .collect();
    }

    /// Finds what is joined to nothing, and transistors of unknown kinds.
    fn look(&mut self, s: &Schematic, tech: &Technology, at: &[Vec<Point>]) {
        let mut joined = vec![0; self.nets.len()];
        for net in self.parts.iter().flatten() {
            joined[*net] += 1;
        }
        for (i, part) in s.parts.iter().enumerate() {
            let number = self.numbers[i];
            match &part.symbol {
                Symbol::Transistor { device, .. } => {
                    if !tech.devices.iter().any(|d| d.name == *device) {
                        self.problems.push(Problem {
                            text: format!("{} has no transistor called {device}.", tech.name),
                            at: vec![part.place.offset],
                        });
                    }
                    if self.parts[i].iter().all(|net| joined[*net] < 2) {
                        self.problems.push(Problem {
                            text: format!("M{number} isn't joined to anything."),
                            at: at[i].clone(),
                        });
                        continue;
                    }
                    for (k, what) in ["gate", "upper end", "lower end"].iter().enumerate() {
                        if joined[self.parts[i][k]] < 2 {
                            let which = match (k, part.place.orient) {
                                (0, _) => what,
                                (_, iclp_geom::Orientation::R0 | iclp_geom::Orientation::MY) => {
                                    what
                                }
                                _ => "end",
                            };
                            let text = match which {
                                "end" => format!("One end of M{number} isn't joined to anything."),
                                _ => {
                                    format!("The {which} of M{number} isn't joined to anything.")
                                }
                            };
                            self.problems.push(Problem {
                                text,
                                at: vec![at[i][k]],
                            });
                        }
                    }
                }
                other => {
                    if joined[self.parts[i][0]] < 2 {
                        let name = other.name().unwrap_or_default();
                        self.problems.push(Problem {
                            text: format!("{name} isn't joined to anything."),
                            at: vec![at[i][0]],
                        });
                    }
                }
            }
        }
    }

    /// The circuit, to compare a layout with. `name` is the cell's.
    pub fn netlist(&self, s: &Schematic, name: &str, tech: &Technology) -> Result<Netlist, String> {
        let mut out = Netlist {
            name: name.to_owned(),
            nets: self.nets.iter().map(|n| n.name.clone()).collect(),
            pins: (0..self.nets.len()).filter(|i| self.nets[*i].pin).collect(),
            drawn: true,
            ..Netlist::default()
        };
        for (i, part) in s.parts.iter().enumerate() {
            let Symbol::Transistor {
                device,
                width,
                length,
            } = &part.symbol
            else {
                continue;
            };
            let known = tech.devices.iter().position(|d| d.name == *device);
            let device =
                known.ok_or_else(|| format!("{} has no transistor called {device}", tech.name))?;
            let [gate, a, b] = self.parts[i][..] else {
                continue;
            };
            out.parts.push(Part {
                name: format!("M{}", self.numbers[i]),
                line: 0,
                device,
                gate,
                ends: [a, b],
                width: Some(*width as f64),
                length: Some(*length as f64),
            });
        }
        if out.parts.is_empty() {
            return Err("there are no transistors in it".into());
        }
        let is_body = |n: &usize| {
            let mut devices = out.parts.iter().map(|p| &tech.devices[p.device]);
            devices.any(|d| d.is_body(&out.nets[*n]))
        };
        out.bodies = (0..out.nets.len()).filter(is_body).collect();
        Ok(out)
    }
}
