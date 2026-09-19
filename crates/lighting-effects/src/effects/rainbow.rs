use lighting_core::Frame;
use serde_json::json;

use crate::color::hsv_to_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;

/// A moving rainbow across the rig (docs section 14).
pub struct Rainbow {
    /// How fast the rainbow scrolls, in cycles per second.
    pub speed: f32,
    /// How many full color-wheel repeats span the rig.
    pub spread: f32,
    pub intensity: f32,
}

impl Effect for Rainbow {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        for i in 0..frame.len() {
            let hue = ctx.position(i) * self.spread + ctx.time_seconds as f32 * self.speed;
            let _ = frame.set(i, hsv_to_pixel(hue, 1.0, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "rainbow", "speed": self.speed, "spread": self.spread, "intensity": self.intensity })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Pixel;

    #[test]
    fn cycles_across_the_rig_at_time_zero() {
        let mut rainbow = Rainbow { speed: 0.0, spread: 1.0, intensity: 1.0 };
        let mut frame = Frame::black(3);
        let ctx = RenderContext { total_pixels: 3, time_seconds: 0.0, frame_index: 0, seed: 0 };
        rainbow.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 0, 0, 0));
    }
}
