use lighting_core::Frame;
use serde_json::json;

use crate::color::{palette, scale_pixel};
use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;
use crate::noise::value_noise_1d;
use lighting_core::Pixel;

const AUTUMN_PALETTE: [(f32, Pixel); 4] = [
    (0.0, Pixel { r: 120, g: 60, b: 10, w: 0 }),
    (0.4, Pixel { r: 200, g: 90, b: 20, w: 0 }),
    (0.7, Pixel { r: 230, g: 150, b: 30, w: 0 }),
    (1.0, Pixel { r: 250, g: 210, b: 90, w: 0 }),
];

/// Sparse warm-colored particles drifting across the whole rig, like leaves
/// blowing in the wind — horizontal drift, unlike `embers`' per-bar rise.
pub struct Leaves {
    /// Roughly the fraction of pixels lit at any instant, in [0.0, 1.0].
    pub density: f32,
    pub speed: f32,
    pub direction: Direction,
}

impl Effect for Leaves {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let threshold = 1.0 - self.density.clamp(0.0, 1.0);

        for i in 0..frame.len() {
            let pos = ctx.position(i) * 6.0;
            let drift = ctx.time_seconds as f32 * self.speed * self.direction.sign();
            let n = value_noise_1d(ctx.seed, 0, pos + drift);

            let color = if n > threshold {
                let brightness = (n - threshold) / (1.0 - threshold).max(0.0001);
                let hue_pick = value_noise_1d(ctx.seed, 1, pos + drift * 0.5);
                scale_pixel(palette(&AUTUMN_PALETTE, hue_pick), brightness)
            } else {
                Pixel::BLACK
            };
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "leaves", "density": self.density, "speed": self.speed, "direction": self.direction })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut leaves = Leaves { density: 0.15, speed: 1.0, direction: Direction::LeftToRight };
        let ctx = RenderContext { total_pixels: 40, time_seconds: 1.3, frame_index: 0, seed: 12 };
        let mut frame_a = Frame::black(40);
        leaves.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(40);
        leaves.render(&ctx, &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn mostly_dark_at_low_density() {
        let mut leaves = Leaves { density: 0.05, speed: 1.0, direction: Direction::LeftToRight };
        let mut frame = Frame::black(200);
        let ctx = RenderContext { total_pixels: 200, time_seconds: 0.0, frame_index: 0, seed: 12 };
        leaves.render(&ctx, &mut frame);
        let lit = frame.iter().filter(|p| **p != Pixel::BLACK).count();
        assert!(lit < frame.len() / 2);
    }
}
