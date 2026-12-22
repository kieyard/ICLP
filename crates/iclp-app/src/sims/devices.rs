// SPDX-License-Identifier: GPL-2.0-or-later
//! Pictures of silicon, junctions and transistors.

use super::{FAINT, INK, LIT, METAL, POLY, Sheet, reading, shown};
use eframe::egui::{Align2, Color32, Pos2, Rect, Shape, Stroke, StrokeKind};
use iclp_academy::sim::{Sim, devices};

const SILICON: Color32 = Color32::from_gray(205);
const N_TYPE: Color32 = Color32::from_rgb(150, 205, 165);
const P_TYPE: Color32 = Color32::from_rgb(245, 215, 150);
const GLASS: Color32 = Color32::from_rgb(200, 225, 240);
const ELECTRON: Color32 = Color32::from_rgb(30, 80, 200);

fn block(s: &Sheet, x0: f32, y0: f32, x1: f32, y1: f32, fill: Color32) {
    s.painter.rect(
        s.rect(Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))),
        0.0,
        fill,
        Stroke::new(1.5 * s.scale, INK),
        StrokeKind::Middle,
    );
}

fn label(s: &Sheet, x: f32, y: f32, size: f32, text: impl ToString) {
    s.text(x, y, Align2::CENTER_CENTER, size, text);
}

/// A free electron: a filled dot with a minus sign.
fn electron(s: &Sheet, x: f32, y: f32) {
    s.painter.circle_filled(s.at(x, y), 6.0 * s.scale, ELECTRON);
    s.line(&[(x - 3.0, y), (x + 3.0, y)], 1.5, Color32::WHITE);
}

/// A hole: an empty circle with a plus sign.
fn hole(s: &Sheet, x: f32, y: f32) {
    s.painter.circle(
        s.at(x, y),
        6.0 * s.scale,
        Color32::WHITE,
        Stroke::new(1.5 * s.scale, POLY),
    );
    s.line(&[(x - 3.0, y), (x + 3.0, y)], 1.5, POLY);
    s.line(&[(x, y - 3.0), (x, y + 3.0)], 1.5, POLY);
}

fn key(s: &Sheet, y: f32) {
    electron(s, 200.0, y);
    s.text(212.0, y, Align2::LEFT_CENTER, 15.0, "free electron");
    hole(s, 345.0, y);
    s.text(357.0, y, Align2::LEFT_CENTER, 15.0, "hole");
}

fn arrow(s: &Sheet, from: (f32, f32), to: (f32, f32), color: Color32) {
    s.line(&[from, to], 3.0, color);
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let n = (dx * dx + dy * dy).sqrt().max(1e-3);
    let (ux, uy) = (dx / n * 9.0, dy / n * 9.0);
    s.painter.add(Shape::convex_polygon(
        vec![
            s.at(to.0 + ux, to.1 + uy),
            s.at(to.0 - uy, to.1 + ux),
            s.at(to.0 + uy, to.1 - ux),
        ],
        color,
        Stroke::NONE,
    ));
}

const COLUMNS: usize = 8;
const ROWS: usize = 5;

fn site(i: usize) -> (f32, f32) {
    let (c, r) = (i % COLUMNS, i / COLUMNS);
    (62.0 + c as f32 * 68.0, 50.0 + r as f32 * 68.0)
}

