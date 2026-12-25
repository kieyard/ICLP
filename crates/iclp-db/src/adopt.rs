// SPDX-License-Identifier: GPL-2.0-or-later
//! Turning one version of a design into another.

use crate::{CellId, EditError, Editor, Instance, Label, LayerId, Library, Schematic, Symbol};
use std::collections::HashMap;
use std::hash::Hash;

/// The ids of what isn't wanted any more, and the things that are missing.
fn differences<Id: Copy, T: Eq + Hash>(
    have: impl Iterator<Item = (Id, T)>,
    want: impl Iterator<Item = T>,
) -> (Vec<Id>, Vec<T>) {
    let mut left: HashMap<T, Vec<Id>> = HashMap::new();
    for (id, thing) in have {
        left.entry(thing).or_default().push(id);
    }
    // The first of several that are the same is matched first.
    left.values_mut().for_each(|ids| ids.reverse());
    let missing = want.filter(|t| left.get_mut(t).and_then(Vec::pop).is_none());
    let missing = missing.collect();
    (left.into_values().flatten().collect(), missing)
}

impl Editor<'_> {
    /// Makes the design the same as `to`, which is another version of it.
    ///
    /// What is the same in both keeps its id. Cells are matched by their names. If
    /// one cell is gone and one is new, it is taken to have a new name.
    pub fn adopt(&mut self, to: &Library) -> Result<(), EditError> {
        let find = |lib: &Library, name: &str| lib.find_cell(name).is_some();
        let names = |lib: &Library| -> Vec<(CellId, String)> {
            lib.cells().map(|(i, c)| (i, c.name().to_owned())).collect()
        };
        let mut gone = names(self.library());
        gone.retain(|(_, name)| !find(to, name));
        let mut new = names(to);
        new.retain(|(_, name)| !find(self.library(), name));
        if let ([(id, _)], [(_, name)]) = (&gone[..], &new[..]) {
            self.rename_cell(*id, name)?;
            gone.clear();
            new.clear();
        }
        for (_, name) in &new {
            self.create_cell(name)?;
        }
        let mut cells = HashMap::new();
        for (theirs, cell) in to.cells() {
            let mine = self.library().find_cell(cell.name());
            cells.insert(theirs, mine.expect("it was made if it was missing"));
        }
        let mut layers = HashMap::new();
        for (theirs, name) in to.layer_names() {
            layers.insert(theirs, self.layer(name));
        }
        let cell_of = |c: CellId| cells[&c];
        let layer_of = |l: LayerId| layers[&l];

        // Everything goes before anything comes, so that no cell is ever inside
        // itself on the way.
        for (id, _) in &gone {
            self.set_schematic(*id, None)?;
            let placed = self.library().cell(*id).expect("it is still there");
            let placed: Vec<_> = placed.instances().map(|(i, _)| i).collect();
            for i in placed {
                self.remove_instance(*id, i)?;
            }
        }
        let mut missing = Vec::new();
        for (theirs, want) in to.cells() {
            let id = cell_of(theirs);
            let have = self.library().cell(id).expect("it was made or found");
            let (old_shapes, shapes) = differences(
                have.shapes().map(|(i, l, s)| (i, (l, s.clone()))),
                want.shapes().map(|(_, l, s)| (layer_of(l), s.clone())),
            );
            let (old_instances, instances) = differences(
                have.instances().map(|(i, p)| (i, p.clone())),
                want.instances().map(|(_, p)| Instance {
                    cell: cell_of(p.cell),
                    ..p.clone()
                }),
            );
            let (old_labels, labels) = differences(
                have.labels().map(|(i, l)| (i, l.clone())),
                want.labels().map(|(_, l)| Label {
                    layer: layer_of(l.layer),
                    ..l.clone()
                }),
            );
            let schematic = want.schematic().map(|s| renumbered(s, &cell_of));
            if have.schematic() != schematic.as_ref() {
                self.set_schematic(id, None)?;
            }
            for i in old_shapes {
                self.remove_shape(id, i)?;
            }
            for i in old_instances {
                self.remove_instance(id, i)?;
            }
            for i in old_labels {
                self.remove_label(id, i)?;
            }
            self.set_generated(id, want.generated().cloned())?;
            missing.push((id, shapes, instances, labels, schematic));
        }
        for (id, _) in gone {
            self.delete_cell(id)?;
        }
        for (id, shapes, instances, labels, schematic) in missing {
            for (layer, shape) in shapes {
                self.add_shape(id, layer, shape)?;
            }
            for i in instances {
                self.add_instance(id, i)?;
            }
            for l in labels {
                self.add_label(id, l)?;
            }
            self.set_schematic(id, schematic)?;
        }
        Ok(())
    }

    /// Deletes those of these cells that nothing uses.
    pub fn delete_unused(&mut self, cells: &[CellId]) {
        let mut left = cells.to_vec();
        loop {
            // The last use of a cell can be in one that has just gone.
            let (used, unused): (Vec<_>, Vec<_>) = left
                .iter()
                .filter(|c| self.library().cell(**c).is_some())
                .partition(|c| !self.library().parents_of(**c).is_empty());
            if unused.is_empty() {
                return;
            }
            for cell in unused {
                self.delete_cell(cell)
                    .expect("it is there, and nothing uses it");
            }
            left = used;
        }
    }

    /// Whether nothing has been changed yet.
    pub fn is_unchanged(&self) -> bool {
        self.changes().is_empty()
    }
}

/// A schematic with other ids for the cells in it.
fn renumbered(s: &Schematic, cell_of: &dyn Fn(CellId) -> CellId) -> Schematic {
    let mut s = s.clone();
    for p in &mut s.parts {
        if let Symbol::Cell { cell, .. } = &mut p.symbol {
            *cell = cell_of(*cell);
        }
    }
    s
}
