// SPDX-License-Identifier: GPL-2.0-or-later
//! The circuit that a layout makes.

use crate::design::Shared;
use crate::error;
use crate::problem::Problem;
use crate::region::Region;
use crate::units::{At, Number};
use iclp_db::{CellId, LabelId};
use iclp_extract::{Circuit, Known, Netlist, Problem as Odd};
use iclp_geom::Rect;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use std::path::PathBuf;
use std::sync::Arc;

/// A wire: everything that is joined together.
#[pyclass(frozen, module = "iclp")]
pub struct Net {
    shared: Arc<Shared>,
    circuit: Arc<Circuit>,
    /// Its name. A wire without a label has a number, such as `n1`, which is the
    /// same as in `cell.spice()`.
    #[pyo3(get)]
    name: String,
    index: usize,
}

impl Net {
    pub fn new(shared: Arc<Shared>, circuit: Arc<Circuit>, name: String, index: usize) -> Net {
        Net {
            shared,
            circuit,
            name,
            index,
        }
    }
}

#[pymethods]
impl Net {
    /// All the names that labels give it. More than one can be a short circuit.
    #[getter]
    fn names(&self) -> Vec<String> {
        let net = self.circuit.nets.net(self.index);
        net.map_or(Vec::new(), |n| n.names.clone())
    }

    /// Where it is on each layer, as a dict from the name of the layer to a
    /// `Region`.
    #[getter]
    fn regions(&self) -> std::collections::BTreeMap<String, Region> {
        let regions = self.circuit.nets.regions(self.index).into_iter();
        let unit = self.shared.unit;
        regions
            .map(|(l, area)| {
                let name = self.shared.tech.layer_name(l).to_owned();
                (name, Region { area, unit })
            })
            .collect()
    }

    fn __repr__(&self) -> String {
        format!("<Net {:?}>", self.name)
    }
}

/// A transistor, where a gate crosses diffusion.
#[pyclass(frozen, module = "iclp")]
pub struct Transistor {
    /// Its name, such as `M1`.
    #[pyo3(get)]
    name: String,
    /// What kind it is, such as `nmos`.
    #[pyo3(get)]
    kind: String,
    /// The wire at its gate.
    #[pyo3(get)]
    gate: String,
    /// The wire at its source.
    #[pyo3(get)]
    source: String,
    /// The wire at its drain.
    #[pyo3(get)]
    drain: String,
    /// How wide its channel is.
    #[pyo3(get)]
    width: Number,
    /// How long its channel is, from the source to the drain.
    #[pyo3(get)]
    length: Number,
    /// The middle of its channel, as `(x, y)`.
    #[pyo3(get)]
    at: At,
}

impl Transistor {
    pub fn new(shared: &Shared, names: &[String], t: &iclp_extract::Transistor) -> Transistor {
        let net = |n: usize| names[n].clone();
        let unit = shared.unit;
        let b = t.channel.bbox().unwrap_or(Rect::new(0, 0, 0, 0));
        let middle = |a: i64, b: i64| unit.real((a + b) as f64 / 2.0);
        Transistor {
            name: format!("M{}", t.number),
            kind: shared.tech.devices[t.device].name.clone(),
            gate: net(t.gate),
            source: net(t.source),
            drain: net(t.drain),
            width: unit.real(t.width),
            length: unit.real(t.length),
            at: (middle(b.x0, b.x1), middle(b.y0, b.y1)),
        }
    }
}

#[pymethods]
impl Transistor {
    fn __repr__(&self) -> String {
        format!(
            "<Transistor {}: {}, gate {:?}, from {:?} to {:?}>",
            self.name, self.kind, self.gate, self.source, self.drain
        )
    }
}

