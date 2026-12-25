// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Level, Pins, Simulator, Switch, explain, routes};
use iclp_extract::Circuit;
use iclp_geom::{Point, Rect};
use iclp_tech::{LayerIndex, Technology};
use std::fmt::Write as _;

/// The width of a diagram.
const WIDTH: f64 = 960.0;
/// The tallest that the layout in it can be.
const TALLEST: f64 = 700.0;
const MARGIN: f64 = 40.0;
const LINE_HEIGHT: f64 = 24.0;

fn color(level: Level) -> &'static str {
    match level {
        Level::One => "#eb7800",
        Level::Zero => "#195fd7",
        Level::Fight | Level::Unknown => "#c8003c",
        Level::Floating => "#6e6e6e",
    }
}

/// A state-flow diagram, as SVG: the layout with every wire in the colour of
/// its level, every transistor marked ON or OFF, the way that current takes to
/// the wire at `to`, and the explanation in numbered sentences.
pub fn diagram(
    title: &str,
    sim: &Simulator,
    circuit: &Circuit,
    tech: &Technology,
    to: (LayerIndex, Point),
) -> String {
    let nets = &circuit.nets;
    let bounds = nets
        .pieces()
        .map(|p| p.1)
        .reduce(|a, b| a.union_bbox(&b))
        .unwrap_or(Rect::new(0, 0, 1, 1));
    let (w, h) = (bounds.width() as f64, bounds.height() as f64);
    let scale = ((WIDTH - 2.0 * MARGIN) / w).min(TALLEST / h);
    let top = 70.0;
    let left = (WIDTH - w * scale) / 2.0;
    let at = |p: Point| {
        (
            left + (p.x - bounds.x0) as f64 * scale,
            top + (bounds.y1 - p.y) as f64 * scale,
        )
    };
    let area = |r: &Rect| {
        let (x, y) = at(Point::new(r.x0, r.y1));
        let (w, h) = (r.width() as f64 * scale, r.height() as f64 * scale);
        format!("x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\"")
    };

    let mut lines = Vec::new();
    if let Some(net) = nets.at_on(to.0, to.1) {
        for (i, s) in explain(sim, net, circuit, tech).iter().enumerate() {
            // About 7.5 units a letter.
            for (j, part) in wrap(s, ((WIDTH - 2.0 * MARGIN - 40.0) / 7.5) as usize)
                .into_iter()
                .enumerate()
            {
                lines.push(((j == 0).then_some(i + 1), part));
            }
        }
    }
    let below = top + h * scale + 40.0;
    let words = below + LINE_HEIGHT;
    let height = words + 40.0 + LINE_HEIGHT * lines.len() as f64;

    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {WIDTH} {height:.0}\" \
         width=\"{WIDTH}\" height=\"{height:.0}\" font-family=\"sans-serif\">\n\
         <title>{0}</title>\n\
         <defs><pattern id=\"x\" width=\"7\" height=\"7\" patternUnits=\"userSpaceOnUse\" \
         patternTransform=\"rotate(45)\"><path d=\"M0 0V7\" stroke=\"{1}\" \
         stroke-width=\"3\"/></pattern></defs>\n\
         <rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n\
         <text x=\"{2}\" y=\"38\" font-size=\"22\" font-weight=\"bold\" \
         text-anchor=\"middle\">{0}</text>\n",
        escape(title),
        color(Level::Unknown),
        WIDTH / 2.0,
    );
    for (_, r, net) in nets.pieces() {
        let level = sim.level(net);
        let fill = match level {
            Level::One | Level::Zero => format!("{}\" fill-opacity=\"0.4", color(level)),
            Level::Fight | Level::Unknown => "url(#x)\" fill-opacity=\"0.6".into(),
            Level::Floating => continue,
        };
        let _ = writeln!(out, "<rect {} fill=\"{fill}\"/>", area(&r));
    }
    for net in 0..nets.len() {
        let mut path = String::new();
        for region in nets.regions(net).values() {
            for contour in region.contours() {
                for (i, p) in contour.iter().enumerate() {
                    let (x, y) = at(*p);
                    let _ = write!(path, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
                }
                path.push('Z');
            }
        }
        let stroke = color(sim.level(net));
        let _ = writeln!(
            out,
            "<path d=\"{path}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"1.5\"/>"
        );
    }

    let routes = routes(sim, circuit, tech, to);
    for route in &routes {
        let level = if route.level { Level::One } else { Level::Zero };
        let stroke = color(level);
        for (width, color) in [(8, "#fff"), (4, stroke)] {
            for p in &route.parts {
                let ((x1, y1), (x2, y2)) = (at(p.from), at(p.to));
                let dash = if p.over && width == 4 {
                    " stroke-dasharray=\"6 5\""
                } else {
                    " stroke-linecap=\"square\""
                };
                let _ = writeln!(
                    out,
                    "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" \
                     stroke=\"{color}\" stroke-width=\"{width}\"{dash}/>"
                );
            }
        }
        for p in route.parts.iter().filter(|p| !p.over) {
            let ((x1, y1), (x2, y2)) = (at(p.from), at(p.to));
            let long = (x2 - x1).hypot(y2 - y1);
            if long < 26.0 {
                continue;
            }
            let (x, y) = (x1 + (x2 - x1) * 0.6, y1 + (y2 - y1) * 0.6);
            let turn = (y2 - y1).atan2(x2 - x1).to_degrees();
            let _ = writeln!(
                out,
                "<path d=\"M9 0L-7 -9V9Z\" transform=\"translate({x:.1} {y:.1}) \
                 rotate({turn:.0})\" fill=\"{stroke}\" stroke=\"#fff\"/>"
            );
        }
    }

    for (i, t) in circuit.transistors.iter().enumerate() {
        let Some(b) = t.channel.bbox() else { continue };
        let (text, color) = match sim.switch(i) {
            Switch::On => ("ON", "#00783c"),
            Switch::Off => ("OFF", "#5a5a5a"),
            Switch::Unknown => ("?", "#c8003c"),
        };
        let _ = writeln!(
            out,
            "<rect {} fill=\"#fff\" fill-opacity=\"0.4\" stroke=\"{color}\" stroke-width=\"3\"/>",
            area(&b)
        );
        let (x, y) = at(Point::new((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2));
        tag(
            &mut out,
            x,
            y,
            &[&format!("M{}", circuit.transistors[i].number), text],
            color,
        );
    }
    for net in 0..nets.len() {
        let level = sim.level(net);
        let labels = nets.net(net).map_or(&[][..], |n| &n.labels);
        if labels.is_empty() {
            let room = |r: &Rect| r.width().min(r.height());
            let mine = nets.pieces().filter(|p| p.2 == net).map(|p| p.1);
            if let Some(r) = mine.max_by_key(room) {
                let (x, y) = at(Point::new((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2));
                tag(&mut out, x, y, &[level.symbol()], color(level));
            }
        }
        for l in labels.iter().filter_map(|l| nets.label(*l)) {
            let (x, y) = at(l.at);
            let text = format!("{} = {}", l.text, level.symbol());
            tag(&mut out, x, y, &[&text], color(level));
        }
    }
    // A cross on every transistor that keeps the other level away.
    if let Some(net) = nets.at_on(to.0, to.1)
        && let Some(level) = sim.level(net).bit()
    {
        for t in sim.blockers(net, !level) {
            let Some(b) = circuit.transistors[t].channel.bbox() else {
                continue;
            };
            let (x, y) = at(Point::new((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2));
            let y = y + 32.0;
            for (width, color) in [(8, "#fff"), (4, "#c8003c")] {
                let _ = writeln!(
                    out,
                    "<path d=\"M{:.1} {:.1}l16 16m0 -16l-16 16\" stroke=\"{color}\" \
                     stroke-width=\"{width}\"/>",
                    x - 8.0,
                    y - 8.0
                );
            }
        }
    }
    // Beside the places they are about, not on top of them.
    for (n, p) in routes.iter().flat_map(|r| &r.marks) {
        let (x, y) = at(*p);
        number(&mut out, x + 26.0, y - 24.0, *n);
    }

    let mut x = MARGIN;
    for (level, text) in [
        (Level::One, "1"),
        (Level::Zero, "0"),
        (Level::Fight, "X: fought over or unknown"),
        (Level::Floating, "Z: floating"),
    ] {
        let fill = match level {
            Level::Floating => "none".to_owned(),
            Level::Fight => "url(#x)".to_owned(),
            _ => format!("{}\" fill-opacity=\"0.4", color(level)),
        };
        let _ = writeln!(
            out,
            "<rect x=\"{x}\" y=\"{:.1}\" width=\"18\" height=\"14\" fill=\"{fill}\" \
             stroke=\"{}\"/><text x=\"{}\" y=\"{:.1}\" font-size=\"14\">{text}</text>",
            below - 12.0,
            color(level),
            x + 25.0,
            below,
        );
        x += 60.0 + 7.5 * text.len() as f64;
    }
    let _ = writeln!(
        out,
        "<text x=\"{MARGIN}\" y=\"{words:.1}\" font-size=\"14\">A PMOS is on when its gate is 0, and \
         an NMOS when its gate is 1.</text>"
    );
    for (i, (n, text)) in lines.iter().enumerate() {
        let y = words + 34.0 + LINE_HEIGHT * i as f64;
        if let Some(n) = n {
            number(&mut out, MARGIN + 10.0, y - 5.0, *n);
        }
        let _ = writeln!(
            out,
            "<text x=\"{}\" y=\"{y:.1}\" font-size=\"15\">{}</text>",
            MARGIN + 30.0,
            escape(text)
        );
    }
    out + "</svg>\n"
}

/// A state-flow diagram of a cell for given inputs, such as `A=1,B=0`. Inputs
/// that aren't listed are 0. `show` is the wire to explain: the first output if
/// there is no other wish.
pub fn flow_diagram(
    cell: &str,
    circuit: &Circuit,
    tech: &Technology,
    levels: &str,
    show: Option<&str>,
) -> Result<String, String> {
    let mut sim = Simulator::new(circuit, tech);
    let pins = Pins::new(circuit, &sim);
    let mut wanted = vec![false; pins.inputs.len()];
    for text in levels.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        let (name, level) = text
            .split_once('=')
            .ok_or_else(|| format!("{text:?} should look like A=1"))?;
        let level = match level.trim() {
            "0" => false,
            "1" => true,
            other => return Err(format!("{} can be 0 or 1, not {other:?}", name.trim())),
        };
        let i = pins
            .inputs
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| format!("there is no input called {}", name.trim()))?;
        wanted[i] = level;
    }
    for (pin, level) in pins.inputs.iter().zip(&wanted) {
        for net in &pin.nets {
            sim.set(*net, Some(*level));
        }
    }
    sim.settle();
    let find = |name: &str| {
        let nets = &circuit.nets;
        let mut labels = nets.iter().flat_map(|n| &n.labels);
        labels.find_map(|l| {
            let is = nets.label(*l)?.text.eq_ignore_ascii_case(name);
            nets.label_place(*l).filter(|_| is)
        })
    };
    let show = match (show, pins.outputs.first()) {
        (Some(name), _) => name,
        (None, Some(pin)) => &pin.name,
        (None, None) => return Err("there are no outputs to show".into()),
    };
    let to = find(show).ok_or_else(|| format!("there is no wire called {show}"))?;
    let given: Vec<String> = pins
        .inputs
        .iter()
        .zip(&wanted)
        .map(|(p, l)| format!("{} = {}", p.name, u8::from(*l)))
        .collect();
    let title = match given.is_empty() {
        true => cell.to_owned(),
        false => format!("{cell} with {}", given.join(", ")),
    };
    Ok(diagram(&title, &sim, circuit, tech, to))
}

/// Text in a white box, one line under the other.
fn tag(out: &mut String, x: f64, y: f64, lines: &[&str], color: &str) {
    let longest = lines.iter().map(|l| l.len()).max().unwrap_or(0) as f64;
    let (w, h) = (longest * 8.0 + 8.0, lines.len() as f64 * 15.0 + 4.0);
    let _ = write!(
        out,
        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"3\" \
         fill=\"#fff\" stroke=\"{color}\" stroke-width=\"1.5\"/>",
        x - w / 2.0,
        y - h / 2.0
    );
    for (i, line) in lines.iter().enumerate() {
        let _ = write!(
            out,
            "<text x=\"{x:.1}\" y=\"{:.1}\" font-size=\"13\" font-weight=\"bold\" \
             fill=\"{color}\" text-anchor=\"middle\">{}</text>",
            y - h / 2.0 + 14.0 + 15.0 * i as f64,
            escape(line)
        );
    }
    out.push('\n');
}

fn number(out: &mut String, x: f64, y: f64, n: usize) {
    let _ = writeln!(
        out,
        "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"10\" fill=\"#222\" stroke=\"#fff\"/><text \
         x=\"{x:.1}\" y=\"{:.1}\" font-size=\"13\" font-weight=\"bold\" fill=\"#fff\" \
         text-anchor=\"middle\">{n}</text>",
        y + 4.5
    );
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Breaks a sentence into lines of at most `most` letters.
fn wrap(text: &str, most: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in text.split(' ') {
        let line = out.last_mut().expect("never empty");
        if !line.is_empty() && line.len() + 1 + word.len() > most {
            out.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    out
}
