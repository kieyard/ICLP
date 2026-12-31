// SPDX-License-Identifier: GPL-2.0-or-later
//! Which wires of a design are the wires of a cell deep inside it.

use iclp_db::{CellId, Library, Symbol};
use iclp_schematic::{netlist, wires_inside};
use std::path::Path;

fn symbol(lib: &Library, cell: CellId, name: &str) -> (usize, CellId) {
    let parts = &lib.cell(cell).unwrap().schematic().unwrap().parts;
    let found = parts.iter().enumerate().find_map(|(i, p)| match p.symbol {
        Symbol::Cell { cell, .. } if lib.cell(cell)?.name() == name => Some((i, cell)),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("there is no {name}"))
}

#[test]
fn wires_are_followed_into_cells() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/riscv32.iclp");
    let lib = iclp_io::native::load(&file).unwrap().library;
    let tech = iclp_tech::bundled("iclp-edu").unwrap();
    let top = lib.find_cell("riscv32").unwrap();
    let all = netlist(&lib, top, &tech).unwrap();
    let same = wires_inside(&lib, top, &[], &tech).unwrap();
    assert_eq!(same, (0..all.nets.len()).collect::<Vec<_>>());

    let (part, alu) = symbol(&lib, top, "alu32");
    let inner = netlist(&lib, alu, &tech).unwrap();
    let wires = wires_inside(&lib, top, &[(part, 0)], &tech).unwrap();
    assert_eq!(wires.len(), inner.nets.len());
    let mut own = 0;
    for (i, name) in inner.nets.iter().enumerate() {
        // What isn't joined to the outside still ends with its own name.
        if !inner.pins.contains(&i) && !matches!(name.as_str(), "VDD" | "GND") {
            assert!(all.nets[wires[i]].ends_with(&format!(".{name}")), "{name}");
            own += 1;
        }
    }
    assert!(own > 500, "{own}");

    // One level further, each copy has wires of its own.
    let parts = &lib.cell(alu).unwrap().schematic().unwrap().parts;
    let many = parts.iter().enumerate().find_map(|(i, p)| match p.symbol {
        Symbol::Cell { copies, .. } if copies >= 32 => Some(i),
        _ => None,
    });
    let many = many.unwrap();
    let copy = |n| wires_inside(&lib, top, &[(part, 0), (many, n)], &tech);
    let (first, last) = (copy(0).unwrap(), copy(31).unwrap());
    assert_eq!(first.len(), last.len());
    assert_ne!(first, last);
    assert!(copy(1000).is_err());
}
