use lighting_core::Frame;
use serde_json::json;

use crate::color::hsv_to_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// Soft drifting curtains of color per bar, restricted to the green-cyan-violet
/// range rather than the full rainbow, for a painterly northern-lights look.
pub struct Aurora {
    pub pixels_per_bar: usize,
    pub speed: f32,
    pub scale: f32,
}

impl Effect for Aurora {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        if self.pixels_per_bar == 0 {
            return;
        }

        for i in 0..frame.len() {
            let bar_index = (i / self.pixels_per_bar) as u64;
            let local_index = i % self.pixels_per_bar;
            let local = if self.pixels_per_bar <= 1 { 0.0 } else { local_index as f32 / (self.pixels_per_bar - 1) as f32 };

            let n = value_noise_1d(ctx.seed, bar_index, local * self.scale + ctx.time_seconds as f32 * self.speed);
            let hue = 0.30 + n * 0.35; // green through cyan into violet
            let value = 0.25 + n * 0.75;
            let _ = frame.set(i, hsv_to_pixel(hue, 0.85, value));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "aurora", "speed": self.speed, "scale": self.scale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut aurora = Aurora { pixels_per_bar: 10, speed: 0.15, scale: 2.0 };
        let ctx = RenderContext { total_pixels: 30, time_seconds: 3.0, frame_index: 0, seed: 11 };
        let mut frame_a = Frame::black(30);
        aurora.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(30);
        aurora.render(&ctx, &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn bars_drift_independently() {
        let mut aurora = Aurora { pixels_per_bar: 10, speed: 0.15, scale: 2.0 };
        let mut frame = Frame::black(30);
        let ctx = RenderContext { total_pixels: 30, time_seconds: 2.0, frame_index: 0, seed: 11 };
        aurora.render(&ctx, &mut frame);
        assert_ne!(frame.get(5), frame.get(25));
    }
}
