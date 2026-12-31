// SPDX-License-Identifier: GPL-2.0-or-later
//! The circuit of a schematic, with everything that is inside its cells.

use crate::wiring::{Wiring, share};
use iclp_db::{CellId, Library, Schematic, Symbol, short_name, wire_key, wire_names};
use iclp_extract::{Circuit, CpuPart, CpuPartKind, Netlist, Part};
use iclp_tech::Technology;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

/// The most transistors in one circuit.
const MOST: usize = 100_000;

/// The circuit of a schematic. The first wires of the netlist are those of
/// [`Wiring::nets`], in the same order.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    /// The circuit down to its transistors.
    pub netlist: Netlist,
    /// The part of the schematic that each transistor is, or is inside of.
    pub parts: Vec<usize>,
    /// How many of the wires are drawn in it. The rest are inside its cells.
    pub wires: usize,
    /// The cells in it, with every copy.
    pub cells: Vec<Placed>,
}

/// A cell in a schematic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// Its symbol, by its place in the list.
    pub part: usize,
    /// Which one, if the symbol stands for several.
    pub copy: usize,
    /// Which wire of the outer circuit each wire of its own circuit is.
    pub wires: Vec<usize>,
}

/// Whether a wire of this name is a supply, which symbols of cells leave out.
pub fn is_supply(name: &str, tech: &Technology) -> bool {
    tech.devices.iter().any(|d| d.is_body(name))
}

/// The circuits of cells that were worked out already.
type Known = HashMap<CellId, Rc<Netlist>>;

fn schematic(lib: &Library, cell: CellId) -> Option<&Schematic> {
    lib.cell(cell)?.schematic()
}

/// The circuit of a cell: what its schematic says, or else its layout.
fn inside(
    lib: &Library,
    cell: CellId,
    tech: &Technology,
    known: &mut Known,
) -> Result<Rc<Netlist>, String> {
    if let Some(n) = known.get(&cell) {
        return Ok(n.clone());
    }
    let name = lib.cell(cell).map_or("?", |c| c.name());
    let found = match schematic(lib, cell) {
        Some(s) => {
            let drawn = expand(lib, name, s, tech, known);
            drawn.map_err(|e| format!("in {name}, {e}"))?.netlist
        }
        None => Netlist::from_circuit(&iclp_extract::circuit(lib, cell, tech), name, tech),
    };
    let found = Rc::new(found);
    known.insert(cell, found.clone());
    Ok(found)
}

fn expand(
    lib: &Library,
    name: &str,
    s: &Schematic,
    tech: &Technology,
    known: &mut Known,
) -> Result<Drawn, String> {
    let wiring = Wiring::new(s, tech);
    let nets = wiring.nets.iter();
    let mut out = Netlist {
        name: name.to_owned(),
        nets: nets.clone().map(|n| n.name.clone()).collect(),
        pins: (0..wiring.nets.len())
            .filter(|i| wiring.nets[*i].pin)
            .collect(),
        drawn: true,
        ..Netlist::default()
    };
    let (mut parts, mut cells) = (Vec::new(), Vec::new());
    for (i, part) in s.parts.iter().enumerate() {
        let (title, joins) = (&wiring.names[i], &wiring.parts[i]);
        match &part.symbol {
            Symbol::Transistor {
                device,
                width,
                length,
            } => {
                let place = tech.devices.iter().position(|d| d.name == *device);
                let place = place
                    .ok_or_else(|| format!("{} has no transistor called {device}", tech.name))?;
                out.parts.push(Part {
                    name: title.clone(),
                    line: 0,
                    device: place,
                    gate: joins[0][0],
                    ends: [joins[1][0], joins[2][0]],
                    width: Some(*width as f64),
                    length: Some(*length as f64),
                });
            }
            Symbol::Cell {
                cell,
                left,
                right,
                copies,
            } => {
                let sub = inside(lib, *cell, tech, known)?;
                let copies = *copies as usize;
                let names = sub.pins.iter().map(|n| sub.nets[*n].as_str());
                let kind = CpuPartKind::of(&sub.name, names);
                for copy in 0..copies {
                    let mut pins = Vec::new();
                    for (pin, wires) in left.iter().chain(right).zip(joins) {
                        // From the lowest bit, like the wires.
                        let names = wire_names(pin).into_iter().rev();
                        let own = share(wires, names.len(), copies, copy).ok_or_else(|| {
                            format!("the line on pin {pin} of {title} has {} wires", wires.len())
                        })?;
                        pins.extend(names.zip(own.iter().copied()));
                    }
                    let title = match copies {
                        1 => title.clone(),
                        _ => format!("{title}[{copy}]"),
                    };
                    let wires = insert(&mut out, &sub, &title, &pins, tech)?;
                    cells.push(Placed {
                        part: i,
                        copy,
                        wires,
                    });
                    out.blocks.extend(kind.map(|kind| CpuPart {
                        kind,
                        name: title,
                        pins,
                    }));
                    if out.parts.len() > MOST {
                        break;
                    }
                }
            }
            _ => {}
        }
        if out.parts.len() > MOST {
            return Err(format!("there are more than {MOST} transistors"));
        }
        parts.resize(out.parts.len(), i);
    }
    out.notes = iclp_extract::left_out(&out.blocks);
    out.find_bodies(tech);
    Ok(Drawn {
        netlist: out,
        parts,
        wires: wiring.nets.len(),
        cells,
    })
}

