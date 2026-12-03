use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{fill, lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::shape::Easing;

/// A one-shot crossfade between two colors, then a hold on the end color.
pub struct Fade {
    pub from: Pixel,
    pub to: Pixel,
    pub duration_seconds: f64,
    /// How progress is distributed over the duration. A linear fade reads as
    /// starting and stopping abruptly; `smooth` is what most cues want.
    pub easing: Easing,
    /// Seconds to wait on `from` before the fade starts, so a cue can land and
    /// settle before it begins moving.
    pub delay_seconds: f64,
    pub intensity: f32,
}

impl Effect for Fade {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let elapsed = ctx.time_seconds - self.delay_seconds;
        let linear = if elapsed <= 0.0 {
            0.0
        } else if self.duration_seconds <= 0.0 {
            1.0
        } else {
            (elapsed / self.duration_seconds).clamp(0.0, 1.0) as f32
        };

        let color = lerp_pixel(self.from, self.to, self.easing.apply(linear));
        fill(frame, scale_pixel(color, self.intensity));
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "fade",
            "from": self.from,
            "to": self.to,
            "duration": self.duration_seconds,
            "easing": self.easing,
            "delay": self.delay_seconds,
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

    fn fade() -> Fade {
        Fade {
            from: Pixel::BLACK,
            to: Pixel::new(200, 0, 0, 0),
            duration_seconds: 2.0,
            easing: Easing::Linear,
            delay_seconds: 0.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn starts_on_from_and_ends_on_to() {
        let mut effect = fade();
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
        effect.render(&ctx_at(2.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(200, 0, 0, 0));
    }

    #[test]
    fn holds_on_to_after_the_duration() {
        let mut effect = fade();
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(60.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(200, 0, 0, 0));
    }

    #[test]
    fn a_zero_duration_snaps_straight_to_the_end_color() {
        let mut effect = fade();
        effect.duration_seconds = 0.0;
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(0.01), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(200, 0, 0, 0));
    }

    #[test]
    fn the_delay_holds_on_from_before_moving() {
        let mut effect = fade();
        effect.delay_seconds = 1.0;
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(0.9), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
        effect.render(&ctx_at(2.0), &mut frame);
        assert_eq!(frame.get(0).unwrap().r, 100, "one second into a two-second fade");
    }

    #[test]
    fn smooth_easing_lags_linear_early_in_the_fade() {
        let mut linear = fade();
        let mut smooth = fade();
        smooth.easing = Easing::Smooth;

        let mut linear_frame = Frame::black(4);
        let mut smooth_frame = Frame::black(4);
        linear.render(&ctx_at(0.4), &mut linear_frame);
        smooth.render(&ctx_at(0.4), &mut smooth_frame);

        assert!(smooth_frame.get(0).unwrap().r < linear_frame.get(0).unwrap().r);
    }
}
