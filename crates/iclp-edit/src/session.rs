// SPDX-License-Identifier: GPL-2.0-or-later
use crate::pick::{item_bbox, shape_hits};
use crate::{Grid, Item, Selection, pick, pick_in_rect};
use iclp_db::{
    Array, Cell, CellId, Document, EditError, Editor, Generated, Instance, InstanceId, Label,
    LabelId, LayerId, Library, Schematic, Shape, Symbol,
};
use iclp_geom::{Coord, Orientation, Path, PathEnd, Point, Polygon, Rect, Transform};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// The editing tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Click to select, shift-click to add or remove, drag a selected item
    /// to move the selection, drag anywhere else to select everything
    /// inside a box.
    #[default]
    Select,
    /// Drag (or click twice) to draw a rectangle on the active layer.
    Box,
    /// Click each corner of a shape in turn, then the first one again. Edges
    /// are level or upright.
    Polygon,
    /// Click where a wire starts and each place it turns, and click twice where
    /// it ends. See [`EditSession::set_wire_width`].
    Wire,
    /// Drag anywhere to move the selection (or the item under the pointer
    /// if nothing is selected).
    Move,
    /// Click a wire to name it, or a label to change it. The app asks for the
    /// name: see [`EditSession::take_label_request`].
    Label,
    /// Click a wire to light up everything joined to it. The app does that: see
    /// [`EditSession::take_net_request`].
    Net,
    /// Click a wire to change or explain its level in a simulation. The app
    /// gets the clicks in the same way as for `Net`.
    Probe,
    /// Click to place a part made by a generator, which follows the pointer.
    /// See [`EditSession::set_stamp`] and [`EditSession::set_cell_stamp`].
    Place,
    /// Drag a line to see the layout from the side, or click to cut right
    /// across it. The app does that: see [`EditSession::take_cut_request`].
    Slice,
}

/// A way to turn the selection round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// A quarter turn, anticlockwise.
    Left,
    /// Swap left and right.
    MirrorX,
    /// Swap top and bottom.
    MirrorY,
}

impl Turn {
    /// The orientation of something that was turned once.
    pub fn orientation(self) -> Orientation {
        match self {
            Turn::Left => Orientation::R90,
            Turn::MirrorX => Orientation::MY,
            Turn::MirrorY => Orientation::MX,
        }
    }
}

/// A cut asked for with the slice tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutRequest {
    /// Where the drag started.
    pub from: Point,
    /// Where it ended: the same place, for a click.
    pub to: Point,
    /// Whether Shift was held, which makes a click cut upright.
    pub shift: bool,
}

/// A part made by a generator, ready to be placed as a cell of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    /// What to call the cell. A number is added if the name is taken.
    pub name: String,
    /// How it was made. Parts made the same way share one cell.
    pub generated: Generated,
    /// The shapes, by layer name, around the point where it is placed.
    pub shapes: Vec<(String, Rect)>,
}

impl Stamp {
    /// The cell that holds the part: one that was made the same way, or a new
    /// one.
    pub fn cell(&self, ed: &mut Editor<'_>) -> Result<CellId, EditError> {
        let lib = ed.library();
        let same = |c: &Cell| c.generated() == Some(&self.generated);
        if let Some((id, _)) = lib.cells().find(|(_, c)| same(c)) {
            return Ok(id);
        }
        let numbered = (2..).map(|n| format!("{}_{n}", self.name));
        let name = std::iter::once(self.name.clone())
            .chain(numbered)
            .find(|n| lib.find_cell(n).is_none())
            .expect("there is always another number");
        let id = ed.create_cell(&name)?;
        ed.set_generated(id, Some(self.generated.clone()))?;
        for (layer, rect) in &self.shapes {
            let layer = ed.layer(layer);
            ed.add_shape(id, layer, Shape::Rect(*rect))?;
        }
        Ok(id)
    }
}

/// A cell to place, from this design or another one.
#[derive(Debug, Clone)]
pub struct Copied {
    /// The design it comes from, or `None` for this one.
    pub from: Option<Arc<Library>>,
    /// The cell.
    pub cell: CellId,
}

impl PartialEq for Copied {
    fn eq(&self, other: &Self) -> bool {
        let same = match (&self.from, &other.from) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same && self.cell == other.cell
    }
}

/// What the `Place` tool puts down.
#[derive(Debug, Clone, PartialEq)]
enum Placing {
    Part(Stamp),
    /// A cell, with the state of the design that its outline was made from, and
    /// the grid that its handle is on.
    Cell(Copied, (u64, Coord)),
}

/// An outline with more shapes than this shows only how big the cell is.
const GHOSTS: u64 = 2000;

/// Where the user clicked with the label tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelRequest {
    /// Where the label goes.
    pub at: Point,
    /// The label that was clicked, if there was one.
    pub existing: Option<LabelId>,
}

/// What the pointer did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    /// Primary button pressed.
    Down,
    /// Pointer moved (button held or not).
    Move,
    /// Primary button released.
    Up,
}

/// Keyboard modifiers held during a pointer event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    /// Shift: add to or toggle the selection instead of replacing it.
    pub shift: bool,
}

impl Modifiers {
    /// No modifiers.
    pub const NONE: Modifiers = Modifiers { shift: false };
    /// Shift held.
    pub const SHIFT: Modifiers = Modifiers { shift: true };
}

/// Temporary things the canvas should draw on top of the layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlay {
    /// The box being dragged out by the select tool.
    RubberBand(Rect),
    /// The rectangle the box tool will create, on its layer.
    Ghost {
        /// Layer the rectangle will be drawn on.
        layer: LayerId,
        /// The rectangle.
        rect: Rect,
    },
    /// The selected items are being dragged: draw them shifted by `offset`.
    Moving {
        /// The items being moved.
        items: Vec<Item>,
        /// How far they will move, in database units.
        offset: Point,
    },
    /// What the polygon or wire tool has drawn so far.
    Trace {
        /// Layer it will be drawn on.
        layer: LayerId,
        /// The corners, the last of them under the pointer.
        points: Vec<Point>,
        /// What finishing here would draw, if that works.
        shape: Option<Shape>,
    },
    /// Where the next point will land (the snapped cursor).
    Cursor(Point),
    /// The line being dragged with the slice tool.
    Cut(Point, Point),
}

#[derive(Debug, Clone)]
enum State {
    Idle,
    /// Select tool: button down, not yet known whether it is a click or a drag.
    Pressing {
        start: [f64; 2],
        hit: Option<Item>,
        shift: bool,
    },
    RubberBand {
        start: Point,
        current: Point,
        shift: bool,
    },
    Moving {
        items: Vec<Item>,
        start: Point,
        current: Point,
    },
    /// Slice tool, button held. `dragged` once it has clearly moved.
    Slicing {
        start: Point,
        current: Point,
        dragged: bool,
    },
    /// Box tool, button held.
    BoxDrag {
        anchor: Point,
        current: Point,
    },
    /// Polygon and wire tools, after the first click.
    Tracing {
        points: Vec<Point>,
        current: Point,
        /// Where the pointer was last pressed or released.
        clicked: Option<Point>,
    },
    /// Box tool, after a click without dragging: the next click finishes.
    BoxSecondClick {
        anchor: Point,
        current: Point,
    },
}

/// One level down into a placed cell.
#[derive(Debug, Clone, Copy)]
struct Step {
    parent: CellId,
    instance: InstanceId,
    /// Which copy, if it is an array.
    copy: usize,
    /// How it was placed when it was opened.
    transform: Transform,
}