/// Adds everything in a cell to a circuit. Each of `pins` is the name of a pin,
/// and the wire of `out` that it is on. Supplies are joined by name. Returns which
/// wire of `out` each wire of the cell is.
pub fn insert(
    out: &mut Netlist,
    sub: &Netlist,
    title: &str,
    pins: &[(String, usize)],
    tech: &Technology,
) -> Result<Vec<usize>, String> {
    let mut place: Vec<Option<usize>> = vec![None; sub.nets.len()];
    let find = |name: &str| {
        let mut on = sub.pins.iter();
        on.find(|n| wire_key(&sub.nets[**n]) == wire_key(name))
    };
    for (pin, wire) in pins {
        let net = find(pin).ok_or_else(|| {
            format!(
                "{title} has a pin {pin}, but {} doesn't any more, so its symbol needs an update",
                sub.name
            )
        })?;
        place[*net] = Some(*wire);
    }
    // Supplies are joined by name, whether they are pins or not.
    for (i, name) in sub.nets.iter().enumerate() {
        if place[i].is_some() || !is_supply(name, tech) {
            continue;
        }
        let same = |other: &String| {
            let mut devices = tech.devices.iter();
            devices.any(|d| d.is_body(name) && d.is_body(other))
        };
        let there = out.nets.iter().position(same).unwrap_or_else(|| {
            out.nets.push(name.clone());
            out.pins.push(out.nets.len() - 1);
            out.nets.len() - 1
        });
        place[i] = Some(there);
    }
    let place: Vec<usize> = place
        .into_iter()
        .zip(&sub.nets)
        .map(|(at, name)| {
            at.unwrap_or_else(|| {
                out.nets.push(format!("{title}.{name}"));
                out.nets.len() - 1
            })
        })
        .collect();
    let blocks = sub.blocks.iter().map(|b| b.inside(title, &place));
    out.blocks.extend(blocks);
    out.parts.extend(sub.parts.iter().map(|p| Part {
        name: format!("{title}.{}", p.name),
        gate: place[p.gate],
        ends: p.ends.map(|e| place[e]),
        ..p.clone()
    }));
    Ok(place)
}

/// Which wire of a cell's circuit each wire of a cell deep inside it is. `path`
/// says which cell: the symbol to look into and which of its copies, again and
/// again from the outermost schematic.
///
/// The wires are those of [`netlist`], for both of the cells.
pub fn wires_inside(
    lib: &Library,
    cell: CellId,
    path: &[(usize, usize)],
    tech: &Technology,
) -> Result<Vec<usize>, String> {
    let mut known = Known::new();
    let mut at = cell;
    let mut wires: Vec<usize> = (0..inside(lib, cell, tech, &mut known)?.nets.len()).collect();
    for (part, copy) in path {
        let c = lib.cell(at).ok_or("the cell is gone")?;
        let s = c.schematic().ok_or("a cell has no schematic")?;
        let drawn = expand(lib, c.name(), s, tech, &mut known)?;
        let mut cells = drawn.cells.into_iter();
        let placed = cells.find(|p| (p.part, p.copy) == (*part, *copy));
        let placed = placed.ok_or("the symbol is gone")?;
        wires = placed.wires.into_iter().map(|w| wires[w]).collect();
        match s.parts[*part].symbol {
            Symbol::Cell { cell, .. } => at = cell,
            _ => return Err("the symbol is something else now".into()),
        }
    }
    Ok(wires)
}

/// The circuit of a cell: what its schematic says, or else its layout.
pub fn netlist(lib: &Library, cell: CellId, tech: &Technology) -> Result<Netlist, String> {
    let found = inside(lib, cell, tech, &mut Known::new())?;
    Ok(Rc::unwrap_or_clone(found))
}

