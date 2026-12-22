// SPDX-License-Identifier: GPL-2.0-or-later
//! The drawing canvas: the layout drawn by `iclp-render` on the GPU, the
//! grid and the editing overlays drawn by egui on top, and the mouse input
//! that drives the [`EditSession`].

use crate::palette as swatches;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use eframe::egui_wgpu::{self, wgpu};
use iclp_edit::{EditSession, Modifiers, Overlay, Pointer, Viewport};
use iclp_render::{Palette, Renderer, Scene, ViewParams};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Light background: closer to a printed drawing, and what the lessons'
/// pictures use.
pub const BACKGROUND: Color32 = Color32::from_rgb(250, 250, 247);
const GRID_DOT: Color32 = Color32::from_rgb(190, 190, 185);
const AXIS: Color32 = Color32::from_rgb(215, 215, 210);
const SELECTION: Color32 = Color32::from_rgb(255, 140, 0);
const RUBBER_BAND: Color32 = Color32::from_rgb(30, 110, 220);

/// Our renderer as stored in egui's callback resources, with the scene
/// generation it last uploaded.
struct GpuState {
    renderer: Renderer,
    uploaded: u64,
}

/// Puts the renderer where the paint callback can find it. Call once when
/// the app starts.
pub fn install(render_state: &egui_wgpu::RenderState) {
    let renderer = Renderer::new(&render_state.device, render_state.target_format, 1);
    render_state
        .renderer
        .write()
        .callback_resources
        .insert(GpuState {
            renderer,
            uploaded: u64::MAX,
        });
}

/// One frame's drawing request for the GPU.
struct LayoutPaint {
    scene: Arc<Scene>,
    generation: u64,
    view: ViewParams,
}

impl egui_wgpu::CallbackTrait for LayoutPaint {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(state) = resources.get_mut::<GpuState>() {
            if state.uploaded != self.generation {
                state.renderer.set_scene(device, queue, &self.scene);
                state.uploaded = self.generation;
            }
            state.renderer.set_view(queue, &self.view);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(state) = resources.get::<GpuState>() {
            state.renderer.draw(pass);
        }
    }
}

/// What the status bar shows about the canvas.
#[derive(Debug, Clone, Copy, Default)]
pub struct Status {
    /// Snapped cursor position in database units, if the pointer is over
    /// the canvas.
    pub cursor: Option<iclp_geom::Point>,
    /// Logical pixels per micrometre.
    pub pixels_per_micron: f64,
    /// Shapes with diagonal edges drawn as boxes.
    pub approximated: usize,
}

/// The canvas state that lives between frames.
pub struct Canvas {
    pub viewport: Viewport,
    scene: Arc<Scene>,
    /// What the cached scene was built from: design revision, cell and
    /// hidden layers.
    built_from: Option<(u64, iclp_db::CellId, BTreeSet<String>)>,
    generation: u64,
    /// The primary button went down on the canvas and is still held, so the
    /// release goes to the session even if it happens outside.
    primary_held: bool,
    /// Zoom to fit on the next frame, once the canvas size is known.
    fit_pending: bool,
}

impl Canvas {
    pub fn new() -> Self {
        Canvas {
            viewport: Viewport::new([800.0, 600.0]),
            scene: Arc::new(Scene::default()),
            built_from: None,
            generation: 0,
            primary_held: false,
            fit_pending: true,
        }
    }

    /// Zooms to show the whole cell on the next frame.
    pub fn fit_next_frame(&mut self) {
        self.fit_pending = true;
    }

    /// Forgets the cached scene, e.g. after opening another design.
    pub fn reset(&mut self) {
        self.built_from = None;
        self.primary_held = false;
        self.fit_pending = true;
    }

    fn refresh_scene(
        &mut self,
        session: &EditSession,
        palette: &Palette,
        hidden: &BTreeSet<String>,
    ) {
        let key = (session.revision(), session.cell(), hidden.clone());
        if self.built_from.as_ref() == Some(&key) {
            return;
        }
        let lib = session.library();
        let visible = |layer| {
            lib.layer_name(layer)
                .is_none_or(|name| !hidden.contains(name))
        };
        self.scene = Arc::new(Scene::build(lib, session.cell(), palette, &visible));
        self.generation += 1;
        self.built_from = Some(key);
    }

