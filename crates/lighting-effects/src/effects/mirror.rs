use lighting_core::Frame;
use serde_json::json;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use lighting_core::Pixel;

/// Two bands, reflected across the rig's center, always moving in sync but in
/// opposite directions — crossing paths at the middle (docs section 14).
pub struct Mirror {
    pub color: Pixel,
    pub speed: f32,
    pub width: f32,
}

fn wrapped_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    d.min(1.0 - d)
}

impl Effect for Mirror {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let band_a = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0);
        let band_b = 1.0 - band_a;

        for i in 0..frame.len() {
            let position = ctx.position(i);
            let distance = wrapped_distance(position, band_a).min(wrapped_distance(position, band_b));
            let brightness = (1.0 - distance / self.width).max(0.0);
            let _ = frame.set(i, scale_pixel(self.color, brightness));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "mirror", "color": self.color, "speed": self.speed, "width": self.width })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_are_symmetric_across_the_center() {
        let mut mirror = Mirror { color: Pixel::new(255, 255, 255, 255), speed: 1.0, width: 0.1 };
        let mut frame = Frame::black(11);
        let ctx = RenderContext { total_pixels: 11, time_seconds: 0.2, frame_index: 0, seed: 0 };
        mirror.render(&ctx, &mut frame);
        assert_eq!(frame.get(2), frame.get(8));
    }
}