/// An open design being edited: the document with its undo history, the
/// cell being edited, the active layer, the selection, the grid and the
/// current tool.
///
/// The app feeds it pointer events in world coordinates (see
/// [`Viewport::to_world`](crate::Viewport::to_world)) and draws the layout
/// plus [`overlays`](Self::overlays).
#[derive(Debug)]
pub struct EditSession {
    doc: Document,
    cell: CellId,
    /// The placed cells that were opened to get to `cell`, outermost first.
    path: Vec<Step>,
    /// From the old coordinates to the new ones, after going into or out of a
    /// placed cell.
    view_change: Option<Transform>,
    layer: LayerId,
    selection: Selection,
    grid: Grid,
    tool: Tool,
    state: State,
    pick_tolerance: Coord,
    hidden: BTreeSet<LayerId>,
    revision: u64,
    message: Option<String>,
    cursor: Option<Point>,
    /// Where the last click landed and which of the candidates it picked,
    /// so clicking again in the same place picks the next one down.
    last_click: Option<(Point, usize)>,
    label_request: Option<LabelRequest>,
    net_request: Option<Point>,
    cut_request: Option<CutRequest>,
    stamp: Option<Placing>,
    /// The point of a placed cell that follows the pointer.
    handle: Point,
    /// The shapes of the stamp, on the design's own layers.
    ghost: Vec<(LayerId, Rect)>,
    /// Which way round the stamp is placed.
    stamp_turn: Orientation,
    /// Outlines whose corners the Box tool sticks to, and from how far away.
    guides: Vec<Rect>,
    guide_reach: Coord,
    wire_width: Coord,
}

impl EditSession {
    /// Starts editing `lib`. The first top cell is edited; a library with no
    /// cells gets an empty cell named `top`. The undo history starts empty.
    pub fn open(lib: Library, active_layer: &str) -> Self {
        let mut doc = Document::new(lib);
        if doc.library().top_cells().is_empty() {
            let mut ed = doc.edit("Create top cell");
            ed.create_cell("top")
                .expect("an empty library has no cell named top");
            ed.commit();
            doc = Document::new(doc.into_library());
        }
        let cell = doc.library().top_cells()[0];
        let layer = doc.layer(active_layer);
        EditSession {
            doc,
            cell,
            path: Vec::new(),
            view_change: None,
            layer,
            selection: Selection::new(),
            grid: Grid::new(100),
            tool: Tool::Select,
            state: State::Idle,
            pick_tolerance: 1,
            hidden: BTreeSet::new(),
            revision: 0,
            message: None,
            cursor: None,
            last_click: None,
            label_request: None,
            net_request: None,
            cut_request: None,
            stamp: None,
            guides: Vec::new(),
            guide_reach: 0,
            handle: Point::ORIGIN,
            ghost: Vec::new(),
            stamp_turn: Orientation::R0,
            wire_width: 200,
        }
    }

    // ------------------------------------------------------------ queries

    /// The design as it is now.
    pub fn library(&self) -> &Library {
        self.doc.library()
    }

    /// The document, including its undo history.
    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// The cell being edited.
    pub fn cell(&self) -> CellId {
        self.cell
    }

    /// The layer new shapes are drawn on.
    pub fn active_layer(&self) -> LayerId {
        self.layer
    }

    /// The selected items.
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// The current tool.
    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// The drawing grid.
    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    /// Changes the grid (pitch or snapping).
    pub fn grid_mut(&mut self) -> &mut Grid {
        &mut self.grid
    }

    /// Increases whenever the design changes (edits, undo, redo), so a
    /// renderer can tell when its cached drawing is out of date.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// A short, friendly note about the last thing that happened, for the
    /// status bar, e.g. "Drew a rectangle on metal1".
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Shows a note in the status bar.
    pub fn say(&mut self, message: &str) {
        self.message = Some(message.to_owned());
    }

    /// True if the layer is hidden. Hidden layers cannot be selected.
    pub fn is_hidden(&self, layer: LayerId) -> bool {
        self.hidden.contains(&layer)
    }

    /// The bounding box of the cell being edited, for zoom-to-fit.
    pub fn extent(&self) -> Option<Rect> {
        self.library().bbox(self.cell)
    }

    /// The bounding box of one item of the edited cell, for highlighting it.
    /// `None` if the item no longer exists.
    pub fn item_bbox(&self, item: Item) -> Option<Rect> {
        item_bbox(self.library(), self.cell, item)
    }

    /// The bounding box of the selection.
    pub fn selection_bbox(&self) -> Option<Rect> {
        self.selection
            .iter()
            .filter_map(|i| item_bbox(self.library(), self.cell, i))
            .reduce(|a, b| a.union_bbox(&b))
    }

    // ----------------------------------------------------------- settings

    /// Switches tool, abandoning anything half-done with the old one.
    pub fn set_tool(&mut self, tool: Tool) {
        self.state = State::Idle;
        self.label_request = None;
        self.net_request = None;
        self.tool = tool;
    }

    /// Sets the layer new shapes are drawn on, adding it to the library's
    /// layer table if needed.
    pub fn set_active_layer(&mut self, name: &str) {
        self.layer = self.doc.layer(name);
    }

    /// Edits another cell. The selection is cleared.
    pub fn set_cell(&mut self, cell: CellId) {
        if self.library().cell(cell).is_some() {
            self.cell = cell;
            self.path.clear();
            self.selection.clear();
            self.state = State::Idle;
        }
    }

    // ------------------------------------------------------- placed cells

    /// The placed cell that is selected, if one is and nothing else, and it can
    /// be opened with [`enter`](Self::enter). Generated parts can't, as they are
    /// changed by their numbers.
    pub fn selected_cell(&self) -> Option<InstanceId> {
        let Some(Item::Instance(id)) = self.selection.iter().next() else {
            return None;
        };
        let lib = self.library();
        let placed = lib.cell(self.cell)?.instance(id)?;
        let drawn = lib.cell(placed.cell)?.generated().is_none();
        (self.selection.len() == 1 && drawn).then_some(id)
    }

    /// Opens a placed cell, to edit it where it is. Every other place it is used
    /// changes as well.
    pub fn enter(&mut self, instance: InstanceId) -> bool {
        let lib = self.library();
        let placed = lib.cell(self.cell).and_then(|c| c.instance(instance));
        let Some(placed) = placed.cloned() else {
            return false;
        };
        let name = match lib.cell(placed.cell) {
            Some(c) if c.generated().is_none() => c.name().to_owned(),
            _ => {
                self.message = Some("Select a generated part to change its numbers instead".into());
                return false;
            }
        };
        // Of an array, the copy that was clicked.
        let area = self.library().bbox(placed.cell);
        let clicked = self.last_click.zip(area).and_then(|((p, _), area)| {
            let here = placed.touching(&area, &Rect::from_points(p, p));
            here.first().map(|(copy, _)| *copy)
        });
        let copy = clicked.unwrap_or(0);
        let transform = placed.place(copy);
        self.path.push(Step {
            parent: self.cell,
            instance,
            copy,
            transform,
        });
        self.cell = placed.cell;
        self.view_changed(transform.inverse());
        self.message = Some(format!("Editing {name}"));
        true
    }

    /// Goes back to the cell that this one was opened from, and selects it there.
    pub fn leave(&mut self) -> bool {
        let Some(step) = self.path.pop() else {
            return false;
        };
        self.cell = step.parent;
        self.view_changed(step.transform);
        let item = Item::Instance(step.instance);
        if self.exists(item) {
            self.selection.set([item]);
        }
        self.message = Some(self.describe_selection());
        true
    }

    fn view_changed(&mut self, by: Transform) {
        let before = self.view_change.unwrap_or(Transform::IDENTITY);
        self.view_change = Some(by.compose(&before));
        self.selection.clear();
        self.state = State::Idle;
        self.last_click = None;
        self.label_request = None;
        self.net_request = None;
        self.cut_request = None;
    }

    /// Where the old coordinates are in the new ones, once after going into or
    /// out of a placed cell, so that the view can stay where it was.
    pub fn take_view_change(&mut self) -> Option<Transform> {
        self.view_change.take()
    }

    /// The cells from the outermost one to the one being edited.
    pub fn open_cells(&self) -> Vec<CellId> {
        let parents = self.path.iter().map(|s| s.parent);
        parents.chain([self.cell]).collect()
    }

    /// How many times the cell being edited is placed.
    pub fn times_placed(&self) -> usize {
        let cells = self.library().cells();
        let all = cells.flat_map(|(_, c)| c.instances());
        let here = all.filter(|(_, i)| i.cell == self.cell);
        here.map(|(_, i)| i.count()).sum()
    }

