// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_db::{CellId, InstanceId, LabelId, Library, ShapeId};
use std::collections::BTreeSet;

/// Something that can be selected in the cell being edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    /// A shape drawn in the cell.
    Shape(ShapeId),
    /// A placed instance of another cell.
    Instance(InstanceId),
    /// A label written in the cell.
    Label(LabelId),
}

/// The selected items of one cell. Selection holds database ids, never
/// screen objects, so it survives zooming, redrawing and undo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    items: BTreeSet<Item>,
}

impl Selection {
    /// Nothing selected.
    pub fn new() -> Self {
        Selection::default()
    }

    /// Number of selected items.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// True if nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// True if `item` is selected.
    pub fn contains(&self, item: Item) -> bool {
        self.items.contains(&item)
    }

    /// The selected items, in a stable order.
    pub fn iter(&self) -> impl Iterator<Item = Item> + '_ {
        self.items.iter().copied()
    }

    /// Selects `item` as well as what is already selected.
    pub fn add(&mut self, item: Item) {
        self.items.insert(item);
    }

    /// Unselects `item`.
    pub fn remove(&mut self, item: Item) {
        self.items.remove(&item);
    }

    /// Selects `item` if it was not selected, and unselects it if it was
    /// (shift-click).
    pub fn toggle(&mut self, item: Item) {
        if !self.items.remove(&item) {
            self.items.insert(item);
        }
    }

    /// Selects exactly these items.
    pub fn set(&mut self, items: impl IntoIterator<Item = Item>) {
        self.items = items.into_iter().collect();
    }

    /// Unselects everything.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Drops items that no longer exist in `cell`, e.g. after an undo
    /// removed them.
    pub fn retain_existing(&mut self, lib: &Library, cell: CellId) {
        let Some(c) = lib.cell(cell) else {
            self.items.clear();
            return;
        };
        self.items.retain(|item| match *item {
            Item::Shape(id) => c.shape(id).is_some(),
            Item::Instance(id) => c.instance(id).is_some(),
            Item::Label(id) => c.label(id).is_some(),
        });
    }
}
