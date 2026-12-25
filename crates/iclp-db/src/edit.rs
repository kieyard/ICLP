// SPDX-License-Identifier: GPL-2.0-or-later
//! Reversible editing: transactions, undo and redo.
//!
//! Every change to a library is recorded as a primitive [`Change`] that knows
//! how to invert itself. An [`Editor`] groups changes into one transaction,
//! applying each immediately (so later steps can see earlier ones) and
//! recording it. Committing pushes the transaction onto the undo stack.

use crate::cell::Cell;
use crate::{
    CellId, Generated, Instance, InstanceId, Label, LabelId, LayerId, Library, Schematic, Shape,
    ShapeId,
};
use iclp_geom::Transform;

/// Why an edit was refused. A refused edit changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    /// The cell does not exist.
    #[error("no such cell: {0:?}")]
    NoSuchCell(CellId),
    /// The shape does not exist in that cell.
    #[error("no such shape {shape:?} in cell {cell:?}")]
    NoSuchShape {
        /// Cell searched.
        cell: CellId,
        /// Missing shape.
        shape: ShapeId,
    },
    /// The instance does not exist in that cell.
    #[error("no such instance {instance:?} in cell {cell:?}")]
    NoSuchInstance {
        /// Cell searched.
        cell: CellId,
        /// Missing instance.
        instance: InstanceId,
    },
    /// The label does not exist in that cell.
    #[error("no such label {label:?} in cell {cell:?}")]
    NoSuchLabel {
        /// Cell searched.
        cell: CellId,
        /// Missing label.
        label: LabelId,
    },
    /// See [`Label::is_valid`].
    #[error("{0:?} can't be a label")]
    InvalidLabel(String),
    /// Something in a schematic makes no sense.
    #[error("this schematic can't be used: {0}")]
    InvalidSchematic(String),
    /// Cell names must be unique within a library.
    #[error("a cell named {0:?} already exists")]
    DuplicateCellName(String),
    /// Cell names must be non-empty and contain no whitespace or control characters.
    #[error("{0:?} is not a valid cell name")]
    InvalidCellName(String),
    /// A cell cannot be deleted while other cells contain instances of it.
    #[error("cell {cell:?} is still used by {used_by:?}")]
    CellInUse {
        /// Cell that was to be deleted.
        cell: CellId,
        /// Cells that instance it.
        used_by: Vec<CellId>,
    },
    /// Placing the instance would make a cell contain itself.
    #[error("placing {child:?} inside {parent:?} would make a cell contain itself")]
    RecursiveInstance {
        /// The cell receiving the instance.
        parent: CellId,
        /// The cell being placed.
        child: CellId,
    },
}

/// One change to a design. An undoable step is a list of these.
#[derive(Debug, Clone)]
pub enum Change {
    /// A new cell.
    InsertCell(CellId, Box<Cell>),
    /// A cell that is gone.
    RemoveCell(CellId, Box<Cell>),
    /// Another name for a cell.
    RenameCell {
        /// The cell.
        cell: CellId,
        /// Its old name.
        from: String,
        /// Its new name.
        to: String,
    },
    /// Another record of how a cell was made.
    SetGenerated {
        /// The cell.
        cell: CellId,
        /// The old record.
        from: Option<Generated>,
        /// The new record.
        to: Option<Generated>,
    },
    /// Another schematic for a cell.
    SetSchematic {
        /// The cell.
        cell: CellId,
        /// The old one.
        from: Box<Option<Schematic>>,
        /// The new one.
        to: Box<Option<Schematic>>,
    },
    /// A shape that is new. What was changed is gone, and then new with the same id.
    InsertShape {
        /// The cell that it is in.
        cell: CellId,
        /// Its id.
        id: ShapeId,
        /// Its layer.
        layer: LayerId,
        /// The shape.
        shape: Shape,
    },
    /// A shape that is gone. What was changed is gone, and then new with the same id.
    RemoveShape {
        /// The cell that it is in.
        cell: CellId,
        /// Its id.
        id: ShapeId,
        /// Its layer.
        layer: LayerId,
        /// The shape.
        shape: Shape,
    },
    /// A placed cell that is new. What was changed is gone, and then new with the same id.
    InsertInstance {
        /// The cell that it is in.
        cell: CellId,
        /// Its id.
        id: InstanceId,
        /// The placed cell.
        inst: Instance,
    },
    /// A placed cell that is gone. What was changed is gone, and then new with the same id.
    RemoveInstance {
        /// The cell that it is in.
        cell: CellId,
        /// Its id.
        id: InstanceId,
        /// The placed cell.
        inst: Instance,
    },
    /// A label that is new. What was changed is gone, and then new with the same id.
    InsertLabel {
        /// The cell that it is in.
        cell: CellId,
        /// Its id.
        id: LabelId,
        /// The label.
        label: Label,
    },
    /// A label that is gone. What was changed is gone, and then new with the same id.
    RemoveLabel {
        /// The cell that it is in.
        cell: CellId,
        /// Its id.
        id: LabelId,
        /// The label.
        label: Label,
    },
}

