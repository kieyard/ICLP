// SPDX-License-Identifier: GPL-2.0-or-later
//! Copying cells from one design into another, with everything placed in them.

use crate::{
    Array, Cell, CellId, Document, EditError, Editor, Generated, Instance, Label, Library,
    Schematic, Shape, Symbol,
};
use iclp_geom::{Point, Transform};
use std::collections::HashMap;

/// Compares cells of two designs, remembering what it has found out.
struct Comparison<'a> {
    a: &'a Library,
    b: &'a Library,
    known: HashMap<(CellId, CellId), bool>,
}

/// What a cell looks like, whatever its ids and however its layers are numbered.
type Counts<K> = HashMap<K, usize>;

fn count<K: std::hash::Hash + Eq>(items: impl Iterator<Item = K>) -> Counts<K> {
    let mut out = HashMap::new();
    for i in items {
        *out.entry(i).or_insert(0) += 1;
    }
    out
}

fn shapes<'a>(lib: &'a Library, c: &'a Cell) -> Counts<(&'a str, &'a Shape)> {
    count(
        c.shapes()
            .map(|(_, l, s)| (lib.layer_name(l).unwrap_or_default(), s)),
    )
}

fn labels<'a>(lib: &'a Library, c: &'a Cell) -> Counts<(&'a str, &'a str, Point, bool)> {
    count(c.labels().map(|(_, l)| {
        let layer = lib.layer_name(l.layer).unwrap_or_default();
        (layer, l.text.as_str(), l.at, l.pin)
    }))
}

type Place<'a> = (Transform, Option<Array>, Option<&'a str>);

fn places(c: &Cell) -> HashMap<Place<'_>, Vec<CellId>> {
    let mut out: HashMap<_, Vec<CellId>> = HashMap::new();
    for (_, i) in c.instances() {
        let place = (i.transform, i.array, i.name.as_deref());
        out.entry(place).or_default().push(i.cell);
    }
    out
}

impl Comparison<'_> {
    fn same(&mut self, a: CellId, b: CellId) -> bool {
        if let Some(known) = self.known.get(&(a, b)) {
            return *known;
        }
        let same = self.look(a, b);
        self.known.insert((a, b), same);
        same
    }

    fn same_schematic(&mut self, a: &Schematic, b: &Schematic) -> bool {
        a.wires == b.wires
            && a.parts.len() == b.parts.len()
            && a.parts.iter().zip(&b.parts).all(|(x, y)| {
                let same = match (&x.symbol, &y.symbol) {
                    (
                        Symbol::Cell {
                            cell,
                            left,
                            right,
                            copies,
                        },
                        Symbol::Cell {
                            cell: other,
                            left: l,
                            right: r,
                            copies: c,
                        },
                    ) => left == l && right == r && copies == c && self.same(*cell, *other),
                    (x, y) => x == y,
                };
                same && x.place == y.place
            })
    }

    fn look(&mut self, a: CellId, b: CellId) -> bool {
        let (Some(ca), Some(cb)) = (self.a.cell(a), self.b.cell(b)) else {
            return false;
        };
        if ca.shape_count() != cb.shape_count()
            || ca.generated() != cb.generated()
            || labels(self.a, ca) != labels(self.b, cb)
            || shapes(self.a, ca) != shapes(self.b, cb)
        {
            return false;
        }
        let same = match (ca.schematic(), cb.schematic()) {
            (Some(x), Some(y)) => self.same_schematic(x, y),
            (x, y) => x.is_none() && y.is_none(),
        };
        if !same {
            return false;
        }
        let (pa, mut pb) = (places(ca), places(cb));
        if pa.len() != pb.len() {
            return false;
        }
        // Being the same can be passed on, so the first partner found will do.
        pa.into_iter().all(|(place, cells)| {
            let mut others = pb.remove(&place).unwrap_or_default();
            cells.len() == others.len()
                && cells.into_iter().all(|c| {
                    let partner = others.iter().position(|o| self.same(c, *o));
                    partner.map(|i| others.swap_remove(i)).is_some()
                })
        })
    }
}

impl Library {
    /// Whether two cells hold exactly the same: shapes, labels, placed
    /// cells and schematic. Their names, and the names of the cells in them, don't matter.
    pub fn same_cell(&self, cell: CellId, other: &Library, other_cell: CellId) -> bool {
        Comparison {
            a: self,
            b: other,
            known: HashMap::new(),
        }
        .same(cell, other_cell)
    }

