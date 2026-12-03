use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

/// Concentric rings: a droplet lands on a fixed interval and its ripple
/// expands outward, oscillating as it decays.
pub struct Ripple {
    pub color: Pixel,
    /// The still surface between droplets.
    pub background: Pixel,
    /// Seconds between new droplet impacts.
    pub period: f32,
    /// How many ring cycles fit across the rig.
    pub frequency: f32,
    pub speed: f32,
    /// How fast a ripple dies down after its droplet lands, in decays per
    /// second. Lower values let rings survive to the far end of the rig.
    pub decay: f32,
    /// How far a ripple carries from its impact point. Higher reaches further.
    pub reach: f32,
    /// Where droplets land: 0 fixes them at the rig's center, 1 scatters them
    /// anywhere along it.
    pub scatter: f32,
    pub intensity: f32,
}

impl Effect for Ripple {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let period = self.period.max(0.01);
        let tick = (ctx.time_seconds as f32 / period).floor();
        let roll = deterministic_unit(ctx.seed, tick.max(0.0) as u64, 0);
        // Scatter interpolates between dead center and a free position, so a
        // show can pin the impact point instead of always taking pot luck.
        let impact = 0.5 + (roll - 0.5) * self.scatter.clamp(0.0, 1.0);
        let age = ctx.time_seconds as f32 - tick * period;
        let reach = self.reach.max(1e-4);

        for i in 0..frame.len() {
            let distance = (ctx.position(i) - impact).abs();
            let wave = (distance * self.frequency * std::f32::consts::TAU - age * self.speed).cos();
            let envelope = (-age * self.decay).exp() * (-distance / reach).exp();
            let brightness = (wave * envelope).max(0.0);

            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "ripple",
            "color": self.color,
            "background": self.background,
            "period": self.period,
            "frequency": self.frequency,
            "speed": self.speed,
            "decay": self.decay,
            "reach": self.reach,
            "scatter": self.scatter,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 60, time_seconds, frame_index: 0, seed: 12, beat: 0.0 }
    }

    fn ripple() -> Ripple {
        Ripple {
            color: Pixel::new(80, 180, 255, 60),
            background: Pixel::BLACK,
            period: 3.0,
            frequency: 8.0,
            speed: 6.0,
            decay: 1.5,
            reach: 0.5,
            scatter: 1.0,
            intensity: 1.0,
        }
    }

    fn brightness(frame: &Frame) -> u32 {
        frame.iter().map(|p| p.b as u32).sum()
    }

    #[test]
    fn a_ripple_fades_as_it_ages() {
        let mut effect = ripple();
        let mut fresh = Frame::black(60);
        let mut old = Frame::black(60);
        effect.render(&ctx_at(0.05), &mut fresh);
        effect.render(&ctx_at(2.9), &mut old);
        assert!(brightness(&old) < brightness(&fresh));
    }

    #[test]
    fn a_slower_decay_keeps_more_energy_on_the_rig() {
        let mut quick = ripple();
        let mut slow = ripple();
        slow.decay = 0.2;

        let mut quick_frame = Frame::black(60);
        let mut slow_frame = Frame::black(60);
        quick.render(&ctx_at(1.5), &mut quick_frame);
        slow.render(&ctx_at(1.5), &mut slow_frame);

        assert!(brightness(&slow_frame) > brightness(&quick_frame));
    }

    #[test]
    fn zero_scatter_lands_every_droplet_at_the_center() {
        let mut effect = ripple();
        effect.scatter = 0.0;
        effect.frequency = 1.0;
        let mut frame = Frame::black(60);
        effect.render(&ctx_at(0.01), &mut frame);
        let brightest = (0..60).max_by_key(|i| frame.get(*i).unwrap().b).unwrap();
        assert!((29..=30).contains(&brightest), "impact should sit at the middle, got {brightest}");
    }

    #[test]
    fn the_still_surface_shows_the_background() {
        let mut effect = ripple();
        effect.background = Pixel::new(0, 0, 15, 0);
        effect.decay = 50.0;
        let mut frame = Frame::black(60);
        effect.render(&ctx_at(2.9), &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::new(0, 0, 15, 0)));
    }
}
