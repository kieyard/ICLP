// SPDX-License-Identifier: GPL-2.0-or-later
//! The things in a cell, one by one.

use crate::cell::Cell;
use crate::design::{Shared, gone};
use crate::units::{At, Corners, Number, show};
use iclp_db::{CellId, InstanceId, LabelId, Library, ShapeId};
use iclp_geom::{Orientation, Transform};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use std::sync::Arc;

/// The orientation for a rotation in degrees and a mirror.
pub fn orientation(rotate: i64, mirror: bool) -> PyResult<Orientation> {
    Ok(match (rotate.rem_euclid(360), mirror) {
        (0, false) => Orientation::R0,
        (90, false) => Orientation::R90,
        (180, false) => Orientation::R180,
        (270, false) => Orientation::R270,
        (0, true) => Orientation::MX,
        (90, true) => Orientation::MXR90,
        (180, true) => Orientation::MY,
        (270, true) => Orientation::MYR90,
        _ => {
            return Err(PyValueError::new_err(format!(
                "rotate can be 0, 90, 180 or 270, not {rotate}"
            )));
        }
    })
}

/// The rotation and the mirror of an orientation.
fn turn(o: Orientation) -> (i64, bool) {
    match o {
        Orientation::R0 => (0, false),
        Orientation::R90 => (90, false),
        Orientation::R180 => (180, false),
        Orientation::R270 => (270, false),
        Orientation::MX => (0, true),
        Orientation::MXR90 => (90, true),
        Orientation::MY => (180, true),
        Orientation::MYR90 => (270, true),
    }
}

/// A shape that is drawn in a cell.
#[pyclass(frozen, module = "iclp")]
pub struct Shape {
    shared: Arc<Shared>,
    cell: CellId,
    id: ShapeId,
}

impl Shape {
    pub fn new(shared: Arc<Shared>, cell: CellId, id: ShapeId) -> Shape {
        Shape { shared, cell, id }
    }

    fn read<T>(&self, f: impl FnOnce(&str, &iclp_db::Shape) -> T) -> PyResult<T> {
        let found = self.shared.read(|lib| {
            let (layer, shape) = lib.cell(self.cell)?.shape(self.id)?;
            Some(f(lib.layer_name(layer).unwrap_or_default(), shape))
        });
        found.ok_or_else(|| gone("shape"))
    }
}

#[pymethods]
impl Shape {
    /// The layer that it is on.
    #[getter]
    fn layer(&self) -> PyResult<String> {
        self.read(|layer, _| layer.to_owned())
    }

    /// `"box"`, `"polygon"` or `"wire"`.
    #[getter]
    fn kind(&self) -> PyResult<&'static str> {
        self.read(|_, s| match s {
            iclp_db::Shape::Rect(_) => "box",
            iclp_db::Shape::Polygon(_) => "polygon",
            iclp_db::Shape::Path(_) => "wire",
        })
    }

    /// The smallest box around it, as `(x0, y0, x1, y1)`.
    #[getter]
    fn r#box(&self) -> PyResult<Corners> {
        self.read(|_, s| self.shared.unit.corners(s.bbox()))
    }

    /// The corners of a box or a polygon, or the middle line of a wire.
    #[getter]
    fn points(&self) -> PyResult<Vec<At>> {
        self.read(|_, s| {
            let points = match s {
                iclp_db::Shape::Rect(r) => iclp_geom::Polygon::from_rect(r).points().to_vec(),
                iclp_db::Shape::Polygon(p) => p.points().to_vec(),
                iclp_db::Shape::Path(p) => p.points.clone(),
            };
            points.into_iter().map(|p| self.shared.unit.at(p)).collect()
        })
    }

    /// How wide a wire is. `None` for other shapes.
    #[getter]
    fn width(&self) -> PyResult<Option<Number>> {
        self.read(|_, s| match s {
            iclp_db::Shape::Path(p) => Some(self.shared.unit.number(p.width)),
            _ => None,
        })
    }

    /// Moves it right by `dx` and up by `dy`.
    fn r#move(&self, dx: f64, dy: f64) -> PyResult<()> {
        let by = self.shared.unit.point((dx, dy))?;
        let t = Transform::translate(by.x, by.y);
        self.shared
            .edit(|ed| ed.transform_shape(self.cell, self.id, &t))
    }

    /// Takes it out of the cell.
    fn remove(&self) -> PyResult<()> {
        self.shared.edit(|ed| ed.remove_shape(self.cell, self.id))
    }

    fn __repr__(&self) -> String {
        match (self.kind(), self.layer(), self.r#box()) {
            (Ok(kind), Ok(layer), Ok(b)) => format!("<Shape: {layer} {kind} {}>", show(&b)),
            _ => "<Shape: removed>".into(),
        }
    }
}

