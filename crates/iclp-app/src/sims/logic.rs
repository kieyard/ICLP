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

/// A gate that lets a signal through or not, with a word under it.
fn door(s: &Sheet, r: Rect, open: bool) {
    gate(s, r, "");
    let fill = if open {
        HERE
    } else {
        FAINT.gamma_multiply(0.5)
    };
    let inside = s.rect(r).shrink(2.0 * s.scale);
    s.painter.rect_filled(inside, 5.0 * s.scale, fill);
    let (x, y) = (r.center().x, r.center().y);
    middle(s, x, y - 9.0, 17.0, "AND");
    middle(s, x, y + 12.0, 14.0, if open { "open" } else { "closed" });
}

/// A multiplexer, as two doors and a gate that brings both ways together.
pub fn chooser(s: &Sheet, sim: &Sim) {
    let v = sim.values();
    let (a, b, sel) = (v[0] == 1.0, v[1] == 1.0, v[2] == 1.0);
    let (from_a, from_b) = (a && !sel, b && sel);
    let wire = |points: &[(f32, f32)], on: bool, used: bool| {
        s.line(points, if used { 6.0 } else { 3.0 }, level(on));
    };
    wire(&[(80.0, 90.0), (270.0, 90.0)], a, !sel);
    wire(&[(80.0, 290.0), (270.0, 290.0)], b, sel);
    // SEL goes to one door as it is, and to the other one turned over.
    wire(
        &[
            (80.0, 190.0),
            (120.0, 190.0),
            (120.0, 250.0),
            (270.0, 250.0),
        ],
        sel,
        false,
    );
    wire(
        &[(120.0, 190.0), (120.0, 130.0), (150.0, 130.0)],
        sel,
        false,
    );
    s.painter
        .circle_filled(s.at(120.0, 190.0), 5.0 * s.scale, level(sel));
    wire(&[(210.0, 130.0), (270.0, 130.0)], !sel, false);
    wire(
        &[
            (360.0, 110.0),
            (400.0, 110.0),
            (400.0, 170.0),
            (430.0, 170.0),
        ],
        from_a,
        !sel,
    );
    wire(
        &[
            (360.0, 270.0),
            (400.0, 270.0),
            (400.0, 210.0),
            (430.0, 210.0),
        ],
        from_b,
        sel,
    );
    wire(&[(500.0, 190.0), (530.0, 190.0)], from_a || from_b, true);
    gate(s, area(150.0, 112.0, 210.0, 148.0), "NOT");
    door(s, area(270.0, 75.0, 360.0, 145.0), !sel);
    door(s, area(270.0, 235.0, 360.0, 305.0), sel);
    gate(s, area(430.0, 150.0, 500.0, 230.0), "OR");
    for (y, name, on) in [(90.0, "A", a), (290.0, "B", b), (190.0, "SEL", sel)] {
        let text = format!("{name} = {}", bit(on));
        s.text(72.0, y, Align2::RIGHT_CENTER, 18.0, text);
    }
    let y = bit(from_a || from_b);
    s.text(536.0, 190.0, Align2::LEFT_CENTER, 20.0, format!("Y = {y}"));
    s.text(275.0, 58.0, Align2::LEFT_CENTER, 14.0, "Door of A");
    s.text(275.0, 322.0, Align2::LEFT_CENTER, 14.0, "Door of B");
    let (open, shut) = if sel { ("B", "A") } else { ("A", "B") };
    let text = format!("{open} gets through. The door of {shut} gives 0, whatever {shut} is.");
    middle(s, 300.0, 365.0, 16.0, text);
}

