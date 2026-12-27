// SPDX-License-Identifier: GPL-2.0-or-later
//! One cell: drawing in it, and asking about it.

use crate::circuit::{Comparison, Net, Transistor, wanted};
use crate::design::{Design, Shared, gone};
use crate::parts::{Label, Placed, Shape, orientation};
use crate::problem::Problem;
use crate::region::Region;
use crate::simulate::{Delay, Levels, Simulator, Speed, State, TruthTable, delays, levels};
use crate::units::Corners;
use crate::{error, warn};
use iclp_db::{Array, CellId, Generated, Instance};
use iclp_edit::Stamp;
use iclp_extract::Circuit;
use iclp_gen::Part;
use iclp_geom::{Coord, Path, PathEnd, Point, Polygon, Transform};
use iclp_tech::{LayerIndex, RuleCheck, Severity};
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

/// A generator, its version, and what it was asked for.
type Made = (String, u32, BTreeMap<String, String>);

/// A part of a design with a name, such as a gate. It holds shapes and labels,
/// and other cells that are placed in it.
///
/// Make one with `design.new_cell("inverter")`, or get one that is there with
/// `design["inverter"]`.
#[pyclass(frozen, module = "iclp")]
#[derive(Clone)]
pub struct Cell {
    shared: Arc<Shared>,
    id: CellId,
}

impl Cell {
    pub fn new(shared: Arc<Shared>, id: CellId) -> Cell {
        Cell { shared, id }
    }

    pub fn id(&self) -> CellId {
        self.id
    }

    pub fn shared(&self) -> &Shared {
        &self.shared
    }

    fn read<T>(&self, f: impl FnOnce(&iclp_db::Cell) -> T) -> PyResult<T> {
        let found = self.shared.read(|lib| lib.cell(self.id).map(f));
        found.ok_or_else(|| gone("cell"))
    }

    fn draw(&self, layer: &str, shape: iclp_db::Shape) -> PyResult<Shape> {
        self.shared.drawn(layer)?;
        let id = self.shared.edit(|ed| {
            let layer = ed.layer(layer);
            ed.add_shape(self.id, layer, shape)
        })?;
        Ok(Shape::new(self.shared.clone(), self.id, id))
    }

    /// The least width that the rules allow for a wire.
    fn usual_width(&self, layer: &str) -> PyResult<Coord> {
        let l = self.shared.tech.layer(layer);
        let widths = self.shared.tech.rules.iter().filter_map(|r| match r.check {
            RuleCheck::Width {
                layer: on,
                min,
                along: None,
            } if Some(on) == l => Some(min),
            _ => None,
        });
        // A wire has a middle line, so its width is an even number.
        widths.max().map(|w| w + w % 2).ok_or_else(|| {
            PyValueError::new_err(format!(
                "there is no rule for the width of {layer}, so give the width"
            ))
        })
    }

    fn put(&self, part: &Part, at: (f64, f64), rotate: i64, mirror: bool) -> PyResult<Placed> {
        let t = Transform::new(orientation(rotate, mirror)?, self.shared.unit.point(at)?);
        let stamp = Stamp {
            name: part.cell_name(),
            generated: part.record(),
            shapes: part.draw(&self.shared.tech).map_err(error)?,
        };
        let id = self.shared.edit(|ed| {
            let cell = stamp.cell(ed)?;
            ed.add_instance(self.id, Instance::new(cell, t))
        })?;
        Ok(Placed::new(self.shared.clone(), self.id, id))
    }

    /// The circuit that is drawn, and a warning for layers that were left out.
    fn circuit(&self, py: Python<'_>) -> PyResult<Circuit> {
        self.read(|_| ())?;
        let shared = &self.shared;
        let out =
            py.detach(|| shared.read(|lib| iclp_schematic::laid_out(lib, self.id, &shared.tech)));
        self.left_out(py, &out.nets.unchecked)?;
        Ok(out)
    }