    /// What is around the placed cell being edited, on one layer: everything else
    /// in the outermost cell that touches `area`, in this cell's coordinates.
    pub fn surroundings(&self, layer: LayerId, area: Rect) -> Vec<Shape> {
        let Some(outermost) = self.path.first() else {
            return Vec::new();
        };
        let lib = self.library();
        let mut place = Transform::IDENTITY;
        for s in &self.path {
            if let Some(i) = lib.cell(s.parent).and_then(|c| c.instance(s.instance)) {
                // The array may have become smaller.
                place = place.compose(&i.place(s.copy.min(i.count() - 1)));
            }
        }
        let back = place.inverse();
        let here: Vec<_> = self.path.iter().map(|s| (s.instance, s.copy)).collect();
        lib.query(outermost.parent, layer, place.apply_rect(&area))
            .into_iter()
            .filter(|f| !f.path.starts_with(&here))
            .map(|f| f.shape.transformed(&back))
            .collect()
    }

    /// Shows or hides a layer. Hiding a layer unselects its shapes.
    pub fn set_hidden(&mut self, layer: LayerId, hidden: bool) {
        if hidden {
            self.hidden.insert(layer);
            let cell = self.library().cell(self.cell);
            let on_layer: Vec<Item> = self
                .selection
                .iter()
                .filter(|item| match item {
                    Item::Shape(id) => cell
                        .and_then(|c| c.shape(*id))
                        .is_some_and(|(l, _)| l == layer),
                    Item::Instance(_) => false,
                    Item::Label(id) => cell
                        .and_then(|c| c.label(*id))
                        .is_some_and(|l| l.layer == layer),
                })
                .collect();
            for item in on_layer {
                self.selection.remove(item);
            }
        } else {
            self.hidden.remove(&layer);
        }
    }

    /// How close, in database units, the pointer must be to pick something.
    /// The app sets this from the zoom, e.g. 4 pixels' worth.
    pub fn set_pick_tolerance(&mut self, dbu: Coord) {
        self.pick_tolerance = dbu.max(1);
    }

    // ----------------------------------------------------------- commands

    /// Makes the design one for another technology with the same layers. Undo
    /// doesn't take it back.
    pub fn set_technology(&mut self, name: &str) {
        self.doc.set_technology(name);
        self.changed(format!("This design uses {name} now"));
    }

    /// Undoes the last edit. Returns its label. While drawing a polygon or a
    /// wire it takes back the last corner instead.
    pub fn undo(&mut self) -> Option<String> {
        if self.is_tracing() {
            // The last thing done was a corner.
            self.step_back();
            return None;
        }
        self.state = State::Idle;
        let label = self.doc.undo()?;
        self.after_history_change(format!("Undid: {label}"));
        Some(label)
    }

    /// Redoes the last undone edit. Returns its label.
    pub fn redo(&mut self) -> Option<String> {
        self.state = State::Idle;
        let label = self.doc.redo()?;
        self.after_history_change(format!("Redid: {label}"));
        Some(label)
    }

    fn after_history_change(&mut self, message: String) {
        // Go back out of a placed cell that is no longer there.
        let lib = self.doc.library();
        let next = |i: usize| self.path.get(i + 1).map_or(self.cell, |s| s.parent);
        let gone = self.path.iter().enumerate().position(|(i, s)| {
            let placed = lib.cell(s.parent).and_then(|c| c.instance(s.instance));
            placed.is_none_or(|p| p.cell != next(i))
        });
        if let Some(i) = gone {
            while self.path.len() > i {
                self.leave();
            }
        }
        if self.library().cell(self.cell).is_none() {
            // The edited cell was undone away; fall back to a top cell.
            if let Some(&top) = self.library().top_cells().first() {
                self.cell = top;
                self.path.clear();
            }
        }
        self.selection
            .retain_existing(self.doc.library(), self.cell);
        self.changed(message);
    }

    /// Selects everything in the cell on visible layers.
    pub fn select_all(&mut self) {
        let everything = Rect::new(
            Coord::MIN / 4,
            Coord::MIN / 4,
            Coord::MAX / 4,
            Coord::MAX / 4,
        );
        let items = pick_in_rect(self.library(), self.cell, everything, &|l| {
            !self.is_hidden(l)
        });
        self.selection.set(items);
    }

    /// Replaces everything in the cell with rectangles, given by layer name,
    /// as one undoable step. The Academy uses it to show a model answer.
    pub fn replace_all(&mut self, label: &str, shapes: &[(String, Rect)]) {
        let mut doc = Document::new(Library::new("new", self.library().dbu_per_micron()));
        let mut ed = doc.edit("draw");
        let Ok(cell) = ed.create_cell("new") else {
            return;
        };
        for (layer, rect) in shapes {
            let layer = ed.layer(layer);
            // Empty rectangles are left out.
            let _ = ed.add_shape(cell, layer, Shape::Rect(*rect));
        }
        ed.commit();
        self.replace_with(label, doc.library(), cell);
    }

    /// Replaces everything in the cell with what is in a cell of another
    /// design, as one undoable step. Cells placed in it are brought along,
    /// and take the place of cells that already have their names. The design's
    /// other cells come too, unless there are cells with their names.
    pub fn replace_with(&mut self, label: &str, from: &Library, source: CellId) {
        let cell = self.cell;
        let made = self.generated_cells();
        let mut ed = self.doc.edit(label);
        // The open cell always exists.
        let _ = ed.clear_cell(cell);
        copy_into(&mut ed, cell, from, source);
        for other in from.top_cells() {
            let name = from.cell(other).map(|c| c.name());
            let new = name.is_some_and(|n| ed.library().find_cell(n).is_none());
            if other != source && new {
                // If it can't be copied, it is only not there to be placed.
                let _ = ed.import(from, other);
            }
        }
        // Left in the file, they would look like designs of their own.
        ed.delete_unused(&made);
        ed.commit();
        self.selection.clear();
        self.changed(label.to_owned());
    }

    /// Changes the design as one undoable step, which `f` does. If it fails then
    /// nothing changes.
    pub fn edit(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut Editor<'_>) -> Result<(), EditError>,
    ) -> Result<(), EditError> {
        let mut ed = self.doc.edit(label);
        f(&mut ed)?;
        let same = ed.is_unchanged();
        ed.commit();
        if !same {
            self.after_history_change(label.to_owned());
        }
        Ok(())
    }

    /// Makes the design the same as another version of it, as one undoable step.
    /// Nothing happens if it is the same already.
    pub fn adopt(&mut self, label: &str, to: &Library) -> Result<(), EditError> {
        self.edit(label, |ed| ed.adopt(to))
    }

    /// Gives the cell another schematic, as one undoable step.
    pub fn set_schematic(&mut self, label: &str, to: Schematic) -> Result<(), EditError> {
        let mut ed = self.doc.edit(label);
        ed.set_schematic(self.cell, Some(to))?;
        ed.commit();
        self.changed(label.to_owned());
        Ok(())
    }

    /// Gives the cell a schematic whose last symbol is a cell that has just been
    /// placed. If that is of another design, it is copied into this one.
    pub fn place_symbol(
        &mut self,
        label: &str,
        mut to: Schematic,
        placed: &Copied,
    ) -> Result<(), EditError> {
        let mut ed = self.doc.edit(label);
        if let (Some(from), Some(part)) = (&placed.from, to.parts.last_mut())
            && let Symbol::Cell { cell, .. } = &mut part.symbol
        {
            *cell = ed.import(from, placed.cell)?;
        }
        ed.set_schematic(self.cell, Some(to))?;
        ed.commit();
        self.changed(label.to_owned());
        Ok(())
    }

    /// Places many parts and cells at once, as one undoable step.
    pub fn place_all(
        &mut self,
        label: &str,
        parts: &[(Stamp, Point)],
        cells: &[(CellId, Point)],
    ) -> Result<(), EditError> {
        let mut ed = self.doc.edit(label);
        let mut all = cells.to_vec();
        for (stamp, at) in parts {
            all.push((stamp.cell(&mut ed)?, *at));
        }
        for (cell, at) in all {
            let there = Transform::new(Orientation::R0, at);
            ed.add_instance(self.cell, Instance::new(cell, there))?;
        }
        ed.commit();
        self.selection.clear();
        self.changed(label.to_owned());
        Ok(())
    }

