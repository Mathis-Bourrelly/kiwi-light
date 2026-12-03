use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{fill, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

/// One flat color across every pixel.
pub struct Solid {
    pub color: Pixel,
    /// Brightness multiplier. Separate from the master fader so a background
    /// cue can sit at 30% without the operator riding the master down.
    pub intensity: f32,
}

impl Effect for Solid {
    fn render(&mut self, _ctx: &RenderContext, frame: &mut Frame) {
        fill(frame, scale_pixel(self.color, self.intensity));
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "solid", "color": self.color, "intensity": self.intensity })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> RenderContext {
        RenderContext { total_pixels: 4, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }
    }

    #[test]
    fn fills_every_pixel_with_the_color() {
        let mut effect = Solid { color: Pixel::new(10, 20, 30, 40), intensity: 1.0 };
        let mut frame = Frame::black(4);
        effect.render(&ctx(), &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::new(10, 20, 30, 40)));
    }

    #[test]
    fn intensity_scales_every_channel_including_white() {
        let mut effect = Solid { color: Pixel::new(200, 100, 50, 80), intensity: 0.5 };
        let mut frame = Frame::black(4);
        effect.render(&ctx(), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(100, 50, 25, 40));
    }
}
