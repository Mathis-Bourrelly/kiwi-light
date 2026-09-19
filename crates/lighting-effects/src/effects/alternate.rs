use lighting_core::Frame;
use serde_json::json;

use crate::context::RenderContext;
use crate::effect::Effect;
use lighting_core::Pixel;

/// Two colors on alternating groups of pixels, swapping which group shows
/// which color at a fixed rate (docs section 14).
pub struct Alternate {
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// Swaps per second.
    pub speed: f32,
    pub group_size: usize,
}

impl Effect for Alternate {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let group_size = self.group_size.max(1);
        let phase = (ctx.time_seconds as f32 * self.speed).floor() as i64;

        for i in 0..frame.len() {
            let group = (i / group_size) as i64;
            let show_a = (group + phase).rem_euclid(2) == 0;
            let color = if show_a { self.color_a } else { self.color_b };
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "alternate", "color_a": self.color_a, "color_b": self.color_b, "speed": self.speed, "group_size": self.group_size })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_groups_differ_at_time_zero() {
        let mut effect = Alternate { color_a: Pixel::new(255, 0, 0, 0), color_b: Pixel::new(0, 0, 255, 0), speed: 1.0, group_size: 2 };
        let mut frame = Frame::black(4);
        let ctx = RenderContext { total_pixels: 4, time_seconds: 0.0, frame_index: 0, seed: 0 };
        effect.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 0, 0, 0));
        assert_eq!(*frame.get(2).unwrap(), Pixel::new(0, 0, 255, 0));
    }

    #[test]
    fn groups_swap_after_one_second() {
        let mut effect = Alternate { color_a: Pixel::new(255, 0, 0, 0), color_b: Pixel::new(0, 0, 255, 0), speed: 1.0, group_size: 2 };
        let mut frame = Frame::black(4);
        let ctx = RenderContext { total_pixels: 4, time_seconds: 1.0, frame_index: 0, seed: 0 };
        effect.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 255, 0));
    }
}