impl Change {
    fn inverse(self) -> Change {
        use Change::*;
        match self {
            InsertCell(id, c) => RemoveCell(id, c),
            RemoveCell(id, c) => InsertCell(id, c),
            RenameCell { cell, from, to } => RenameCell {
                cell,
                from: to,
                to: from,
            },
            SetGenerated { cell, from, to } => SetGenerated {
                cell,
                from: to,
                to: from,
            },
            SetSchematic { cell, from, to } => SetSchematic {
                cell,
                from: to,
                to: from,
            },
            InsertShape {
                cell,
                id,
                layer,
                shape,
            } => RemoveShape {
                cell,
                id,
                layer,
                shape,
            },
            RemoveShape {
                cell,
                id,
                layer,
                shape,
            } => InsertShape {
                cell,
                id,
                layer,
                shape,
            },
            InsertInstance { cell, id, inst } => RemoveInstance { cell, id, inst },
            RemoveInstance { cell, id, inst } => InsertInstance { cell, id, inst },
            InsertLabel { cell, id, label } => RemoveLabel { cell, id, label },
            RemoveLabel { cell, id, label } => InsertLabel { cell, id, label },
        }
    }

    /// Applies a change that has already been validated. Changes are only
    /// replayed in the exact order they were recorded, so the targets exist.
    fn apply(&self, lib: &mut Library) {
        use Change::*;
        const GONE: &str = "recorded change refers to a cell that exists";
        match self {
            InsertCell(id, c) => lib.insert_cell(*id, (**c).clone()),
            RemoveCell(id, _) => {
                lib.remove_cell(*id);
            }
            RenameCell { cell, to, .. } => lib.cell_mut(*cell).expect(GONE).set_name(to.clone()),
            SetGenerated { cell, to, .. } => {
                lib.cell_mut(*cell).expect(GONE).set_generated(to.clone());
            }
            SetSchematic { cell, to, .. } => {
                let cell = lib.cell_mut(*cell).expect(GONE);
                cell.set_schematic((**to).clone());
            }
            InsertShape {
                cell,
                id,
                layer,
                shape,
            } => lib
                .cell_mut(*cell)
                .expect(GONE)
                .insert_shape(*id, *layer, shape.clone()),
            RemoveShape { cell, id, .. } => {
                lib.cell_mut(*cell).expect(GONE).remove_shape(*id);
            }
            InsertInstance { cell, id, inst } => lib
                .cell_mut(*cell)
                .expect(GONE)
                .insert_instance(*id, inst.clone()),
            RemoveInstance { cell, id, .. } => {
                lib.cell_mut(*cell).expect(GONE).remove_instance(*id);
            }
            InsertLabel { cell, id, label } => lib
                .cell_mut(*cell)
                .expect(GONE)
                .insert_label(*id, label.clone()),
            RemoveLabel { cell, id, .. } => {
                lib.cell_mut(*cell).expect(GONE).remove_label(*id);
            }
        }
    }
}

#[derive(Debug, Clone)]
struct Transaction {
    label: String,
    changes: Vec<Change>,
}

/// A library plus its undo/redo history.
#[derive(Debug, Clone)]
pub struct Document {
    lib: Library,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
}

