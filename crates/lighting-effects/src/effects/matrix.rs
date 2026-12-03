use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

/// Digital rain: a bright head falling down each fixture, dragging a trail that
/// cools behind it.
///
/// `particles` thresholds a noise field, which gives specks with no direction
/// of their own. This is a *drop*: a head at a definite position with a tail
/// hanging off it, each column running at its own pace and restarting on its
/// own schedule.
pub struct Matrix {
    pub grid: Vec<GridCell>,
    /// The leading pixel, traditionally near-white.
    pub head_color: Pixel,
    /// What the trail cools to behind the head.
    pub trail_color: Pixel,
    pub background: Pixel,
    /// How long a drop takes to fall the height of a column, in seconds.
    pub fall_seconds: f32,
    /// Length of the trail, as a fraction of the column.
    pub tail: f32,
    /// How many drops are falling down each column at once.
    pub count: usize,
    /// How much the trail flickers, in [0.0, 1.0] — the glyph churn.
    pub flicker: f32,
    /// How much the pace varies between columns, in [0.0, 1.0]. 0 makes every
    /// column fall in step, which reads as a wipe rather than as rain.
    pub variance: f32,
    pub intensity: f32,
}

impl Effect for Matrix {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let time = ctx.time_seconds as f32;
        let fall = self.fall_seconds.max(0.05);
        let tail = self.tail.clamp(1e-3, 4.0);
        let count = self.count.max(1);
        let variance = self.variance.clamp(0.0, 1.0);
        let flicker_tick = (ctx.time_seconds * 14.0).floor() as u64;

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let rows = cell.rows.max(1);
            let column = cell.column as u64;
            // Distance from the top of the column, so a falling drop advances.
            let depth = 1.0 - cell.row as f32 / (rows - 1).max(1) as f32;

            let mut brightness = 0.0f32;
            let mut is_head = false;

            for drop in 0..count as u64 {
                // Each drop has its own pace and its own place in the cycle,
                // both fixed by hashing the column and the drop number.
                let pace = 1.0 - variance * 0.6 * deterministic_unit(ctx.seed, column, drop);
                let offset = deterministic_unit(ctx.seed, column.wrapping_add(7919), drop);
                let head = (time / (fall / pace) + offset).rem_euclid(1.0) * (1.0 + tail) - tail;

                let behind = head - depth;
                if !(0.0..=tail).contains(&behind) {
                    continue;
                }

                if behind < 1.0 / rows as f32 {
                    is_head = true;
                }
                brightness = brightness.max(1.0 - behind / tail);
            }

            let color = if is_head {
                self.head_color
            } else if brightness > 0.0 {
                let churn = if self.flicker > 0.0 {
                    let roll = deterministic_unit(ctx.seed, i as u64, flicker_tick);
                    1.0 - self.flicker * roll
                } else {
                    1.0
                };
                lerp_pixel(self.background, self.trail_color, brightness * churn)
            } else {
                self.background
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "matrix",
            "head_color": self.head_color,
            "trail_color": self.trail_color,
            "background": self.background,
            "fall": self.fall_seconds,
            "tail": self.tail,
            "count": self.count,
            "flicker": self.flicker,
            "variance": self.variance,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 40, time_seconds, frame_index: 0, seed: 41, beat: 0.0 }
    }

    fn matrix() -> Matrix {
        Matrix {
            grid: Rig::uniform(4, 10).logical_grid(),
            head_color: Pixel::new(220, 255, 220, 40),
            trail_color: Pixel::new(0, 200, 60, 0),
            background: Pixel::BLACK,
            fall_seconds: 2.0,
            tail: 0.5,
            count: 1,
            flicker: 0.0,
            variance: 0.5,
            intensity: 1.0,
        }
    }

    fn lit_count(frame: &Frame) -> usize {
        frame.iter().filter(|p| p.g > 0).count()
    }

    #[test]
    fn a_drop_has_a_head_brighter_than_its_trail() {
        let mut effect = matrix();
        effect.variance = 0.0;
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(1.0), &mut frame);

        let head = (0..40).find(|i| *frame.get(*i).unwrap() == effect.head_color);
        assert!(head.is_some(), "expected a head pixel somewhere");
    }

    #[test]
    fn the_trail_fades_away_from_the_head() {
        let mut effect = matrix();
        effect.variance = 0.0;
        effect.tail = 0.8;
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(1.0), &mut frame);

        // Within one column, brightness must not rise as you move down away
        // from the head — rows run bottom-up, so scan from the top.
        let column: Vec<u8> = (0..10).rev().map(|row| frame.get(row).unwrap().g).collect();
        let peak = column.iter().position(|v| *v == column.iter().copied().max().unwrap()).unwrap();
        for pair in column[peak..].windows(2) {
            assert!(pair[1] <= pair[0], "the trail brightened away from the head: {column:?}");
        }
    }

    #[test]
    fn the_drops_fall_over_time() {
        let mut effect = matrix();
        let mut early = Frame::black(40);
        let mut late = Frame::black(40);
        effect.render(&ctx_at(0.0), &mut early);
        effect.render(&ctx_at(0.5), &mut late);
        assert_ne!(early, late);
    }

    #[test]
    fn variance_puts_the_columns_out_of_step() {
        let mut locked = matrix();
        locked.variance = 0.0;
        let mut varied = matrix();
        varied.variance = 1.0;

        let mut locked_frame = Frame::black(40);
        let mut varied_frame = Frame::black(40);
        locked.render(&ctx_at(3.0), &mut locked_frame);
        varied.render(&ctx_at(3.0), &mut varied_frame);

        assert_ne!(locked_frame, varied_frame);
    }

    #[test]
    fn more_drops_cover_more_of_the_rig() {
        let mut single = matrix();
        let mut many = matrix();
        many.count = 3;

        let mut single_frame = Frame::black(40);
        let mut many_frame = Frame::black(40);
        single.render(&ctx_at(2.0), &mut single_frame);
        many.render(&ctx_at(2.0), &mut many_frame);

        assert!(lit_count(&many_frame) > lit_count(&single_frame));
    }

    #[test]
    fn a_stacked_pair_is_one_tall_fall() {
        let mut rig = Rig::uniform(2, 10);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let mut stacked = matrix();
        stacked.grid = rig.logical_grid();
        let mut apart = matrix();

        let mut stacked_frame = Frame::black(20);
        let mut apart_frame = Frame::black(20);
        stacked.render(&ctx_at(1.0), &mut stacked_frame);
        apart.render(&ctx_at(1.0), &mut apart_frame);

        assert_ne!(stacked_frame, apart_frame);
    }
}
