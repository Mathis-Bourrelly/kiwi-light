use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::field;

/// A grid of squares, on and off, at any angle.
///
/// `alternate` cuts the rig into groups along the wire, which on a bar rig
/// means groups up each bar. This cuts it in both directions at once, which is
/// a different figure entirely: a gobo. As a mask it is the cheapest way to
/// break a wash into panels, and it is the only brick here that draws a hard
/// edge in two directions.
pub struct Checker {
    pub grid: Vec<GridCell>,
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// How many cells fit across the rig, and up it.
    pub columns: f32,
    pub rows: f32,
    /// Which way the grid is turned, in degrees.
    pub angle_degrees: f32,
    /// How fast the grid slides, in cells per second, across and up.
    pub speed_x: f32,
    pub speed_y: f32,
    /// How far a cell fades into its neighbour. 0 is a hard edge, which is
    /// what makes it a gobo rather than a wash.
    pub softness: f32,
    pub intensity: f32,
}

/// How far into cell `value` sits, softened at both of its edges.
fn cell_blend(value: f32, softness: f32) -> f32 {
    let cell = value.rem_euclid(2.0);
    let on = if cell < 1.0 { 1.0 } else { 0.0 };

    if softness <= 0.0 {
        return on;
    }

    // Distance to the nearest edge of this cell, in cells.
    let distance = (cell.rem_euclid(1.0)).min(1.0 - cell.rem_euclid(1.0));
    let fade = (distance / softness).clamp(0.0, 1.0);
    // Half way between the two at an edge, all the way to `on` in the middle.
    0.5 + (on - 0.5) * fade
}

impl Effect for Checker {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let turn = self.angle_degrees.to_radians();
        let columns = self.columns.max(0.01);
        let rows = self.rows.max(0.01);
        let softness = self.softness.clamp(0.0, 1.0);
        let time = ctx.time_seconds as f32;

        for i in 0..frame.len() {
            let (x, y) = field::point(&self.grid, ctx, i);
            let (rx, ry) = field::rotate(x, y, 0.5, 0.5, turn);

            let across = cell_blend(rx * columns + time * self.speed_x, softness);
            let up = cell_blend(ry * rows + time * self.speed_y, softness);

            // A checkerboard is the two axes disagreeing: on where exactly one
            // of them is on, off where both agree.
            let lit = across + up - 2.0 * across * up;

            let _ = frame.set(i, scale_pixel(lerp_pixel(self.color_b, self.color_a, lit), self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "checker",
            "color_a": self.color_a,
            "color_b": self.color_b,
            "columns": self.columns,
            "rows": self.rows,
            "angle": self.angle_degrees,
            "speed_x": self.speed_x,
            "speed_y": self.speed_y,
            "softness": self.softness,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 12;

    fn grid() -> Vec<GridCell> {
        (0..SIZE)
            .flat_map(|column| (0..SIZE).map(move |row| GridCell { column, columns: SIZE, row, rows: SIZE }))
            .collect()
    }

    fn at(column: usize, row: usize) -> usize {
        column * SIZE + row
    }

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: SIZE * SIZE, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn checker() -> Checker {
        Checker {
            grid: grid(),
            color_a: Pixel::new(255, 255, 255, 0),
            color_b: Pixel::BLACK,
            columns: 4.0,
            rows: 4.0,
            angle_degrees: 0.0,
            speed_x: 0.0,
            speed_y: 0.0,
            softness: 0.0,
            intensity: 1.0,
        }
    }

    fn render(effect: &mut Checker, time: f64) -> Frame {
        let mut frame = Frame::black(SIZE * SIZE);
        effect.render(&ctx_at(time), &mut frame);
        frame
    }

    #[test]
    fn neighbouring_cells_are_opposites_in_both_directions() {
        let mut effect = checker();
        let frame = render(&mut effect, 0.0);

        // Two cells side by side, and two stacked: each pair must disagree.
        let here = *frame.get(at(1, 1)).unwrap();
        let sideways = *frame.get(at(4, 1)).unwrap();
        let upward = *frame.get(at(1, 4)).unwrap();
        let diagonal = *frame.get(at(4, 4)).unwrap();

        assert_ne!(here, sideways, "the cell beside it should be the other colour");
        assert_ne!(here, upward, "the cell above it should be the other colour");
        assert_eq!(here, diagonal, "the one diagonally across should match again");
    }

    #[test]
    fn a_hard_grid_only_ever_shows_the_two_colours() {
        let mut effect = checker();
        let frame = render(&mut effect, 0.0);
        for i in 0..SIZE * SIZE {
            let pixel = *frame.get(i).unwrap();
            assert!(pixel == effect.color_a || pixel == effect.color_b, "pixel {i} is a blend: {pixel:?}");
        }
    }

    #[test]
    fn softness_puts_something_between_them() {
        let mut effect = checker();
        effect.softness = 0.5;
        let frame = render(&mut effect, 0.0);
        assert!(
            (0..SIZE * SIZE).any(|i| {
                let pixel = *frame.get(i).unwrap();
                pixel != effect.color_a && pixel != effect.color_b
            }),
            "a soft grid should have edges between the cells"
        );
    }

    #[test]
    fn it_slides() {
        let mut effect = checker();
        effect.speed_x = 1.0;
        assert_ne!(render(&mut effect, 0.0), render(&mut effect, 0.5));
    }

    #[test]
    fn turning_it_changes_the_figure() {
        let mut square_on = checker();
        let mut turned = checker();
        turned.angle_degrees = 30.0;
        assert_ne!(render(&mut square_on, 0.0), render(&mut turned, 0.0));
    }
}
