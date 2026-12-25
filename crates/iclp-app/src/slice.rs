// SPDX-License-Identifier: GPL-2.0-or-later
//! The chip from the side, cut along a line across the layout.

use crate::checker::Key;
use crate::nets::Highlight;
use crate::palette as swatches;
use crate::probe;
use crate::sims::{GLASS, WAFER};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use iclp_db::Library;
use iclp_extract::{Block, Circuit, Cut, Material, Section, Transistor};
use iclp_geom::{Coord, Point, Region};
use iclp_sim::{Level, Switch};
use iclp_tech::Technology;
use std::collections::BTreeSet;

const INK: Color32 = Color32::from_rgb(45, 45, 45);

/// The cut and what is seen in it.
pub struct Slice {
    cut: Option<Cut>,
    /// The picture, and the state of the design it belongs to.
    section: Option<(Key, Cut, Section)>,
    /// Something picked that isn't a wire, such as a well.
    light: Option<Highlight>,
    /// Where the pointer is over the layout, along the cut.
    pub pointer: Option<Point>,
    /// Where the pointer is in the picture, along the cut.
    hovered: Option<Coord>,
    /// Where the picture was drawn.
    area: Rect,
}

/// What the picture is drawn with.
pub struct Look<'a> {
    pub tech: &'a Technology,
    pub lib: &'a Library,
    pub circuit: Option<&'a Circuit>,
    /// What is lit up on the layout, and so here.
    pub light: Option<&'a Highlight>,
    pub probe: Option<probe::View<'a>>,
    pub hidden: &'a BTreeSet<String>,
}

impl Default for Slice {
    fn default() -> Self {
        Slice {
            cut: None,
            section: None,
            light: None,
            pointer: None,
            hovered: None,
            area: Rect::NOTHING,
        }
    }
}

impl Slice {
    pub fn is_on(&self) -> bool {
        self.cut.is_some()
    }

    pub fn close(&mut self) {
        *self = Slice::default();
    }

    /// The cut, and the place along it that the picture is being pointed at.
    pub fn mark(&self) -> Option<(Cut, Option<Coord>)> {
        Some((self.cut?, self.hovered))
    }

    /// Cuts from `a` to `b`. A click, where both are the same, cuts right
    /// across `extent`: from side to side, or from top to bottom if `upright`.
    pub fn set(&mut self, (a, b): (Point, Point), upright: bool, extent: iclp_geom::Rect) {
        let across = || {
            let (a, b) = match upright {
                true => (Point::new(a.x, extent.y0), Point::new(a.x, extent.y1)),
                false => (Point::new(extent.x0, a.y), Point::new(extent.x1, a.y)),
            };
            Cut::between(a, b)
        };
        self.cut = if a == b { across() } else { Cut::between(a, b) };
        self.light = None;
    }

    pub fn highlight(&self) -> Option<&Highlight> {
        self.light.as_ref()
    }

    pub fn unpick(&mut self) {
        self.light = None;
    }

    /// The names of the layers that the cut goes through.
    pub fn layers(&self, tech: &Technology) -> Vec<String> {
        let section = self.section.as_ref();
        section.map_or(Vec::new(), |s| iclp_academy::cut_layers(&s.2, tech))
    }

    /// Cuts again if the design has changed.
    pub fn refresh(&mut self, now: Key, lib: &Library, tech: &Technology) {
        let Some(cut) = self.cut else {
            return;
        };
        let old = self.section.as_ref().map(|s| (s.0, s.1));
        if old == Some((now, cut)) {
            return;
        }
        if old.is_some_and(|(k, _)| (k.design, k.cell) != (now.design, now.cell)) {
            self.close();
            return;
        }
        self.light = None;
        self.section = Some((now, cut, iclp_extract::section(lib, now.cell, tech, cut)));
    }

