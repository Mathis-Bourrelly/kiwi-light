use lighting_core::Frame;
use serde_json::json;

use crate::color::{fill, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use lighting_core::Pixel;

/// A slow, eased breathing intensity — smoother and more organic than `pulse`'s
/// pure sine wave (docs section 14).
pub struct Breath {
    pub color: Pixel,
    /// Full in-and-out breaths per second.
    pub speed: f32,
}

impl Effect for Breath {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let phase = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0);
        let triangle = 1.0 - (2.0 * phase - 1.0).abs();
        let eased = triangle * triangle * (3.0 - 2.0 * triangle);
        fill(frame, scale_pixel(self.color, eased));
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "breath", "color": self.color, "speed": self.speed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_at_the_start_and_end_of_a_breath() {
        let mut breath = Breath { color: Pixel::new(200, 0, 0, 0), speed: 1.0 };
        let mut frame = Frame::black(2);
        let ctx = RenderContext { total_pixels: 2, time_seconds: 0.0, frame_index: 0, seed: 0 };
        breath.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn fully_lit_at_the_peak() {
        let mut breath = Breath { color: Pixel::new(200, 0, 0, 0), speed: 1.0 };
        let mut frame = Frame::black(2);
        let ctx = RenderContext { total_pixels: 2, time_seconds: 0.5, frame_index: 0, seed: 0 };
        breath.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(200, 0, 0, 0));
    }
}
