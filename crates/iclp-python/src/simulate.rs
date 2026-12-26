// SPDX-License-Identifier: GPL-2.0-or-later
//! Trying a circuit out.

use crate::design::Shared;
use crate::error;
use iclp_extract::Circuit;
use iclp_sim::spice::{Bench, Kind, Ngspice, RunError, changes, every_combination, unsettled};
use iclp_sim::{Formula, Level, Pins};
use iclp_tech::Technology;
use pyo3::exceptions::{PyKeyError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// The level of a wire: 0 or 1, or `"X"` if it can't be known and `"Z"` if
/// nothing drives it.
#[derive(Debug, Clone, Copy, PartialEq, IntoPyObject)]
pub enum Value {
    Bit(u8),
    Other(&'static str),
}

impl From<Level> for Value {
    fn from(l: Level) -> Value {
        match l.bit() {
            Some(b) => Value::Bit(b.into()),
            None => Value::Other(l.symbol()),
        }
    }
}

/// The levels of wires, by name.
pub type Levels = BTreeMap<String, Value>;

/// Levels from a script: `{"A<0>": 1}` for names that Python can't have as
/// keywords, and `B=0` for the rest. `None` lets go of an input.
pub fn levels(
    dict: Option<&Bound<'_, PyDict>>,
    keywords: Option<&Bound<'_, PyDict>>,
) -> PyResult<Vec<(String, Option<bool>)>> {
    let mut out = Vec::new();
    for all in [dict, keywords].into_iter().flatten() {
        for (name, level) in all {
            let name: String = name.extract()?;
            let level = match level.extract::<Option<i64>>() {
                Ok(None) => None,
                Ok(Some(0)) => Some(false),
                Ok(Some(1)) => Some(true),
                _ => {
                    return Err(PyValueError::new_err(format!(
                        "{name} can be 0, 1 or None, not {level}"
                    )));
                }
            };
            out.push((name, level));
        }
    }
    Ok(out)
}

/// How quick a circuit is, by ICLP's own estimate. Times are in nanoseconds.
#[pyclass(frozen, module = "iclp")]
pub struct Speed {
    speed: iclp_sim::Speed,
    lines: Vec<String>,
    path: Vec<String>,
}

impl Speed {
    pub fn new(circuit: &Circuit, tech: &Technology) -> Result<Speed, String> {
        let speed = iclp_sim::Speed::new(circuit, tech)?;
        let path = speed.path.iter().map(|s| circuit.nets.name(s.net));
        Ok(Speed {
            lines: speed.describe(circuit),
            path: path.collect(),
            speed,
        })
    }
}

#[pymethods]
impl Speed {
    /// The shortest time from one tick of the clock to the next, or None if there
    /// is no clock.
    #[getter]
    fn period(&self) -> Option<f64> {
        Some(self.speed.clocked.as_ref()?.period * 1e9)
    }

    /// How long the outputs take, from a tick of the clock or without one from a
    /// change of the inputs.
    #[getter]
    fn ready(&self) -> f64 {
        self.speed.ready * 1e9
    }

    /// How long before a tick the inputs have to be still.
    #[getter]
    fn setup(&self) -> Option<f64> {
        Some(self.speed.clocked.as_ref()?.setup.as_ref()?.1 * 1e9)
    }

    /// How long after a tick they have to stay so.
    #[getter]
    fn hold(&self) -> Option<f64> {
        Some(self.speed.clocked.as_ref()?.hold.as_ref()?.1 * 1e9)
    }

    /// The wires that the slowest signal goes through.
    #[getter]
    fn path(&self) -> Vec<String> {
        self.path.clone()
    }

    fn __str__(&self) -> String {
        self.lines.join("\n")
    }

    fn __repr__(&self) -> String {
        match self.period() {
            Some(p) => format!("<Speed: a tick every {p:.3} ns>"),
            None => format!("<Speed: ready after {:.3} ns>", self.ready()),
        }
    }
}

/// A truth table: what the outputs are for every combination of the inputs.
/// `print(table)` shows it.
#[pyclass(frozen, module = "iclp")]
pub struct TruthTable(pub iclp_sim::TruthTable);

impl TruthTable {
    fn row(&self, r: usize) -> Levels {
        let (pins, row) = (&self.0.pins, &self.0.rows[r]);
        let inputs = pins.inputs.iter().zip(&row.inputs);
        let inputs = inputs.map(|(p, b)| (p.name.clone(), Value::Bit((*b).into())));
        let outputs = pins.outputs.iter().zip(&row.outputs);
        let outputs = outputs.map(|(p, l)| (p.name.clone(), Value::from(*l)));
        inputs.chain(outputs).collect()
    }

    fn output(&self, name: &str) -> PyResult<usize> {
        let same = |p: &iclp_sim::Pin| p.name.eq_ignore_ascii_case(name);
        let found = self.0.pins.outputs.iter().position(same);
        found.ok_or_else(|| PyKeyError::new_err(format!("there is no output called {name}")))
    }
}

#[pymethods]
impl TruthTable {
    /// The names of the inputs.
    #[getter]
    fn inputs(&self) -> Vec<String> {
        self.0.pins.inputs.iter().map(|p| p.name.clone()).collect()
    }

    /// The names of the outputs.
    #[getter]
    fn outputs(&self) -> Vec<String> {
        self.0.pins.outputs.iter().map(|p| p.name.clone()).collect()
    }

    /// The rows, each a dict from the names of the inputs and outputs to their
    /// levels.
    #[getter]
    fn rows(&self) -> Vec<Levels> {
        (0..self.0.rows.len()).map(|r| self.row(r)).collect()
    }

    /// The rows where an output isn't what a formula says, such as
    /// `table.wrong("Y = not (A and B)")`. An empty list means that it is right.
    fn wrong(&self, formula: &str) -> PyResult<Vec<Levels>> {
        let (name, formula) = Formula::parse_assignment(formula).map_err(PyValueError::new_err)?;
        let output = self.output(&name)?;
        let want = self.0.expected(&formula).map_err(PyValueError::new_err)?;
        let rows = self.0.rows.iter().zip(want).enumerate();
        let wrong = rows.filter(|(_, (row, want))| row.outputs[output].bit() != Some(*want));
        Ok(wrong.map(|(r, _)| self.row(r)).collect())
    }

    /// The name of the gate that makes an output, such as `"NAND"`, or `None` if
    /// it isn't a common one.
    fn gate(&self, output: &str) -> PyResult<Option<&'static str>> {
        Ok(self.0.gate(self.output(output)?))
    }

    fn __len__(&self) -> usize {
        self.0.rows.len()
    }

    fn __str__(&self) -> String {
        let header = self.0.header();
        let line = |c| if c == '|' { '+' } else { '-' };
        let mut out = vec![header.clone(), header.chars().map(line).collect()];
        out.extend((0..self.0.rows.len()).map(|r| self.0.line(r)));
        let lines: Vec<&str> = out.iter().map(|l| l.trim_end()).collect();
        lines.join("\n")
    }

    fn __repr__(&self) -> String {
        format!(
            "<TruthTable: {} -> {}>",
            self.inputs().join(", "),
            self.outputs().join(", ")
        )
    }
}

/// What a [`Simulator`] works with.
pub struct State {
    shared: Arc<Shared>,
    circuit: Circuit,
    /// What each net is called in a netlist.
    names: Vec<String>,
    pins: Pins,
    sim: iclp_sim::Simulator,
}

impl State {
    pub fn new(shared: Arc<Shared>, circuit: Circuit) -> State {
        let sim = iclp_sim::Simulator::new(&circuit, &shared.tech);
        State {
            pins: Pins::new(&circuit, &sim),
            names: iclp_extract::net_names(&circuit.nets),
            shared,
            circuit,
            sim,
        }
    }

    /// The wires with this label, or else the one that is called this in a
    /// netlist.
    fn nets(&self, name: &str) -> PyResult<Vec<usize>> {
        let labelled = |same: &dyn Fn(&str) -> bool| -> Vec<usize> {
            let nets = self.circuit.nets.iter().enumerate();
            let nets = nets.filter(|(_, n)| n.names.iter().any(|n| same(n)));
            nets.map(|(i, _)| i).collect()
        };
        let mut found = labelled(&|n| n == name);
        if found.is_empty() {
            found = labelled(&|n| n.eq_ignore_ascii_case(name));
        }
        if found.is_empty() {
            let mut names = self.names.iter();
            found.extend(names.position(|n| n.eq_ignore_ascii_case(name)));
        }
        match found.is_empty() {
            true => Err(PyKeyError::new_err(format!(
                "there is no wire called {name}"
            ))),
            false => Ok(found),
        }
    }
}

/// A simulator that treats transistors as switches. It remembers what came
/// before, so it can follow a latch.
///
/// `sim.set(A=1, B=0)` changes the inputs, and `sim["Y"]` is the level of a
/// wire: 0, 1, `"X"` if it can't be known, or `"Z"` if nothing drives it.
#[pyclass(frozen, module = "iclp")]
pub struct Simulator(Mutex<State>);

impl Simulator {
    pub fn new(state: State) -> Simulator {
        Simulator(Mutex::new(state))
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[pymethods]
impl Simulator {
    /// The names of the inputs: pins that nothing in the cell drives.
    #[getter]
    fn inputs(&self) -> Vec<String> {
        self.with(|s| s.pins.inputs.iter().map(|p| p.name.clone()).collect())
    }

    /// The levels of the outputs, as a dict.
    #[getter]
    pub fn outputs(&self) -> Levels {
        self.with(|s| {
            let pins = s.pins.outputs.iter();
            pins.map(|p| (p.name.clone(), s.sim.pin_level(p).into()))
                .collect()
        })
    }

    /// Changes inputs, all at the same moment: `sim.set(A=1, B=0)`, or
    /// `sim.set({"A<0>": 1})` for names that can't be keywords. `None` lets go of
    /// one.
    #[pyo3(signature = (levels=None, /, **inputs))]
    pub fn set(
        &self,
        py: Python<'_>,
        levels: Option<&Bound<'_, PyDict>>,
        inputs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let wanted = self::levels(levels, inputs)?;
        py.detach(|| {
            self.with(|s| {
                // Find them all first, so that a mistake changes nothing.
                let mut found = Vec::new();
                for (name, level) in &wanted {
                    for net in s.nets(name)? {
                        if s.sim.is_supply(net) {
                            return Err(PyValueError::new_err(format!(
                                "{name} is a supply, so it can't be changed"
                            )));
                        }
                        found.push((net, *level));
                    }
                }
                for (net, level) in found {
                    s.sim.set(net, level);
                }
                s.sim.settle();
                Ok(())
            })
        })
    }

    /// Takes a clock to 1 and back to 0, as often as `times` says. Without a name, it
    /// is the input called CLK, CK, CP or CLOCK.
    #[pyo3(signature = (times=1, *, clock=None))]
    fn tick(&self, py: Python<'_>, times: usize, clock: Option<&str>) -> PyResult<()> {
        py.detach(|| {
            self.with(|s| {
                let nets = match clock {
                    Some(name) => s.nets(name)?,
                    None => {
                        let clock = s.pins.clock().ok_or_else(|| {
                            PyValueError::new_err(
                                "there is no input called CLK; say which one is the clock",
                            )
                        })?;
                        s.pins.inputs[clock].nets.clone()
                    }
                };
                if nets.iter().any(|n| s.sim.is_supply(*n)) {
                    return Err(PyValueError::new_err("a supply can't be a clock"));
                }
                // It can only rise from 0.
                let first = nets.iter().any(|n| s.sim.held(*n).is_none());
                let levels = [true, false].repeat(times);
                for level in first.then_some(false).into_iter().chain(levels) {
                    nets.iter().for_each(|n| s.sim.set(*n, Some(level)));
                    s.sim.settle();
                }
                Ok(())
            })
        })
    }

    /// The number on wires such as S0 to S7: `sim.number("S")`. None if one of them
    /// isn't 0 or 1.
    fn number(&self, name: &str) -> PyResult<Option<u64>> {
        self.with(|s| {
            let bit = |i: usize| s.nets(&format!("{name}{i}"));
            let bits: Vec<Vec<usize>> = (0..64).map_while(|i| bit(i).ok()).collect();
            if bits.is_empty() {
                return Err(PyKeyError::new_err(format!(
                    "there is no wire called {name}0"
                )));
            }
            let level = |nets: &Vec<usize>| {
                iclp_sim::join_levels(nets.iter().map(|n| s.sim.level(*n))).bit()
            };
            let ones = bits.iter().enumerate();
            Ok(ones.map(|(i, b)| Some(u64::from(level(b)?) << i)).sum())
        })
    }

    /// Why a wire has its level, one sentence for each step.
    fn explain(&self, wire: &str) -> PyResult<Vec<String>> {
        self.with(|s| {
            let nets = s.nets(wire)?;
            Ok(iclp_sim::explain(
                &s.sim,
                nets[0],
                &s.circuit,
                &s.shared.tech,
            ))
        })
    }

    fn __getitem__(&self, wire: &str) -> PyResult<Value> {
        self.with(|s| {
            let levels = s.nets(wire)?.into_iter().map(|n| s.sim.level(n));
            Ok(iclp_sim::join_levels(levels).into())
        })
    }

    fn __repr__(&self) -> String {
        format!("<Simulator with inputs {}>", self.inputs().join(", "))
    }
}

/// How long an output took to follow the inputs.
#[pyclass(frozen, module = "iclp")]
pub struct Delay {
    /// The output.
    #[pyo3(get)]
    output: String,
    /// Whether it went from 0 to 1.
    #[pyo3(get)]
    rises: bool,
    /// The inputs that changed, as a dict from their names to their new levels.
    #[pyo3(get)]
    because: BTreeMap<String, u8>,
    /// The time from when the input was halfway to when the output was, in ps.
    #[pyo3(get)]
    ps: f64,
    /// The time that the output took from a tenth to nine tenths of the way, in
    /// ps, or `None` if it didn't get there.
    #[pyo3(get)]
    slope_ps: Option<f64>,
}

#[pymethods]
impl Delay {
    fn __repr__(&self) -> String {
        let goes = |up| if up { "rises" } else { "falls" };
        let causes = self.because.iter();
        let causes: Vec<String> = causes
            .map(|(n, l)| format!("{n} {}", goes(*l == 1)))
            .collect();
        format!(
            "<Delay: {} {} {:.1} ps after {}>",
            self.output,
            goes(self.rises),
            self.ps,
            causes.join(" and ")
        )
    }
}

/// Runs ngspice with every combination of the inputs.
pub fn delays(
    py: Python<'_>,
    circuit: &Circuit,
    tech: &Technology,
    load: f64,
    step: f64,
) -> PyResult<Vec<Delay>> {
    if !(0.05..=1e6).contains(&step) || !(0.0..=1e9).contains(&load) {
        return Err(PyValueError::new_err(
            "the step has to be at least 0.05 ns, and the load at least 0 fF",
        ));
    }
    let pins = Pins::new(circuit, &iclp_sim::Simulator::new(circuit, tech));
    if pins.inputs.is_empty() || pins.outputs.is_empty() {
        return Err(error("it needs pins for its inputs and its outputs"));
    }
    if pins.inputs.len() > 6 {
        return Err(error(
            "there are more than 6 inputs, which is too many to try them all",
        ));
    }
    let outputs: Vec<usize> = pins.outputs.iter().flat_map(|p| p.nets.clone()).collect();
    let bench = Bench {
        drives: every_combination(&pins),
        outputs: outputs.clone(),
        load: load * 1e-15,
        kind: Kind::Steps(step * 1e-9),
    };
    let deck = bench.deck(circuit, tech).map_err(error)?;
    // Ctrl+C stops ngspice too. The error waits here until it has.
    let stopped: Mutex<Option<PyErr>> = Mutex::new(None);
    let stop = || {
        let signal = Python::attach(|py| py.check_signals().err());
        let stop = signal.is_some();
        if stop {
            *stopped.lock().unwrap_or_else(PoisonError::into_inner) = signal;
        }
        stop
    };
    let curves = py.detach(|| -> Result<_, String> {
        let program = Ngspice::find(None)
            .ok_or("ngspice isn't installed. It is free: see https://ngspice.sourceforge.io")?;
        program
            .run(&deck, Duration::from_secs(600), &stop)
            .map_err(|e: RunError| e.to_string())
    });
    if let Some(signal) = stopped.into_inner().unwrap_or_else(PoisonError::into_inner) {
        return Err(signal);
    }
    let curves = curves.map_err(error)?;
    let supply = tech.supply.unwrap_or(0.0);
    if unsettled(&curves, &bench, &outputs, supply) {
        crate::warn(
            py,
            "an output was still changing when the next step began, so try a longer step",
        )?;
    }
    let found = changes(&curves, &bench, &outputs, supply).into_iter();
    Ok(found
        .map(|c| Delay {
            output: circuit.nets.name(c.net),
            rises: c.rises,
            because: c
                .causes
                .iter()
                .map(|i| {
                    let drive = &bench.drives[*i];
                    (drive.name.clone(), u8::from(drive.levels[c.step]))
                })
                .collect(),
            ps: c.delay() * 1e12,
            slope_ps: c.slope.map(|s| s * 1e12),
        })
        .collect())
}
