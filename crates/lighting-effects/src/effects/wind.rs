use lighting_core::Frame;
use serde_json::json;
use lighting_core::Pixel;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

fn wrapped_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    d.min(1.0 - d)
}

/// A traveling band whose brightness pulses irregularly, like gusts of wind
/// rather than `wave`'s steady, even sweep.
pub struct Wind {
    pub color: Pixel,
    pub speed: f32,
    pub width: f32,
    /// How strongly gusts vary the brightness, in [0.0, 1.0].
    pub gustiness: f32,
}

impl Effect for Wind {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let band = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0);
        let gust = value_noise_1d(ctx.seed, 0, ctx.time_seconds as f32 * 0.4);
        let gust_factor = 1.0 - self.gustiness + self.gustiness * gust;

        for i in 0..frame.len() {
            let distance = wrapped_distance(ctx.position(i), band);
            let base = (1.0 - distance / self.width).max(0.0);
            let _ = frame.set(i, scale_pixel(self.color, base * gust_factor));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "wind", "color": self.color, "speed": self.speed, "width": self.width, "gustiness": self.gustiness })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut wind = Wind { color: Pixel::new(220, 230, 210, 0), speed: 0.4, width: 0.3, gustiness: 0.6 };
        let ctx = RenderContext { total_pixels: 30, time_seconds: 2.2, frame_index: 0, seed: 6 };
        let mut frame_a = Frame::black(30);
        wind.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(30);
        wind.render(&ctx, &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn gustiness_varies_brightness_over_time() {
        let mut wind = Wind { color: Pixel::new(220, 230, 210, 0), speed: 0.0, width: 5.0, gustiness: 1.0 };
        let mut frame_a = Frame::black(10);
        wind.render(&RenderContext { total_pixels: 10, time_seconds: 0.0, frame_index: 0, seed: 6 }, &mut frame_a);
        let mut frame_b = Frame::black(10);
        wind.render(&RenderContext { total_pixels: 10, time_seconds: 5.0, frame_index: 0, seed: 6 }, &mut frame_b);
        assert_ne!(frame_a.get(0), frame_b.get(0));
    }
}
