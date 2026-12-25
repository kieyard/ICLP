// SPDX-License-Identifier: GPL-2.0-or-later
//! Pictures of the chip factory: wafers, printing with light, and a chip
//! being built up layer by layer.

use super::{INK, LIT, METAL, POLY, Sheet, shown};
use crate::canvas::BACKGROUND;
use eframe::egui::{Align2, Color32, Pos2, Rect, Stroke, StrokeKind};
use iclp_academy::sim::Sim;
use iclp_academy::sim::factory::{self, Print};

/// The colour of a bare wafer.
pub const WAFER: Color32 = Color32::from_rgb(246, 236, 214);
/// The colour of the glass around the wires.
pub const GLASS: Color32 = Color32::from_rgb(222, 236, 245);
const NWELL: Color32 = Color32::from_rgb(214, 228, 160);
const NDIFF: Color32 = Color32::from_rgb(95, 180, 120);
const PDIFF: Color32 = Color32::from_rgb(240, 180, 60);
const PLUG: Color32 = Color32::from_gray(110);
const METAL2: Color32 = Color32::from_rgb(160, 110, 205);

fn label(s: &Sheet, x: f32, y: f32, size: f32, text: impl ToString) {
    s.text(x, y, Align2::CENTER_CENTER, size, text);
}

pub fn wafer(s: &Sheet, sim: &Sim) {
    let diameter = factory::WAFERS[(sim.values()[0] as usize).min(1)];
    let size = sim.values()[1];
    let (cx, cy, k) = (300.0, 190.0, 1.2);
    let r = diameter as f32 / 2.0 * k;
    s.circle(cx, cy, r, Color32::from_gray(215));
    for (x, y) in factory::chips(diameter, size) {
        let (x, y) = (cx + x as f32 * k, cy + y as f32 * k);
        s.painter.rect(
            s.rect(Rect::from_min_max(
                Pos2::new(x, y),
                Pos2::new(x + size as f32 * k, y + size as f32 * k),
            )),
            0.0,
            METAL.gamma_multiply(0.45),
            Stroke::new(s.scale, Color32::WHITE),
            StrokeKind::Inside,
        );
    }
    let text = format!("{} whole chips, each {size} mm wide", shown(sim, "chips"));
    label(s, cx, 392.0, 18.0, text);
}

pub fn print(s: &Sheet, sim: &Sim) {
    let v = sim.values();
    let (width, gap) = (v[0], v[1]);
    let printed = Print::new(width, gap, v[2] as usize);
    // Two nanometres to each unit of the sheet.
    let (cx, cy, k) = (300.0_f32, 200.0_f32, 0.5_f32);
    const CELL: i32 = 4;
    let across: Vec<f64> = (-150..150)
        .map(|i| printed.across(f64::from(i * CELL + CELL / 2)))
        .collect();
    for j in -90..90 {
        let up = printed.up(f64::from(j * CELL + CELL / 2));
        // Neighbouring cells are drawn together as one strip.
        let mut start = None;
        for i in 0..=across.len() {
            let on = across.get(i).is_some_and(|a| a * up > 0.5);
            match (on, start) {
                (true, None) => start = Some(i),
                (false, Some(a)) => {
                    let x = |i: usize| cx + (i as f32 - 150.0) * CELL as f32 * k;
                    let y = cy + (j * CELL) as f32 * k;
                    s.painter.rect_filled(
                        s.rect(Rect::from_min_max(
                            Pos2::new(x(a), y),
                            Pos2::new(x(i), y + CELL as f32 * k),
                        )),
                        0.0,
                        METAL,
                    );
                    start = None;
                }
                _ => {}
            }
        }
    }
    let half = factory::WIRE_HEIGHT as f32 / 2.0 * k;
    let (near, far) = (gap as f32 / 2.0 * k, (gap / 2.0 + width) as f32 * k);
    for (x0, x1) in [(cx - far, cx - near), (cx + near, cx + far)] {
        for (a, b) in [
            ((x0, cy - half), (x1, cy - half)),
            ((x1, cy - half), (x1, cy + half)),
            ((x1, cy + half), (x0, cy + half)),
            ((x0, cy + half), (x0, cy - half)),
        ] {
            s.dashed(a, b, INK);
        }
    }
    let result = match sim.value("wires") {
        Some(2.0) => format!("Two wires, {} apart", shown(sim, "printed_gap")),
        Some(1.0) => "They've run together".to_owned(),
        _ => "Too faint: nothing is printed".to_owned(),
    };
    label(s, cx, 32.0, 20.0, result);
    label(
        s,
        cx,
        385.0,
        15.0,
        "Dashed: what you drew. Blue: what is printed",
    );
}

