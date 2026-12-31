// SPDX-License-Identifier: GPL-2.0-or-later
//! The drawing canvas: the layout drawn by `iclp-render` on the GPU, the
//! grid and the editing overlays drawn by egui on top, and the mouse input
//! that drives the [`EditSession`].

use crate::boxes::{self, Boxes};
use crate::nets::Highlight;
use crate::palette as swatches;
use crate::probe;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use eframe::egui_wgpu::{self, wgpu};
use iclp_drc::Violation;
use iclp_edit::{EditSession, Item, Modifiers, Overlay, Pointer, Tool, Viewport};
use iclp_geom::Point;
use iclp_render::{Palette, Renderer, Scene, ViewParams};
use iclp_sim::{Level, Switch};
use iclp_tech::Technology;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The most edges of wires to draw at once.
const MOST_EDGES: usize = 100_000;
/// Anything smaller than this can't be seen, in points.
const SPECK: f32 = 0.5;
/// What a script marked.
const SHOWN: Color32 = Color32::from_rgb(20, 90, 230);
/// The most of its places that are drawn.
const MOST_PLACES: usize = 20_000;
/// Light background: closer to a printed drawing, and what the lessons'
/// pictures use.
pub const BACKGROUND: Color32 = Color32::from_rgb(250, 250, 247);
/// The most labels to draw at once. More than this and nobody could read them.
const MOST_LABELS: usize = 2000;
const GRID_DOT: Color32 = Color32::from_rgb(190, 190, 185);
const AXIS: Color32 = Color32::from_rgb(215, 215, 210);
const SELECTION: Color32 = Color32::from_rgb(255, 140, 0);
const PROBLEM: Color32 = Color32::from_rgb(214, 0, 60);
/// A black box is pale, so that wires over it can be seen.
const BOX: Color32 = Color32::from_rgb(226, 228, 234);
const BOX_EDGE: Color32 = Color32::from_rgb(40, 44, 60);
const CUT: Color32 = Color32::from_rgb(40, 40, 40);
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

/// Broken design rules to mark on the canvas.
pub struct Marks<'a> {
    pub violations: &'a [Violation],
    /// The one being explained, drawn stronger and with its distance.
    pub selected: Option<usize>,
    /// The design has changed since the check, so draw them faintly.
    pub outdated: bool,
    pub tech: &'a Technology,
    /// Outlines a lesson asks the learner to trace, by layer.
    pub ghost: &'a [(String, iclp_geom::Rect)],
    /// Derived layers to show, by name.
    pub derived: &'a BTreeSet<String>,
    /// A net to light up while the rest steps back.
    pub net: Option<&'a Highlight>,
    /// The circuit, to point out its transistors.
    pub circuit: Option<&'a iclp_extract::Circuit>,
    /// Only write the transistors' numbers on them.
    pub numbers: bool,
    /// Where the layout is cut to be seen from the side, and the place along it
    /// that is being pointed at there.
    pub cut: Option<(iclp_extract::Cut, Option<i64>)>,
    /// The levels come from a processor that runs a program.
    pub debugging: bool,
    /// The levels of the wires, while simulating.
    pub probe: Option<probe::View<'a>>,
    /// Which placed cells are black boxes.
    pub boxes: &'a boxes::Choice,
    /// The transistor picked from the list, or the bad gate after them all.
    pub picked: Option<usize>,
    /// Places that a script marked.
    pub shown: &'a [iclp_geom::Rect],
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

type BuiltFrom = (
    u64,
    iclp_db::CellId,
    BTreeSet<String>,
    BTreeSet<String>,
    boxes::Choice,
);

/// The canvas state that lives between frames.
pub struct Canvas {
    pub viewport: Viewport,
    scene: Arc<Scene>,
    /// What the cached scene was built from: design revision, cell, hidden
    /// layers, derived layers and black boxes.
    built_from: Option<BuiltFrom>,
    /// The placed cells that are shown as boxes.
    boxes: Boxes,
    /// The light and the simulated wires without what is inside the boxes, and
    /// what they were made from.
    lit: Option<(u64, Highlight, Highlight)>,
    levels: Option<((u64, u64), probe::Shapes)>,
    generation: u64,
    /// The primary button went down on the canvas and is still held, so the
    /// release goes to the session even if it happens outside.
    primary_held: bool,
    /// Zoom to fit on the next frame, once the canvas size is known.
    fit_pending: bool,
    /// Fit this instead of the cell, once.
    fit_area: Option<iclp_geom::Rect>,
    /// Keep this place on screen, once.
    uncover: Option<iclp_geom::Point>,
}

impl Canvas {
    pub fn new() -> Self {
        Canvas {
            viewport: Viewport::new([800.0, 600.0]),
            scene: Arc::new(Scene::default()),
            built_from: None,
            boxes: Boxes::default(),
            lit: None,
            levels: None,
            generation: 0,
            primary_held: false,
            fit_pending: true,
            fit_area: None,
            uncover: None,
        }
    }

    /// Zooms to show the whole cell on the next frame.
    pub fn fit_next_frame(&mut self) {
        self.fit_pending = true;
    }

    /// Zooms to show `area` on the next frame.
    pub fn fit_area_next_frame(&mut self, area: iclp_geom::Rect) {
        self.fit_pending = true;
        self.fit_area = Some(area);
    }

    /// Whether all of an area can be seen, big enough to notice.
    pub fn shows(&self, area: &iclp_geom::Rect) -> bool {
        let size = self.viewport.size();
        let a = self.viewport.to_screen([area.x0 as f64, area.y0 as f64]);
        let b = self.viewport.to_screen([area.x1 as f64, area.y1 as f64]);
        let inside =
            |p: [f32; 2]| (0.0..=size[0]).contains(&p[0]) && (0.0..=size[1]).contains(&p[1]);
        inside(a) && inside(b) && (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) >= 6.0
    }

    /// Forgets the cached scene, e.g. after opening another design.
    pub fn reset(&mut self) {
        self.built_from = None;
        self.primary_held = false;
        self.fit_pending = true;
    }

    /// Draws the design afresh but keeps the view.
    pub fn redraw(&mut self) {
        self.built_from = None;
        self.primary_held = false;
    }

