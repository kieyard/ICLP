// SPDX-License-Identifier: GPL-2.0-or-later
//! A whole design.

use crate::cell::Cell;
use crate::region::Region;
use crate::units::Unit;
use crate::{error, warn};
use iclp_db::{CellId, Document, EditError, Editor, Library};
use iclp_tech::Technology;
use pyo3::exceptions::{PyKeyError, PyValueError};
use pyo3::prelude::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What the handles of one design share.
pub struct Shared {
    /// Nothing that holds this lock may call into Python.
    doc: Mutex<Document>,
    pub tech: Technology,
    pub unit: Unit,
    /// The file that it is saved to if no other is named.
    path: Mutex<Option<PathBuf>>,
    warnings: Vec<String>,
    /// How often it was changed.
    edits: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while it was held is reported where it happened. Edits that were
    // not finished are undone, so what is left is fine to use.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// Looks something up in the design.
    pub fn read<T>(&self, f: impl FnOnce(&Library) -> T) -> T {
        f(lock(&self.doc).library())
    }

    /// Changes the design, or leaves it as it was if `f` fails.
    pub fn edit<T>(
        &self,
        f: impl FnOnce(&mut Editor<'_>) -> Result<T, EditError>,
    ) -> Result<T, PyErr> {
        let mut doc = lock(&self.doc);
        let mut ed = doc.edit("Script");
        let done = f(&mut ed);
        match done {
            Ok(done) => {
                if !ed.is_unchanged() {
                    self.edits.fetch_add(1, Ordering::Relaxed);
                }
                ed.commit();
                Ok(done)
            }
            Err(e) => {
                ed.rollback();
                Err(self.explain(doc.library(), &e))
            }
        }
    }

    /// Why an edit isn't possible, with names in place of numbers.
    fn explain(&self, lib: &Library, e: &EditError) -> PyErr {
        let name = |id: &CellId| match lib.cell(*id) {
            Some(c) => format!("{:?}", c.name()),
            None => "a cell that is gone".into(),
        };
        match e {
            EditError::NoSuchCell(_) => gone("cell"),
            EditError::NoSuchShape { .. } => gone("shape"),
            EditError::NoSuchInstance { .. } => gone("placed cell"),
            EditError::NoSuchLabel { .. } => gone("label"),
            EditError::CellInUse { cell, used_by } => {
                let users: Vec<String> = used_by.iter().map(name).collect();
                error(format!(
                    "{} is still placed in {}",
                    name(cell),
                    users.join(", ")
                ))
            }
            EditError::RecursiveInstance { parent, child } => error(format!(
                "placing {} in {} would put a cell inside itself",
                name(child),
                name(parent)
            )),
            other => error(other),
        }
    }

    /// Checks that a layer can be drawn on.
    pub fn drawn(&self, layer: &str) -> PyResult<()> {
        if self.tech.layer(layer).is_some() {
            return Ok(());
        }
        let derived = self.tech.any_layer(layer).is_some();
        let names: Vec<&str> = self.tech.layers.iter().map(|l| l.name.as_str()).collect();
        Err(PyValueError::new_err(format!(
            "{} {layer:?}. The layers to draw on are: {}",
            match derived {
                true => "ICLP works out where this layer is, so you can't draw on it:",
                false => "there is no layer called",
            },
            names.join(", ")
        )))
    }
}

/// The error for something that was removed.
pub fn gone(what: &str) -> PyErr {
    error(format!("this {what} was removed from the design"))
}

/// A chip design: cells that hold layouts, for one technology.
///
/// `Design("iclp-edu")` starts an empty one, and `iclp.open(path)` reads one.
/// Get a cell with `design["inverter"]`, and go through them with
/// `for cell in design`.
///
/// Numbers are in lambda if the technology has one, and otherwise in
/// micrometres. `unit="um"` asks for micrometres whatever the technology is.
#[pyclass(frozen, module = "iclp")]
#[derive(Clone)]
pub struct Design(pub Arc<Shared>);

impl Design {
    fn cell(&self, id: CellId) -> Cell {
        Cell::new(self.0.clone(), id)
    }
}

#[pymethods]
impl Design {
    #[new]
    #[pyo3(signature = (technology="iclp-edu", *, unit=None, name="design"))]
    fn new(technology: &str, unit: Option<&str>, name: &str) -> PyResult<Design> {
        let tech = iclp_io::technology(technology).map_err(error)?;
        let unit = Unit::new(unit, &tech)?;
        let lib = Library::new(name, tech.dbu_per_micron).with_technology(&tech.name);
        Ok(Design(Arc::new(Shared {
            doc: Mutex::new(Document::new(lib)),
            unit,
            tech,
            path: Mutex::new(None),
            warnings: Vec::new(),
            edits: AtomicU64::new(0),
        })))
    }

