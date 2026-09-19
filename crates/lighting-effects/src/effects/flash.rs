use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::fill;
use crate::context::RenderContext;
use crate::effect::Effect;

/// A single one-shot flash: on for `duration_seconds` starting at `ctx.time_seconds == 0`,
/// then off. Repeating flashes are a scheduling concern (docs section 19, 21), not this effect's.
pub struct Flash {
    pub color: Pixel,
    pub duration_seconds: f64,
}

impl Effect for Flash {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let color = if ctx.time_seconds < self.duration_seconds { self.color } else { Pixel::BLACK };
        fill(frame, color);
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "flash", "color": self.color, "duration": self.duration_seconds })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_during_duration_then_off() {
        let mut flash = Flash { color: Pixel::new(255, 255, 255, 255), duration_seconds: 0.1 };
        let mut frame = Frame::black(1);

        flash.render(&RenderContext { total_pixels: 1, time_seconds: 0.05, frame_index: 0, seed: 0 }, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 255, 255, 255));

        flash.render(&RenderContext { total_pixels: 1, time_seconds: 0.2, frame_index: 0, seed: 0 }, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
    }
}