/// Adding two numbers of two digits. The tens are added for both carries.
pub fn carry_select(s: &Sheet, sim: &Sim) {
    let v = sim.values();
    let (a, b) = (v[0] as u32, v[1] as u32);
    let ones = a % 10 + b % 10;
    let carry = ones >= 10;
    let both = [a / 10 + b / 10, a / 10 + b / 10 + 1];
    let chosen = usize::from(carry);
    middle(s, 125.0, 24.0, 16.0, "The tens, both ways at once");
    middle(s, 500.0, 24.0, 16.0, "The ones");
    let names = ["If there is no carry", "If there is a carry"];
    for (i, sum) in both.into_iter().enumerate() {
        let y = 45.0 + 105.0 * i as f32;
        let r = area(20.0, y, 230.0, y + 85.0);
        gate(s, r, "");
        if i == chosen {
            let inside = s.rect(r).shrink(2.0 * s.scale);
            s.painter.rect_filled(inside, 5.0 * s.scale, HERE);
        }
        middle(s, 125.0, y + 22.0, 14.0, names[i]);
        let text = format!("{} + {} + {i} = {sum}", a / 10, b / 10);
        middle(s, 125.0, y + 55.0, 22.0, text);
        let (width, color) = if i == chosen {
            (5.0, INK)
        } else {
            (2.0, FAINT)
        };
        s.line(&[(230.0, y + 42.0), (290.0, y + 42.0)], width, color);
    }
    gate(s, area(290.0, 60.0, 370.0, 220.0), "");
    middle(s, 330.0, 122.0, 15.0, "Chooser");
    middle(s, 330.0, 148.0, 22.0, both[chosen]);
    gate(s, area(420.0, 45.0, 580.0, 130.0), "");
    middle(
        s,
        500.0,
        87.0,
        22.0,
        format!("{} + {} = {ones}", a % 10, b % 10),
    );
    // The carry comes out of the ones, and is what the chooser listens to.
    let on = level(carry);
    s.line(
        &[
            (500.0, 130.0),
            (500.0, 262.0),
            (330.0, 262.0),
            (330.0, 220.0),
        ],
        5.0,
        on,
    );
    middle(s, 420.0, 280.0, 16.0, format!("Carry = {}", bit(carry)));
    s.text(338.0, 240.0, Align2::LEFT_CENTER, 14.0, "SEL");
    let digits = format!("Tens: {}, ones: {}", both[chosen], ones % 10);
    middle(s, 300.0, 322.0, 16.0, digits);
    middle(s, 300.0, 358.0, 26.0, format!("{a} + {b} = {}", a + b));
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

/// An inverter, drawn as the usual triangle with a small circle.
fn inverter(s: &Sheet, x: f32, y: f32, h: f32) {
    let w = h * 0.8;
    s.line(
        &[
            (x, y - h / 2.0),
            (x + w, y),
            (x, y + h / 2.0),
            (x, y - h / 2.0),
        ],
        3.0,
        INK,
    );
    s.circle(x + w + 5.0, y, 4.0, Color32::WHITE);
}

/// A small gate, a second one of any size, and all that it has to drive. Below
/// it, the time for both against the size of the second.
pub fn delay(s: &Sheet, sim: &Sim) {
    let (load, size) = (sim.values()[0], sim.values()[1]);
    let y = 65.0;
    s.line(&[(20.0, y), (50.0, y)], 3.0, INK);
    inverter(s, 50.0, y, 28.0);
    // Bigger gates look bigger, but not 32 times.
    let h = 28.0 + 16.0 * (size as f32).log2();
    let x = 180.0;
    s.line(&[(82.0, y), (x, y)], 3.0, INK);
    inverter(s, x, y, h);
    let end = x + h * 0.8 + 9.0;
    s.line(&[(end, y), (400.0, y)], 3.0, INK);
    middle(s, 66.0, 135.0, 14.0, "First gate, 1×");
    middle(s, x + 30.0, 135.0, 14.0, format!("Second gate, {size}×"));
    // One square for each gate to drive, in rows about the wire.
    let top = y - 5.5 * (load / 16.0).ceil() as f32 + 1.5;
    for i in 0..load as usize {
        let (col, row) = ((i % 16) as f32, (i / 16) as f32);
        let (gx, gy) = (404.0 + 11.0 * col, top + 11.0 * row);
        s.painter
            .rect_filled(s.rect(area(gx, gy, gx + 8.0, gy + 8.0)), 0.0, INK);
    }
    let plural = if load == 1.0 { "" } else { "s" };
    middle(
        s,
        490.0,
        135.0,
        14.0,
        format!("{load} gate{plural} to drive"),
    );

    let (left, right, top, bottom) = (70.0, 570.0, 175.0, 345.0);
    let total = |size: f64| logic::delay(size, 1.0) + logic::delay(load, size);
    // The scale fits the curve, in round steps.
    let highest = (total(1.0).max(total(32.0)) / 200.0).ceil() * 200.0;
    let px = |size: f64| left + (right - left) * ((size - 1.0) / 31.0) as f32;
    let py = |t: f64| bottom - (bottom - top) * (t / highest) as f32;
    s.line(&[(left, top), (left, bottom), (right, bottom)], 2.0, INK);
    for t in [0.0, highest / 2.0, highest] {
        s.text(
            left - 8.0,
            py(t),
            Align2::RIGHT_CENTER,
            13.0,
            format!("{t} ps"),
        );
    }
    for size in [1.0, 8.0, 16.0, 24.0, 32.0] {
        s.text(
            px(size),
            bottom + 6.0,
            Align2::CENTER_TOP,
            13.0,
            format!("{size}×"),
        );
    }
    let curve: Vec<(f32, f32)> = (0..=310)
        .map(|i| 1.0 + f64::from(i) / 10.0)
        .map(|size| (px(size), py(total(size))))
        .collect();
    s.line(&curve, 3.0, level(false));
    s.circle(px(size), py(total(size)), 5.0, level(true));
    middle(
        s,
        320.0,
        bottom + 40.0,
        15.0,
        "Time for both gates, against the size of the second",
    );
}

/// When each bit of a sum is right, from bit 0 on the right.
pub fn adders(s: &Sheet, sim: &Sim) {
    let adder = logic::Adder::new(sim.values());
    let (left, right, top, bottom) = (80.0, 590.0, 60.0, 300.0);
    middle(
        s,
        335.0,
        24.0,
        15.0,
        "How long each bit of the sum takes, if a carry goes all the way",
    );
    // The scale is always that of the slowest adder with this many bits.
    let highest = (0.19 * adder.bits as f64).ceil();
    let y = |ns: f64| bottom - (bottom - top) * (ns / highest) as f32;
    for i in 0..=4 {
        let t = highest * f64::from(i) / 4.0;
        s.line(&[(left, y(t)), (right, y(t))], 1.0, FAINT);
        let text = format!("{t} ns");
        s.text(left - 8.0, y(t), Align2::RIGHT_CENTER, 13.0, text);
    }
    let step = (right - left) / adder.bits as f32;
    let gap = if adder.bits > 32 { 1.0 } else { 2.0 };
    for bit in 0..adder.bits {
        let x = right - step * (bit + 1) as f32;
        let time = y(adder.ready(bit) / 1000.0);
        let bar = area(x + gap, time, x + step, bottom);
        s.painter.rect_filled(s.rect(bar), 0.0, level(false));
    }
    s.line(&[(left, bottom), (right, bottom)], 2.0, INK);
    // Under them, the blocks.
    let mut from = 0;
    while from < adder.bits {
        let to = (from + adder.block).min(adder.bits);
        let (x0, x1) = (right - step * to as f32, right - step * from as f32);
        let block = area(x0 + 2.0, bottom + 8.0, x1, bottom + 30.0);
        s.painter.rect_filled(s.rect(block), 3.0, HERE);
        let text = match (to - from) as f32 * step > 60.0 {
            true => format!("bits {from} to {}", to - 1),
            false => from.to_string(),
        };
        middle(s, (x0 + x1) / 2.0, bottom + 19.0, 13.0, text);
        from = to;
    }
    let text = match adder.block < adder.bits {
        true => "Each block after the first adds with both carries, and then picks one answer",
        false => "Each bit waits for the carry of the bit on its right",
    };
    middle(s, 335.0, bottom + 50.0, 14.0, text);
}

/// An inverter's output over time, and the current it draws from the supply.
pub fn supply(s: &Sheet, sim: &Sim) {
    /// How much time is shown, in nanoseconds.
    const SPAN: f64 = 20.0;
    let (clock, leak) = (sim.values()[0], sim.values()[1]);
    let (left, right) = (90.0, 580.0);
    let x = |t: f64| left + (right - left) * (t / SPAN) as f32;
    let (high, low) = (40.0, 110.0);
    let (peak, zero) = (170.0, 310.0);
    s.text(left - 10.0, high, Align2::RIGHT_CENTER, 15.0, "Y = 1");
    s.text(left - 10.0, low, Align2::RIGHT_CENTER, 15.0, "Y = 0");
    s.text(left - 10.0, 230.0, Align2::RIGHT_CENTER, 15.0, "Current");
    s.line(
        &[(left, peak - 10.0), (left, zero), (right, zero)],
        2.0,
        INK,
    );
    for t in [0.0, 5.0, 10.0, 15.0, 20.0] {
        s.text(
            x(t),
            zero + 8.0,
            Align2::CENTER_TOP,
            14.0,
            format!("{t} ns"),
        );
    }
    // Y starts at 0, and goes up half way through each period.
    let period = if clock > 0.0 {
        1000.0 / clock
    } else {
        f64::INFINITY
    };
    let up = |t: f64| (t / period).fract() >= 0.5;
    let mut output = vec![(x(0.0), low)];
    let mut current = Vec::new();
    let floor = zero - 45.0 * (leak / 1000.0) as f32;
    let mut was = false;
    for i in 0..=1000 {
        let t = f64::from(i) * SPAN / 1000.0;
        let now = up(t);
        if now != was {
            let y = |on: bool| if on { high } else { low };
            output.extend([(x(t), y(was)), (x(t), y(now))]);
            was = now;
        }
        // Filling up what Y drives takes a short burst of current.
        let since = (t / period).fract() - 0.5;
        let burst = match since >= 0.0 {
            true => (-since * period / 0.15).exp() as f32,
            false => 0.0,
        };
        current.push((x(t), floor - (floor - peak) * burst));
    }
    output.push((right, if was { high } else { low }));
    s.line(&output, 3.0, INK);
    s.line(&current, 3.0, level(true));
    middle(
        s,
        335.0,
        zero + 50.0,
        15.0,
        "What an inverter takes from VDD, with a few gates to drive",
    );
    middle(
        s,
        335.0,
        zero + 72.0,
        13.0,
        "The leak is drawn much larger than it is, next to the bursts",
    );
}