    /// Shows the picture. Returns a wire that was clicked, for the net view to
    /// light up.
    pub fn panel(&mut self, ui: &mut egui::Ui, look: &Look<'_>) -> Clicked {
        let mut clicked = Clicked::Nothing;
        ui.horizontal(|ui| {
            ui.strong("From the side");
            let hint = "Click something to find it in the layout";
            ui.label(RichText::new(hint).small().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    clicked = Clicked::Close;
                }
            });
        });
        let Some((key, cut, section)) = &self.section else {
            return clicked;
        };
        if look.tech.layers.iter().all(|l| l.stack.is_none()) {
            ui.label("This technology doesn't say how high its layers are.");
            return clicked;
        }
        if !section.unchecked.is_empty() {
            let names = section.unchecked.iter().map(|l| look.tech.layer_name(*l));
            let names: Vec<&str> = names.collect();
            let note = format!(
                "Shapes with slanted edges aren't shown: {}",
                names.join(", ")
            );
            ui.label(note);
        }
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        if area.width() < 40.0 || area.height() < 40.0 {
            return clicked;
        }
        self.area = area;
        let view = View::new(area, *cut, section, look.tech);
        view.draw(ui, section, look);

        let over = response.hover_pos();
        self.hovered = over
            .map(|p| view.along(p.x))
            .filter(|x| (cut.from..=cut.to).contains(x));
        let below = self.pointer.map(|p| cut.along(p));
        let at = below.or(self.hovered);
        if let Some(x) = at.filter(|x| (cut.from..=cut.to).contains(x)) {
            let x = view.x(x);
            let ends = [Pos2::new(x, area.top()), Pos2::new(x, area.bottom())];
            let stroke = Stroke::new(1.0, INK.gamma_multiply(0.7));
            ui.painter_at(area)
                .extend(egui::Shape::dashed_line(&ends, stroke, 3.0, 3.0));
        }
        let Some(p) = over else {
            return clicked;
        };
        let hit = view.hit(p, section, look);
        let place = cut.point(hit.map_or(cut.from, |b| b.middle()));
        let text = describe(hit, view.height(p.y), place, look);
        if response.clicked() {
            (clicked, self.light) = look_up(hit, place, look, key.cell);
        }
        response.on_hover_text_at_pointer(text);
        clicked
    }
}

/// What a click in the picture asks for.
pub enum Clicked {
    Nothing,
    /// Something that isn't a wire, or nothing at all: turn the light on the
    /// wires off.
    Dark,
    Wire(iclp_tech::LayerIndex, Point),
    Close,
}

/// Finds what was clicked: a wire, or something else to light up.
fn look_up(
    hit: Option<&Block>,
    place: Point,
    look: &Look<'_>,
    cell: iclp_db::CellId,
) -> (Clicked, Option<Highlight>) {
    let light = match hit.map(|b| b.material) {
        Some(Material::Layer(l)) => {
            if look
                .circuit
                .is_some_and(|c| c.nets.at_on(l, place).is_some())
            {
                return (Clicked::Wire(l, place), None);
            }
            let name = look.tech.layer_name(l);
            let drawn = look.lib.find_layer(name);
            let drawn = drawn.and_then(|id| look.lib.region(cell, id).ok());
            drawn.and_then(|r| lit(name, name.to_owned(), &r, place))
        }
        Some(Material::Channel(l)) => {
            let found = look.circuit.and_then(|c| transistor(place, c));
            found.and_then(|(_, t)| {
                let title = format!("The channel of M{}", t.number);
                lit(look.tech.layer_name(l), title, &t.channel, place)
            })
        }
        Some(Material::GateOxide | Material::Trench) | None => None,
    };
    (Clicked::Dark, light)
}

/// Lights up the piece of `region` that `place` is on.
fn lit(layer: &str, title: String, region: &Region, place: Point) -> Option<Highlight> {
    let all = region.components();
    let piece = all.into_iter().find(|r| r.contains(place))?;
    Some(Highlight {
        title,
        layers: vec![(layer.to_owned(), piece)],
        route: Vec::new(),
    })
}

/// Where things go in the picture.
struct View {
    area: Rect,
    cut: Cut,
    left: f32,
    across: f32,
    surface: f32,
    up: f32,
}

impl View {
    fn new(area: Rect, cut: Cut, section: &Section, tech: &Technology) -> View {
        // Some room for the wafer below and the glass on top.
        let room = Coord::from(tech.dbu_per_micron) / 5;
        let (low, high) = section.heights;
        let (low, high) = (low.min(-tech.trench) - room, high.max(room) + room);
        let up = area.height() / (high - low) as f32;
        let length = (cut.to - cut.from).max(1) as f32;
        // A short cut isn't stretched far more than the heights are.
        let across = (area.width() / length).min(up * 2.0);
        View {
            area,
            cut,
            left: area.center().x - across * length / 2.0,
            across,
            surface: area.top() + high as f32 * up,
            up,
        }
    }

