use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{fill, lerp_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

pub struct Fade {
    pub from: Pixel,
    pub to: Pixel,
    pub duration_seconds: f64,
}

impl Effect for Fade {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let t = if self.duration_seconds <= 0.0 {
            1.0
        } else {
            (ctx.time_seconds / self.duration_seconds).clamp(0.0, 1.0) as f32
        };
        fill(frame, lerp_pixel(self.from, self.to, t));
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "fade", "from": self.from, "to": self.to, "duration": self.duration_seconds })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 4, time_seconds, frame_index: 0, seed: 0 }
    }

    #[test]
    fn starts_at_from_color() {
        let mut fade = Fade { from: Pixel::BLACK, to: Pixel::new(255, 255, 255, 255), duration_seconds: 2.0 };
        let mut frame = Frame::black(4);
        fade.render(&ctx_at(0.0), &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::BLACK));
    }

    #[test]
    fn ends_at_to_color_and_clamps_past_duration() {
        let mut fade = Fade { from: Pixel::BLACK, to: Pixel::new(255, 255, 255, 255), duration_seconds: 2.0 };
        let mut frame = Frame::black(4);
        fade.render(&ctx_at(5.0), &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::new(255, 255, 255, 255)));
    }
}
