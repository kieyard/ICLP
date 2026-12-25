// SPDX-License-Identifier: GPL-2.0-or-later
use crate::cell::Cell;
use crate::{CellId, InstanceId, LayerId, Shape, ShapeId};
use iclp_geom::{Rect, Region, Transform};
use std::collections::{BTreeMap, HashMap};

/// A collection of cells sharing one layer table and unit.
#[derive(Debug, Clone)]
pub struct Library {
    name: String,
    dbu_per_micron: u32,
    technology: Option<String>,
    layers: Vec<String>,
    cells: BTreeMap<CellId, Cell>,
    next_cell: u32,
}

/// A shape found by a hierarchical query, already transformed into the
/// coordinates of the cell that was queried.
#[derive(Debug, Clone, PartialEq)]
pub struct FlatShape {
    /// The shape, in the queried cell's coordinates.
    pub shape: Shape,
    /// The cell the shape is actually drawn in.
    pub cell: CellId,
    /// The shape's id within that cell.
    pub id: ShapeId,
    /// The instances passed through to reach it, outermost first, each with the
    /// number of the copy if it is an array. Empty for shapes drawn directly in
    /// the queried cell.
    pub path: Vec<(InstanceId, usize)>,
}

/// Returned when a region is requested for layout containing diagonal edges,
/// which the region engine does not support yet.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("shape {shape:?} in cell {cell:?} has diagonal edges, which are not supported yet")]
pub struct NonManhattanShape {
    /// Cell containing the shape.
    pub cell: CellId,
    /// The offending shape.
    pub shape: ShapeId,
}

impl Library {
    /// Creates an empty library. `dbu_per_micron` is the number of database
    /// units in one micrometre (1000 means 1 DBU = 1 nm).
    pub fn new(name: impl Into<String>, dbu_per_micron: u32) -> Self {
        Library {
            name: name.into(),
            dbu_per_micron,
            technology: None,
            layers: Vec::new(),
            cells: BTreeMap::new(),
            next_cell: 0,
        }
    }

    /// Records which technology the design is drawn for, e.g. `"iclp-edu"`.
    /// Used when the library is created or loaded; it is not an undoable edit.
    pub fn with_technology(mut self, technology: impl Into<String>) -> Self {
        self.technology = Some(technology.into());
        self
    }

    /// Changes which technology the design is drawn for.
    pub(crate) fn set_technology(&mut self, technology: &str) {
        self.technology = Some(technology.to_owned());
    }

    /// The library name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The name of the technology the design is drawn for, if known.
    pub fn technology(&self) -> Option<&str> {
        self.technology.as_deref()
    }

    /// All layer names, in the order they were first used.
    pub fn layer_names(&self) -> impl Iterator<Item = (LayerId, &str)> {
        self.layers
            .iter()
            .enumerate()
            .map(|(i, n)| (LayerId(i as u16), n.as_str()))
    }

    /// Database units per micrometre.
    pub fn dbu_per_micron(&self) -> u32 {
        self.dbu_per_micron
    }

    /// The id for a layer name, adding it to the layer table if new.
    pub fn layer(&mut self, name: &str) -> LayerId {
        if let Some(id) = self.find_layer(name) {
            return id;
        }
        let id = u16::try_from(self.layers.len()).expect("more than 65536 layers");
        self.layers.push(name.to_owned());
        LayerId(id)
    }

    /// The id for an existing layer name.
    pub fn find_layer(&self, name: &str) -> Option<LayerId> {
        self.layers
            .iter()
            .position(|l| l == name)
            .map(|i| LayerId(i as u16))
    }

    /// The name of a layer.
    pub fn layer_name(&self, id: LayerId) -> Option<&str> {
        self.layers.get(usize::from(id.0)).map(String::as_str)
    }

    /// A cell by id.
    pub fn cell(&self, id: CellId) -> Option<&Cell> {
        self.cells.get(&id)
    }

    /// A cell by name.
    pub fn find_cell(&self, name: &str) -> Option<CellId> {
        self.cells
            .iter()
            .find(|(_, c)| c.name() == name)
            .map(|(id, _)| *id)
    }

    /// All cells.
    pub fn cells(&self) -> impl Iterator<Item = (CellId, &Cell)> {
        self.cells.iter().map(|(id, c)| (*id, c))
    }

    /// Cells that no other uses, in its layout or its schematic: the roots of
    /// the hierarchy.
    pub fn top_cells(&self) -> Vec<CellId> {
        let used: std::collections::HashSet<CellId> =
            self.cells.values().flat_map(Cell::uses).collect();
        self.cells
            .keys()
            .filter(|id| !used.contains(id))
            .copied()
            .collect()
    }

    /// Cells that directly use `cell`, in their layout or their schematic.
    pub fn parents_of(&self, cell: CellId) -> Vec<CellId> {
        self.cells
            .iter()
            .filter(|(_, c)| c.uses().any(|u| u == cell))
            .map(|(id, _)| *id)
            .collect()
    }

    /// True if `ancestor` is `cell` or contains it anywhere in its hierarchy.
    pub fn contains_cell(&self, ancestor: CellId, cell: CellId) -> bool {
        if ancestor == cell {
            return true;
        }
        let mut stack = vec![ancestor];
        let mut seen = std::collections::HashSet::new();
        while let Some(c) = stack.pop() {
            if !seen.insert(c) {
                continue;
            }
            for used in self.cells.get(&c).into_iter().flat_map(Cell::uses) {
                if used == cell {
                    return true;
                }
                stack.push(used);
            }
        }
        false
    }

