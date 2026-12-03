use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, palette, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// How dark the coolest end of a crack is, relative to the picked glow color.
/// Keeps the depth the old four-stop palette had without asking the operator
/// to pick a near-black they can barely see in the swatch.
const CRACK_FLOOR: f32 = 0.3;

/// A slow, viscous noise field: mostly dark cooled crust, cracked by channels
/// that glow through it.
pub struct Lava {
    /// Color of the cooled crust between the cracks.
    pub rock: Pixel,
    /// The two ends of a crack: its body and its hottest core.
    pub glow: Pixel,
    pub hot: Pixel,
    pub speed: f32,
    /// Fraction of the noise range that stays dark crust, in [0.0, 1.0].
    /// Higher means fewer, narrower cracks.
    pub crust: f32,
    /// How many crack features span the rig.
    pub scale: f32,
    /// How sharply a crack meets the crust. 0 is a hard boundary, higher
    /// values let the glow bleed into the surrounding rock.
    pub softness: f32,
    pub intensity: f32,
    /// Where each pixel sits on the rig, so the pattern stands straight.
    pub projection: crate::projection::Projection,
}

impl Effect for Lava {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let t = ctx.time_seconds as f32 * self.speed;
        let crust_level = self.crust.clamp(0.0, 0.999);
        let softness = self.softness.clamp(0.0, 1.0);
        let approach_band = (softness * crust_level).max(1e-4);
        let crack_base = scale_pixel(self.glow, CRACK_FLOOR);
        let ramp = [(0.0, crack_base), (0.45, self.glow), (1.0, self.hot)];

        for i in 0..frame.len() {
            let pos = self.projection.position(ctx, i) * self.scale;
            let n = value_noise_1d(ctx.seed, 0, pos + t);

            let color = if n < crust_level {
                // Just below the threshold the rock already glows faintly,
                // instead of the crust being flatly dark right up to the edge.
                let approach =
                    if softness > 0.0 { ((n - (crust_level - approach_band)) / approach_band).clamp(0.0, 1.0) } else { 0.0 };
                lerp_pixel(self.rock, crack_base, approach)
            } else {
                let heat = (n - crust_level) / (1.0 - crust_level);
                palette(&ramp, heat)
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "lava",
            "rock": self.rock,
            "glow": self.glow,
            "hot": self.hot,
            "speed": self.speed,
            "crust": self.crust,
            "scale": self.scale,
            "softness": self.softness,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 120, time_seconds, frame_index: 0, seed: 6, beat: 0.0 }
    }

    fn lava() -> Lava {
        Lava {
            projection: crate::projection::Projection::line(),
            rock: Pixel::new(25, 8, 5, 0),
            glow: Pixel::new(200, 40, 0, 0),
            hot: Pixel::new(255, 220, 90, 20),
            speed: 0.2,
            crust: 0.55,
            scale: 3.0,
            softness: 0.0,
            intensity: 1.0,
        }
    }

    fn glowing_count(frame: &Frame) -> usize {
        frame.iter().filter(|p| p.r > 60).count()
    }

    #[test]
    fn more_crust_means_fewer_glowing_cracks() {
        let mut thin = lava();
        thin.crust = 0.2;
        let mut thick = lava();
        thick.crust = 0.85;

        let mut thin_frame = Frame::black(120);
        let mut thick_frame = Frame::black(120);
        thin.render(&ctx_at(1.0), &mut thin_frame);
        thick.render(&ctx_at(1.0), &mut thick_frame);

        assert!(glowing_count(&thick_frame) < glowing_count(&thin_frame));
    }

    #[test]
    fn full_crust_leaves_the_rig_dark() {
        let mut effect = lava();
        effect.crust = 0.999;
        let mut frame = Frame::black(120);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(glowing_count(&frame), 0);
    }

    #[test]
    fn the_picked_glow_color_decides_what_the_cracks_look_like() {
        let mut effect = lava();
        effect.crust = 0.2;
        effect.glow = Pixel::new(0, 40, 200, 0);
        effect.hot = Pixel::new(90, 220, 255, 20);
        let mut frame = Frame::black(120);
        effect.render(&ctx_at(1.0), &mut frame);
        assert!(frame.iter().any(|p| p.b > p.r), "a blue glow color should give blue cracks");
    }

    #[test]
    fn the_field_flows_over_time() {
        let mut effect = lava();
        let mut early = Frame::black(120);
        let mut late = Frame::black(120);
        effect.render(&ctx_at(0.0), &mut early);
        effect.render(&ctx_at(5.0), &mut late);
        assert_ne!(early, late);
    }
}
