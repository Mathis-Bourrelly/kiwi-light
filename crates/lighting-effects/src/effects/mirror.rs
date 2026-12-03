use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

fn wrapped_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    d.min(1.0 - d)
}

/// Two bands reflected across the rig's center, moving in opposite directions
/// and crossing in the middle (docs section 14).
///
/// Unlike `center_out`, the bands never reset: they pass through each other and
/// keep going, so the motion is continuous rather than looping back to a start.
pub struct Mirror {
    pub color: Pixel,
    pub background: Pixel,
    pub speed: f32,
    pub width: f32,
    /// Blends the two bands where they overlap instead of taking the brighter
    /// of the two, so the crossing point flares.
    pub additive: bool,
    pub intensity: f32,
}

impl Effect for Mirror {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let band_a = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0);
        let band_b = 1.0 - band_a;
        let width = self.width.max(1e-4);

        for i in 0..frame.len() {
            let position = ctx.position(i);
            let from_a = (1.0 - wrapped_distance(position, band_a) / width).max(0.0);
            let from_b = (1.0 - wrapped_distance(position, band_b) / width).max(0.0);
            let brightness = if self.additive { (from_a + from_b).min(1.0) } else { from_a.max(from_b) };

            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "mirror",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "width": self.width,
            "additive": self.additive,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 11, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn mirror() -> Mirror {
        Mirror {
            color: Pixel::new(0, 200, 255, 0),
            background: Pixel::BLACK,
            speed: 0.5,
            width: 0.2,
            additive: false,
            intensity: 1.0,
        }
    }

    #[test]
    fn the_two_bands_are_symmetric_about_the_center() {
        let mut effect = mirror();
        let mut frame = Frame::black(11);
        effect.render(&ctx_at(0.4), &mut frame);
        for i in 0..5 {
            assert_eq!(
                frame.get(i).unwrap().b,
                frame.get(10 - i).unwrap().b,
                "pixel {i} should mirror pixel {}",
                10 - i
            );
        }
    }

    #[test]
    fn the_bands_meet_in_the_middle_halfway_through_the_cycle() {
        let mut effect = mirror();
        let mut frame = Frame::black(11);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(frame.get(5).unwrap().b, 255);
    }

    #[test]
    fn additive_flares_where_the_bands_overlap() {
        let mut plain = mirror();
        let mut additive = mirror();
        additive.additive = true;

        // Just off center, both bands contribute partially.
        let mut plain_frame = Frame::black(11);
        let mut additive_frame = Frame::black(11);
        plain.render(&ctx_at(0.9), &mut plain_frame);
        additive.render(&ctx_at(0.9), &mut additive_frame);

        assert!(additive_frame.get(5).unwrap().b > plain_frame.get(5).unwrap().b);
    }
}
