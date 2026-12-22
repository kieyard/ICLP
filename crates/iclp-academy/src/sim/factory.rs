// SPDX-License-Identifier: GPL-2.0-or-later
//! What the chip factory simulations work out: how many chips fit on a
//! wafer, and what comes out when light prints a shape.

/// The wafers to choose from, by their diameter in millimetres.
pub const WAFERS: [f64; 2] = [200.0, 300.0];

/// Wavelength of each light in nanometres, with the numerical aperture of
/// lenses typically used with it.
pub const LIGHTS: [(f64, f64); 4] = [(365.0, 0.6), (248.0, 0.7), (193.0, 0.85), (13.5, 0.33)];

/// Height of the two wires in the printing simulation, in nanometres.
pub const WIRE_HEIGHT: f64 = 500.0;

/// The steps of building a chip, in order. Steps 3 and 4 swap places when
/// the doping is done first.
pub const STAGES: usize = 7;

/// Where whole square chips fit on a wafer: the lower left corner of each,
/// in millimetres from the middle.
pub fn chips(wafer: f64, size: f64) -> Vec<(f64, f64)> {
    let r = wafer / 2.0;
    let n = (r / size).ceil() as i32 + 1;
    let place = |dx: f64, dy: f64| {
        let mut found = Vec::new();
        for i in -n..n {
            for j in -n..n {
                let (x, y) = ((f64::from(i) + dx) * size, (f64::from(j) + dy) * size);
                let far = |a: f64| a.abs().max((a + size).abs());
                if far(x).hypot(far(y)) <= r {
                    found.push((x, y));
                }
            }
        }
        found
    };
    // Shifting the grid by half a chip sometimes fits a few more.
    let mut best = Vec::new();
    for (dx, dy) in [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5), (0.5, 0.5)] {
        let found = place(dx, dy);
        if found.len() > best.len() {
            best = found;
        }
    }
    best
}

/// How far a light blurs a sharp edge, in nanometres.
fn blur(light: usize) -> f64 {
    let (wavelength, aperture) = LIGHTS[light.min(LIGHTS.len() - 1)];
    0.25 * wavelength / aperture
}

/// The part of a normal distribution below `x`.
fn below(x: f64) -> f64 {
    // Abramowitz and Stegun 26.2.17, good to 7 decimal places.
    let t = 1.0 / (1.0 + 0.231_641_9 * x.abs());
    let poly = t
        * (0.319_381_530
            + t * (-0.356_563_782
                + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    let tail = poly * (-x * x / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt();
    if x >= 0.0 { 1.0 - tail } else { tail }
}

/// Two wires of this width with this gap, printed with one of [`LIGHTS`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Print {
    width: f64,
    gap: f64,
    blur: f64,
}

impl Print {
    /// All sizes are in nanometres.
    pub fn new(width: f64, gap: f64, light: usize) -> Self {
        Print {
            width,
            gap,
            blur: blur(light),
        }
    }

    /// How much light arrives at `x` nanometres from the middle, half way up
    /// a very tall wire. 1 is full light.
    pub fn across(&self, x: f64) -> f64 {
        let band = |a: f64, b: f64| below((b - x) / self.blur) - below((a - x) / self.blur);
        let (near, far) = (self.gap / 2.0, self.gap / 2.0 + self.width);
        band(-far, -near) + band(near, far)
    }

    /// The share of that light left at `y` nanometres above the middle.
    ///
    /// It is 1 in the middle: factories set the exposure so that light lost
    /// at the ends doesn't make the whole wire thinner.
    pub fn up(&self, y: f64) -> f64 {
        let half = WIRE_HEIGHT / 2.0;
        let light = |y: f64| below((half - y) / self.blur) - below((-half - y) / self.blur);
        light(y) / light(0.0)
    }

    /// The printed wires along the middle, as pairs of left and right edges.
    pub fn wires(&self) -> Vec<(f64, f64)> {
        let reach = (self.gap / 2.0 + self.width + 4.0 * self.blur) as i32;
        let mut found: Vec<(f64, f64)> = Vec::new();
        let mut start = None;
        for i in -reach..=reach {
            let x = f64::from(i);
            // The resist reacts where at least half the light arrives.
            match (self.across(x) > 0.5, start) {
                (true, None) => start = Some(x),
                (false, Some(a)) => {
                    found.push((a, x));
                    start = None;
                }
                _ => {}
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chips_stay_on_the_wafer() {
        for wafer in WAFERS {
            for size in [5.0, 10.0, 17.0, 30.0] {
                let all = chips(wafer, size);
                let estimate = std::f64::consts::PI * (wafer / 2.0) * (wafer / 2.0) / size / size
                    - std::f64::consts::PI * wafer / (2.0 * size * size).sqrt();
                let n = all.len() as f64;
                assert!(
                    (n - estimate).abs() < 6.0 + estimate * 0.05,
                    "{wafer} {size}: {n} against about {estimate}"
                );
                for (x, y) in all {
                    for (a, b) in [(x, y), (x + size, y), (x, y + size), (x + size, y + size)] {
                        assert!(a.hypot(b) <= wafer / 2.0 + 1e-9);
                    }
                }
            }
        }
    }

    #[test]
    fn normal_distribution_is_right() {
        for (x, p) in [(0.0, 0.5), (1.0, 0.841_345), (-1.96, 0.024_998)] {
            assert!((below(x) - p).abs() < 1e-5);
        }
    }

    #[test]
    fn short_wavelengths_print_finer_shapes() {
        let wires = |w: f64, g: f64, light| Print::new(w, g, light).wires().len();
        assert_eq!(wires(300.0, 300.0, 0), 2);
        assert_eq!(wires(300.0, 150.0, 0), 1, "they merge");
        assert_eq!(wires(130.0, 130.0, 0), 0, "too faint to print");
        assert_eq!(wires(130.0, 130.0, 1), 2);
        assert_eq!(wires(40.0, 40.0, 2), 0);
        assert_eq!(wires(40.0, 40.0, 3), 2);
        // Before they merge, the gap comes out close to what was drawn.
        let w = Print::new(300.0, 300.0, 0).wires();
        assert!((w[1].0 - w[0].1 - 300.0).abs() < 25.0);
        // Far from the limit, what comes out is what was drawn.
        let w = Print::new(300.0, 300.0, 3).wires();
        assert!((w[1].0 - 150.0).abs() <= 1.0 && (w[1].1 - 450.0).abs() <= 1.0);
    }
}
