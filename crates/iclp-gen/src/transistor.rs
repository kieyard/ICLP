// SPDX-License-Identifier: GPL-2.0-or-later
//! Transistors with upright gates, side by side on one piece of diffusion.
//!
//! ```text
//!      ┌───────────────┐        gates joined by poly along the top
//!   ▒▒▒│▒▒▒▒▒▒▒│▒▒▒▒▒▒▒│▒▒▒
//!   ▒S▒│▒▒▒D▒▒▒│▒▒▒S▒▒▒│▒D▒    contacts and metal on every source and drain
//!   ▒▒▒│▒▒▒▒▒▒▒│▒▒▒▒▒▒▒│▒▒▒
//!    └──────────────┘          sources joined by metal along the bottom,
//!                              and drains along the top
//! ```

use crate::rules::{Rules, expand, implants};
use crate::{MOST_SHAPES, Shapes, count, microns};
use iclp_geom::{Coord, Rect};
use iclp_tech::{Device, Technology};

pub fn device<'a>(tech: &'a Technology, name: &str) -> Result<&'a Device, String> {
    let mut all = tech.devices.iter();
    all.find(|d| d.name == name)
        .ok_or_else(|| format!("This technology has no transistor called {name}."))
}

/// The rules for one kind of transistor.
fn rules<'a>(tech: &'a Technology, d: &Device) -> Rules<'a> {
    let around: Vec<_> = implants(tech, d).into_iter().chain(d.well).collect();
    Rules::within(tech, d.diffusion, &around)
}

/// The smallest width and length that can be drawn.
pub fn smallest(tech: &Technology, d: &Device) -> (Coord, Coord) {
    let rules = rules(tech, d);
    let mut width = rules
        .width(d.diffusion)
        .max(rules.channel(d.gate, d.diffusion));
    if let Some(c) = tech
        .connections
        .iter()
        .find(|c| c.between.contains(&d.diffusion))
    {
        // There must be room for a contact.
        width = width.max(rules.hole(c.via) + 2 * rules.around(c.via, d.diffusion));
    }
    let length = rules.width(d.gate).max(rules.length(d.gate, d.diffusion));
    (width, length.max(1))
}

