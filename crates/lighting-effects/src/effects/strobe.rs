use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{fill, lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

/// Hard on/off flashing at a set rate.
pub struct Strobe {
    pub color: Pixel,
    /// What shows between flashes. Black is a true strobe; a dim color keeps
    /// the rig readable, which venues often prefer over full darkness.
    pub background: Pixel,
    pub frequency_hz: f32,
    /// Fraction of each period the color is on, in [0.0, 1.0].
    pub duty_cycle: f32,
    /// Seconds each flash takes to fall away. 0 is a hard square edge.
    pub decay_seconds: f32,
    pub intensity: f32,
}

impl Effect for Strobe {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        // A zero or negative rate would divide by zero and, in operator terms,
        // means "not strobing" — hold on the background rather than blow up.
        if self.frequency_hz <= 0.0 {
            fill(frame, scale_pixel(self.background, self.intensity));
            return;
        }

        let period = 1.0 / self.frequency_hz as f64;
        let elapsed = ctx.time_seconds.rem_euclid(period);
        let on_time = period * self.duty_cycle.clamp(0.0, 1.0) as f64;

        let level = if elapsed < on_time {
            1.0
        } else if self.decay_seconds > 0.0 {
            let fallen = (elapsed - on_time) / self.decay_seconds as f64;
            (1.0 - fallen).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };

        fill(frame, scale_pixel(lerp_pixel(self.background, self.color, level), self.intensity));
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "strobe",
            "color": self.color,
            "background": self.background,
            "frequency": self.frequency_hz,
            "duty_cycle": self.duty_cycle,
            "decay": self.decay_seconds,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 4, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn strobe() -> Strobe {
        Strobe {
            color: Pixel::new(255, 255, 255, 255),
            background: Pixel::BLACK,
            frequency_hz: 2.0,
            duty_cycle: 0.5,
            decay_seconds: 0.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn on_for_the_duty_cycle_then_off() {
        let mut effect = strobe();
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(0.1), &mut frame);
        assert_eq!(frame.get(0).unwrap().r, 255);
        effect.render(&ctx_at(0.4), &mut frame);
        assert_eq!(frame.get(0).unwrap().r, 0);
    }

    #[test]
    fn a_zero_frequency_holds_the_background_instead_of_dividing_by_zero() {
        let mut effect = strobe();
        effect.frequency_hz = 0.0;
        effect.background = Pixel::new(0, 0, 50, 0);
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(3.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 50, 0));
    }

    #[test]
    fn decay_softens_the_trailing_edge() {
        let mut effect = strobe();
        effect.decay_seconds = 0.2;
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(0.3), &mut frame);
        let value = frame.get(0).unwrap().r;
        assert!(value > 0 && value < 255, "expected a decaying edge, got {value}");
    }
}