    fn x(&self, along: Coord) -> f32 {
        self.left + (along - self.cut.from) as f32 * self.across
    }

    fn along(&self, x: f32) -> Coord {
        self.cut.from + ((x - self.left) / self.across).floor() as Coord
    }

    fn y(&self, height: Coord) -> f32 {
        self.surface - height as f32 * self.up
    }

    fn height(&self, y: f32) -> f32 {
        (self.surface - y) / self.up
    }

    fn rect(&self, b: &Block) -> Rect {
        let mut r = Rect::from_min_max(
            Pos2::new(self.x(b.from), self.y(b.top)),
            Pos2::new(self.x(b.to), self.y(b.bottom)),
        );
        if b.material == Material::GateOxide {
            // Far too thin to see at its real height.
            r.min.y = r.min.y.min(r.max.y - 3.0);
        }
        r
    }

    /// The block at a place in the picture. Those drawn last are on top.
    fn hit<'a>(&self, p: Pos2, section: &'a Section, look: &Look<'_>) -> Option<&'a Block> {
        let oxide = |b: &&Block| b.material == Material::GateOxide;
        let all = || section.blocks.iter().rev().filter(|b| shows(b, look));
        let mut here = all().filter(oxide).chain(all().filter(|b| !oxide(b)));
        here.find(|b| self.rect(b).contains(p))
    }

    fn draw(&self, ui: &egui::Ui, section: &Section, look: &Look<'_>) {
        let painter = ui.painter_at(self.area);
        let ends = self.x(self.cut.from)..=self.x(self.cut.to);
        let faded = look.light.is_some();
        let fade = |c: Color32, lit: bool| match faded && !lit {
            true => c.lerp_to_gamma(Color32::WHITE, 0.75),
            false => c,
        };
        let glass = Rect::from_x_y_ranges(ends.clone(), self.area.top()..=self.surface);
        let wafer = Rect::from_x_y_ranges(ends, self.surface..=self.area.bottom());
        painter.rect_filled(glass, 0.0, fade(GLASS, false));
        painter.rect_filled(wafer, 0.0, fade(WAFER, false));
        let write = |at: Rect, text: String, ink: Color32| {
            let text = painter.layout_no_wrap(text, FontId::proportional(11.0), ink);
            let room = at.intersect(self.area).shrink(1.0);
            if text.size().x < room.width() && text.size().y < room.height() {
                painter.galley(room.center() - text.size() / 2.0, text, ink);
            }
        };
        let shown = || section.blocks.iter().filter(|b| shows(b, look));
        // The gate oxide goes last, or the gate would hide it.
        let oxide = |b: &&Block| b.material == Material::GateOxide;
        for b in shown().filter(|b| !oxide(b)).chain(shown().filter(oxide)) {
            let r = self.rect(b);
            if !r.intersects(self.area) {
                continue;
            }
            let place = self.cut.point(b.middle());
            let lit = is_lit(b, place, look);
            let edge = fade(INK, lit);
            let color = fill(b, place, look);
            if let Some(fill) = color {
                let width = match b.material {
                    Material::Trench | Material::GateOxide => 0.5,
                    _ if faded && lit => 2.5,
                    _ => 1.0,
                };
                let line = Stroke::new(width, edge);
                painter.rect(r, 0.0, fade(fill, lit), line, StrokeKind::Middle);
            } else if faded && lit {
                let line = Stroke::new(2.5, edge);
                painter.rect_stroke(r, 0.0, line, StrokeKind::Middle);
            }
            // The bottom of a well is where there is room for its name.
            let mut space = r;
            if matches!(b.material, Material::Layer(l) if !look.tech.layers[l.0].wire)
                && b.bottom < -look.tech.trench
            {
                space.min.y = self.y(-look.tech.trench);
            }
            let dark = color.is_some_and(|c| c.intensity() < 0.5);
            let ink = if dark && (lit || !faded) {
                Color32::WHITE
            } else {
                edge
            };
            write(space, name(b, place, look), ink);
        }
        let (low, _) = section.heights;
        let mut below = wafer;
        below.min.y = self.y(low.min(-look.tech.trench));
        write(below, "wafer (p-type silicon)".into(), fade(INK, false));
    }
}