/// What is odd about a circuit.
pub fn problems(shared: &Shared, circuit: &Circuit) -> Vec<Problem> {
    let nets = &circuit.nets;
    let unit = shared.unit;
    let label = |id: LabelId| -> Option<Rect> {
        let at = nets.label(id)?.at;
        // A label is a place, and a region needs some area.
        let d = unit.size / 2;
        Some(Rect::new(at.x - d, at.y - d, at.x + d, at.y + d))
    };
    let mut out = Vec::new();
    for p in nets.problems() {
        let (rule, at) = match &p {
            Odd::Joined { a, b, .. } => ("joined", vec![*a, *b]),
            Odd::Apart { nets: apart, .. } => {
                let nets = apart.iter().filter_map(|n| nets.net(*n));
                ("apart", nets.flat_map(|n| n.labels.clone()).collect())
            }
            Odd::Stray(id) => ("stray", vec![*id]),
        };
        out.push(Problem {
            rule: rule.into(),
            text: p.title(nets),
            why: String::new(),
            fix: p.explain().into(),
            // Wires with one name can be joined outside the cell.
            advice: matches!(p, Odd::Apart { .. }),
            place: Some(Region {
                area: at.into_iter().filter_map(label).collect(),
                unit,
            }),
        });
    }
    out.extend(circuit.bad_gates.iter().map(|g| Problem {
        rule: "gate".into(),
        text: "This gate doesn't make a transistor.".into(),
        why: String::new(),
        fix: g.explain().into(),
        advice: false,
        place: Some(Region {
            area: g.channel.clone(),
            unit,
        }),
    }));
    out
}

/// The circuit that a layout should be: see `Cell.compare`.
pub fn wanted(
    shared: &Shared,
    cell: CellId,
    name: &str,
    circuit: Option<PathBuf>,
) -> PyResult<Netlist> {
    let tech = &shared.tech;
    let Some(circuit) = circuit else {
        let drawn = shared.read(|lib| {
            let has = lib.cell(cell).is_some_and(|c| c.schematic().is_some());
            has.then(|| iclp_schematic::circuit(lib, cell, tech))
        });
        return match drawn {
            Some(Ok(drawn)) => Ok(drawn.netlist),
            Some(Err(e)) => Err(error(format!("the schematic of {name}: {e}"))),
            None => Err(PyValueError::new_err(format!(
                "{name} has no schematic, so say what it should be, such as \"inverter\" or the \
                 name of a SPICE or Verilog file"
            ))),
        };
    };
    let text = circuit.to_string_lossy();
    if let Some(known) = Known::find(&text) {
        return known.netlist(tech).map_err(error);
    }
    if text.contains('\n') {
        let read = shared.read(|lib| iclp_verilog::wanted(&text, name, lib, tech));
        return read.map_err(error);
    }
    if !circuit.exists() {
        return Err(PyValueError::new_err(format!(
            "{text:?} is neither one of iclp.circuits() nor a file"
        )));
    }
    let bytes = std::fs::read(&circuit)?;
    let read = String::from_utf8_lossy(&bytes);
    shared
        .read(|lib| iclp_verilog::wanted(&read, name, lib, tech))
        .map_err(|e| error(format!("{text}: {e}")))
}

/// The circuits that `Cell.compare` knows by name.
#[pyfunction]
pub fn circuits() -> Vec<&'static str> {
    iclp_extract::KNOWN.iter().map(|k| k.name).collect()
}

/// Whether a layout is the circuit that it should be. `if comparison:` asks
/// whether they are the same.
#[pyclass(frozen, module = "iclp")]
pub struct Comparison {
    /// What is different. It is empty if they are the same.
    #[pyo3(get)]
    differences: Vec<Problem>,
    /// Things to know that aren't differences.
    #[pyo3(get)]
    notes: Vec<String>,
}

impl Comparison {
    pub fn new(shared: &Shared, mine: &Circuit, c: &iclp_extract::Comparison) -> Comparison {
        let differences = c.differences.iter().map(|d| {
            let channels = d.transistors.iter().map(|t| &mine.transistors[*t].channel);
            let transistors = channels.flat_map(|r| r.rects().collect::<Vec<_>>());
            let wires = d.nets.iter().flat_map(|n| mine.nets.regions(*n));
            let wires = wires.flat_map(|(_, r)| r.rects().collect::<Vec<_>>());
            let area: iclp_geom::Region = transistors.chain(wires).collect();
            Problem {
                rule: "compare".into(),
                text: d.title.clone(),
                why: String::new(),
                fix: d.advice.clone(),
                advice: false,
                place: (!area.is_empty()).then_some(Region {
                    area,
                    unit: shared.unit,
                }),
            }
        });
        Comparison {
            differences: differences.collect(),
            notes: c.notes.clone(),
        }
    }
}

#[pymethods]
impl Comparison {
    /// Whether they are the same circuit.
    #[getter]
    fn same(&self) -> bool {
        self.differences.is_empty()
    }

    fn __bool__(&self) -> bool {
        self.same()
    }

    fn __repr__(&self) -> String {
        match self.differences.len() {
            0 => "<Comparison: the same>".into(),
            1 => "<Comparison: 1 difference>".into(),
            n => format!("<Comparison: {n} differences>"),
        }
    }
}