pub fn draw(
    tech: &Technology,
    name: &str,
    width: Coord,
    length: Coord,
    fingers: u32,
) -> Result<Shapes, String> {
    let d = device(tech, name)?;
    let n = count("fingers", fingers)?;
    let (least_w, least_l) = smallest(tech, d);
    let rules = rules(tech, d);
    if width < least_w {
        let least = microns(tech, least_w);
        let why = match least_w > rules.channel(d.gate, d.diffusion) {
            true => ", to leave room for a contact",
            false => "",
        };
        return Err(format!("The width must be at least {least}{why}."));
    }
    if length < least_l {
        let (least, gate) = (microns(tech, least_l), tech.layer_name(d.gate));
        let why = match least_l > rules.width(d.gate) {
            true => format!("with a shorter channel, {name} doesn't switch off properly."),
            false => format!("{gate} can't be made any narrower."),
        };
        return Err(format!("The length must be at least {least}: {why}"));
    }
    let most = Coord::from(tech.dbu_per_micron) * 100;
    if width > most || length > most {
        let most = microns(tech, most);
        return Err(format!("The width and length can't be more than {most}."));
    }
    if width != rules.up(width) || length != rules.up(length) {
        let step = microns(tech, rules.grid());
        return Err(format!(
            "The width and length have to be a whole number of steps of {step}."
        ));
    }
    let contact = tech
        .connections
        .iter()
        .find(|c| c.between.contains(&d.diffusion))
        .ok_or("This technology has no contacts for its transistors.")?;
    let metal = crate::block::top(contact)
        .filter(|m| *m != d.diffusion && *m != d.gate)
        .ok_or("This technology has no metal for its contacts to reach.")?;

    let size = rules.hole(contact.via);
    // Above and below the contacts, and beside the last of them.
    let margin = rules.around(contact.via, d.diffusion);
    let side = rules.along(contact.via, d.diffusion);
    let step = size + rules.gap(contact.via, contact.via);
    let holes = (width - 2 * margin - size) / step + 1;
    if holes * (n + 1) > MOST_SHAPES {
        return Err("That's too big to draw as one part. Use fewer fingers or less width.".into());
    }

    // Metal on one source or drain: as tall as the diffusion, or as tall as
    // the contacts need.
    let bottom = rules.half(width - (holes - 1) * step - size);
    let column = Rect::new(0, bottom, size, bottom + (holes - 1) * step + size);
    let strip = expand(column, rules.around(contact.via, metal));
    let past = rules.along(contact.via, metal);
    let (low, high) = (column.y0 - past, column.y1 + past);
    let strip = Rect::new(strip.x0, low.min(0), strip.x1, high.max(width));
    let strip = rules.enough(metal, strip);

    // From the edge of a gate to the contacts beside it. The contacts and metal
    // on both sides of a gate need room too, and so do the gates on both sides
    // of a contact.
    let metal_gap = rules.gap(metal, metal);
    let half = |v: Coord| -rules.half(-v);
    let beside = rules
        .gap(d.gate, contact.via)
        .max(half(step - size - length))
        .max(half(metal_gap + strip.width() - length - size))
        .max(half(rules.gap(d.gate, d.gate) - size))
        .max(half(rules.past(d.diffusion, d.gate) - size));
    let end = side.max(rules.past(d.diffusion, d.gate) - beside - size);
    let pitch = length + 2 * beside + size;

    let mut out = Shapes::new();
    let mut add = |l, r: Rect| out.push((tech.layer_name(l).to_owned(), r));
    let diffusion = Rect::new(-end, 0, n * pitch + size + end, width);
    // A gate on narrow diffusion must still be a big enough piece of poly.
    let endcap = rules
        .past(d.gate, d.diffusion)
        .max(half(rules.width(d.gate) - width));
    let gate_x = |i: Coord| i * pitch + size + beside;
    // The poly that joins the gates runs above the contacts.
    let y = match n {
        1 => width + endcap,
        _ => (width + endcap)
            .max(column.y1 + rules.gap(d.gate, contact.via))
            .max(width + rules.gap(d.gate, d.diffusion)),
    };
    let top = if n > 1 { y + rules.width(d.gate) } else { y };
    let gates = Rect::new(gate_x(0), -endcap, gate_x(n - 1) + length, top);
    for l in d.well.into_iter().chain(implants(tech, d)) {
        let mut r = rules.well(l, d.diffusion, diffusion);
        let past_gates = rules.around_all(d.gate, d.diffusion, l);
        if past_gates > 0 {
            r = r.union_bbox(&expand(gates, past_gates));
        }
        add(l, r);
    }
    add(d.diffusion, diffusion);
    for i in 0..n {
        let x = gate_x(i);
        add(d.gate, Rect::new(x, -endcap, x + length, y));
    }
    if n > 1 {
        let right = gate_x(n - 1) + length;
        add(
            d.gate,
            Rect::new(gate_x(0), y, right, y + rules.width(d.gate)),
        );
    }

    // Sources are joined below and drains above, once there are two of them.
    let bar = rules.width(metal);
    let low = strip.y0 - metal_gap - bar;
    let high = strip.y1 + metal_gap + bar;
    let (last_source, last_drain) = (n - n % 2, n - 1 + n % 2);
    for i in 0..=n {
        let (mut y0, mut y1) = (strip.y0, strip.y1);
        if i % 2 == 0 && last_source > 0 {
            y0 = low;
        }
        if i % 2 == 1 && last_drain > 1 {
            y1 = high;
        }
        let x = i * pitch;
        add(metal, Rect::new(x + strip.x0, y0, x + strip.x1, y1));
        for j in 0..holes {
            let y = bottom + j * step;
            add(contact.via, Rect::new(x, y, x + size, y + size));
        }
    }
    if last_source > 0 {
        let right = last_source * pitch + strip.x1;
        add(metal, Rect::new(strip.x0, low, right, low + bar));
    }
    if last_drain > 1 {
        let right = last_drain * pitch + strip.x1;
        add(metal, Rect::new(pitch + strip.x0, high - bar, right, high));
    }
    Ok(out)
}
