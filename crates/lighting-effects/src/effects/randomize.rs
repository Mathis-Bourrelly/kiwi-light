use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

/// Fully random per-pixel colors, deterministically reshuffled at a fixed
/// tick rate rather than every render frame (docs section 14, section 20).
pub struct Randomize {
    /// How many times per second the colors reshuffle.
    pub speed: f32,
}

impl Effect for Randomize {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let tick = (ctx.time_seconds * self.speed as f64).floor() as u64;
        for i in 0..frame.len() {
            let r = (deterministic_unit(ctx.seed, i as u64, tick) * 255.0) as u8;
            let g = (deterministic_unit(ctx.seed, i as u64 + 1_000_000, tick) * 255.0) as u8;
            let b = (deterministic_unit(ctx.seed, i as u64 + 2_000_000, tick) * 255.0) as u8;
            let _ = frame.set(i, Pixel::new(r, g, b, 0));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "random", "speed": self.speed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 10, time_seconds, frame_index: 0, seed: 7 }
    }

    #[test]
    fn same_tick_is_reproducible() {
        let mut effect = Randomize { speed: 2.0 };
        let mut frame_a = Frame::black(10);
        effect.render(&ctx_at(1.0), &mut frame_a);
        let mut frame_b = Frame::black(10);
        effect.render(&ctx_at(1.0), &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn different_ticks_usually_differ() {
        let mut effect = Randomize { speed: 2.0 };
        let mut frame_a = Frame::black(10);
        effect.render(&ctx_at(0.0), &mut frame_a);
        let mut frame_b = Frame::black(10);
        effect.render(&ctx_at(10.0), &mut frame_b);
        assert_ne!(frame_a, frame_b);
    }
}
