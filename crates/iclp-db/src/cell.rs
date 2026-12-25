// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{CellId, InstanceId, Label, LabelId, LayerId, Schematic, Shape, ShapeId};
use iclp_geom::{Coord, Point, Rect, Transform};
use rstar::{AABB, RTree, RTreeObject};
use std::collections::BTreeMap;

/// Copies of a placed cell in columns and rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Array {
    /// How many there are next to each other.
    pub columns: u32,
    /// How many there are above each other.
    pub rows: u32,
    /// From one column to the next, and from one row to the next.
    pub pitch: Point,
}

impl Array {
    /// The most copies one array can have.
    pub const MOST: u64 = 1_000_000;

    /// `None` if that would be a single copy, none at all or more than
    /// [`MOST`](Self::MOST).
    pub fn new(columns: u32, rows: u32, pitch: Point) -> Option<Self> {
        let n = u64::from(columns) * u64::from(rows);
        (2..=Self::MOST).contains(&n).then_some(Array {
            columns,
            rows,
            pitch,
        })
    }

    /// How many copies there are.
    pub fn len(&self) -> usize {
        self.columns as usize * self.rows as usize
    }

    /// Never true.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// From the first copy to another one. They are counted along the rows.
    fn offset(&self, index: usize) -> Point {
        let columns = self.columns as usize;
        let (c, r) = ((index % columns) as Coord, (index / columns) as Coord);
        Point::new(c * self.pitch.x, r * self.pitch.y)
    }
}

/// The copies, of `n` that are `pitch` apart, for which `from..=to` reaches
/// `low..=high`. The first copy of it is given.
fn within(
    n: u32,
    pitch: Coord,
    (from, to): (Coord, Coord),
    (low, high): (Coord, Coord),
) -> std::ops::Range<u32> {
    if pitch == 0 {
        return if to >= low && from <= high {
            0..n
        } else {
            0..0
        };
    }
    // Rounded outwards, so nothing is missed.
    let (a, b) = (
        (low - to).div_euclid(pitch),
        (high - from).div_euclid(pitch),
    );
    let clamp = |v: Coord| v.clamp(0, Coord::from(n)) as u32;
    clamp(a.min(b) - 1)..clamp(a.max(b) + 2)
}

/// A placement of one cell inside another.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Instance {
    /// The cell being placed (the *master*).
    pub cell: CellId,
    /// Where and how it is placed in the parent.
    pub transform: Transform,
    /// Optional instance name, e.g. `"U1"`.
    pub name: Option<String>,
    /// Copies of it in columns and rows. `transform` is where the first one is.
    pub array: Option<Array>,
}

impl Instance {
    /// An unnamed instance of `cell` placed with `transform`.
    pub fn new(cell: CellId, transform: Transform) -> Self {
        Instance {
            cell,
            transform,
            name: None,
            array: None,
        }
    }

    /// How many times the cell is placed: more than once for an array.
    pub fn count(&self) -> usize {
        self.array.map_or(1, |a| a.len())
    }

    /// Where one of the copies is placed. The first is 0.
    pub fn place(&self, index: usize) -> Transform {
        let mut t = self.transform;
        if let Some(a) = self.array {
            t.offset = t.offset + a.offset(index);
        }
        t
    }

    /// Where every copy is placed.
    pub fn places(&self) -> impl Iterator<Item = Transform> + '_ {
        (0..self.count()).map(|i| self.place(i))
    }

    /// The area it takes up, given that of the cell.
    pub fn area(&self, cell: &Rect) -> Rect {
        let first = self.transform.apply_rect(cell);
        let last = self.place(self.count() - 1).apply_rect(cell);
        first.union_bbox(&last)
    }

    /// The copies that touch `area`, given the area of the cell: their numbers
    /// and where they are placed.
    pub fn touching(&self, cell: &Rect, area: &Rect) -> Vec<(usize, Transform)> {
        let one = self.transform.apply_rect(cell);
        let Some(a) = self.array else {
            let there = one.touches(area).then_some((0, self.transform));
            return there.into_iter().collect();
        };
        let columns = within(a.columns, a.pitch.x, (one.x0, one.x1), (area.x0, area.x1));
        let rows = within(a.rows, a.pitch.y, (one.y0, one.y1), (area.y0, area.y1));
        rows.flat_map(|r| columns.clone().map(move |c| (r as usize, c as usize)))
            .map(|(r, c)| r * a.columns as usize + c)
            .map(|i| (i, self.place(i)))
            .filter(|(_, t)| t.apply_rect(cell).touches(area))
            .collect()
    }

    /// The instance after moving, turning or mirroring everything around it.
    pub fn transformed(&self, t: &Transform) -> Instance {
        let mut out = self.clone();
        out.transform = t.compose(&self.transform);
        if let Some(a) = self.array {
            let across = t.orient.apply(Point::new(a.pitch.x, 0));
            let up = t.orient.apply(Point::new(0, a.pitch.y));
            // A quarter turn makes rows of the columns.
            let sideways = t.orient.apply(Point::new(1, 0)).x == 0;
            let mut a = match sideways {
                false => Array {
                    pitch: across + up,
                    ..a
                },
                true => Array {
                    columns: a.rows,
                    rows: a.columns,
                    pitch: across + up,
                },
            };
            // Counted from the bottom left, whichever way round it was.
            if a.pitch.x < 0 {
                out.transform.offset.x += Coord::from(a.columns - 1) * a.pitch.x;
                a.pitch.x = -a.pitch.x;
            }
            if a.pitch.y < 0 {
                out.transform.offset.y += Coord::from(a.rows - 1) * a.pitch.y;
                a.pitch.y = -a.pitch.y;
            }
            out.array = Some(a);
        }
        out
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
    schematic: Option<Schematic>,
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
            schematic: None,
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

    /// The drawing of its circuit, if it has one.
    pub fn schematic(&self) -> Option<&Schematic> {
        self.schematic.as_ref()
    }

    /// The cells that this one needs: those placed in its layout and those in
    /// its schematic. One can come up more than once.
    pub fn uses(&self) -> impl Iterator<Item = CellId> + '_ {
        let drawn = self.schematic.iter().flat_map(Schematic::cells);
        self.instances().map(|(_, i)| i.cell).chain(drawn)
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

    pub(crate) fn set_schematic(&mut self, schematic: Option<Schematic>) {
        self.schematic = schematic;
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
