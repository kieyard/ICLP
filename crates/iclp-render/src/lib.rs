// SPDX-License-Identifier: GPL-2.0-or-later
//! Drawing ICLP layouts on the GPU with [wgpu](https://wgpu.rs) (Vulkan,
//! Metal or DirectX 12, whichever the computer has).
//!
//! Drawing happens in two steps:
//!
//! 1. [`Scene::build`] flattens a cell's hierarchy into one list of
//!    rectangles, each tagged with its layer's colour and fill pattern from
//!    the technology ([`Palette`]), sorted into the technology's drawing
//!    order. This is plain CPU work and is redone only when the design
//!    changes.
//! 2. A [`Renderer`] uploads the scene once and then draws it at any pan and
//!    zoom with a single instanced draw call: panning and zooming only update
//!    a small uniform, so even a million rectangles stay smooth.
//!
//! The renderer draws into any wgpu render pass, such as the one egui gives
//! the app's canvas, or an off-screen texture in tests.

mod gpu;

pub use gpu::{Renderer, ViewParams};

use iclp_db::{CellId, LayerId, Library};
use iclp_geom::{Rect, Region};
use iclp_tech::{FillPattern, LayerStyle, Technology};

/// Layer colours and patterns, in drawing order (first drawn first, so later
/// layers appear on top).
#[derive(Debug, Clone)]
pub struct Palette {
    entries: Vec<(String, LayerStyle)>,
}

/// Style for layers the technology does not define: grey outlines.
const UNKNOWN_STYLE: LayerStyle = LayerStyle {
    color: iclp_tech::Color {
        r: 128,
        g: 128,
        b: 128,
    },
    pattern: FillPattern::Outline,
    alpha: 0.5,
};

impl Palette {
    /// The technology's layers in their display order.
    pub fn from_technology(tech: &Technology) -> Self {
        Palette {
            entries: tech
                .layers
                .iter()
                .map(|l| (l.name.clone(), l.style))
                .collect(),
        }
    }

    /// Drawing slot and style for a layer name. Layers the technology does
    /// not define come last, drawn as grey outlines.
    pub fn style(&self, name: &str) -> (usize, LayerStyle) {
        self.entries
            .iter()
            .position(|(n, _)| n == name)
            .map_or((self.entries.len(), UNKNOWN_STYLE), |i| {
                (i, self.entries[i].1)
            })
    }
}

/// One rectangle as the GPU sees it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct RectInstance {
    /// x0, y0, x1, y1 in database units relative to the scene origin.
    pub rect: [f32; 4],
    /// sRGB colour and fill opacity as RGBA8, red in the low byte.
    pub color: u32,
    /// Fill pattern: 0 solid, 1 hatch, 2 back-hatch, 3 cross-hatch, 4 dots,
    /// 5 outline only.
    pub pattern: u32,
}

fn pack(style: &LayerStyle) -> u32 {
    let a = (style.alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    u32::from(style.color.r)
        | (u32::from(style.color.g) << 8)
        | (u32::from(style.color.b) << 16)
        | (a << 24)
}

fn pattern_code(p: FillPattern) -> u32 {
    match p {
        FillPattern::Solid => 0,
        FillPattern::Hatch => 1,
        FillPattern::BackHatch => 2,
        FillPattern::CrossHatch => 3,
        FillPattern::Dots => 4,
        FillPattern::Outline => 5,
    }
}

/// A cell flattened into rectangles, ready to upload.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    origin: [i64; 2],
    instances: Vec<RectInstance>,
    approximated: usize,
    extent: Option<Rect>,
}

impl Scene {
    /// Flattens `cell` and everything it places. Layers for which `visible`
    /// returns false are left out, and `derived` layers go on top. Polygons and wires are split into
    /// rectangles; the few shapes with diagonal edges are drawn as their
    /// bounding box for now (counted by [`approximated`](Self::approximated)).
    pub fn build(
        lib: &Library,
        cell: CellId,
        palette: &Palette,
        visible: &dyn Fn(LayerId) -> bool,
        derived: &[(LayerStyle, Region)],
    ) -> Scene {
        Self::build_with(lib, cell, palette, visible, derived, &|_| true, &[])
    }

