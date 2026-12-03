use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{fill, lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

/// A single one-shot hit: full for `duration_seconds` from `ctx.time_seconds == 0`,
/// then either cut or decayed back to the background. Repeating flashes are a
/// scheduling concern (docs section 19, 21), not this one.
pub struct Flash {
    pub color: Pixel,
    /// What it falls back to. Black cuts to nothing; a dim color leaves the rig
    /// alive after the hit.
    pub background: Pixel,
    pub duration_seconds: f64,
    /// Seconds the flash takes to fall away once the duration is up. 0 is the
    /// original hard cut; anything larger gives a camera-flash falloff.
    pub decay_seconds: f64,
    pub intensity: f32,
}

impl Effect for Flash {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let level = if ctx.time_seconds < self.duration_seconds {
            1.0
        } else if self.decay_seconds > 0.0 {
            let fallen = (ctx.time_seconds - self.duration_seconds) / self.decay_seconds;
            (1.0 - fallen).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };

        fill(frame, scale_pixel(lerp_pixel(self.background, self.color, level), self.intensity));
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "flash",
            "color": self.color,
            "background": self.background,
            "duration": self.duration_seconds,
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

    fn flash() -> Flash {
        Flash {
            color: Pixel::new(255, 255, 255, 255),
            background: Pixel::BLACK,
            duration_seconds: 0.2,
            decay_seconds: 0.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn lit_during_the_flash_and_dark_after_it() {
        let mut effect = flash();
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(0.1), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 255, 255, 255));
        effect.render(&ctx_at(0.3), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn decay_falls_off_instead_of_cutting() {
        let mut effect = flash();
        effect.decay_seconds = 1.0;
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(0.7), &mut frame);
        let value = frame.get(0).unwrap().r;
        assert!(value > 0 && value < 255, "expected a mid-decay value, got {value}");
    }

    #[test]
    fn it_settles_onto_the_background_not_black() {
        let mut effect = flash();
        effect.background = Pixel::new(0, 0, 40, 0);
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(5.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 40, 0));
    }
}
