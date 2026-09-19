use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;

/// A discrete block of lit pixels moving along the rig, index by index.
pub struct Chase {
    pub color: Pixel,
    pub background: Pixel,
    /// Pixels advanced per second.
    pub speed: f32,
    pub size: usize,
    pub direction: Direction,
}

impl Effect for Chase {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let total = ctx.total_pixels as f64;
        if total == 0.0 {
            return;
        }
        let head = (ctx.time_seconds * self.speed as f64 * self.direction.sign() as f64).rem_euclid(total) as i64;
        let total = ctx.total_pixels as i64;

        for i in 0..frame.len() {
            let i = i as i64;
            let forward = (i - head).rem_euclid(total);
            let backward = (head - i).rem_euclid(total);
            let distance = forward.min(backward);
            let color = if distance < self.size as i64 { self.color } else { self.background };
            let _ = frame.set(i as usize, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "chase",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "size": self.size,
            "direction": self.direction,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_block_at_head_position() {
        let mut chase = Chase {
            color: Pixel::new(255, 0, 0, 0),
            background: Pixel::BLACK,
            speed: 1.0,
            size: 2,
            direction: Direction::LeftToRight,
        };
        let mut frame = Frame::black(10);
        let ctx = RenderContext { total_pixels: 10, time_seconds: 3.0, frame_index: 0, seed: 0 };
        chase.render(&ctx, &mut frame);

        assert_eq!(*frame.get(3).unwrap(), Pixel::new(255, 0, 0, 0));
        assert_eq!(*frame.get(2).unwrap(), Pixel::new(255, 0, 0, 0));
        assert_eq!(*frame.get(6).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn wraps_around_the_rig() {
        let mut chase = Chase {
            color: Pixel::new(255, 0, 0, 0),
            background: Pixel::BLACK,
            speed: 1.0,
            size: 2,
            direction: Direction::LeftToRight,
        };
        let mut frame = Frame::black(10);
        let ctx = RenderContext { total_pixels: 10, time_seconds: 0.0, frame_index: 0, seed: 0 };
        chase.render(&ctx, &mut frame);

        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 0, 0, 0));
        assert_eq!(*frame.get(9).unwrap(), Pixel::new(255, 0, 0, 0));
    }
}