/// The layers of `iclp-edu`, in the order the simulation lists them.
#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Nwell,
    Ndiff,
    Pdiff,
    Poly,
    Contact,
    Metal1,
    Via1,
    Metal2,
}

const LAYERS: [(Layer, &str, &str); 8] = [
    (
        Layer::Nwell,
        "nwell",
        "n-type silicon for the PMOS to sit in",
    ),
    (Layer::Ndiff, "ndiff", "source and drain of the NMOS"),
    (Layer::Pdiff, "pdiff", "source and drain of the PMOS"),
    (Layer::Poly, "poly", "the gates, and very short wires"),
    (
        Layer::Contact,
        "contact",
        "joins metal1 to diffusion or poly below",
    ),
    (Layer::Metal1, "metal1", "the first layer of wires"),
    (Layer::Via1, "via1", "joins metal2 to metal1"),
    (Layer::Metal2, "metal2", "the second layer of wires"),
];

/// Middle of each contact, and which side it is on.
const CONTACTS: [f32; 4] = [95.0, 225.0, 375.0, 505.0];
/// Middle of each gate.
const GATES: [f32; 2] = [160.0, 440.0];
/// Left and right of each patch of diffusion.
const ACTIVE: [(f32, f32); 2] = [(65.0, 255.0), (345.0, 535.0)];
const WIRES: [(f32, f32); 3] = [(75.0, 115.0), (205.0, 395.0), (485.0, 525.0)];

/// An inverter part of the way through being built.
struct Build<'a, 'b> {
    s: &'a Sheet<'b>,
    stage: usize,
    doping_first: bool,
    /// Only this layer is in full colour.
    highlight: Option<Layer>,
}

impl Build<'_, '_> {
    fn block(&self, layer: Option<Layer>, (x0, x1): (f32, f32), (y0, y1): (f32, f32), c: Color32) {
        let faded = self.highlight.is_some() && self.highlight != layer;
        let mix = if faded { 0.75 } else { 0.0 };
        let ink = if faded { 0.6 } else { 0.0 };
        self.s.painter.rect(
            self.s
                .rect(Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))),
            0.0,
            c.lerp_to_gamma(BACKGROUND, mix),
            Stroke::new(1.2 * self.s.scale, INK.lerp_to_gamma(BACKGROUND, ink)),
            StrokeKind::Middle,
        );
    }

    fn doped(&self) -> bool {
        self.stage >= if self.doping_first { 3 } else { 4 }
    }

    fn gated(&self) -> bool {
        self.stage >= if self.doping_first { 4 } else { 3 }
    }

    /// The masks used so far, from above.
    fn top_view(&self) {
        use Layer::*;
        if self.stage >= 1 {
            self.block(Some(Nwell), (300.0, 580.0), (22.0, 118.0), NWELL);
        }
        if self.stage >= 2 {
            for (i, a) in ACTIVE.into_iter().enumerate() {
                let (layer, c) = [(Ndiff, NDIFF), (Pdiff, PDIFF)][i];
                let c = if self.doped() { c } else { WAFER };
                self.block(Some(layer), a, (45.0, 95.0), c);
            }
        }
        if self.gated() {
            let poly = POLY.gamma_multiply(0.85);
            for g in GATES {
                self.block(Some(Poly), (g - 12.0, g + 12.0), (30.0, 110.0), poly);
            }
            self.block(Some(Poly), (148.0, 452.0), (24.0, 36.0), poly);
        }
        if self.stage >= 6 {
            for w in WIRES {
                self.block(Some(Metal1), w, (55.0, 85.0), METAL.gamma_multiply(0.55));
            }
        }
        if self.stage >= 5 {
            for c in CONTACTS {
                self.block(Some(Contact), (c - 7.0, c + 7.0), (63.0, 77.0), PLUG);
            }
        }
        if self.stage >= 7 {
            let c = METAL2.gamma_multiply(0.7);
            self.block(Some(Metal2), (282.0, 318.0), (20.0, 120.0), c);
            self.block(Some(Via1), (293.0, 307.0), (63.0, 77.0), PLUG);
        }
        self.s.dashed((10.0, 70.0), (590.0, 70.0), INK);
    }

    /// The same chip cut along the dashed line.
    fn side_view(&self) {
        use Layer::*;
        const TOP: f32 = 290.0;
        self.block(None, (20.0, 580.0), (TOP, 375.0), WAFER);
        if self.stage >= 1 {
            self.block(Some(Nwell), (300.0, 580.0), (TOP, 350.0), NWELL);
        }
        if self.stage >= 5 {
            let top = [236.0, 222.0, 182.0][self.stage - 5];
            self.block(None, (20.0, 580.0), (top, TOP), GLASS);
        }
        if self.stage >= 2 {
            for x in [(20.0, 65.0), (255.0, 345.0), (535.0, 580.0)] {
                self.block(None, x, (TOP, 325.0), GLASS);
            }
        }
        if self.doped() {
            for (i, (a, b)) in ACTIVE.into_iter().enumerate() {
                let (layer, c) = [(Ndiff, NDIFF), (Pdiff, PDIFF)][i];
                let y = (TOP, 310.0);
                if self.doping_first {
                    // Nothing was there to shade the middle.
                    self.block(Some(layer), (a, b), y, c);
                } else {
                    self.block(Some(layer), (a, GATES[i] - 10.0), y, c);
                    self.block(Some(layer), (GATES[i] + 10.0, b), y, c);
                }
            }
        }
        if self.gated() {
            for g in GATES {
                self.block(None, (g - 12.0, g + 12.0), (285.0, TOP), GLASS);
                let poly = POLY.gamma_multiply(0.85);
                self.block(Some(Poly), (g - 12.0, g + 12.0), (261.0, 285.0), poly);
            }
        }
        if self.stage >= 5 {
            for c in CONTACTS {
                self.block(Some(Contact), (c - 7.0, c + 7.0), (236.0, TOP), PLUG);
            }
        }
        if self.stage >= 6 {
            for w in WIRES {
                self.block(Some(Metal1), w, (222.0, 236.0), METAL);
            }
        }
        if self.stage >= 7 {
            self.block(Some(Via1), (293.0, 307.0), (196.0, 222.0), PLUG);
            self.block(Some(Metal2), (282.0, 318.0), (182.0, 196.0), METAL2);
        }
    }

    fn show(&self) {
        self.top_view();
        self.side_view();
        self.s
            .text(20.0, 8.0, Align2::LEFT_CENTER, 14.0, "From above");
        self.s.text(
            20.0,
            160.0,
            Align2::LEFT_CENTER,
            14.0,
            "Cut along the dashed line",
        );
    }
}

