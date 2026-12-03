use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;

/// Whole columns lighting in sequence, one fixture at a time.
///
/// `chase` moves a block of *pixels* through the rig's flat index order, which
/// on a rig of ten bars crawls along one bar at a time. This lights entire
/// bars instead — the look every venue expects from "run it down the line" —
/// and it counts stacked bars as one fixture, so a 2m column lights along its
/// full height rather than in two steps.
pub struct BarChase {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    pub background: Pixel,
    /// Columns advanced per second.
    pub speed: f32,
    /// How many columns are lit at once.
    pub size: usize,
    /// How far the trailing columns fade out, in columns. 0 is a hard edge.
    pub tail: f32,
    pub direction: Direction,
    pub intensity: f32,
}

impl Effect for BarChase {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let Some(columns) = self.grid.iter().map(|cell| cell.columns).max() else { return };
        if columns == 0 {
            return;
        }

        let total = columns as f32;
        let head = (ctx.time_seconds as f32 * self.speed * self.direction.sign()).rem_euclid(total);
        let size = self.size.max(1) as f32;
        let tail = self.tail.max(0.0);

        // Precompute per column: a rig has far fewer columns than pixels.
        let brightness: Vec<f32> = (0..columns)
            .map(|column| {
                // Distance measured against the direction of travel, wrapped,
                // so the fade always trails the head rather than leading it.
                let behind = (head - column as f32).rem_euclid(total);
                if behind < size {
                    1.0
                } else if tail > 0.0 {
                    (1.0 - (behind - size) / tail).max(0.0)
                } else {
                    0.0
                }
            })
            .collect();

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let color = lerp_pixel(self.background, self.color, brightness[cell.column]);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "bar_chase",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "size": self.size,
            "tail": self.tail,
            "direction": self.direction,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 40, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn bar_chase(grid: Vec<GridCell>) -> BarChase {
        BarChase {
            grid,
            color: Pixel::new(255, 120, 0, 0),
            background: Pixel::BLACK,
            speed: 1.0,
            size: 1,
            tail: 0.0,
            direction: Direction::LeftToRight,
            intensity: 1.0,
        }
    }

    /// Which bars have any lit pixel, by bar index in physical (logical) order.
    fn lit_bars(frame: &Frame, pixels_per_bar: usize) -> Vec<usize> {
        (0..frame.len() / pixels_per_bar)
            .filter(|bar| (0..pixels_per_bar).any(|p| frame.get(bar * pixels_per_bar + p).unwrap().r > 0))
            .collect()
    }

    #[test]
    fn exactly_one_whole_bar_is_lit_at_a_time() {
        let mut effect = bar_chase(Rig::uniform(4, 10).logical_grid());
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(0.0), &mut frame);

        assert_eq!(lit_bars(&frame, 10), vec![0]);
        // And it is the *whole* bar, not a block of pixels inside it.
        for p in 0..10 {
            assert_eq!(frame.get(p).unwrap().r, 255, "pixel {p} of the lit bar should be at full");
        }
    }

    #[test]
    fn the_lit_bar_advances_one_column_per_second_at_speed_one() {
        let mut effect = bar_chase(Rig::uniform(4, 10).logical_grid());
        for (time, expected) in [(0.0, 0), (1.0, 1), (2.0, 2), (3.0, 3)] {
            let mut frame = Frame::black(40);
            effect.render(&ctx_at(time), &mut frame);
            assert_eq!(lit_bars(&frame, 10), vec![expected], "at t={time}");
        }
    }

    #[test]
    fn it_wraps_back_to_the_first_bar() {
        let mut effect = bar_chase(Rig::uniform(4, 10).logical_grid());
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(4.0), &mut frame);
        assert_eq!(lit_bars(&frame, 10), vec![0]);
    }

    #[test]
    fn a_stacked_pair_counts_as_one_fixture() {
        // Three bars where two are stacked = two columns, so the chase has two
        // steps, and the stacked pair lights along its whole 2m height at once.
        let mut rig = Rig::uniform(3, 10);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let mut effect = bar_chase(rig.logical_grid());
        let mut frame = Frame::black(30);
        effect.render(&ctx_at(0.0), &mut frame);

        let lit = lit_bars(&frame, 10);
        assert_eq!(lit.len(), 2, "both halves of the stacked fixture light together, got {lit:?}");
    }

    #[test]
    fn size_lights_several_columns_at_once() {
        let mut effect = bar_chase(Rig::uniform(4, 10).logical_grid());
        effect.size = 2;
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(lit_bars(&frame, 10), vec![0, 1]);
    }

    #[test]
    fn direction_reverses_the_travel() {
        let mut effect = bar_chase(Rig::uniform(4, 10).logical_grid());
        effect.direction = Direction::RightToLeft;
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(lit_bars(&frame, 10), vec![3]);
    }
}
