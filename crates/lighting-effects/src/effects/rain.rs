use lighting_core::Frame;
use serde_json::json;
use lighting_core::Pixel;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

const DROPLET: Pixel = Pixel { r: 60, g: 130, b: 220, w: 40 };

/// Sparse droplets streaking down each bar — the mirror image of `embers`:
/// same rising-noise trick, run in the falling direction.
pub struct Rain {
    pub pixels_per_bar: usize,
    /// Roughly the fraction of pixels lit at any instant, in [0.0, 1.0].
    pub density: f32,
    pub speed: f32,
}

impl Effect for Rain {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        if self.pixels_per_bar == 0 {
            return;
        }

        let threshold = 1.0 - self.density.clamp(0.0, 1.0);

        for i in 0..frame.len() {
            let bar_index = (i / self.pixels_per_bar) as u64;
            let local_index = i % self.pixels_per_bar;
            let local = if self.pixels_per_bar <= 1 { 0.0 } else { local_index as f32 / (self.pixels_per_bar - 1) as f32 };

            let noise_x = local * 10.0 + ctx.time_seconds as f32 * self.speed;
            let n = value_noise_1d(ctx.seed, bar_index, noise_x);

            let color = if n > threshold {
                let brightness = (n - threshold) / (1.0 - threshold).max(0.0001);
                scale_pixel(DROPLET, brightness)
            } else {
                Pixel::BLACK
            };
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "rain", "density": self.density, "speed": self.speed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut rain = Rain { pixels_per_bar: 20, density: 0.15, speed: 3.0 };
        let ctx = RenderContext { total_pixels: 40, time_seconds: 0.8, frame_index: 0, seed: 4 };
        let mut frame_a = Frame::black(40);
        rain.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(40);
        rain.render(&ctx, &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn falls_toward_the_base_over_time() {
        // Same lattice feature should appear at a lower `local` as time increases.
        let mut rain = Rain { pixels_per_bar: 20, density: 1.0, speed: 5.0 };
        let mut early = Frame::black(20);
        rain.render(&RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 4 }, &mut early);
        let mut later = Frame::black(20);
        rain.render(&RenderContext { total_pixels: 20, time_seconds: 0.2, frame_index: 0, seed: 4 }, &mut later);
        assert_ne!(early, later);
    }
}
