// SPDX-License-Identifier: GPL-2.0-or-later
use super::deck::{Bench, EDGE, Kind, node};
use std::collections::HashMap;

/// The voltages and currents that a simulation gave.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Curves {
    /// Where the points are: the time in seconds, the voltage of the signal that
    /// was raised, or the number of the step that is held.
    pub at: Vec<f64>,
    /// The current out of the high supply, in amperes.
    pub supply: Vec<f64>,
    nets: HashMap<usize, Vec<f64>>,
}

impl Curves {
    /// Reads a file that ngspice wrote.
    pub fn from_raw(raw: &[u8]) -> Result<Curves, String> {
        let bad = || "ngspice's result could not be read.".to_owned();
        // The numbers are binary or text: ngspice for Windows writes text. Its
        // lines also end in two characters.
        let starts: [(&[u8], bool); 4] = [
            (b"\nBinary:\n", true),
            (b"\nBinary:\r\n", true),
            (b"\nValues:\n", false),
            (b"\nValues:\r\n", false),
        ];
        let found = starts.iter().filter_map(|(start, binary)| {
            let i = raw.windows(start.len()).position(|w| w == *start)?;
            Some((i, i + start.len(), *binary))
        });
        let (head, body, binary) = found.min().ok_or_else(bad)?;
        let head = String::from_utf8_lossy(&raw[..head]);
        let number = |key: &str| {
            let line = head.lines().find_map(|l| l.strip_prefix(key))?;
            line.trim().parse::<usize>().ok()
        };
        let count = number("No. Variables:")
            .filter(|n| *n > 0)
            .ok_or_else(bad)?;
        let points = number("No. Points:").ok_or_else(bad)?;
        let names: Vec<&str> = head
            .lines()
            .skip_while(|l| l.trim() != "Variables:")
            .skip(1)
            .filter_map(|l| l.split_whitespace().nth(1))
            .collect();
        let body = &raw[body..];
        // Every number takes at least this much, so a wrong count is found before
        // making room for it.
        let each = if binary { 8 } else { 2 };
        let size = count.checked_mul(points).and_then(|n| n.checked_mul(each));
        if names.len() != count || points == 0 || size.is_none_or(|s| body.len() < s) {
            return Err(bad());
        }
        let mut columns = vec![Vec::with_capacity(points); count];
        if binary {
            for row in body.chunks_exact(8 * count).take(points) {
                for (column, v) in columns.iter_mut().zip(row.as_chunks::<8>().0) {
                    column.push(f64::from_le_bytes(*v));
                }
            }
        } else {
            let text = std::str::from_utf8(body).map_err(|_| bad())?;
            let mut words = text.split_whitespace();
            for point in 0..points {
                // Each point starts with its number.
                if words.next().and_then(|w| w.parse().ok()) != Some(point) {
                    return Err(bad());
                }
                for column in &mut columns {
                    let value = words.next().and_then(|w| w.parse().ok());
                    column.push(value.ok_or_else(bad)?);
                }
            }
        }
        let mut out = Curves::default();
        for (i, (name, values)) in names.iter().zip(columns).enumerate() {
            let name = name.to_lowercase();
            let net = name.strip_prefix("v(n").and_then(|n| n.strip_suffix(')'));
            if i == 0 {
                out.at = values;
            } else if name == "i(vsupply)" {
                // SPICE counts the current into a source.
                out.supply = values.iter().map(|v| -v).collect();
            } else if let Some(net) = net.and_then(|n| n.parse().ok()) {
                debug_assert_eq!(format!("v({})", node(net)), name);
                out.nets.insert(net, values);
            }
        }
        Ok(out)
    }

    /// The voltage of a wire at every point, if it isn't a supply.
    pub fn net(&self, net: usize) -> Option<&[f64]> {
        self.nets.get(&net).map(Vec::as_slice)
    }

    /// The value of a curve between its points.
    pub fn value(&self, curve: &[f64], at: f64) -> f64 {
        let i = self.at.partition_point(|x| *x < at);
        let last = curve.len().min(self.at.len()).saturating_sub(1);
        if i == 0 || i > last {
            return curve.get(i.min(last)).copied().unwrap_or(0.0);
        }
        let (x0, x1) = (self.at[i - 1], self.at[i]);
        let part = if x1 > x0 { (at - x0) / (x1 - x0) } else { 1.0 };
        curve[i - 1] + part * (curve[i] - curve[i - 1])
    }

    /// Every place where a curve passes `level`, and whether it goes up there.
    pub fn crossings(&self, curve: &[f64], level: f64) -> Vec<(f64, bool)> {
        let mut out = Vec::new();
        for i in 1..curve.len().min(self.at.len()) {
            let (a, b) = (curve[i - 1], curve[i]);
            if (a < level) != (b < level) {
                let x = self.at[i - 1] + (level - a) / (b - a) * (self.at[i] - self.at[i - 1]);
                out.push((x, b > a));
            }
        }
        out
    }
}

/// A wire going from one level to the other because an input did.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// The wire.
    pub net: usize,
    /// It goes from 0 to 1.
    pub rises: bool,
    /// The step in which it happens.
    pub step: usize,
    /// The drives that changed at the start of the step.
    pub causes: Vec<usize>,
    /// When the inputs were halfway.
    pub from: f64,
    /// When the wire was halfway.
    pub to: f64,
    /// How long it took from a tenth to nine tenths of the way, if it got
    /// there.
    pub slope: Option<f64>,
}

impl Change {
    /// How long it took from the input to the wire. It can be less than 0, as a
    /// strong gate starts before a slow input is halfway.
    pub fn delay(&self) -> f64 {
        self.to - self.from
    }
}