    fn refresh_scene(
        &mut self,
        session: &EditSession,
        palette: &Palette,
        hidden: &BTreeSet<String>,
        marks: &Marks<'_>,
    ) {
        let key = (
            session.revision(),
            session.cell(),
            hidden.clone(),
            marks.derived.clone(),
            marks.boxes.clone(),
        );
        if self.built_from.as_ref() == Some(&key) {
            return;
        }
        let lib = session.library();
        let visible = |layer| {
            lib.layer_name(layer)
                .is_none_or(|name| !hidden.contains(name))
        };
        let open = |cell| !marks.boxes.is_box(lib, cell);
        let drawn = |name: &str| match lib.find_layer(name) {
            Some(id) => lib.region_open(session.cell(), id, &open).ok(),
            None => Some(iclp_geom::Region::new()),
        };
        let derived: Vec<_> = marks
            .derived
            .iter()
            .filter_map(|name| {
                let layer = marks.tech.any_layer(name)?;
                let region = marks.tech.region(layer, &drawn)?;
                Some((*marks.tech.layer_style(layer), region))
            })
            .collect();
        let around = surroundings(session, palette, &visible);
        self.boxes = Boxes::new(lib, session.cell(), marks.boxes, marks.tech);
        let cell = session.cell();
        let scene = Scene::build_with(lib, cell, palette, &visible, &derived, &open);
        let scene = scene.beneath(&around);
        self.scene = Arc::new(scene);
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
        marks: &Marks<'_>,
    ) -> Status {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.viewport.set_size([rect.width(), rect.height()]);
        if self.fit_pending && rect.width() > 1.0 && rect.height() > 1.0 {
            self.fit(session);
        }
        if let Some(place) = self.uncover.take() {
            self.uncover(place);
        }

        // Outlines help the hand where the grid is too fine to do so.
        let reach = (7.0 / self.viewport.pixels_per_dbu()) as i64;
        let fine = reach > session.grid().pitch();
        let guides = marks.ghost.iter().filter(|_| fine).map(|g| g.1);
        session.set_guides(guides, reach);
        self.handle_input(ui, &response, rect, session);
        self.refresh_scene(session, palette, hidden, marks);

        let pointer = response.hover_pos();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BACKGROUND);
        self.draw_grid(&painter, rect, session);
        self.draw_ghost(&painter, rect, marks.ghost, palette, 0.12);
        self.draw_boxes(&painter, rect);
        self.look_outside(session, marks);
        if marks.probe.is_none() && marks.net.is_none() {
            self.draw_rails(&painter, rect, session, marks, palette, hidden);
        }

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
        if let Some(view) = marks.probe {
            painter.rect_filled(rect, 0.0, BACKGROUND.gamma_multiply(0.85));
            self.draw_rails(&painter, rect, session, marks, palette, hidden);
            let view = match &self.levels {
                Some((_, shapes)) => view.with(shapes),
                None => view,
            };
            self.draw_levels(&painter, rect, view, marks.tech, hidden);
        }
        if let Some(net) = marks.net.filter(|n| !n.layers.is_empty()) {
            painter.rect_filled(rect, 0.0, BACKGROUND.gamma_multiply(0.8));
            self.draw_rails(&painter, rect, session, marks, palette, hidden);
            let net = self.lit.as_ref().map_or(net, |(_, _, seen)| seen);
            self.draw_net(&painter, rect, net, palette, hidden);
        }
        // Again without the fill, so outlines show on top of other layers.
        self.draw_ghost(&painter, rect, marks.ghost, palette, 0.0);
        self.draw_shown(&painter, rect, marks.shown);
        let hovered = self.draw_marks(&painter, rect, marks, pointer);
        if let Some(net) = marks.net {
            self.draw_route(&painter, rect, net);
        }
        if let Some(view) = marks.probe {
            self.draw_flow(&painter, rect, view);
        }
        let transistor = marks
            .circuit
            .and_then(|c| self.draw_transistors(&painter, rect, c, marks, palette, pointer));
        self.draw_pins(&painter, rect, session, marks, palette, hidden, pointer);
        self.draw_labels(&painter, rect, session, palette, hidden, marks.probe);
        if marks.probe.is_some() && marks.net.is_none() && !marks.debugging {
            let text = match session.tool() {
                Tool::Probe => "Simulating  ·  click an input to switch it  ·  Esc to stop",
                _ => "Simulating  ·  P to use the probe again",
            };
            draw_caption(&painter, rect, text.to_owned());
        }
        if let Some(net) = marks.net {
            draw_caption(&painter, rect, format!("{}  ·  Esc to stop", net.title));
        }
        if let Some((cut, at)) = marks.cut {
            self.draw_cut(&painter, rect, cut, at);
        }
        self.draw_overlays(&painter, rect, session, palette);
        // Say what is wrong when pointing at a mark, but not while drawing.
        if let Some(v) = hovered
            && session.tool() == Tool::Select
            && !self.primary_held
        {
            response.on_hover_text_at_pointer(iclp_drc::describe(v, marks.tech));
        } else if let Some(text) = transistor
            && matches!(session.tool(), Tool::Select | Tool::Net | Tool::Probe)
            && !self.primary_held
        {
            response.on_hover_text_at_pointer(text);
        }

