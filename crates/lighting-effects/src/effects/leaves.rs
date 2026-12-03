use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{hue_sweep, lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// Sparse warm particles drifting *across* the rig, like leaves in wind.
///
/// The sideways travel is what separates this from `particles`, which runs up
/// or down each column instead.
pub struct Leaves {
    /// The two ends of the range each leaf's color is drawn from. Defaults to
    /// autumn browns and golds; pick greens for spring, blues for a cold drift.
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// Roughly the fraction of pixels lit at any instant, in [0.0, 1.0].
    pub density: f32,
    pub speed: f32,
    /// How many leaf-sized features span the rig — higher is finer confetti.
    pub scale: f32,
    /// What shows between the leaves.
    pub background: Pixel,
    pub direction: Direction,
    pub intensity: f32,
}

impl Effect for Leaves {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let threshold = 1.0 - self.density.clamp(0.0, 1.0);
        let drift = ctx.time_seconds as f32 * self.speed * self.direction.sign();

        for i in 0..frame.len() {
            let pos = ctx.position(i) * self.scale;
            let n = value_noise_1d(ctx.seed, 0, pos + drift);

            let color = if n > threshold {
                let brightness = (n - threshold) / (1.0 - threshold).max(1e-4);
                // A second, slower noise lane picks each leaf's shade, so
                // neighbouring leaves are not all the same color.
                let shade = value_noise_1d(ctx.seed, 1, pos + drift * 0.5);
                let leaf = hue_sweep(self.color_a, self.color_b, shade);
                lerp_pixel(self.background, leaf, brightness)
            } else {
                self.background
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "leaves",
            "color_a": self.color_a,
            "color_b": self.color_b,
            "density": self.density,
            "speed": self.speed,
            "scale": self.scale,
            "background": self.background,
            "direction": self.direction,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 120, time_seconds, frame_index: 0, seed: 8, beat: 0.0 }
    }

    fn leaves() -> Leaves {
        Leaves {
            color_a: Pixel::new(120, 60, 10, 0),
            color_b: Pixel::new(250, 210, 90, 0),
            density: 0.12,
            speed: 1.0,
            scale: 6.0,
            background: Pixel::BLACK,
            direction: Direction::LeftToRight,
            intensity: 1.0,
        }
    }

    fn lit_count(frame: &Frame) -> usize {
        frame.iter().filter(|p| p.r > 0 || p.g > 0 || p.b > 0).count()
    }

    #[test]
    fn density_controls_how_many_leaves_show() {
        let mut sparse = leaves();
        sparse.density = 0.05;
        let mut thick = leaves();
        thick.density = 0.6;

        let mut sparse_frame = Frame::black(120);
        let mut thick_frame = Frame::black(120);
        sparse.render(&ctx_at(1.0), &mut sparse_frame);
        thick.render(&ctx_at(1.0), &mut thick_frame);

        assert!(lit_count(&thick_frame) > lit_count(&sparse_frame));
    }

    #[test]
    fn they_drift_sideways_over_time() {
        let mut effect = leaves();
        // Dense enough that there is visible structure to compare at all.
        effect.density = 0.6;
        let mut early = Frame::black(120);
        let mut late = Frame::black(120);
        effect.render(&ctx_at(0.0), &mut early);
        effect.render(&ctx_at(1.0), &mut late);
        assert_ne!(early, late);
    }

    #[test]
    fn direction_reverses_the_drift() {
        let mut forward = leaves();
        forward.density = 0.6;
        let mut backward = leaves();
        backward.density = 0.6;
        backward.direction = Direction::RightToLeft;

        let mut forward_frame = Frame::black(120);
        let mut backward_frame = Frame::black(120);
        forward.render(&ctx_at(1.0), &mut forward_frame);
        backward.render(&ctx_at(1.0), &mut backward_frame);

        assert_ne!(forward_frame, backward_frame);
    }

    #[test]
    fn the_picked_colors_turn_autumn_into_spring() {
        let mut autumn = leaves();
        autumn.density = 0.9;
        let mut spring = leaves();
        spring.density = 0.9;
        spring.color_a = Pixel::new(20, 120, 10, 0);
        spring.color_b = Pixel::new(140, 250, 90, 0);

        let mut autumn_frame = Frame::black(120);
        let mut spring_frame = Frame::black(120);
        autumn.render(&ctx_at(1.0), &mut autumn_frame);
        spring.render(&ctx_at(1.0), &mut spring_frame);

        let reds = |f: &Frame| f.iter().filter(|p| p.r > p.g).count();
        assert!(reds(&autumn_frame) > reds(&spring_frame));
    }
}