/// Hidden layers are hidden here as well.
fn shows(b: &Block, look: &Look<'_>) -> bool {
    match b.material {
        Material::Layer(l) => !look.hidden.contains(look.tech.layer_name(l)),
        _ => true,
    }
}

/// The level of the wire that a block is part of, while simulating.
fn level(b: &Block, place: Point, look: &Look<'_>) -> Option<Level> {
    let (view, circuit) = (look.probe?, look.circuit?);
    match b.material {
        Material::Layer(l) => Some(view.level(circuit.nets.at_on(l, place)?)),
        // It passes on the level of its source once it's on.
        Material::Channel(_) => {
            let (i, t) = transistor(place, circuit)?;
            (view.switch(i) == Switch::On).then(|| view.level(t.source))
        }
        Material::GateOxide | Material::Trench => None,
    }
}

fn transistor(place: Point, circuit: &Circuit) -> Option<(usize, &Transistor)> {
    let mut all = circuit.transistors.iter().enumerate();
    all.find(|(_, t)| t.channel.contains(place))
}

/// The colour of a block. A channel that is off looks like the silicon around
/// it.
fn fill(b: &Block, place: Point, look: &Look<'_>) -> Option<Color32> {
    let level = level(b, place, look);
    let paler = |c: Color32| c.lerp_to_gamma(Color32::WHITE, 0.4);
    if let Some(level) = level {
        return Some(paler(probe::color(level)));
    }
    match b.material {
        Material::Trench => Some(GLASS),
        Material::GateOxide => Some(Color32::from_rgb(150, 200, 235)),
        Material::Channel(_) => None,
        Material::Layer(l) => Some(paler(swatches::color(look.tech.layer_style(l), 1.0))),
    }
}

/// What is written on a block, if it fits.
fn name(b: &Block, place: Point, look: &Look<'_>) -> String {
    let name = match b.material {
        Material::Layer(l) => look.tech.layer_name(l),
        Material::Channel(_) => "channel",
        Material::GateOxide | Material::Trench => return String::new(),
    };
    match level(b, place, look) {
        Some(level) => format!("{name} {}", level.symbol()),
        None => name.to_owned(),
    }
}

fn is_lit(b: &Block, place: Point, look: &Look<'_>) -> bool {
    let (Material::Layer(l) | Material::Channel(l)) = b.material else {
        return false;
    };
    let layers = look.light.iter().flat_map(|h| &h.layers);
    let mut same = layers.filter(|(n, _)| n == look.tech.layer_name(l));
    same.any(|(_, region)| region.contains(place))
}

