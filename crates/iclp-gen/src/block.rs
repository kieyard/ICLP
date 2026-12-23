// SPDX-License-Identifier: GPL-2.0-or-later
//! Rows and columns of contacts or vias, and the taps made with them.

use crate::rules::{Rules, expand};
use crate::{Shapes, count};
use iclp_geom::Rect;
use iclp_tech::{Connection, Device, LayerIndex, Technology};

/// The layer that a hole reaches at the top. Layers are listed from the bottom
/// of the chip upwards.
pub fn top(c: &Connection) -> Option<LayerIndex> {
    c.between.iter().copied().max()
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
        .filter(|l| hole.between.contains(l) && top(hole) != Some(*l))
        .ok_or_else(|| format!("A {via} can't join {on} to the layer above it."))?;
    // Diffusion for a transistor in a well has to be in one as well.
    let is_diffusion = |d: &&Device| d.diffusion == lower;
    let well = tech.devices.iter().find(is_diffusion).and_then(|d| d.well);
    block(tech, hole, lower, well, columns, rows)
}

pub fn tap(tech: &Technology, device: &str, columns: u32, rows: u32) -> Result<Shapes, String> {
    let d = crate::transistor::device(tech, device)?;
    let missing = || format!("This technology has no taps for {device}.");
    let layer = d.tap.ok_or_else(missing)?;
    let mut holes = tech.connections.iter();
    let hole = holes
        .find(|c| c.between.contains(&layer) && top(c) != Some(layer))
        .ok_or_else(missing)?;
    block(tech, hole, layer, d.well, columns, rows)
}

fn block(
    tech: &Technology,
    hole: &Connection,
    lower: LayerIndex,
    well: Option<LayerIndex>,
    columns: u32,
    rows: u32,
) -> Result<Shapes, String> {
    let (columns, rows) = (count("columns", columns)?, count("rows", rows)?);
    let rules = Rules(tech);
    let name = |l: LayerIndex| tech.layer_name(l).to_owned();
    let size = rules.hole(hole.via);
    let step = size + rules.gap(hole.via, hole.via);
    let all = Rect::new(0, 0, (columns - 1) * step + size, (rows - 1) * step + size);
    let mut out = Shapes::new();
    let around = |l| rules.enough(l, expand(all, rules.around(hole.via, l)));
    if let Some(w) = well {
        out.push((name(w), rules.well(w, lower, around(lower))));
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