/// A name that is written on a wire.
#[pyclass(frozen, module = "iclp")]
pub struct Label {
    shared: Arc<Shared>,
    cell: CellId,
    id: LabelId,
}

impl Label {
    pub fn new(shared: Arc<Shared>, cell: CellId, id: LabelId) -> Label {
        Label { shared, cell, id }
    }

    fn read<T>(&self, f: impl FnOnce(&str, &iclp_db::Label) -> T) -> PyResult<T> {
        let found = self.shared.read(|lib| {
            let label = lib.cell(self.cell)?.label(self.id)?;
            Some(f(lib.layer_name(label.layer).unwrap_or_default(), label))
        });
        found.ok_or_else(|| gone("label"))
    }
}

#[pymethods]
impl Label {
    /// The name.
    #[getter]
    fn text(&self) -> PyResult<String> {
        self.read(|_, l| l.text.clone())
    }

    /// The layer of the wire that it names.
    #[getter]
    fn layer(&self) -> PyResult<String> {
        self.read(|layer, _| layer.to_owned())
    }

    /// Where it is, as `(x, y)`.
    #[getter]
    fn at(&self) -> PyResult<At> {
        self.read(|_, l| self.shared.unit.at(l.at))
    }

    /// Whether the wire is a pin, which other cells can connect to.
    #[getter]
    fn pin(&self) -> PyResult<bool> {
        self.read(|_, l| l.pin)
    }

    /// Moves it right by `dx` and up by `dy`.
    fn r#move(&self, dx: f64, dy: f64) -> PyResult<()> {
        let by = self.shared.unit.point((dx, dy))?;
        let label = self.shared.read(|lib| {
            let label = lib.cell(self.cell)?.label(self.id)?;
            Some(iclp_db::Label {
                at: label.at + by,
                ..label.clone()
            })
        });
        let label = label.ok_or_else(|| gone("label"))?;
        self.shared
            .edit(|ed| ed.replace_label(self.cell, self.id, label))
    }

    /// Takes it out of the cell.
    fn remove(&self) -> PyResult<()> {
        self.shared.edit(|ed| ed.remove_label(self.cell, self.id))
    }

    fn __repr__(&self) -> String {
        match (self.text(), self.layer(), self.at()) {
            (Ok(text), Ok(layer), Ok(at)) => {
                format!("<Label {text:?} on {layer} at ({}, {})>", at.0, at.1)
            }
            _ => "<Label: removed>".into(),
        }
    }
}

/// A cell that is placed in another one, once or in rows and columns.
#[pyclass(frozen, module = "iclp")]
pub struct Placed {
    shared: Arc<Shared>,
    parent: CellId,
    id: InstanceId,
}

impl Placed {
    pub fn new(shared: Arc<Shared>, parent: CellId, id: InstanceId) -> Placed {
        Placed { shared, parent, id }
    }

    fn read<T>(&self, f: impl FnOnce(&iclp_db::Instance) -> T) -> PyResult<T> {
        let found = self
            .shared
            .read(|lib| Some(f(lib.cell(self.parent)?.instance(self.id)?)));
        found.ok_or_else(|| gone("placed cell"))
    }
}

