// SPDX-License-Identifier: GPL-2.0-or-later
//! Pictures of logic gates.

use super::{FAINT, INK, Sheet, reading, shown};
use crate::probe::color;
use eframe::egui::{Align2, Color32, Pos2, Rect, Stroke, StrokeKind};
use iclp_academy::sim::{Sim, devices::VDD, logic};
use iclp_sim::Level;

const HERE: Color32 = Color32::from_rgb(255, 235, 190);

fn level(on: bool) -> Color32 {
    color(if on { Level::One } else { Level::Zero })
}

fn bit(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}

fn area(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
}

fn middle(s: &Sheet, x: f32, y: f32, size: f32, text: impl ToString) {
    s.text(x, y, Align2::CENTER_CENTER, size, text);
}

/// A table with its first row as the heading. `here` is a row to point out.
fn table(s: &Sheet, (x, y): (f32, f32), rows: &[Vec<String>], here: Option<usize>) {
    const W: f32 = 38.0;
    const H: f32 = 27.0;
    let right = x + W * rows.first().map_or(0, Vec::len) as f32;
    for (i, row) in rows.iter().enumerate() {
        let top = y + H * i as f32;
        if here == Some(i) {
            let r = s.rect(area(x, top, right, top + H));
            s.painter.rect(
                r,
                0.0,
                HERE,
                Stroke::new(2.0 * s.scale, INK),
                StrokeKind::Inside,
            );
        }
        for (j, text) in row.iter().enumerate() {
            middle(s, x + W * (j as f32 + 0.5), top + H / 2.0, 18.0, text);
        }
    }
    s.line(&[(x, y + H), (right, y + H)], 2.0, INK);
}

/// A box for a gate, with its name in it.
fn gate(s: &Sheet, r: Rect, name: &str) {
    s.painter.rect(
        s.rect(r),
        6.0 * s.scale,
        Color32::WHITE,
        Stroke::new(3.0 * s.scale, INK),
        StrokeKind::Middle,
    );
    middle(s, r.center().x, r.center().y, 20.0, name);
}

pub fn playground(s: &Sheet, sim: &Sim) {
    let v = sim.values();
    let (which, a, b) = (v[0] as usize, v[1] == 1.0, v[2] == 1.0);
    let out = reading(sim, "out") == 1.0;
    let one_input = which == 0;
    let wire = |from: (f32, f32), to: (f32, f32), on, name: &str, left: bool| {
        s.line(&[from, to], 4.0, level(on));
        let (x, align) = match left {
            true => (from.0 - 8.0, Align2::RIGHT_CENTER),
            false => (to.0 + 8.0, Align2::LEFT_CENTER),
        };
        s.text(x, from.1, align, 20.0, format!("{name} = {}", bit(on)));
    };
    if one_input {
        wire((90.0, 200.0), (140.0, 200.0), a, "A", true);
    } else {
        wire((90.0, 175.0), (140.0, 175.0), a, "A", true);
        wire((90.0, 225.0), (140.0, 225.0), b, "B", true);
    }
    wire((240.0, 200.0), (290.0, 200.0), out, "Y", false);
    gate(s, area(140.0, 145.0, 240.0, 255.0), logic::GATES[which]);

    let inputs: Vec<(bool, bool)> = match one_input {
        true => vec![(false, false), (true, false)],
        false => (0..4).map(|i| (i & 2 != 0, i & 1 != 0)).collect(),
    };
    let mut rows = vec![match one_input {
        true => vec!["A".to_owned(), "Y".into()],
        false => vec!["A".to_owned(), "B".into(), "Y".into()],
    }];
    let mut here = None;
    for (i, (x, y)) in inputs.into_iter().enumerate() {
        let mut row = vec![bit(x).to_owned()];
        if !one_input {
            row.push(bit(y).into());
        }
        row.push(bit(logic::gate(which, x, y)).into());
        rows.push(row);
        if x == a && (one_input || y == b) {
            here = Some(i + 1);
        }
    }
    middle(s, 480.0, 95.0, 18.0, "Truth table");
    table(s, (423.0, 115.0), &rows, here);
}

