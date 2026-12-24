// SPDX-License-Identifier: GPL-2.0-or-later
//
// Draws layout rectangles as instanced quads. Each rectangle gets a crisp
// outline in its layer colour and a fill drawn with the layer's pattern
// (solid, hatch, back-hatch, cross-hatch, dots or none). Patterns are worked
// out from the pixel position on screen, so they stay the same size at
// every zoom and line up across neighbouring shapes, and overlapping layers
// stay distinguishable.

struct View {
    // (scene origin - view centre) * scale, in physical pixels.
    offset: vec2<f32>,
    // Canvas size in physical pixels.
    viewport: vec2<f32>,
    // Physical pixels per database unit.
    scale: f32,
    // Physical pixels per logical point (HiDPI factor).
    ppp: f32,
    // 1 if the render target is sRGB (colours must be converted to linear).
    linear_output: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> view: View;

struct Instance {
    // x0, y0, x1, y1 in database units, relative to the scene origin.
    @location(0) rect: vec4<f32>,
    // sRGB colour and fill opacity packed as RGBA8 (r in the low byte).
    @location(1) color: u32,
    // 0 solid, 1 hatch, 2 back-hatch, 3 cross-hatch, 4 dots, 5 outline only.
    @location(2) pattern: u32,
};

struct VOut {
    @builtin(position) position: vec4<f32>,
    // Position inside the rectangle, in physical pixels from its corner.
    @location(0) local: vec2<f32>,
    // Rectangle size in physical pixels.
    @location(1) size: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) pattern: u32,
};

fn unpack(c: u32) -> vec4<f32> {
    return vec4<f32>(
        f32(c & 0xffu),
        f32((c >> 8u) & 0xffu),
        f32((c >> 16u) & 0xffu),
        f32((c >> 24u) & 0xffu),
    ) / 255.0;
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VOut {
    // Corners of two triangles: (0,0) (1,0) (0,1) / (0,1) (1,0) (1,1).
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let uv = corners[vi];

    // Rectangle in pixels, y up, relative to the canvas centre.
    var p0 = inst.rect.xy * view.scale + view.offset;
    var p1 = inst.rect.zw * view.scale + view.offset;
    // Never thinner than one pixel, so tiny shapes stay visible when zoomed out.
    let min_size = max(view.ppp, 1.0);
    let mid = (p0 + p1) * 0.5;
    let half = max((p1 - p0) * 0.5, vec2<f32>(min_size * 0.5));
    p0 = mid - half;
    p1 = mid + half;

    let corner = mix(p0, p1, uv);
    var out: VOut;
    out.position = vec4<f32>(
        corner.x / (view.viewport.x * 0.5),
        corner.y / (view.viewport.y * 0.5),
        0.0,
        1.0,
    );
    out.local = corner - p0;
    out.size = p1 - p0;
    out.color = unpack(inst.color);
    out.pattern = inst.pattern;
    return out;
}

fn wrap(v: i32, n: i32) -> i32 {
    return ((v % n) + n) % n;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_main(in: VOut) -> @location(0) vec4<f32> {
    let line = max(view.ppp, 1.0);
    let edge = min(min(in.local.x, in.size.x - in.local.x), min(in.local.y, in.size.y - in.local.y));
    let tiny = min(in.size.x, in.size.y) < 3.0 * line;

    // Pattern cell coordinates in logical pixels, from the screen position.
    let q = vec2<i32>(floor(in.position.xy / view.ppp));
    let fill_alpha = in.color.a;
    var alpha: f32;
    // The bit extra is for an edge exactly on the middle of a pixel, which would
    // otherwise get no line at all.
    if edge < line + 0.02 || tiny {
        alpha = 1.0;
    } else {
        var on = false;
        switch in.pattern {
            case 0u: { on = true; }
            case 1u: { on = wrap(q.x + q.y, 8) == 0; }
            case 2u: { on = wrap(q.x - q.y, 8) == 0; }
            case 3u: { on = wrap(q.x + q.y, 8) == 0 || wrap(q.x - q.y, 8) == 0; }
            case 4u: { on = wrap(q.x, 4) == 0 && wrap(q.y, 4) == 0; }
            default: { on = false; }
        }
        if in.pattern == 0u {
            alpha = fill_alpha;
        } else if on {
            alpha = 0.9;
        } else if in.pattern == 5u {
            discard;
        } else {
            // A faint wash between the pattern lines, so the area still reads
            // as one shape.
            alpha = fill_alpha * 0.3;
        }
    }
    var rgb = in.color.rgb;
    if view.linear_output == 1u {
        rgb = to_linear(rgb);
    }
    return vec4<f32>(rgb, alpha);
}
