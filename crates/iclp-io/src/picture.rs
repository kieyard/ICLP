// SPDX-License-Identifier: GPL-2.0-or-later
//! Pictures of a layout, for reports and lessons: SVG, which stays sharp at
//! any size, and PNG, which opens anywhere.

use crate::Error;
use iclp_db::{CellId, Library, Shape};
use iclp_geom::{Path, PathEnd, Rect, Region};
use iclp_tech::{Color, FillPattern, LayerStyle, Technology};
use std::fmt::Write as _;

/// The longest side of a picture, in SVG units.
const LONGEST: f64 = 800.0;
/// Empty space around the design.
const MARGIN: f64 = 20.0;
/// PNG pixels to one SVG unit.
const SHARPNESS: usize = 2;
/// The width of an outline.
const LINE: f64 = 1.0;
const BACKGROUND: Color = Color {
    r: 250,
    g: 250,
    b: 247,
};
/// Layers the technology doesn't know, drawn as the app draws them.
const UNKNOWN: LayerStyle = LayerStyle {
    color: Color {
        r: 128,
        g: 128,
        b: 128,
    },
    pattern: FillPattern::Outline,
    alpha: 0.5,
};

type Loop = Vec<(f64, f64)>;

/// What is drawn on one layer.
enum Area {
    /// Everything has square corners, so overlapping shapes can be merged.
    Square(Region),
    /// Some edges are diagonal. All the loops go round the same way.
    Diagonal(Vec<Loop>),
}

/// A picture of one cell and everything placed in it.
pub struct Picture {
    bounds: Rect,
    layers: Vec<(LayerStyle, Area)>,
}

impl Picture {
    /// Gathers what to draw, leaving out layers that aren't `visible`. Derived
    /// layers go on top, if `derived` asks for them.
    /// Returns `None` if that leaves nothing.
    pub fn new(
        lib: &Library,
        cell: CellId,
        tech: &Technology,
        visible: &dyn Fn(&str) -> bool,
        derived: &dyn Fn(&str) -> bool,
    ) -> Option<Picture> {
        let everything = lib.bbox(cell)?;
        let mut found: Vec<_> = lib
            .layer_names()
            .filter(|(_, name)| visible(name))
            .map(|(id, name)| {
                let known = tech.layers.iter().position(|l| l.name == name);
                (known.unwrap_or(tech.layers.len()), id)
            })
            .collect();
        found.sort();
        let mut bounds: Option<Rect> = None;
        let mut layers = Vec::new();
        for (order, id) in found {
            let mut grow = |b: Rect| bounds = Some(bounds.map_or(b, |o| o.union_bbox(&b)));
            let area = match lib.region(cell, id) {
                Ok(region) => {
                    let Some(b) = region.bbox() else { continue };
                    grow(b);
                    Area::Square(region)
                }
                Err(_) => {
                    let shapes = lib.query(cell, id, everything);
                    for s in &shapes {
                        grow(s.shape.bbox());
                    }
                    Area::Diagonal(shapes.iter().flat_map(|s| loops(&s.shape)).collect())
                }
            };
            let style = tech.layers.get(order).map_or(UNKNOWN, |l| l.style);
            layers.push((style, area));
        }
        let drawn = |name: &str| match lib.find_layer(name) {
            Some(id) => lib.region(cell, id).ok(),
            None => Some(Region::new()),
        };
        for d in tech.derived.iter().filter(|d| derived(&d.name)) {
            let region = tech
                .any_layer(&d.name)
                .and_then(|l| tech.region(l, &drawn))
                .filter(|r| !r.is_empty());
            if let Some(region) = region
                && let Some(b) = region.bbox()
            {
                bounds = Some(bounds.map_or(b, |o| o.union_bbox(&b)));
                layers.push((d.style, Area::Square(region)));
            }
        }
        Some(Picture {
            bounds: bounds?,
            layers,
        })
    }

    /// SVG units to one database unit.
    fn scale(&self) -> f64 {
        let longest = self.bounds.width().max(self.bounds.height()).max(1);
        (LONGEST - 2.0 * MARGIN) / longest as f64
    }