pub fn nands(s: &Sheet, sim: &Sim) {
    let picks = sim.values();
    let source = |i: usize| match picks[i] as usize {
        0 => "A".to_owned(),
        1 => "B".into(),
        n => format!("Gate {}", n - 1),
    };
    let places = [
        (30.0, 75.0, "A".to_owned(), "B".to_owned()),
        (200.0, 5.0, source(0), source(1)),
        (200.0, 145.0, source(2), source(3)),
        (370.0, 75.0, source(4), source(5)),
    ];
    for (i, (x, y, first, second)) in places.iter().enumerate() {
        let r = area(x + 60.0, *y, x + 140.0, y + 80.0);
        for (dy, name) in [(22.0, first), (58.0, second)] {
            s.line(&[(x + 40.0, y + dy), (x + 60.0, y + dy)], 3.0, INK);
            s.text(x + 36.0, y + dy, Align2::RIGHT_CENTER, 14.0, name);
        }
        gate(s, r, "");
        middle(s, r.center().x, r.center().y - 10.0, 15.0, "NAND");
        middle(
            s,
            r.center().x,
            r.center().y + 12.0,
            14.0,
            format!("Gate {}", i + 1),
        );
    }
    s.line(&[(510.0, 115.0), (530.0, 115.0)], 3.0, INK);
    s.text(535.0, 115.0, Align2::LEFT_CENTER, 20.0, "Y");

    let head = ["A", "B", "1", "2", "3", "Y", "XOR"].map(str::to_owned);
    let mut rows = vec![head.to_vec()];
    for i in 0..4 {
        let (a, b) = (i & 2 != 0, i & 1 != 0);
        let mut row = vec![bit(a), bit(b)];
        row.extend(logic::nands(picks, a, b).map(bit));
        row.push(bit(a != b));
        rows.push(row.into_iter().map(str::to_owned).collect());
    }
    let top = 255.0;
    table(s, (165.0, top), &rows, None);
    s.line(&[(393.0, top), (393.0, top + 135.0)], 1.0, FAINT);
}

/// A switch drawn upright, for a transistor.
fn switch(s: &Sheet, (x, y): (f32, f32), on: bool, name: &str, color: Color32) {
    s.line(&[(x, y - 40.0), (x, y - 18.0)], 4.0, color);
    s.line(&[(x, y + 18.0), (x, y + 40.0)], 4.0, color);
    let lift = if on { 0.0 } else { 18.0 };
    s.line(&[(x, y + 18.0), (x - lift, y - 16.0)], 4.0, INK);
    s.circle(x, y - 18.0, 3.0, INK);
    s.circle(x, y + 18.0, 3.0, INK);
    let state = if on { "on" } else { "off" };
    s.text(
        x + 12.0,
        y,
        Align2::LEFT_CENTER,
        15.0,
        format!("{name}: {state}"),
    );
}

