use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::axis::Track;
use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;

/// A bright head with an exponentially decaying trail — `chase` with a smooth
/// falloff instead of a hard block (docs section 14).
pub struct Comet {
    /// Whether the comets run along the rig or fall down every bar at once.
    pub track: Track,
    pub color: Pixel,
    pub background: Pixel,
    pub speed: f32,
    /// Length of the fading tail, as a fraction of the rig.
    pub tail: f32,
    /// How many comets are spaced evenly around the rig.
    pub count: usize,
    pub direction: Direction,
    /// How far apart the columns are pushed when running up the bars, in
    /// [0.0, 1.0] of a full travel — what turns one rank of identical comets
    /// into a shower.
    pub stagger: f32,
    pub intensity: f32,
}

impl Effect for Comet {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let count = self.count.max(1);
        let spacing = 1.0 / count as f32;
        let head = (ctx.time_seconds as f32 * self.speed * self.direction.sign()).rem_euclid(1.0);
        let tail = self.tail.max(1e-4);

        for i in 0..frame.len() {
            // Only the nearest comet ahead of this pixel can be lighting it,
            // so wrap the distance within one comet's spacing.
            let position = self.track.position(ctx, i);
            let head = (head + self.track.stagger(i, self.stagger)).rem_euclid(1.0);
            let behind = (head - position).rem_euclid(spacing);
            let brightness = (-behind / tail).exp();
            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "comet",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "tail": self.tail,
            "count": self.count,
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

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 21, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn comet() -> Comet {
        Comet {
            track: Track::rig(),
            stagger: 0.0,
            color: Pixel::new(255, 200, 0, 0),
            background: Pixel::BLACK,
            speed: 0.5,
            tail: 0.2,
            count: 1,
            direction: Direction::LeftToRight,
            intensity: 1.0,
        }
    }

    #[test]
    fn the_head_is_the_brightest_point() {
        let mut effect = comet();
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(1.0), &mut frame);
        let brightest = (0..21).max_by_key(|i| frame.get(*i).unwrap().r).unwrap();
        assert_eq!(brightest, 10);
    }

    #[test]
    fn brightness_falls_off_behind_the_head() {
        let mut effect = comet();
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(1.0), &mut frame);
        let head = frame.get(10).unwrap().r;
        let near = frame.get(9).unwrap().r;
        let far = frame.get(6).unwrap().r;
        assert!(head > near && near > far, "expected a decaying trail, got {head}/{near}/{far}");
    }

    #[test]
    fn count_puts_several_comets_on_the_rig() {
        let mut effect = comet();
        effect.count = 2;
        effect.tail = 0.05;
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(0.0), &mut frame);
        // A second head sits half a rig behind the first.
        assert!(frame.get(10).unwrap().r > 200, "second comet should be lit at the midpoint");
    }

    #[test]
    fn the_tail_settles_onto_the_background() {
        let mut effect = comet();
        effect.background = Pixel::new(0, 0, 25, 0);
        effect.tail = 0.02;
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(10).unwrap(), Pixel::new(0, 0, 25, 0));
    }

    /// Four bars of five pixels each — a stand-in for a real pixel-bar rig.
    fn bars() -> Vec<lighting_core::GridCell> {
        (0..4)
            .flat_map(|column| (0..5).map(move |row| lighting_core::GridCell { column, columns: 4, row, rows: 5 }))
            .collect()
    }

    #[test]
    fn up_the_bars_each_column_gets_its_own_comet() {
        let mut effect = comet();
        effect.track = Track::new(bars(), Axis::Bar);
        effect.speed = 0.0;
        effect.tail = 0.1;
        let mut frame = Frame::black(20);
        effect.render(&RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);

        // Every column's foot holds a head, not just the first pixel of the rig.
        for column in 0..4 {
            let head = *frame.get(column * 5).unwrap();
            assert!(head.r > 200, "column {column} should carry a comet head, got {head:?}");
        }
    }

    #[test]
    fn stagger_spreads_the_shower_across_the_columns() {
        let mut effect = comet();
        effect.track = Track::new(bars(), Axis::Bar);
        effect.speed = 0.0;
        effect.tail = 0.1;
        effect.stagger = 1.0;
        let mut frame = Frame::black(20);
        effect.render(&RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);

        let heads: Vec<usize> = (0..4)
            .map(|column| (0..5).max_by_key(|row| frame.get(column * 5 + row).unwrap().r).unwrap())
            .collect();
        assert!(heads.windows(2).any(|pair| pair[0] != pair[1]), "heads should sit at different heights: {heads:?}");
    }
}