    /// The name of its technology.
    #[getter]
    fn technology(&self) -> &str {
        &self.0.tech.name
    }

    /// What 1 means: `"lambda"` or `"um"`.
    #[getter]
    fn unit(&self) -> &'static str {
        self.0.unit.name
    }

    /// The layers that can be drawn on, from the bottom of the chip upwards.
    #[getter]
    fn layers(&self) -> Vec<String> {
        self.0.tech.layers.iter().map(|l| l.name.clone()).collect()
    }

    /// The kinds of transistor.
    #[getter]
    fn devices(&self) -> Vec<String> {
        self.0.tech.devices.iter().map(|d| d.name.clone()).collect()
    }

    /// What was skipped or changed when the file was read.
    #[getter]
    fn warnings(&self) -> Vec<String> {
        self.0.warnings.clone()
    }

    /// All of its cells.
    #[getter]
    fn cells(&self) -> Vec<Cell> {
        let ids: Vec<CellId> = self.0.read(|lib| lib.cells().map(|(id, _)| id).collect());
        ids.into_iter().map(|id| self.cell(id)).collect()
    }

    /// The cell that isn't placed in any other. It is an error if there isn't
    /// exactly one.
    #[getter]
    fn top(&self) -> PyResult<Cell> {
        let tops: Vec<(CellId, String)> = self.0.read(|lib| {
            let tops = lib.top_cells().into_iter();
            tops.filter_map(|id| Some((id, lib.cell(id)?.name().to_owned())))
                .collect()
        });
        match &tops[..] {
            [(id, _)] => Ok(self.cell(*id)),
            [] => Err(error("this design has no cells yet")),
            many => {
                let names: Vec<&str> = many.iter().map(|t| t.1.as_str()).collect();
                Err(error(format!(
                    "this design has several top cells, so choose one by name: {}",
                    names.join(", ")
                )))
            }
        }
    }

    /// Adds an empty cell.
    fn new_cell(&self, name: &str) -> PyResult<Cell> {
        let id = self.0.edit(|ed| ed.create_cell(name))?;
        Ok(self.cell(id))
    }

    /// A region that covers these boxes, each `(x0, y0, x1, y1)`.
    #[pyo3(signature = (boxes=Vec::new()))]
    fn region(&self, boxes: Vec<(f64, f64, f64, f64)>) -> PyResult<Region> {
        let unit = self.0.unit;
        let rects: PyResult<Vec<_>> = boxes.into_iter().map(|b| unit.rect(b)).collect();
        Ok(Region {
            area: iclp_geom::Region::from_rects(rects?),
            unit,
        })
    }

    /// Writes the design. The end of the name says how: `.iclp`, `.gds`,
    /// `.oas` or `.cif`. Without a name, it goes back to the file that it came from, or
    /// that it was last saved to.
    #[pyo3(signature = (path=None))]
    fn save(&self, py: Python<'_>, path: Option<PathBuf>) -> PyResult<()> {
        let Some(path) = path.or_else(|| lock(&self.0.path).clone()) else {
            return Err(PyValueError::new_err(
                "say where to save it, such as design.save(\"adder.iclp\")",
            ));
        };
        if iclp_io::picture::PictureFormat::from_path(&path).is_some() {
            return Err(PyValueError::new_err(
                "a picture is of one cell, so use cell.picture(...)",
            ));
        }
        let save = || {
            self.0
                .read(|lib| iclp_io::save(lib, None, &self.0.tech, &path))
        };
        py.detach(save).map_err(error)?;
        *lock(&self.0.path) = Some(path);
        Ok(())
    }

    // For generators: see `generators.py`.

