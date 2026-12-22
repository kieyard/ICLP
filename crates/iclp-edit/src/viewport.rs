// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_geom::Rect;

/// The visible window onto the layout: where it is centred and how far it
/// is zoomed in.
///
/// Screen positions are logical pixels with the origin at the top-left of
/// the canvas and y pointing *down*, as GUI toolkits report them. Layout
/// ("world") positions are database units with y pointing *up*, as on a
/// chip drawing. World positions are `f64` here because the cursor can sit
/// between database units; snapping turns them into whole units.
#[derive(Debug, Clone, PartialEq)]
pub struct Viewport {
    center: [f64; 2],
    pixels_per_dbu: f64,
    size: [f32; 2],
}

impl Viewport {
    /// Most zoomed out: one pixel shows 10 mm (a whole wafer fits easily).
    pub const MIN_PIXELS_PER_DBU: f64 = 1e-7;
    /// Most zoomed in: one database unit is 50 pixels wide.
    pub const MAX_PIXELS_PER_DBU: f64 = 50.0;

    /// A viewport of `size` logical pixels centred on the origin, where one
    /// micrometre (1000 DBU) is 50 pixels.
    pub fn new(size: [f32; 2]) -> Self {
        Viewport {
            center: [0.0, 0.0],
            pixels_per_dbu: 0.05,
            size,
        }
    }

    /// Canvas size in logical pixels.
    pub fn size(&self) -> [f32; 2] {
        self.size
    }

    /// Called when the canvas is resized. The centre stays put.
    pub fn set_size(&mut self, size: [f32; 2]) {
        self.size = size;
    }

    /// The world position at the centre of the canvas.
    pub fn center(&self) -> [f64; 2] {
        self.center
    }

    /// Centres the view on a world position.
    pub fn set_center(&mut self, center: [f64; 2]) {
        self.center = center;
    }

    /// Zoom level: how many pixels one database unit spans.
    pub fn pixels_per_dbu(&self) -> f64 {
        self.pixels_per_dbu
    }

    /// Sets the zoom level, clamped to the allowed range.
    pub fn set_pixels_per_dbu(&mut self, scale: f64) {
        self.pixels_per_dbu = scale.clamp(Self::MIN_PIXELS_PER_DBU, Self::MAX_PIXELS_PER_DBU);
    }

    /// A distance in pixels, as database units at the current zoom.
    pub fn pixels_to_dbu(&self, px: f64) -> f64 {
        px / self.pixels_per_dbu
    }

    /// World position → screen position.
    pub fn to_screen(&self, w: [f64; 2]) -> [f32; 2] {
        [
            ((w[0] - self.center[0]) * self.pixels_per_dbu + f64::from(self.size[0]) / 2.0) as f32,
            (f64::from(self.size[1]) / 2.0 - (w[1] - self.center[1]) * self.pixels_per_dbu) as f32,
        ]
    }

    /// Screen position → world position.
    pub fn to_world(&self, s: [f32; 2]) -> [f64; 2] {
        [
            self.center[0]
                + (f64::from(s[0]) - f64::from(self.size[0]) / 2.0) / self.pixels_per_dbu,
            self.center[1]
                + (f64::from(self.size[1]) / 2.0 - f64::from(s[1])) / self.pixels_per_dbu,
        ]
    }

    /// The world area on screen, rounded outwards to whole database units.
    /// Use it to ask the database only for shapes that can be seen.
    pub fn visible(&self) -> Rect {
        let half_w = f64::from(self.size[0]) / 2.0 / self.pixels_per_dbu;
        let half_h = f64::from(self.size[1]) / 2.0 / self.pixels_per_dbu;
        let clamp = |v: f64| v.clamp(i64::MIN as f64 / 4.0, i64::MAX as f64 / 4.0) as i64;
        Rect::new(
            clamp((self.center[0] - half_w).floor()),
            clamp((self.center[1] - half_h).floor()),
            clamp((self.center[0] + half_w).ceil()),
            clamp((self.center[1] + half_h).ceil()),
        )
    }