/// Finds when each wire changed for good in every step.
pub fn changes(curves: &Curves, bench: &Bench, nets: &[usize], supply: f64) -> Vec<Change> {
    let Kind::Steps(length) = bench.kind else {
        return Vec::new();
    };
    let half = supply / 2.0;
    let mut out = Vec::new();
    for step in 1..bench.steps() {
        let (start, end) = (step as f64 * length, (step + 1) as f64 * length);
        let changed = |d: &super::Drive| d.levels.get(step) != d.levels.get(step - 1);
        let drives = bench.drives.iter().enumerate();
        let causes: Vec<usize> = drives.filter(|d| changed(d.1)).map(|d| d.0).collect();
        for net in nets {
            let Some(curve) = curves.net(*net) else {
                continue;
            };
            let inside = |x: f64| (start..=end).contains(&x);
            let rises = curves.value(curve, end) > half;
            if (curves.value(curve, start) > half) == rises {
                continue;
            }
            let all = curves.crossings(curve, half);
            let Some(to) = all.iter().map(|c| c.0).rfind(|x| inside(*x)) else {
                continue;
            };
            let near = |part: f64, before: bool| {
                let level = supply * if rises { part } else { 1.0 - part };
                let all = curves.crossings(curve, level).into_iter();
                let mut all = all.filter(|c| c.1 == rises && inside(c.0)).map(|c| c.0);
                match before {
                    true => all.rfind(|x| *x <= to),
                    false => all.find(|x| *x >= to),
                }
            };
            out.push(Change {
                net: *net,
                rises,
                step,
                causes: causes.clone(),
                from: start + EDGE / 2.0,
                to,
                slope: near(0.1, true).zip(near(0.9, false)).map(|(a, b)| b - a),
            });
        }
    }
    out
}

/// How it went when a memory cell was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// The word line went up here.
    pub from: f64,
    /// The bit line that the cell pulls to 0, and when it was halfway, if it got
    /// there.
    pub line: (usize, Option<f64>),
    /// The wire inside the cell that holds the 0, when it was highest, and how
    /// high that was.
    pub lifted: (usize, f64, f64),
}

/// Finds the steps in which [`Bench::write_and_read`] reads the cell. `inside`
/// has the wires that hold the bit, in the order of the bit lines.
pub fn readings(curves: &Curves, bench: &Bench, inside: [usize; 2], supply: f64) -> Vec<Reading> {
    let Kind::Steps(length) = bench.kind else {
        return Vec::new();
    };
    let [a, b, word] = &bench.drives[..] else {
        return Vec::new();
    };
    let half = supply / 2.0;
    let reads = |s: &usize| word.levels[*s] && a.lets_go.get(*s) == Some(&true);
    let one = |step: usize| {
        let (start, end) = (step as f64 * length, (step + 1) as f64 * length);
        let held = inside.map(|n| curves.net(n));
        let low = usize::from(curves.value(held[0]?, start) > half);
        let points = curves.at.iter().zip(held[low]?);
        let inside_step = points.filter(|(x, _)| (start..=end).contains(*x));
        let (at, most) = inside_step.max_by(|a, b| a.1.total_cmp(b.1))?;
        let line = [a, b][low].nets[0];
        let mut falls = curves.crossings(curves.net(line)?, half).into_iter();
        Some(Reading {
            from: start + EDGE / 2.0,
            line: (
                line,
                falls
                    .find(|c| !c.1 && (start..=end).contains(&c.0))
                    .map(|c| c.0),
            ),
            lifted: (inside[low], *at, *most),
        })
    };
    let steps = (0..bench.steps()).filter(reads);
    steps.filter_map(one).collect()
}

/// Whether any of these wires was still moving when a step ended.
pub fn unsettled(curves: &Curves, bench: &Bench, nets: &[usize], supply: f64) -> bool {
    let Kind::Steps(length) = bench.kind else {
        return false;
    };
    let moves = |net: &usize, step: usize| {
        let end = (step + 1) as f64 * length;
        let value = |x| curves.net(*net).map_or(0.0, |c| curves.value(c, x));
        (value(end) - value(end - length / 20.0)).abs() > supply / 100.0
    };
    (0..bench.steps()).any(|s| nets.iter().any(|n| moves(n, s)))
}

/// Where a wire goes from one level to the other while an input is raised.
#[derive(Debug, Clone, PartialEq)]
pub struct Threshold {
    /// The wire.
    pub net: usize,
    /// It goes from 0 to 1.
    pub rises: bool,
    /// The voltage of the input when the wire is halfway.
    pub at: f64,
}

/// Finds the switching thresholds of these wires.
pub fn thresholds(curves: &Curves, nets: &[usize], supply: f64) -> Vec<Threshold> {
    let mut out = Vec::new();
    for net in nets {
        let curve = curves.net(*net).unwrap_or(&[]);
        for (at, rises) in curves.crossings(curve, supply / 2.0) {
            out.push(Threshold {
                net: *net,
                rises,
                at,
            });
        }
    }
    out
}

/// The energy taken from the supply between two times, in joules, and the
/// highest current.
pub fn supplied(curves: &Curves, from: f64, to: f64, supply: f64) -> (f64, f64) {
    let (mut charge, mut most) = (0.0, 0.0f64);
    for i in 1..curves.at.len().min(curves.supply.len()) {
        let (a, b) = (curves.at[i - 1], curves.at[i]);
        if a >= from && b <= to {
            charge += (b - a) * (curves.supply[i - 1] + curves.supply[i]) / 2.0;
            most = most.max(curves.supply[i]);
        }
    }
    (charge * supply, most)
}
