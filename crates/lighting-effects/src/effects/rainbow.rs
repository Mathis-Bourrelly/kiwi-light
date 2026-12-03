use lighting_core::Frame;
use serde_json::json;

use crate::color::hsv_to_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;

/// A moving rainbow across the rig (docs section 14).
pub struct Rainbow {
    /// How fast the rainbow scrolls, in cycles per second. Negative reverses it.
    pub speed: f32,
    /// How many full color-wheel repeats span the rig.
    pub spread: f32,
    /// Where the wheel starts, in [0.0, 1.0]: 0 is red, 0.33 green, 0.66 blue.
    /// Lets a rainbow be aimed at a team color instead of always opening on red.
    pub offset: f32,
    /// 0 is greyscale, 1 is fully saturated. Lower values give the pastel wash
    /// that reads better behind a camera than full saturation.
    pub saturation: f32,
    pub intensity: f32,
}

impl Effect for Rainbow {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        for i in 0..frame.len() {
            let hue = ctx.position(i) * self.spread + ctx.time_seconds as f32 * self.speed + self.offset;
            let _ = frame.set(i, hsv_to_pixel(hue, self.saturation, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "rainbow",
            "speed": self.speed,
            "spread": self.spread,
            "offset": self.offset,
            "saturation": self.saturation,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 12, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn rainbow() -> Rainbow {
        Rainbow { speed: 0.2, spread: 1.0, offset: 0.0, saturation: 1.0, intensity: 1.0 }
    }

    #[test]
    fn the_rig_starts_on_red() {
        let mut effect = rainbow();
        let mut frame = Frame::black(12);
        effect.render(&ctx_at(0.0), &mut frame);
        let pixel = *frame.get(0).unwrap();
        assert!(pixel.r > 200 && pixel.g < 40 && pixel.b < 40, "expected red, got {pixel:?}");
    }

    #[test]
    fn offset_moves_where_the_wheel_starts() {
        let mut effect = rainbow();
        effect.offset = 1.0 / 3.0;
        let mut frame = Frame::black(12);
        effect.render(&ctx_at(0.0), &mut frame);
        let pixel = *frame.get(0).unwrap();
        assert!(pixel.g > 200 && pixel.r < 40, "a third of the way round should be green, got {pixel:?}");
    }

    #[test]
    fn zero_saturation_is_greyscale() {
        let mut effect = rainbow();
        effect.saturation = 0.0;
        let mut frame = Frame::black(12);
        effect.render(&ctx_at(0.0), &mut frame);
        let pixel = *frame.get(3).unwrap();
        assert_eq!((pixel.r, pixel.g), (pixel.b, pixel.b));
    }

    #[test]
    fn spread_packs_more_repeats_onto_the_rig() {
        let mut wide = rainbow();
        let mut tight = rainbow();
        tight.spread = 4.0;

        let mut wide_frame = Frame::black(12);
        let mut tight_frame = Frame::black(12);
        wide.render(&ctx_at(0.0), &mut wide_frame);
        tight.render(&ctx_at(0.0), &mut tight_frame);

        // With four repeats, a quarter of the way along is already back to red.
        assert!(tight_frame.get(3).unwrap().r > wide_frame.get(3).unwrap().r);
    }
}
