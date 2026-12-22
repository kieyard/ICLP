// SPDX-License-Identifier: GPL-2.0-or-later
use iclp_geom::{Coord, Point};

/// The drawing grid.
///
/// With snapping on, every point the user places lands on a multiple of
/// `pitch`. Beginners should keep it on: rule values in `iclp-edu` are whole
/// lambdas, so a lambda grid makes it hard to draw something a fraction too
/// small.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    /// Grid spacing in database units. Always at least 1.
    pitch: Coord,
    /// Whether placed points snap to the grid.
    pub snap: bool,
}

impl Grid {
    /// A snapping grid with the given spacing (values below 1 become 1).
    pub fn new(pitch: Coord) -> Self {
        Grid {
            pitch: pitch.max(1),
            snap: true,
        }
    }

    /// Grid spacing in database units.
    pub fn pitch(&self) -> Coord {
        self.pitch
    }

    /// Changes the spacing (values below 1 become 1).
    pub fn set_pitch(&mut self, pitch: Coord) {
        self.pitch = pitch.max(1);
    }

    /// The point to place for a cursor at world position `w`: the nearest
    /// grid point with snapping on, else the nearest database unit.
    pub fn snap(&self, w: [f64; 2]) -> Point {
        let step = if self.snap { self.pitch } else { 1 };
        let round = |v: f64| {
            let n = (v / step as f64).round();
            let n = n.clamp(-(1i64 << 52) as f64, (1i64 << 52) as f64) as i64;
            n.saturating_mul(step)
        };
        Point::new(round(w[0]), round(w[1]))
    }

    /// The spacing to *draw* grid lines or dots at, so they are at least
    /// `min_pixels` apart at the current zoom: the pitch times 1, 2, 5, 10,
    /// 20, 50… Zoomed far out, the drawn grid is coarser than the snap grid.
    pub fn display_step(&self, pixels_per_dbu: f64, min_pixels: f64) -> Coord {
        let mut decade: Coord = 1;
        loop {
            for m in [1, 2, 5] {
                let Some(step) = self.pitch.checked_mul(decade * m) else {
                    return Coord::MAX;
                };
                if step as f64 * pixels_per_dbu >= min_pixels {
                    return step;
                }
            }
            match decade.checked_mul(10) {
                Some(d) => decade = d,
                None => return Coord::MAX,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapping_rounds_to_the_nearest_grid_point() {
        let g = Grid::new(100);
        assert_eq!(g.snap([149.0, -149.0]), Point::new(100, -100));
        assert_eq!(g.snap([151.0, -151.0]), Point::new(200, -200));
        assert_eq!(g.snap([0.4, 0.0]), Point::new(0, 0));
    }

    #[test]
    fn without_snapping_points_round_to_whole_units() {
        let mut g = Grid::new(100);
        g.snap = false;
        assert_eq!(g.snap([149.4, -149.6]), Point::new(149, -150));
    }

    #[test]
    fn pitch_is_at_least_one() {
        assert_eq!(Grid::new(0).pitch(), 1);
        assert_eq!(Grid::new(-5).pitch(), 1);
    }

    #[test]
    fn display_step_goes_1_2_5_10() {
        let g = Grid::new(100);
        // At 0.1 px/DBU a 100-DBU grid is 10 px apart: fine.
        assert_eq!(g.display_step(0.1, 8.0), 100);
        let steps: Vec<Coord> = [0.05, 0.02, 0.01, 0.004, 0.002, 0.001]
            .iter()
            .map(|&s| g.display_step(s, 8.0))
            .collect();
        assert_eq!(steps, [200, 500, 1000, 2000, 5000, 10_000]);
        // Absurdly far out still terminates.
        assert!(g.display_step(1e-300, 8.0) > 0);
    }
}
