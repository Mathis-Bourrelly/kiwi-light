use lighting_core::Frame;
use serde_json::json;
use lighting_core::Pixel;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

const GLOW: Pixel = Pixel { r: 255, g: 110, b: 20, w: 10 };

/// Sparse glowing embers drifting upward through a dark background — reuses
/// fire's "rising noise" trick, but thresholded sparse instead of a dense flame.
pub struct Embers {
    pub pixels_per_bar: usize,
    /// Roughly the fraction of pixels lit at any instant, in [0.0, 1.0].
    pub density: f32,
    pub speed: f32,
}

impl Effect for Embers {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        if self.pixels_per_bar == 0 {
            return;
        }

        let threshold = 1.0 - self.density.clamp(0.0, 1.0);

        for i in 0..frame.len() {
            let bar_index = (i / self.pixels_per_bar) as u64;
            let local_index = i % self.pixels_per_bar;
            let local = if self.pixels_per_bar <= 1 { 0.0 } else { local_index as f32 / (self.pixels_per_bar - 1) as f32 };

            let noise_x = local * 8.0 - ctx.time_seconds as f32 * self.speed;
            let n = value_noise_1d(ctx.seed, bar_index, noise_x);

            let color = if n > threshold {
                let brightness = (n - threshold) / (1.0 - threshold).max(0.0001);
                scale_pixel(GLOW, brightness)
            } else {
                Pixel::BLACK
            };
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "embers", "density": self.density, "speed": self.speed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut embers = Embers { pixels_per_bar: 20, density: 0.15, speed: 1.0 };
        let ctx = RenderContext { total_pixels: 40, time_seconds: 1.5, frame_index: 0, seed: 21 };
        let mut frame_a = Frame::black(40);
        embers.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(40);
        embers.render(&ctx, &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn mostly_dark_at_low_density() {
        let mut embers = Embers { pixels_per_bar: 20, density: 0.05, speed: 1.0 };
        let mut frame = Frame::black(200);
        let ctx = RenderContext { total_pixels: 200, time_seconds: 0.0, frame_index: 0, seed: 21 };
        embers.render(&ctx, &mut frame);
        let lit = frame.iter().filter(|p| **p != Pixel::BLACK).count();
        assert!(lit < frame.len() / 2, "expected embers to be sparse, got {lit} lit out of {}", frame.len());
    }
}