    /// Deletes the selected items as one undoable step.
    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            self.message = Some("Nothing is selected to delete".into());
            return;
        }
        let items: Vec<Item> = self.selection.iter().collect();
        let label = describe("Delete", items.len());
        let cell = self.cell;
        let made = self.generated_cells();
        let mut ed = self.doc.edit(label.clone());
        for item in items {
            // Items come from the selection, which only holds existing ids.
            let _ = match item {
                Item::Shape(id) => ed.remove_shape(cell, id),
                Item::Instance(id) => ed.remove_instance(cell, id),
                Item::Label(id) => ed.remove_label(cell, id),
            };
        }
        // Left in the file, they would look like designs of their own.
        ed.delete_unused(&made);
        ed.commit();
        self.selection.clear();
        self.changed(label);
    }

    // ----------------------------------------------------- generated parts

    /// Chooses a part for the `Place` tool to put down.
    pub fn set_stamp(&mut self, stamp: Option<Stamp>) {
        let stamp = stamp.map(Placing::Part);
        if self.stamp == stamp {
            return;
        }
        let shapes = match &stamp {
            Some(Placing::Part(s)) => &s.shapes[..],
            _ => &[],
        };
        self.ghost = shapes
            .iter()
            .map(|(l, r)| (self.doc.layer(l), *r))
            .collect();
        self.handle = Point::ORIGIN;
        self.stamp = stamp;
    }

    /// Chooses a cell for the `Place` tool to put down. It is held by its lower
    /// left corner. What was drawn on the grid stays on the grid.
    pub fn set_cell_stamp(&mut self, copied: Copied) {
        let state = if copied.from.is_none() {
            self.revision
        } else {
            0
        };
        let pitch = self.grid.pitch().max(1);
        let stamp = Some(Placing::Cell(copied.clone(), (state, pitch)));
        if self.stamp == stamp {
            return;
        }
        let from = copied.from.as_deref().unwrap_or(self.doc.library());
        let area = from.bbox(copied.cell).unwrap_or(Rect::new(0, 0, 0, 0));
        let floor = |v: Coord| v.div_euclid(pitch) * pitch;
        self.handle = Point::new(floor(area.x0), floor(area.y0));
        let mut ghost: Vec<(String, Rect)> = Vec::new();
        if from.flat_shape_count(copied.cell) <= GHOSTS {
            let mut shapes = Vec::new();
            flatten(from, copied.cell, &Transform::IDENTITY, &mut shapes);
            for (layer, shape) in shapes {
                let layer = from.layer_name(layer).unwrap_or_default();
                // Slanted shapes show as the box around them.
                let boxes = match shape.to_region() {
                    Some(r) => r.rects().collect(),
                    None => vec![shape.bbox()],
                };
                ghost.extend(boxes.into_iter().map(|b| (layer.to_owned(), b)));
            }
        } else {
            let layer = self.library().layer_name(self.layer).unwrap_or_default();
            ghost.push((layer.to_owned(), area));
        }
        self.ghost = ghost.iter().map(|(l, r)| (self.doc.layer(l), *r)).collect();
        self.stamp = stamp;
    }

    /// Where the stamp goes if the pointer is at `at`.
    fn stamp_place(&self, at: Point) -> Transform {
        let turned = Transform::new(self.stamp_turn, Point::ORIGIN);
        Transform::new(self.stamp_turn, at - turned.apply(self.handle))
    }

    fn place(&mut self, at: Point) {
        let Some(stamp) = self.stamp.clone() else {
            self.message = Some("There is nothing to place yet".into());
            return;
        };
        let there = self.stamp_place(at);
        let wanted = match &stamp {
            Placing::Part(s) => s.name.clone(),
            Placing::Cell(c, _) => {
                let from = c.from.as_deref().unwrap_or(self.library());
                from.cell(c.cell).map_or("", |c| c.name()).to_owned()
            }
        };
        let cell = self.cell;
        let mut ed = self.doc.edit(format!("Place {wanted}"));
        let master = match &stamp {
            Placing::Part(s) => s.cell(&mut ed),
            Placing::Cell(Copied { from: None, cell }, _) => Ok(*cell),
            Placing::Cell(
                Copied {
                    from: Some(lib),
                    cell,
                },
                _,
            ) => ed.import(lib, *cell),
        };
        let placed = master.and_then(|m| ed.add_instance(cell, Instance::new(m, there)));
        match placed {
            Ok(id) => {
                let lib = ed.library();
                let master = lib.cell(cell).and_then(|c| c.instance(id));
                let name = master.and_then(|i| lib.cell(i.cell)).map(|c| c.name());
                let message = match name {
                    Some(n) if n != wanted && matches!(stamp, Placing::Cell(..)) => {
                        format!("Placed {wanted} as {n}, as this design has a different {wanted}")
                    }
                    _ => format!("Placed {wanted}"),
                };
                ed.commit();
                self.selection.set([Item::Instance(id)]);
                self.changed(message);
            }
            Err(EditError::RecursiveInstance { .. }) => {
                ed.rollback();
                self.message = Some(format!("{wanted} can't be placed inside itself"));
            }
            Err(e) => {
                ed.rollback();
                self.message = Some(format!("Could not place it: {e}"));
            }
        }
    }

    /// Replaces what is in one of the design's cells, everywhere it is placed,
    /// with a cell of another design, as one undoable step.
    pub fn update_cell(
        &mut self,
        cell: CellId,
        from: &Library,
        source: CellId,
    ) -> Result<(), EditError> {
        let name = self.library().cell(cell).map_or("", |c| c.name());
        let label = format!("Update {name}");
        let done = format!("Updated {name}");
        let made = self.generated_cells();
        // Whatever the old version was made of goes too, unless something else
        // uses it.
        let mut parts = BTreeSet::new();
        let mut look = vec![cell];
        while let Some(c) = look.pop().and_then(|id| self.library().cell(id)) {
            look.extend(c.uses().filter(|id| parts.insert(*id)));
        }
        let parts: Vec<CellId> = parts.into_iter().collect();
        let mut ed = self.doc.edit(label);
        ed.replace_contents(cell, from, source)?;
        // A part goes only once the parts that hold it have gone.
        loop {
            let before = ed.library().cells().count();
            ed.delete_unused(&parts);
            if ed.library().cells().count() == before {
                break;
            }
        }
        // Left in the file, they would look like designs of their own.
        ed.delete_unused(&made);
        ed.commit();
        // Leaves cells that are open and no longer there.
        self.after_history_change(done);
        Ok(())
    }

    /// The placed cell or part that is selected, if one is and nothing else.
    pub fn selected_instance(&self) -> Option<(InstanceId, &Instance)> {
        match self.selection.iter().next() {
            Some(Item::Instance(id)) if self.selection.len() == 1 => {
                let placed = self.library().cell(self.cell)?.instance(id)?;
                Some((id, placed))
            }
            _ => None,
        }
    }

    /// How far apart the copies of a placed cell go so that they touch without
    /// overlapping, on the grid. If the cell has something on
    /// the layer `outline`, that is what touches.
    pub fn snug_pitch(&self, id: InstanceId, outline: Option<&str>) -> Point {
        let placed = self.library().cell(self.cell).and_then(|c| c.instance(id));
        let area = placed.and_then(|i| {
            let lib = self.library();
            let outline = outline.and_then(|l| {
                let outline = lib.region(i.cell, lib.find_layer(l)?).ok()?;
                outline.bbox()
            });
            let one = outline.or_else(|| lib.bbox(i.cell))?;
            Some(i.transform.apply_rect(&one))
        });
        let area = area.unwrap_or(Rect::new(0, 0, 1, 1));
        let step = self.grid.pitch().max(1);
        let up = |v: Coord| (v + step - 1).div_euclid(step).max(1) * step;
        Point::new(up(area.width()), up(area.height()))
    }

    /// Places copies of a placed cell in columns and rows, or only one of it.
    /// With `again`, this replaces the last change made to the array, so that
    /// trying out a few numbers is a single step to undo.
    pub fn set_array(
        &mut self,
        id: InstanceId,
        array: Option<Array>,
        again: bool,
    ) -> Result<(), EditError> {
        const LABEL: &str = "Change array";
        if again && self.doc.undo_label() == Some(LABEL) {
            self.doc.undo();
        }
        let mut ed = self.doc.edit(LABEL);
        ed.change_instance(self.cell, id, |i| Instance { array, ..i.clone() })?;
        ed.commit();
        self.changed(match array {
            Some(a) => format!("{} by {}, {} copies", a.columns, a.rows, a.len()),
            None => "One copy".into(),
        });
        Ok(())
    }

    /// Splits an array into cells placed one by one, as one undoable step.
    pub fn split_array(&mut self, id: InstanceId) -> Result<(), EditError> {
        let cell = self.cell;
        let placed = self.library().cell(cell).and_then(|c| c.instance(id));
        let missing = EditError::NoSuchInstance { cell, instance: id };
        let placed = placed.ok_or(missing)?.clone();
        let mut ed = self.doc.edit("Split array");
        ed.remove_instance(cell, id)?;
        let mut items = Vec::new();
        for t in placed.places() {
            let one = Instance {
                transform: t,
                array: None,
                ..placed.clone()
            };
            items.push(Item::Instance(ed.add_instance(cell, one)?));
        }
        ed.commit();
        let n = items.len();
        self.selection.set(items);
        self.changed(format!("Split into {n} placed cells"));
        Ok(())
    }

    /// The part that is selected, if one generated part is and nothing else.
    pub fn selected_part(&self) -> Option<(InstanceId, &Generated)> {
        let Some(Item::Instance(id)) = self.selection.iter().next() else {
            return None;
        };
        if self.selection.len() != 1 {
            return None;
        }
        let placed = self.library().cell(self.cell)?.instance(id)?;
        Some((id, self.library().cell(placed.cell)?.generated()?))
    }

    /// Changes a placed part into another one, in the same place, as one
    /// undoable step. Other parts that were made the same way stay as they are.
    pub fn change_part(&mut self, id: InstanceId, stamp: &Stamp) -> Result<(), EditError> {
        let made = self.generated_cells();
        let label = format!("Change to {}", stamp.name);
        let mut ed = self.doc.edit(label);
        let master = stamp.cell(&mut ed)?;
        ed.set_instance_cell(self.cell, id, master)?;
        // Left in the file, they would look like designs of their own.
        ed.delete_unused(&made);
        ed.commit();
        self.changed(format!("Changed to {}", stamp.name));
        Ok(())
    }

    /// Changes a placed part into a cell of another design, in the same place, as
    /// one undoable step. Other parts that were made the same way stay as they are.
    pub fn change_to(
        &mut self,
        id: InstanceId,
        from: &Library,
        cell: CellId,
    ) -> Result<(), EditError> {
        let made = self.generated_cells();
        let name = from.cell(cell).map_or("", |c| c.name()).to_owned();
        let mut ed = self.doc.edit(format!("Change to {name}"));
        let master = ed.import(from, cell)?;
        ed.set_instance_cell(self.cell, id, master)?;
        ed.delete_unused(&made);
        ed.commit();
        self.changed(format!("Changed to {name}"));
        Ok(())
    }

    /// Replaces a placed cell with the shapes in it, which can then be edited
    /// one by one, as one undoable step.
    pub fn take_apart(&mut self, id: InstanceId) -> Result<(), EditError> {
        let cell = self.cell;
        let lib = self.library();
        let placed = lib.cell(cell).and_then(|c| c.instance(id));
        let missing = EditError::NoSuchInstance { cell, instance: id };
        let placed = placed.ok_or(missing)?.clone();
        let mut shapes = Vec::new();
        for t in placed.places() {
            flatten(lib, placed.cell, &t, &mut shapes);
        }
        let made = self.generated_cells();
        let mut ed = self.doc.edit("Turn into shapes");
        ed.remove_instance(cell, id)?;
        let mut items = Vec::new();
        for (layer, shape) in shapes {
            items.push(Item::Shape(ed.add_shape(cell, layer, shape)?));
        }
        // Left in the file, they would look like designs of their own.
        ed.delete_unused(&made);
        ed.commit();
        let n = plural(items.len(), "shape", "shapes");
        self.selection.set(items);
        self.changed(format!("Turned into {n}"));
        Ok(())
    }

    /// Generated cells that are placed somewhere now.
    fn generated_cells(&self) -> Vec<CellId> {
        let lib = self.library();
        let made = lib.cells().filter(|(_, c)| c.generated().is_some());
        let used: BTreeSet<CellId> = lib
            .cells()
            .flat_map(|(_, c)| c.instances().map(|(_, i)| i.cell))
            .collect();
        made.map(|(id, _)| id)
            .filter(|id| used.contains(id))
            .collect()
    }

    /// Removes one label as an undoable step.
    pub fn remove_label(&mut self, id: LabelId) {
        if self.exists(Item::Label(id)) {
            self.selection.set([Item::Label(id)]);
            self.delete_selection();
        }
    }

    /// Moves the selected items by `offset` as one undoable step.
    pub fn move_selection(&mut self, offset: Point) {
        let items: Vec<Item> = self.selection.iter().collect();
        self.move_items(&items, offset);
    }

    fn move_items(&mut self, items: &[Item], offset: Point) {
        if items.is_empty() || offset == Point::new(0, 0) {
            return;
        }
        let shift = Transform::translate(offset.x, offset.y);
        self.transform_items(items, &shift, describe("Move", items.len()));
    }

    /// Turns the selected items round their middle, as one undoable step. With
    /// the `Place` tool, turns the part that is about to be placed instead.
    pub fn turn(&mut self, turn: Turn) {
        if self.tool == Tool::Place {
            self.stamp_turn = turn.orientation().compose(self.stamp_turn);
            return;
        }
        let (Some(b), false) = (self.selection_bbox(), self.is_tracing()) else {
            if !self.is_tracing() {
                self.message = Some("Select something to turn first".into());
            }
            return;
        };
        let (verb, corner) = match turn {
            Turn::Left => {
                // The middle may be between grid points, so the turned box goes
                // on the nearest ones. Rounding towards zero means that turning
                // again comes back to where it was.
                let step = if self.grid.snap { self.grid.pitch() } else { 1 };
                let shift = (b.width() - b.height()) / (2 * step) * step;
                ("Rotate", Point::new(b.x0 + shift, b.y0 - shift))
            }
            Turn::MirrorX | Turn::MirrorY => ("Mirror", b.min()),
        };
        let turned = Transform::new(turn.orientation(), Point::ORIGIN);
        let offset = corner - turned.apply_rect(&b).min();
        let items: Vec<Item> = self.selection.iter().collect();
        let label = describe(verb, items.len());
        self.transform_items(&items, &Transform::new(turn.orientation(), offset), label);
    }

    fn transform_items(&mut self, items: &[Item], shift: &Transform, label: String) {
        let cell = self.cell;
        let mut ed = self.doc.edit(label.clone());
        for &item in items {
            let _ = match item {
                Item::Shape(id) => ed.transform_shape(cell, id, shift),
                Item::Instance(id) => ed.change_instance(cell, id, |i| i.transformed(shift)),
                Item::Label(id) => {
                    let current = ed.library().cell(cell).and_then(|c| c.label(id));
                    match current.cloned() {
                        Some(mut l) => {
                            l.at = shift.apply(l.at);
                            ed.replace_label(cell, id, l)
                        }
                        None => continue,
                    }
                }
            };
        }
        ed.commit();
        self.changed(label);
    }

    /// Where the label tool was last clicked, once: the app then asks for the
    /// name and calls [`put_label`](Self::put_label).
    pub fn take_label_request(&mut self) -> Option<LabelRequest> {
        self.label_request.take()
    }

    /// Where the user clicked with the net or probe tool, once for each click.
    pub fn take_net_request(&mut self) -> Option<Point> {
        self.net_request.take()
    }

    /// How far from the pointer something still counts as clicked.
    pub fn pick_tolerance(&self) -> Coord {
        self.pick_tolerance
    }

    /// The visible layers with something drawn at `p`, here or in a cell
    /// placed here. Edges count.
    pub fn layers_at(&self, p: Point) -> Vec<LayerId> {
        let probe = Rect::new(p.x - 1, p.y - 1, p.x + 1, p.y + 1);
        let lib = self.library();
        lib.layer_names()
            .map(|(id, _)| id)
            .filter(|id| !self.is_hidden(*id))
            .filter(|id| {
                lib.query(self.cell, *id, probe)
                    .iter()
                    .any(|f| shape_hits(&f.shape, &probe))
            })
            .collect()
    }

    /// Writes a label, or changes the one given by `existing`, and selects it.
    pub fn put_label(
        &mut self,
        existing: Option<LabelId>,
        layer: &str,
        text: &str,
        at: Point,
        pin: bool,
    ) -> Result<(), EditError> {
        let layer = self.doc.layer(layer);
        let label = Label {
            layer,
            text: text.to_owned(),
            at,
            pin,
        };
        let same = existing.and_then(|id| self.library().cell(self.cell)?.label(id));
        if same == Some(&label) {
            return Ok(());
        }
        let (step, done) = match existing {
            None => ("Add label", "Added"),
            Some(_) => ("Change label", "Changed"),
        };
        let mut ed = self.doc.edit(format!("{step} {text}"));
        let id = match existing {
            None => ed.add_label(self.cell, label)?,
            Some(id) => {
                ed.replace_label(self.cell, id, label)?;
                id
            }
        };
        ed.commit();
        self.selection.set([Item::Label(id)]);
        self.changed(format!("{done} the label {text}"));
        Ok(())
    }

    fn changed(&mut self, message: String) {
        // A half-finished pointer action may refer to items that just
        // changed or vanished (Delete pressed with the button held down).
        self.state = State::Idle;
        self.last_click = None;
        self.label_request = None;
        self.revision += 1;
        self.message = Some(message);
    }

    /// Abandons a half-finished action (Escape). With nothing in progress,
    /// clears the selection.
    pub fn cancel(&mut self) {
        if matches!(self.state, State::Idle) {
            self.selection.clear();
        }
        self.state = State::Idle;
    }

    // ------------------------------------------------------------- input

    /// Handles a pointer event at world position `world`.
    pub fn pointer(&mut self, kind: Pointer, world: [f64; 2], modifiers: Modifiers) {
        let snapped = self.grid.snap(world);
        self.cursor = Some(snapped);
        match self.tool {
            Tool::Select => self.select_tool(kind, world, snapped, modifiers),
            Tool::Box => {
                let corner = self.guided(world);
                self.cursor = Some(corner);
                self.box_tool(kind, corner);
            }
            Tool::Polygon | Tool::Wire => self.trace_tool(kind, world),
            Tool::Move => self.move_tool(kind, world, snapped),
            Tool::Label => self.label_tool(kind, world, snapped),
            Tool::Slice => self.slice_tool(kind, world, modifiers),
            Tool::Place => {
                if kind == Pointer::Up {
                    self.place(snapped);
                }
            }
            Tool::Net | Tool::Probe => {
                if kind == Pointer::Up {
                    let [x, y] = world.map(|v| v.round() as Coord);
                    self.net_request = Some(Point::new(x, y));
                }
            }
        }
    }

    /// Sets outlines to trace. With snapping on, the Box tool sticks to their
    /// corners from up to `reach` away.
    pub fn set_guides(&mut self, guides: impl IntoIterator<Item = Rect>, reach: Coord) {
        self.guides.clear();
        self.guides.extend(guides);
        self.guide_reach = reach;
    }

    /// Where the tool puts a point for a cursor at `world`.
    pub fn target(&self, world: [f64; 2]) -> Point {
        match self.tool {
            Tool::Box => self.guided(world),
            _ => self.grid.snap(world),
        }
    }

    /// The nearest corner of a guide within reach, or else the grid.
    fn guided(&self, world: [f64; 2]) -> Point {
        let far = |p: &Point| {
            let (dx, dy) = (p.x as f64 - world[0], p.y as f64 - world[1]);
            dx.abs().max(dy.abs())
        };
        let corners = self.guides.iter().flat_map(|r| {
            [(r.x0, r.y0), (r.x1, r.y0), (r.x0, r.y1), (r.x1, r.y1)].map(|(x, y)| Point::new(x, y))
        });
        corners
            .filter(|p| self.grid.snap && far(p) <= self.guide_reach as f64)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or_else(|| self.grid.snap(world))
    }

    fn candidates(&self, world: [f64; 2]) -> Vec<Item> {
        let p = Point::new(world[0].round() as Coord, world[1].round() as Coord);
        pick(self.library(), self.cell, p, self.pick_tolerance, &|l| {
            !self.is_hidden(l)
        })
    }

    fn is_drag(&self, start: [f64; 2], now: [f64; 2]) -> bool {
        let d = (now[0] - start[0]).abs().max((now[1] - start[1]).abs());
        d > self.pick_tolerance as f64
    }

    fn select_tool(&mut self, kind: Pointer, world: [f64; 2], snapped: Point, m: Modifiers) {
        match (kind, self.state.clone()) {
            (Pointer::Down, _) => {
                let hit = self.next_candidate(world);
                self.state = State::Pressing {
                    start: world,
                    hit,
                    shift: m.shift,
                };
            }
            (Pointer::Move, State::Pressing { start, shift, .. }) => {
                if !self.is_drag(start, world) {
                    return;
                }
                let start_snapped = self.grid.snap(start);
                // As in KLayout, a drag moves things only when it starts on
                // something already selected. Otherwise it draws a selection
                // box, even over a large shape, so a box-select never shoves
                // a metal plate by accident.
                // The press may have picked the next item down, so look at
                // everything that was under it.
                let under = self.candidates(start);
                match under.iter().any(|i| self.selection.contains(*i)) {
                    true => {
                        self.state = State::Moving {
                            items: self.selection.iter().collect(),
                            start: start_snapped,
                            current: snapped,
                        };
                    }
                    false => {
                        let start =
                            Point::new(start[0].round() as Coord, start[1].round() as Coord);
                        let current =
                            Point::new(world[0].round() as Coord, world[1].round() as Coord);
                        self.state = State::RubberBand {
                            start,
                            current,
                            shift,
                        };
                    }
                }
            }
            (Pointer::Move, State::RubberBand { start, shift, .. }) => {
                let current = Point::new(world[0].round() as Coord, world[1].round() as Coord);
                self.state = State::RubberBand {
                    start,
                    current,
                    shift,
                };
            }
            (Pointer::Move, State::Moving { items, start, .. }) => {
                self.state = State::Moving {
                    items,
                    start,
                    current: snapped,
                };
            }
            (Pointer::Up, State::Pressing { hit, shift, .. }) => {
                let hit = hit.filter(|&item| self.exists(item));
                match (hit, shift) {
                    (Some(item), true) => self.selection.toggle(item),
                    (Some(item), false) => self.selection.set([item]),
                    (None, true) => {}
                    (None, false) => self.selection.clear(),
                }
                self.message = Some(self.describe_selection());
                self.state = State::Idle;
            }
            (Pointer::Up, State::RubberBand { start, shift, .. }) => {
                let current = Point::new(world[0].round() as Coord, world[1].round() as Coord);
                let area = Rect::from_points(start, current);
                let items = pick_in_rect(self.library(), self.cell, area, &|l| !self.is_hidden(l));
                if !shift {
                    self.selection.clear();
                }
                for item in items {
                    self.selection.add(item);
                }
                self.message = Some(self.describe_selection());
                self.state = State::Idle;
            }
            (Pointer::Up, State::Moving { items, start, .. }) => {
                self.state = State::Idle;
                self.move_items(&items, snapped - start);
            }
            _ => {}
        }
    }

    /// The item a click at `world` should pick. Clicking again where the
    /// last click landed, on the item it picked, moves on to the next item
    /// underneath, so overlapping shapes can all be reached.
    fn next_candidate(&mut self, world: [f64; 2]) -> Option<Item> {
        let hits = self.candidates(world);
        if hits.is_empty() {
            self.last_click = None;
            return None;
        }
        let here = Point::new(world[0].round() as Coord, world[1].round() as Coord);
        let index = match self.last_click {
            Some((p, i))
                if (p.x - here.x).abs() <= self.pick_tolerance
                    && (p.y - here.y).abs() <= self.pick_tolerance
                    && self.selection.len() == 1
                    && hits.get(i).is_some_and(|&h| self.selection.contains(h)) =>
            {
                (i + 1) % hits.len()
            }
            _ => 0,
        };
        self.last_click = Some((here, index));
        Some(hits[index])
    }

    fn exists(&self, item: Item) -> bool {
        let cell = self.library().cell(self.cell);
        match item {
            Item::Shape(id) => cell.and_then(|c| c.shape(id)).is_some(),
            Item::Instance(id) => cell.and_then(|c| c.instance(id)).is_some(),
            Item::Label(id) => cell.and_then(|c| c.label(id)).is_some(),
        }
    }

    fn describe_selection(&self) -> String {
        match self.selection.len() {
            0 => "Nothing selected".into(),
            n => {
                let count = |f: fn(&Item) -> bool| self.selection.iter().filter(f).count();
                let shapes = count(|i| matches!(i, Item::Shape(_)));
                let instances = count(|i| matches!(i, Item::Instance(_)));
                let labels = n - shapes - instances;
                let mut parts = Vec::new();
                if shapes > 0 {
                    parts.push(plural(shapes, "shape", "shapes"));
                }
                if instances > 0 {
                    parts.push(plural(instances, "instance", "instances"));
                }
                if labels > 0 {
                    parts.push(plural(labels, "label", "labels"));
                }
                if n == 1
                    && let Some(Item::Label(id)) = self.selection.iter().next()
                    && let Some(l) = self.library().cell(self.cell).and_then(|c| c.label(id))
                {
                    let name = self.library().layer_name(l.layer).unwrap_or("?");
                    return format!("Selected the label {} on {name}", l.text);
                }
                if n == 1
                    && let Some(Item::Shape(id)) = self.selection.iter().next()
                    && let Some((layer, shape)) =
                        self.library().cell(self.cell).and_then(|c| c.shape(id))
                {
                    let b = shape.bbox();
                    let name = self.library().layer_name(layer).unwrap_or("?");
                    let lib = self.library();
                    return format!(
                        "Selected a {name} shape, {} × {}",
                        length(lib, b.width()),
                        length(lib, b.height())
                    );
                }
                format!("Selected {}", parts.join(" and "))
            }
        }
    }

    fn box_tool(&mut self, kind: Pointer, p: Point) {
        match (kind, self.state.clone()) {
            (Pointer::Down, State::BoxSecondClick { anchor, .. }) => {
                self.state = State::Idle;
                self.finish_box(anchor, p);
            }
            (Pointer::Down, _) => {
                self.state = State::BoxDrag {
                    anchor: p,
                    current: p,
                }
            }
            (Pointer::Move, State::BoxDrag { anchor, .. }) => {
                self.state = State::BoxDrag { anchor, current: p }
            }
            (Pointer::Move, State::BoxSecondClick { anchor, .. }) => {
                self.state = State::BoxSecondClick { anchor, current: p }
            }
            (Pointer::Up, State::BoxDrag { anchor, .. }) => {
                if p == anchor {
                    // A click without a drag: wait for the opposite corner.
                    self.state = State::BoxSecondClick { anchor, current: p };
                    self.message = Some("Click again to place the opposite corner".into());
                } else {
                    self.state = State::Idle;
                    self.finish_box(anchor, p);
                }
            }
            _ => {}
        }
    }

    fn finish_box(&mut self, a: Point, b: Point) {
        let rect = Rect::from_points(a, b);
        if rect.is_empty() {
            self.message =
                Some("A rectangle needs both a width and a height: drag diagonally".into());
            return;
        }
        let layer_name = self
            .library()
            .layer_name(self.layer)
            .unwrap_or("?")
            .to_owned();
        let label = format!("Draw rectangle on {layer_name}");
        let mut ed = self.doc.edit(label);
        let id = ed
            .add_shape(self.cell, self.layer, Shape::Rect(rect))
            .expect("the edited cell exists");
        ed.commit();
        self.selection.set([Item::Shape(id)]);
        let lib = self.library();
        let size = format!(
            "{} × {}",
            length(lib, rect.width()),
            length(lib, rect.height())
        );
        self.changed(format!("Drew a {size} rectangle on {layer_name}"));
    }

    // ------------------------------------------------- polygons and wires

    /// Sets how wide the wire tool draws. Odd widths are rounded up, as the
    /// middle of a wire is on a whole database unit.
    pub fn set_wire_width(&mut self, width: Coord) {
        self.wire_width = (width.max(1) + 1) / 2 * 2;
    }

    /// How wide the wire tool draws.
    pub fn wire_width(&self) -> Coord {
        self.wire_width
    }

    /// True while a polygon or a wire has been started and not finished.
    pub fn is_tracing(&self) -> bool {
        matches!(self.state, State::Tracing { .. })
    }

    /// Where a corner goes. The edges of a wire go on the grid, so its middle may
    /// have to be between grid points.
    fn corner_near(&self, world: [f64; 2]) -> Point {
        if self.tool != Tool::Wire || !self.grid.snap {
            return self.grid.snap(world);
        }
        let off = self.wire_width / 2 % self.grid.pitch();
        self.grid.snap(world.map(|v| v - off as f64)) + Point::new(off, off)
    }

    fn trace_tool(&mut self, kind: Pointer, world: [f64; 2]) {
        let p = self.corner_near(world);
        self.cursor = Some(p);
        let State::Tracing {
            mut points,
            clicked,
            ..
        } = self.state.clone()
        else {
            if kind == Pointer::Down {
                self.state = State::Tracing {
                    points: vec![p],
                    current: p,
                    clicked: Some(p),
                };
                self.message = Some(match self.tool {
                    Tool::Wire => "Click where it turns, and twice where it ends".into(),
                    _ => "Click each corner, then the first one again".into(),
                });
            }
            return;
        };
        let mut now = clicked;
        match kind {
            Pointer::Move => {}
            Pointer::Down => {
                let closes = self.tool == Tool::Polygon && points.len() > 2 && p == points[0];
                if closes || clicked == Some(p) || points.last() == Some(&p) {
                    self.finish();
                    return;
                }
                extend(&mut points, p);
                now = Some(p);
            }
            Pointer::Up => {
                // Dragging from corner to corner works too.
                if clicked.is_some_and(|c| c != p) {
                    extend(&mut points, p);
                    now = Some(p);
                }
            }
        }
        self.state = State::Tracing {
            points,
            current: p,
            clicked: now,
        };
    }

    /// Takes back the last corner of an unfinished polygon or wire.
    pub fn step_back(&mut self) {
        if let State::Tracing {
            points, clicked, ..
        } = &mut self.state
        {
            points.pop();
            *clicked = None;
            if points.is_empty() {
                self.state = State::Idle;
            }
        }
    }

    /// Finishes the polygon or wire with the corners it has. If they don't make
    /// a shape yet it says why, and drawing goes on.
    pub fn finish(&mut self) {
        let State::Tracing { points, .. } = &self.state else {
            return;
        };
        let shape = match self.traced(points) {
            Ok(shape) => shape,
            Err(why) => {
                self.message = Some(why.into());
                return;
            }
        };
        let what = match self.tool {
            Tool::Wire => "wire",
            _ => "polygon",
        };
        let name = self.library().layer_name(self.layer).unwrap_or("?");
        let (label, done) = (
            format!("Draw {what} on {name}"),
            format!("Drew a {what} on {name}"),
        );
        let mut ed = self.doc.edit(label);
        let id = ed
            .add_shape(self.cell, self.layer, shape)
            .expect("the edited cell exists");
        ed.commit();
        self.selection.set([Item::Shape(id)]);
        self.changed(done);
    }

    /// The shape with these corners, or why there isn't one.
    fn traced(&self, points: &[Point]) -> Result<Shape, &'static str> {
        if self.tool == Tool::Wire {
            return Path::new(points.to_vec(), self.wire_width, PathEnd::Square)
                .map(Shape::Path)
                .ok_or("Click where the wire goes next");
        }
        const MORE: &str = "A polygon needs more corners than this";
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
            return Err(MORE);
        };
        // Unless the last corner is level with the first, or in line with it, it
        // takes one more to come back with straight edges. There are two places
        // for it, and one of them may cut off some of what was drawn.
        let ends = match last.x == first.x || last.y == first.y {
            true => vec![last],
            false => vec![Point::new(last.x, first.y), Point::new(first.x, last.y)],
        };
        let closed = |end: Point| {
            let points = points.iter().copied().chain([end]).collect();
            Polygon::new(points)?.simplified()
        };
        let all: Vec<Polygon> = ends.into_iter().filter_map(closed).collect();
        if all.is_empty() {
            return Err(MORE);
        }
        let good = all.into_iter().filter(Polygon::is_simple);
        let whole = good
            .max_by_key(|p| (p.points().len(), p.area()))
            .ok_or("The edges of a polygon can't cross or touch each other")?;
        Ok(match whole.points().len() {
            4 => Shape::Rect(whole.bbox()),
            _ => Shape::Polygon(whole),
        })
    }

    fn move_tool(&mut self, kind: Pointer, world: [f64; 2], p: Point) {
        match (kind, self.state.clone()) {
            (Pointer::Down, _) => {
                // Grabbing a selected shape moves the selection. Grabbing
                // another one moves that instead: someone who drags a shape
                // expects that shape to move, whatever is still selected.
                let under = self.candidates(world);
                let grabbed_selection = under.iter().any(|i| self.selection.contains(*i));
                if let (Some(item), false) = (under.first(), grabbed_selection) {
                    self.selection.set([*item]);
                } else if self.selection.is_empty() {
                    self.message = Some("Select something to move first".into());
                    return;
                }
                self.state = State::Moving {
                    items: self.selection.iter().collect(),
                    start: p,
                    current: p,
                };
            }
            (Pointer::Move, State::Moving { items, start, .. }) => {
                self.state = State::Moving {
                    items,
                    start,
                    current: p,
                }
            }
            (Pointer::Up, State::Moving { items, start, .. }) => {
                self.state = State::Idle;
                self.move_items(&items, p - start);
            }
            _ => {}
        }
    }

    /// The cut goes exactly where the pointer is. On the grid it would often
    /// run along the edge of a shape.
    fn slice_tool(&mut self, kind: Pointer, world: [f64; 2], m: Modifiers) {
        let [x, y] = world.map(|v| v.round() as Coord);
        let here = Point::new(x, y);
        match (kind, self.state.clone()) {
            (Pointer::Down, _) => {
                self.state = State::Slicing {
                    start: here,
                    current: here,
                    dragged: false,
                };
            }
            (Pointer::Move, State::Slicing { start, dragged, .. }) => {
                let dragged = dragged || self.is_drag([start.x as f64, start.y as f64], world);
                self.state = State::Slicing {
                    start,
                    current: here,
                    dragged,
                };
            }
            (Pointer::Up, State::Slicing { start, dragged, .. }) => {
                self.state = State::Idle;
                self.cut_request = Some(CutRequest {
                    from: start,
                    to: if dragged { here } else { start },
                    shift: m.shift,
                });
            }
            _ => {}
        }
    }

    /// The last cut made with the slice tool, once.
    pub fn take_cut_request(&mut self) -> Option<CutRequest> {
        self.cut_request.take()
    }

    fn label_tool(&mut self, kind: Pointer, world: [f64; 2], p: Point) {
        if kind != Pointer::Up {
            return;
        }
        let hit = self.candidates(world).into_iter().find_map(|i| match i {
            Item::Label(id) => Some(id),
            _ => None,
        });
        let hit = hit.and_then(|id| Some((id, self.library().cell(self.cell)?.label(id)?.at)));
        self.label_request = Some(LabelRequest {
            at: hit.map_or(p, |h| h.1),
            existing: hit.map(|h| h.0),
        });
    }

    /// What the canvas should draw on top of the layout right now.
    pub fn overlays(&self) -> Vec<Overlay> {
        let mut out = Vec::new();
        match &self.state {
            State::RubberBand { start, current, .. } => {
                out.push(Overlay::RubberBand(Rect::from_points(*start, *current)))
            }
            State::BoxDrag { anchor, current } | State::BoxSecondClick { anchor, current } => {
                let rect = Rect::from_points(*anchor, *current);
                if !rect.is_empty() {
                    out.push(Overlay::Ghost {
                        layer: self.layer,
                        rect,
                    });
                }
            }
            State::Tracing {
                points, current, ..
            } => {
                let mut points = points.clone();
                extend(&mut points, *current);
                out.push(Overlay::Trace {
                    layer: self.layer,
                    shape: self.traced(&points).ok(),
                    points,
                });
            }
            State::Moving {
                items,
                start,
                current,
            } => out.push(Overlay::Moving {
                items: items.clone(),
                offset: *current - *start,
            }),
            State::Slicing {
                start,
                current,
                dragged: true,
            } => out.push(Overlay::Cut(*start, *current)),
            State::Idle | State::Pressing { .. } | State::Slicing { .. } => {}
        }
        if self.tool == Tool::Place
            && let Some(c) = self.cursor
        {
            let place = self.stamp_place(c);
            out.extend(self.ghost.iter().map(|(layer, r)| Overlay::Ghost {
                layer: *layer,
                rect: place.apply_rect(r),
            }));
        }
        if matches!(
            self.tool,
            Tool::Box | Tool::Polygon | Tool::Wire | Tool::Label
        ) && let Some(c) = self.cursor
        {
            out.push(Overlay::Cursor(c));
        }
        out
    }
}

