use lighting_core::{Frame, GridCell};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use lighting_core::Pixel;

/// Rings expanding outward from a point on the rig — across columns
/// (left-right) as well as up their height — and repeating. Unlike
/// `center_out`, which only travels along a single bar's length, this treats
/// the rig as a 2D grid built from its real layout (docs section 59-60), so
/// bars stacked into one tall fixture form one tall column rather than two
/// neighbouring ones.
pub struct Circle {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    /// What shows between the rings.
    pub background: Pixel,
    /// Where the rings come from, in [0.0, 1.0] across the rig: `0.0` is the
    /// leftmost column / the bottom of a column, `1.0` the rightmost / top.
    pub center_x: f32,
    pub center_y: f32,
    /// How fast a ring travels outward, in rig-widths per second.
    pub speed: f32,
    /// How many rings leave the center each second.
    pub rings_per_second: f32,
    /// Thickness of a ring, as a fraction of the gap between two of them.
    pub width: f32,
    /// Squashes the rings along the rig: 1.0 is circular, below 1 makes them
    /// wide and flat, above 1 tall and narrow. A rig is rarely square, so a
    /// true circle in grid space rarely looks circular in the room.
    pub aspect: f32,
    pub intensity: f32,
}

impl Effect for Circle {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        // A still ring pattern is meaningless, and both values divide below.
        let speed = self.speed.abs().max(1e-4);
        let rate = self.rings_per_second.abs().max(1e-4);
        let width = self.width.clamp(1e-3, 0.5);

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };

            let x = if cell.columns > 1 { cell.column as f32 / (cell.columns - 1) as f32 } else { 0.5 };
            let y = if cell.rows > 1 { cell.row as f32 / (cell.rows - 1) as f32 } else { 0.5 };
            let aspect = self.aspect.max(1e-3);
            let (dx, dy) = ((x - self.center_x) * aspect, y - self.center_y);
            let distance = (dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2;

            // Which ring is passing here: a ring emitted at t0 reaches this
            // distance at t0 + distance/speed, and one leaves every 1/rate
            // seconds — so the fractional part of that emission count says how
            // far this pixel is from the nearest ring.
            let phase = (ctx.time_seconds as f32 - distance / speed) * rate;
            let offset = phase.rem_euclid(1.0);
            let edge = offset.min(1.0 - offset);

            let brightness = (1.0 - edge / width).max(0.0);
            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "circle",
            "color": self.color,
            "background": self.background,
            "center_x": self.center_x,
            "center_y": self.center_y,
            "speed": self.speed,
            "rings_per_second": self.rings_per_second,
            "width": self.width,
            "aspect": self.aspect,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 100, time_seconds, frame_index: 0, seed: 0 }
    }

    fn grid_10x10() -> Vec<GridCell> {
        Rig::uniform(10, 10).logical_grid()
    }

    fn circle(grid: Vec<GridCell>) -> Circle {
        Circle {
            grid,
            color: Pixel::new(255, 255, 255, 255),
            background: Pixel::BLACK,
            center_x: 0.5,
            center_y: 0.5,
            speed: 1.0,
            rings_per_second: 1.0,
            width: 0.15,
            aspect: 1.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn a_ring_leaves_the_center_at_the_start_of_each_cycle() {
        let mut effect = circle(grid_10x10());
        let mut frame = Frame::black(100);
        effect.render(&ctx_at(0.0), &mut frame);
        // Nearest grid point to the true center (column 4/9, row 4/9).
        let center_index = 4 * 10 + 4;
        assert!(frame.get(center_index).unwrap().r > frame.get(0).unwrap().r);
    }

    #[test]
    fn the_center_can_be_moved_into_a_corner() {
        let mut effect = circle(grid_10x10());
        effect.center_x = 0.0;
        effect.center_y = 0.0;
        // Slow enough that the next ring hasn't reached the far corner yet —
        // at one ring per second a ring sits on both ends at t = 0.
        effect.rings_per_second = 0.25;
        let mut frame = Frame::black(100);
        effect.render(&ctx_at(0.0), &mut frame);
        // Column 0, row 0 is now the origin and the far corner is dark.
        assert!(frame.get(0).unwrap().r > frame.get(99).unwrap().r);
    }

    #[test]
    fn a_faster_rate_packs_more_rings_onto_the_rig() {
        fn lit_pixels(rings_per_second: f32) -> usize {
            let mut effect = circle(grid_10x10());
            effect.rings_per_second = rings_per_second;
            effect.speed = 1.0;
            let mut frame = Frame::black(100);
            effect.render(&ctx_at(2.0), &mut frame);
            frame.iter().filter(|p| p.r > 0).count()
        }
        assert!(lit_pixels(6.0) > lit_pixels(1.0), "more rings per second should light more of the rig at once");
    }

    #[test]
    fn a_stacked_column_is_one_tall_column_not_two_neighbours() {
        // Two bars stacked share a column, so the ring should sweep *up* them
        // as one; side by side they are two separate x positions instead.
        let mut rig = Rig::uniform(2, 10);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let mut stacked_frame = Frame::black(20);
        circle(rig.logical_grid()).render(&ctx_at(0.4), &mut stacked_frame);
        let mut apart_frame = Frame::black(20);
        circle(Rig::uniform(2, 10).logical_grid()).render(&ctx_at(0.4), &mut apart_frame);

        assert_ne!(stacked_frame, apart_frame);
    }

    #[test]
    fn zero_speed_and_zero_rate_do_not_divide_by_zero() {
        let mut effect = circle(grid_10x10());
        effect.speed = 0.0;
        effect.rings_per_second = 0.0;
        effect.width = 0.0;
        let mut frame = Frame::black(100);
        // Rendering at all is the test: a division by zero would panic.
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(frame.len(), 100);
    }
}
