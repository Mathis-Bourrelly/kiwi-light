use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;

/// A traveling band of color with a soft falloff tail (docs section 13).
pub struct Wave {
    pub color: Pixel,
    /// Cycles across the full rig per second.
    pub speed: f32,
    /// Width of the fully-lit band, in [0.0, 1.0] of the rig length.
    pub width: f32,
    /// Extra falloff distance beyond `width`, in [0.0, 1.0] of the rig length.
    pub tail: f32,
    pub direction: Direction,
    pub intensity: f32,
}

impl Effect for Wave {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let center = (ctx.time_seconds as f32 * self.speed * self.direction.sign()).rem_euclid(1.0);
        let half_width = self.width / 2.0;

        for i in 0..frame.len() {
            let position = ctx.position(i);
            let raw_distance = (position - center).abs();
            let distance = raw_distance.min(1.0 - raw_distance);

            let brightness = if distance <= half_width {
                1.0
            } else if self.tail > 0.0 {
                (1.0 - (distance - half_width) / self.tail).max(0.0)
            } else {
                0.0
            };

            let color = scale_pixel(self.color, brightness * self.intensity);
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "wave",
            "color": self.color,
            "speed": self.speed,
            "width": self.width,
            "tail": self.tail,
            "direction": self.direction,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_is_fully_lit_at_time_zero() {
        let mut wave = Wave {
            color: Pixel::new(0, 80, 255, 20),
            speed: 1.0,
            width: 0.1,
            tail: 0.2,
            direction: Direction::LeftToRight,
            intensity: 1.0,
        };
        let mut frame = Frame::black(11);
        let ctx = RenderContext { total_pixels: 11, time_seconds: 0.0, frame_index: 0, seed: 0 };
        wave.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 80, 255, 20));
    }

    #[test]
    fn far_pixels_are_dark_when_tail_is_zero() {
        let mut wave = Wave {
            color: Pixel::new(255, 255, 255, 255),
            speed: 1.0,
            width: 0.1,
            tail: 0.0,
            direction: Direction::LeftToRight,
            intensity: 1.0,
        };
        let mut frame = Frame::black(11);
        let ctx = RenderContext { total_pixels: 11, time_seconds: 0.0, frame_index: 0, seed: 0 };
        wave.render(&ctx, &mut frame);
        assert_eq!(*frame.get(5).unwrap(), Pixel::BLACK);
    }
}