pub fn process(s: &Sheet, sim: &Sim) {
    let stage = sim.values()[0] as usize;
    let doping_first = sim.values()[1] == 1.0;
    let build = Build {
        s,
        stage,
        doping_first,
        highlight: None,
    };
    build.show();
    if doping_first && stage >= 4 {
        // Point out the doping under each gate.
        for g in GATES {
            s.painter.circle_stroke(
                s.at(g, 299.0),
                22.0 * s.scale,
                Stroke::new(3.0 * s.scale, LIT),
            );
        }
    }
    let text = match (stage, doping_first) {
        (0, _) => "A bare wafer of p-type silicon",
        (1, _) => "nwell: dope a patch for the PMOS",
        (2, _) => "Dig trenches and fill them with glass, to keep transistors apart",
        (3, false) => "poly: grow the thin gate oxide, then add the gates",
        (4, false) => "ndiff and pdiff: dope what the gates don't cover",
        (3, true) => "ndiff and pdiff: dope the whole of both patches",
        (4, true) => "poly: the gates go on top, but the silicon below is already doped",
        (5, _) => "contact: cover it in glass, cut holes and fill them with metal",
        (6, _) => "metal1: the first wires",
        _ => "via1 and metal2: more glass, and a second layer of wires",
    };
    label(s, 300.0, 396.0, 16.0, text);
}

pub fn layers(s: &Sheet, sim: &Sim) {
    let (layer, name, what) = LAYERS[(sim.values()[0] as usize).min(LAYERS.len() - 1)];
    let build = Build {
        s,
        stage: factory::STAGES,
        doping_first: false,
        highlight: Some(layer),
    };
    build.show();
    label(s, 300.0, 396.0, 18.0, format!("{name}: {what}"));
}

/// What is in the picture of the two processes: the layers of SKY130 that
/// make it, what it is, and the layer of `iclp-edu` that does the same.
const PARTS: [(&str, &str, &str); 9] = [
    ("diff", "where the silicon is bare", "part of ndiff"),
    ("nsdm", "makes that silicon n-type", "part of ndiff"),
    ("poly", "the gate", "poly"),
    ("npc", "opens the way down to poly", "nothing"),
    (
        "licon1",
        "tungsten, from li1 down to silicon or poly",
        "contact",
    ),
    ("li1", "short wires inside a cell", "nothing"),
    ("mcon", "tungsten, from met1 down to li1", "contact"),
    ("met1", "the first layer of metal", "metal1"),
    ("tap", "joins the wafer to GND, inside psdm", "tap"),
];