/// The crystal, with the atoms at these sites swapped for another kind.
fn lattice(s: &Sheet, swapped: &[usize], name: &str, fill: Color32) {
    for i in 0..COLUMNS * ROWS {
        let (x, y) = site(i);
        // Two electrons make each bond.
        if i % COLUMNS + 1 < COLUMNS {
            s.line(&[(x, y - 3.0), (x + 68.0, y - 3.0)], 1.5, FAINT);
            s.line(&[(x, y + 3.0), (x + 68.0, y + 3.0)], 1.5, FAINT);
        }
        if i / COLUMNS + 1 < ROWS {
            s.line(&[(x - 3.0, y), (x - 3.0, y + 68.0)], 1.5, FAINT);
            s.line(&[(x + 3.0, y), (x + 3.0, y + 68.0)], 1.5, FAINT);
        }
    }
    for i in 0..COLUMNS * ROWS {
        let (x, y) = site(i);
        let other = swapped.contains(&i);
        s.painter.circle(
            s.at(x, y),
            15.0 * s.scale,
            if other { fill } else { SILICON },
            Stroke::new(1.5 * s.scale, INK),
        );
        label(s, x, y, 14.0, if other { name } else { "Si" });
    }
}

/// Atoms spread around the picture, in the order they are used.
const SPREAD: [usize; 10] = [11, 29, 14, 24, 21, 1, 35, 6, 17, 39];

pub fn silicon(s: &Sheet, sim: &Sim) {
    lattice(s, &[], "", SILICON);
    // Real numbers are far too small to draw, so count on a log scale.
    let n = ((reading(sim, "pairs").log10() + 5.0) * 1.35).clamp(0.0, 10.0) as usize;
    for &i in SPREAD.iter().take(n) {
        let (x, y) = site(i);
        // The hole is left behind in the bond the electron came from.
        let side = if i % COLUMNS + 1 < COLUMNS { 1.0 } else { -1.0 };
        hole(s, x + 34.0 * side, y);
        electron(
            s,
            x + 30.0 * side,
            y + if i / COLUMNS + 1 < ROWS { 30.0 } else { -30.0 },
        );
    }
    key(s, 372.0);
}

pub fn doping(s: &Sheet, sim: &Sim) {
    let (kind, amount) = (sim.values()[0], sim.values()[1] as usize);
    let atoms = if kind == 0.0 { 0 } else { amount };
    let sites = &SPREAD[..atoms];
    let (name, fill) = if kind == 1.0 {
        ("P", N_TYPE)
    } else {
        ("B", P_TYPE)
    };
    lattice(s, sites, name, fill);
    for &i in sites {
        let (x, y) = site(i);
        if kind == 1.0 {
            electron(
                s,
                x + 30.0,
                y + if i / COLUMNS + 1 < ROWS { 30.0 } else { -30.0 },
            );
        } else {
            hole(s, x + 34.0, y);
        }
    }
    key(s, 372.0);
    let text = match (kind as usize, atoms) {
        (0, _) => "Pure silicon: hardly anything is free to move",
        (1, _) => "n-type: electrons carry the current",
        _ => "p-type: holes carry the current",
    };
    label(s, 300.0, 398.0, 17.0, text);
}

pub fn junction(s: &Sheet, sim: &Sim) {
    let volts = sim.values()[0];
    let half = reading(sim, "depletion") as f32 * 0.32;
    let (left, middle, right) = (60.0, 300.0, 540.0);
    let (top, bottom) = (90.0, 270.0);
    block(s, left, top, middle, bottom, P_TYPE);
    block(s, middle, top, right, bottom, N_TYPE);
    block(s, middle - half, top, middle + half, bottom, Color32::WHITE);
    s.dashed((middle, top), (middle, bottom), INK);
    label(s, 110.0, top - 18.0, 18.0, "p-type");
    label(s, 490.0, top - 18.0, 18.0, "n-type");
    label(
        s,
        middle,
        top - 18.0,
        16.0,
        format!("empty zone: {}", shown(sim, "depletion")),
    );
    for row in 0..4 {
        for col in 0..6 {
            let d = 18.0 + col as f32 * 37.0;
            let y = top + 24.0 + row as f32 * 44.0;
            if d < 240.0 - half - 8.0 {
                hole(s, left + d, y);
                electron(s, right - d, y);
            }
        }
    }
    let current = reading(sim, "current");
    if current > 0.001 {
        arrow(s, (230.0, 300.0), (370.0, 300.0), METAL);
        label(
            s,
            300.0,
            325.0,
            18.0,
            format!("Current: {}", shown(sim, "current")),
        );
    } else {
        label(s, 300.0, 325.0, 18.0, "Almost no current");
    }
    let way = if volts > 0.0 {
        "Pushed together (forward bias)"
    } else if volts < 0.0 {
        "Pulled apart (reverse bias)"
    } else {
        "No voltage"
    };
    label(s, 300.0, 360.0, 18.0, way);
}

