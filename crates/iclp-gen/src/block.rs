// SPDX-License-Identifier: GPL-2.0-or-later
//! Rows and columns of contacts or vias, and the taps made with them.

use crate::rules::{Rules, expand, tap_implants};
use crate::{Shapes, count};
use iclp_geom::Rect;
use iclp_tech::{Connection, Device, LayerIndex, Technology};

/// The layer that a hole reaches at the top. Layers are listed from the bottom
/// of the chip upwards.
pub fn top(c: &Connection) -> Option<LayerIndex> {
    c.between.iter().copied().max()
}

/// Whether a block of holes can be drawn on a layer. Diffusion that needs an
/// implant is left out, as it isn't clear which one is wanted. Transistors and taps
/// bring their own contacts.
pub fn can_land(tech: &Technology, hole: &Connection, l: LayerIndex) -> bool {
    let unclear = |d: &Device| d.inside.is_some() && d.diffusion == l;
    hole.between.contains(&l) && top(hole) != Some(l) && !tech.devices.iter().any(unclear)
}

pub fn holes(
    tech: &Technology,
    via: &str,
    on: &str,
    columns: u32,
    rows: u32,
) -> Result<Shapes, String> {
    let hole = tech
        .connections
        .iter()
        .find(|c| tech.layer_name(c.via) == via)
        .ok_or_else(|| format!("This technology has no contacts or vias called {via}."))?;
    let lower = tech
        .layer(on)
        .filter(|l| can_land(tech, hole, *l))
        .ok_or_else(|| format!("A {via} can't join {on} to the layer above it."))?;
    // Diffusion for a transistor in a well has to be in one as well.
    let is_diffusion = |d: &&Device| d.diffusion == lower;
    let well = tech.devices.iter().find(is_diffusion).and_then(|d| d.well);
    block(tech, hole, (lower, well, Vec::new()), columns, rows)
}

pub fn tap(tech: &Technology, device: &str, columns: u32, rows: u32) -> Result<Shapes, String> {
    let d = crate::transistor::device(tech, device)?;
    let missing = || format!("This technology has no taps for {device}.");
    let layer = d.tap.ok_or_else(missing)?;
    let mut holes = tech.connections.iter();
    let hole = holes
        .find(|c| c.between.contains(&layer) && top(c) != Some(layer))
        .ok_or_else(missing)?;
    let implants = tap_implants(tech, d);
    block(tech, hole, (layer, d.well, implants), columns, rows)
}

fn block(
    tech: &Technology,
    hole: &Connection,
    // What it lands on, and the well and implants that has to be in.
    (lower, well, implants): (LayerIndex, Option<LayerIndex>, Vec<LayerIndex>),
    columns: u32,
    rows: u32,
) -> Result<Shapes, String> {
    let (columns, rows) = (count("columns", columns)?, count("rows", rows)?);
    let surroundings: Vec<LayerIndex> = well.into_iter().chain(implants.clone()).collect();
    let rules = match surroundings.is_empty() {
        true => Rules::new(tech),
        false => Rules::within(tech, lower, &surroundings),
    };
    let name = |l: LayerIndex| tech.layer_name(l).to_owned();
    let size = rules.hole(hole.via);
    let step = size + rules.gap(hole.via, hole.via);
    let all = Rect::new(0, 0, (columns - 1) * step + size, (rows - 1) * step + size);
    let mut out = Shapes::new();
    let around = |l| {
        let r = expand(all, rules.around(hole.via, l));
        let past = rules.along(hole.via, l);
        let r = Rect::new(r.x0, all.y0 - past, r.x1, all.y1 + past);
        rules.enough(l, r)
    };
    if let Some(w) = well {
        out.push((name(w), rules.well(w, lower, around(lower))));
    }
    for l in implants {
        out.push((name(l), rules.well(l, lower, around(lower))));
    }
    for l in rules.also_around(hole.via, lower) {
        if !hole.between.contains(&l) {
            out.push((name(l), around(l)));
        }
    }
    out.push((name(lower), around(lower)));
    out.extend(top(hole).map(|l| (name(l), around(l))));
    for i in 0..columns {
        for j in 0..rows {
            let (x, y) = (i * step, j * step);
            out.push((name(hole.via), Rect::new(x, y, x + size, y + size)));
        }
    }
    Ok(out)
}