impl Document {
    /// Wraps a library with an empty history.
    pub fn new(lib: Library) -> Self {
        Document {
            lib,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// The current state of the design.
    pub fn library(&self) -> &Library {
        &self.lib
    }

    /// Unwraps the library, discarding the history. File loaders build a
    /// design through an editor and then hand back just the library, so a
    /// freshly opened file starts with nothing to undo.
    pub fn into_library(self) -> Library {
        self.lib
    }

    /// Changes which technology the design is drawn for. The layers must have the
    /// same names in both. It isn't recorded in the history.
    pub fn set_technology(&mut self, technology: &str) {
        self.lib.set_technology(technology);
    }

    /// The id for a layer name, adding it if new. Not recorded in the history:
    /// an unused layer name is harmless.
    pub fn layer(&mut self, name: &str) -> LayerId {
        self.lib.layer(name)
    }

    /// Starts a transaction. `label` is what the user sees in "Undo …" menus,
    /// e.g. "Draw rectangle".
    pub fn edit(&mut self, label: impl Into<String>) -> Editor<'_> {
        Editor {
            doc: self,
            label: label.into(),
            changes: Vec::new(),
            committed: false,
        }
    }

    /// The steps that can be undone, oldest first: the label of each, and its
    /// changes.
    pub fn steps(&self) -> impl ExactSizeIterator<Item = (&str, &[Change])> {
        self.undo.iter().map(|t| (&*t.label, &t.changes[..]))
    }

    /// True if there is something to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// True if there is something to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Label of the transaction [`undo`](Self::undo) would revert.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|t| t.label.as_str())
    }

    /// Label of the transaction [`redo`](Self::redo) would reapply.
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|t| t.label.as_str())
    }

    /// Reverts the most recent transaction. Returns its label, or `None` if
    /// there was nothing to undo.
    pub fn undo(&mut self) -> Option<String> {
        let t = self.undo.pop()?;
        for c in t.changes.iter().rev() {
            c.clone().inverse().apply(&mut self.lib);
        }
        let label = t.label.clone();
        self.redo.push(t);
        Some(label)
    }

    /// Reapplies the most recently undone transaction. Returns its label, or
    /// `None` if there was nothing to redo.
    pub fn redo(&mut self) -> Option<String> {
        let t = self.redo.pop()?;
        for c in &t.changes {
            c.apply(&mut self.lib);
        }
        let label = t.label.clone();
        self.undo.push(t);
        Some(label)
    }
}

/// An open transaction. Each method applies its change immediately.
///
/// Call [`commit`](Self::commit) to keep the changes as one undoable step.
/// Dropping the editor without committing rolls every change back.
#[must_use = "an editor that is dropped without commit() rolls back its changes"]
pub struct Editor<'a> {
    doc: &'a mut Document,
    label: String,
    changes: Vec<Change>,
    committed: bool,
}

