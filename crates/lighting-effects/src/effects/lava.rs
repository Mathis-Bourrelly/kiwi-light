use lighting_core::Frame;
use serde_json::json;
use lighting_core::Pixel;

use crate::color::palette;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

const CRUST: Pixel = Pixel { r: 25, g: 8, b: 5, w: 0 };
const GLOW_PALETTE: [(f32, Pixel); 4] = [
    (0.0, Pixel { r: 60, g: 5, b: 0, w: 0 }),
    (0.4, Pixel { r: 200, g: 40, b: 0, w: 0 }),
    (0.75, Pixel { r: 255, g: 130, b: 0, w: 0 }),
    (1.0, Pixel { r: 255, g: 220, b: 90, w: 20 }),
];

/// A slow, viscous noise field: mostly dark cooled crust, with cracks that
/// glow hotter than the crust threshold.
pub struct Lava {
    pub speed: f32,
    /// Fraction of the noise range that stays dark crust, in [0.0, 1.0].
    pub crust: f32,
    pub intensity: f32,
}

impl Effect for Lava {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let t = ctx.time_seconds as f32 * self.speed;
        for i in 0..frame.len() {
            let pos = ctx.position(i) * 3.0;
            let n = value_noise_1d(ctx.seed, 0, pos + t);

            let color = if n < self.crust {
                CRUST
            } else {
                let heat = (n - self.crust) / (1.0 - self.crust).max(0.0001);
                palette(&GLOW_PALETTE, heat * self.intensity)
            };
            let _ = frame.set(i, color);
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "lava", "speed": self.speed, "crust": self.crust, "intensity": self.intensity })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut lava = Lava { speed: 0.2, crust: 0.55, intensity: 1.0 };
        let ctx = RenderContext { total_pixels: 30, time_seconds: 4.0, frame_index: 0, seed: 5 };
        let mut frame_a = Frame::black(30);
        lava.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(30);
        lava.render(&ctx, &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn has_both_crust_and_glowing_cracks() {
        let mut lava = Lava { speed: 0.2, crust: 0.55, intensity: 1.0 };
        let mut frame = Frame::black(40);
        let ctx = RenderContext { total_pixels: 40, time_seconds: 0.0, frame_index: 0, seed: 5 };
        lava.render(&ctx, &mut frame);
        assert!(frame.iter().any(|p| *p == CRUST));
        assert!(frame.iter().any(|p| p.r > 150));
    }
}