    /// Like [`build`](Self::build), but leaves out what is inside placed cells
    /// for which `open` returns false, and draws `pins` on their layers.
    pub fn build_with(
        lib: &Library,
        cell: CellId,
        palette: &Palette,
        visible: &dyn Fn(LayerId) -> bool,
        derived: &[(LayerStyle, Region)],
        open: &dyn Fn(CellId) -> bool,
        pins: &[(LayerId, Rect)],
    ) -> Scene {
        let Some(extent) = lib.bbox(cell) else {
            return Scene::default();
        };
        // Coordinates are stored relative to the middle of the cell, so the
        // 32-bit floats the GPU uses keep full precision near the design.
        let origin = [extent.x0 / 2 + extent.x1 / 2, extent.y0 / 2 + extent.y1 / 2];
        let rel = |r: &Rect| {
            [
                (r.x0 - origin[0]) as f32,
                (r.y0 - origin[1]) as f32,
                (r.x1 - origin[0]) as f32,
                (r.y1 - origin[1]) as f32,
            ]
        };
        let mut slotted: Vec<(usize, RectInstance)> = Vec::new();
        let mut approximated = 0;
        for (layer, name) in lib.layer_names() {
            if !visible(layer) {
                continue;
            }
            let (slot, style) = palette.style(name);
            let color = pack(&style);
            let pattern = pattern_code(style.pattern);
            let mut push = |r: &Rect| {
                slotted.push((
                    slot,
                    RectInstance {
                        rect: rel(r),
                        color,
                        pattern,
                    },
                ))
            };
            for (_, r) in pins.iter().filter(|(l, _)| *l == layer) {
                push(r);
            }
            for flat in lib.query_open(cell, layer, extent, open) {
                match &flat.shape {
                    iclp_db::Shape::Rect(r) => push(r),
                    other => match other.to_region() {
                        Some(region) => region.rects().for_each(|r| push(&r)),
                        None => {
                            approximated += 1;
                            push(&other.bbox());
                        }
                    },
                }
            }
        }
        // Stable sort keeps each layer's shapes in database order.
        slotted.sort_by_key(|(slot, _)| *slot);
        let on_top = derived.iter().flat_map(|(style, region)| {
            region.rects().map(|r| RectInstance {
                rect: rel(&r),
                color: pack(style),
                pattern: pattern_code(style.pattern),
            })
        });
        Scene {
            origin,
            instances: slotted.into_iter().map(|(_, i)| i).chain(on_top).collect(),
            approximated,
            extent: Some(extent),
        }
    }

    /// Puts more rectangles under everything else, such as what is around the
    /// cell. They don't count towards [`extent`](Self::extent).
    pub fn beneath(mut self, under: &[(LayerStyle, Vec<Rect>)]) -> Scene {
        if self.is_empty()
            && let Some(r) = under.iter().flat_map(|(_, rects)| rects).next()
        {
            self.origin = [r.x0, r.y0];
        }
        let origin = self.origin;
        let below = under.iter().flat_map(|(style, rects)| {
            rects.iter().map(move |r| RectInstance {
                rect: [
                    (r.x0 - origin[0]) as f32,
                    (r.y0 - origin[1]) as f32,
                    (r.x1 - origin[0]) as f32,
                    (r.y1 - origin[1]) as f32,
                ],
                color: pack(style),
                pattern: pattern_code(style.pattern),
            })
        });
        self.instances = below.chain(self.instances.iter().copied()).collect();
        self
    }

    /// The point all instance coordinates are relative to.
    pub fn origin(&self) -> [i64; 2] {
        self.origin
    }

    /// The rectangles, in drawing order.
    pub fn instances(&self) -> &[RectInstance] {
        &self.instances
    }

    /// Number of rectangles.
    pub fn len(&self) -> usize {
        self.instances.len()
    }

    /// True if there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// Shapes with diagonal edges drawn as their bounding box.
    pub fn approximated(&self) -> usize {
        self.approximated
    }

    /// Bounding box of the whole cell, if it has any content.
    pub fn extent(&self) -> Option<Rect> {
        self.extent
    }
}
