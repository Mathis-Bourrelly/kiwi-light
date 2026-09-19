use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

/// Sparkle updates use their own tick rate rather than every render frame,
/// so sparkles don't flicker at 60 FPS.
const TICKS_PER_SECOND: f64 = 20.0;

pub struct Sparkle {
    pub color: Pixel,
    /// Fraction of pixels lit at any instant, in [0.0, 1.0].
    pub density: f32,
}

impl Effect for Sparkle {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let tick = (ctx.time_seconds * TICKS_PER_SECOND).floor() as u64;

        for i in 0..frame.len() {
            let roll = deterministic_unit(ctx.seed, i as u64, tick);
            let color = if roll < self.density {
                scale_pixel(self.color, deterministic_unit(ctx.seed, i as u64, tick.wrapping_add(1)))
            } else {
                Pixel::BLACK
            };
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "sparkle", "color": self.color, "density": self.density })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut sparkle = Sparkle { color: Pixel::new(255, 255, 255, 255), density: 0.3 };
        let ctx = RenderContext { total_pixels: 60, time_seconds: 1.23, frame_index: 0, seed: 42 };

        let mut frame_a = Frame::black(60);
        sparkle.render(&ctx, &mut frame_a);

        let mut frame_b = Frame::black(60);
        sparkle.render(&ctx, &mut frame_b);

        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn different_seeds_give_different_patterns() {
        let mut sparkle = Sparkle { color: Pixel::new(255, 255, 255, 255), density: 0.5 };

        let mut frame_a = Frame::black(60);
        sparkle.render(&RenderContext { total_pixels: 60, time_seconds: 1.23, frame_index: 0, seed: 1 }, &mut frame_a);

        let mut frame_b = Frame::black(60);
        sparkle.render(&RenderContext { total_pixels: 60, time_seconds: 1.23, frame_index: 0, seed: 2 }, &mut frame_b);

        assert_ne!(frame_a, frame_b);
    }
}