    fn left_out(&self, py: Python<'_>, layers: &[LayerIndex]) -> PyResult<()> {
        if layers.is_empty() {
            return Ok(());
        }
        let names: Vec<&str> = layers
            .iter()
            .map(|l| self.shared.tech.layer_name(*l))
            .collect();
        warn(
            py,
            &format!(
                "ICLP can't check slanted edges yet, so these layers were left out: {}",
                names.join(", ")
            ),
        )
    }

    fn region_of(&self, area: iclp_geom::Region) -> Region {
        Region {
            area,
            unit: self.shared.unit,
        }
    }

    /// What one of the script's own checks finds.
    fn own(&self, check: &Bound<'_, PyAny>, out: &mut Vec<Problem>) -> PyResult<()> {
        let text = |name: &str| -> Option<String> {
            let found = check.getattr(name).ok()?.extract::<String>().ok()?;
            // A docstring goes on for several lines, with spaces before them.
            Some(found.split_whitespace().collect::<Vec<_>>().join(" "))
        };
        let rule = text("__name__").unwrap_or_else(|| "own".into());
        let about = text("__doc__").unwrap_or_else(|| "This check failed.".into());
        let found = check.call1((self.clone(),))?;
        if found.is_none() {
            return Ok(());
        }
        if let Ok(region) = found.cast::<Region>() {
            let pieces = region.get().area.components().into_iter();
            out.extend(pieces.map(|area| Problem {
                rule: rule.clone(),
                text: about.clone(),
                why: String::new(),
                fix: String::new(),
                advice: false,
                place: Some(self.region_of(area)),
            }));
            return Ok(());
        }
        let wrong = || {
            PyTypeError::new_err(format!(
                "the check {rule} should return a Region, a list of Problems, or None"
            ))
        };
        for p in found.try_iter().map_err(|_| wrong())? {
            let p = p?;
            out.push(p.cast::<Problem>().map_err(|_| wrong())?.get().clone());
        }
        Ok(())
    }
}

#[pymethods]
impl Cell {
    /// Its name. `cell.name = "other"` changes it.
    #[getter]
    pub fn name(&self) -> PyResult<String> {
        self.read(|c| c.name().to_owned())
    }

    #[setter]
    fn set_name(&self, name: &str) -> PyResult<()> {
        self.shared.edit(|ed| ed.rename_cell(self.id, name))
    }

    /// What made it and with which numbers, if a generator did.
    #[getter]
    fn _made(&self) -> PyResult<Option<Made>> {
        self.read(|c| {
            let g = c.generated()?;
            Some((g.generator.clone(), g.version, g.params.clone()))
        })
    }

    #[setter(_made)]
    fn set_made(&self, made: Made) -> PyResult<()> {
        let (generator, version, params) = made;
        let made = Generated {
            generator,
            version,
            params,
        };
        self.shared.edit(|ed| ed.set_generated(self.id, Some(made)))
    }

    /// The design that it is in.
    #[getter]
    fn design(&self) -> Design {
        Design(self.shared.clone())
    }

