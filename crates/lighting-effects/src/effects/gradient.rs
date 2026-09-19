use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::lerp_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;

pub struct Gradient {
    pub start: Pixel,
    pub end: Pixel,
}

impl Effect for Gradient {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        for i in 0..frame.len() {
            let color = lerp_pixel(self.start, self.end, ctx.position(i));
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "gradient", "start": self.start, "end": self.end })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_across_the_rig() {
        let mut gradient = Gradient { start: Pixel::new(0, 0, 0, 0), end: Pixel::new(255, 0, 0, 0) };
        let mut frame = Frame::black(3);
        let ctx = RenderContext { total_pixels: 3, time_seconds: 0.0, frame_index: 0, seed: 0 };
        gradient.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 0, 0));
        assert_eq!(*frame.get(2).unwrap(), Pixel::new(255, 0, 0, 0));
    }
}
