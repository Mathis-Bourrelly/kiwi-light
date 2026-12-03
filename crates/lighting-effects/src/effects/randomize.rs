use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{hue_sweep, lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

/// Random per-pixel colors, deterministically reshuffled at a fixed tick rate
/// rather than every render frame (docs section 14, 20).
pub struct Randomize {
    /// How many times per second the colors reshuffle.
    pub speed: f32,
    /// The two colors each random pick is drawn between. Set them far apart
    /// for chaos, close together to stay inside a team's colors.
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// Fraction of each tick spent crossfading into the next shuffle, in
    /// [0.0, 1.0]. 0 is the original hard cut.
    pub blend: f32,
    pub intensity: f32,
}

impl Randomize {
    fn color_at(&self, seed: u64, index: u64, tick: u64) -> Pixel {
        let roll = deterministic_unit(seed, index, tick);
        let tint = hue_sweep(self.color_a, self.color_b, roll);
        // A second roll varies brightness, so the field has depth instead of
        // reading as one flat wall of color.
        let value = deterministic_unit(seed, index.wrapping_add(1_000_000), tick);
        scale_pixel(tint, self.intensity * (0.35 + value * 0.65))
    }
}

impl Effect for Randomize {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let rate = self.speed.abs().max(0.01) as f64;
        let position = ctx.time_seconds * rate;
        let tick = position.floor() as u64;
        let into_tick = (position - position.floor()) as f32;
        let blend = self.blend.clamp(0.0, 1.0);

        for i in 0..frame.len() {
            let current = self.color_at(ctx.seed, i as u64, tick);
            let color = if blend > 0.0 && into_tick > 1.0 - blend {
                // Crossfade over the last `blend` of the tick, so the next
                // shuffle arrives smoothly instead of snapping.
                let t = (into_tick - (1.0 - blend)) / blend;
                lerp_pixel(current, self.color_at(ctx.seed, i as u64, tick + 1), t)
            } else {
                current
            };
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "random",
            "speed": self.speed,
            "color_a": self.color_a,
            "color_b": self.color_b,
            "blend": self.blend,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 30, time_seconds, frame_index: 0, seed: 3, beat: 0.0 }
    }

    fn randomize() -> Randomize {
        Randomize {
            speed: 2.0,
            color_a: Pixel::new(255, 0, 0, 0),
            color_b: Pixel::new(0, 80, 255, 0),
            blend: 0.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn colors_hold_within_one_tick_and_change_across_ticks() {
        let mut effect = randomize();
        let mut early = Frame::black(30);
        let mut same_tick = Frame::black(30);
        let mut next_tick = Frame::black(30);
        effect.render(&ctx_at(1.0), &mut early);
        effect.render(&ctx_at(1.2), &mut same_tick);
        effect.render(&ctx_at(1.6), &mut next_tick);

        assert_eq!(early, same_tick);
        assert_ne!(early, next_tick);
    }

    #[test]
    fn two_close_colors_keep_every_pixel_near_them() {
        let mut effect = randomize();
        effect.color_a = Pixel::new(255, 0, 0, 0);
        effect.color_b = Pixel::new(255, 90, 0, 0);
        let mut frame = Frame::black(30);
        effect.render(&ctx_at(1.0), &mut frame);
        assert!(frame.iter().all(|p| p.r >= p.b), "the picks drifted off the reds");
    }

    #[test]
    fn blend_smooths_the_change_between_shuffles() {
        let mut effect = randomize();
        effect.blend = 0.5;
        let mut mid = Frame::black(30);
        let mut late = Frame::black(30);
        // Both inside the same tick, one before and one during the crossfade.
        effect.render(&ctx_at(1.05), &mut mid);
        effect.render(&ctx_at(1.45), &mut late);
        assert_ne!(mid, late, "a blending shuffle should keep moving within the tick");
    }

    #[test]
    fn two_greys_stay_greyscale() {
        let mut effect = randomize();
        effect.color_a = Pixel::new(40, 40, 40, 0);
        effect.color_b = Pixel::new(230, 230, 230, 0);
        let mut frame = Frame::black(30);
        effect.render(&ctx_at(1.0), &mut frame);
        assert!(frame.iter().all(|p| p.r == p.g && p.g == p.b));
    }
}