    /// An empty design in the same technology.
    fn _blank(&self) -> Design {
        let s = &self.0;
        let lib =
            s.read(|lib| Library::new("made", lib.dbu_per_micron()).with_technology(&s.tech.name));
        Design(Arc::new(Shared {
            doc: Mutex::new(Document::new(lib)),
            unit: s.unit,
            tech: s.tech.clone(),
            path: Mutex::new(None),
            warnings: Vec::new(),
            edits: AtomicU64::new(0),
        }))
    }

    /// Copies a cell of another design. One that is the same is used as it is.
    fn _bring(&self, cell: &Cell) -> PyResult<Cell> {
        // A copy, so that the two designs are never locked at once.
        let from = cell.shared().read(Clone::clone);
        let id = self.0.edit(|ed| ed.import(&from, cell.id()))?;
        Ok(self.cell(id))
    }

    // The next three are for the console of the app: see `_app.py`.

    /// How often the design was changed.
    #[getter]
    fn _edits(&self) -> u64 {
        self.0.edits.load(Ordering::Relaxed)
    }

    /// Takes over what is in a file, which is another version of this design.
    fn _take(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        py.detach(|| {
            let to = iclp_io::native::load(&path).map_err(error)?;
            self.0.edit(|ed| ed.adopt(&to.library))
        })
    }

    /// Writes the design to a file, but `save()` still goes where it did.
    fn _give(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        py.detach(|| self.0.read(|lib| iclp_io::native::save(lib, &path)))
            .map_err(error)
    }

    fn __getitem__(&self, name: &str) -> PyResult<Cell> {
        match self.0.read(|lib| lib.find_cell(name)) {
            Some(id) => Ok(self.cell(id)),
            None => Err(PyKeyError::new_err(format!(
                "there is no cell called {name:?}"
            ))),
        }
    }

    fn __contains__(&self, name: &str) -> bool {
        self.0.read(|lib| lib.find_cell(name)).is_some()
    }

    fn __len__(&self) -> usize {
        self.0.read(|lib| lib.cells().count())
    }

    fn __iter__(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyIterator>> {
        let cells = self.cells().into_pyobject(py)?;
        Ok(cells.try_iter()?.unbind())
    }

    // An empty design is still a design.
    fn __bool__(&self) -> bool {
        true
    }

    fn __eq__(&self, other: &Design) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    fn __hash__(&self) -> usize {
        Arc::as_ptr(&self.0).addr()
    }

    fn __repr__(&self) -> String {
        let n = self.__len__();
        let s = if n == 1 { "" } else { "s" };
        format!("<Design for {}: {n} cell{s}>", self.0.tech.name)
    }
}

/// Reads a design: `.iclp`, `.gds`, `.oas`, `.cif` or an old `.txt`.
///
/// `technology` is the name of one that comes with ICLP, or a file. Without it,
/// it is the one that the design was made for. Anything that had to be skipped
/// or changed is a Python warning, and is in `design.warnings`.
#[pyfunction]
#[pyo3(signature = (path, technology=None, *, unit=None))]
pub fn open(
    py: Python<'_>,
    path: PathBuf,
    technology: Option<&str>,
    unit: Option<&str>,
) -> PyResult<Design> {
    let (loaded, tech) = py
        .detach(|| iclp_io::open(&path, technology))
        .map_err(error)?;
    let unit = Unit::new(unit, &tech)?;
    for w in &loaded.warnings {
        warn(py, w)?;
    }
    let mut doc = Document::new(loaded.library);
    if doc.library().technology().is_none() {
        doc.set_technology(&tech.name);
    }
    // Old files can be read, but not written.
    let writable = !matches!(
        iclp_io::Format::from_path(&path),
        Ok(iclp_io::Format::Legacy)
    );
    Ok(Design(Arc::new(Shared {
        doc: Mutex::new(doc),
        tech,
        unit,
        path: Mutex::new(writable.then_some(path)),
        warnings: loaded.warnings,
        edits: AtomicU64::new(0),
    })))
}

/// The names of the technologies that come with ICLP.
#[pyfunction]
pub fn technologies() -> Vec<&'static str> {
    iclp_tech::BUNDLED.to_vec()
}