    /// Width and height in SVG units.
    fn size(&self) -> (f64, f64) {
        let side = |d: i64| (d as f64 * self.scale() + 2.0 * MARGIN).ceil();
        (side(self.bounds.width()), side(self.bounds.height()))
    }

    /// Where a point in the design goes. Pictures count downwards from the top.
    fn place(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            MARGIN + (x - self.bounds.x0 as f64) * self.scale(),
            MARGIN + (self.bounds.y1 as f64 - y) * self.scale(),
        )
    }

    /// The picture as SVG.
    pub fn to_svg(&self) -> String {
        let hex = |c: Color| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b);
        let (w, h) = self.size();
        // Writing to a string can't fail.
        let mut out = String::new();
        let _ = writeln!(
            out,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">"
        );
        let _ = writeln!(
            out,
            "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>",
            hex(BACKGROUND)
        );
        for (i, (style, area)) in self.layers.iter().enumerate() {
            let color = hex(style.color);
            // Lines run a little past the tile, so that they join up.
            let rising = "M-1 1L1 -1M0 8L8 0M7 9L9 7";
            let falling = "M-1 7L1 9M0 0L8 8M7 -1L9 1";
            let (tile, lines) = match style.pattern {
                FillPattern::Hatch => (8, rising.to_owned()),
                FillPattern::BackHatch => (8, falling.to_owned()),
                FillPattern::CrossHatch => (8, format!("{rising}{falling}")),
                FillPattern::Dots => (4, "M0 .5H1".to_owned()),
                FillPattern::Solid | FillPattern::Outline => (0, String::new()),
            };
            let fill = if tile > 0 {
                let _ = writeln!(
                    out,
                    "<pattern id=\"p{i}\" width=\"{tile}\" height=\"{tile}\" patternUnits=\"userSpaceOnUse\">\
                     <rect width=\"{tile}\" height=\"{tile}\" fill=\"{color}\" fill-opacity=\"{:.3}\"/>\
                     <path d=\"{lines}\" stroke=\"{color}\" stroke-opacity=\"0.9\"/></pattern>",
                    wash(style)
                );
                format!("fill=\"url(#p{i})\"")
            } else if style.pattern == FillPattern::Outline {
                "fill=\"none\"".to_owned()
            } else {
                format!("fill=\"{color}\" fill-opacity=\"{:.3}\"", style.alpha)
            };
            let (outlines, rule) = match area {
                Area::Square(region) => {
                    let float = |p: iclp_geom::Point| (p.x as f64, p.y as f64);
                    let loops = region.contours();
                    let loops = loops
                        .into_iter()
                        .map(|l| l.into_iter().map(float).collect())
                        .collect();
                    (loops, "evenodd")
                }
                Area::Diagonal(loops) => (loops.clone(), "nonzero"),
            };
            let _ = write!(
                out,
                "<path {fill} fill-rule=\"{rule}\" stroke=\"{color}\" stroke-width=\"{LINE}\" d=\""
            );
            for l in &outlines {
                for (i, p) in l.iter().enumerate() {
                    let (x, y) = self.place(*p);
                    let step = if i == 0 { 'M' } else { 'L' };
                    let round = |v: f64| (v * 100.0).round() / 100.0;
                    let _ = write!(out, "{step}{} {}", round(x), round(y));
                }
                out.push('Z');
            }
            out.push_str("\"/>\n");
        }
        out.push_str("</svg>\n");
        out
    }

    /// The picture as pixels: its width and height, then RGBA from the top.
    pub fn to_rgba(&self) -> ([usize; 2], Vec<u8>) {
        let (w, h) = self.size();
        let (w, h) = (w as usize * SHARPNESS, h as usize * SHARPNESS);
        let mut colors = vec![[BACKGROUND.r, BACKGROUND.g, BACKGROUND.b].map(f32::from); w * h];
        for (style, area) in &self.layers {
            let mut on = vec![false; w * h];
            self.cover(area, &mut on, w, h);
            let inside = shrink(&on, w, h, LINE as usize * SHARPNESS);
            let color = [style.color.r, style.color.g, style.color.b].map(f32::from);
            for (i, pixel) in colors.iter_mut().enumerate().filter(|(i, _)| on[*i]) {
                let (x, y) = (i % w / SHARPNESS, i / w / SHARPNESS);
                let rising = (x + y) % 8 == 0;
                let falling = (x + 8 - y % 8) % 8 == 0;
                let line = match style.pattern {
                    FillPattern::Hatch => rising,
                    FillPattern::BackHatch => falling,
                    FillPattern::CrossHatch => rising || falling,
                    FillPattern::Dots => x % 4 == 0 && y % 4 == 0,
                    FillPattern::Solid | FillPattern::Outline => false,
                };
                let alpha = if !inside[i] {
                    1.0
                } else if line {
                    0.9
                } else {
                    match style.pattern {
                        FillPattern::Solid => style.alpha,
                        FillPattern::Outline => 0.0,
                        _ => wash(style),
                    }
                };
                for (p, c) in pixel.iter_mut().zip(color) {
                    *p += (c - *p) * alpha;
                }
            }
        }
        let rgba = colors
            .iter()
            .flat_map(|c| [c[0], c[1], c[2], 255.0])
            .map(|v| v.round() as u8)
            .collect();
        ([w, h], rgba)
    }

    /// Marks the pixels an area covers.
    fn cover(&self, area: &Area, on: &mut [bool], w: usize, h: usize) {
        let pixel = |p: (f64, f64)| {
            let (x, y) = self.place(p);
            (x * SHARPNESS as f64, y * SHARPNESS as f64)
        };
        // From and to, at least one pixel apart so that nothing disappears.
        let span = |a: f64, b: f64, end: usize| {
            let from = (a.round().max(0.0) as usize).min(end - 1);
            (from, (b.round().max(0.0) as usize).clamp(from + 1, end))
        };
        match area {
            Area::Square(region) => {
                for r in region.rects() {
                    let (x0, y0) = pixel((r.x0 as f64, r.y1 as f64));
                    let (x1, y1) = pixel((r.x1 as f64, r.y0 as f64));
                    let ((x0, x1), (y0, y1)) = (span(x0, x1, w), span(y0, y1, h));
                    for row in on.chunks_mut(w).take(y1).skip(y0) {
                        row[x0..x1].fill(true);
                    }
                }
            }
            Area::Diagonal(loops) => {
                for l in loops {
                    let l: Loop = l.iter().map(|p| pixel(*p)).collect();
                    let top = l.iter().map(|p| p.1).fold(f64::MAX, f64::min);
                    let bottom = l.iter().map(|p| p.1).fold(0.0, f64::max);
                    let (top, bottom) = span(top.floor(), bottom.ceil(), h);
                    for (y, row) in on.chunks_mut(w).enumerate().take(bottom).skip(top) {
                        // Where the middle of this row crosses the edges.
                        let mid = y as f64 + 0.5;
                        let mut xs: Vec<f64> = l
                            .iter()
                            .zip(l.iter().cycle().skip(1))
                            .filter(|(a, b)| (a.1 <= mid) != (b.1 <= mid))
                            .map(|(a, b)| a.0 + (mid - a.1) / (b.1 - a.1) * (b.0 - a.0))
                            .collect();
                        xs.sort_by(f64::total_cmp);
                        for [a, b] in xs.as_chunks().0 {
                            let (a, b) = span(*a, *b, w);
                            row[a..b].fill(true);
                        }
                    }
                }
            }
        }
    }

    /// Writes the picture as `.svg` or `.png`, going by the path's extension.
    pub fn save(&self, path: &std::path::Path) -> Result<(), Error> {
        match PictureFormat::from_path(path) {
            Some(PictureFormat::Svg) => crate::replace_file(path, self.to_svg().as_bytes()),
            Some(PictureFormat::Png) => {
                let (size, rgba) = self.to_rgba();
                crate::replace_file(path, &png(size, &rgba)?)
            }
            None => Err(Error::UnknownFormat(path.display().to_string())),
        }
    }
}

