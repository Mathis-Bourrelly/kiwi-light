use lighting_core::GridCell;

use crate::context::RenderContext;

/// Where each pixel sits along an effect's line, measured on the real rig.
///
/// Taken pixel by pixel, the rig is one long string that climbs each bar
/// before moving to the next, so a pattern laid along it leans across every
/// bar. Measured here instead, a pixel's place is its bar and its height,
/// turned `angle` degrees: at 0 a pattern stands straight up the bars, at 90
/// it runs up them. The pixel keeps its own index for anything random, so a
/// glint or a spark still lands on one pixel, not on a whole bar.
#[derive(Debug, Clone, Default)]
pub struct Projection {
    positions: Vec<f32>,
}

impl Projection {
    /// The plain string of pixels, as before: for tests and rigs with no grid.
    pub fn line() -> Self {
        Self::default()
    }

    pub fn new(grid: &[GridCell], angle_degrees: f32) -> Self {
        if grid.len() < 2 {
            return Self::line();
        }
        let snap = |v: f32| (v * 1e5).round() / 1e5;
        let (sin, cos) = angle_degrees.to_radians().sin_cos();
        let (sin, cos) = (snap(sin), snap(cos));
        let raw: Vec<f32> = grid
            .iter()
            .map(|cell| {
                let x = (cell.column as f32 + 0.5) / cell.columns.max(1) as f32;
                let y = (cell.row as f32 + 0.5) / cell.rows.max(1) as f32;
                x * cos + y * sin
            })
            .collect();
        let low = raw.iter().copied().fold(f32::INFINITY, f32::min);
        let high = raw.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        if high - low < 1e-4 {
            return Self::line();
        }
        Self { positions: raw.iter().map(|p| (p - low) / (high - low)).collect() }
    }

    /// The pixel's place along the line, in [0.0, 1.0].
    pub fn position(&self, ctx: &RenderContext, index: usize) -> f32 {
        if self.positions.len() == ctx.total_pixels {
            if let Some(position) = self.positions.get(index) {
                return *position;
            }
        }
        ctx.position(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(columns: usize, rows: usize) -> Vec<GridCell> {
        (0..columns)
            .flat_map(|column| (0..rows).map(move |row| GridCell { column, columns, row, rows }))
            .collect()
    }

    fn ctx(total_pixels: usize) -> RenderContext {
        RenderContext { total_pixels, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }
    }

    #[test]
    fn upright_a_whole_bar_shares_one_place() {
        let projection = Projection::new(&grid(4, 5), 0.0);
        let at = |i| projection.position(&ctx(20), i);
        assert!((0..5).all(|i| at(i) == at(0)));
        assert_eq!(at(0), 0.0);
        assert_eq!(at(19), 1.0);
    }

    #[test]
    fn at_ninety_degrees_it_runs_up_each_bar() {
        let projection = Projection::new(&grid(4, 5), 90.0);
        let at = |i| projection.position(&ctx(20), i);
        assert_eq!(at(0), at(5));
        assert!(at(4) > at(0));
    }

    #[test]
    fn a_frame_of_another_size_falls_back_to_the_string() {
        let projection = Projection::new(&grid(4, 5), 0.0);
        assert_eq!(projection.position(&ctx(3), 2), 1.0);
    }
}
