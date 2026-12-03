use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::shape::Waveform;

/// Two colors on alternating groups of pixels, swapping which group shows
/// which at a fixed rate (docs section 14).
pub struct Alternate {
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// Swaps per second.
    pub speed: f32,
    pub group_size: usize,
    /// How the swap happens over time. `square` is the original hard flip;
    /// anything else crossfades, which reads far better at slow speeds.
    pub waveform: Waveform,
    pub intensity: f32,
}

impl Effect for Alternate {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let group_size = self.group_size.max(1);
        // Half a cycle per swap: a full waveform cycle returns to the start,
        // which is two swaps.
        let blend = self.waveform.sample(ctx.time_seconds as f32 * self.speed * 0.5);

        for i in 0..frame.len() {
            let group = i / group_size;
            // Neighbouring groups are always opposite, so one tracks the
            // blend and the other its complement. Even groups take the
            // complement so the effect opens on `color_a`, the way it reads in
            // the editor's swatches.
            let t = if group % 2 == 0 { 1.0 - blend } else { blend };
            let color = lerp_pixel(self.color_a, self.color_b, t);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "alternate",
            "color_a": self.color_a,
            "color_b": self.color_b,
            "speed": self.speed,
            "group_size": self.group_size,
            "waveform": self.waveform,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 20, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn alternate() -> Alternate {
        Alternate {
            color_a: Pixel::new(255, 0, 0, 0),
            color_b: Pixel::new(0, 0, 255, 0),
            speed: 1.0,
            group_size: 5,
            waveform: Waveform::Square,
            intensity: 1.0,
        }
    }

    #[test]
    fn neighbouring_groups_show_opposite_colors() {
        let mut effect = alternate();
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 0, 0, 0));
        assert_eq!(*frame.get(5).unwrap(), Pixel::new(0, 0, 255, 0));
        assert_eq!(*frame.get(10).unwrap(), Pixel::new(255, 0, 0, 0));
    }

    #[test]
    fn the_groups_swap_after_one_beat() {
        let mut effect = alternate();
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 255, 0), "group 0 should have flipped");
    }

    #[test]
    fn a_smooth_waveform_crossfades_instead_of_flipping() {
        let mut effect = alternate();
        effect.waveform = Waveform::Sine;
        let mut frame = Frame::black(20);
        // A quarter beat in: partway up the sine, so neither color has won yet.
        effect.render(&ctx_at(0.25), &mut frame);
        let pixel = *frame.get(0).unwrap();
        assert!(pixel.r > 0 && pixel.b > 0, "expected a blend of both colors, got {pixel:?}");
    }

    #[test]
    fn group_size_sets_how_wide_each_band_is() {
        let mut effect = alternate();
        effect.group_size = 2;
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(1).unwrap(), Pixel::new(255, 0, 0, 0));
        assert_eq!(*frame.get(2).unwrap(), Pixel::new(0, 0, 255, 0));
    }
}
