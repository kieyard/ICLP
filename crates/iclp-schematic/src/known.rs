// SPDX-License-Identifier: GPL-2.0-or-later
//! Remembers the circuits of large layouts, as working one out can take a second.
//! In a schematic that is being drawn, the cells stay the same.

use iclp_db::{CellId, Library};
use iclp_extract::Netlist;
use iclp_tech::Technology;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

/// Smaller layouts than this, in shapes, are read again each time.
const LARGE: u64 = 300;
/// How many circuits are remembered in one technology, and for how many.
const MOST: [usize; 2] = [64, 4];

type Circuits = HashMap<[u64; 2], Arc<Netlist>>;

/// For each technology, with what is in a cell as the key.
static SEEN: Mutex<Vec<(Technology, Circuits)>> = Mutex::new(Vec::new());

/// Two numbers that depend on everything in a cell's layout. With 128 bits, two
/// different layouts don't get the same ones by chance.
fn contents(lib: &Library, cell: CellId, known: &mut HashMap<CellId, [u64; 2]>) -> [u64; 2] {
    if let Some(k) = known.get(&cell) {
        return *k;
    }
    let mut out = [DefaultHasher::new(), DefaultHasher::new()];
    1_u8.hash(&mut out[1]);
    if let Some(c) = lib.cell(cell) {
        for (_, i) in c.instances() {
            let inside = contents(lib, i.cell, known);
            for h in &mut out {
                (inside, i.transform, i.array).hash(h);
            }
        }
        for h in &mut out {
            c.name().hash(h);
            lib.dbu_per_micron().hash(h);
            for (_, layer, shape) in c.shapes() {
                (lib.layer_name(layer), shape).hash(h);
            }
            for (_, l) in c.labels() {
                (lib.layer_name(l.layer), &l.text, l.at, l.pin).hash(h);
            }
        }
    }
    let out = out.map(|h| h.finish());
    known.insert(cell, out);
    out
}

/// The circuit of a cell's layout.
pub(crate) fn from_layout(lib: &Library, cell: CellId, tech: &Technology) -> Arc<Netlist> {
    let name = lib.cell(cell).map_or("?", |c| c.name());
    let read = || {
        let circuit = iclp_extract::circuit(lib, cell, tech);
        Arc::new(Netlist::from_circuit(&circuit, name, tech))
    };
    if lib.flat_shape_count(cell) < LARGE {
        return read();
    }
    let key = contents(lib, cell, &mut HashMap::new());
    let all = || SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let seen = all()
        .iter()
        .find(|s| s.0 == *tech)
        .map(|s| s.1.get(&key).cloned());
    if let Some(Some(n)) = seen {
        return n;
    }
    // Others can go on in the meantime.
    let out = read();
    let mut all = all();
    let at = all.iter().position(|s| s.0 == *tech).unwrap_or_else(|| {
        if all.len() >= MOST[1] {
            all.remove(0);
        }
        all.push((tech.clone(), Circuits::new()));
        all.len() - 1
    });
    if all[at].1.len() >= MOST[0] {
        all[at].1.clear();
    }
    all[at].1.insert(key, out.clone());
    out
}