    /// Bounding box of a cell including everything inside its instances.
    pub fn bbox(&self, cell: CellId) -> Option<Rect> {
        self.bbox_cached(cell, &mut HashMap::new())
    }

    fn bbox_cached(&self, id: CellId, cache: &mut HashMap<CellId, Option<Rect>>) -> Option<Rect> {
        if let Some(b) = cache.get(&id) {
            return *b;
        }
        let cell = self.cells.get(&id)?;
        let mut bbox = cell.local_bbox();
        for (_, inst) in cell.instances() {
            if let Some(child) = self.bbox_cached(inst.cell, cache) {
                let placed = inst.area(&child);
                bbox = Some(bbox.map_or(placed, |b| b.union_bbox(&placed)));
            }
        }
        cache.insert(id, bbox);
        bbox
    }

    /// Every shape on `layer` touching `area`, anywhere in the hierarchy below
    /// `top`, transformed into `top`'s coordinates.
    pub fn query(&self, top: CellId, layer: LayerId, area: Rect) -> Vec<FlatShape> {
        self.query_open(top, layer, area, &|_| true)
    }

    /// Like [`query`](Self::query), but leaves out what is inside placed cells
    /// for which `open` returns false.
    pub fn query_open(
        &self,
        top: CellId,
        layer: LayerId,
        area: Rect,
        open: &dyn Fn(CellId) -> bool,
    ) -> Vec<FlatShape> {
        let mut out = Vec::new();
        let mut cache = HashMap::new();
        let mut path = Vec::new();
        self.query_rec(
            top,
            &Transform::IDENTITY,
            layer,
            area,
            open,
            &mut path,
            &mut cache,
            &mut out,
        );
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn query_rec(
        &self,
        id: CellId,
        t: &Transform,
        layer: LayerId,
        area: Rect,
        open: &dyn Fn(CellId) -> bool,
        path: &mut Vec<(InstanceId, usize)>,
        cache: &mut HashMap<CellId, Option<Rect>>,
        out: &mut Vec<FlatShape>,
    ) {
        let Some(cell) = self.cells.get(&id) else {
            return;
        };
        let local_area = t.inverse().apply_rect(&area);
        for (sid, shape) in cell.shapes_touching(layer, local_area) {
            out.push(FlatShape {
                shape: shape.transformed(t),
                cell: id,
                id: sid,
                path: path.clone(),
            });
        }
        for (iid, inst) in cell.instances() {
            if !open(inst.cell) {
                continue;
            }
            let Some(child_bbox) = self.bbox_cached(inst.cell, cache) else {
                continue;
            };
            for (copy, place) in inst.touching(&child_bbox, &local_area) {
                let placed = t.compose(&place);
                path.push((iid, copy));
                self.query_rec(inst.cell, &placed, layer, area, open, path, cache, out);
                path.pop();
            }
        }
    }

    /// All shapes on `layer` in the hierarchy below `top`, flattened and merged
    /// into one [`Region`] in `top`'s coordinates.
    pub fn region(&self, top: CellId, layer: LayerId) -> Result<Region, NonManhattanShape> {
        self.region_open(top, layer, &|_| true)
    }

    /// Like [`region`](Self::region), but leaves out what is inside placed
    /// cells for which `open` returns false.
    pub fn region_open(
        &self,
        top: CellId,
        layer: LayerId,
        open: &dyn Fn(CellId) -> bool,
    ) -> Result<Region, NonManhattanShape> {
        let Some(bbox) = self.bbox(top) else {
            return Ok(Region::new());
        };
        let mut rects = Vec::new();
        for f in self.query_open(top, layer, bbox, open) {
            let r = f.shape.to_region().ok_or(NonManhattanShape {
                cell: f.cell,
                shape: f.id,
            })?;
            rects.extend(r.rects());
        }
        Ok(Region::from_rects(rects))
    }

    /// Total number of shapes in the flattened hierarchy below `top`
    /// (each instance counts its master's shapes again).
    pub fn flat_shape_count(&self, top: CellId) -> u64 {
        fn rec(lib: &Library, id: CellId, cache: &mut HashMap<CellId, u64>) -> u64 {
            if let Some(n) = cache.get(&id) {
                return *n;
            }
            let Some(cell) = lib.cells.get(&id) else {
                return 0;
            };
            let n = cell.shape_count() as u64
                + cell
                    .instances()
                    .map(|(_, i)| i.count() as u64 * rec(lib, i.cell, cache))
                    .sum::<u64>();
            cache.insert(id, n);
            n
        }
        rec(self, top, &mut HashMap::new())
    }

    // ---- crate-internal mutation, used only by reversible edits ----

    pub(crate) fn alloc_cell_id(&mut self) -> CellId {
        let id = CellId(self.next_cell);
        self.next_cell += 1;
        id
    }

    pub(crate) fn cell_mut(&mut self, id: CellId) -> Option<&mut Cell> {
        self.cells.get_mut(&id)
    }

    pub(crate) fn insert_cell(&mut self, id: CellId, cell: Cell) {
        self.next_cell = self.next_cell.max(id.0 + 1);
        self.cells.insert(id, cell);
    }

    pub(crate) fn remove_cell(&mut self, id: CellId) -> Option<Cell> {
        self.cells.remove(&id)
    }
}
