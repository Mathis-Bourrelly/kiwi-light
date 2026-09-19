use lighting_core::Frame;
use serde_json::json;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use lighting_core::Pixel;

/// A ring that starts at both edges and converges on the center, then loops
/// (docs section 14) — the mirror image of `center_out`.
pub struct OutsideIn {
    pub color: Pixel,
    pub speed: f32,
    pub width: f32,
}

impl Effect for OutsideIn {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let phase = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0);
        let target = 1.0 - phase;
        for i in 0..frame.len() {
            let distance_from_center = (ctx.position(i) - 0.5).abs() * 2.0;
            let distance = (distance_from_center - target).abs();
            let brightness = (1.0 - distance / self.width).max(0.0);
            let _ = frame.set(i, scale_pixel(self.color, brightness));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "outside_in", "color": self.color, "speed": self.speed, "width": self.width })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_lit_at_time_zero() {
        let mut effect = OutsideIn { color: Pixel::new(255, 255, 255, 255), speed: 1.0, width: 0.1 };
        let mut frame = Frame::black(11);
        let ctx = RenderContext { total_pixels: 11, time_seconds: 0.0, frame_index: 0, seed: 0 };
        effect.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 255, 255, 255));
        assert_eq!(*frame.get(5).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn center_is_brighter_than_edges_near_the_end_of_the_loop() {
        let mut effect = OutsideIn { color: Pixel::new(255, 255, 255, 255), speed: 1.0, width: 0.1 };
        let mut frame = Frame::black(11);
        let ctx = RenderContext { total_pixels: 11, time_seconds: 0.999, frame_index: 0, seed: 0 };
        effect.render(&ctx, &mut frame);
        assert!(frame.get(5).unwrap().r > frame.get(0).unwrap().r);
    }
}
