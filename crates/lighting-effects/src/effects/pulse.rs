use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{fill, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

pub struct Pulse {
    pub color: Pixel,
    /// Cycles per second.
    pub speed: f32,
}

impl Effect for Pulse {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let phase = ctx.time_seconds as f32 * self.speed * std::f32::consts::TAU;
        let intensity = phase.sin() * 0.5 + 0.5;
        fill(frame, scale_pixel(self.color, intensity));
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "pulse", "color": self.color, "speed": self.speed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_half_intensity() {
        let mut pulse = Pulse { color: Pixel::new(200, 0, 0, 0), speed: 1.0 };
        let mut frame = Frame::black(1);
        let ctx = RenderContext { total_pixels: 1, time_seconds: 0.0, frame_index: 0, seed: 0 };
        pulse.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(100, 0, 0, 0));
    }

    #[test]
    fn reaches_full_intensity_at_quarter_cycle() {
        let mut pulse = Pulse { color: Pixel::new(200, 0, 0, 0), speed: 1.0 };
        let mut frame = Frame::black(1);
        let ctx = RenderContext { total_pixels: 1, time_seconds: 0.25, frame_index: 0, seed: 0 };
        pulse.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(200, 0, 0, 0));
    }
}