pub fn cmos(s: &Sheet, sim: &Sim) {
    let v = sim.values();
    let (kind, a, b) = (v[0] as usize, v[1] == 1.0, v[2] == 1.0);
    let out = reading(sim, "out") == 1.0;
    let (one, zero) = (level(true), level(false));
    // Each half is either one switch, two in a row or two side by side.
    let half = |top: f32, bottom: f32, in_a_row: bool, pmos: bool, color: Color32| {
        let middle = (top + bottom) / 2.0;
        let kind_name = if pmos { "PMOS" } else { "NMOS" };
        let on = |gate: bool| gate != pmos;
        let name = |g: &str| format!("{kind_name} {g}");
        if kind == 0 {
            s.line(&[(300.0, top), (300.0, middle - 40.0)], 4.0, color);
            switch(s, (300.0, middle), on(a), &name("A"), color);
            s.line(&[(300.0, middle + 40.0), (300.0, bottom)], 4.0, color);
        } else if in_a_row {
            s.line(&[(300.0, top + 80.0), (300.0, bottom - 80.0)], 4.0, color);
            switch(s, (300.0, top + 40.0), on(a), &name("A"), color);
            switch(s, (300.0, bottom - 40.0), on(b), &name("B"), color);
        } else {
            for y in [top, bottom] {
                let join = if y == top {
                    middle - 40.0
                } else {
                    middle + 40.0
                };
                s.line(&[(300.0, y), (300.0, join)], 4.0, color);
                s.line(&[(200.0, join), (400.0, join)], 4.0, color);
            }
            switch(s, (200.0, middle), on(a), &name("A"), color);
            switch(s, (400.0, middle), on(b), &name("B"), color);
        }
    };
    half(30.0, 195.0, kind == 2, true, one);
    half(205.0, 370.0, kind == 1, false, zero);
    for (y, name, c) in [(30.0, "VDD (1)", one), (370.0, "GND (0)", zero)] {
        s.line(&[(180.0, y), (420.0, y)], 6.0, c);
        s.text(430.0, y, Align2::LEFT_CENTER, 18.0, name);
    }
    s.line(&[(300.0, 200.0), (470.0, 200.0)], 6.0, level(out));
    s.text(
        480.0,
        200.0,
        Align2::LEFT_CENTER,
        22.0,
        format!("Y = {}", bit(out)),
    );
    let mut given = format!("A = {}", bit(a));
    if kind != 0 {
        given += &format!("\nB = {}", bit(b));
    }
    s.text(40.0, 200.0, Align2::LEFT_CENTER, 22.0, given);
}

pub fn sizing(s: &Sheet, sim: &Sim) {
    let v = sim.values();
    let (rise, fall) = logic::edges(v[0], v[1]);
    let (left, right, top, bottom) = (70.0, 570.0, 60.0, 300.0);
    let span = 200.0;
    let x = |t: f64| left + (right - left) * (t / span) as f32;
    let y = |v: f64| bottom - (bottom - top) * v as f32;
    s.line(
        &[(left, top - 15.0), (left, bottom), (right, bottom)],
        2.0,
        INK,
    );
    s.dashed((left, y(0.5)), (right, y(0.5)), INK);
    for t in [0.0, 50.0, 100.0, 150.0, 200.0] {
        s.text(
            x(t),
            bottom + 8.0,
            Align2::CENTER_TOP,
            14.0,
            format!("{t} ps"),
        );
    }
    s.text(
        left - 8.0,
        y(1.0),
        Align2::RIGHT_CENTER,
        14.0,
        format!("{VDD} V"),
    );
    s.text(left - 8.0, y(0.0), Align2::RIGHT_CENTER, 14.0, "0 V");
    for (tau, up, name) in [(rise, true, "rise"), (fall, false, "fall")] {
        let at = |t: f64| {
            let gone = (-t / tau).exp();
            if up { 1.0 - gone } else { gone }
        };
        let points: Vec<(f32, f32)> = (0..=200)
            .map(|i| f64::from(i) * span / 200.0)
            .map(|t| (x(t), y(at(t))))
            .collect();
        s.line(&points, 4.0, level(up));
        let half = tau * std::f64::consts::LN_2;
        s.circle(x(half), y(0.5), 5.0, level(up));
        let (dy, align) = match up {
            true => (14.0, Align2::LEFT_TOP),
            false => (-14.0, Align2::LEFT_BOTTOM),
        };
        s.text(
            x(half) + 6.0,
            y(0.5) + dy,
            align,
            15.0,
            format!("Y {name}s: {}", shown(sim, name)),
        );
    }
    middle(
        s,
        320.0,
        bottom + 50.0,
        16.0,
        "Y after the input changes, with a few gates to drive",
    );
}