    /// A design of its own with a copy of one cell, called `name`, and of the
    /// cells placed in it. The copy is its only top cell.
    pub fn extract(&self, cell: CellId, name: &str) -> Result<Library, EditError> {
        let mut lib = Library::new(name, self.dbu_per_micron());
        if let Some(t) = self.technology() {
            lib = lib.with_technology(t);
        }
        let mut doc = Document::new(lib);
        let mut ed = doc.edit("Copy");
        let copy = ed.import(self, cell)?;
        ed.rename_cell(copy, name)?;
        ed.commit();
        Ok(doc.into_library())
    }
}

impl Editor<'_> {
    /// Copies a cell of another design into this one, with the cells placed in
    /// it. A cell that is here already is used as it is. If a different one has
    /// its name, the copy gets a number after its name.
    ///
    /// Both designs must have equally big units.
    pub fn import(&mut self, from: &Library, cell: CellId) -> Result<CellId, EditError> {
        self.import_new(from, cell, &mut HashMap::new())
    }

    fn import_new(
        &mut self,
        from: &Library,
        cell: CellId,
        done: &mut HashMap<CellId, CellId>,
    ) -> Result<CellId, EditError> {
        if let Some(copy) = done.get(&cell) {
            return Ok(*copy);
        }
        let source = from.cell(cell).ok_or(EditError::NoSuchCell(cell))?;
        let numbered = (2..).map(|n| format!("{}_{n}", source.name()));
        let names = std::iter::once(source.name().to_owned()).chain(numbered);
        let mut free = String::new();
        for name in names {
            let Some(here) = self.library().find_cell(&name) else {
                free = name;
                break;
            };
            if self.library().same_cell(here, from, cell) {
                done.insert(cell, here);
                return Ok(here);
            }
        }
        let copy = self.create_cell(&free)?;
        done.insert(cell, copy);
        self.fill(copy, from, cell, done)?;
        Ok(copy)
    }

    /// Replaces everything in `cell` with what is in a cell of another design.
    /// The cell keeps its name, and stays wherever it is placed.
    pub fn replace_contents(
        &mut self,
        cell: CellId,
        from: &Library,
        source: CellId,
    ) -> Result<(), EditError> {
        self.clear_cell(cell)?;
        self.fill(cell, from, source, &mut HashMap::new())
    }

    fn fill(
        &mut self,
        cell: CellId,
        from: &Library,
        source: CellId,
        done: &mut HashMap<CellId, CellId>,
    ) -> Result<(), EditError> {
        let c = from.cell(source).ok_or(EditError::NoSuchCell(source))?;
        let generated: Option<Generated> = c.generated().cloned();
        self.set_generated(cell, generated)?;
        let mut schematic = c.schematic().cloned();
        for p in schematic.iter_mut().flat_map(|s| &mut s.parts) {
            if let Symbol::Cell { cell, .. } = &mut p.symbol {
                *cell = self.import_new(from, *cell, done)?;
            }
        }
        self.set_schematic(cell, schematic)?;
        for (_, layer, shape) in c.shapes() {
            let layer = self.layer(from.layer_name(layer).unwrap_or_default());
            self.add_shape(cell, layer, shape.clone())?;
        }
        for (_, l) in c.labels() {
            let layer = self.layer(from.layer_name(l.layer).unwrap_or_default());
            self.add_label(cell, Label { layer, ..l.clone() })?;
        }
        for (_, i) in c.instances() {
            let inside = self.import_new(from, i.cell, done)?;
            let there = Instance {
                cell: inside,
                ..i.clone()
            };
            self.add_instance(cell, there)?;
        }
        Ok(())
    }

    /// Takes everything out of a cell, and its schematic away.
    pub fn clear_cell(&mut self, cell: CellId) -> Result<(), EditError> {
        let c = self
            .library()
            .cell(cell)
            .ok_or(EditError::NoSuchCell(cell))?;
        let shapes: Vec<_> = c.shapes().map(|(id, _, _)| id).collect();
        let placed: Vec<_> = c.instances().map(|(id, _)| id).collect();
        let labels: Vec<_> = c.labels().map(|(id, _)| id).collect();
        for id in shapes {
            self.remove_shape(cell, id)?;
        }
        for id in placed {
            self.remove_instance(cell, id)?;
        }
        for id in labels {
            self.remove_label(cell, id)?;
        }
        self.set_schematic(cell, None)
    }
}
