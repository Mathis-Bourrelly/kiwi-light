use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{hue_sweep, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// An organic color field made of two noise layers scrolling at different
/// rates — the classic demo-scene plasma.
pub struct Plasma {
    pub speed: f32,
    pub scale: f32,
    /// The two colors the field sweeps between, travelling round the color
    /// wheel rather than straight through RGB — so the blend never passes
    /// through mud, and a show can keep plasma inside its own palette.
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// How far the two noise layers drift apart. Higher values break the field
    /// into finer, more turbulent cells.
    pub complexity: f32,
    pub intensity: f32,
    /// Where each pixel sits on the rig, so the pattern stands straight.
    pub projection: crate::projection::Projection,
}

impl Effect for Plasma {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let t = ctx.time_seconds as f32 * self.speed;
        let complexity = self.complexity.max(0.0);

        for i in 0..frame.len() {
            let pos = self.projection.position(ctx, i) * self.scale;
            let a = value_noise_1d(ctx.seed, 0, pos * 3.0 + t);
            let b = value_noise_1d(ctx.seed, 1, pos * (3.0 + complexity * 2.0) - t * 1.3);
            let blend = (a + b) / 2.0;
            let tint = hue_sweep(self.color_a, self.color_b, blend);
            let _ = frame.set(i, scale_pixel(tint, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "plasma",
            "speed": self.speed,
            "scale": self.scale,
            "color_a": self.color_a,
            "color_b": self.color_b,
            "complexity": self.complexity,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 60, time_seconds, frame_index: 0, seed: 5, beat: 0.0 }
    }

    fn plasma() -> Plasma {
        Plasma {
            projection: crate::projection::Projection::line(),
            speed: 0.5,
            scale: 3.0,
            color_a: Pixel::new(255, 0, 120, 0),
            color_b: Pixel::new(0, 160, 255, 0),
            complexity: 1.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn the_field_moves_over_time() {
        let mut effect = plasma();
        let mut early = Frame::black(60);
        let mut late = Frame::black(60);
        effect.render(&ctx_at(0.0), &mut early);
        effect.render(&ctx_at(2.0), &mut late);
        assert_ne!(early, late);
    }

    #[test]
    fn two_nearby_colors_keep_the_field_inside_their_range() {
        let mut effect = plasma();
        effect.color_a = Pixel::new(0, 80, 255, 0);
        effect.color_b = Pixel::new(0, 200, 255, 0);
        let mut frame = Frame::black(60);
        effect.render(&ctx_at(1.0), &mut frame);
        // Both ends are blue-dominant, so nothing in between may be red.
        assert!(frame.iter().all(|p| p.b >= p.r), "the field drifted outside the two picked colors");
    }

    #[test]
    fn intensity_dims_the_whole_field() {
        let mut bright = plasma();
        let mut dim = plasma();
        dim.intensity = 0.25;

        let mut bright_frame = Frame::black(60);
        let mut dim_frame = Frame::black(60);
        bright.render(&ctx_at(1.0), &mut bright_frame);
        dim.render(&ctx_at(1.0), &mut dim_frame);

        let sum = |f: &Frame| f.iter().map(|p| p.r as u32 + p.g as u32 + p.b as u32).sum::<u32>();
        assert!(sum(&dim_frame) < sum(&bright_frame));
    }
}