/// The parts of an NMOS transistor seen from the side. Returns the gate's
/// left and right edges.
fn cross_section(s: &Sheet, gate: f32, oxide: f32) -> (f32, f32) {
    let (x0, x1) = (300.0 - gate / 2.0, 300.0 + gate / 2.0);
    block(s, 40.0, 210.0, 560.0, 350.0, P_TYPE);
    // Source and drain reach just under the edges of the gate.
    block(s, 90.0, 210.0, x0 + 4.0, 262.0, N_TYPE);
    block(s, x1 - 4.0, 210.0, 510.0, 262.0, N_TYPE);
    block(s, x0, 210.0 - oxide, x1, 210.0, GLASS);
    block(
        s,
        x0,
        150.0 - oxide,
        x1,
        210.0 - oxide,
        POLY.gamma_multiply(0.8),
    );
    label(s, (90.0 + x0) / 2.0, 236.0, 16.0, "source (n)");
    label(s, (x1 + 510.0) / 2.0, 236.0, 16.0, "drain (n)");
    (x0, x1)
}

pub fn mosfet(s: &Sheet, sim: &Sim) {
    let gate = sim.values()[0];
    let (x0, x1) = cross_section(s, 170.0, 12.0);
    label(s, 300.0, 168.0, 17.0, "gate (poly)");
    s.text(
        x1 + 8.0,
        192.0,
        Align2::LEFT_CENTER,
        14.0,
        "gate oxide (glass)",
    );
    label(s, 300.0, 336.0, 16.0, "body (p)");
    // The gate first pushes the holes away, then draws electrons in.
    let emptied = (gate / devices::V_TH).min(1.0) as f32 * 36.0;
    if emptied > 0.0 {
        s.painter.rect_filled(
            s.rect(Rect::from_min_max(
                Pos2::new(x0 + 5.0, 211.0),
                Pos2::new(x1 - 5.0, 211.0 + emptied),
            )),
            0.0,
            Color32::WHITE,
        );
    }
    for row in 0..3 {
        for col in 0..5 {
            let y = 222.0 + row as f32 * 26.0;
            if y > 216.0 + emptied {
                hole(s, x0 + 25.0 + col as f32 * 30.0, y);
            }
        }
    }
    let on = reading(sim, "on") == 1.0;
    if on {
        let n = 5 + ((gate - devices::V_TH) * 6.0) as usize;
        let pitch = (x1 - x0 - 10.0) / n as f32;
        let thick = 9.0 + 5.0 * ((gate - devices::V_TH) / 1.3) as f32;
        s.painter.rect_filled(
            s.rect(Rect::from_min_max(
                Pos2::new(x0 + 4.0, 211.0),
                Pos2::new(x1 - 4.0, 211.0 + thick),
            )),
            0.0,
            N_TYPE,
        );
        for i in 0..n {
            electron(s, x0 + 5.0 + (i as f32 + 0.5) * pitch, 218.0);
        }
        arrow(s, (x0 - 10.0, 298.0), (x1 + 2.0, 298.0), ELECTRON);
        label(s, 300.0, 314.0, 14.0, "electrons flow");
    }
    s.line(&[(300.0, 138.0), (300.0, 100.0)], 3.0, INK);
    label(s, 300.0, 84.0, 20.0, format!("{gate} V"));
    let text = if on {
        "On: a channel of electrons joins source and drain"
    } else if gate > 0.0 {
        "Off: the gate has pushed holes away, but there's no channel yet"
    } else {
        "Off: nothing joins source and drain"
    };
    label(s, 300.0, 380.0, 17.0, text);
}

