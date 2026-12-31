// SPDX-License-Identifier: GPL-2.0-or-later
//! Draws the schematic of a RISC-V processor that does one instruction in every
//! clock cycle, `examples/riscv32.iclp`. Its wires are joined by their names.
//!
//! ```text
//! cargo run -p iclp-cpu --example draw_riscv32 examples/riscv32.iclp
//! ```

use iclp_db::{Document, Library, Symbol, wire_names};
use iclp_geom::Point;
use iclp_schematic::{Page, memories, symbol_of};
use iclp_tech::Technology;

/// The cells, from the smallest to the processor. After the name come the pins,
/// and then one line for each part: a cell, how many there are if it's more than
/// one, and which wire is on each pin.
const CELLS: &str = include_str!("riscv32.txt");

/// The wire for every pin of a cell's symbol.
fn joined(symbol: &Symbol, joins: &[(&str, &str)]) -> Vec<String> {
    let Symbol::Cell { left, right, .. } = symbol else {
        return Vec::new();
    };
    let find = |pin: &String| {
        if let Some((_, w)) = joins.iter().find(|(p, _)| p == pin) {
            return (*w).to_owned();
        }
        // A few wires, which are pins one by one.
        let mut each = joins
            .iter()
            .flat_map(|(p, w)| wire_names(p).into_iter().zip(wire_names(w)));
        let found = each.find(|(p, _)| p == pin);
        found.unwrap_or_else(|| panic!("nothing is on {pin}")).1
    };
    left.iter().chain(right).map(find).collect()
}

fn draw(tech: &Technology) -> Library {
    let empty = Library::new("riscv32", tech.dbu_per_micron).with_technology(&tech.name);
    let (from, cells) = memories(&empty).expect("memories");
    let mut doc = Document::new(empty);
    let mut edit = doc.edit("Memories");
    for cell in cells {
        edit.import(&from, cell).expect("a new name");
    }
    edit.commit();
    let mut lib = doc.into_library();
    for text in CELLS.split("\ncell ").skip(1) {
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let mut words = lines.next().unwrap_or("").split_whitespace();
        let name = words.next().expect("a name");
        let mut page = Page::new(110);
        for (i, pin) in words.enumerate() {
            page.put(Symbol::Pin(pin.into()), Point::new(8 * i as i64, 6));
        }
        for line in lines.filter(|l| !l.starts_with('#')) {
            let mut words = line.split_whitespace();
            let what = words.next().unwrap_or("");
            let mut rest: Vec<&str> = words.collect();
            if let Some(device) = tech.devices.iter().find(|d| d.name == what) {
                let (w, l) = iclp_gen::smallest(tech, &device.name).expect("a size");
                let symbol = Symbol::Transistor {
                    device: device.name.clone(),
                    width: 2 * w,
                    length: l,
                };
                let wires: Vec<String> = rest.iter().map(|w| (*w).to_owned()).collect();
                page.add(symbol, &wires);
                continue;
            }
            let count = rest[0].parse::<u32>().ok();
            if count.is_some() {
                rest.remove(0);
            }
            let cell = lib.find_cell(what);
            let cell = cell.unwrap_or_else(|| panic!("{name}: there is no {what}"));
            let mut symbol = symbol_of(&lib, cell, tech).expect("a symbol");
            if let Symbol::Cell { copies, .. } = &mut symbol {
                *copies = count.unwrap_or(1);
            }
            let joins = rest.iter().map(|j| j.split_once('=').expect("PIN=WIRE"));
            let wires = joined(&symbol, &joins.collect::<Vec<_>>());
            page.add(symbol, &wires);
        }
        let mut doc = Document::new(lib);
        let mut edit = doc.edit("Draw");
        let cell = edit.create_cell(name).expect("a new name");
        edit.set_schematic(cell, Some(page.finish()))
            .expect("a schematic");
        edit.commit();
        lib = doc.into_library();
    }
    lib
}

fn main() {
    let file = std::env::args().nth(1).expect("where to write it");
    let tech = iclp_tech::bundled("iclp-edu").expect("a technology");
    let lib = draw(&tech);
    iclp_io::native::save(&lib, file.as_ref()).expect("it can be written");
}
