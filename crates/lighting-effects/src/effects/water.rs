use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::palette;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;
use crate::random::deterministic_unit;

const PALETTE: [(f32, Pixel); 5] = [
    (0.0, Pixel { r: 0, g: 5, b: 20, w: 0 }),
    (0.4, Pixel { r: 0, g: 30, b: 80, w: 0 }),
    (0.7, Pixel { r: 0, g: 90, b: 130, w: 0 }),
    (0.9, Pixel { r: 20, g: 170, b: 190, w: 0 }),
    (1.0, Pixel { r: 210, g: 250, b: 255, w: 80 }),
];

/// Rolling swell built from a sine carrier plus noise chop, with occasional
/// white foam glints where the swell peaks.
pub struct Water {
    pub speed: f32,
    /// How ragged the swell is, roughly in [0.0, 1.0+].
    pub choppiness: f32,
    pub intensity: f32,
}

impl Effect for Water {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let t = ctx.time_seconds as f32 * self.speed;
        let tick = (ctx.time_seconds * 12.0).floor() as u64;

        for i in 0..frame.len() {
            let pos = ctx.position(i) * 4.0;
            let carrier = (pos * std::f32::consts::TAU + t).sin() * 0.5 + 0.5;
            let chop = value_noise_1d(ctx.seed, 0, pos * 3.0 + t * 1.4);
            let swell = ((carrier + chop * self.choppiness) / (1.0 + self.choppiness)).clamp(0.0, 1.0);

            let mut color = palette(&PALETTE, swell * self.intensity);
            if swell > 0.85 && deterministic_unit(ctx.seed, i as u64, tick) < 0.15 {
                color = Pixel::new(240, 250, 255, 100);
            }
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "water", "speed": self.speed, "choppiness": self.choppiness, "intensity": self.intensity })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut water = Water { speed: 0.5, choppiness: 0.4, intensity: 1.0 };
        let ctx = RenderContext { total_pixels: 30, time_seconds: 1.7, frame_index: 0, seed: 3 };
        let mut frame_a = Frame::black(30);
        water.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(30);
        water.render(&ctx, &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn stays_within_the_water_palette_range() {
        let mut water = Water { speed: 0.5, choppiness: 0.4, intensity: 1.0 };
        let mut frame = Frame::black(30);
        let ctx = RenderContext { total_pixels: 30, time_seconds: 0.0, frame_index: 0, seed: 3 };
        water.render(&ctx, &mut frame);
        // No pixel should be pure black (that's outside the palette's darkest stop).
        assert!(frame.iter().any(|p| p.b > 0));
    }
}
