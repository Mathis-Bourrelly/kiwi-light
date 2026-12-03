use lighting_core::GridCell;

use crate::context::RenderContext;

/// Where a pixel sits in the rig, in [0.0, 1.0] across the bars and up a bar.
///
/// Effects that draw a *figure* rather than a travelling band all need this
/// same pair of numbers, and all of them have to cope with a rig that has no
/// layout saved. Without one there is only the one line of pixels, so
/// everything sits at mid height and an effect degrades to its 1D self rather
/// than dividing by a missing grid.
pub fn point(grid: &[GridCell], ctx: &RenderContext, index: usize) -> (f32, f32) {
    match grid.get(index) {
        Some(cell) => (
            if cell.columns > 1 { cell.column as f32 / (cell.columns - 1) as f32 } else { 0.5 },
            if cell.rows > 1 { cell.row as f32 / (cell.rows - 1) as f32 } else { 0.5 },
        ),
        None => {
            let span = ctx.total_pixels.max(1);
            (if span > 1 { index as f32 / (span - 1) as f32 } else { 0.0 }, 0.5)
        }
    }
}

/// The same point, measured from a center and turned by `radians`.
///
/// Turning the rig under the figure rather than the figure over the rig: every
/// effect that has an angle then reads its position off one pair of numbers,
/// whatever it draws.
pub fn rotate(x: f32, y: f32, center_x: f32, center_y: f32, radians: f32) -> (f32, f32) {
    let (sin, cos) = radians.sin_cos();
    let (dx, dy) = (x - center_x, y - center_y);
    (dx * cos + dy * sin, -dx * sin + dy * cos)
}

/// The four corners of the space a figure has to cover, to measure a reach
/// against. A rig with no layout is a line, not a square, and normalizing
/// against a square it never reaches would leave every ramp unfinished.
pub fn corners(grid: &[GridCell]) -> [(f32, f32); 4] {
    if grid.is_empty() {
        [(0.0, 0.5), (1.0, 0.5), (0.0, 0.5), (1.0, 0.5)]
    } else {
        [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(total_pixels: usize) -> RenderContext {
        RenderContext { total_pixels, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn grid(columns: usize, rows: usize) -> Vec<GridCell> {
        (0..columns)
            .flat_map(|column| (0..rows).map(move |row| GridCell { column, columns, row, rows }))
            .collect()
    }

    #[test]
    fn a_grid_spreads_the_rig_over_the_unit_square() {
        let grid = grid(3, 5);
        assert_eq!(point(&grid, &ctx(15), 0), (0.0, 0.0), "first bar, floor");
        assert_eq!(point(&grid, &ctx(15), 14), (1.0, 1.0), "last bar, tip");
    }

    #[test]
    fn without_a_layout_everything_sits_at_mid_height() {
        let (x, y) = point(&[], &ctx(11), 5);
        assert_eq!(y, 0.5);
        assert_eq!(x, 0.5);
    }

    #[test]
    fn a_quarter_turn_swaps_the_two_axes() {
        let (rx, ry) = rotate(1.0, 0.5, 0.5, 0.5, std::f32::consts::FRAC_PI_2);
        assert!(rx.abs() < 1e-6, "what was across is now along: {rx}");
        assert!((ry + 0.5).abs() < 1e-6, "and what was along is now across: {ry}");
    }

    #[test]
    fn turning_never_changes_how_far_out_a_point_is() {
        for step in 0..12 {
            let (rx, ry) = rotate(1.0, 1.0, 0.5, 0.5, step as f32 * 0.5);
            let radius = (rx * rx + ry * ry).sqrt();
            assert!((radius - 0.5 * 2f32.sqrt()).abs() < 1e-5, "step {step}: {radius}");
        }
    }
}
