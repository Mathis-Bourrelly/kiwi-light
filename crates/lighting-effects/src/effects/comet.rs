use lighting_core::Frame;
use serde_json::json;

use crate::color::lerp_pixel;
use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;
use lighting_core::Pixel;

/// A bright head with an exponentially decaying trailing tail — like `chase`
/// but smooth instead of a hard-edged block (docs section 14).
pub struct Comet {
    pub color: Pixel,
    pub background: Pixel,
    pub speed: f32,
    /// Length of the fading tail, as a fraction of the rig, in (0.0, 1.0].
    pub tail: f32,
    pub direction: Direction,
}

impl Effect for Comet {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let head = (ctx.time_seconds as f32 * self.speed * self.direction.sign()).rem_euclid(1.0);
        let tail = self.tail.max(0.0001);

        for i in 0..frame.len() {
            let position = ctx.position(i);
            let behind = (head - position).rem_euclid(1.0);
            let brightness = (-behind / tail).exp();
            let _ = frame.set(i, lerp_pixel(self.background, self.color, brightness));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "comet",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "tail": self.tail,
            "direction": self.direction,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_is_fully_lit() {
        let mut comet = Comet { color: Pixel::new(255, 200, 0, 0), background: Pixel::BLACK, speed: 1.0, tail: 0.2, direction: Direction::LeftToRight };
        let mut frame = Frame::black(11);
        let ctx = RenderContext { total_pixels: 11, time_seconds: 0.0, frame_index: 0, seed: 0 };
        comet.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 200, 0, 0));
    }

    #[test]
    fn tail_fades_going_backward() {
        let mut comet = Comet { color: Pixel::new(255, 200, 0, 0), background: Pixel::BLACK, speed: 1.0, tail: 0.2, direction: Direction::LeftToRight };
        let mut frame = Frame::black(11);
        let ctx = RenderContext { total_pixels: 11, time_seconds: 0.3, frame_index: 0, seed: 0 };
        comet.render(&ctx, &mut frame);
        let head_idx = 3; // position ~0.3
        let far_idx = 8;
        assert!(frame.get(head_idx).unwrap().r > frame.get(far_idx).unwrap().r);
    }
}