/// The circuit of a cell's schematic. Cells in it are looked into: at their
/// schematic, or if they have none at their layout.
pub fn circuit(lib: &Library, cell: CellId, tech: &Technology) -> Result<Drawn, String> {
    let c = lib.cell(cell).ok_or("the cell is gone")?;
    let s = c.schematic().ok_or("this cell doesn't have one yet")?;
    let out = expand(lib, c.name(), s, tech, &mut Known::new())?;
    match out.netlist.parts.is_empty() {
        true => Err("there are no transistors in it".into()),
        false => Ok(out),
    }
}

/// The circuit of a cell's layout. If the cell has a schematic too, then the
/// transistors that are in both have the same number.
pub fn laid_out(lib: &Library, cell: CellId, tech: &Technology) -> Circuit {
    let mut out = iclp_extract::circuit(lib, cell, tech);
    let has = |s: &Schematic| {
        let mut parts = s.parts.iter();
        parts.any(|p| matches!(p.symbol, Symbol::Transistor { .. }))
    };
    if !schematic(lib, cell).is_some_and(has) {
        return out;
    }
    let Ok(drawn) = circuit(lib, cell, tech) else {
        return out;
    };
    // Those inside other cells have longer names.
    let number = |part: &usize| {
        let name = &drawn.netlist.parts[*part].name;
        name.strip_prefix('M')?.parse::<usize>().ok()
    };
    let pairs = iclp_extract::compare(&out, &drawn.netlist, tech).pairs;
    let mut wanted = Vec::new();
    for (mine, theirs) in &pairs.transistors {
        for (m, t) in mine.iter().zip(theirs) {
            wanted.extend(number(t).map(|n| (*m, n)));
        }
    }
    let last = (0..drawn.netlist.parts.len()).filter_map(|i| number(&i));
    out.renumber(&wanted, last.max().unwrap_or(0));
    out
}

/// Puts A2 before A10.
fn in_order(name: &str) -> (String, u64, String) {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = name[stem.len()..].parse().unwrap_or(0);
    (stem.to_ascii_lowercase(), number, name.to_owned())
}

/// Four or more wires that count on become one pin, as in `A[7:0]`. Two or three
/// are often easier to use one by one.
fn grouped(names: Vec<String>) -> Vec<String> {
    let down: Vec<&str> = names.iter().rev().map(String::as_str).collect();
    let mut out: Vec<String> = short_name(&down, 4).split(',').map(str::to_owned).collect();
    out.reverse();
    out
}

/// A symbol for a cell. Its inputs go on the left, and the others on the right.
/// Pins like A0 to A7 become one, called `A[7:0]`.
pub fn symbol_of(lib: &Library, cell: CellId, tech: &Technology) -> Result<Symbol, String> {
    let sub = inside(lib, cell, tech, &mut Known::new())?;
    let mut pins: Vec<usize> = sub.pins.clone();
    pins.retain(|n| !is_supply(&sub.nets[*n], tech));
    pins.sort_by_key(|n| in_order(&sub.nets[*n]));
    if pins.is_empty() {
        let what = "it has no pins to join it by. Give its inputs and outputs a name first";
        return Err(what.into());
    }
    let is_input = sub.inputs(tech);
    let (left, right): (Vec<usize>, Vec<usize>) = pins.into_iter().partition(|n| is_input[*n]);
    let names = |nets: Vec<usize>| match nets.is_empty() {
        true => Vec::new(),
        false => grouped(nets.into_iter().map(|n| sub.nets[n].clone()).collect()),
    };
    Ok(Symbol::Cell {
        cell,
        left: names(left),
        right: names(right),
        copies: 1,
    })
}

/// Whether a cell's pins aren't the ones on its symbol any more.
pub fn outdated(lib: &Library, symbol: &Symbol, tech: &Technology) -> bool {
    let Symbol::Cell {
        cell, left, right, ..
    } = symbol
    else {
        return false;
    };
    let Some(c) = lib.cell(*cell) else {
        return true;
    };
    let mut now: BTreeSet<String> = match c.schematic() {
        Some(s) => s
            .parts
            .iter()
            .flat_map(|p| match &p.symbol {
                Symbol::Pin(n) => wire_names(n),
                _ => Vec::new(),
            })
            .map(|n| wire_key(&n))
            .collect(),
        None => c
            .labels()
            .filter(|(_, l)| l.pin)
            .map(|(_, l)| wire_key(&l.text))
            .collect(),
    };
    now.retain(|n| !is_supply(n, tech));
    let shown = left.iter().chain(right).flat_map(|n| wire_names(n));
    now != shown.map(|n| wire_key(&n)).collect()
}
