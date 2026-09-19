use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::fill;
use crate::context::RenderContext;
use crate::effect::Effect;

pub struct Solid {
    pub color: Pixel,
}

impl Effect for Solid {
    fn render(&mut self, _ctx: &RenderContext, frame: &mut Frame) {
        fill(frame, self.color);
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "solid", "color": self.color })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_frame_with_color() {
        let mut solid = Solid { color: Pixel::new(10, 20, 30, 40) };
        let mut frame = Frame::black(5);
        let ctx = RenderContext { total_pixels: 5, time_seconds: 0.0, frame_index: 0, seed: 0 };
        solid.render(&ctx, &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::new(10, 20, 30, 40)));
    }
}
