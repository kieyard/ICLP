// SPDX-License-Identifier: GPL-2.0-or-later
//! What you need to know about a cell to use it: its pins.

use crate::{CellId, LayerId, Library};
use iclp_geom::{Point, Rect};

/// Somewhere the outside world connects to a cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// The name on its label.
    pub name: String,
    /// The layer it is on.
    pub layer: LayerId,
    /// Where the label is.
    pub at: Point,
    /// The piece of the layer that is under the label. Empty if there is
    /// nothing there, or if anything on the layer has slanted edges.
    pub metal: Vec<Rect>,
}

impl Library {
    /// The pins of a cell, in its own coordinates.
    pub fn pins(&self, cell: CellId) -> Vec<Pin> {
        let Some(c) = self.cell(cell) else {
            return Vec::new();
        };
        let mut labels: Vec<_> = c.labels().map(|(_, l)| l).filter(|l| l.pin).collect();
        labels.sort_by_key(|l| l.layer);
        let mut out = Vec::new();
        for on_layer in labels.chunk_by(|a, b| a.layer == b.layer) {
            let layer = on_layer[0].layer;
            let pieces = match self.region(cell, layer) {
                Ok(r) => r.components(),
                Err(_) => Vec::new(),
            };
            for l in on_layer {
                let piece = pieces.iter().find(|p| p.contains(l.at));
                out.push(Pin {
                    name: l.text.clone(),
                    layer,
                    at: l.at,
                    metal: piece.map_or(Vec::new(), |p| p.rects().collect()),
                });
            }
        }
        out
    }
}