impl Editor<'_> {
    /// The design as it stands, including this transaction's changes so far.
    pub fn library(&self) -> &Library {
        &self.doc.lib
    }

    /// The id for a layer name, adding it if new.
    pub fn layer(&mut self, name: &str) -> LayerId {
        self.doc.lib.layer(name)
    }

    /// What has been changed so far.
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    fn record(&mut self, c: Change) {
        c.apply(&mut self.doc.lib);
        self.changes.push(c);
    }

    fn check_cell(&self, cell: CellId) -> Result<(), EditError> {
        self.doc
            .lib
            .cell(cell)
            .map(|_| ())
            .ok_or(EditError::NoSuchCell(cell))
    }

    fn check_name(&self, name: &str) -> Result<(), EditError> {
        if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(EditError::InvalidCellName(name.to_owned()));
        }
        if self.doc.lib.find_cell(name).is_some() {
            return Err(EditError::DuplicateCellName(name.to_owned()));
        }
        Ok(())
    }

    /// Creates an empty cell.
    pub fn create_cell(&mut self, name: &str) -> Result<CellId, EditError> {
        self.check_name(name)?;
        let id = self.doc.lib.alloc_cell_id();
        self.record(Change::InsertCell(id, Box::new(Cell::new(name.to_owned()))));
        Ok(id)
    }

    /// Deletes a cell and everything drawn in it. Refused while any other cell
    /// still contains an instance of it.
    pub fn delete_cell(&mut self, cell: CellId) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let used_by: Vec<CellId> = self
            .doc
            .lib
            .parents_of(cell)
            .into_iter()
            .filter(|&p| p != cell)
            .collect();
        if !used_by.is_empty() {
            return Err(EditError::CellInUse { cell, used_by });
        }
        let snapshot = self.doc.lib.cell(cell).expect("checked").clone();
        self.record(Change::RemoveCell(cell, Box::new(snapshot)));
        Ok(())
    }

    /// Renames a cell.
    pub fn rename_cell(&mut self, cell: CellId, name: &str) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let from = self.doc.lib.cell(cell).expect("checked").name().to_owned();
        if from == name {
            return Ok(());
        }
        self.check_name(name)?;
        self.record(Change::RenameCell {
            cell,
            from,
            to: name.to_owned(),
        });
        Ok(())
    }

    /// Gives a cell another drawing of its circuit, or takes it away. An empty
    /// one is the same as none.
    pub fn set_schematic(
        &mut self,
        cell: CellId,
        schematic: Option<Schematic>,
    ) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let to = schematic.filter(|s| !s.is_empty());
        if let Some(s) = &to {
            s.check()?;
            for used in s.cells() {
                self.check_cell(used)?;
                if self.doc.lib.contains_cell(used, cell) {
                    return Err(EditError::RecursiveInstance {
                        parent: cell,
                        child: used,
                    });
                }
            }
        }
        let current = self.doc.lib.cell(cell).expect("checked").schematic();
        let from = current.cloned();
        if from != to {
            self.record(Change::SetSchematic {
                cell,
                from: Box::new(from),
                to: Box::new(to),
            });
        }
        Ok(())
    }

    /// Records how a cell was made, or that it is drawn by hand from now on.
    pub fn set_generated(
        &mut self,
        cell: CellId,
        generated: Option<Generated>,
    ) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let current = self.doc.lib.cell(cell).expect("checked").generated();
        let from = current.cloned();
        if from != generated {
            self.record(Change::SetGenerated {
                cell,
                from,
                to: generated,
            });
        }
        Ok(())
    }

    /// Draws a shape on a layer in a cell.
    pub fn add_shape(
        &mut self,
        cell: CellId,
        layer: LayerId,
        shape: Shape,
    ) -> Result<ShapeId, EditError> {
        self.check_cell(cell)?;
        let id = self
            .doc
            .lib
            .cell_mut(cell)
            .expect("checked")
            .alloc_shape_id();
        self.record(Change::InsertShape {
            cell,
            id,
            layer,
            shape,
        });
        Ok(id)
    }

    /// Deletes a shape.
    pub fn remove_shape(&mut self, cell: CellId, id: ShapeId) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let (layer, shape) = self
            .doc
            .lib
            .cell(cell)
            .expect("checked")
            .shape(id)
            .map(|(l, s)| (l, s.clone()))
            .ok_or(EditError::NoSuchShape { cell, shape: id })?;
        self.record(Change::RemoveShape {
            cell,
            id,
            layer,
            shape,
        });
        Ok(())
    }

    /// Replaces a shape's geometry, keeping its id and layer.
    pub fn replace_shape(
        &mut self,
        cell: CellId,
        id: ShapeId,
        shape: Shape,
    ) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let layer = self
            .doc
            .lib
            .cell(cell)
            .expect("checked")
            .shape(id)
            .map(|(l, _)| l)
            .ok_or(EditError::NoSuchShape { cell, shape: id })?;
        self.remove_shape(cell, id)?;
        self.record(Change::InsertShape {
            cell,
            id,
            layer,
            shape,
        });
        Ok(())
    }

    /// Moves, rotates or mirrors a shape in place.
    pub fn transform_shape(
        &mut self,
        cell: CellId,
        id: ShapeId,
        t: &Transform,
    ) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let moved = self
            .doc
            .lib
            .cell(cell)
            .expect("checked")
            .shape(id)
            .map(|(_, s)| s.transformed(t))
            .ok_or(EditError::NoSuchShape { cell, shape: id })?;
        self.replace_shape(cell, id, moved)
    }

    /// Places an instance of `inst.cell` inside `cell`. Refused if it would
    /// make a cell contain itself.
    pub fn add_instance(&mut self, cell: CellId, inst: Instance) -> Result<InstanceId, EditError> {
        self.check_cell(cell)?;
        self.check_cell(inst.cell)?;
        if self.doc.lib.contains_cell(inst.cell, cell) {
            return Err(EditError::RecursiveInstance {
                parent: cell,
                child: inst.cell,
            });
        }
        let id = self
            .doc
            .lib
            .cell_mut(cell)
            .expect("checked")
            .alloc_instance_id();
        self.record(Change::InsertInstance { cell, id, inst });
        Ok(id)
    }

    /// Removes an instance.
    pub fn remove_instance(&mut self, cell: CellId, id: InstanceId) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let inst = self
            .doc
            .lib
            .cell(cell)
            .expect("checked")
            .instance(id)
            .cloned()
            .ok_or(EditError::NoSuchInstance { cell, instance: id })?;
        self.record(Change::RemoveInstance { cell, id, inst });
        Ok(())
    }

    /// Changes how an instance is placed, keeping its id: what `change` gives
    /// for it. The cell it shows can't be changed like this.
    pub fn change_instance(
        &mut self,
        cell: CellId,
        id: InstanceId,
        change: impl FnOnce(&Instance) -> Instance,
    ) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let old = self.doc.lib.cell(cell).expect("checked").instance(id);
        let old = old.ok_or(EditError::NoSuchInstance { cell, instance: id })?;
        let inst = Instance {
            cell: old.cell,
            ..change(old)
        };
        self.remove_instance(cell, id)?;
        self.record(Change::InsertInstance { cell, id, inst });
        Ok(())
    }

    /// Changes where an instance is placed, keeping its id.
    pub fn set_instance_transform(
        &mut self,
        cell: CellId,
        id: InstanceId,
        transform: Transform,
    ) -> Result<(), EditError> {
        self.change_instance(cell, id, |i| Instance {
            transform,
            ..i.clone()
        })
    }

    /// Makes an instance show another cell in the same place, keeping its id.
    /// Refused if it would make a cell contain itself.
    pub fn set_instance_cell(
        &mut self,
        cell: CellId,
        id: InstanceId,
        shows: CellId,
    ) -> Result<(), EditError> {
        self.check_cell(cell)?;
        self.check_cell(shows)?;
        if self.doc.lib.contains_cell(shows, cell) {
            return Err(EditError::RecursiveInstance {
                parent: cell,
                child: shows,
            });
        }
        let old = self.doc.lib.cell(cell).expect("checked").instance(id);
        let mut inst = old
            .cloned()
            .ok_or(EditError::NoSuchInstance { cell, instance: id })?;
        self.remove_instance(cell, id)?;
        inst.cell = shows;
        self.record(Change::InsertInstance { cell, id, inst });
        Ok(())
    }

    /// Writes a label in a cell. Refused if the text isn't
    /// [valid](Label::is_valid).
    pub fn add_label(&mut self, cell: CellId, label: Label) -> Result<LabelId, EditError> {
        self.check_cell(cell)?;
        if !Label::is_valid(&label.text) {
            return Err(EditError::InvalidLabel(label.text));
        }
        let id = self
            .doc
            .lib
            .cell_mut(cell)
            .expect("checked")
            .alloc_label_id();
        self.record(Change::InsertLabel { cell, id, label });
        Ok(id)
    }

    /// Removes a label.
    pub fn remove_label(&mut self, cell: CellId, id: LabelId) -> Result<(), EditError> {
        self.check_cell(cell)?;
        let label = self
            .doc
            .lib
            .cell(cell)
            .expect("checked")
            .label(id)
            .cloned()
            .ok_or(EditError::NoSuchLabel { cell, label: id })?;
        self.record(Change::RemoveLabel { cell, id, label });
        Ok(())
    }

    /// Changes a label, keeping its id.
    pub fn replace_label(
        &mut self,
        cell: CellId,
        id: LabelId,
        label: Label,
    ) -> Result<(), EditError> {
        if !Label::is_valid(&label.text) {
            return Err(EditError::InvalidLabel(label.text));
        }
        self.remove_label(cell, id)?;
        self.record(Change::InsertLabel { cell, id, label });
        Ok(())
    }

    /// Keeps the changes as one undoable step. A transaction with no changes
    /// leaves the history untouched. Committing clears the redo history.
    pub fn commit(mut self) {
        self.committed = true;
        if self.changes.is_empty() {
            return;
        }
        let t = Transaction {
            label: std::mem::take(&mut self.label),
            changes: std::mem::take(&mut self.changes),
        };
        self.doc.undo.push(t);
        self.doc.redo.clear();
    }

    /// Discards every change made in this transaction.
    pub fn rollback(self) {
        // Dropping does the work.
    }
}

impl Drop for Editor<'_> {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        for c in self.changes.drain(..).rev() {
            c.inverse().apply(&mut self.doc.lib);
        }
    }
}
