use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::axis::Track;
use crate::direction::Direction;
use crate::effect::Effect;

/// Blocks of lit pixels moving along the rig, index by index.
///
/// For whole *bars* lighting in sequence rather than a block crawling through
/// them, use `bar_chase` — on a ten-bar rig this one spends ten times as long
/// inside each bar as it does stepping between them.
pub struct Chase {
    /// Whether the blocks run along the rig or up every bar at once.
    pub track: Track,
    pub color: Pixel,
    pub background: Pixel,
    /// Pixels advanced per second.
    pub speed: f32,
    /// Length of each block, in pixels.
    pub size: usize,
    /// How many blocks are spaced evenly around the rig. 2 or more gives the
    /// marquee look that one block alone cannot.
    pub count: usize,
    /// Pixels over which a block fades out behind itself. 0 is a hard edge.
    pub tail: f32,
    pub direction: Direction,
    /// How far apart the columns are pushed when running up the bars, in
    /// [0.0, 1.0] of a full travel. 0 makes every bar do the same thing at the
    /// same instant, which reads as one wide bar rather than a rig.
    pub stagger: f32,
    pub intensity: f32,
}

impl Effect for Chase {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        if ctx.total_pixels == 0 {
            return;
        }

        let count = self.count.max(1);
        let size = self.size.max(1) as f32;
        let tail = self.tail.max(0.0);
        let travel = ctx.time_seconds as f32 * self.speed * self.direction.sign();

        for i in 0..frame.len() {
            // Along the rig this is one long track; up the bars it is the
            // column this pixel belongs to, so the same block pattern runs in
            // every bar at once.
            let span = self.track.span(ctx, i);
            let spacing = span / count as f32;
            let head = (travel + self.track.stagger(i, self.stagger) * span).rem_euclid(span);

            // Distance behind the nearest block head, wrapped — blocks are
            // identical, so only the closest one can be lighting this pixel.
            let behind = (head - self.track.step(i)).rem_euclid(spacing);

            let brightness = if behind < size {
                1.0
            } else if tail > 0.0 {
                (1.0 - (behind - size) / tail).max(0.0)
            } else {
                0.0
            };

            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "chase",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "size": self.size,
            "count": self.count,
            "tail": self.tail,
            "direction": self.direction,
            "axis": self.track.axis,
            "stagger": self.stagger,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axis::Axis;

    fn ctx_at(time_seconds: f64, total_pixels: usize) -> RenderContext {
        RenderContext { total_pixels, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn chase() -> Chase {
        Chase {
            track: Track::rig(),
            color: Pixel::new(255, 120, 0, 0),
            background: Pixel::BLACK,
            speed: 10.0,
            size: 2,
            count: 1,
            tail: 0.0,
            direction: Direction::LeftToRight,
            stagger: 0.0,
            intensity: 1.0,
        }
    }

    fn lit_indices(frame: &Frame) -> Vec<usize> {
        (0..frame.len()).filter(|i| frame.get(*i).unwrap().r > 0).collect()
    }

    #[test]
    fn a_block_of_size_pixels_is_lit() {
        let mut effect = chase();
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0, 20), &mut frame);
        assert_eq!(lit_indices(&frame), vec![0, 19], "a 2px block at index 0 wraps onto the last pixel");
    }

    #[test]
    fn the_block_advances_at_speed_pixels_per_second() {
        let mut effect = chase();
        effect.size = 1;
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.5, 20), &mut frame);
        assert_eq!(lit_indices(&frame), vec![5]);
    }

    #[test]
    fn count_spreads_several_blocks_evenly_around_the_rig() {
        let mut effect = chase();
        effect.size = 1;
        effect.count = 4;
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0, 20), &mut frame);
        assert_eq!(lit_indices(&frame), vec![0, 5, 10, 15]);
    }

    #[test]
    fn a_tail_fades_behind_the_block_rather_than_ahead_of_it() {
        let mut effect = chase();
        effect.size = 1;
        effect.tail = 3.0;
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.5, 20), &mut frame);

        // The head sits at 5 and the tail runs back from there; 6 is ahead
        // of the head and must stay dark.
        assert_eq!(frame.get(5).unwrap().r, 255);
        let trailing = frame.get(3).unwrap().r;
        assert!(trailing > 0 && trailing < 255, "expected a fading tail at 3, got {trailing}");
        assert!(frame.get(2).unwrap().r < trailing, "the tail should keep fading with distance");
        assert_eq!(frame.get(6).unwrap().r, 0, "a tail must not lead the head");
    }

    #[test]
    fn direction_reverses_the_travel() {
        let mut effect = chase();
        effect.size = 1;
        effect.direction = Direction::RightToLeft;
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.5, 20), &mut frame);
        assert_eq!(lit_indices(&frame), vec![15]);
    }

    #[test]
    fn unlit_pixels_take_the_background_color() {
        let mut effect = chase();
        effect.background = Pixel::new(0, 0, 30, 0);
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0, 20), &mut frame);
        assert_eq!(*frame.get(10).unwrap(), Pixel::new(0, 0, 30, 0));
    }

    /// Four bars of five pixels each — a stand-in for a real pixel-bar rig.
    fn bars() -> Vec<lighting_core::GridCell> {
        (0..4)
            .flat_map(|column| (0..5).map(move |row| lighting_core::GridCell { column, columns: 4, row, rows: 5 }))
            .collect()
    }

    #[test]
    fn up_the_bars_every_column_carries_its_own_block() {
        // One 2-pixel block per column, its head parked at each column's foot
        // and its body trailing behind — which, wrapped, is the column's tip.
        let mut effect = chase();
        effect.track = Track::new(bars(), Axis::Bar);
        effect.speed = 0.0;
        let mut frame = Frame::black(20);
        effect.render(&RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);

        // Rows 0 and 4 of every column: each block wraps inside its own bar
        // instead of running on into the neighbouring one, which is the whole
        // point of the bar axis.
        assert_eq!(lit_indices(&frame), vec![0, 4, 5, 9, 10, 14, 15, 19]);
    }

    #[test]
    fn stagger_pushes_the_columns_out_of_step() {
        let mut effect = chase();
        effect.track = Track::new(bars(), Axis::Bar);
        effect.speed = 0.0;
        effect.stagger = 1.0;
        let mut frame = Frame::black(20);
        effect.render(&RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);

        let rows: Vec<usize> = lit_indices(&frame).iter().map(|i| i % 5).collect();
        assert!(rows.windows(2).any(|pair| pair[0] != pair[1]), "columns should not all light the same row: {rows:?}");
    }

    #[test]
    fn the_rig_axis_is_untouched_by_the_grid() {
        let mut along_rig = chase();
        along_rig.track = Track::new(bars(), Axis::Rig);
        let mut with_grid = Frame::black(20);
        along_rig.render(&RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut with_grid);

        let mut bare = chase();
        let mut without_grid = Frame::black(20);
        bare.render(&RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut without_grid);

        assert!(with_grid.iter().eq(without_grid.iter()));
    }
}