/// A kind of picture file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureFormat {
    /// Scalable Vector Graphics.
    Svg,
    /// Portable Network Graphics.
    Png,
}

impl PictureFormat {
    /// Picks the format from a path's extension, if it is a picture's.
    pub fn from_path(path: &std::path::Path) -> Option<PictureFormat> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "svg" => Some(PictureFormat::Svg),
            "png" => Some(PictureFormat::Png),
            _ => None,
        }
    }
}

/// How strongly the space between a pattern's lines is tinted.
fn wash(style: &LayerStyle) -> f32 {
    style.alpha * 0.3
}

/// The pixels that are further than `by` from the edge of what is on.
fn shrink(on: &[bool], w: usize, h: usize, by: usize) -> Vec<bool> {
    let all = |v: &[bool], i: usize, n: usize, at: usize, step: usize| {
        i >= by
            && i + by < n
            && (at - by * step..=at + by * step)
                .step_by(step)
                .all(|j| v[j])
    };
    let across: Vec<bool> = (0..on.len()).map(|i| all(on, i % w, w, i, 1)).collect();
    (0..on.len())
        .map(|i| all(&across, i / w, h, i, w))
        .collect()
}

/// The outlines of a shape on a layer that has diagonal edges.
fn loops(shape: &Shape) -> Vec<Loop> {
    let mut found: Vec<Loop> = match shape {
        Shape::Rect(r) => vec![corners(r)],
        Shape::Polygon(p) => {
            let points = p.points().iter();
            vec![points.map(|p| (p.x as f64, p.y as f64)).collect()]
        }
        Shape::Path(p) => match p.to_region() {
            Some(region) => region.rects().map(|r| corners(&r)).collect(),
            None => segments(p),
        },
    };
    for l in &mut found {
        let next = l.iter().cycle().skip(1);
        let area: f64 = l.iter().zip(next).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
        if area < 0.0 {
            l.reverse();
        }
    }
    found
}