    /// Lays out the canvas in all the space `ui` has left, handles input and
    /// draws everything.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut EditSession,
        palette: &Palette,
        hidden: &BTreeSet<String>,
    ) -> Status {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.viewport.set_size([rect.width(), rect.height()]);
        if self.fit_pending && rect.width() > 1.0 && rect.height() > 1.0 {
            self.fit(session);
        }

        self.handle_input(ui, &response, rect, session);
        self.refresh_scene(session, palette, hidden);

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BACKGROUND);
        self.draw_grid(&painter, rect, session);

        let ppp = ui.ctx().pixels_per_point();
        painter.add(egui_wgpu::Callback::new_paint_callback(
            rect,
            LayoutPaint {
                scene: self.scene.clone(),
                generation: self.generation,
                view: ViewParams {
                    center: self.viewport.center(),
                    points_per_dbu: self.viewport.pixels_per_dbu(),
                    size_px: [rect.width() * ppp, rect.height() * ppp],
                    pixels_per_point: ppp,
                },
            },
        ));
        self.draw_overlays(&painter, rect, session, palette);

        let cursor = response
            .hover_pos()
            .map(|p| session.grid().snap(self.to_world(rect, p)));
        Status {
            cursor,
            pixels_per_micron: self.viewport.pixels_per_dbu()
                * f64::from(session.library().dbu_per_micron()),
            approximated: self.scene.approximated(),
        }
    }

    /// Zooms to show the whole cell, or a few micrometres around the origin
    /// for an empty one.
    pub fn fit(&mut self, session: &EditSession) {
        self.fit_pending = false;
        let dbu = i64::from(session.library().dbu_per_micron());
        let area = session
            .extent()
            .filter(|r| !r.is_empty())
            .unwrap_or(iclp_geom::Rect::new(-5 * dbu, -5 * dbu, 5 * dbu, 5 * dbu));
        self.viewport.fit(area);
    }

    fn to_world(&self, rect: Rect, p: Pos2) -> [f64; 2] {
        self.viewport.to_world([p.x - rect.min.x, p.y - rect.min.y])
    }

    fn to_screen(&self, rect: Rect, w: [f64; 2]) -> Pos2 {
        let s = self.viewport.to_screen(w);
        Pos2::new(rect.min.x + s[0], rect.min.y + s[1])
    }

    fn screen_rect(&self, rect: Rect, r: &iclp_geom::Rect) -> Rect {
        Rect::from_two_pos(
            self.to_screen(rect, [r.x0 as f64, r.y0 as f64]),
            self.to_screen(rect, [r.x1 as f64, r.y1 as f64]),
        )
    }

    fn handle_input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        rect: Rect,
        session: &mut EditSession,
    ) {
        // Picking tolerance: about four pixels at the current zoom.
        session.set_pick_tolerance(self.viewport.pixels_to_dbu(4.0).ceil() as i64);

        // Pan with the middle or right button.
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            let d = response.drag_delta();
            self.viewport.pan_pixels([d.x, d.y]);
        }

        let events = ui.input(|i| i.events.clone());
        let hovered = response.hovered();
        for event in events {
            match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                } => {
                    let mods = Modifiers {
                        shift: modifiers.shift,
                    };
                    let world = self.to_world(rect, pos);
                    if pressed && hovered && rect.contains(pos) {
                        self.primary_held = true;
                        session.pointer(Pointer::Down, world, mods);
                    } else if !pressed && self.primary_held {
                        self.primary_held = false;
                        session.pointer(Pointer::Up, world, mods);
                    }
                }
                egui::Event::PointerMoved(pos) if self.primary_held || rect.contains(pos) => {
                    let shift = ui.input(|i| i.modifiers.shift);
                    session.pointer(Pointer::Move, self.to_world(rect, pos), Modifiers { shift });
                }
                _ => {}
            }
        }

        // Zoom with the wheel (or a pinch / ctrl+wheel) around the pointer.
        if hovered && let Some(pos) = response.hover_pos() {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            let factor = f64::from(zoom) * (f64::from(scroll.y) * 0.002).exp();
            if (factor - 1.0).abs() > 1e-6 {
                self.viewport
                    .zoom_at([pos.x - rect.min.x, pos.y - rect.min.y], factor);
            }
        }
    }

    fn draw_grid(&self, painter: &egui::Painter, rect: Rect, session: &EditSession) {
        // Faint axes through the origin.
        let o = self.to_screen(rect, [0.0, 0.0]);
        painter.hline(rect.x_range(), o.y, Stroke::new(1.0, AXIS));
        painter.vline(o.x, rect.y_range(), Stroke::new(1.0, AXIS));

        let step = session
            .grid()
            .display_step(self.viewport.pixels_per_dbu(), 12.0);
        let visible = self.viewport.visible();
        let first = |v: i64| v.div_euclid(step) * step;
        let (x0, y0) = (first(visible.x0), first(visible.y0));
        let count = |a: i64, b: i64| (b - a) / step + 2;
        if count(x0, visible.x1).saturating_mul(count(y0, visible.y1)) > 40_000 {
            return; // Cannot happen with a 12 px step, but never draw millions.
        }
        let mut y = y0;
        while y <= visible.y1 + step {
            let mut x = x0;
            while x <= visible.x1 + step {
                let p = self.to_screen(rect, [x as f64, y as f64]);
                painter.rect_filled(Rect::from_center_size(p, Vec2::splat(1.5)), 0.0, GRID_DOT);
                x += step;
            }
            y += step;
        }
    }

    fn draw_overlays(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        session: &EditSession,
        palette: &Palette,
    ) {
        // Selection: an orange outline round each selected item.
        for item in session.selection().iter() {
            if let Some(b) = session.item_bbox(item) {
                let r = self.screen_rect(rect, &b).expand(1.0);
                painter.rect_stroke(r, 0.0, Stroke::new(2.0, SELECTION), StrokeKind::Outside);
            }
        }
        for overlay in session.overlays() {
            match overlay {
                Overlay::RubberBand(r) => {
                    let r = self.screen_rect(rect, &r);
                    painter.rect_filled(r, 0.0, RUBBER_BAND.gamma_multiply(0.12));
                    painter.rect_stroke(r, 0.0, Stroke::new(1.0, RUBBER_BAND), StrokeKind::Inside);
                }
                Overlay::Ghost { layer, rect: r } => {
                    let name = session.library().layer_name(layer).unwrap_or("");
                    let style = palette.style(name).1;
                    let r = self.screen_rect(rect, &r);
                    painter.rect_filled(r, 0.0, swatches::color(&style, 0.35));
                    painter.rect_stroke(
                        r,
                        0.0,
                        Stroke::new(1.5, swatches::color(&style, 1.0)),
                        StrokeKind::Inside,
                    );
                }
                Overlay::Moving { items, offset } => {
                    for item in items {
                        if let Some(b) = session.item_bbox(item) {
                            let moved = iclp_geom::Rect::new(
                                b.x0 + offset.x,
                                b.y0 + offset.y,
                                b.x1 + offset.x,
                                b.y1 + offset.y,
                            );
                            let r = self.screen_rect(rect, &moved);
                            painter.rect_stroke(
                                r,
                                0.0,
                                Stroke::new(1.5, Color32::from_gray(40)),
                                StrokeKind::Inside,
                            );
                        }
                    }
                }
                Overlay::Cursor(p) => {
                    let c = self.to_screen(rect, [p.x as f64, p.y as f64]);
                    let s = Stroke::new(1.0, Color32::from_gray(60));
                    painter.line_segment([c - Vec2::new(6.0, 0.0), c + Vec2::new(6.0, 0.0)], s);
                    painter.line_segment([c - Vec2::new(0.0, 6.0), c + Vec2::new(0.0, 6.0)], s);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_edit::Tool;

    /// Drives the canvas without a window or GPU: egui lays it out and
    /// reports input, the paint callback is simply never run.
    struct Harness {
        ctx: egui::Context,
        canvas: Canvas,
        session: EditSession,
        palette: Palette,
        hidden: BTreeSet<String>,
    }

    impl Harness {
        fn new() -> Self {
            let tech = iclp_tech::bundled("iclp-edu").unwrap();
            let lib = iclp_db::Library::new("t", 1000).with_technology("iclp-edu");
            let mut h = Harness {
                ctx: egui::Context::default(),
                canvas: Canvas::new(),
                session: EditSession::open(lib, "metal1"),
                palette: Palette::from_technology(&tech),
                hidden: BTreeSet::new(),
            };
            h.frame(vec![]);
            // 1 µm = 50 px, origin in the middle of the 400 x 400 canvas.
            h.canvas.viewport.set_center([0.0, 0.0]);
            h.canvas.viewport.set_pixels_per_dbu(0.05);
            h
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0))),
                events,
                ..Default::default()
            };
            let mut output = self.ctx.run_ui(input, |ui| {
                self.canvas
                    .show(ui, &mut self.session, &self.palette, &self.hidden);
            });
            output.textures_delta.clear();
        }

        fn button(&mut self, x: f32, y: f32, button: egui::PointerButton, pressed: bool) {
            self.frame(vec![egui::Event::PointerButton {
                pos: Pos2::new(x, y),
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }

        fn move_to(&mut self, x: f32, y: f32) {
            self.frame(vec![egui::Event::PointerMoved(Pos2::new(x, y))]);
        }
    }

    fn shapes(session: &EditSession) -> Vec<iclp_geom::Rect> {
        let lib = session.library();
        lib.cell(session.cell())
            .unwrap()
            .shapes()
            .map(|(_, _, s)| s.bbox())
            .collect()
    }

    #[test]
    fn dragging_with_the_box_tool_draws_a_rectangle_with_y_up() {
        let mut h = Harness::new();
        h.session.set_tool(Tool::Box);
        h.move_to(200.0, 200.0);
        h.button(200.0, 200.0, egui::PointerButton::Primary, true);
        h.move_to(230.0, 170.0);
        h.move_to(251.0, 149.0);
        h.button(251.0, 149.0, egui::PointerButton::Primary, false);
        // Up and to the right on screen is +x, +y in the layout; the corner
        // snaps from (1020, 1020) to the 0.1 µm grid.
        assert_eq!(
            shapes(&h.session),
            vec![iclp_geom::Rect::new(0, 0, 1000, 1000)]
        );
        assert!(h.session.revision() > 0);
    }

    #[test]
    fn clicking_selects_and_middle_dragging_pans() {
        let mut h = Harness::new();
        h.session.set_tool(Tool::Box);
        h.move_to(200.0, 200.0);
        h.button(200.0, 200.0, egui::PointerButton::Primary, true);
        h.move_to(250.0, 150.0);
        h.button(250.0, 150.0, egui::PointerButton::Primary, false);

        h.session.set_tool(Tool::Select);
        h.move_to(225.0, 175.0);
        h.button(225.0, 175.0, egui::PointerButton::Primary, true);
        h.button(225.0, 175.0, egui::PointerButton::Primary, false);
        assert_eq!(h.session.selection().len(), 1);

        h.button(225.0, 175.0, egui::PointerButton::Middle, true);
        for x in [240.0, 260.0, 280.0, 300.0, 325.0] {
            h.move_to(x, 175.0);
        }
        h.button(325.0, 175.0, egui::PointerButton::Middle, false);
        // Dragging 100 px right moves the view 2 µm left; the layout follows
        // the pointer and nothing was edited or deselected.
        let c = h.canvas.viewport.center();
        assert!((c[0] + 2000.0).abs() < 1.0, "centre {c:?}");
        assert!(c[1].abs() < 1e-9);
        assert_eq!(shapes(&h.session).len(), 1);
        assert_eq!(h.session.selection().len(), 1);
    }

    #[test]
    fn hidden_layers_are_left_out_of_the_scene() {
        let mut h = Harness::new();
        h.session.set_tool(Tool::Box);
        h.move_to(200.0, 200.0);
        h.button(200.0, 200.0, egui::PointerButton::Primary, true);
        h.move_to(250.0, 150.0);
        h.button(250.0, 150.0, egui::PointerButton::Primary, false);
        h.frame(vec![]);
        assert_eq!(h.canvas.scene.len(), 1);
        h.hidden.insert("metal1".into());
        h.frame(vec![]);
        assert_eq!(h.canvas.scene.len(), 0);
    }
}
