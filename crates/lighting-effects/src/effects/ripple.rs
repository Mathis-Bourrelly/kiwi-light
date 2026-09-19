use lighting_core::Frame;
use serde_json::json;
use lighting_core::Pixel;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

/// Concentric water rings: a droplet lands at a random point on a fixed
/// interval, and its ripple expands outward, oscillating as it decays.
pub struct Ripple {
    pub color: Pixel,
    /// Seconds between new droplet impacts.
    pub period: f32,
    /// How many ring cycles fit across the rig.
    pub frequency: f32,
    pub speed: f32,
}

impl Effect for Ripple {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let period = self.period.max(0.01);
        let tick = (ctx.time_seconds as f32 / period).floor();
        let impact = deterministic_unit(ctx.seed, tick as u64, 0);
        let age = ctx.time_seconds as f32 - tick * period;

        for i in 0..frame.len() {
            let distance = (ctx.position(i) - impact).abs();
            let wave = (distance * self.frequency * std::f32::consts::TAU - age * self.speed).cos();
            let envelope = (-age * 1.5).exp() * (-distance * 2.0).exp();
            let brightness = (wave * envelope).max(0.0);
            let _ = frame.set(i, scale_pixel(self.color, brightness));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "ripple", "color": self.color, "period": self.period, "frequency": self.frequency, "speed": self.speed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut ripple = Ripple { color: Pixel::new(80, 180, 255, 60), period: 3.0, frequency: 8.0, speed: 6.0 };
        let ctx = RenderContext { total_pixels: 30, time_seconds: 1.2, frame_index: 0, seed: 8 };
        let mut frame_a = Frame::black(30);
        ripple.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(30);
        ripple.render(&ctx, &mut frame_b);
        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn fades_out_as_the_ripple_ages() {
        let mut ripple = Ripple { color: Pixel::new(80, 180, 255, 60), period: 3.0, frequency: 8.0, speed: 6.0 };
        let mut fresh = Frame::black(30);
        ripple.render(&RenderContext { total_pixels: 30, time_seconds: 0.01, frame_index: 0, seed: 8 }, &mut fresh);
        let mut aged = Frame::black(30);
        ripple.render(&RenderContext { total_pixels: 30, time_seconds: 2.9, frame_index: 0, seed: 8 }, &mut aged);

        let total = |f: &Frame| f.iter().map(|p| p.b as u32).sum::<u32>();
        assert!(total(&aged) < total(&fresh));
    }
}
