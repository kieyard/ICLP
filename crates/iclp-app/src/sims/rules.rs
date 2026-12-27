// SPDX-License-Identifier: GPL-2.0-or-later
//! Pictures of where the numbers in design rules come from.

use super::{FAINT, INK, METAL, POLY, Sheet};
use crate::canvas::BACKGROUND;
use eframe::egui::{Align2, Color32, Pos2, Rect, Stroke};
use iclp_academy::sim::rules::{Batch, COMPARED, NAMES, SHARED, WAFERS};
use iclp_academy::sim::{Sim, with_commas};

fn block(s: &Sheet, (x0, y0): (f32, f32), (x1, y1): (f32, f32), color: Color32) {
    let r = Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
    s.painter.rect_filled(s.rect(r), 2.0 * s.scale, color);
}

/// What each rule comes to in nanometres, beside what SKY130 asks for.
pub fn lambda(s: &Sheet, sim: &Sim) {
    let nm = sim.values()[0];
    let (left, k) = (170.0, 0.125);
    s.text(
        left,
        14.0,
        Align2::LEFT_CENTER,
        15.0,
        format!("Bars: the teaching rules if λ is {nm} nm. Lines: what SKY130 needs"),
    );
    for (i, r) in SHARED.iter().enumerate() {
        let y = 56.0 + i as f32 * 50.0;
        let size = r.lambdas * nm;
        let kept = size >= r.sky130;
        let end = left + (size * k) as f32;
        let need = left + (r.sky130 * k) as f32;
        s.text(left - 10.0, y - 8.0, Align2::RIGHT_CENTER, 15.0, r.label);
        let lambdas = format!("{}λ", r.lambdas);
        s.text(left - 10.0, y + 10.0, Align2::RIGHT_CENTER, 13.0, lambdas);
        let color = if kept { METAL } else { POLY };
        block(
            s,
            (left, y - 11.0),
            (end, y + 11.0),
            color.gamma_multiply(0.75),
        );
        s.line(&[(need, y - 17.0), (need, y + 17.0)], 3.0, INK);
        let verdict = match size / r.sky130 {
            _ if !kept => format!("{size} nm: too small, it needs {}", r.sky130),
            n if n >= 1.15 => format!("{size} nm: {n:.1} times what it needs"),
            _ => format!("{size} nm: about right"),
        };
        // Next to a short bar, or above the end of a long one.
        let after = end.max(need) + 10.0;
        match after < 400.0 {
            true => s.text(after, y, Align2::LEFT_CENTER, 14.0, verdict),
            false => s.text(end, y - 20.0, Align2::RIGHT_CENTER, 14.0, verdict),
        }
    }
}

/// What two factories ask for, one bar below the other.
pub fn factories(s: &Sheet, sim: &Sim) {
    let (picked, thick) = (sim.values()[0] as usize, sim.values()[1] == 1.0);
    let (left, k) = (170.0, 0.2);
    for (x, color, name) in [
        (left, METAL, "SKY130"),
        (
            left + 110.0,
            POLY,
            match thick {
                true => "GF180MCU, transistors for 6 V",
                false => "GF180MCU, transistors for 3.3 V",
            },
        ),
    ] {
        block(s, (x, 7.0), (x + 14.0, 21.0), color.gamma_multiply(0.75));
        s.text(x + 21.0, 14.0, Align2::LEFT_CENTER, 15.0, name);
    }
    for (i, (r, name)) in COMPARED.iter().zip(NAMES).enumerate() {
        let y = 62.0 + i as f32 * 50.0;
        if i == picked {
            block(
                s,
                (10.0, y - 23.0),
                (590.0, y + 23.0),
                FAINT.gamma_multiply(0.35),
            );
        }
        s.text(left - 10.0, y, Align2::RIGHT_CENTER, 15.0, name);
        for (top, nm, color) in [
            (y - 18.0, r.sky130, METAL),
            (y + 1.0, r.gf180mcu(thick), POLY),
        ] {
            let end = left + (nm * k) as f32;
            let color = color.gamma_multiply(0.75);
            block(s, (left, top), (end, top + 16.0), color);
            let text = format!("{nm} nm");
            s.text(end + 8.0, top + 8.0, Align2::LEFT_CENTER, 13.0, text);
        }
    }
}

/// Where a number of shorts in a million is on the upper chart.
fn height(per_million: f64) -> f32 {
    // From 10 to a million, with the same room for each time ten.
    let tens = (per_million.max(10.0).log10() - 1.0) / 5.0;
    196.0 - 160.0 * tens as f32
}

/// How often combs with each gap have a short, and what is left of a wafer.
pub fn combs(s: &Sheet, sim: &Sim) {
    let wafers = WAFERS[(sim.values()[0] as usize).min(2)];
    let chosen = sim.values()[1];
    let all: Vec<Batch> = (1..=6).map(|g| Batch::new(f64::from(g), wafers)).collect();
    let x = |gap: f64| 130.0 + (gap as f32 - 1.0) * 82.0;
    let marked = x(chosen);
    block(
        s,
        (marked - 36.0, 26.0),
        (marked + 36.0, 388.0),
        FAINT.gamma_multiply(0.35),
    );

    s.text(
        20.0,
        12.0,
        Align2::LEFT_CENTER,
        15.0,
        "Combs with a short, in a million",
    );
    for tens in 1..=6 {
        let n = 10_u64.pow(tens);
        let y = height(n as f64);
        s.line(&[(88.0, y), (580.0, y)], 1.0, FAINT.gamma_multiply(0.5));
        s.text(82.0, y, Align2::RIGHT_CENTER, 12.0, with_commas(n));
    }
    let none = 214.0;
    s.text(82.0, none, Align2::RIGHT_CENTER, 12.0, "none seen");
    let place = |b: &Batch| match b.shorts > 0.0 {
        true => (x(b.gap), height(b.per_million())),
        false => (x(b.gap), none),
    };
    for pair in all.windows(2) {
        // Nobody knows where a line to "none" should go.
        if pair.iter().all(|b| b.shorts > 0.0) {
            s.line(&[place(&pair[0]), place(&pair[1])], 2.0, METAL);
        }
    }
    for b in &all {
        let (px, py) = place(b);
        let seen = b.shorts > 0.0;
        s.painter.circle(
            s.at(px, py),
            5.5 * s.scale,
            if seen { METAL } else { BACKGROUND },
            Stroke::new(2.0 * s.scale, METAL),
        );
        if seen {
            let text = with_commas(b.per_million().round() as u64);
            s.text(px + 10.0, py - 9.0, Align2::LEFT_CENTER, 13.0, text);
        }
    }

    s.text(
        20.0,
        240.0,
        Align2::LEFT_CENTER,
        15.0,
        "Good chips on a wafer",
    );
    let floor = 366.0;
    for b in &all {
        let good = b.good_chips();
        let top = floor - good as f32 * 0.15;
        let px = x(b.gap);
        block(
            s,
            (px - 18.0, top),
            (px + 18.0, floor),
            METAL.gamma_multiply(0.75),
        );
        s.text(px, top - 9.0, Align2::CENTER_CENTER, 13.0, good);
        s.text(
            px,
            floor + 13.0,
            Align2::CENTER_CENTER,
            14.0,
            format!("{}λ", b.gap),
        );
    }
    s.line(&[(88.0, floor), (580.0, floor)], 1.5, INK);
    s.text(82.0, floor + 13.0, Align2::RIGHT_CENTER, 13.0, "Gap");
}