/// What the pointer is on, in words.
fn describe(hit: Option<&Block>, height: f32, place: Point, look: &Look<'_>) -> String {
    let Some(b) = hit else {
        return match height < 0.0 {
            true => "The wafer: p-type silicon that everything is built in",
            false => "Glass (silicon dioxide), which keeps the wires apart",
        }
        .into();
    };
    match b.material {
        Material::Trench => {
            "A trench filled with glass, which keeps neighbouring transistors apart".into()
        }
        Material::GateOxide => "The gate oxide: glass so thin that the gate can pull charge \
             to the silicon under it. In a real chip it is only a few atoms to a few dozen \
             atoms thick, so it's drawn thicker here"
            .into(),
        Material::Channel(_) => {
            let found = look.circuit.and_then(|c| transistor(place, c));
            let on = look.probe.zip(found).map(|(v, (i, _))| v.switch(i));
            let state = match on {
                Some(Switch::On) => "It's on, so current can flow from one side to the other.",
                Some(Switch::Off) => "It's off, so no current flows.",
                Some(Switch::Unknown) => "There's no telling whether it's on.",
                None => "Current flows here when the gate turns the transistor on.",
            };
            let which = found.map_or(String::new(), |(_, t)| format!(" of M{}", t.number));
            format!("The channel{which}, under the gate. {state}")
        }
        Material::Layer(l) => {
            let layer = &look.tech.layers[l.0];
            let mut text = format!("{}: {}", layer.name, layer.description.trim());
            if let Some(c) = look.circuit
                && let Some(net) = c.nets.at_on(l, place)
            {
                let level = look.probe.map(|v| v.level(net));
                let level = level.map_or(String::new(), |l| format!(", at {}", l.symbol()));
                text += &format!("\n\nPart of {}{level}", c.nets.name(net));
            }
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iclp_edit::EditSession;
    use iclp_geom::Rect as Area;

    /// Shows the panel for a transistor and clicks in it, at a place along the
    /// cut and a height, both in database units.
    fn click(slice: &mut Slice, along: Coord, height: Coord) -> (Clicked, Rect) {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let mut session = EditSession::open(Library::new("t", 1000), "poly");
        let shapes = [
            ("ndiff", Area::new(0, 0, 1200, 800)),
            ("poly", Area::new(500, -200, 700, 1000)),
            ("nwell", Area::new(2000, 0, 3500, 2000)),
        ];
        let shapes = shapes.map(|(l, r)| (l.to_owned(), r));
        session.replace_all("Draw", &shapes);
        let lib = session.library();
        let now = Key {
            design: 0,
            revision: 0,
            cell: session.cell(),
        };
        slice.refresh(now, lib, &tech);
        let circuit = iclp_extract::circuit(lib, now.cell, &tech);
        let hidden = BTreeSet::new();
        let look = Look {
            tech: &tech,
            lib,
            circuit: Some(&circuit),
            light: None,
            probe: None,
            hidden: &hidden,
        };
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 300.0));
        let mut out = Clicked::Nothing;
        let mut area = Rect::NOTHING;
        let mut at = Pos2::ZERO;
        for step in 0..4 {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let events = match step {
                0 => vec![],
                1 => vec![egui::Event::PointerMoved(at)],
                2 => vec![button(true)],
                _ => vec![button(false)],
            };
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let result = slice.panel(ui, &look);
                if !matches!(result, Clicked::Nothing) {
                    out = result;
                }
                area = slice.area;
            });
            output.textures_delta.clear();
            let (_, cut, section) = slice.section.as_ref().unwrap();
            let view = View::new(area, *cut, section, &tech);
            at = Pos2::new(view.x(along), view.y(height));
        }
        (out, area)
    }

    fn slice() -> Slice {
        let mut s = Slice::default();
        let p = Point::new(600, 400);
        s.set((p, p), false, Area::new(-500, -200, 4000, 2000));
        let cut = s.cut.unwrap();
        assert_eq!(
            (cut.from, cut.to, cut.at),
            (-500, 4000, 400),
            "right across"
        );
        s
    }

    #[test]
    fn clicking_the_picture_finds_what_is_there() {
        let poly = iclp_tech::bundled("iclp-edu").unwrap().layer("poly");
        let mut s = slice();
        let (hit, _) = click(&mut s, 600, 120);
        assert!(
            matches!(hit, Clicked::Wire(l, p) if Some(l) == poly && p == Point::new(600, 400)),
            "a wire is left to the net view"
        );
        assert!(s.light.is_none());

        let (hit, _) = click(&mut s, 2700, -500);
        assert!(matches!(hit, Clicked::Dark));
        let light = s.light.as_ref().unwrap();
        assert_eq!(light.title, "nwell");
        assert_eq!(
            light.layers[0].1.bbox(),
            Some(Area::new(2000, 0, 3500, 2000))
        );

        click(&mut s, 600, -80);
        let light = s.light.as_ref().unwrap();
        assert_eq!(light.title, "The channel of M1");
        assert_eq!(light.layers[0].1.bbox(), Some(Area::new(500, 0, 700, 800)));

        click(&mut s, 3800, 300);
        assert!(s.light.is_none(), "glass turns the light off");
    }

    #[test]
    fn the_picture_fits_its_panel() {
        let mut s = slice();
        let (_, area) = click(&mut s, 0, 0);
        let (_, cut, section) = s.section.as_ref().unwrap();
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let view = View::new(area, *cut, section, &tech);
        for b in &section.blocks {
            assert!(area.expand(1.0).contains_rect(view.rect(b)), "{b:?}");
        }
        for along in [cut.from, 0, 777, cut.to] {
            assert!((view.along(view.x(along) + 0.01) - along).abs() <= 1);
        }
    }
}
