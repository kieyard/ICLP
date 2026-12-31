// SPDX-License-Identifier: GPL-2.0-or-later
//! The picture of a processor that does one instruction in every clock cycle.

use super::{BACKGROUND, FAINT, INK, LIT, Sheet};
use eframe::egui::{Align2, Pos2, Rect, Stroke, StrokeKind};
use iclp_academy::sim::Sim;
use iclp_academy::sim::cpu::{Block, LOAD, NAMES, STORE, used};

/// Where a block is: left, top, right, bottom.
fn place(b: Block) -> [f32; 4] {
    match b {
        Block::Pc => [30.0, 180.0, 92.0, 230.0],
        Block::Four => [30.0, 95.0, 92.0, 135.0],
        Block::Program => [120.0, 175.0, 220.0, 235.0],
        Block::Control => [120.0, 95.0, 220.0, 135.0],
        Block::Registers => [255.0, 165.0, 345.0, 245.0],
        Block::Immediate => [255.0, 280.0, 345.0, 320.0],
        Block::Alu => [385.0, 170.0, 445.0, 240.0],
        Block::Data => [480.0, 170.0, 580.0, 240.0],
        Block::Back => [385.0, 95.0, 445.0, 135.0],
        Block::Target => [120.0, 280.0, 220.0, 320.0],
    }
}

/// The wires between the blocks. The last value says whether an instruction
/// needs them.
fn wires(now: usize) -> Vec<(Vec<(f32, f32)>, bool)> {
    let parts = used(now);
    let has = |b: Block| parts.contains(&b);
    let (alu, number, target) = (has(Block::Alu), has(Block::Immediate), has(Block::Target));
    let (load, store, back) = (now == LOAD, now == STORE, has(Block::Back));
    vec![
        (vec![(92.0, 205.0), (120.0, 205.0)], true),
        (vec![(61.0, 180.0), (61.0, 135.0)], true),
        // Around the left side, and back into the PC.
        (
            vec![(30.0, 115.0), (14.0, 115.0), (14.0, 198.0), (30.0, 198.0)],
            true,
        ),
        (vec![(170.0, 175.0), (170.0, 135.0)], true),
        (vec![(220.0, 205.0), (255.0, 205.0)], has(Block::Registers)),
        (vec![(237.0, 205.0), (237.0, 300.0), (255.0, 300.0)], number),
        (vec![(345.0, 190.0), (385.0, 190.0)], alu),
        // The second number is from a register for add and beq.
        (vec![(345.0, 220.0), (385.0, 220.0)], now == 0 || now == 4),
        (
            vec![
                (345.0, 300.0),
                (366.0, 300.0),
                (366.0, 232.0),
                (385.0, 232.0),
            ],
            alu && number && now != 4,
        ),
        (vec![(445.0, 205.0), (480.0, 205.0)], load || store),
        (
            vec![
                (300.0, 245.0),
                (300.0, 262.0),
                (530.0, 262.0),
                (530.0, 240.0),
            ],
            store,
        ),
        (vec![(415.0, 170.0), (415.0, 135.0)], back && alu && !load),
        (vec![(530.0, 170.0), (530.0, 115.0), (445.0, 115.0)], load),
        (vec![(385.0, 115.0), (300.0, 115.0), (300.0, 165.0)], back),
        // The way back from a function.
        (
            vec![
                (92.0, 105.0),
                (106.0, 105.0),
                (106.0, 78.0),
                (415.0, 78.0),
                (415.0, 95.0),
            ],
            back && target,
        ),
        (vec![(255.0, 310.0), (220.0, 310.0)], target),
        (vec![(106.0, 205.0), (106.0, 300.0), (120.0, 300.0)], target),
        (
            vec![
                (170.0, 320.0),
                (170.0, 340.0),
                (14.0, 340.0),
                (14.0, 212.0),
                (30.0, 212.0),
            ],
            target,
        ),
    ]
}

fn arrow(s: &Sheet, points: &[(f32, f32)], on: bool) {
    let (color, width) = if on { (INK, 3.0) } else { (FAINT, 1.5) };
    s.line(points, width, color);
    if let [.., a, b] = points {
        let (dx, dy) = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
        let (dx, dy) = if a.0 == b.0 { (0.0, dy) } else { (dx, 0.0) };
        let side = |k: f32| (b.0 - 7.0 * dx + k * dy, b.1 - 7.0 * dy + k * dx);
        s.line(&[side(4.5), *b, side(-4.5)], width, color);
    }
}

pub fn datapath(s: &Sheet, sim: &Sim) {
    let now = sim.values()[0] as usize;
    let parts = used(now);
    s.text(
        300.0,
        30.0,
        Align2::CENTER_CENTER,
        20.0,
        NAMES[now.min(NAMES.len() - 1)],
    );
    // Those that are lit go on top.
    let mut all = wires(now);
    all.sort_by_key(|w| w.1);
    for (points, on) in &all {
        arrow(s, points, *on);
    }
    for b in Block::ALL {
        let on = parts.contains(&b);
        let [x0, y0, x1, y1] = place(b);
        s.painter.rect(
            s.rect(Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))),
            4.0 * s.scale,
            if on {
                LIT.lerp_to_gamma(BACKGROUND, 0.35)
            } else {
                BACKGROUND
            },
            Stroke::new(1.5 * s.scale, if on { INK } else { FAINT }),
            StrokeKind::Middle,
        );
        let (title, module) = b.title();
        let words: Vec<&str> = title.splitn(2, ' ').collect();
        let two = words.len() == 2 && title.len() > 12;
        let (x, y) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let mut lines = if two { words } else { vec![title] };
        lines.push(module);
        let top = y - 7.5 * (lines.len() - 1) as f32;
        for (i, line) in lines.iter().enumerate() {
            let size = if i + 1 == lines.len() { 11.0 } else { 13.0 };
            s.text(x, top + 15.0 * i as f32, Align2::CENTER_CENTER, size, line);
        }
    }
    s.text(
        300.0,
        372.0,
        Align2::CENTER_CENTER,
        13.0,
        "The control unit is joined to all the others. Its wires aren't shown.",
    );
}