        let cursor = pointer.map(|p| session.target(self.to_world(rect, p)));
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
        if let Some(area) = self.fit_area.take() {
            self.viewport.fit(area);
            return;
        }
        let dbu = i64::from(session.library().dbu_per_micron());
        let area = session
            .extent()
            .filter(|r| !r.is_empty())
            .unwrap_or(iclp_geom::Rect::new(-5 * dbu, -5 * dbu, 5 * dbu, 5 * dbu));
        self.viewport.fit(area);
    }

    /// The part of the layout on screen.
    pub fn visible(&self) -> iclp_geom::Rect {
        self.viewport.visible()
    }

    /// Keeps the view where it was when the coordinates change.
    pub fn follow(&mut self, change: &iclp_geom::Transform) {
        let [x, y] = self.viewport.center().map(|v| v.round() as i64);
        let p = change.apply(iclp_geom::Point::new(x, y));
        self.viewport.set_center([p.x as f64, p.y as f64]);
    }

    /// Keeps a place on screen if a panel is about to open over it.
    pub fn uncover_next_frame(&mut self, place: iclp_geom::Point) {
        self.uncover = Some(place);
    }

    fn uncover(&mut self, place: iclp_geom::Point) {
        const EDGE: f32 = 30.0;
        let [_, height] = self.viewport.size();
        let [_, y] = self.viewport.to_screen([place.x as f64, place.y as f64]);
        if y > height - EDGE {
            // Half way up, to show what is around it as well.
            self.viewport.pan_pixels([0.0, height / 2.0 - y]);
        }
    }

    /// Brings `area` into view: pans if it is off screen, and zooms if it
    /// would be too small to see or doesn't fit. `unit` is a typical small
    /// distance in the technology.
    pub fn reveal(&mut self, area: iclp_geom::Rect, unit: i64) {
        let size = self.viewport.size();
        let scale = self.viewport.pixels_per_dbu();
        let (w, h) = (area.width() as f64 * scale, area.height() as f64 * scale);
        let fits = w < f64::from(size[0]) * 0.9 && h < f64::from(size[1]) * 0.9;
        let readable = unit as f64 * scale >= 4.0;
        if !fits || !readable {
            // Leave room for the surroundings.
            let margin = (area.width().max(area.height()) / 2).max(unit * 15);
            self.viewport.fit(iclp_geom::Rect::new(
                area.x0 - margin,
                area.y0 - margin,
                area.x1 + margin,
                area.y1 + margin,
            ));
        } else if !self.viewport.visible().contains_rect(&area) {
            self.viewport.set_center([
                (area.x0 + area.x1) as f64 / 2.0,
                (area.y0 + area.y1) as f64 / 2.0,
            ]);
        }
    }

    /// Dashed outlines to trace, labelled with their layer so that nobody has
    /// to rely on telling the colours apart.
    fn draw_ghost(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        ghost: &[(String, iclp_geom::Rect)],
        palette: &Palette,
        fill: f32,
    ) {
        for (layer, area) in ghost {
            let style = palette.style(layer).1;
            let r = self.screen_rect(rect, area);
            painter.rect_filled(r, 0.0, swatches::color(&style, fill));
            let corners = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            for shape in egui::Shape::dashed_line(
                &corners,
                Stroke::new(2.0, swatches::color(&style, 1.0)),
                7.0,
                5.0,
            ) {
                painter.add(shape);
            }
            painter.text(
                r.left_top() - Vec2::new(0.0, 3.0),
                egui::Align2::LEFT_BOTTOM,
                layer,
                egui::FontId::proportional(13.0),
                Color32::from_gray(40),
            );
        }
    }

    /// The places that a script marked. Blue, as problems are red.
    fn draw_shown(&self, painter: &egui::Painter, rect: Rect, shown: &[iclp_geom::Rect]) {
        let places = shown.iter().map(|r| self.screen_rect(rect, r));
        let places = places.filter(|r| r.expand(5.0).intersects(rect));
        for r in places.take(MOST_PLACES) {
            let r = Rect::from_center_size(r.center(), r.size().max(Vec2::splat(5.0)));
            painter.rect_filled(r, 0.0, SHOWN.gamma_multiply(0.35));
            painter.rect_stroke(r, 0.0, Stroke::new(2.0, SHOWN), StrokeKind::Outside);
        }
    }

    /// Draws the marks and returns the violation under the pointer.
    fn draw_marks<'a>(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        marks: &Marks<'a>,
        pointer: Option<Pos2>,
    ) -> Option<&'a Violation> {
        let mut hovered = None;
        let selected = marks.selected.and_then(|i| marks.violations.get(i));
        let others = marks
            .violations
            .iter()
            .take(crate::problems::MOST_SHOWN)
            .enumerate()
            .filter(|(i, _)| Some(*i) != marks.selected)
            .map(|(_, v)| (v, false));
        // The selected one last, so it is on top.
        for (v, strong) in others.chain(selected.map(|v| (v, true))) {
            let fade = if marks.outdated { 0.4 } else { 1.0 };
            for m in &v.markers {
                // Marks can be a line or a point, so give them some size.
                let r = self.screen_rect(rect, m);
                let r = Rect::from_center_size(r.center(), r.size().max(Vec2::splat(5.0)));
                if !r.intersects(rect) {
                    continue;
                }
                // While one problem is explained, the rest step back.
                let (fill, line, width) = match (strong, selected) {
                    (true, _) => (0.45, 1.0, 2.5),
                    (false, None) => (0.25, 1.0, 1.5),
                    (false, Some(_)) => (0.0, 0.5, 1.0),
                };
                painter.rect_filled(r, 0.0, PROBLEM.gamma_multiply(fill * fade));
                painter.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(width, PROBLEM.gamma_multiply(line * fade)),
                    StrokeKind::Outside,
                );
                if pointer.is_some_and(|p| r.expand(3.0).contains(p)) {
                    hovered = Some(v);
                }
            }
            if strong && let Some((a, b)) = v.between {
                self.draw_dimension(painter, rect, marks.tech, a, b);
            }
        }
        hovered
    }

    /// A line between two points with end ticks and its length.
    fn draw_dimension(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        tech: &Technology,
        a: iclp_geom::Point,
        b: iclp_geom::Point,
    ) {
        if a == b {
            return;
        }
        let pa = self.to_screen(rect, [a.x as f64, a.y as f64]);
        let pb = self.to_screen(rect, [b.x as f64, b.y as f64]);
        let across = (pb - pa).normalized().rot90() * 6.0;
        let line = Stroke::new(1.5, Color32::BLACK);
        painter.line_segment([pa, pb], line);
        for p in [pa, pb] {
            painter.line_segment([p - across, p + across], line);
        }
        let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
        let text = painter.layout_no_wrap(
            iclp_drc::describe_length(dx.hypot(dy).floor() as i64, tech),
            egui::FontId::proportional(13.0),
            Color32::BLACK,
        );
        // Beside the line, clear of the gap it measures.
        let pos = pa + (pb - pa) / 2.0 + Vec2::new(10.0, 10.0);
        let back = Rect::from_min_size(pos, text.size()).expand(3.0);
        painter.rect_filled(back, 3.0, Color32::from_white_alpha(230));
        painter.galley(pos, text, Color32::BLACK);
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

    /// Draws the net again, on top of a faded layout.
    fn draw_net(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        net: &Highlight,
        palette: &Palette,
        hidden: &BTreeSet<String>,
    ) {
        for (layer, region) in &net.layers {
            if hidden.contains(layer) {
                continue;
            }
            let style = palette.style(layer).1;
            let line = Stroke::new(2.0, swatches::color(&style, 1.0));
            let edges = self.edges(rect, region.outline().iter().map(|e| (e, line)));
            let color = swatches::color(&style, if edges.is_some() { 0.45 } else { 0.9 });
            let mut fill = egui::Mesh::default();
            for r in region.rects() {
                let r = self.screen_rect(rect, &r);
                if r.intersects(rect) && r.width().max(r.height()) >= SPECK {
                    fill.add_colored_rect(r, color);
                }
            }
            painter.add(fill);
            for (ends, line) in edges.unwrap_or_default() {
                painter.line_segment(ends, line);
            }
        }
    }

    /// The edges that are on screen. None if there are so many that they would
    /// cover everything, and take more memory than a graphics card has.
    fn edges<'a>(
        &self,
        rect: Rect,
        all: impl Iterator<Item = (&'a (iclp_geom::Point, iclp_geom::Point), Stroke)>,
    ) -> Option<Vec<([Pos2; 2], Stroke)>> {
        let mut out = Vec::new();
        for ((a, b), line) in all {
            let ends = [a, b].map(|p| self.to_screen(rect, [p.x as f64, p.y as f64]));
            if Rect::from_two_pos(ends[0], ends[1]).intersects(rect) {
                if out.len() == MOST_EDGES {
                    return None;
                }
                out.push((ends, line));
            }
        }
        Some(out)
    }

    /// Draws every wire again in the colour of its level. X has stripes and Z isn't filled, for anyone who can't tell the
    /// colours apart.
    fn draw_levels(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        view: probe::View<'_>,
        tech: &Technology,
        hidden: &BTreeSet<String>,
    ) {
        let shown = |layer| !hidden.contains(tech.layer_name(layer));
        let outlines = view.outlines().filter(|(_, layer, ..)| shown(*layer));
        let outlines = outlines.flat_map(|(level, _, outline, strong)| {
            let line = Stroke::new(1.5, probe::color(level).gamma_multiply(strong));
            outline.iter().map(move |e| (e, line))
        });
        let edges = self.edges(rect, outlines);
        let strength = if edges.is_some() { 0.4 } else { 0.8 };
        let mut fill = egui::Mesh::default();
        for (level, layer, area, strong) in view.rects() {
            let r = self.screen_rect(rect, area);
            let is_speck = r.width().max(r.height()) < SPECK;
            if !shown(layer) || !r.intersects(rect) || is_speck {
                continue;
            }
            match level {
                Level::One | Level::Zero => {
                    fill.add_colored_rect(r, probe::color(level).gamma_multiply(strength * strong));
                }
                Level::Floating => {}
                _ if edges.is_none() => {
                    fill.add_colored_rect(r, probe::color(level).gamma_multiply(0.4));
                }
                Level::Fight | Level::Unknown => {
                    let r = r.intersect(rect);
                    let line = Stroke::new(1.5, probe::color(level).gamma_multiply(0.7));
                    stripes(r, |a, b| {
                        painter.line_segment([a, b], line);
                    });
                }
            }
        }
        painter.add(fill);
        for (ends, line) in edges.unwrap_or_default() {
            painter.line_segment(ends, line);
        }
        for (layer, outline) in view.slowest() {
            if !shown(layer) {
                continue;
            }
            for (from, to) in outline {
                let a = self.to_screen(rect, [from.x as f64, from.y as f64]);
                let b = self.to_screen(rect, [to.x as f64, to.y as f64]);
                if Rect::from_two_pos(a, b).intersects(rect) {
                    painter.line_segment([a, b], Stroke::new(3.0, probe::SLOWEST));
                }
            }
        }
        for (level, area) in view.tags() {
            let r = self.screen_rect(rect, area);
            if r.width().min(r.height()) >= 14.0 && r.intersects(rect) {
                let font = egui::FontId::proportional(12.0);
                let color = probe::color(level);
                painter.circle_filled(r.center(), 8.0, Color32::from_white_alpha(230));
                painter.text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    level.symbol(),
                    font,
                    color,
                );
            }
        }
    }

    /// Arrows from where a level is held to the wire that was clicked.
    fn draw_flow(&self, painter: &egui::Painter, rect: Rect, view: probe::View<'_>) {
        for route in view.routes() {
            let level = if route.level { Level::One } else { Level::Zero };
            let line = Stroke::new(3.5, probe::color(level));
            let parts: Vec<([Pos2; 2], bool)> = route
                .parts
                .iter()
                .map(|p| {
                    let ends = [p.from, p.to];
                    let ends = ends.map(|p| self.to_screen(rect, [p.x as f64, p.y as f64]));
                    (ends, p.over)
                })
                .collect();
            for (ends, _) in &parts {
                painter.line_segment(*ends, Stroke::new(7.0, Color32::WHITE));
            }
            for (ends, over) in parts {
                match over {
                    true => painter.extend(egui::Shape::dashed_line(&ends, line, 5.0, 5.0)),
                    false => {
                        painter.line_segment(ends, line);
                    }
                }
                let along = ends[1] - ends[0];
                if over || along.length() < 24.0 {
                    continue;
                }
                let (tip, d) = (ends[0] + along * 0.6, along.normalized());
                let side = d.rot90() * 8.0;
                let head = vec![tip + d * 7.0, tip - d * 7.0 + side, tip - d * 7.0 - side];
                let edge = Stroke::new(1.0, Color32::WHITE);
                painter.add(egui::Shape::convex_polygon(head, line.color, edge));
            }
        }
    }

    /// Outlines every transistor's channel in the colour of its diffusion, with
    /// its kind and size if there is room. Returns what to say about the one
    /// under the pointer.
    fn draw_transistors(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        circuit: &iclp_extract::Circuit,
        marks: &Marks<'_>,
        palette: &Palette,
        pointer: Option<Pos2>,
    ) -> Option<String> {
        let tech = marks.tech;
        let mut hovered = None;
        let good = circuit.transistors.iter().map(|t| (&t.channel, Some(t)));
        let bad = circuit.bad_gates.iter().map(|b| (&b.channel, None));
        for (i, (channel, t)) in good.chain(bad).enumerate() {
            // Inside a black box, transistors are of no concern.
            let area = channel.bbox().filter(|b| !self.boxes.covers(b));
            let Some(r) = area.map(|b| self.screen_rect(rect, &b)) else {
                continue;
            };
            if !r.intersects(rect) {
                continue;
            }
            let state = marks.probe.filter(|_| t.is_some()).map(|v| v.switch(i));
            let color = match t {
                Some(_) if state.is_some() => match state {
                    Some(Switch::On) => Color32::from_rgb(0, 120, 60),
                    _ => Color32::from_gray(90),
                },
                Some(t) => {
                    let diffusion = tech.devices[t.device].diffusion;
                    swatches::color(&palette.style(tech.layer_name(diffusion)).1, 1.0)
                }
                None => PROBLEM,
            };
            let picked = marks.picked == Some(i);
            let ring = if picked { SELECTION } else { color };
            painter.rect_filled(r, 0.0, Color32::from_white_alpha(120));
            let width = if picked { 4.0 } else { 2.5 };
            painter.rect_stroke(r, 0.0, Stroke::new(width, ring), StrokeKind::Outside);
            if pointer.is_some_and(|p| r.expand(3.0).contains(p)) {
                hovered = Some(match t {
                    Some(t) => {
                        let text = crate::nets::describe(t, &circuit.nets, tech);
                        match state {
                            None => text,
                            Some(Switch::On) => format!("{text}\nIt is on now."),
                            Some(Switch::Off) => format!("{text}\nIt is off now."),
                            Some(Switch::Unknown) => {
                                format!("{text}\nIt could be on or off now.")
                            }
                        }
                    }
                    None => circuit.bad_gates[i - circuit.transistors.len()]
                        .explain()
                        .to_owned(),
                });
            }
            let size = r.width().max(r.height());
            let text = match t {
                None => "?".to_owned(),
                Some(t) => {
                    let name = tech.devices[t.device].name.to_uppercase();
                    let um = |v: f64| (v / f64::from(tech.dbu_per_micron) * 1e3).round() / 1e3;
                    match size {
                        s if s < 14.0 => continue,
                        s if state.is_some() => {
                            let state = match state {
                                Some(Switch::On) => "ON",
                                Some(Switch::Off) => "OFF",
                                _ => "?",
                            };
                            // The number that explanations use.
                            match s < 45.0 {
                                true => state.to_owned(),
                                false => format!("M{}\n{state}", t.number),
                            }
                        }
                        _ if marks.numbers => format!("M{}", t.number),
                        s if s < 45.0 => name.chars().take(1).collect(),
                        _ => format!("M{} {name}\n{} / {}", t.number, um(t.width), um(t.length)),
                    }
                }
            };
            let font = egui::FontId::proportional(11.0);
            let mut job = egui::text::LayoutJob::simple(text, font, Color32::BLACK, f32::INFINITY);
            job.halign = egui::Align::Center;
            let text = painter.layout_job(job);
            let back = Rect::from_center_size(r.center(), text.size() + Vec2::new(6.0, 2.0));
            painter.rect_filled(back, 3.0, Color32::from_white_alpha(235));
            painter.rect_stroke(back, 3.0, Stroke::new(1.0, color), StrokeKind::Outside);
            painter.galley(
                back.center_top() + Vec2::new(0.0, 1.0),
                text,
                Color32::BLACK,
            );
        }
        hovered
    }

    /// The way from one label to another, or a ring round a single place.
    /// Outlines a polygon or a wire. Returns false for anything else, which has
    /// a box round it instead.
    fn draw_edges(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        session: &EditSession,
        item: Item,
        offset: Point,
        line: Stroke,
    ) -> bool {
        let Item::Shape(id) = item else {
            return false;
        };
        let cell = session.library().cell(session.cell());
        let shape = match cell.and_then(|c| c.shape(id)) {
            None | Some((_, iclp_db::Shape::Rect(_))) => return false,
            Some((_, shape)) => shape,
        };
        let Some(region) = shape.to_region() else {
            return false;
        };
        let place = |p: Point| {
            let p = p + offset;
            self.to_screen(rect, [p.x as f64, p.y as f64])
        };
        for (a, b) in region.outline() {
            painter.line_segment([place(a), place(b)], line);
        }
        true
    }

    /// The line that the layout is cut along.
    fn draw_cut(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        cut: iclp_extract::Cut,
        at: Option<i64>,
    ) {
        let place = |along| {
            let p = cut.point(along);
            self.to_screen(rect, [p.x as f64, p.y as f64])
        };
        let (a, b) = (place(cut.from), place(cut.to));
        // Dark on white, to show up on anything.
        painter.line_segment([a, b], Stroke::new(4.0, Color32::WHITE));
        painter.extend(egui::Shape::dashed_line(
            &[a, b],
            Stroke::new(2.0, CUT),
            8.0,
            4.0,
        ));
        let tick = match cut.upright {
            true => Vec2::new(7.0, 0.0),
            false => Vec2::new(0.0, 7.0),
        };
        for end in [a, b] {
            painter.line_segment([end - tick, end + tick], Stroke::new(3.0, CUT));
        }
        if let Some(along) = at {
            painter.circle(place(along), 5.0, Color32::WHITE, Stroke::new(2.5, CUT));
        }
    }

    fn draw_route(&self, painter: &egui::Painter, rect: Rect, net: &Highlight) {
        let points: Vec<Pos2> = net
            .route
            .iter()
            .map(|p| self.to_screen(rect, [p.x as f64, p.y as f64]))
            .collect();
        if let [only] = points[..] {
            painter.circle_stroke(only, 22.0, Stroke::new(3.0, PROBLEM));
        } else {
            for (width, color) in [(7.0, Color32::WHITE), (3.0, PROBLEM)] {
                painter.add(egui::Shape::line(points.clone(), Stroke::new(width, color)));
            }
        }
    }

    /// Leaves out what is inside black boxes from what is lit up or simulated.
    fn look_outside(&mut self, session: &EditSession, marks: &Marks<'_>) {
        if self.boxes.is_empty() {
            (self.lit, self.levels) = (None, None);
            return;
        }
        let lib = session.library();
        let seen = |layer: &str, wire: &iclp_geom::Region| match lib.find_layer(layer) {
            Some(l) => boxes::outside(lib, session.cell(), marks.boxes, l, wire),
            None => iclp_geom::Region::new(),
        };
        let now = self.generation;
        let same =
            |lit: &(u64, Highlight, Highlight), net: &Highlight| lit.0 == now && lit.1 == *net;
        match marks.net {
            Some(net) if !self.lit.as_ref().is_some_and(|l| same(l, net)) => {
                let mut out = net.clone();
                for (layer, region) in &mut out.layers {
                    *region = seen(layer, region);
                }
                self.lit = Some((now, net.clone(), out));
            }
            Some(_) => {}
            None => self.lit = None,
        }
        self.levels = match (marks.probe, marks.circuit) {
            (Some(view), Some(circuit)) => {
                let key = (now, view.version());
                let old = self.levels.take().filter(|(k, _)| *k == key);
                old.or_else(|| {
                    let seen = |l, r: &_| seen(marks.tech.layer_name(l), r);
                    Some((key, probe::Shapes::only(circuit, &seen)))
                })
            }
            _ => None,
        };
    }

    /// The black boxes themselves, under everything.
    fn draw_boxes(&self, painter: &egui::Painter, rect: Rect) {
        let mut fill = egui::Mesh::default();
        for (area, _) in self.boxes.seen(self.viewport.visible()) {
            fill.add_colored_rect(self.screen_rect(rect, &area), BOX);
        }
        painter.add(fill);
    }

    /// How a pin of a black box is coloured, and its level while simulating.
    fn pin_style(
        &self,
        pin: &boxes::Seen<'_>,
        layer: &str,
        marks: &Marks<'_>,
        palette: &Palette,
    ) -> (Color32, Option<Level>) {
        let level = marks.probe.zip(marks.circuit).and_then(|(view, circuit)| {
            let net = circuit.nets.at_on(marks.tech.layer(layer)?, pin.at)?;
            Some(view.level(net))
        });
        let style = palette.style(layer).1;
        let color = level.map_or(swatches::color(&style, 1.0), probe::color);
        (color, level)
    }

    /// The supplies of the black boxes: pale strips under the wires.
    fn draw_rails(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        session: &EditSession,
        marks: &Marks<'_>,
        palette: &Palette,
        hidden: &BTreeSet<String>,
    ) {
        let mut fill = egui::Mesh::default();
        for p in self.boxes.pins(self.viewport.visible()) {
            let layer = session.library().layer_name(p.pin.layer).unwrap_or("");
            let Some(shape) = p.shape.filter(|_| p.rail && !hidden.contains(layer)) else {
                continue;
            };
            let r = self.screen_rect(rect, &shape);
            if r.width().max(r.height()) >= 4.0 {
                let strength = if is_lit(marks, layer, &p) { 0.5 } else { 0.18 };
                let color = self.pin_style(&p, layer, marks, palette).0;
                fill.add_colored_rect(r, color.gamma_multiply(strength));
            }
        }
        painter.add(fill);
    }

    /// The edges of the black boxes, their pins, and the names of both. Names
    /// that would cover others are left out until there is room for them.
    #[allow(clippy::too_many_arguments)]
    fn draw_pins(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        session: &EditSession,
        marks: &Marks<'_>,
        palette: &Palette,
        hidden: &BTreeSet<String>,
        pointer: Option<Pos2>,
    ) {
        let (seen, lib) = (self.viewport.visible(), session.library());
        let mut edges = Vec::new();
        for (area, name) in self.boxes.seen(seen) {
            let r = self.screen_rect(rect, &area);
            // Too small to make out.
            if r.width().max(r.height()) >= 4.0 {
                painter.rect_stroke(r, 0.0, Stroke::new(1.5, BOX_EDGE), StrokeKind::Inside);
                edges.push((r, name));
            }
        }
        // What is taken already: the pins, then the names that are written.
        let mut taken = Vec::new();
        let mut names = Vec::new();
        let mut pointed = None;
        for p in self.boxes.pins(seen) {
            let layer = lib.layer_name(p.pin.layer).unwrap_or("");
            let area = self.screen_rect(rect, &p.area);
            if area.width().min(area.height()) < 24.0 || hidden.contains(layer) {
                continue;
            }
            let at = self.to_screen(rect, [p.at.x as f64, p.at.y as f64]);
            let shape = match &p.shape {
                Some(s) => self.screen_rect(rect, s),
                None => Rect::from_center_size(at, Vec2::splat(4.0)),
            };
            if !shape.intersects(rect) {
                continue;
            }
            let (color, level) = self.pin_style(&p, layer, marks, palette);
            if !p.rail {
                let dim =
                    marks.net.is_some_and(|n| !n.layers.is_empty()) && !is_lit(marks, layer, &p);
                let strength = if dim { 0.3 } else { 1.0 };
                painter.rect_filled(shape, 0.0, BOX);
                painter.rect_filled(shape, 0.0, color.gamma_multiply(0.45 * strength));
                let line = Stroke::new(1.5, color.gamma_multiply(strength));
                painter.rect_stroke(shape, 0.0, line, StrokeKind::Inside);
            }
            taken.push(shape);
            if pointer.is_some_and(|at| shape.expand(3.0).contains(at)) && !self.primary_held {
                pointed = Some((p, layer, color, level));
                continue;
            }
            // Supplies are the same everywhere, so they can wait for more room.
            let need = if p.rail { 260.0 } else { 45.0 };
            if area.width().min(area.height()) >= need && names.len() < MOST_LABELS {
                names.push((area, shape, at, p.rail, level, &p.pin.name, color));
            }
        }
        for (r, name) in edges {
            let place = r.intersect(rect);
            if r.width() < 30.0 || r.height() < 14.0 || !place.is_positive() {
                continue;
            }
            let size = (r.height() / 6.0).clamp(11.0, 18.0);
            let font = egui::FontId::proportional(size);
            let text = painter.layout_no_wrap(name.to_owned(), font, BOX_EDGE);
            if text.size().x + 4.0 >= place.width() {
                continue;
            }
            // In the middle of what can be seen of it, or near there.
            let at = |part: f32| {
                let middle = Pos2::new(place.center().x, place.top() + part * place.height());
                Rect::from_center_size(middle, text.size())
            };
            let free = |b: &Rect| {
                place.contains_rect(*b) && !taken.iter().any(|t| t.intersects(b.expand(2.0)))
            };
            let parts = [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8].map(at);
            let back = parts.into_iter().find(free).unwrap_or(at(0.5));
            painter.rect_filled(back.expand(2.0), 2.0, BOX);
            painter.galley(back.min, text, BOX_EDGE);
            taken.push(back);
        }
        for (area, shape, at, rail, level, name, color) in names {
            let text = match level {
                Some(l) => format!("{name}={}", l.symbol()),
                None => name.clone(),
            };
            let color = if level.is_some() { color } else { BOX_EDGE };
            let text = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), color);
            // A rail's name goes on the rail itself.
            let free = |back: &Rect| {
                let blocked = |t: &Rect| t.intersects(back.expand(1.0)) && !(rail && *t == shape);
                (rail || area.contains_rect(*back)) && !taken.iter().any(blocked)
            };
            let on_it = [Rect::from_center_size(at, text.size())];
            let next_to = beside(area, shape, text.size());
            let mut places = if rail { on_it.iter() } else { next_to.iter() };
            let Some(back) = places.find(|b| free(b)).copied() else {
                continue;
            };
            painter.rect_filled(back.expand(1.0), 2.0, BOX.gamma_multiply(0.85));
            painter.galley(back.min, text, color);
            taken.push(back);
        }
        if let Some((p, layer, color, level)) = pointed {
            for r in p.metal() {
                let r = self.screen_rect(rect, &r).intersect(rect);
                if r.is_positive() {
                    painter.rect_filled(r, 0.0, color.gamma_multiply(0.45));
                }
            }
            let label = iclp_db::Label {
                layer: p.pin.layer,
                text: p.pin.name.clone(),
                at: p.at,
                pin: true,
            };
            let at = self.to_screen(rect, [p.at.x as f64, p.at.y as f64]);
            let at = rect.shrink(16.0).clamp(at);
            draw_label(painter, at, &label, &palette.style(layer).1, false, level);
        }
    }

    /// The edited cell's labels, always the same size on screen.
    fn draw_labels(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        session: &EditSession,
        palette: &Palette,
        hidden: &BTreeSet<String>,
        levels: Option<probe::View<'_>>,
    ) {
        let lib = session.library();
        let Some(cell) = lib.cell(session.cell()) else {
            return;
        };
        let seen = rect.expand(100.0);
        let mut left = MOST_LABELS;
        // Names that would hide each other wait until there is more room. The
        // first to go are names in several places, such as VDD, and then those of
        // whole numbers, such as A0 to A31.
        let mut times: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, l) in cell.labels() {
            *times.entry(&l.text).or_default() += 1;
        }
        let numbered = |l: &iclp_db::Label| l.text.ends_with(|c: char| c.is_ascii_digit());
        let mut labels: Vec<_> = cell.labels().collect();
        labels.sort_by_key(|(id, l)| {
            let selected = session.selection().contains(Item::Label(*id));
            (!selected, times[&*l.text] > 1, numbered(l))
        });
        let mut drawn: Vec<Rect> = Vec::new();
        let mut shown = Vec::new();
        for (id, label) in labels {
            let at = self.to_screen(rect, [label.at.x as f64, label.at.y as f64]);
            let layer = lib.layer_name(label.layer).unwrap_or("");
            if !seen.contains(at) || hidden.contains(layer) {
                continue;
            }
            if left == 0 {
                break;
            }
            let selected = session.selection().contains(Item::Label(id));
            let level = levels.and_then(|v| v.label(id));
            // About as big as it will be.
            let letters = label.text.len() + if level.is_some() { 2 } else { 0 };
            let size = Vec2::new(8.0 + 7.0 * letters as f32, 14.0);
            let area = Rect::from_center_size(at, size);
            let covers = |other: &Rect| {
                let both = area.intersect(*other);
                both.is_positive() && both.area() > 0.3 * area.area().min(other.area())
            };
            if drawn.iter().any(covers) {
                continue;
            }
            drawn.push(area);
            left -= 1;
            shown.push((at, label, layer, selected, level));
        }
        // The most important ones go on top.
        for (at, label, layer, selected, level) in shown.into_iter().rev() {
            draw_label(painter, at, label, &palette.style(layer).1, selected, level);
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
            if !matches!(item, Item::Label(_))
                && let Some(b) = session.item_bbox(item)
            {
                let line = Stroke::new(2.0, SELECTION);
                if self.draw_edges(painter, rect, session, item, Point::ORIGIN, line) {
                    continue;
                }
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
                    let line = Stroke::new(1.5, Color32::from_gray(40));
                    for item in items {
                        if self.draw_edges(painter, rect, session, item, offset, line) {
                            continue;
                        }
                        if let Some(b) = session.item_bbox(item) {
                            let moved = iclp_geom::Rect::new(
                                b.x0 + offset.x,
                                b.y0 + offset.y,
                                b.x1 + offset.x,
                                b.y1 + offset.y,
                            );
                            let mut r = self.screen_rect(rect, &moved);
                            if matches!(item, Item::Label(_)) {
                                r = r.expand(6.0);
                            }
                            painter.rect_stroke(r, 0.0, line, StrokeKind::Inside);
                        }
                    }
                }
                Overlay::Trace {
                    layer,
                    points,
                    shape,
                } => {
                    let name = session.library().layer_name(layer).unwrap_or("");
                    let style = palette.style(name).1;
                    let place = |p: Point| self.to_screen(rect, [p.x as f64, p.y as f64]);
                    let color = swatches::color(&style, 1.0);
                    if let Some(region) = shape.and_then(|s| s.to_region()) {
                        for r in region.rects() {
                            let r = self.screen_rect(rect, &r);
                            painter.rect_filled(r, 0.0, swatches::color(&style, 0.35));
                        }
                        for (a, b) in region.outline() {
                            painter.line_segment([place(a), place(b)], Stroke::new(1.5, color));
                        }
                    }
                    let line = Stroke::new(1.5, Color32::from_gray(40));
                    for w in points.windows(2) {
                        painter.line_segment([place(w[0]), place(w[1])], line);
                    }
                    for p in &points {
                        painter.circle(place(*p), 3.0, Color32::WHITE, line);
                    }
                }
                Overlay::Cut(a, b) => {
                    if let Some(cut) = iclp_extract::Cut::between(a, b) {
                        self.draw_cut(painter, rect, cut, None);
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

/// Says what the canvas is showing.
/// What is near a placed cell that is being edited, in pale colours.
fn surroundings(
    session: &EditSession,
    palette: &Palette,
    visible: &dyn Fn(iclp_db::LayerId) -> bool,
) -> Vec<(iclp_tech::LayerStyle, Vec<iclp_geom::Rect>)> {
    if session.open_cells().len() < 2 {
        return Vec::new();
    }
    // Enough to see the neighbours. In a large chip, everything would be a lot
    // to draw again after each change.
    let b = session.extent().unwrap_or(iclp_geom::Rect::new(0, 0, 0, 0));
    let room = (3 * b.width().max(b.height())).max(20_000);
    let Some(area) = b.expanded(room) else {
        return Vec::new();
    };
    let layers = session.library().layer_names().filter(|(l, _)| visible(*l));
    let mut found: Vec<_> = layers
        .map(|(layer, name)| {
            let (slot, mut style) = palette.style(name);
            let pale = |c: u8| c / 3 + 160;
            style.color.r = pale(style.color.r);
            style.color.g = pale(style.color.g);
            style.color.b = pale(style.color.b);
            style.alpha *= 0.5;
            let shapes = session.surroundings(layer, area);
            let rects = shapes.iter().flat_map(|s| match s.to_region() {
                Some(region) => region.rects().collect(),
                None => vec![s.bbox()],
            });
            (slot, style, rects.collect())
        })
        .collect();
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|(_, s, r)| (s, r)).collect()
}

fn draw_caption(painter: &egui::Painter, rect: Rect, text: String) {
    let font = egui::FontId::proportional(13.0);
    let text = painter.layout(text, font, Color32::WHITE, (rect.width() - 40.0).max(50.0));
    let at = rect.center_top() + Vec2::new(-text.size().x / 2.0, 12.0);
    let back = Rect::from_min_size(at, text.size()).expand2(Vec2::new(10.0, 5.0));
    painter.rect_filled(back, 6.0, Color32::from_black_alpha(210));
    painter.galley(at, text, Color32::WHITE);
}

/// One label: black on white with a border in the colour of its layer. Pins
/// have a thicker border and square corners.
fn draw_label(
    painter: &egui::Painter,
    at: Pos2,
    label: &iclp_db::Label,
    style: &iclp_tech::LayerStyle,
    selected: bool,
    level: Option<Level>,
) {
    let font = egui::FontId::proportional(12.0);
    let text = match level {
        Some(l) => format!("{}={}", label.text, l.symbol()),
        None => label.text.clone(),
    };
    let text = painter.layout_no_wrap(text, font, Color32::BLACK);
    let back = Rect::from_center_size(at, text.size() + Vec2::new(8.0, 2.0));
    let (width, corner) = if label.pin { (2.0, 0.0) } else { (1.0, 6.0) };
    let border = if selected {
        Stroke::new(3.0, SELECTION)
    } else {
        let color = level.map_or(swatches::color(style, 1.0), probe::color);
        Stroke::new(width, color)
    };
    painter.rect_filled(back, corner, Color32::from_white_alpha(225));
    painter.rect_stroke(back, corner, border, StrokeKind::Outside);
    painter.galley(back.min + Vec2::new(4.0, 1.0), text, Color32::BLACK);
}

/// Whether a pin of a black box is on the net that is lit up.
fn is_lit(marks: &Marks<'_>, layer: &str, pin: &boxes::Seen<'_>) -> bool {
    let mut layers = marks.net.iter().flat_map(|n| &n.layers);
    layers.any(|(l, region)| l == layer && region.contains(pin.at))
}

/// Room for a pin's name next to the pin. The best place is the one away from
/// the nearest edge of its box.
fn beside(area: Rect, pin: Rect, size: Vec2) -> [Rect; 4] {
    const GAP: f32 = 3.0;
    let c = pin.center();
    let away = (pin.size() + size) / 2.0 + Vec2::splat(GAP);
    let mut places = [
        (area.bottom() - c.y, Vec2::new(0.0, -away.y)),
        (c.y - area.top(), Vec2::new(0.0, away.y)),
        (c.x - area.left(), Vec2::new(away.x, 0.0)),
        (area.right() - c.x, Vec2::new(-away.x, 0.0)),
    ];
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    let inner = area.shrink(3.0);
    places.map(|(_, way)| {
        let back = Rect::from_center_size(c + way, size);
        if way.x != 0.0 {
            return back;
        }
        // The name of a pin in a corner would stick out.
        let left = (inner.left() - back.left()).max(0.0);
        let right = (back.right() - inner.right()).max(0.0);
        back.translate(Vec2::new(left - right, 0.0))
    })
}

/// Diagonal lines across `r`, a few pixels apart. They line up between
/// neighbouring rectangles.
fn stripes(r: Rect, mut draw: impl FnMut(Pos2, Pos2)) {
    const APART: f32 = 7.0;
    // Each line is where x + y has the same value.
    let mut sum = ((r.min.x + r.min.y) / APART).ceil() * APART;
    while sum < r.max.x + r.max.y {
        let x0 = r.min.x.max(sum - r.max.y);
        let x1 = r.max.x.min(sum - r.min.y);
        draw(Pos2::new(x0, sum - x0), Pos2::new(x1, sum - x1));
        sum += APART;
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
        tech: Technology,
        violations: Vec<Violation>,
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
                tech,
                violations: Vec::new(),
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
                let marks = Marks {
                    debugging: false,
                    violations: &self.violations,
                    selected: None,
                    outdated: false,
                    tech: &self.tech,
                    ghost: &[],
                    derived: &BTreeSet::new(),
                    net: None,
                    circuit: None,
                    numbers: false,
                    picked: None,
                    shown: &[],
                    cut: None,
                    probe: None,
                    boxes: &boxes::Choice::default(),
                };
                self.canvas
                    .show(ui, &mut self.session, &self.palette, &self.hidden, &marks);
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

    #[test]
    fn revealing_a_problem_pans_or_zooms_only_when_needed() {
        let mut h = Harness::new();
        // Already visible and readable: nothing moves.
        h.canvas.reveal(iclp_geom::Rect::new(0, 0, 200, 1000), 100);
        assert_eq!(h.canvas.viewport.center(), [0.0, 0.0]);
        assert_eq!(h.canvas.viewport.pixels_per_dbu(), 0.05);
        // Off screen: pan, same zoom.
        let far = iclp_geom::Rect::new(50_000, 0, 50_200, 0);
        h.canvas.reveal(far, 100);
        assert_eq!(h.canvas.viewport.center(), [50_100.0, 0.0]);
        assert_eq!(h.canvas.viewport.pixels_per_dbu(), 0.05);
        // Too small to see: zoom in.
        h.canvas.viewport.set_pixels_per_dbu(0.001);
        h.canvas.reveal(far, 100);
        assert!(h.canvas.viewport.pixels_per_dbu() > 0.05);
        assert!(h.canvas.viewport.visible().contains_rect(&far));
    }

    #[test]
    fn pointing_at_a_mark_finds_its_problem() {
        let mut h = Harness::new();
        h.violations.push(Violation {
            rule: 0,
            markers: vec![iclp_geom::Rect::new(1000, 0, 1000, 1000)],
            measured: None,
            between: None,
        });
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0));
        let marks = Marks {
            debugging: false,
            violations: &h.violations,
            selected: Some(0),
            outdated: false,
            tech: &h.tech,
            boxes: &boxes::Choice::default(),
            ghost: &[],
            derived: &BTreeSet::new(),
            net: None,
            circuit: None,
            numbers: false,
            picked: None,
            shown: &[],
            cut: None,
            probe: None,
        };
        let painter = h.ctx.layer_painter(egui::LayerId::background());
        let at = |x, y| {
            h.canvas
                .draw_marks(&painter, rect, &marks, Some(Pos2::new(x, y)))
        };
        // x = 1 µm is 50 px right of the middle.
        assert_eq!(at(251.0, 180.0), Some(&h.violations[0]));
        assert_eq!(at(280.0, 180.0), None);
    }
}
