use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{palette, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;
use crate::random::deterministic_unit;

/// Where each picked color sits on the swell, trough first.
const STOPS: [f32; 3] = [0.0, 0.6, 1.0];
/// Foam glints are re-rolled at this rate rather than every frame, so they
/// read as spray rather than as static.
const FOAM_TICKS_PER_SECOND: f64 = 12.0;

/// A rolling swell built from a sine carrier plus noise chop, with white foam
/// glinting where the swell peaks.
pub struct Water {
    /// The three colors of the swell, from its darkest trough to its brightest
    /// crest, plus the color of the spray on top.
    pub deep: Pixel,
    pub surface: Pixel,
    pub crest: Pixel,
    pub spray: Pixel,
    pub speed: f32,
    /// How ragged the swell is, roughly in [0.0, 1.0+].
    pub choppiness: f32,
    /// How many swells span the rig.
    pub scale: f32,
    /// How much foam appears on the crests, in [0.0, 1.0]. 0 gives a glassy
    /// swell, which was impossible before: the foam rate was hardcoded.
    pub foam: f32,
    pub intensity: f32,
    /// Where each pixel sits on the rig, so the pattern stands straight.
    pub projection: crate::projection::Projection,
}

impl Effect for Water {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let t = ctx.time_seconds as f32 * self.speed;
        let tick = (ctx.time_seconds * FOAM_TICKS_PER_SECOND).floor() as u64;
        let choppiness = self.choppiness.max(0.0);
        let foam = self.foam.clamp(0.0, 1.0);
        let ramp = [(STOPS[0], self.deep), (STOPS[1], self.surface), (STOPS[2], self.crest)];

        for i in 0..frame.len() {
            let pos = self.projection.position(ctx, i) * self.scale;
            let carrier = (pos * std::f32::consts::TAU + t).sin() * 0.5 + 0.5;
            let chop = value_noise_1d(ctx.seed, 0, pos * 3.0 + t * 1.4);
            let swell = ((carrier + chop * choppiness) / (1.0 + choppiness)).clamp(0.0, 1.0);

            // Foam only forms on crests, and then only on some of them.
            let crest = ((swell - 0.7) / 0.3).clamp(0.0, 1.0);
            let glinting = deterministic_unit(ctx.seed, i as u64, tick) < foam * crest;

            let color = if glinting { self.spray } else { palette(&ramp, swell) };
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "water",
            "deep": self.deep,
            "surface": self.surface,
            "crest": self.crest,
            "spray": self.spray,
            "speed": self.speed,
            "choppiness": self.choppiness,
            "scale": self.scale,
            "foam": self.foam,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 120, time_seconds, frame_index: 0, seed: 4, beat: 0.0 }
    }

    fn water() -> Water {
        Water {
            projection: crate::projection::Projection::line(),
            deep: Pixel::new(0, 5, 20, 0),
            surface: Pixel::new(0, 90, 130, 0),
            crest: Pixel::new(210, 250, 255, 80),
            spray: Pixel::new(240, 250, 255, 100),
            speed: 0.5,
            choppiness: 0.4,
            scale: 4.0,
            foam: 0.3,
            intensity: 1.0,
        }
    }

    /// Counts actual foam glints by matching the spray color exactly. The
    /// crest carries a white channel of its own, so a brightness threshold
    /// would count that too.
    fn foam_count(frame: &Frame) -> usize {
        let spray = water().spray;
        frame.iter().filter(|p| **p == spray).count()
    }

    #[test]
    fn zero_foam_leaves_a_glassy_swell() {
        let mut effect = water();
        effect.foam = 0.0;
        let mut frame = Frame::black(120);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(foam_count(&frame), 0);
    }

    #[test]
    fn more_foam_means_more_glints() {
        let mut calm = water();
        calm.foam = 0.1;
        let mut stormy = water();
        stormy.foam = 1.0;

        let mut calm_frame = Frame::black(120);
        let mut stormy_frame = Frame::black(120);
        calm.render(&ctx_at(1.0), &mut calm_frame);
        stormy.render(&ctx_at(1.0), &mut stormy_frame);

        assert!(foam_count(&stormy_frame) > foam_count(&calm_frame));
    }

    #[test]
    fn the_swell_is_blue_dominant_by_default() {
        let mut effect = water();
        effect.foam = 0.0;
        let mut frame = Frame::black(120);
        effect.render(&ctx_at(1.0), &mut frame);
        assert!(frame.iter().all(|p| p.b >= p.r));
    }

    #[test]
    fn the_surface_moves_over_time() {
        let mut effect = water();
        let mut early = Frame::black(120);
        let mut late = Frame::black(120);
        effect.render(&ctx_at(0.0), &mut early);
        effect.render(&ctx_at(2.0), &mut late);
        assert_ne!(early, late);
    }
}