#[pymethods]
impl Placed {
    /// The cell that it shows.
    #[getter]
    fn cell(&self) -> PyResult<Cell> {
        let id = self.read(|i| i.cell)?;
        Ok(Cell::new(self.shared.clone(), id))
    }

    /// Its own name, or `None`.
    #[getter]
    fn name(&self) -> PyResult<Option<String>> {
        self.read(|i| i.name.clone())
    }

    /// Where the origin of the cell is, as `(x, y)`.
    #[getter]
    fn at(&self) -> PyResult<At> {
        self.read(|i| self.shared.unit.at(i.transform.offset))
    }

    /// How far it is turned anticlockwise, in degrees.
    #[getter]
    fn rotate(&self) -> PyResult<i64> {
        self.read(|i| turn(i.transform.orient).0)
    }

    /// Whether it was turned upside down, as in a mirror, before it was rotated.
    #[getter]
    fn mirror(&self) -> PyResult<bool> {
        self.read(|i| turn(i.transform.orient).1)
    }

    /// How many there are side by side.
    #[getter]
    fn columns(&self) -> PyResult<u32> {
        self.read(|i| i.array.map_or(1, |a| a.columns))
    }

    /// How many there are above each other.
    #[getter]
    fn rows(&self) -> PyResult<u32> {
        self.read(|i| i.array.map_or(1, |a| a.rows))
    }

    /// The smallest box around it, as `(x0, y0, x1, y1)`, or `None` if the cell
    /// is empty.
    #[getter]
    fn r#box(&self) -> PyResult<Option<Corners>> {
        let i = self.read(Clone::clone)?;
        let cell = self.shared.read(|lib| lib.bbox(i.cell));
        Ok(cell.map(|b| self.shared.unit.corners(i.area(&b))))
    }

    /// Moves it right by `dx` and up by `dy`.
    fn r#move(&self, dx: f64, dy: f64) -> PyResult<()> {
        let by = self.shared.unit.point((dx, dy))?;
        let mut t = self.read(|i| i.transform)?;
        t.offset = t.offset + by;
        self.shared
            .edit(|ed| ed.set_instance_transform(self.parent, self.id, t))
    }

    /// Takes it out of the cell. The cell that it shows stays in the design,
    /// unless it is a transistor or contacts that nothing else uses.
    fn remove(&self) -> PyResult<()> {
        self.shared.edit(|ed| {
            let made = made_with(ed.library(), self.parent, self.id);
            ed.remove_instance(self.parent, self.id)?;
            ed.delete_unused(&made);
            Ok(())
        })
    }

    /// Shows another cell in its place, for `Generator.change`.
    fn _show(&self, cell: &Cell) -> PyResult<()> {
        self.shared.edit(|ed| {
            let made = made_with(ed.library(), self.parent, self.id);
            ed.set_instance_cell(self.parent, self.id, cell.id())?;
            ed.delete_unused(&made);
            Ok(())
        })
    }

    fn __repr__(&self) -> String {
        match (self.cell().and_then(|c| c.name()), self.at()) {
            (Ok(name), Ok(at)) => format!("<Placed {name:?} at ({}, {})>", at.0, at.1),
            _ => "<Placed: removed>".into(),
        }
    }
}

/// The cell that is placed and all in it, but only those that a generator made.
fn made_with(lib: &Library, parent: CellId, id: InstanceId) -> Vec<CellId> {
    let placed = lib.cell(parent).and_then(|c| c.instance(id));
    let mut next: Vec<CellId> = placed.map(|i| i.cell).into_iter().collect();
    let mut out = Vec::new();
    while let Some(id) = next.pop() {
        let Some(cell) = lib.cell(id).filter(|_| !out.contains(&id)) else {
            continue;
        };
        if cell.generated().is_some() {
            out.push(id);
            next.extend(cell.uses());
        }
    }
    out
}