pub fn device(s: &Sheet, sim: &Sim) {
    let v = sim.values();
    let (pmos, high, vdd) = (v[0] == 1.0, v[1] == 1.0, v[2] == 1.0);
    let on = reading(sim, "on") == 1.0;
    let wire = if on { METAL } else { INK };
    // The usual symbol: a gate beside a channel, and a bubble for PMOS.
    s.line(&[(120.0, 200.0), (300.0, 200.0), (300.0, 160.0)], 4.0, wire);
    s.line(&[(380.0, 160.0), (380.0, 200.0), (520.0, 200.0)], 4.0, wire);
    s.line(&[(290.0, 160.0), (390.0, 160.0)], 5.0, wire);
    s.line(&[(300.0, 144.0), (380.0, 144.0)], 5.0, INK);
    if pmos {
        s.painter.circle(
            s.at(340.0, 133.0),
            8.0 * s.scale,
            Color32::WHITE,
            Stroke::new(3.0 * s.scale, INK),
        );
        s.line(&[(340.0, 124.0), (340.0, 90.0)], 4.0, INK);
    } else {
        s.line(&[(340.0, 144.0), (340.0, 90.0)], 4.0, INK);
    }
    let name = if pmos { "PMOS" } else { "NMOS" };
    label(
        s,
        340.0,
        230.0,
        20.0,
        format!("{name}: {}", shown(sim, "on")),
    );
    let gate = if high {
        "Gate: 1 (1.8 V)"
    } else {
        "Gate: 0 (0 V)"
    };
    label(s, 340.0, 70.0, 18.0, gate);
    s.circle(120.0, 200.0, 6.0, if vdd { LIT } else { Color32::WHITE });
    label(
        s,
        110.0,
        230.0,
        18.0,
        if vdd { "VDD (1.8 V)" } else { "Ground (0 V)" },
    );
    s.circle(520.0, 200.0, 6.0, wire);
    label(s, 510.0, 230.0, 18.0, "Output");
    let out = reading(sim, "out");
    let text = if out < 0.0 {
        "Not connected".to_owned()
    } else {
        let strength = match (out == 0.0 || out == devices::VDD, vdd) {
            (true, false) => "a strong 0",
            (true, true) => "a strong 1",
            (false, false) => "a weak 0",
            (false, true) => "a weak 1",
        };
        format!("{}: {strength}", shown(sim, "out"))
    };
    label(s, 300.0, 310.0, 24.0, text);
}