    /// The smallest box around everything in it, as `(x0, y0, x1, y1)`, or
    /// `None` if it is empty.
    #[getter]
    fn r#box(&self) -> PyResult<Option<Corners>> {
        self.read(|_| ())?;
        let b = self.shared.read(|lib| lib.bbox(self.id));
        Ok(b.map(|b| self.shared.unit.corners(b)))
    }

    /// Draws a box between two opposite corners.
    fn draw_box(&self, layer: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> PyResult<Shape> {
        let r = self.shared.unit.rect((x0, y0, x1, y1))?;
        self.draw(layer, iclp_db::Shape::Rect(r))
    }

    /// Draws a shape with these corners, each `(x, y)`.
    fn draw_polygon(&self, layer: &str, points: Vec<(f64, f64)>) -> PyResult<Shape> {
        let points: PyResult<Vec<Point>> = points
            .into_iter()
            .map(|p| self.shared.unit.point(p))
            .collect();
        let tidy = |p: Polygon| match p.is_manhattan() {
            true => p.simplified().filter(Polygon::is_simple),
            false => (p.area() > 0).then_some(p),
        };
        let p = Polygon::new(points?).and_then(tidy).ok_or_else(|| {
            PyValueError::new_err("a polygon needs at least 3 corners, and edges that don't cross")
        })?;
        self.draw(layer, iclp_db::Shape::Polygon(p))
    }

    /// Draws a wire along these points, each `(x, y)`.
    ///
    /// Without a width, it is as narrow as the rules allow. A wire goes on for
    /// half its width past its ends, unless `square_ends` is `False`.
    #[pyo3(signature = (layer, points, width=None, *, square_ends=true))]
    fn draw_wire(
        &self,
        layer: &str,
        points: Vec<(f64, f64)>,
        width: Option<f64>,
        square_ends: bool,
    ) -> PyResult<Shape> {
        self.shared.drawn(layer)?;
        let unit = self.shared.unit;
        let width = match width {
            Some(w) => unit.size_of("width", w)?,
            None => self.usual_width(layer)?,
        };
        let points: PyResult<Vec<Point>> = points.into_iter().map(|p| unit.point(p)).collect();
        let mut points = points?;
        points.dedup();
        let end = match square_ends {
            true => PathEnd::Square,
            false => PathEnd::Flush,
        };
        if width % 2 != 0 {
            return Err(PyValueError::new_err(
                "half of the width has to be a whole number of the smallest steps",
            ));
        }
        let p = Path::new(points, width, end).ok_or_else(|| {
            PyValueError::new_err("a wire needs at least 2 points, in different places")
        })?;
        self.draw(layer, iclp_db::Shape::Path(p))
    }

    /// Names the wire that is drawn on `layer` at `(x, y)`.
    ///
    /// A pin is a wire that other cells can connect to. The simulators use the
    /// pins as the inputs and outputs.
    #[pyo3(signature = (text, layer, x, y, *, pin=true))]
    fn label(&self, text: &str, layer: &str, x: f64, y: f64, pin: bool) -> PyResult<Label> {
        self.shared.drawn(layer)?;
        let at = self.shared.unit.point((x, y))?;
        let id = self.shared.edit(|ed| {
            let layer = ed.layer(layer);
            let text = text.to_owned();
            ed.add_label(
                self.id,
                iclp_db::Label {
                    layer,
                    text,
                    at,
                    pin,
                },
            )
        })?;
        Ok(Label::new(self.shared.clone(), self.id, id))
    }

    /// Places another cell of the same design in this one, with its origin at
    /// `at`.
    ///
    /// `mirror` turns it upside down, as in a mirror. Then `rotate` turns it
    /// anticlockwise, by 90, 180 or 270 degrees. For rows and columns, `pitch` is
    /// how far apart they are, as `(x, y)`. Without it, they go side by side.
    #[pyo3(signature = (cell, at=(0.0, 0.0), *, rotate=0, mirror=false, columns=1, rows=1, pitch=None, name=None))]
    #[expect(clippy::too_many_arguments, reason = "they are keywords in Python")]
    fn place(
        &self,
        cell: &Bound<'_, Cell>,
        at: (f64, f64),
        rotate: i64,
        mirror: bool,
        columns: u32,
        rows: u32,
        pitch: Option<(f64, f64)>,
        name: Option<String>,
    ) -> PyResult<Placed> {
        let other = cell.get();
        if !Arc::ptr_eq(&self.shared, &other.shared) {
            return Err(PyValueError::new_err(
                "that cell is in another design, and only cells of the same one can be placed",
            ));
        }
        let unit = self.shared.unit;
        let t = Transform::new(orientation(rotate, mirror)?, unit.point(at)?);
        let mut inst = Instance::new(other.id, t);
        inst.name = name;
        if (columns, rows) != (1, 1) {
            let pitch = match pitch {
                Some(p) => unit.point(p)?,
                None => {
                    let b = self.shared.read(|lib| lib.bbox(other.id));
                    let b = b.ok_or_else(|| {
                        PyValueError::new_err("that cell is empty, so give the pitch")
                    })?;
                    let b = t.apply_rect(&b);
                    Point::new(b.width(), b.height())
                }
            };
            let array = Array::new(columns, rows, pitch).ok_or_else(|| {
                PyValueError::new_err(format!(
                    "there can be from 1 to {} cells in the rows and columns",
                    Array::MOST
                ))
            })?;
            inst.array = Some(array);
        }
        let id = self.shared.edit(|ed| ed.add_instance(self.id, inst))?;
        Ok(Placed::new(self.shared.clone(), self.id, id))
    }

    /// Places a transistor that keeps the rules, with its middle at `at`.
    ///
    /// `kind` is one of `design.devices`. Without a width or a length, it is as
    /// small as the rules allow. `fingers` is how many gates share the work, each
    /// of them `width` wide.
    #[pyo3(signature = (kind, width=None, length=None, *, fingers=1, at=(0.0, 0.0), rotate=0, mirror=false))]
    #[expect(clippy::too_many_arguments, reason = "they are keywords in Python")]
    fn place_transistor(
        &self,
        kind: &str,
        width: Option<f64>,
        length: Option<f64>,
        fingers: u32,
        at: (f64, f64),
        rotate: i64,
        mirror: bool,
    ) -> PyResult<Placed> {
        let tech = &self.shared.tech;
        let (least_width, least_length) = iclp_gen::smallest(tech, kind).ok_or_else(|| {
            let names: Vec<&str> = tech.devices.iter().map(|d| d.name.as_str()).collect();
            PyValueError::new_err(format!(
                "there is no transistor called {kind:?}. The kinds are: {}",
                names.join(", ")
            ))
        })?;
        let size = |what, v: Option<f64>, least| match v {
            Some(v) => self.shared.unit.size_of(what, v),
            None => Ok(least),
        };
        let part = Part::Transistor {
            device: kind.to_owned(),
            width: size("width", width, least_width)?,
            length: size("length", length, least_length)?,
            fingers,
        };
        self.put(&part, at, rotate, mirror)
    }

    /// Places contacts or vias, with the layers that they join.
    ///
    /// `via` is the layer of the holes, such as `contact`, and `on` is the lower
    /// of the two layers that they join.
    #[pyo3(signature = (via, on, columns=1, rows=1, *, at=(0.0, 0.0), rotate=0, mirror=false))]
    #[expect(clippy::too_many_arguments, reason = "they are keywords in Python")]
    fn place_contacts(
        &self,
        via: &str,
        on: &str,
        columns: u32,
        rows: u32,
        at: (f64, f64),
        rotate: i64,
        mirror: bool,
    ) -> PyResult<Placed> {
        let part = Part::Holes {
            via: via.to_owned(),
            on: on.to_owned(),
            columns,
            rows,
        };
        self.put(&part, at, rotate, mirror)
    }

    /// Places contacts that join the silicon under a kind of transistor to its
    /// supply.
    #[pyo3(signature = (kind, columns=1, rows=1, *, at=(0.0, 0.0), rotate=0, mirror=false))]
    fn place_tap(
        &self,
        kind: &str,
        columns: u32,
        rows: u32,
        at: (f64, f64),
        rotate: i64,
        mirror: bool,
    ) -> PyResult<Placed> {
        let part = Part::Tap {
            device: kind.to_owned(),
            columns,
            rows,
        };
        self.put(&part, at, rotate, mirror)
    }

    /// The shapes that are drawn in it: all of them, those on one layer, or
    /// those with exactly this box around them, as `(x0, y0, x1, y1)`. Those in
    /// the cells that are placed in it aren't listed.
    #[pyo3(signature = (layer=None, *, r#box=None))]
    fn shapes(
        &self,
        layer: Option<&str>,
        r#box: Option<(f64, f64, f64, f64)>,
    ) -> PyResult<Vec<Shape>> {
        if let Some(layer) = layer {
            self.shared.drawn(layer)?;
        }
        let around = r#box.map(|b| self.shared.unit.rect(b)).transpose()?;
        self.read(|_| ())?;
        let ids = self.shared.read(|lib| {
            let only = layer.map(|l| lib.find_layer(l));
            let Some(cell) = lib.cell(self.id) else {
                return Vec::new();
            };
            let wanted = |on, s: &iclp_db::Shape| {
                only.is_none_or(|l| l == Some(on)) && around.is_none_or(|r| r == s.bbox())
            };
            let shapes = cell.shapes().filter(|(_, on, s)| wanted(*on, s));
            shapes.map(|(id, ..)| id).collect::<Vec<_>>()
        });
        let shape = |id| Shape::new(self.shared.clone(), self.id, id);
        Ok(ids.into_iter().map(shape).collect())
    }

    /// The labels in it: all of them, or those with this text or at this
    /// `(x, y)`.
    #[pyo3(signature = (text=None, *, at=None))]
    fn labels(&self, text: Option<&str>, at: Option<(f64, f64)>) -> PyResult<Vec<Label>> {
        let at = at.map(|p| self.shared.unit.point(p)).transpose()?;
        let ids: Vec<_> = self.read(|c| {
            let labels = c.labels();
            let labels = labels
                .filter(|(_, l)| text.is_none_or(|t| l.text == t) && at.is_none_or(|p| l.at == p));
            labels.map(|(id, _)| id).collect()
        })?;
        let label = |id| Label::new(self.shared.clone(), self.id, id);
        Ok(ids.into_iter().map(label).collect())
    }

    /// The cells that are placed in it: all of them, those that show the cell
    /// with this name, or those with their origin at this `(x, y)`.
    #[pyo3(signature = (name=None, *, at=None))]
    fn placed(&self, name: Option<&str>, at: Option<(f64, f64)>) -> PyResult<Vec<Placed>> {
        let at = at.map(|p| self.shared.unit.point(p)).transpose()?;
        self.read(|_| ())?;
        let ids: Vec<_> = self.shared.read(|lib| {
            let shows = |i: &Instance, n: &str| lib.cell(i.cell).is_some_and(|c| c.name() == n);
            let all = lib.cell(self.id).into_iter().flat_map(|c| c.instances());
            let all = all.filter(|(_, i)| {
                name.is_none_or(|n| shows(i, n)) && at.is_none_or(|p| i.transform.offset == p)
            });
            all.map(|(id, _)| id).collect()
        });
        let placed = |id| Placed::new(self.shared.clone(), self.id, id);
        Ok(ids.into_iter().map(placed).collect())
    }

    /// The area that a layer covers, in this cell and those placed in it. It can
    /// be a layer that ICLP works out, such as `gate`.
    fn region(&self, py: Python<'_>, layer: &str) -> PyResult<Region> {
        self.read(|_| ())?;
        let tech = &self.shared.tech;
        let index = tech
            .any_layer(layer)
            .ok_or_else(|| PyValueError::new_err(format!("there is no layer called {layer:?}")))?;
        let area = py.detach(|| {
            self.shared.read(|lib| {
                let drawn = |name: &str| match lib.find_layer(name) {
                    Some(l) => lib.region(self.id, l).ok(),
                    None => Some(iclp_geom::Region::new()),
                };
                tech.region(index, &drawn)
            })
        });
        area.map(|a| self.region_of(a)).ok_or_else(|| {
            error(format!(
                "{layer} has slanted edges here, which regions can't have yet"
            ))
        })
    }

    /// Takes the cell out of the design. It can't be placed anywhere.
    fn remove(&self) -> PyResult<()> {
        self.shared.edit(|ed| ed.delete_cell(self.id))
    }

    /// Checks it against the design rules, and gives the problems. An empty list
    /// means that it keeps them all.
    ///
    /// Your own checks can come along: functions that take the cell and return
    /// where it is wrong, as a `Region`. The name of the function is the name of
    /// the rule, and its docstring says what is wrong. A check can also return a
    /// list of `Problem`s, or `None` if all is well.
    #[pyo3(signature = (*checks))]
    fn check(&self, py: Python<'_>, checks: &Bound<'_, PyTuple>) -> PyResult<Vec<Problem>> {
        self.read(|_| ())?;
        let tech = &self.shared.tech;
        let report = py
            .detach(|| self.shared.read(|lib| iclp_drc::check(lib, self.id, tech)))
            .map_err(error)?;
        self.left_out(py, &report.unchecked)?;
        let problem = |v: &iclp_drc::Violation| {
            let rule = &tech.rules[v.rule];
            Problem {
                rule: rule.id.clone(),
                text: iclp_drc::describe(v, tech),
                why: rule.why.clone(),
                fix: rule.fix.clone(),
                advice: rule.severity != Severity::Error,
                place: Some(self.region_of(v.markers.iter().copied().collect())),
            }
        };
        let mut out: Vec<Problem> = report.violations.iter().map(problem).collect();
        for check in checks {
            self.own(&check, &mut out)?;
        }
        Ok(out)
    }

    /// The wires, each with everything that is joined to it.
    fn nets(&self, py: Python<'_>) -> PyResult<Vec<Net>> {
        let circuit = Arc::new(self.circuit(py)?);
        let names = iclp_extract::net_names(&circuit.nets).into_iter();
        let net = |(i, name)| Net::new(self.shared.clone(), circuit.clone(), name, i);
        Ok(names.enumerate().map(net).collect())
    }

    /// The transistors, by their numbers.
    fn transistors(&self, py: Python<'_>) -> PyResult<Vec<Transistor>> {
        let circuit = self.circuit(py)?;
        let names = iclp_extract::net_names(&circuit.nets);
        let all = circuit.in_order().into_iter();
        Ok(all
            .map(|(_, t)| Transistor::new(&self.shared, &names, t))
            .collect())
    }

    /// What is odd about the circuit: names that are joined or apart, labels
    /// that aren't on a wire, and gates that don't make a transistor.
    fn circuit_problems(&self, py: Python<'_>) -> PyResult<Vec<Problem>> {
        let circuit = self.circuit(py)?;
        Ok(crate::circuit::problems(&self.shared, &circuit))
    }

    /// The circuit as a SPICE netlist.
    fn spice(&self, py: Python<'_>) -> PyResult<String> {
        let circuit = self.circuit(py)?;
        let shared = &self.shared;
        Ok(shared.read(|lib| iclp_extract::spice(&circuit, lib, self.id, &shared.tech)))
    }

    /// The circuit as structural Verilog: that of its schematic, with a module for
    /// each cell in it, or else that of its layout.
    fn verilog(&self) -> PyResult<String> {
        let shared = &self.shared;
        let text = shared.read(|lib| iclp_verilog::write(lib, self.id, &shared.tech));
        text.map_err(error)
    }

    /// Whether it has a schematic.
    #[getter]
    fn has_schematic(&self) -> PyResult<bool> {
        self.read(|c| c.schematic().is_some())
    }

    /// Compares the layout with the circuit that it should be (LVS).
    ///
    /// `circuit` is one of `iclp.circuits()`, such as `"nand2"`, or a SPICE or
    /// Verilog file,
    /// or the text of one. Without it, it is the schematic of the cell.
    #[pyo3(signature = (circuit=None))]
    fn compare(&self, py: Python<'_>, circuit: Option<PathBuf>) -> PyResult<Comparison> {
        let mine = self.circuit(py)?;
        let theirs = wanted(&self.shared, self.id, &self.name()?, circuit)?;
        let tech = &self.shared.tech;
        let result = py.detach(|| iclp_extract::compare(&mine, &theirs, tech));
        Ok(Comparison::new(&self.shared, &mine, &result))
    }

    /// Tries every combination of the inputs.
    fn truth_table(&self, py: Python<'_>) -> PyResult<TruthTable> {
        let circuit = self.circuit(py)?;
        let tech = &self.shared.tech;
        py.detach(|| iclp_sim::TruthTable::new(&circuit, tech))
            .map(TruthTable)
            .map_err(error)
    }

    /// Estimates how quick it is, by trying many changes of the inputs. Needs no
    /// ngspice, and works for big circuits.
    fn speed(&self, py: Python<'_>) -> PyResult<Speed> {
        let circuit = self.circuit(py)?;
        let tech = &self.shared.tech;
        py.detach(|| Speed::new(&circuit, tech)).map_err(error)
    }

    /// A simulator with switches for transistors, for trying inputs one after
    /// another: `cell.simulator(A=1, B=0)`.
    #[pyo3(signature = (**inputs))]
    fn simulator(&self, py: Python<'_>, inputs: Option<&Bound<'_, PyDict>>) -> PyResult<Simulator> {
        let circuit = self.circuit(py)?;
        let state = State::new(self.shared.clone(), circuit);
        let sim = Simulator::new(state);
        sim.set(py, None, inputs)?;
        Ok(sim)
    }

    /// The outputs for these inputs: `cell.simulate(A=1, B=0)` gives a dict such
    /// as `{"Y": 1}`. Inputs that aren't given are floating.
    #[pyo3(signature = (**inputs))]
    fn simulate(&self, py: Python<'_>, inputs: Option<&Bound<'_, PyDict>>) -> PyResult<Levels> {
        Ok(self.simulator(py, inputs)?.outputs())
    }

    /// How long each output takes to follow the inputs, from ngspice, which has
    /// to be installed.
    ///
    /// `load` is what each output has to drive, in fF, and `step` is how long
    /// each combination of the inputs lasts, in ns.
    #[pyo3(signature = (*, load=iclp_sim::spice::LOAD_FF, step=iclp_sim::spice::STEP_NS))]
    fn delays(&self, py: Python<'_>, load: f64, step: f64) -> PyResult<Vec<Delay>> {
        let circuit = self.circuit(py)?;
        delays(py, &circuit, &self.shared.tech, load, step)
    }

    /// Draws the cell in a file, as `.svg` or `.png`.
    fn picture(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        self.read(|_| ())?;
        if iclp_io::picture::PictureFormat::from_path(&path).is_none() {
            return Err(PyValueError::new_err(
                "the name of a picture has to end in .svg or .png",
            ));
        }
        let shared = &self.shared;
        py.detach(|| shared.read(|lib| iclp_io::save(lib, Some(self.id), &shared.tech, &path)))
            .map_err(error)
    }

    /// Draws a state-flow diagram in a `.svg` file: which transistors are on for
    /// these inputs, and how the output `show` gets its level.
    #[pyo3(signature = (path, *, show=None, **inputs))]
    fn flow_picture(
        &self,
        py: Python<'_>,
        path: PathBuf,
        show: Option<&str>,
        inputs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        if path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("svg"))
        {
            return Err(PyValueError::new_err(
                "the name of a state-flow diagram has to end in .svg",
            ));
        }
        let mut set = Vec::new();
        for (name, level) in levels(None, inputs)? {
            let level = level
                .ok_or_else(|| PyValueError::new_err(format!("{name} has to be 0 or 1 here")))?;
            set.push(format!("{name}={}", u8::from(level)));
        }
        let circuit = self.circuit(py)?;
        let name = self.name()?;
        let tech = &self.shared.tech;
        let svg =
            iclp_sim::flow_diagram(&name, &circuit, tech, &set.join(","), show).map_err(error)?;
        std::fs::write(path, svg)?;
        Ok(())
    }

    fn __eq__(&self, other: &Cell) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared) && self.id == other.id
    }

    fn __hash__(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (Arc::as_ptr(&self.shared).addr(), self.id).hash(&mut h);
        h.finish()
    }

    fn __repr__(&self) -> String {
        match self.name() {
            Ok(name) => format!("<Cell {name:?}>"),
            Err(_) => "<Cell: removed>".into(),
        }
    }
}
