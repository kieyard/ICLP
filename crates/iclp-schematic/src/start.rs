// SPDX-License-Identifier: GPL-2.0-or-later
//! Lays out the parts of a schematic to start a layout with.

use crate::wiring::Wiring;
use iclp_db::{CellId, Library, Schematic, Symbol};
use iclp_extract::CpuPartKind;
use iclp_gen::Part;
use iclp_geom::{Coord, Point, Rect};
use iclp_tech::{Channel, RuleCheck, Technology};

/// Something to place in a layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// A transistor to be drawn by the generator.
    Transistor(Part),
    /// Another cell.
    Cell(CellId),
}

/// The parts of a schematic in rows, without any wires: PMOS transistors at the
/// top, then the NMOS ones, then cells. In a row they are in the order in which
/// they are drawn, far enough apart to break no rules.
pub fn starting_layout(
    s: &Schematic,
    lib: &Library,
    tech: &Technology,
) -> Result<Vec<(Piece, Point)>, String> {
    let names = Wiring::new(s, tech).names;
    let gap = tech.rules.iter().filter_map(|r| match r.check {
        RuleCheck::Spacing { min, .. } => Some(min),
        _ => None,
    });
    let step = tech.lambda.or(tech.grid).unwrap_or(1).max(1);
    let up = |v: Coord| -(-v).div_euclid(step) * step;
    let gap = up(gap.max().unwrap_or(tech.unit()).max(tech.unit()));

    let mut order: Vec<usize> = (0..s.parts.len()).collect();
    order.sort_by_key(|i| {
        let at = s.parts[*i].place.offset;
        (at.x, -at.y)
    });
    let mut rows: [Vec<(Piece, Rect)>; 3] = Default::default();
    for i in order {
        match &s.parts[i].symbol {
            Symbol::Transistor {
                device,
                width,
                length,
            } => {
                let part = Part::Transistor {
                    device: device.clone(),
                    width: *width,
                    length: *length,
                    fingers: 1,
                };
                let shapes = part.draw(tech).map_err(|e| format!("{}: {e}", names[i]))?;
                let around = shapes.iter().map(|s| s.1).reduce(|a, b| a.union_bbox(&b));
                let kind = tech.devices.iter().find(|d| d.name == *device);
                let row = usize::from(kind.is_some_and(|d| d.channel == Channel::N));
                if let Some(around) = around {
                    rows[row].push((Piece::Transistor(part), around));
                }
            }
            Symbol::Cell { cell, copies, .. } => {
                let name = lib.cell(*cell).map_or("?", |c| c.name());
                // There is no layout for one.
                if CpuPartKind::of(name, []).is_some() {
                    continue;
                }
                let around = lib.bbox(*cell).ok_or_else(|| {
                    format!("{} can't be placed, as {name} has no layout yet", names[i])
                })?;
                let all = std::iter::repeat_n((Piece::Cell(*cell), around), *copies as usize);
                rows[2].extend(all);
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let mut top = 0;
    for row in rows.into_iter().filter(|r| !r.is_empty()) {
        let height = row.iter().map(|(_, b)| b.height()).max().unwrap_or(0);
        let mut left = 0;
        for (piece, b) in row {
            out.push((piece, Point::new(up(left - b.x0), up(top - height - b.y0))));
            left = up(left + b.width()) + gap;
        }
        top = -up(height - top) - gap;
    }
    Ok(out)
}