pub fn curves(s: &Sheet, sim: &Sim) {
    let (w, l, gate) = (sim.values()[0], sim.values()[1], sim.values()[2]);
    // The layout from above, drawn to scale on the left.
    let k = 7.0;
    let (w2, l2) = (w as f32 * k / 2.0, l as f32 * k / 2.0);
    let (cx, cy) = (110.0, 190.0);
    block(s, cx - l2 - 24.0, cy - w2, cx + l2 + 24.0, cy + w2, N_TYPE);
    block(
        s,
        cx - l2,
        cy - w2 - 14.0,
        cx + l2,
        cy + w2 + 14.0,
        POLY.gamma_multiply(0.7),
    );
    label(s, cx, cy + w2 + 28.0, 15.0, format!("L = {l}λ"));
    s.text(
        cx - l2 - 30.0,
        cy,
        Align2::RIGHT_CENTER,
        15.0,
        format!("W =\n{w}λ"),
    );
    label(s, cx, 385.0, 15.0, "From above");

    let (left, right, top, bottom) = (270.0, 575.0, 50.0, 330.0);
    const MOST: f64 = 1600.0;
    let ratio = w / l;
    let at = |vd: f64, i: f64| {
        (
            left + (right - left) * (vd / devices::VDD) as f32,
            bottom - (bottom - top) * (i / MOST).min(1.0) as f32,
        )
    };
    let curve = |vg: f64| -> Vec<(f32, f32)> {
        (0..=60)
            .map(|i| f64::from(i) * devices::VDD / 60.0)
            .map(|vd| (vd, devices::nmos(ratio, vg, vd)))
            // Stop where the curve leaves the graph.
            .take_while(|(_, i)| *i <= MOST)
            .map(|(vd, i)| at(vd, i))
            .collect()
    };
    s.line(
        &[(left, top - 12.0), (left, bottom), (right, bottom)],
        2.0,
        INK,
    );
    for vg in [0.9, 1.2, 1.5, 1.8] {
        s.line(&curve(vg), 1.5, FAINT);
    }
    s.line(&curve(gate), 3.5, METAL);
    for i in [0.0, 400.0, 800.0, 1200.0, 1600.0] {
        let (x, y) = at(0.0, i);
        s.text(x - 6.0, y, Align2::RIGHT_CENTER, 13.0, i);
    }
    s.text(
        left,
        top - 18.0,
        Align2::CENTER_BOTTOM,
        14.0,
        "Current (µA)",
    );
    for v in [0.0, 0.6, 1.2, 1.8] {
        let (x, y) = at(v, 0.0);
        label(s, x, y + 14.0, 13.0, format!("{v} V"));
    }
    label(
        s,
        (left + right) / 2.0,
        bottom + 36.0,
        14.0,
        "Voltage from source to drain",
    );
    label(
        s,
        (left + right) / 2.0,
        385.0,
        15.0,
        format!("Blue: gate at {gate} V. Grey: other gate voltages"),
    );
}

pub fn limits(s: &Sheet, sim: &Sim) {
    let (length, oxide) = (sim.values()[0] as f32, sim.values()[1] as f32);
    let high_k = sim.values()[2] == 1.0;
    let (x0, x1) = cross_section(s, length * 1.4, oxide * 6.0);
    label(s, 300.0, 180.0 - oxide * 6.0, 15.0, "gate");
    let kind = if high_k { "high-κ" } else { "glass" };
    s.text(
        x1 + 8.0,
        205.0 - oxide * 3.0,
        Align2::LEFT_CENTER,
        14.0,
        format!("{oxide} nm {kind}"),
    );
    label(s, 300.0, 335.0, 15.0, format!("{length} nm"));
    s.line(&[(x0, 318.0), (x1, 318.0)], 1.5, INK);
    for x in [x0, x1] {
        s.line(&[(x, 312.0), (x, 324.0)], 1.5, INK);
    }
    // More leakage, a thicker arrow.
    let weight = |i: f64| ((i.log10() + 2.0) * 2.2).clamp(0.0, 12.0) as f32;
    let under = weight(reading(sim, "channel"));
    if under > 0.5 {
        s.line(&[(x1 + 2.0, 285.0), (x0 - 2.0, 285.0)], under, LIT);
        s.text(
            x0 - 8.0,
            285.0,
            Align2::RIGHT_CENTER,
            14.0,
            shown(sim, "channel"),
        );
    }
    let through = weight(reading(sim, "through"));
    if through > 0.5 {
        // Straight through the insulator, from the gate to the silicon.
        s.line(
            &[(300.0, 197.0 - oxide * 6.0), (300.0, 250.0)],
            through,
            LIT,
        );
    }
    let total = reading(sim, "total");
    let verdict = if total <= 10.0 {
        "still switches off well"
    } else if total <= 1000.0 {
        "leaks too much"
    } else {
        "hardly switches off at all"
    };
    label(
        s,
        300.0,
        60.0,
        20.0,
        format!("Total leakage: {}", shown(sim, "total")),
    );
    label(s, 300.0, 88.0, 17.0, verdict);
    label(
        s,
        300.0,
        382.0,
        14.0,
        "Switched off, for each micron of width. Not to scale",
    );
}