/// Adds the next corner, level with the last one or straight above or below it,
/// whichever is nearer to `p`.
fn extend(points: &mut Vec<Point>, p: Point) {
    let Some(&last) = points.last() else {
        points.push(p);
        return;
    };
    let next = match (p.x - last.x).abs() >= (p.y - last.y).abs() {
        true => Point::new(p.x, last.y),
        false => Point::new(last.x, p.y),
    };
    if next == last {
        return;
    }
    // Going on in the same direction, or back, moves the last corner.
    if let [.., before, _] = points[..]
        && ((before.x == last.x && last.x == next.x) || (before.y == last.y && last.y == next.y))
    {
        points.pop();
        if before == next {
            return;
        }
    }
    points.push(next);
}

/// A length for people: "200 nm" below a micrometre, "1.25 µm" above.
fn length(lib: &Library, dbu: Coord) -> String {
    let um = dbu as f64 / f64::from(lib.dbu_per_micron());
    if um.abs() < 1.0 {
        format!("{} nm", (um * 1000.0 * 1000.0).round() / 1000.0)
    } else {
        format!("{} µm", (um * 1000.0).round() / 1000.0)
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

fn describe(verb: &str, n: usize) -> String {
    format!("{verb} {}", plural(n, "item", "items"))
}

/// Copies what is in a cell of another design, with the cells placed in it.
fn copy_into(ed: &mut Editor<'_>, cell: CellId, from: &Library, source: CellId) {
    let Some(c) = from.cell(source) else { return };
    // What was right in one design is right in another, unless a cell would
    // end up inside itself, and then it is left out.
    for (_, layer, shape) in c.shapes() {
        let layer = ed.layer(from.layer_name(layer).unwrap_or_default());
        let _ = ed.add_shape(cell, layer, shape.clone());
    }
    for (_, l) in c.labels() {
        let layer = ed.layer(from.layer_name(l.layer).unwrap_or_default());
        let _ = ed.add_label(cell, Label { layer, ..l.clone() });
    }
    let mut done: HashMap<CellId, CellId> = HashMap::new();
    for used in c.uses() {
        let Some(inside) = from.cell(used).filter(|_| !done.contains_key(&used)) else {
            continue;
        };
        let known = ed.library().find_cell(inside.name());
        let Some(copy) = known.or_else(|| ed.create_cell(inside.name()).ok()) else {
            continue;
        };
        done.insert(used, copy);
        if copy != cell {
            let _ = ed.clear_cell(copy);
            copy_into(ed, copy, from, used);
        }
    }
    for (_, i) in c.instances() {
        if let Some(copy) = done.get(&i.cell) {
            let there = Instance {
                cell: *copy,
                ..i.clone()
            };
            let _ = ed.add_instance(cell, there);
        }
    }
    let mut schematic = c.schematic().cloned();
    for part in schematic.iter_mut().flat_map(|s| &mut s.parts) {
        if let Symbol::Cell { cell, .. } = &mut part.symbol
            && let Some(copy) = done.get(cell)
        {
            *cell = *copy;
        }
    }
    let _ = ed.set_schematic(cell, schematic);
}

fn flatten(lib: &Library, cell: CellId, t: &Transform, out: &mut Vec<(LayerId, Shape)>) {
    let Some(c) = lib.cell(cell) else { return };
    out.extend(c.shapes().map(|(_, l, s)| (l, s.transformed(t))));
    for (_, i) in c.instances() {
        for place in i.places() {
            flatten(lib, i.cell, &t.compose(&place), out);
        }
    }
}