fn corners(r: &Rect) -> Loop {
    let [x0, y0, x1, y1] = [r.x0, r.y0, r.x1, r.y1].map(|v| v as f64);
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// Each part of a wire as a box along it, reaching past the joints by half a
/// width as [`Path::to_region`] does.
fn segments(p: &Path) -> Vec<Loop> {
    let half = p.width as f64 / 2.0;
    let last = p.points.len() - 2;
    let mut out = Vec::new();
    for (i, w) in p.points.windows(2).enumerate() {
        let (dx, dy) = ((w[1].x - w[0].x) as f64, (w[1].y - w[0].y) as f64);
        let length = dx.hypot(dy);
        if length == 0.0 {
            continue;
        }
        let (ux, uy) = (dx / length * half, dy / length * half);
        let past = |end: bool| f64::from(!end || p.end == PathEnd::Square);
        let (a, b) = (past(i == 0), past(i == last));
        let (x0, y0) = (w[0].x as f64 - ux * a, w[0].y as f64 - uy * a);
        let (x1, y1) = (w[1].x as f64 + ux * b, w[1].y as f64 + uy * b);
        out.push(vec![
            (x0 + uy, y0 - ux),
            (x1 + uy, y1 - ux),
            (x1 - uy, y1 + ux),
            (x0 - uy, y0 + ux),
        ]);
    }
    out
}

/// Encodes RGBA pixels, from the top row down, as a PNG file.
pub fn png(size: [usize; 2], rgba: &[u8]) -> Result<Vec<u8>, Error> {
    let bad = |m: String| Error::Io(std::io::Error::other(m));
    let side = |n: usize| u32::try_from(n).map_err(|_| bad("the picture is too big".into()));
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, side(size[0])?, side(size[1])?);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| bad(e.to_string()))?;
    writer
        .write_image_data(rgba)
        .map_err(|e| bad(e.to_string()))?;
    writer.finish().map_err(|e| bad(e.to_string()))?;
    Ok(out)
}
