// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{CellId, InstanceId, Label, LabelId, LayerId, Shape, ShapeId};
use iclp_geom::{Rect, Transform};
use rstar::{AABB, RTree, RTreeObject};
use std::collections::BTreeMap;

/// A placement of one cell inside another.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Instance {
    /// The cell being placed (the *master*).
    pub cell: CellId,
    /// Where and how it is placed in the parent.
    pub transform: Transform,
    /// Optional instance name, e.g. `"U1"`.
    pub name: Option<String>,
}

impl Instance {
    /// An unnamed instance of `cell` placed with `transform`.
    pub fn new(cell: CellId, transform: Transform) -> Self {
        Instance {
            cell,
            transform,
            name: None,
        }
    }
}

/// How a cell was made, if a generator drew it instead of a person: enough to
/// make it again with something changed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Generated {
    /// The generator's name, e.g. `transistor`.
    pub generator: String,
    /// Goes up when the generator starts to draw something else for the same
    /// parameters.
    pub version: u32,
    /// What it was asked for, by name.
    pub params: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
struct IndexEntry {
    id: ShapeId,
    bbox: Rect,
}

impl RTreeObject for IndexEntry {
    type Envelope = AABB<[i64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        aabb(&self.bbox)
    }
}

pub(crate) fn aabb(r: &Rect) -> AABB<[i64; 2]> {
    AABB::from_corners([r.x0, r.y0], [r.x1, r.y1])
}

/// A named piece of layout: shapes on layers plus instances of other cells.
///
/// Read-only from outside the crate. Change it through an [`Editor`](crate::Editor).
#[derive(Debug, Clone)]
pub struct Cell {
    name: String,
    shapes: BTreeMap<ShapeId, (LayerId, Shape)>,
    index: BTreeMap<LayerId, RTree<IndexEntry>>,
    instances: BTreeMap<InstanceId, Instance>,
    labels: BTreeMap<LabelId, Label>,
    generated: Option<Generated>,
    next_shape: u64,
    next_instance: u64,
    next_label: u64,
}

impl Cell {
    pub(crate) fn new(name: String) -> Self {
        Cell {
            name,
            shapes: BTreeMap::new(),
            index: BTreeMap::new(),
            instances: BTreeMap::new(),
            labels: BTreeMap::new(),
            generated: None,
            next_shape: 0,
            next_instance: 0,
            next_label: 0,
        }
    }

    /// The cell's name, unique within its library.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How the cell was made, if a generator drew it.
    pub fn generated(&self) -> Option<&Generated> {
        self.generated.as_ref()
    }

    /// Number of shapes drawn directly in this cell (not counting instances).
    pub fn shape_count(&self) -> usize {
        self.shapes.len()
    }

    /// A shape by id, with its layer.
    pub fn shape(&self, id: ShapeId) -> Option<(LayerId, &Shape)> {
        self.shapes.get(&id).map(|(l, s)| (*l, s))
    }

    /// All shapes drawn directly in this cell.
    pub fn shapes(&self) -> impl Iterator<Item = (ShapeId, LayerId, &Shape)> {
        self.shapes.iter().map(|(id, (l, s))| (*id, *l, s))
    }

    /// Shapes on `layer` whose bounding box touches `area` (including touching
    /// edges). Uses the spatial index, so cost depends on the number of nearby
    /// shapes, not the size of the cell.
    pub fn shapes_touching(
        &self,
        layer: LayerId,
        area: Rect,
    ) -> impl Iterator<Item = (ShapeId, &Shape)> {
        self.index
            .get(&layer)
            .into_iter()
            .flat_map(move |tree| tree.locate_in_envelope_intersecting(aabb(&area)))
            .map(|e| (e.id, &self.shapes[&e.id].1))
    }

    /// Layers that have at least one shape in this cell.
    pub fn layers(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.index
            .iter()
            .filter(|(_, t)| t.size() > 0)
            .map(|(l, _)| *l)
    }

    /// An instance by id.
    pub fn instance(&self, id: InstanceId) -> Option<&Instance> {
        self.instances.get(&id)
    }

    /// All instances placed directly in this cell.
    pub fn instances(&self) -> impl Iterator<Item = (InstanceId, &Instance)> {
        self.instances.iter().map(|(id, i)| (*id, i))
    }

    /// A label by id.
    pub fn label(&self, id: LabelId) -> Option<&Label> {
        self.labels.get(&id)
    }

    /// All labels written directly in this cell.
    pub fn labels(&self) -> impl Iterator<Item = (LabelId, &Label)> {
        self.labels.iter().map(|(id, l)| (*id, l))
    }

    /// Bounding box of this cell's own shapes, ignoring instances.
    pub fn local_bbox(&self) -> Option<Rect> {
        self.shapes
            .values()
            .map(|(_, s)| s.bbox())
            .reduce(|a, b| a.union_bbox(&b))
    }

    // ---- crate-internal mutation, used only by reversible edits ----

    pub(crate) fn alloc_shape_id(&mut self) -> ShapeId {
        let id = ShapeId(self.next_shape);
        self.next_shape += 1;
        id
    }

    pub(crate) fn alloc_instance_id(&mut self) -> InstanceId {
        let id = InstanceId(self.next_instance);
        self.next_instance += 1;
        id
    }

    pub(crate) fn alloc_label_id(&mut self) -> LabelId {
        let id = LabelId(self.next_label);
        self.next_label += 1;
        id
    }

    pub(crate) fn insert_label(&mut self, id: LabelId, label: Label) {
        self.next_label = self.next_label.max(id.0 + 1);
        self.labels.insert(id, label);
    }

    pub(crate) fn remove_label(&mut self, id: LabelId) -> Option<Label> {
        self.labels.remove(&id)
    }

    pub(crate) fn set_generated(&mut self, generated: Option<Generated>) {
        self.generated = generated;
    }

    pub(crate) fn set_name(&mut self, name: String) {
        self.name = name;
    }

    pub(crate) fn insert_shape(&mut self, id: ShapeId, layer: LayerId, shape: Shape) {
        self.index.entry(layer).or_default().insert(IndexEntry {
            id,
            bbox: shape.bbox(),
        });
        self.next_shape = self.next_shape.max(id.0 + 1);
        self.shapes.insert(id, (layer, shape));
    }

    pub(crate) fn remove_shape(&mut self, id: ShapeId) -> Option<(LayerId, Shape)> {
        let (layer, shape) = self.shapes.remove(&id)?;
        let entry = IndexEntry {
            id,
            bbox: shape.bbox(),
        };
        if let Some(tree) = self.index.get_mut(&layer) {
            tree.remove(&entry);
        }
        Some((layer, shape))
    }

    pub(crate) fn insert_instance(&mut self, id: InstanceId, inst: Instance) {
        self.next_instance = self.next_instance.max(id.0 + 1);
        self.instances.insert(id, inst);
    }

    pub(crate) fn remove_instance(&mut self, id: InstanceId) -> Option<Instance> {
        self.instances.remove(&id)
    }
}