    /// Zooms by `factor` (above 1 zooms in) keeping the world point under
    /// the screen position `anchor` fixed, so the thing under the cursor
    /// stays under the cursor.
    pub fn zoom_at(&mut self, anchor: [f32; 2], factor: f64) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let before = self.to_world(anchor);
        self.set_pixels_per_dbu(self.pixels_per_dbu * factor);
        let after = self.to_world(anchor);
        self.center[0] += before[0] - after[0];
        self.center[1] += before[1] - after[1];
    }

    /// Moves the view by a mouse drag of `delta` pixels: the layout follows
    /// the pointer.
    pub fn pan_pixels(&mut self, delta: [f32; 2]) {
        self.center[0] -= f64::from(delta[0]) / self.pixels_per_dbu;
        self.center[1] += f64::from(delta[1]) / self.pixels_per_dbu;
    }

    /// Zooms and centres so `area` fills the canvas with a margin of 5% on
    /// each side. An empty area is centred without changing the zoom.
    pub fn fit(&mut self, area: Rect) {
        self.center = [
            (area.x0 as f64 + area.x1 as f64) / 2.0,
            (area.y0 as f64 + area.y1 as f64) / 2.0,
        ];
        if area.is_empty() || self.size[0] <= 0.0 || self.size[1] <= 0.0 {
            return;
        }
        let sx = f64::from(self.size[0]) * 0.9 / area.width() as f64;
        let sy = f64::from(self.size[1]) * 0.9 / area.height() as f64;
        self.set_pixels_per_dbu(sx.min(sy));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }

    #[test]
    fn screen_and_world_convert_both_ways() {
        let mut v = Viewport::new([800.0, 600.0]);
        v.set_center([1000.0, -500.0]);
        // The canvas centre shows the view centre.
        assert!(close(v.to_world([400.0, 300.0]), [1000.0, -500.0]));
        // Up on screen is up in the layout: y flips.
        let above = v.to_world([400.0, 250.0]);
        assert!(above[1] > -500.0);
        // 50 px right is 1000 DBU at 0.05 px/DBU.
        assert!(close(v.to_world([450.0, 300.0]), [2000.0, -500.0]));
        let s = v.to_screen([2000.0, -500.0]);
        assert!((s[0] - 450.0).abs() < 1e-3 && (s[1] - 300.0).abs() < 1e-3);
    }

    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let mut v = Viewport::new([800.0, 600.0]);
        let cursor = [123.0, 456.0];
        let before = v.to_world(cursor);
        v.zoom_at(cursor, 3.0);
        assert!(close(v.to_world(cursor), before));
        assert!((v.pixels_per_dbu() - 0.15).abs() < 1e-12);
        v.zoom_at(cursor, 1.0 / 7.0);
        assert!(close(v.to_world(cursor), before));
    }

    #[test]
    fn zoom_is_clamped() {
        let mut v = Viewport::new([800.0, 600.0]);
        v.zoom_at([0.0, 0.0], 1e30);
        assert_eq!(v.pixels_per_dbu(), Viewport::MAX_PIXELS_PER_DBU);
        v.zoom_at([0.0, 0.0], 1e-30);
        assert_eq!(v.pixels_per_dbu(), Viewport::MIN_PIXELS_PER_DBU);
        v.zoom_at([0.0, 0.0], f64::NAN);
        assert_eq!(v.pixels_per_dbu(), Viewport::MIN_PIXELS_PER_DBU);
    }

    #[test]
    fn panning_follows_the_pointer() {
        let mut v = Viewport::new([800.0, 600.0]);
        let grabbed = v.to_world([100.0, 100.0]);
        v.pan_pixels([30.0, -20.0]);
        assert!(close(v.to_world([130.0, 80.0]), grabbed));
    }

    #[test]
    fn fit_shows_the_whole_area() {
        let mut v = Viewport::new([800.0, 600.0]);
        let area = Rect::new(-5000, 0, 15_000, 2000);
        v.fit(area);
        let vis = v.visible();
        assert!(vis.contains_rect(&area));
        // Width-limited: the area spans 90% of the width.
        assert!((area.width() as f64 * v.pixels_per_dbu() - 720.0).abs() < 1e-6);
    }

    #[test]
    fn visible_area_matches_the_canvas() {
        let v = Viewport::new([800.0, 600.0]);
        assert_eq!(v.visible(), Rect::new(-8000, -6000, 8000, 6000));
    }
}
