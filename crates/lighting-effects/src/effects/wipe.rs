use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;

/// A hard-edged reveal that sweeps across the rig and loops (docs section 14, 23).
pub struct Wipe {
    pub color: Pixel,
    pub background: Pixel,
    pub speed: f32,
    pub direction: Direction,
}

impl Effect for Wipe {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let threshold = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0);
        for i in 0..frame.len() {
            let position = match self.direction {
                Direction::LeftToRight => ctx.position(i),
                Direction::RightToLeft => 1.0 - ctx.position(i),
            };
            let color = if position <= threshold { self.color } else { self.background };
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "wipe", "color": self.color, "background": self.background, "speed": self.speed, "direction": self.direction })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_revealed_at_time_zero() {
        let mut wipe = Wipe { color: Pixel::new(255, 255, 255, 255), background: Pixel::BLACK, speed: 1.0, direction: Direction::LeftToRight };
        let mut frame = Frame::black(4);
        let ctx = RenderContext { total_pixels: 4, time_seconds: 0.0, frame_index: 0, seed: 0 };
        wipe.render(&ctx, &mut frame);
        assert_eq!(*frame.get(3).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn leading_pixel_revealed_partway_through_the_loop() {
        let mut wipe = Wipe { color: Pixel::new(255, 255, 255, 255), background: Pixel::BLACK, speed: 1.0, direction: Direction::LeftToRight };
        let mut frame = Frame::black(4);
        let ctx = RenderContext { total_pixels: 4, time_seconds: 0.5, frame_index: 0, seed: 0 };
        wipe.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 255, 255, 255));
    }
}
