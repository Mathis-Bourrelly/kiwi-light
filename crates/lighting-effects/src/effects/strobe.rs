use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::fill;
use crate::context::RenderContext;
use crate::effect::Effect;

pub struct Strobe {
    pub color: Pixel,
    pub frequency_hz: f32,
    /// Fraction of each period the color is on, in [0.0, 1.0].
    pub duty_cycle: f32,
}

impl Effect for Strobe {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let period = 1.0 / self.frequency_hz as f64;
        let phase = (ctx.time_seconds.rem_euclid(period)) / period;
        let color = if phase < self.duty_cycle as f64 { self.color } else { Pixel::BLACK };
        fill(frame, color);
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "strobe", "color": self.color, "frequency": self.frequency_hz, "duty_cycle": self.duty_cycle })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_at_start_of_period_off_after_duty_cycle() {
        let mut strobe = Strobe { color: Pixel::new(255, 255, 255, 255), frequency_hz: 10.0, duty_cycle: 0.5 };
        let mut frame = Frame::black(1);

        strobe.render(&RenderContext { total_pixels: 1, time_seconds: 0.0, frame_index: 0, seed: 0 }, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 255, 255, 255));

        strobe.render(&RenderContext { total_pixels: 1, time_seconds: 0.09, frame_index: 0, seed: 0 }, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
    }
}
