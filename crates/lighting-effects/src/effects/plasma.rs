use lighting_core::Frame;
use serde_json::json;

use crate::color::hsv_to_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// An organic, psychedelic color field made of two overlapping noise layers
/// scrolling at different rates — classic "plasma" demo-scene effect.
pub struct Plasma {
    pub speed: f32,
    pub scale: f32,
    pub intensity: f32,
}

impl Effect for Plasma {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let t = ctx.time_seconds as f32 * self.speed;
        for i in 0..frame.len() {
            let pos = ctx.position(i) * self.scale;
            let a = value_noise_1d(ctx.seed, 0, pos * 3.0 + t);
            let b = value_noise_1d(ctx.seed, 1, pos * 5.0 - t * 1.3);
            let hue = (a + b) / 2.0;
            let _ = frame.set(i, hsv_to_pixel(hue, 1.0, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "plasma", "speed": self.speed, "scale": self.scale, "intensity": self.intensity })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut plasma = Plasma { speed: 0.5, scale: 3.0, intensity: 1.0 };
        let ctx = RenderContext { total_pixels: 20, time_seconds: 2.5, frame_index: 0, seed: 9 };
        let mut frame_a = Frame::black(20);
        plasma.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(20);
        plasma.render(&ctx, &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn neighboring_pixels_are_not_identical() {
        let mut plasma = Plasma { speed: 0.5, scale: 3.0, intensity: 1.0 };
        let mut frame = Frame::black(20);
        let ctx = RenderContext { total_pixels: 20, time_seconds: 1.0, frame_index: 0, seed: 9 };
        plasma.render(&ctx, &mut frame);
        let all_same = (0..frame.len()).all(|i| frame.get(i) == frame.get(0));
        assert!(!all_same);
    }
}