/// An NMOS, its gate contact and a tap: in the teaching process on the left, and
/// in SKY130 on the right. Heights are not to scale.
pub fn stacks(s: &Sheet, sim: &Sim) {
    const TOP: f32 = 290.0;
    const LI: Color32 = Color32::from_rgb(190, 120, 80);
    const NITRIDE: Color32 = Color32::from_rgb(170, 200, 190);
    let picked = (sim.values()[0] as usize).min(PARTS.len() - 1);
    let (name, what, teaching) = PARTS[picked];
    let block = |parts: &[usize], (x0, x1): (f32, f32), (y0, y1): (f32, f32), c: Color32| {
        let lit = parts.contains(&picked);
        let (mix, ink, line) = match lit {
            true => (0.0, 0.0, 2.0),
            false => (0.7, 0.5, 1.0),
        };
        s.painter.rect(
            s.rect(Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))),
            0.0,
            c.lerp_to_gamma(BACKGROUND, mix),
            Stroke::new(line * s.scale, INK.lerp_to_gamma(BACKGROUND, ink)),
            StrokeKind::Middle,
        );
    };
    let poly = POLY.gamma_multiply(0.85);
    for (left, real) in [(10.0, false), (310.0, true)] {
        let at = |a: f32, b: f32| (left + a, left + b);
        let (metal, wire) = (170.0, 186.0);
        block(&[], at(0.0, 280.0), (TOP, 350.0), WAFER);
        block(&[], at(0.0, 280.0), (wire, TOP), GLASS);
        // Glass in the wafer everywhere but at the tap and the transistor.
        for (a, b) in [(0.0, 15.0), (55.0, 80.0), (200.0, 280.0)] {
            block(&[], at(a, b), (TOP, 322.0), GLASS);
        }
        block(&[8], at(15.0, 55.0), (TOP, 306.0), PDIFF);
        for (a, b) in [(80.0, 130.0), (150.0, 200.0)] {
            block(&[0, 1], at(a, b), (TOP, 306.0), NDIFF);
        }
        block(&[2], at(130.0, 150.0), (264.0, 286.0), poly);
        // The gate comes round to the side, on top of the glass.
        block(&[2], at(225.0, 265.0), (264.0, 286.0), poly);
        if real {
            // Nitride over the poly, open where npc is drawn.
            block(&[3], at(130.0, 150.0), (259.0, 264.0), NITRIDE);
            for (a, b) in [(225.0, 233.0), (257.0, 265.0)] {
                block(&[3], at(a, b), (259.0, 264.0), NITRIDE);
            }
        }
        for (x, bottom) in [(35.0, TOP), (105.0, TOP), (175.0, TOP), (245.0, 264.0)] {
            let hole = at(x - 6.0, x + 6.0);
            if real {
                block(&[4], hole, (232.0, bottom), PLUG);
                block(&[5], at(x - 14.0, x + 14.0), (222.0, 232.0), LI);
                block(&[6], hole, (wire, 222.0), PLUG);
            } else {
                block(&[4, 6], hole, (wire, bottom), PLUG);
            }
            block(&[7], at(x - 16.0, x + 16.0), (metal, wire), METAL);
        }
        let title = if real { "SKY130" } else { "iclp-edu" };
        label(s, left + 140.0, 135.0, 18.0, title);
        for (x, what) in [
            (35.0, "tap"),
            (105.0, "source"),
            (175.0, "drain"),
            (245.0, "gate"),
        ] {
            label(s, left + x, 366.0, 13.0, what);
        }
    }
    label(s, 300.0, 40.0, 20.0, format!("{name}: {what}"));
    let same = match teaching {
        "nothing" => "iclp-edu has nothing like it".to_owned(),
        layer => format!("In iclp-edu: {layer}"),
    };
    label(s, 300.0, 70.0, 16.0, same);
}

#[cfg(test)]
mod tests {
    use super::{LAYERS, PARTS};
    use iclp_academy::sim::{Knob, SimKind};

    #[test]
    fn layers_are_listed_in_the_same_order() {
        let names: Vec<&str> = LAYERS.iter().map(|l| l.1).collect();
        let Knob::Choice(options) = SimKind::Layers.controls()[0].knob else {
            panic!("not a choice");
        };
        assert_eq!(names, options);
        let names: Vec<&str> = PARTS.iter().map(|l| l.0).collect();
        let Knob::Choice(options) = SimKind::Stacks.controls()[0].knob else {
            panic!("not a choice");
        };
        assert_eq!(names, options);
    }
}
